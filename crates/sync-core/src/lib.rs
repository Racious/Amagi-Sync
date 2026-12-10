//! Amagi Sync 同步核心。不依賴 UI；CLI 與桌面程式共用。
//!
//! 流程概要（ARCHITECTURE.md §2；多分支與 tag 見 DECISIONS.md D18）：
//! - **allowlist**：每個專案登記分支（至少一個）與 tag（可為空）；只有 allowlist 內的本機 ref 會被發布，
//!   manifest 出現 allowlist 以外的 ref 時 Fetch 停止、不寫任何 ref。
//! - **Fetch**：取得 storage head（只前進、與 journal 記錄比對）→ 解密驗簽 manifest →
//!   自持久化信任狀態起逐代驗證鏈接（S04）與 ref 規則（已發布 ref 不消失、tag 不移動）→
//!   逐物件驗密文 digest、解密到隔離暫存、驗明文 digest、比對 bundle 標頭、`bundle verify`、
//!   fetch 到一次性 ref 並確認物件 → 以 CAS 前進 `refs/remotes/amagi/<branch>`、`refs/amagi/tags/<tag>`
//!   → 記錄信任狀態。不碰工作區。
//! - **Push**：前置檢查 → Fetch → 逐 ref 判定（新 ref、ahead 可發布；behind／diverged／unrelated／
//!   tag 衝突略過並回報）→ 可發布者建 bundle（tip 已在已發布歷史內者另打「指標型」小 bundle）、
//!   加密、簽 manifest → `prepare` → journal 記 publishing → `publish_prepared`；被拒即重新計畫（上限 3 次）。
//! - **Pull**：Fetch → 逐 ref、不切換分支：checkout 中的分支在乾淨且 behind 時寫安全 ref 後
//!   `merge --ff-only`；其他分支寫安全 ref 後以帶舊值的 `update-ref` 快轉（本機沒有就建立；
//!   被其他 worktree checkout 者拒絕；CAS 前一刻重查 checkout 狀態，CAS 後才發現被切入者回報
//!   `AdvancedWorktreeStale`、不算成功）；tag 沒有就建立、同名不同值不覆寫。
//! - 「曾信任、現在缺失」一律拒絕，不得當成首次發布（D11）；已匯入信任錨點也視為曾發布（D20）。
//! - **最後確認狀態快取**（D19）：Fetch 完整成功後寫入 journal（Push 的讀回確認亦同）；只供
//!   `status_cached` 離線顯示，Push／Pull／Fetch／recover／restore 的判斷一律不讀。
//! - **裝置生命週期**（D20）：`status` 回報待輪替（最新物件的收件者與本機可信清單不同）；
//!   沒有信任點時若有匯入的信任錨點，manifest 鏈必須經過錨點（否則維持 TOFU，journal 記錄首次信任來源）；
//!   已撤銷簽署者的版本可 `inspect_revoked`（不寫任何同步狀態）並以 `accept_revoked` 明確接受到某個 digest 為止。

mod repo;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use amagi_crypto::{
    check_follows, check_refs_follow, decrypt_bytes_checked, decrypt_stream, encrypt_bytes,
    encrypt_stream, is_display_name, open, seal, AgeRecipient, CryptoError, DevicePublic,
    DeviceSecret, ManifestPayload, ObjectEntry, ObjectKind, VerifiedManifest, VerifyingKey,
    MAX_MANIFEST_BYTES, SCHEMA_VERSION,
};
use amagi_git_adapter::{validate_branch_name, Git, GitError};
use amagi_journal::{
    validate_allowlist, Journal, JournalError, OpKind, OpState, ProjectRow, TrustState,
};
use amagi_storage_git::{PublishOutcome, StorageError, StoragePath, StorageProvider};
use thiserror::Error;

pub use repo::{read_bundle_header, BundleHeader, Preflight, ProjectRepo, Relation};

/// 單一 bundle（明文）上限：須小於 storage 單檔上限（密文略大於明文）。
pub const DEFAULT_MAX_BUNDLE_BYTES: u64 = 89 * 1024 * 1024;
const MAX_PUSH_ATTEMPTS: u32 = 3;
const TEMP_PREFIX: &str = "amagi-tmp-";

#[derive(Debug, Error)]
pub enum SyncError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error(transparent)]
    Storage(#[from] StorageError),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error(transparent)]
    Journal(#[from] JournalError),
    #[error("I/O 錯誤：{0}")]
    Io(String),
    #[error("trusted state missing：{0}；拒絕重新初始化（需走明確的復原流程）")]
    TrustedStateMissing(String),
    #[error("storage 遠端被回滾或改寫：本機已驗證的 head 不在目前遠端歷史中")]
    StorageRewound,
    #[error("專案狀態不支援同步：{0}")]
    Unsupported(String),
    #[error("缺少 prerequisite commit {0}，停止（未改動工作區）")]
    MissingPrerequisite(String),
    #[error("bundle 內容與 manifest 不符：{0}")]
    BundleMismatch(String),
    #[error("manifest 不符合本專案設定：{0}")]
    ManifestMismatch(String),
    #[error("尚未登記：{0}")]
    NotRegistered(String),
    #[error("發布結果未知（operation {operation_id}）：{detail}；請執行恢復查證")]
    PublishUnknown {
        operation_id: String,
        detail: String,
    },
    #[error("收到已撤銷裝置 {0} 簽署、但本機從未接受過的版本；為安全起見拒絕（工作區未變動）。請確認該裝置狀態後再處理")]
    RevokedSigner(String),
    #[error("信任錨點檢查未通過：{0}；拒絕（未寫入任何 ref）")]
    AnchorRejected(String),
    #[error("還原目標已存在且非空目錄：{0}")]
    TargetExists(PathBuf),
    #[error("內部檢查失敗：{0}")]
    Unexpected(String),
}

pub type Res<T> = Result<T, SyncError>;

/// 已配對、可信的裝置集合（由 keystore 保存；此處只使用）。
/// `devices` 可簽章與解密；`recovery`（離線復原金鑰）只作為加密收件者，不接受其簽章。
#[derive(Debug, Clone, Default)]
pub struct TrustSet {
    devices: BTreeMap<String, DevicePublic>,
    recovery: BTreeMap<String, DevicePublic>,
    /// 已撤銷的裝置：只用來驗證本機**已接受過**的歷史版本（D16），不加密給它、不接受其新發布
    revoked: BTreeMap<String, DevicePublic>,
}

impl TrustSet {
    pub fn new(devices: impl IntoIterator<Item = DevicePublic>) -> Res<TrustSet> {
        Self::with_recovery(devices, [])
    }

    pub fn with_recovery(
        devices: impl IntoIterator<Item = DevicePublic>,
        recovery: impl IntoIterator<Item = DevicePublic>,
    ) -> Res<TrustSet> {
        Self::full(devices, recovery, [])
    }

    /// `revoked`：已撤銷裝置的公鑰（D16）。
    pub fn full(
        devices: impl IntoIterator<Item = DevicePublic>,
        recovery: impl IntoIterator<Item = DevicePublic>,
        revoked: impl IntoIterator<Item = DevicePublic>,
    ) -> Res<TrustSet> {
        let collect =
            |it: &mut dyn Iterator<Item = DevicePublic>| -> Res<BTreeMap<String, DevicePublic>> {
                let mut map = BTreeMap::new();
                for d in it {
                    d.parse_keys()?;
                    map.insert(d.device_id.clone(), d);
                }
                Ok(map)
            };
        let devices = collect(&mut devices.into_iter())?;
        let recovery = collect(&mut recovery.into_iter())?;
        let revoked = collect(&mut revoked.into_iter())?;
        if devices.keys().any(|k| recovery.contains_key(k)) {
            return Err(SyncError::Unsupported(
                "同一把金鑰不能同時是裝置與復原金鑰".into(),
            ));
        }
        if revoked
            .keys()
            .any(|k| devices.contains_key(k) || recovery.contains_key(k))
        {
            return Err(SyncError::Unsupported(
                "已撤銷的裝置不能同時在可信清單中".into(),
            ));
        }
        Ok(TrustSet {
            devices,
            recovery,
            revoked,
        })
    }

    /// 所有加密收件者的 device_id（裝置＋復原金鑰），已排序。
    pub fn device_ids(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .devices
            .keys()
            .chain(self.recovery.keys())
            .cloned()
            .collect();
        v.sort();
        v
    }

    fn recipients(&self) -> Res<Vec<AgeRecipient>> {
        self.devices
            .values()
            .chain(self.recovery.values())
            .map(|d| Ok(d.parse_keys()?.0))
            .collect()
    }

    /// 驗簽用：目前裝置＋已撤銷裝置。已撤銷者的簽章另由 `open_manifest_at` 限制只認已接受的版本。
    fn signers(&self) -> Res<BTreeMap<String, VerifyingKey>> {
        self.devices
            .values()
            .chain(self.revoked.values())
            .map(|d| Ok((d.device_id.clone(), d.parse_keys()?.1)))
            .collect()
    }
}

pub struct EngineConfig {
    /// 明文暫存目錄（不得在同步目錄或專案工作區內；ACL 於步驟 6 設定）
    pub tmp_dir: PathBuf,
    /// 空的 hooks 目錄；`run_user_hooks` 為 false 時用來停用專案 repo 的 hook
    pub no_hooks_dir: PathBuf,
    /// Pull 的 `merge --ff-only` 是否執行使用者 hook（預設 false，待老爺裁決）
    pub run_user_hooks: bool,
    pub max_bundle_bytes: u64,
}

/// Fetch 結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub storage_head: Option<String>,
    /// 已發布的分支 commit；None 表示從未發布
    pub published: Option<String>,
    pub generation: Option<u64>,
    /// 本次實際下載並套用的物件數
    pub applied: usize,
    /// 已發布的全部 ref（完整名稱 → SHA；tag 為原始物件 SHA）
    pub refs: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReport {
    pub fetched: Fetched,
    pub preflight: Preflight,
    /// 主要分支的關係。None：尚未發布或本機分支尚未誕生
    pub relation: Option<Relation>,
    /// allowlist 內每個 ref 的狀態（分支在前、tag 在後，各自依名稱排序）
    pub refs: Vec<RefStatus>,
    /// 待輪替（D20）：最新物件的收件者與本機可信清單不同時為 `Some`；尚未發布或離線快取為 `None`
    pub rotation: Option<Rotation>,
}

/// 待輪替的差異（D20 決定 1）。兩者皆依 device_id 排序。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rotation {
    /// 最新物件仍加密給、但本機可信清單已沒有的裝置（例如已撤銷）
    pub extra: Vec<String>,
    /// 本機可信清單有、但最新物件尚未加密給的裝置（例如新加入）
    pub missing: Vec<String>,
}

/// 信任點之後單一 manifest 版本的摘要（`inspect_revoked`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionInfo {
    pub generation: u64,
    pub digest: String,
    pub signer: String,
    /// 簽署者在本機已撤銷
    pub signer_revoked: bool,
    /// 已於本機明確接受（`accept_revoked`）
    pub accepted: bool,
    /// 該版本所在的 storage commit
    pub storage_commit: String,
}

/// 已撤銷簽署者版本的檢視結果（D20 決定 8）。只讀。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedInspection {
    pub trusted_generation: u64,
    pub trusted_digest: String,
    /// 信任點之後的各版本，由舊到新
    pub versions: Vec<VersionInfo>,
    /// 最新版本的 target_refs（沒有後續版本時為空）
    pub latest_refs: BTreeMap<String, String>,
    /// `versions` 中由已撤銷裝置簽署者的數量
    pub revoked_count: usize,
}

/// `accept_revoked` 的結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedRevoked {
    pub operation_id: String,
    pub generation: u64,
    pub digest: String,
    /// 本次記錄為已接受的版本數（信任點之後到目標為止）
    pub versions: usize,
}

/// 離線狀態（D19）：已發布值取自「最後確認狀態」快取，只供顯示（一律視為未確認）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedStatus {
    /// `fetched.applied` 恆為 0；`fetched` 其餘欄位為快取值
    pub report: StatusReport,
    /// 最後確認時間（Unix 秒）
    pub confirmed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushOutcome {
    Published {
        generation: u64,
        checkpoint: bool,
        attempts: u32,
    },
    NothingToPush,
    RefusedDirty,
    RefusedBehind(u64),
    RefusedDiverged(u64, u64),
    RefusedUnrelated,
    RefusedUnborn,
    /// 重新計畫三次仍被拒
    GaveUp {
        rejections: Vec<String>,
    },
    /// 沒有可發布的 ref，且有本機 tag 與已發布值不同（D18：tag 不可移動）
    RefusedTagConflict,
    /// 沒有可發布的 ref，且有 tag 指向的 commit 不在已發布分支歷史內
    RefusedTagUnpublishable,
    /// 需要完整 checkpoint，但所列已發布 ref 在本機不是 equal／ahead（D18 決定 7）
    RefusedCheckpointBlocked(Vec<String>),
}

/// 單一 ref 的 Push 判定（D18 決定 4）。`name` 為完整 ref 名稱。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefPushResult {
    /// 本次發布；`from` 為先前已發布的值（新 ref 為 None）
    Published {
        from: Option<String>,
        to: String,
    },
    UpToDate,
    /// 本機沒有、也從未發布
    NotPresent,
    /// 已發布、但本機沒有（可 Pull 建立）
    MissingLocal,
    Behind(u64),
    Diverged(u64, u64),
    Unrelated,
    /// 本機 tag 與已發布的同名 tag 不同；不發布也不覆寫
    TagConflict {
        local: String,
        published: String,
    },
    /// tag 指向的 commit 不在「本次發布後的已發布分支歷史」內（或不是 commit）
    TagNotInPublishedHistory,
    /// 需要完整 checkpoint 而被所列 ref 擋住
    CheckpointBlocked(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefPush {
    pub name: String,
    pub result: RefPushResult,
}

/// Push 的彙總結果＋逐 ref 明細。單分支專案的 `outcome` 與 M1 相同。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushReport {
    pub outcome: PushOutcome,
    pub refs: Vec<RefPush>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullOutcome {
    NothingPublished,
    Initialized(String),
    UpToDate,
    FastForwarded {
        from: String,
        to: String,
    },
    LocalAhead(u64),
    RefusedDiverged(u64, u64),
    RefusedUnrelated,
    RefusedDirty,
    /// M1 遺留：M2 起非 checkout 分支改為直接快轉（D18 決定 8），不再產生；保留以維持 DTO 相容
    RefusedNotOnBranch,
    /// 主要分支被其他 worktree checkout，拒絕更新
    RefusedCheckedOutElsewhere,
    /// 主要分支無變化（或不在 allowlist），但其他 ref 有更新（列出）
    RefsUpdated(Vec<String>),
    /// 主要分支未受阻，但所列其他 ref 被拒（其餘照常更新）
    PartiallyRefused(Vec<String>),
}

/// 單一 ref 的 Pull 結果（D18 決定 8）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefPullResult {
    /// 本機原本沒有，已建立
    Created(String),
    UpToDate,
    FastForwarded {
        from: String,
        to: String,
    },
    LocalAhead(u64),
    Diverged(u64, u64),
    Unrelated,
    /// 目前 checkout 的分支、工作區不乾淨
    RefusedDirty,
    /// 該分支被 checkout（其他 worktree，或 Pull 期間本工作區被切到該分支）；未更新
    CheckedOutElsewhere,
    /// 非 checkout 分支已快轉，但 CAS 之後才發現它在 Pull 期間被 checkout（殘餘時間差，R3）：
    /// 該工作區的 index／工作檔可能仍是舊版本。需要使用者處理，不視為一般成功。
    AdvancedWorktreeStale {
        from: String,
        to: String,
    },
    /// 本機同名 tag 值不同；不覆寫
    TagConflict {
        local: String,
        published: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefPull {
    pub name: String,
    pub result: RefPullResult,
}

/// Pull 的彙總結果＋逐 ref 明細。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullReport {
    pub outcome: PullOutcome,
    pub refs: Vec<RefPull>,
}

/// 單一 allowlist ref 的狀態（Status 用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefStatus {
    pub name: String,
    /// 本機值（tag 為原始物件 SHA）
    pub local: Option<String>,
    pub published: Option<String>,
    /// 分支：兩者皆有時的關係；tag：同值為 `Equal`、不同值為 None（見 `conflict`）
    pub relation: Option<Relation>,
    /// tag 本機值與已發布值不同
    pub conflict: bool,
}

/// 恢復查證結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovered {
    pub operation_id: String,
    pub state: OpState,
}

type Hook<'a> = Box<dyn FnMut() -> Result<(), String> + 'a>;

pub struct Engine<'a, S: StorageProvider> {
    storage: &'a S,
    journal: &'a mut Journal,
    device: &'a DeviceSecret,
    trust: &'a TrustSet,
    cfg: &'a EngineConfig,
    project: ProjectRow,
    /// allowlist：分支短名（至少一個，依名稱排序）
    branches: Vec<String>,
    /// allowlist：tag 短名（依名稱排序）
    tags: Vec<String>,
    repo: ProjectRepo,
    /// 復原金鑰只能讀取（Fetch／Pull／還原），不能發布
    can_sign: bool,
    before_publish: Option<Hook<'a>>,
    before_ref_update: Option<Hook<'a>>,
    after_ref_update: Option<Hook<'a>>,
    /// 這個引擎實際寫入專案 repo、留在那裡的 ref（依寫入順序；D21 r4 審查 H1、r5 審查 I4）
    isolated_writes: Vec<RefWrite>,
}

/// 引擎寫入專案 repo 的一筆隔離 ref：名稱、寫入的值、寫入前的值（`None`＝原本不存在）。
/// 供呼叫端只還原自己寫的東西（接上既有資料夾驗證不過時；D21 r4 審查 H1）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefWrite {
    pub name: String,
    pub new: String,
    pub old: Option<String>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// 專案顯示名稱（D21）：本機 repo 的資料夾名；不符合顯示名稱規則時不帶名稱。
fn folder_name(repo_path: &str) -> Option<String> {
    let n = Path::new(repo_path).file_name()?.to_str()?.to_string();
    is_display_name(&n).then_some(n)
}

fn random_hex32() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// 暫存檔：drop 時嘗試刪除（不保證；啟動時另有清理）。
struct TempFile(PathBuf);

impl TempFile {
    fn new(dir: &Path, tag: &str) -> TempFile {
        TempFile(dir.join(format!("{TEMP_PREFIX}{tag}-{}", random_hex32())))
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn io<E: std::fmt::Display>(e: E) -> SyncError {
    SyncError::Io(e.to_string())
}

fn bref(branch: &str) -> String {
    format!("refs/heads/{branch}")
}

fn tref(tag: &str) -> String {
    format!("refs/tags/{tag}")
}

fn is_tag(full: &str) -> bool {
    full.starts_with("refs/tags/")
}

/// 已發布 ref 在專案 repo 內的隔離 ref：分支 `refs/remotes/amagi/<b>`、tag `refs/amagi/tags/<t>`。
fn iso_ref(full: &str) -> Res<String> {
    if let Some(b) = full.strip_prefix("refs/heads/") {
        Ok(format!("refs/remotes/amagi/{b}"))
    } else if let Some(t) = full.strip_prefix("refs/tags/") {
        Ok(format!("refs/amagi/tags/{t}"))
    } else {
        Err(SyncError::Unexpected(format!("不支援的 ref：{full}")))
    }
}

fn sorted_recipients(o: &ObjectEntry) -> Vec<String> {
    let mut r = o.recipients.clone();
    r.sort();
    r
}

/// 已完成計畫、可推送的發布。
struct ReadyPlan {
    prepared: amagi_storage_git::PreparedPublish,
    generation: u64,
    checkpoint: bool,
    refs: Vec<RefPush>,
}

enum Planned {
    /// 不發布（無可發布 ref，或被擋）；附彙總與逐 ref 明細
    Nothing(PushReport),
    Ready(ReadyPlan),
}

impl RefPullResult {
    fn is_refusal(&self) -> bool {
        matches!(
            self,
            RefPullResult::Diverged(..)
                | RefPullResult::Unrelated
                | RefPullResult::RefusedDirty
                | RefPullResult::CheckedOutElsewhere
                | RefPullResult::AdvancedWorktreeStale { .. }
                | RefPullResult::TagConflict { .. }
        )
    }

    fn is_change(&self) -> bool {
        matches!(
            self,
            RefPullResult::Created(_)
                | RefPullResult::FastForwarded { .. }
                | RefPullResult::AdvancedWorktreeStale { .. }
        )
    }
}

impl PullOutcome {
    fn is_refusal(&self) -> bool {
        matches!(
            self,
            PullOutcome::RefusedDiverged(..)
                | PullOutcome::RefusedUnrelated
                | PullOutcome::RefusedDirty
                | PullOutcome::RefusedNotOnBranch
                | PullOutcome::RefusedCheckedOutElsewhere
                | PullOutcome::PartiallyRefused(_)
        )
    }
}

impl<'a, S: StorageProvider> Engine<'a, S> {
    /// `project_git` 用於專案 repo（正式版為 Inherit 設定）。
    pub fn new(
        storage: &'a S,
        journal: &'a mut Journal,
        device: &'a DeviceSecret,
        trust: &'a TrustSet,
        cfg: &'a EngineConfig,
        project_id: &str,
        project_git: Git,
    ) -> Res<Engine<'a, S>> {
        let project = journal
            .project(project_id)?
            .ok_or_else(|| SyncError::NotRegistered(format!("專案 {project_id}")))?;
        let mut branches = project.branches.clone();
        let mut tags = project.tags.clone();
        branches.sort();
        tags.sort();
        if branches.is_empty() {
            return Err(SyncError::Unsupported("至少要選定一個分支".into()));
        }
        for n in branches.iter().chain(tags.iter()) {
            validate_branch_name(n).map_err(|e| SyncError::Unsupported(e.to_string()))?;
        }
        let can_sign = trust.devices.contains_key(device.device_id());
        if !can_sign && !trust.recovery.contains_key(device.device_id()) {
            return Err(SyncError::Unsupported("本裝置不在可信裝置集合內".into()));
        }
        let hooks = (!cfg.run_user_hooks).then_some(cfg.no_hooks_dir.as_path());
        let repo = ProjectRepo::new(project_git, Path::new(&project.repo_path), hooks);
        Ok(Engine {
            storage,
            journal,
            device,
            trust,
            cfg,
            branches,
            tags,
            project,
            repo,
            can_sign,
            before_publish: None,
            before_ref_update: None,
            after_ref_update: None,
            isolated_writes: vec![],
        })
    }

    /// 這個引擎到目前為止寫入且留在專案 repo 的 ref，依寫入順序：成功寫入的隔離 ref
    /// （`refs/remotes/amagi/*`、`refs/amagi/tags/*`），以及清除失敗的一次性 ref（`refs/amagi/incoming/*`，
    /// 寫入前恆不存在；r5 審查 I4）。同一個 ref 寫入多次會有多筆。
    pub fn isolated_ref_writes(&self) -> &[RefWrite] {
        &self.isolated_writes
    }

    /// 測試用：第一次計畫完成、推送之前呼叫（重現競態）。
    pub fn set_before_publish(&mut self, hook: Hook<'a>) {
        self.before_publish = Some(hook);
    }

    /// 測試用：Pull 判定完非 checkout 分支、以 `update-ref` 快轉之前呼叫一次（重現本機 ref 被同時改動）。
    pub fn set_before_ref_update(&mut self, hook: Hook<'a>) {
        self.before_ref_update = Some(hook);
    }

    /// 測試用：Pull 以 `update-ref` 快轉非 checkout 分支之後、CAS 後複查之前呼叫一次（重現殘餘時間差）。
    pub fn set_after_ref_update(&mut self, hook: Hook<'a>) {
        self.after_ref_update = Some(hook);
    }

    pub fn repo(&self) -> &ProjectRepo {
        &self.repo
    }

    /// allowlist 內的分支短名（依名稱排序）。
    pub fn branches(&self) -> &[String] {
        &self.branches
    }

    /// allowlist 內的 tag 短名（依名稱排序）。
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// allowlist 的完整 ref 名稱：分支在前、tag 在後，各自依名稱排序。
    fn allow_refs(&self) -> Vec<String> {
        self.branches
            .iter()
            .map(|b| bref(b))
            .chain(self.tags.iter().map(|t| tref(t)))
            .collect()
    }

    /// 主要分支：HEAD 在 allowlist 內的分支上時即為該分支，否則為 allowlist 第一個分支。
    /// 單分支專案恆為該分支（與 M1 相同）。
    fn primary_branch(&self, head: Option<&str>) -> String {
        head.and_then(|h| h.strip_prefix("refs/heads/"))
            .filter(|b| self.branches.iter().any(|x| x == b))
            .map(str::to_string)
            .unwrap_or_else(|| self.branches[0].clone())
    }

    fn manifest_path(&self) -> Res<StoragePath> {
        Ok(StoragePath::manifest(&self.project.project_id)?)
    }

    // ───────────── storage head 與信任 ─────────────

    /// 取得 storage head，並與 journal 記錄的上次驗證值比對：只能前進，不能消失。
    fn sync_storage_head(&mut self) -> Res<Option<String>> {
        let sid = self.project.storage_id.clone();
        let row = self
            .journal
            .storage(&sid)?
            .ok_or_else(|| SyncError::NotRegistered(format!("storage {sid}")))?;
        let head = self.storage.fetch_head()?;
        match (row.last_verified_head.as_deref(), head.as_deref()) {
            (Some(_), None) => Err(SyncError::TrustedStateMissing(
                "storage 分支曾驗證過，但遠端已不存在".into(),
            )),
            (Some(old), Some(new)) if old != new => {
                if !self.storage.contains(new, old)? {
                    return Err(SyncError::StorageRewound);
                }
                self.journal.set_storage_head(&sid, Some(old), new)?;
                Ok(head)
            }
            (None, Some(new)) => {
                self.journal.set_storage_head(&sid, None, new)?;
                Ok(head)
            }
            _ => Ok(head),
        }
    }

    /// 遠端看似「從未發布」時呼叫：本機曾信任過即拒絕（D11）。
    /// 已匯入此專案的信任錨點（D20）同樣是「曾發布」的證據：必須在任何 prepare／publish 之前拒絕，
    /// 否則會把空結果當成第 1 代、另起一條 manifest 鏈（M2 r1 審查 R1）。
    fn ensure_never_trusted(&self, what: &str) -> Res<()> {
        let pid = &self.project.project_id;
        if let Some(t) = self.journal.trust(pid)? {
            return Err(SyncError::TrustedStateMissing(format!(
                "{what}，但本機曾驗證到 generation {}",
                t.generation
            )));
        }
        if let Some(a) = self.journal.anchor(pid)? {
            return Err(SyncError::AnchorRejected(format!(
                "{what}，但本機已匯入此專案第 {} 代的信任錨點（表示曾經發布）；疑似保管庫被回滾或刪除，拒絕當成首次發布",
                a.generation
            )));
        }
        for r in self.allow_refs() {
            let iso = iso_ref(&r)?;
            if self.repo.ref_raw(&iso)?.is_some() {
                return Err(SyncError::TrustedStateMissing(format!(
                    "{what}，但專案 repo 已有 {iso}"
                )));
            }
        }
        Ok(())
    }

    /// 解密、驗簽、D16 與 project_id 檢查；不檢查 allowlist（新機還原用來取得 ref 集合）。
    fn open_manifest_raw(&self, head: &str) -> Res<Option<VerifiedManifest>> {
        let Some(m) = self.open_manifest_unchecked(head)? else {
            return Ok(None);
        };
        // D16：已撤銷裝置的簽章，只有在該版本正是本機已接受的信任點時才承認；
        // D20：或該版本已由使用者以 accept_revoked 明確接受（逐一記錄 digest，只涵蓋接受當時鏈上到目標為止的版本）
        if self.trust.revoked.contains_key(&m.payload().device_id) {
            let pid = &self.project.project_id;
            let at_trust_point =
                self.journal.trust(pid)?.map(|t| t.manifest_digest) == Some(m.digest().to_string());
            if !at_trust_point && !self.journal.is_revoked_accepted(pid, m.digest())? {
                return Err(SyncError::RevokedSigner(m.payload().device_id.clone()));
            }
        }
        Ok(Some(m))
    }

    /// 解密、驗簽（可信裝置＋已撤銷裝置的公鑰）、project_id 檢查；**不做** D16 已撤銷簽署者限制與 allowlist 檢查。
    /// 只供 `open_manifest_raw` 與只讀的已撤銷簽署者鏈檢視（`revoked_walk`）使用。
    /// 收件者不含本機金鑰時回 `CryptoError::NotARecipient`（D20 決定 10）。
    fn open_manifest_unchecked(&self, head: &str) -> Res<Option<VerifiedManifest>> {
        let Some(cipher) = self.storage.read(head, &self.manifest_path()?)? else {
            return Ok(None);
        };
        let plain = decrypt_bytes_checked(&cipher, self.device.identity(), MAX_MANIFEST_BYTES)?;
        let m = open(&plain, &self.trust.signers()?)?;
        if m.payload().project_id != self.project.project_id {
            return Err(SyncError::ManifestMismatch("project_id 與路徑不符".into()));
        }
        Ok(Some(m))
    }

    /// 同 [`Self::open_manifest_raw`]，另要求 manifest 的 ref 集合 ⊆ 本機 allowlist（D18 決定 2）。
    fn open_manifest_at(&self, head: &str) -> Res<Option<VerifiedManifest>> {
        let Some(m) = self.open_manifest_raw(head)? else {
            return Ok(None);
        };
        let allow: BTreeSet<String> = self.allow_refs().into_iter().collect();
        let outside: Vec<&str> = m
            .payload()
            .target_refs
            .keys()
            .filter(|r| !allow.contains(*r))
            .map(String::as_str)
            .collect();
        if !outside.is_empty() {
            return Err(SyncError::ManifestMismatch(format!(
                "manifest 含本機 allowlist 以外的 ref：{}；未寫入任何 ref。確認後請將其加入 allowlist 再同步",
                outside.join("、")
            )));
        }
        Ok(Some(m))
    }

    /// 自持久化信任狀態起逐代驗證到 `latest`（S04），並逐代檢查 ref 規則（D18 決定 3）。
    /// 沒有信任點時：有信任錨點（D20）則必須經過錨點，否則為首次信任（TOFU）。
    /// 回傳此次驗證是否經由錨點（只有沒有信任點且有錨點時為 true）。
    fn verify_chain(&self, head: &str, latest: &VerifiedManifest) -> Res<bool> {
        let Some(t) = self.journal.trust(&self.project.project_id)? else {
            return match self.journal.anchor(&self.project.project_id)? {
                Some(a) => self.verify_from_anchor(head, latest, &a).map(|()| true),
                // 首次信任（TOFU）：沒有匯入錨點時無法宣稱偵測全部回滾；由 journal 記錄來源供查詢
                None => Ok(false),
            };
        };
        let g = latest.payload().generation;
        if g < t.generation {
            return Err(JournalError::Rollback {
                trusted: t.generation,
                found: g,
            }
            .into());
        }
        if g == t.generation {
            if latest.digest() != t.manifest_digest {
                return Err(JournalError::Fork { generation: g }.into());
            }
            return Ok(false);
        }
        self.walk_chain(head, &t, "信任點", latest)?;
        Ok(false)
    }

    /// 錨點檢查（D20 決定 6）：錨點的 storage head 須在目前 storage 歷史內；目前 generation 不得早於錨點；
    /// 同代 digest 須相同；較新時自錨點起逐代驗證（錨點處 digest 不符或鏈不連續即拒絕）。
    fn verify_from_anchor(
        &self,
        head: &str,
        latest: &VerifiedManifest,
        a: &amagi_journal::TrustAnchor,
    ) -> Res<()> {
        if !self.storage.contains(head, &a.storage_head)? {
            return Err(SyncError::AnchorRejected(
                "錨點的 storage head 不在目前保管庫歷史內（疑似回滾或改寫）".into(),
            ));
        }
        let g = latest.payload().generation;
        if g < a.generation {
            return Err(SyncError::AnchorRejected(format!(
                "目前 manifest 第 {g} 代早於錨點第 {} 代（疑似回滾）",
                a.generation
            )));
        }
        if g == a.generation {
            if latest.digest() != a.manifest_digest {
                return Err(SyncError::AnchorRejected(format!(
                    "第 {g} 代的 manifest digest 與錨點不同"
                )));
            }
            return Ok(());
        }
        let base = TrustState {
            generation: a.generation,
            manifest_digest: a.manifest_digest.clone(),
            storage_head: a.storage_head.clone(),
        };
        match self.walk_chain(head, &base, "錨點", latest) {
            Err(SyncError::Crypto(CryptoError::BrokenChain(m)))
                if m.starts_with("錨點的 manifest") =>
            {
                Err(SyncError::AnchorRejected(m))
            }
            // 最新版本已能解密，舊版本卻不行：錨點（或其後的中間版本）早於本機被加入的輪替，
            // 無法逐代驗證。拒絕而非退回 TOFU；須在輪替之後重新匯出信任清單。
            Err(SyncError::Crypto(CryptoError::NotARecipient)) => {
                Err(SyncError::AnchorRejected(format!(
                    "錨點第 {} 代（或其後的版本）未加密給本機，無法自錨點逐代驗證；請在已配對的裝置上先輪替，再重新匯出信任清單並匯入",
                    a.generation
                )))
            }
            other => other,
        }
    }

    /// 自 `base`（信任點或錨點；`what` 用於訊息）起，逐代驗證到 `latest`。
    fn walk_chain(
        &self,
        head: &str,
        base: &TrustState,
        what: &str,
        latest: &VerifiedManifest,
    ) -> Res<()> {
        let g = latest.payload().generation;
        // 起點本身的 manifest：作為 ref 規則的比較基準（digest 須與記錄一致）
        let anchor = self
            .open_manifest_at(&base.storage_head)?
            .ok_or_else(|| SyncError::TrustedStateMissing(format!("{what}的 manifest 缺失")))?;
        if anchor.digest() != base.manifest_digest {
            return Err(
                CryptoError::BrokenChain(format!("{what}的 manifest 與本機記錄不符")).into(),
            );
        }
        // 列出起點之後的所有 manifest 版本，由舊到新逐代驗證
        let mut versions =
            self.storage
                .versions_of(head, &self.manifest_path()?, Some(&base.storage_head))?;
        versions.reverse();
        let (mut pg, mut pd) = (base.generation, base.manifest_digest.clone());
        let mut prev_payload = anchor.payload().clone();
        for (i, commit) in versions.iter().enumerate() {
            let m = self
                .open_manifest_at(commit)?
                .ok_or_else(|| SyncError::TrustedStateMissing("中間版本的 manifest 缺失".into()))?;
            check_follows(&self.project.project_id, pg, &pd, &m)?;
            check_refs_follow(&prev_payload, m.payload())?;
            pg = m.payload().generation;
            pd = m.digest().to_string();
            prev_payload = m.payload().clone();
            if i + 1 == versions.len() && (pg != g || pd != latest.digest()) {
                return Err(CryptoError::BrokenChain("鏈的終點與目前 manifest 不符".into()).into());
            }
        }
        if pg != g {
            return Err(
                CryptoError::BrokenChain(format!("{what}之後找不到完整的 manifest 鏈")).into(),
            );
        }
        Ok(())
    }

    // ───────────── Fetch ─────────────

    pub fn fetch(&mut self) -> Res<Fetched> {
        let none = |h| Fetched {
            storage_head: h,
            published: None,
            generation: None,
            applied: 0,
            refs: BTreeMap::new(),
        };
        let Some(head) = self.sync_storage_head()? else {
            self.ensure_never_trusted("storage 分支不存在")?;
            return Ok(none(None));
        };
        let Some(m) = self.open_manifest_at(&head)? else {
            self.ensure_never_trusted("storage 上沒有此專案的 manifest")?;
            return Ok(none(Some(head)));
        };
        let first_trust = self.journal.trust(&self.project.project_id)?.is_none();
        let via_anchor = self.verify_chain(&head, &m)?;
        let payload = m.payload();
        let mut applied = 0;
        for obj in &payload.objects {
            let mut have_all = true;
            for sha in obj.refs.values() {
                // 剝殼到 commit：annotated tag 須 tag 物件與 commit 皆在
                if !self.repo.commit_exists(sha)? {
                    have_all = false;
                    break;
                }
            }
            if have_all {
                continue;
            }
            self.apply_object(&head, obj)?;
            applied += 1;
        }
        for (r, sha) in &payload.target_refs {
            if !self.repo.commit_exists(sha)? {
                return Err(SyncError::BundleMismatch(format!(
                    "套用物件後仍缺少 {r} 的目標"
                )));
            }
        }
        // 先檢查全部隔離 ref，任一不合即停止、不寫任何 ref；全部通過才以 CAS 寫入
        let mut writes: Vec<(String, String, Option<String>)> = vec![];
        for (r, sha) in &payload.target_refs {
            let iso = iso_ref(r)?;
            if is_tag(r) {
                match self.repo.ref_raw(&iso)? {
                    Some(c) if c != *sha => {
                        return Err(SyncError::ManifestMismatch(format!(
                            "已發布的 tag {r} 改指向（疑似竄改）"
                        )))
                    }
                    Some(_) => {}
                    None => writes.push((iso, sha.clone(), None)),
                }
            } else {
                let cur = self.repo.rev_opt(&iso)?;
                if cur.as_deref() != Some(sha.as_str()) {
                    if let Some(c) = &cur {
                        if !self.repo.is_ancestor(c, sha)? {
                            return Err(SyncError::ManifestMismatch(format!(
                                "已發布 ref 非 fast-forward（疑似回滾或分叉）：{r}"
                            )));
                        }
                    }
                    writes.push((iso, sha.clone(), cur));
                }
            }
        }
        for (iso, sha, cur) in writes {
            self.repo.update_ref_cas(&iso, &sha, cur.as_deref())?;
            self.isolated_writes.push(RefWrite {
                name: iso,
                new: sha,
                old: cur,
            });
        }
        if first_trust {
            // D20：首次信任的來源（經錨點或 TOFU），只記第一次。與信任點同一筆交易寫入：分開寫時中途失敗，
            // 之後就不再是首次，來源永遠補不回（r5 審查 I3）
            self.journal.record_trust_first(
                &self.project.project_id,
                payload.generation,
                m.digest(),
                &head,
                via_anchor,
            )?;
        } else {
            self.journal.record_trust(
                &self.project.project_id,
                payload.generation,
                m.digest(),
                &head,
            )?;
        }
        // D19：完整驗證並記錄信任點之後，才更新「最後確認的已發布狀態」（只供顯示）。
        // Push 成功後的讀回確認也走這裡，所以發布成功即前進。
        self.journal.record_published(
            &self.project.project_id,
            payload.generation,
            &head,
            &payload.target_refs,
        )?;
        let head_ref = self.repo.head_ref()?;
        let primary = bref(&self.primary_branch(head_ref.as_deref()));
        Ok(Fetched {
            storage_head: Some(head),
            published: payload.target_refs.get(&primary).cloned(),
            generation: Some(payload.generation),
            applied,
            refs: payload.target_refs.clone(),
        })
    }

    /// 驗密文 → 解密到隔離暫存 → 驗明文 → 比對 bundle 標頭 → bundle verify → fetch 到一次性 ref → 確認物件。
    fn apply_object(&mut self, head: &str, obj: &ObjectEntry) -> Res<()> {
        for p in &obj.prerequisites {
            if !self.repo.commit_exists(p)? {
                return Err(SyncError::MissingPrerequisite(p.clone()));
            }
        }
        let path = StoragePath::object(&self.project.project_id, &obj.object_id)?;
        let cipher = self.storage.read(head, &path)?.ok_or_else(|| {
            SyncError::TrustedStateMissing(format!("物件 {} 缺失", obj.object_id))
        })?;
        if cipher.len() as u64 != obj.ciphertext_len
            || amagi_crypto::sha256_hex(&cipher) != obj.ciphertext_sha256
        {
            return Err(SyncError::BundleMismatch(format!(
                "ciphertext digest mismatch：object {}",
                obj.object_id
            )));
        }
        let tmp = TempFile::new(&self.cfg.tmp_dir, "pull");
        let stats = {
            let out = File::create(&tmp.0).map_err(io)?;
            decrypt_stream(&cipher[..], out, self.device.identity(), obj.plaintext_len)?
        };
        if stats.plaintext.len != obj.plaintext_len
            || stats.plaintext.sha256 != obj.plaintext_sha256
        {
            return Err(SyncError::BundleMismatch(format!(
                "plaintext digest mismatch：object {}",
                obj.object_id
            )));
        }
        let hdr = read_bundle_header(&tmp.0)?;
        let want_refs: Vec<(String, String)> = obj
            .refs
            .iter()
            .map(|(r, s)| (s.clone(), r.clone()))
            .collect();
        let mut got_refs = hdr.refs.clone();
        got_refs.sort_by(|a, b| a.1.cmp(&b.1));
        let mut want_pre = obj.prerequisites.clone();
        want_pre.sort();
        let mut got_pre = hdr.prerequisites.clone();
        got_pre.sort();
        got_pre.dedup();
        if got_refs != want_refs || got_pre != want_pre {
            return Err(SyncError::BundleMismatch(
                "bundle 標頭的 refs 或 prerequisites 與 manifest 宣告不同".into(),
            ));
        }
        let bundle = tmp
            .0
            .to_str()
            .ok_or_else(|| SyncError::Io("暫存路徑非 Unicode".into()))?;
        self.repo.ok(&["bundle", "verify", "-q", bundle])?;
        let incoming: Vec<(String, &String, &String)> = obj
            .refs
            .iter()
            .map(|(r, s)| (format!("refs/amagi/incoming/{}", random_hex32()), r, s))
            .collect();
        let specs: Vec<String> = incoming
            .iter()
            .map(|(inc, r, _)| format!("{r}:{inc}"))
            .collect();
        let r = (|| -> Res<()> {
            let mut args = vec![
                "-c",
                "fetch.fsckObjects=true",
                "-c",
                "transfer.fsckObjects=true",
                "fetch",
                "--no-tags",
                "--no-write-fetch-head",
                "--no-auto-gc",
                bundle,
            ];
            args.extend(specs.iter().map(String::as_str));
            self.repo.ok(&args)?;
            for (inc, _, sha) in &incoming {
                if self.repo.ref_raw(inc)?.as_deref() != Some(sha.as_str()) {
                    return Err(SyncError::BundleMismatch(
                        "bundle 帶來的物件與 manifest 宣告不同".into(),
                    ));
                }
            }
            Ok(())
        })();
        // 一次性 ref 帶預期值清除；刪不掉的不吞掉，記入寫入紀錄，交給呼叫端再試或列名（r5 審查 I4）。
        // 這個資料夾若沒有正式登記（例如接錯資料夾），啟動恢復不會清它
        // 預期值取目前的值（bundle 與 manifest 不符時，一次性 ref 指向的不是宣告值，仍是本次寫的）
        for (inc, _, sha) in &incoming {
            let cur = match self.repo.ref_raw(inc) {
                Ok(None) => continue,
                Ok(Some(c)) => c,
                Err(_) => (*sha).clone(),
            };
            if self.repo.delete_ref_cas(inc, &cur).is_err() {
                self.isolated_writes.push(RefWrite {
                    name: inc.clone(),
                    new: cur,
                    old: None,
                });
            }
        }
        r
    }

    // ───────────── Status ─────────────

    pub fn status(&mut self) -> Res<StatusReport> {
        let fetched = self.fetch()?;
        // D20：待輪替以剛驗證過的最新 manifest 判定（與 Push 的 recipients_changed 同一依據）
        let rotation = match (&fetched.storage_head, fetched.generation) {
            (Some(h), Some(_)) => self.open_manifest_at(h)?.and_then(|m| self.rotation_of(&m)),
            _ => None,
        };
        let mut report = self.build_status(fetched, false)?;
        report.rotation = rotation;
        Ok(report)
    }

    /// 最新物件的收件者與本機可信清單（裝置＋復原金鑰）不同時回傳差異（D12、D20 決定 1）。
    fn rotation_of(&self, m: &VerifiedManifest) -> Option<Rotation> {
        let now: BTreeSet<String> = self.trust.device_ids().into_iter().collect();
        let last: BTreeSet<String> = m
            .payload()
            .objects
            .last()
            .map(sorted_recipients)
            .unwrap_or_default()
            .into_iter()
            .collect();
        if last == now {
            return None;
        }
        Some(Rotation {
            extra: last.difference(&now).cloned().collect(),
            missing: now.difference(&last).cloned().collect(),
        })
    }

    /// 離線狀態（D19）：**完全不碰 storage**（不 fetch、不讀鏡像）。本機狀態即時計算，
    /// 已發布值取自 journal 的「最後確認狀態」快取；從未確認過回傳 `None`。
    /// 快取中的 SHA 在本機物件庫找不到時，該 ref 的關係為 `None`（不報錯、也不當成相同）。
    /// 結果只供顯示，呼叫端須標記為「未確認」。
    pub fn status_cached(&mut self) -> Res<Option<CachedStatus>> {
        let Some(c) = self.journal.published_cache(&self.project.project_id)? else {
            return Ok(None);
        };
        let head_ref = self.repo.head_ref()?;
        let primary = bref(&self.primary_branch(head_ref.as_deref()));
        let fetched = Fetched {
            storage_head: Some(c.storage_head),
            published: c.refs.get(&primary).cloned(),
            generation: Some(c.generation),
            applied: 0,
            refs: c.refs,
        };
        Ok(Some(CachedStatus {
            report: self.build_status(fetched, true)?,
            confirmed_at: c.confirmed_at,
        }))
    }

    /// 最後確認已發布狀態的時間（Unix 秒；只讀 journal、不碰 storage）。從未確認過為 `None`。
    pub fn confirmed_at(&self) -> Res<Option<i64>> {
        Ok(self
            .journal
            .published_cache(&self.project.project_id)?
            .map(|c| c.confirmed_at))
    }

    /// 以已發布值（剛 Fetch 或快取）組出狀態。`verify_objects`：已發布 commit 不在本機時關係為 `None`。
    fn build_status(&self, fetched: Fetched, verify_objects: bool) -> Res<StatusReport> {
        let head = self.repo.head_ref()?;
        let primary = self.primary_branch(head.as_deref());
        let preflight = self.repo.preflight(&primary, &self.allow_refs())?;
        let classify = |l: &str, p: &str| -> Res<Option<Relation>> {
            if verify_objects && !self.repo.commit_exists(p)? {
                return Ok(None);
            }
            Ok(Some(self.repo.classify(l, p)?))
        };
        let relation = match (&preflight.local, &fetched.published) {
            (Some(l), Some(r)) => classify(l, r)?,
            _ => None,
        };
        let mut refs = vec![];
        for r in self.allow_refs() {
            let published = fetched.refs.get(&r).cloned();
            let (local, relation, conflict) = if is_tag(&r) {
                let local = self.repo.ref_raw(&r)?;
                let same = matches!((&local, &published), (Some(l), Some(p)) if l == p);
                let differ = local.is_some() && published.is_some() && !same;
                (local, same.then_some(Relation::Equal), differ)
            } else {
                let local = self.repo.rev_opt(&r)?;
                let rel = match (&local, &published) {
                    (Some(l), Some(p)) => classify(l, p)?,
                    _ => None,
                };
                (local, rel, false)
            };
            refs.push(RefStatus {
                name: r,
                local,
                published,
                relation,
                conflict,
            });
        }
        Ok(StatusReport {
            fetched,
            preflight,
            relation,
            refs,
            rotation: None,
        })
    }

    // ───────────── Push ─────────────

    /// `allow_dirty`：工作區有未提交變更時，使用者已明確確認只同步已提交內容（G05）。
    pub fn push(&mut self, allow_dirty: bool) -> Res<PushOutcome> {
        self.push_report(allow_dirty).map(|r| r.outcome)
    }

    /// 同 [`Self::push`]，另回傳逐 ref 明細（D18 決定 4）。
    pub fn push_report(&mut self, allow_dirty: bool) -> Res<PushReport> {
        if !self.can_sign {
            return Err(SyncError::Unsupported(
                "離線復原金鑰只能讀取與還原，不能發布；請先以復原後的資料配對新的裝置金鑰".into(),
            ));
        }
        let head = self.repo.head_ref()?;
        let primary = self.primary_branch(head.as_deref());
        let pf = self.repo.preflight(&primary, &self.allow_refs())?;
        if !pf.unsupported.is_empty() {
            return Err(SyncError::Unsupported(pf.unsupported.join("；")));
        }
        if pf.dirty && !allow_dirty {
            return Ok(PushReport {
                outcome: PushOutcome::RefusedDirty,
                refs: vec![],
            });
        }
        let op = uuid::Uuid::new_v4().to_string();
        self.journal
            .begin_op(&op, &self.project.project_id, OpKind::Push)?;
        let result = self.push_attempts(&op);
        let (state, detail) = match &result {
            Ok(PushReport {
                outcome: PushOutcome::Published { .. } | PushOutcome::NothingToPush,
                ..
            }) => (Some(OpState::Succeeded), None),
            Ok(other) => (Some(OpState::Failed), Some(format!("{:?}", other.outcome))),
            Err(SyncError::PublishUnknown { .. }) => (None, None),
            Err(e) => (Some(OpState::Failed), Some(e.to_string())),
        };
        if let Some(s) = state {
            self.journal.finish_op(&op, s, detail.as_deref())?;
        }
        result
    }

    fn push_attempts(&mut self, op: &str) -> Res<PushReport> {
        let mut rejections = vec![];
        let mut last_refs = vec![];
        for attempt in 1..=MAX_PUSH_ATTEMPTS {
            let f = self.fetch()?;
            let prev = match &f.storage_head {
                Some(h) => self.open_manifest_at(h)?,
                None => None,
            };
            let plan = match self.plan(op, &f, prev.as_ref())? {
                Planned::Nothing(report) => return Ok(report),
                Planned::Ready(p) => p,
            };
            self.journal.mark_publishing(
                op,
                plan.prepared.base(),
                plan.prepared.commit(),
                plan.generation,
            )?;
            if attempt == 1 {
                if let Some(h) = self.before_publish.as_mut() {
                    h().map_err(SyncError::Unexpected)?;
                }
            }
            match self.storage.publish_prepared(&plan.prepared) {
                Ok(PublishOutcome::Published { .. }) => {
                    // 遠端已寫入：之後任何確認失敗都只能記為「結果未知」，不得記為失敗
                    if let Err(e) = self.confirm_published(plan.prepared.commit()) {
                        let detail = format!("推送已被遠端接受，但讀回確認失敗：{e}");
                        return Err(self.mark_unknown(op, detail));
                    }
                    return Ok(PushReport {
                        outcome: PushOutcome::Published {
                            generation: plan.generation,
                            checkpoint: plan.checkpoint,
                            attempts: attempt,
                        },
                        refs: plan.refs,
                    });
                }
                Ok(PublishOutcome::Rejected { reason }) => {
                    rejections.push(reason);
                    last_refs = plan.refs;
                }
                Err(e) => {
                    return Err(self.mark_unknown(op, e.to_string()));
                }
            }
        }
        Ok(PushReport {
            outcome: PushOutcome::GaveUp { rejections },
            refs: last_refs,
        })
    }

    /// 發布結果不確定（或已成功但未確認）時呼叫：盡力記為 Unknown，但**不論是否寫入成功**
    /// 都回傳 `PublishUnknown`，讓外層不會把它改記為 Failed。寫入失敗時操作仍停在
    /// 已持久化的 publishing（含 planned commit），`recover` 仍可查證。
    fn mark_unknown(&self, op: &str, detail: String) -> SyncError {
        let detail = match self.journal.finish_op(op, OpState::Unknown, Some(&detail)) {
            Ok(()) => detail,
            Err(je) => format!(
                "{detail}；另：記錄「結果未知」失敗（{je}），操作仍為 publishing，可由 recover 查證"
            ),
        };
        SyncError::PublishUnknown {
            operation_id: op.to_string(),
            detail,
        }
    }

    /// 發布後讀回：遠端歷史須包含我方 commit（允許其後已有合法的後繼發布）。
    fn confirm_published(&mut self, commit: &str) -> Res<()> {
        let after = self.fetch()?;
        let head = after
            .storage_head
            .ok_or_else(|| SyncError::Unexpected("發布後讀不到 storage head".into()))?;
        if !self.storage.contains(&head, commit)? {
            return Err(SyncError::Unexpected(
                "遠端歷史不含我方發布的 commit".into(),
            ));
        }
        Ok(())
    }

    /// `commit` 是否為 `tips` 中任一個的祖先（含相同）。
    fn in_any(&self, commit: &str, tips: &[String]) -> Res<bool> {
        for t in tips {
            if self.repo.is_ancestor(commit, t)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn related_any(&self, commit: &str, tips: &[String]) -> Res<bool> {
        for t in tips {
            if self.repo.related(commit, t)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 無可發布 ref 時的彙總結果（單分支專案與 M1 相同）。
    fn push_aggregate(refs: &[RefPush]) -> PushOutcome {
        for r in refs {
            match &r.result {
                RefPushResult::Behind(n) => return PushOutcome::RefusedBehind(*n),
                RefPushResult::Diverged(a, b) => return PushOutcome::RefusedDiverged(*a, *b),
                RefPushResult::Unrelated => return PushOutcome::RefusedUnrelated,
                RefPushResult::TagConflict { .. } => return PushOutcome::RefusedTagConflict,
                RefPushResult::TagNotInPublishedHistory => {
                    return PushOutcome::RefusedTagUnpublishable
                }
                RefPushResult::CheckpointBlocked(v) => {
                    return PushOutcome::RefusedCheckpointBlocked(v.clone())
                }
                _ => {}
            }
        }
        let any_branch = refs.iter().any(|r| {
            r.name.starts_with("refs/heads/")
                && !matches!(
                    r.result,
                    RefPushResult::NotPresent | RefPushResult::MissingLocal
                )
        });
        if any_branch {
            PushOutcome::NothingToPush
        } else {
            PushOutcome::RefusedUnborn
        }
    }

    /// 逐 ref 判定 → 決定增量或 checkpoint → 建 bundle、加密、組 manifest、`prepare`。
    fn plan(&mut self, op: &str, f: &Fetched, prev: Option<&VerifiedManifest>) -> Res<Planned> {
        let published = &f.refs;
        let order = self.allow_refs();
        let mut results: BTreeMap<String, RefPushResult> = BTreeMap::new();
        // 可發布的 ref → 本機值（tag 為原始物件 SHA）
        let mut cand: BTreeMap<String, String> = BTreeMap::new();
        // 本次發布後各分支的已發布 tip（判斷 tag 是否在已發布歷史內）
        let mut post_tips: Vec<String> = vec![];
        for b in &self.branches {
            let r = bref(b);
            let local = self.repo.rev_opt(&r)?;
            let res = match (local, published.get(&r)) {
                (None, None) => RefPushResult::NotPresent,
                (None, Some(p)) => {
                    post_tips.push(p.clone());
                    RefPushResult::MissingLocal
                }
                (Some(l), None) => {
                    post_tips.push(l.clone());
                    cand.insert(r.clone(), l.clone());
                    RefPushResult::Published { from: None, to: l }
                }
                (Some(l), Some(p)) => match self.repo.classify(&l, p)? {
                    Relation::Equal => {
                        post_tips.push(p.clone());
                        RefPushResult::UpToDate
                    }
                    Relation::Ahead(_) => {
                        post_tips.push(l.clone());
                        cand.insert(r.clone(), l.clone());
                        RefPushResult::Published {
                            from: Some(p.clone()),
                            to: l,
                        }
                    }
                    Relation::Behind(n) => {
                        post_tips.push(p.clone());
                        RefPushResult::Behind(n)
                    }
                    Relation::Diverged(a, c) => {
                        post_tips.push(p.clone());
                        RefPushResult::Diverged(a, c)
                    }
                    Relation::Unrelated => {
                        post_tips.push(p.clone());
                        RefPushResult::Unrelated
                    }
                },
            };
            results.insert(r, res);
        }
        for t in &self.tags {
            let r = tref(t);
            let local = self.repo.ref_raw(&r)?;
            let res = match (local, published.get(&r)) {
                (None, None) => RefPushResult::NotPresent,
                (None, Some(_)) => RefPushResult::MissingLocal,
                (Some(l), Some(p)) if l == *p => RefPushResult::UpToDate,
                (Some(l), Some(p)) => RefPushResult::TagConflict {
                    local: l,
                    published: p.clone(),
                },
                (Some(l), None) => {
                    let ok = match self.repo.rev_opt(&r)? {
                        Some(c) => self.in_any(&c, &post_tips)?,
                        None => false,
                    };
                    if ok {
                        cand.insert(r.clone(), l.clone());
                        RefPushResult::Published { from: None, to: l }
                    } else {
                        RefPushResult::TagNotInPublishedHistory
                    }
                }
            };
            results.insert(r, res);
        }
        let report = |results: &BTreeMap<String, RefPushResult>| -> Vec<RefPush> {
            order
                .iter()
                .map(|r| RefPush {
                    name: r.clone(),
                    result: results[r].clone(),
                })
                .collect()
        };

        let recipients_now = self.trust.device_ids();
        // D12：可信裝置集合與上一個物件的收件者不同 → 須發布完整 checkpoint（即使沒有新 commit）
        let recipients_changed = prev.is_some_and(|m| {
            m.payload().objects.last().map(sorted_recipients).as_ref() != Some(&recipients_now)
        });
        if cand.is_empty() && !recipients_changed {
            let refs = report(&results);
            return Ok(Planned::Nothing(PushReport {
                outcome: Self::push_aggregate(&refs),
                refs,
            }));
        }

        // 已發布歷史的 tip（tag 剝殼到 commit）
        let mut pub_commits: Vec<String> = vec![];
        for (r, sha) in published {
            let c = self
                .repo
                .rev_opt(sha)?
                .ok_or_else(|| SyncError::Unexpected(format!("已發布的 {r} 無法解析為 commit")))?;
            if !pub_commits.contains(&c) {
                pub_commits.push(c);
            }
        }
        // 增量時：tip 已在已發布歷史內者走指標型 bundle（ref → commit）；
        // 指標型而 commit 為 root、或與已發布歷史無共同祖先者，需退回 checkpoint（D18 決定 6）
        let mut covered: BTreeMap<String, String> = BTreeMap::new();
        let mut fallback: Vec<String> = vec![];
        if prev.is_some() {
            for (r, l) in &cand {
                let c = self
                    .repo
                    .rev_opt(l)?
                    .ok_or_else(|| SyncError::Unexpected(format!("{r} 無法解析為 commit")))?;
                if self.in_any(&c, &pub_commits)? {
                    if self.repo.parents(&c)?.is_empty() {
                        fallback.push(r.clone());
                    } else {
                        covered.insert(r.clone(), c);
                    }
                } else if !self.related_any(&c, &pub_commits)? {
                    fallback.push(r.clone());
                }
            }
        }
        let forced = prev.is_none() || recipients_changed;
        let mut checkpoint = forced || !fallback.is_empty();
        if checkpoint && prev.is_some() {
            // D18 決定 7：checkpoint 須帶齊全部已發布 ref，且名稱取自本機 ref
            let blockers: Vec<String> = published
                .keys()
                .filter(|r| {
                    !matches!(
                        results.get(*r),
                        Some(RefPushResult::UpToDate | RefPushResult::Published { .. })
                    )
                })
                .cloned()
                .collect();
            if !blockers.is_empty() {
                if forced {
                    for r in cand.keys() {
                        results.insert(
                            r.clone(),
                            RefPushResult::CheckpointBlocked(blockers.clone()),
                        );
                    }
                    return Ok(Planned::Nothing(PushReport {
                        outcome: PushOutcome::RefusedCheckpointBlocked(blockers),
                        refs: report(&results),
                    }));
                }
                // 只有需要退回 checkpoint 的 ref 受阻：略過它們，其餘照常增量發布
                for r in &fallback {
                    results.insert(
                        r.clone(),
                        RefPushResult::CheckpointBlocked(blockers.clone()),
                    );
                    cand.remove(r);
                }
                checkpoint = false;
                if cand.is_empty() {
                    let refs = report(&results);
                    return Ok(Planned::Nothing(PushReport {
                        outcome: Self::push_aggregate(&refs),
                        refs,
                    }));
                }
            }
        }

        let recipients = self.trust.recipients()?;
        let mut entries: Vec<(ObjectEntry, Vec<u8>)> = vec![];
        let target_refs: BTreeMap<String, String> = if checkpoint {
            let mut refs = published.clone();
            refs.extend(cand.iter().map(|(k, v)| (k.clone(), v.clone())));
            entries.push(self.make_bundle(
                ObjectKind::Full,
                &[],
                &refs,
                &recipients_now,
                &recipients,
            )?);
            refs
        } else {
            let normal: BTreeMap<String, String> = cand
                .iter()
                .filter(|(r, _)| !covered.contains_key(*r))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !normal.is_empty() {
                let excl: Vec<String> = pub_commits.iter().map(|c| format!("^{c}")).collect();
                let e = self.make_bundle(
                    ObjectKind::Incremental,
                    &excl,
                    &normal,
                    &recipients_now,
                    &recipients,
                )?;
                for p in &e.0.prerequisites {
                    if !self.in_any(p, &pub_commits)? {
                        return Err(SyncError::BundleMismatch(format!(
                            "prerequisite {p} 不在已發布歷史內"
                        )));
                    }
                }
                entries.push(e);
            }
            // 指標型：同一 commit 的 ref 一組，排除該 commit 的 parents（只帶該 commit 與 tag 物件）
            let mut groups: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
            for (r, c) in &covered {
                groups
                    .entry(c.clone())
                    .or_default()
                    .insert(r.clone(), cand[r].clone());
            }
            for (c, refs) in &groups {
                let parents = self.repo.parents(c)?;
                let excl: Vec<String> = parents.iter().map(|p| format!("^{p}")).collect();
                let e = self.make_bundle(
                    ObjectKind::Incremental,
                    &excl,
                    refs,
                    &recipients_now,
                    &recipients,
                )?;
                if e.0.prerequisites.iter().any(|p| !parents.contains(p)) {
                    return Err(SyncError::BundleMismatch(
                        "指標型 bundle 的 prerequisites 不是該 commit 的 parents".into(),
                    ));
                }
                entries.push(e);
            }
            let mut t = prev
                .map(|m| m.payload().target_refs.clone())
                .unwrap_or_default();
            t.extend(cand.iter().map(|(k, v)| (k.clone(), v.clone())));
            t
        };

        let (generation, previous, mut objects) = match prev {
            Some(m) => (
                m.payload().generation + 1,
                Some(m.digest().to_string()),
                if checkpoint {
                    vec![]
                } else {
                    m.payload().objects.clone()
                },
            ),
            None => (1, None, vec![]),
        };
        let mut files = vec![];
        for (e, cipher) in entries {
            files.push((
                StoragePath::object(&self.project.project_id, &e.object_id)?,
                cipher,
            ));
            objects.push(e);
        }
        let payload = ManifestPayload {
            schema_version: SCHEMA_VERSION,
            project_id: self.project.project_id.clone(),
            generation,
            previous_manifest_digest: previous,
            objects,
            target_refs,
            device_id: self.device.device_id().to_string(),
            operation_id: op.to_string(),
            created_at: now_secs(),
            // 沿用上一代的名稱：各裝置的資料夾名可能不同，避免每次發布互相改名；
            // 上一代沒有名稱（首次發布，或由舊版程式發布）時取本機的資料夾名
            project_name: prev
                .and_then(|m| m.payload().project_name.clone())
                .or_else(|| folder_name(&self.project.repo_path)),
        };
        let (envelope, _digest) =
            seal(&payload, self.device.device_id(), self.device.signing_key())?;
        let manifest_cipher = encrypt_bytes(&envelope, &recipients)?;
        files.push((self.manifest_path()?, manifest_cipher));
        let prepared = self.storage.prepare(f.storage_head.as_deref(), &files)?;
        Ok(Planned::Ready(ReadyPlan {
            prepared,
            generation,
            checkpoint,
            refs: report(&results),
        }))
    }

    /// 建一個 bundle 並加密：`excl` 為排除項（`^<sha>`），`refs` 為須帶的 ref → 本機值。
    /// bundle 標頭的 ref 集合須與 `refs` 完全相同（Git 略過任何 ref 即停止）。
    fn make_bundle(
        &self,
        kind: ObjectKind,
        excl: &[String],
        refs: &BTreeMap<String, String>,
        recipients_now: &[String],
        recipients: &[AgeRecipient],
    ) -> Res<(ObjectEntry, Vec<u8>)> {
        let tmp = TempFile::new(&self.cfg.tmp_dir, "push");
        let bundle = tmp
            .0
            .to_str()
            .ok_or_else(|| SyncError::Io("暫存路徑非 Unicode".into()))?;
        let mut args = vec!["bundle", "create", "-q", bundle];
        args.extend(excl.iter().map(String::as_str));
        args.extend(refs.keys().map(String::as_str));
        self.repo.ok(&args)?;
        let len = std::fs::metadata(&tmp.0).map_err(io)?.len();
        if len > self.cfg.max_bundle_bytes {
            return Err(SyncError::Unsupported(format!(
                "bundle {len} 位元組超過上限 {}（T05）",
                self.cfg.max_bundle_bytes
            )));
        }
        let hdr = read_bundle_header(&tmp.0)?;
        let want: Vec<(String, String)> =
            refs.iter().map(|(r, s)| (s.clone(), r.clone())).collect();
        let mut got = hdr.refs.clone();
        got.sort_by(|a, b| a.1.cmp(&b.1));
        if got != want {
            return Err(SyncError::BundleMismatch("bundle 內含非預期 refs".into()));
        }
        match kind {
            ObjectKind::Full if !hdr.prerequisites.is_empty() => {
                return Err(SyncError::BundleMismatch(
                    "完整 bundle 不應有 prerequisites".into(),
                ))
            }
            ObjectKind::Incremental if hdr.prerequisites.is_empty() => {
                return Err(SyncError::BundleMismatch(
                    "增量 bundle 缺少 prerequisites".into(),
                ))
            }
            _ => {}
        }
        let mut prereqs = hdr.prerequisites.clone();
        prereqs.sort();
        prereqs.dedup();
        let mut cipher = Vec::new();
        let stats = encrypt_stream(File::open(&tmp.0).map_err(io)?, &mut cipher, recipients)?;
        let entry = ObjectEntry {
            object_id: random_hex32(),
            kind,
            ciphertext_sha256: stats.ciphertext.sha256,
            ciphertext_len: stats.ciphertext.len,
            plaintext_sha256: stats.plaintext.sha256,
            plaintext_len: stats.plaintext.len,
            prerequisites: prereqs,
            refs: refs.clone(),
            recipients: recipients_now.to_vec(),
        };
        Ok((entry, cipher))
    }

    // ───────────── Pull ─────────────

    pub fn pull(&mut self) -> Res<PullOutcome> {
        self.pull_report().map(|r| r.outcome)
    }

    /// 同 [`Self::pull`]，另回傳逐 ref 明細（D18 決定 8）。
    pub fn pull_report(&mut self) -> Res<PullReport> {
        let head = self.repo.head_ref()?;
        let primary = self.primary_branch(head.as_deref());
        let pf = self.repo.preflight(&primary, &self.allow_refs())?;
        if !pf.unsupported.is_empty() {
            return Err(SyncError::Unsupported(pf.unsupported.join("；")));
        }
        let op = uuid::Uuid::new_v4().to_string();
        self.journal
            .begin_op(&op, &self.project.project_id, OpKind::Pull)?;
        let result = self.pull_inner(&pf);
        let (state, detail) = match &result {
            Ok(r) if r.outcome.is_refusal() => (OpState::Failed, Some(format!("{:?}", r.outcome))),
            Ok(_) => (OpState::Succeeded, None),
            Err(e) => (OpState::Failed, Some(e.to_string())),
        };
        self.journal.finish_op(&op, state, detail.as_deref())?;
        result
    }

    fn pull_inner(&mut self, pf: &Preflight) -> Res<PullReport> {
        let f = self.fetch()?;
        if f.refs.is_empty() {
            return Ok(PullReport {
                outcome: PullOutcome::NothingPublished,
                refs: vec![],
            });
        }
        let head = pf.head.clone();
        // 其他 worktree checkout 中的分支（本 worktree 的 HEAD 另行處理）
        let mut elsewhere = self.repo.worktree_branches()?;
        if let Some(h) = &head {
            elsewhere.remove(h);
        }
        let mut refs = vec![];
        for b in self.branches.clone() {
            let r = bref(&b);
            let Some(p) = f.refs.get(&r) else {
                continue;
            };
            let result = if head.as_deref() == Some(r.as_str()) {
                self.pull_checked_out(&b, p, pf.dirty)?
            } else {
                self.pull_other_branch(&b, p, elsewhere.contains(&r))?
            };
            refs.push(RefPull { name: r, result });
        }
        for t in self.tags.clone() {
            let r = tref(&t);
            let Some(p) = f.refs.get(&r) else {
                continue;
            };
            let result = match self.repo.ref_raw(&r)? {
                None => {
                    self.repo.update_ref_cas(&r, p, None)?;
                    RefPullResult::Created(p.clone())
                }
                Some(l) if l == *p => RefPullResult::UpToDate,
                Some(l) => RefPullResult::TagConflict {
                    local: l,
                    published: p.clone(),
                },
            };
            refs.push(RefPull { name: r, result });
        }
        let outcome = self.pull_aggregate(head.as_deref(), &refs);
        Ok(PullReport { outcome, refs })
    }

    /// 目前 checkout 的分支：工作區乾淨且 behind 時寫安全 ref 後 `merge --ff-only`（M1 行為）。
    fn pull_checked_out(&self, branch: &str, remote: &str, dirty: bool) -> Res<RefPullResult> {
        let Some(local) = self.repo.rev_opt(&bref(branch))? else {
            // 分支尚未誕生（新裝置）
            if dirty {
                return Ok(RefPullResult::RefusedDirty);
            }
            self.fast_forward(branch, remote)?;
            return Ok(RefPullResult::Created(remote.to_string()));
        };
        Ok(match self.repo.classify(&local, remote)? {
            Relation::Equal => RefPullResult::UpToDate,
            Relation::Ahead(n) => RefPullResult::LocalAhead(n),
            Relation::Diverged(a, b) => RefPullResult::Diverged(a, b),
            Relation::Unrelated => RefPullResult::Unrelated,
            Relation::Behind(_) => {
                if dirty {
                    return Ok(RefPullResult::RefusedDirty);
                }
                self.write_safety(branch, &local)?;
                self.fast_forward(branch, remote)?;
                RefPullResult::FastForwarded {
                    from: local,
                    to: remote.to_string(),
                }
            }
        })
    }

    /// 非 checkout 的分支：不碰工作區，寫安全 ref 後以帶舊值的 `update-ref` 快轉；本機沒有就建立。
    /// 被其他 worktree checkout 者拒絕（`update-ref` 不會擋，須自行檢查；CAS 前一刻重查、CAS 後複查，見內文）。
    fn pull_other_branch(
        &mut self,
        branch: &str,
        remote: &str,
        elsewhere: bool,
    ) -> Res<RefPullResult> {
        let r = bref(branch);
        let Some(local) = self.repo.rev_opt(&r)? else {
            // 建立前一刻同樣重查 checkout 狀態（例如期間有人以 --orphan 切到此分支名）
            if elsewhere || self.checked_out_now(&r)? {
                return Ok(RefPullResult::CheckedOutElsewhere);
            }
            self.repo.update_ref_cas(&r, remote, None)?;
            return Ok(RefPullResult::Created(remote.to_string()));
        };
        Ok(match self.repo.classify(&local, remote)? {
            Relation::Equal => RefPullResult::UpToDate,
            Relation::Ahead(n) => RefPullResult::LocalAhead(n),
            Relation::Diverged(a, b) => RefPullResult::Diverged(a, b),
            Relation::Unrelated => RefPullResult::Unrelated,
            Relation::Behind(_) => {
                if elsewhere {
                    return Ok(RefPullResult::CheckedOutElsewhere);
                }
                self.write_safety(branch, &local)?;
                if let Some(mut h) = self.before_ref_update.take() {
                    h().map_err(SyncError::Unexpected)?;
                }
                // R3：CAS 只保護 OID，不保護 checkout 狀態。開頭取得的 worktree 集合可能已過時
                // （使用者以原生 Git／SourceTree 切到此分支、OID 不變），故在 CAS 前一刻重新讀取；
                // 已被 checkout 即改回拒絕，不更新 ref（否則 HEAD 前進、index／工作區仍舊）。
                if self.checked_out_now(&r)? {
                    return Ok(RefPullResult::CheckedOutElsewhere);
                }
                // 帶舊值：判定之後本機 ref 若被改動（例如使用者另開工具提交），update-ref 失敗、不覆寫
                self.repo.update_ref_cas(&r, remote, Some(&local))?;
                if let Some(mut h) = self.after_ref_update.take() {
                    h().map_err(SyncError::Unexpected)?;
                }
                if self.repo.rev_opt(&r)?.as_deref() != Some(remote) {
                    return Err(SyncError::Unexpected(format!("快轉後 {r} 未指向目標")));
                }
                // 已知限制：重查與 CAS 之間仍有極短的時間差（Amagi 的鎖管不到原生 Git）。
                // CAS 後再查一次；此時才發現被切入者不回報一般成功，改回 AdvancedWorktreeStale，
                // 由 CLI／批次標為需要處理（請使用者確認無未提交變更後 reset --hard 或重新 checkout）。
                if self.checked_out_now(&r)? {
                    return Ok(RefPullResult::AdvancedWorktreeStale {
                        from: local,
                        to: remote.to_string(),
                    });
                }
                RefPullResult::FastForwarded {
                    from: local,
                    to: remote.to_string(),
                }
            }
        })
    }

    /// 此刻 `full_ref` 是否被任一 worktree（含本工作區的 HEAD）checkout。即時讀取，不用 Pull 開頭的快照。
    fn checked_out_now(&self, full_ref: &str) -> Res<bool> {
        if self.repo.head_ref()?.as_deref() == Some(full_ref) {
            return Ok(true);
        }
        Ok(self.repo.worktree_branches()?.contains(full_ref))
    }

    fn write_safety(&self, branch: &str, local: &str) -> Res<()> {
        let safety = format!("refs/amagi/safety/{branch}");
        self.repo.ok(&["update-ref", &safety, local])?;
        Ok(())
    }

    /// 彙總：主要分支（HEAD 所在的已發布分支；單分支專案為該分支）的結果優先；
    /// 其餘 ref 有受阻者回報 `PartiallyRefused`，主要分支無變化而其餘有更新者回報 `RefsUpdated`。
    fn pull_aggregate(&self, head: Option<&str>, refs: &[RefPull]) -> PullOutcome {
        let primary: Option<&RefPull> = match head {
            Some(h) if refs.iter().any(|r| r.name == h) => refs.iter().find(|r| r.name == h),
            _ if self.branches.len() == 1 => {
                let only = bref(&self.branches[0]);
                refs.iter().find(|r| r.name == only)
            }
            _ => None,
        };
        let map = |r: &RefPull| -> PullOutcome {
            match &r.result {
                RefPullResult::Created(p) => PullOutcome::Initialized(p.clone()),
                RefPullResult::UpToDate => PullOutcome::UpToDate,
                RefPullResult::FastForwarded { from, to } => PullOutcome::FastForwarded {
                    from: from.clone(),
                    to: to.clone(),
                },
                RefPullResult::LocalAhead(n) => PullOutcome::LocalAhead(*n),
                RefPullResult::Diverged(a, b) => PullOutcome::RefusedDiverged(*a, *b),
                RefPullResult::Unrelated => PullOutcome::RefusedUnrelated,
                RefPullResult::RefusedDirty => PullOutcome::RefusedDirty,
                RefPullResult::CheckedOutElsewhere => PullOutcome::RefusedCheckedOutElsewhere,
                RefPullResult::AdvancedWorktreeStale { .. } | RefPullResult::TagConflict { .. } => {
                    PullOutcome::PartiallyRefused(vec![r.name.clone()])
                }
            }
        };
        let primary_name = primary.map(|p| p.name.as_str());
        if let Some(p) = primary {
            let o = map(p);
            if o.is_refusal() {
                return o;
            }
        }
        let others = refs
            .iter()
            .filter(|r| Some(r.name.as_str()) != primary_name);
        let refused: Vec<String> = others
            .clone()
            .filter(|r| r.result.is_refusal())
            .map(|r| r.name.clone())
            .collect();
        if !refused.is_empty() {
            return PullOutcome::PartiallyRefused(refused);
        }
        let changed: Vec<String> = others
            .filter(|r| r.result.is_change())
            .map(|r| r.name.clone())
            .collect();
        match primary.map(map) {
            Some(PullOutcome::UpToDate | PullOutcome::LocalAhead(_)) if !changed.is_empty() => {
                PullOutcome::RefsUpdated(changed)
            }
            Some(o) => o,
            None if changed.is_empty() => PullOutcome::UpToDate,
            None => PullOutcome::RefsUpdated(changed),
        }
    }

    fn fast_forward(&self, branch: &str, target: &str) -> Res<()> {
        self.repo
            .ok(&["merge", "--ff-only", "--no-edit", "--quiet", target])?;
        let now = self.repo.rev_opt(&bref(branch))?;
        if now.as_deref() != Some(target) {
            return Err(SyncError::Unexpected(
                "fast-forward 後分支未指向目標".into(),
            ));
        }
        Ok(())
    }

    // ───────────── 已撤銷簽署者的版本（D20 決定 8） ─────────────

    /// 只讀檢視：列出信任點之後各版本的 generation、digest、簽署者與是否已撤銷，以及最新版本的 ref。
    /// **不寫任何同步狀態**：不寫專案 repo 的 ref、信任點、storage head 記錄、快取、操作紀錄
    /// （僅保管庫本機鏡像的追蹤 ref 會隨取得遠端而前進，與其他讀取相同）。
    pub fn inspect_revoked(&mut self) -> Res<RevokedInspection> {
        let (t, chain) = self.revoked_walk()?;
        let pid = self.project.project_id.clone();
        let mut versions = vec![];
        for (commit, m) in &chain {
            versions.push(VersionInfo {
                generation: m.payload().generation,
                digest: m.digest().to_string(),
                signer: m.payload().device_id.clone(),
                signer_revoked: self.trust.revoked.contains_key(&m.payload().device_id),
                accepted: self.journal.is_revoked_accepted(&pid, m.digest())?,
                storage_commit: commit.clone(),
            });
        }
        let revoked_count = versions.iter().filter(|v| v.signer_revoked).count();
        Ok(RevokedInspection {
            trusted_generation: t.generation,
            trusted_digest: t.manifest_digest,
            latest_refs: chain
                .last()
                .map(|(_, m)| m.payload().target_refs.clone())
                .unwrap_or_default(),
            versions,
            revoked_count,
        })
    }

    /// 明確接受已撤銷裝置簽署的版本，**只到** `digest` 為止：`digest` 須為信任點之後、鏈上某一版本的完整 digest；
    /// 記錄自信任點之後到該版本為止（鏈上連續）的每一代，並寫一筆操作紀錄。其後由已撤銷裝置簽署的版本仍被拒絕。
    /// 不自動 Fetch／Pull。
    pub fn accept_revoked(&mut self, digest: &str) -> Res<AcceptedRevoked> {
        let full = digest.len() == 64
            && digest
                .bytes()
                .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
        if !full {
            return Err(SyncError::Unsupported(
                "須輸入完整的 manifest digest（64 位小寫十六進位）".into(),
            ));
        }
        let (t, chain) = self.revoked_walk()?;
        let pos = chain
            .iter()
            .position(|(_, m)| m.digest() == digest)
            .ok_or_else(|| {
                SyncError::Unsupported("此 digest 不在信任點之後的 manifest 鏈上".into())
            })?;
        let range = &chain[..=pos];
        if !range
            .iter()
            .any(|(_, m)| self.trust.revoked.contains_key(&m.payload().device_id))
        {
            return Err(SyncError::Unsupported(
                "信任點到此版本之間沒有由已撤銷裝置簽署的版本，不需接受".into(),
            ));
        }
        let versions: Vec<(u64, String)> = range
            .iter()
            .map(|(_, m)| (m.payload().generation, m.digest().to_string()))
            .collect();
        let generation = versions[pos].0;
        let op = uuid::Uuid::new_v4().to_string();
        let detail = format!(
            "接受已撤銷裝置簽署的版本：信任點第 {} 代之後到第 {generation} 代（digest {digest}），共 {} 代",
            t.generation,
            versions.len()
        );
        self.journal
            .accept_revoked(&self.project.project_id, &op, &versions, &detail)?;
        Ok(AcceptedRevoked {
            operation_id: op,
            generation,
            digest: digest.to_string(),
            versions: versions.len(),
        })
    }

    /// 自信任點起列出到目前 storage head 為止的 manifest 鏈（由舊到新），逐代檢查鏈接與 ref 規則；
    /// 不套用 D16 已撤銷簽署者限制。只讀（不寫 journal）。沒有信任點即拒絕。
    fn revoked_walk(&self) -> Res<(TrustState, Vec<(String, VerifiedManifest)>)> {
        let pid = self.project.project_id.clone();
        let t = self.journal.trust(&pid)?.ok_or_else(|| {
            SyncError::Unsupported(
                "本機沒有此專案的信任點；已撤銷簽署者版本的檢視與接受須自信任點起算".into(),
            )
        })?;
        let sid = self.project.storage_id.clone();
        let row = self
            .journal
            .storage(&sid)?
            .ok_or_else(|| SyncError::NotRegistered(format!("storage {sid}")))?;
        let head = self.storage.fetch_head()?.ok_or_else(|| {
            SyncError::TrustedStateMissing("storage 分支曾驗證過，但遠端已不存在".into())
        })?;
        for known in row.last_verified_head.iter().chain([&t.storage_head]) {
            if *known != head && !self.storage.contains(&head, known)? {
                return Err(SyncError::StorageRewound);
            }
        }
        let base = self
            .open_manifest_unchecked(&t.storage_head)?
            .ok_or_else(|| SyncError::TrustedStateMissing("信任點的 manifest 缺失".into()))?;
        if base.digest() != t.manifest_digest {
            return Err(CryptoError::BrokenChain("信任點的 manifest 與本機記錄不符".into()).into());
        }
        let mut commits =
            self.storage
                .versions_of(&head, &self.manifest_path()?, Some(&t.storage_head))?;
        commits.reverse();
        let (mut pg, mut pd) = (t.generation, t.manifest_digest.clone());
        let mut prev = base.payload().clone();
        let mut chain = vec![];
        for c in commits {
            let m = self
                .open_manifest_unchecked(&c)?
                .ok_or_else(|| SyncError::TrustedStateMissing("中間版本的 manifest 缺失".into()))?;
            check_follows(&pid, pg, &pd, &m)?;
            check_refs_follow(&prev, m.payload())?;
            pg = m.payload().generation;
            pd = m.digest().to_string();
            prev = m.payload().clone();
            chain.push((c, m));
        }
        Ok((t, chain))
    }

    // ───────────── 恢復與還原 ─────────────

    /// 啟動恢復：清理一次性 ref 與暫存檔，並查證本專案未定案的操作（T03、T04）。
    pub fn recover(&mut self) -> Res<Vec<Recovered>> {
        self.storage.cleanup()?;
        if self.repo.path().exists() {
            self.repo.cleanup_incoming()?;
        }
        cleanup_temp(&self.cfg.tmp_dir)?;
        let pending: Vec<_> = self
            .journal
            .unfinished_ops()?
            .into_iter()
            .filter(|o| o.project_id == self.project.project_id)
            .collect();
        if pending.is_empty() {
            return Ok(vec![]);
        }
        let head = self.storage.fetch_head()?;
        let mut out = vec![];
        for op in pending {
            let landed = match (&op.planned_commit, &head) {
                (Some(c), Some(h)) => self.storage.contains(h, c)?,
                // 從未記下 planned commit：推送前就中斷，確定未發布
                (None, _) => false,
                // 遠端分支消失：無法查證，維持未定案
                (Some(_), None) => {
                    out.push(Recovered {
                        operation_id: op.operation_id,
                        state: OpState::Unknown,
                    });
                    continue;
                }
            };
            let state = if landed {
                OpState::Succeeded
            } else {
                OpState::Failed
            };
            let detail = if landed {
                "恢復查證：遠端已含 planned commit"
            } else {
                "恢復查證：遠端未含 planned commit，未發布"
            };
            self.journal
                .finish_op(&op.operation_id, state, Some(detail))?;
            out.push(Recovered {
                operation_id: op.operation_id,
                state,
            });
        }
        Ok(out)
    }

    /// 新裝置還原：allowlist 只有一個分支時以它為 checkout；多個分支時須以
    /// [`Self::restore_new_on`] 指定。
    pub fn restore_new(&mut self) -> Res<PullOutcome> {
        let [b] = self.branches.as_slice() else {
            return Err(SyncError::Unsupported(
                "已登記多個分支，請指定還原後要 checkout 的分支".into(),
            ));
        };
        let b = b.clone();
        self.restore_new_on(&b)
    }

    /// 新裝置還原（G01、D13）：在隔離目錄重建並驗證後，才放到登記的專案路徑。
    /// 專案路徑必須不存在或為空目錄；不會覆蓋任何既有內容。
    /// manifest 的 ref 集合併入本機 allowlist（D18 決定 9）；`checkout` 須在其中。
    pub fn restore_new_on(&mut self, checkout: &str) -> Res<PullOutcome> {
        validate_branch_name(checkout).map_err(|e| SyncError::Unsupported(e.to_string()))?;
        let target = PathBuf::from(&self.project.repo_path);
        if target.exists() {
            let empty = std::fs::read_dir(&target).map_err(io)?.next().is_none();
            if !empty {
                return Err(SyncError::TargetExists(target));
            }
        }
        let parent = target
            .parent()
            .ok_or_else(|| SyncError::Io("專案路徑沒有上層目錄".into()))?;
        // 先讀出已發布的 ref 集合（已驗簽），併入 allowlist（只在記憶體；還原成功後才寫入 journal）
        let published: BTreeMap<String, String> = match self.sync_storage_head()? {
            Some(h) => self
                .open_manifest_raw(&h)?
                .map(|m| m.payload().target_refs.clone())
                .unwrap_or_default(),
            None => BTreeMap::new(),
        };
        if !published.is_empty() && !published.contains_key(&bref(checkout)) {
            return Err(SyncError::ManifestMismatch(format!(
                "指定 checkout 的分支 {checkout} 不在已發布的 ref 中"
            )));
        }
        let mut branches: BTreeSet<String> = self.branches.iter().cloned().collect();
        let mut tags: BTreeSet<String> = self.tags.iter().cloned().collect();
        for r in published.keys() {
            if let Some(b) = r.strip_prefix("refs/heads/") {
                branches.insert(b.to_string());
            } else if let Some(t) = r.strip_prefix("refs/tags/") {
                tags.insert(t.to_string());
            }
        }
        let branches: Vec<String> = branches.into_iter().collect();
        let tags: Vec<String> = tags.into_iter().collect();
        {
            let b: Vec<&str> = branches.iter().map(String::as_str).collect();
            let t: Vec<&str> = tags.iter().map(String::as_str).collect();
            validate_allowlist(&b, &t)?;
        }
        self.branches = branches;
        self.tags = tags;

        let staging = parent.join(format!(".amagi-restore-{}", random_hex32()));
        let staging_s = staging
            .to_str()
            .ok_or_else(|| SyncError::Io("路徑非 Unicode".into()))?
            .to_string();
        self.repo
            .git()
            .run_ok(parent, &["init", "-q", "-b", checkout, &staging_s])?;
        self.repo.set_path(&staging);
        let result = (|| -> Res<PullOutcome> {
            let pf = self.repo.preflight(checkout, &self.allow_refs())?;
            let report = self.pull_inner(&pf)?;
            let all_created = report
                .refs
                .iter()
                .all(|r| matches!(r.result, RefPullResult::Created(_)));
            if !matches!(report.outcome, PullOutcome::Initialized(_)) || !all_created {
                return Err(SyncError::Unexpected(format!(
                    "還原未完成：{:?}",
                    report.outcome
                )));
            }
            self.repo
                .ok(&["fsck", "--full", "--strict", "--no-progress"])?;
            Ok(report.outcome)
        })();
        self.repo.set_path(&target);
        let o = result?;
        if target.exists() {
            std::fs::remove_dir(&target).map_err(io)?;
        }
        std::fs::rename(&staging, &target).map_err(io)?;
        let b: Vec<&str> = self.branches.iter().map(String::as_str).collect();
        let t: Vec<&str> = self.tags.iter().map(String::as_str).collect();
        self.journal
            .set_allowlist(&self.project.project_id, &b, &t)?;
        Ok(o)
    }
}

/// 刪除暫存目錄中本程式留下的暫存檔。回傳刪除數量。
pub fn cleanup_temp(dir: &Path) -> Res<usize> {
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Ok(0);
    };
    for e in rd.flatten() {
        if e.file_name().to_string_lossy().starts_with(TEMP_PREFIX)
            && std::fs::remove_file(e.path()).is_ok()
        {
            n += 1;
        }
    }
    Ok(n)
}
