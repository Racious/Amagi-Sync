//! Amagi Sync 應用服務層。
//!
//! CLI 與桌面程式都只透過 [`Service`] 操作：資料目錄、設定檔、journal、金鑰與同步引擎的組裝都集中在此，
//! 所有會寫入的動作都在同一把 [`SyncLock`] 之下進行（UI 與 CLI 不會同時同步）。
//!
//! - 本層只回傳型別化結果，不負責文字呈現；文字與 exit code 由各介面自行決定。
//! - 可序列化的 DTO（[`dto`]）供桌面程式使用；含祕密的結果（[`RecoveryKey`]）刻意不實作 `Serialize`。
//! - 多分支／tag（D18）：`project_add_refs` 登記、`allowlist_edit` 增刪；`push_report`／`pull_report`
//!   附逐 ref 明細（`push`／`pull` 的彙總結果對單分支專案與 M1 相同）。
//! - 離線狀態與批次（D19）：`status_view` 只在連不上保管庫且有快取時回 `Stale`；`batch_plan`／`batch_run`
//!   整批只取一次鎖、逐專案依序執行、單一專案失敗不中止其餘。
//! - 裝置生命週期（D20）：`rotation_overview`／`rotate`（沿用批次結果型別）、信任清單檔
//!   `trust_export`／`trust_import`（整份驗證通過才寫入）、`revoked_inspect`／`revoked_accept`；
//!   解密失敗且原因為「未加密給本機」時回 [`ServiceError::NotRecipient`]（以錯誤型別判定，不比對字串）。
//! - 保管庫 Private 驗證（S09；[`visibility`]）：`push`／`push_report`／`batch_run`（Push）／`rotate`
//!   在發布前檢查一次（整批只查一次），不是 `Local`／`Private` 即回 [`ServiceError::StorageNotPrivate`]，
//!   不呼叫引擎、不改任何狀態。Fetch／Pull／status／批次計畫不檢查。
//! - 信任名單自動同步（D21；[`trust_sync`]）：連網操作開始前先讀取並合併其他裝置放在保管庫的信任清單檔，
//!   會發布或取回的操作（Push／Pull／批次執行／輪替／還原）每次都同步；唯讀查詢（status／Fetch／
//!   批次計畫／輪替預告）在短間隔內不重複。本機的信任清單檔只在發布類操作（Push／批次 Push／輪替）、
//!   撤銷裝置與手動同步時發布——讀取類動作維持「不發布、不檢查可見性」（S09）。同步失敗不影響操作本身。
//! - 邀請碼（D21；[`invite`]）：`invite` 替新裝置產生金鑰、輪替全部專案、把邀請包發布到保管庫並回傳邀請碼；
//!   `join` 讓全新的資料目錄以保管庫位址＋邀請碼完成初始化、取得金鑰與信任清單；`invite_cancel` 取消邀請。
//! - 可取回專案清單（D21；[`available`]）：`available_projects` 列出保管庫內本機解得開的專案與名稱。

pub mod available;
pub mod dto;
pub mod invite;
pub mod trust_sync;
pub mod visibility;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use amagi_crypto::{open_trust_bundle, CryptoError, DevicePublic, DeviceSecret, ProjectAnchor};
use amagi_git_adapter::{validate_remote_url, ConfigPolicy, Git, GitExe};
use amagi_journal::{
    Journal, JournalError, Operation, ProjectRow, StorageRow, SyncLock, TrustAnchor,
};
use amagi_keystore::KeyStore;
use amagi_storage_git::GitStorage;
use amagi_sync_core::{
    cleanup_temp, AcceptedRevoked, Engine, EngineConfig, Fetched, PullOutcome, PullReport,
    PushOutcome, PushReport, Recovered, RefPullResult, RefPushResult, RefStatus, Relation,
    RevokedInspection, Rotation, StatusReport, SyncError, TrustSet, DEFAULT_MAX_BUNDLE_BYTES,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroizing;

pub use amagi_journal::{TrustEvent, TrustEventKind};
pub use available::{AvailableProject, AvailableProjects};
pub use dto::{BatchEvent, BatchKind, BatchStatus, DeviceEntry, DeviceRole};
pub use invite::{
    InviteCancelled, InviteCreated, InviteInfo, Joined, CLAIM_SETTLE_SECS, INVITE_TTL_SECS,
};
pub use trust_sync::{IgnoredTrustFile, TrustSyncReport, TRUST_SYNC_INTERVAL_SECS};
pub use visibility::{
    classify_storage_url, GitHubApiProbe, GitHubRepo, ProbeResult, StorageLocation,
    StorageVisibility, VisibilityProbe,
};

/// 另一個操作持有互斥鎖時的訊息。
pub const BUSY: &str = "另一個 Amagi Sync 操作正在進行（UI 或 CLI），請稍後再試";

/// 保管庫內容尚未加密給本機時的訊息（D20 決定 10）。
pub const NOT_RECIPIENT: &str =
    "此專案尚未加密給本機；請在已配對的裝置上執行輪替（amagi-sync device rotate）後再試";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ServiceError {
    /// 另一個操作（UI 或 CLI）正持有互斥鎖
    #[error("{BUSY}")]
    Busy,
    /// 保管庫內容未加密給本機金鑰（新裝置尚未被輪替；D20 決定 10）
    #[error("{NOT_RECIPIENT}")]
    NotRecipient,
    /// 保管庫未確認為 Private（公開或無法確認；S09）：已停止發布，未呼叫引擎、未做任何變更
    #[error("保管庫未確認為 Private，已停止發布（未做任何變更）：{0}")]
    StorageNotPrivate(String),
    /// 其餘錯誤；訊息已經過下層遮罩，可直接顯示
    #[error("{0}")]
    Failed(String),
}

pub type Res<T> = Result<T, ServiceError>;

fn fail<E: std::fmt::Display>(e: E) -> ServiceError {
    ServiceError::Failed(e.to_string())
}

fn msg(s: &str) -> ServiceError {
    ServiceError::Failed(s.to_string())
}

/// 同步引擎錯誤的轉換：「未加密給本機」以錯誤型別判定為 [`ServiceError::NotRecipient`]，其餘照舊。
fn sync_fail(e: SyncError) -> ServiceError {
    match e {
        SyncError::Crypto(CryptoError::NotARecipient) => ServiceError::NotRecipient,
        other => fail(other),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// 不含祕密的本機設定（`config.json`）。
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    git_path: PathBuf,
    storage_id: Option<String>,
}

/// `init` 的結果。
#[derive(Debug, Clone, Serialize)]
pub struct InitInfo {
    pub device_id: String,
    pub fingerprint: String,
    pub git_path: PathBuf,
    pub git_version: String,
    pub data_dir: PathBuf,
}

/// 離線復原金鑰。祕密只在建立當下取得一次，不寫入本機；刻意不實作 `Serialize`。
pub struct RecoveryKey {
    pub recovery_id: String,
    pub fingerprint: String,
    pub secret: Zeroizing<String>,
}

/// 新登記的專案。
#[derive(Debug, Clone, Serialize)]
pub struct ProjectAdded {
    pub project_id: String,
    pub repo: PathBuf,
    /// 第一個分支（單分支時即為該分支；沿用 M1 欄位）
    pub branch: String,
    /// allowlist：分支（依輸入順序）
    pub branches: Vec<String>,
    /// allowlist：tag（依輸入順序）
    pub tags: Vec<String>,
    /// 接上既有資料夾後補查保管庫狀態失敗時的說明（登記已完成；下次連線查詢狀態時會補上；r4 審查 H2）。
    /// 一般登記恆為 `None`。
    pub status_note: Option<String>,
}

/// allowlist 變更（新機以外的增刪；D18）。
#[derive(Debug, Clone, Default)]
pub struct AllowlistEdit {
    pub add_branches: Vec<String>,
    pub remove_branches: Vec<String>,
    pub add_tags: Vec<String>,
    pub remove_tags: Vec<String>,
}

/// 供顯示的狀態（D19）。`Stale` 的已發布值為最後確認狀態，一律呈現為「未確認」。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusView {
    /// 剛連網確認；`confirmed_at` 為本次寫入的確認時間（尚未發布時為 `None`）
    Fresh {
        report: StatusReport,
        confirmed_at: Option<i64>,
    },
    /// 連不上保管庫，改以最後確認狀態顯示
    Stale {
        report: StatusReport,
        confirmed_at: i64,
        reason: String,
    },
}

/// 批次計畫中單一專案的預告。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanAction {
    Run,
    Skip(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchPlanItem {
    pub repo: PathBuf,
    /// 路徑未登記時為 `None`
    pub project_id: Option<String>,
    pub action: PlanAction,
}

/// 批次計畫：只是預告，執行時不信任計畫、各動作自行重新檢查（D19）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchPlan {
    pub kind: BatchKind,
    pub items: Vec<BatchPlanItem>,
}

/// 批次中單一專案的實際結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchOutcome {
    Push(PushReport),
    Pull(PullReport),
    Fetch(Fetched),
    /// 輪替：此專案不需輪替（或尚未發布），未執行 Push（D20）
    NoRotationNeeded,
    /// 錯誤訊息（已遮罩）
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchItem {
    pub repo: PathBuf,
    pub project_id: Option<String>,
    pub status: BatchStatus,
    pub outcome: BatchOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchResult {
    pub kind: BatchKind,
    pub items: Vec<BatchItem>,
    /// 沒有任何 partial／refused／failed 時才為真
    pub all_ok: bool,
    /// 這次操作開始前另外發布了本機的信任清單檔（獨立的發布，與各專案的結果無關；r2 審查 F6）
    pub trust_published: bool,
}

/// Push 逐 ref 結果中屬於「被略過或被拒」者。
fn push_ref_blocked(r: &RefPushResult) -> bool {
    matches!(
        r,
        RefPushResult::Behind(_)
            | RefPushResult::Diverged(..)
            | RefPushResult::Unrelated
            | RefPushResult::TagConflict { .. }
            | RefPushResult::TagNotInPublishedHistory
            | RefPushResult::CheckpointBlocked(_)
    )
}

/// 批次結果分類（D19 決定 6）。
fn batch_status(o: &BatchOutcome) -> BatchStatus {
    match o {
        BatchOutcome::Push(r) => match &r.outcome {
            PushOutcome::Published { .. } if r.refs.iter().any(|x| push_ref_blocked(&x.result)) => {
                BatchStatus::Partial
            }
            PushOutcome::Published { .. } => BatchStatus::Succeeded,
            PushOutcome::NothingToPush => BatchStatus::Unchanged,
            _ => BatchStatus::Refused,
        },
        BatchOutcome::Pull(r) => {
            if r.outcome == PullOutcome::NothingPublished {
                return BatchStatus::Skipped;
            }
            let changed = matches!(
                r.outcome,
                PullOutcome::Initialized(_)
                    | PullOutcome::FastForwarded { .. }
                    | PullOutcome::RefsUpdated(_)
            ) || r.refs.iter().any(|x| {
                matches!(
                    x.result,
                    RefPullResult::Created(_)
                        | RefPullResult::FastForwarded { .. }
                        | RefPullResult::AdvancedWorktreeStale { .. }
                )
            });
            let refused = matches!(
                r.outcome,
                PullOutcome::RefusedDiverged(..)
                    | PullOutcome::RefusedUnrelated
                    | PullOutcome::RefusedDirty
                    | PullOutcome::RefusedNotOnBranch
                    | PullOutcome::RefusedCheckedOutElsewhere
                    | PullOutcome::PartiallyRefused(_)
            ) || r.refs.iter().any(|x| {
                matches!(
                    x.result,
                    RefPullResult::Diverged(..)
                        | RefPullResult::Unrelated
                        | RefPullResult::RefusedDirty
                        | RefPullResult::CheckedOutElsewhere
                        // 已前進但工作區未同步：需要使用者處理，不得算成功（R3）
                        | RefPullResult::AdvancedWorktreeStale { .. }
                        | RefPullResult::TagConflict { .. }
                )
            });
            match (changed, refused) {
                (true, true) => BatchStatus::Partial,
                (false, true) => BatchStatus::Refused,
                (true, false) => BatchStatus::Succeeded,
                (false, false) => BatchStatus::Unchanged,
            }
        }
        BatchOutcome::Fetch(f) if f.generation.is_none() => BatchStatus::Skipped,
        BatchOutcome::Fetch(_) => BatchStatus::Succeeded,
        BatchOutcome::NoRotationNeeded => BatchStatus::Unchanged,
        BatchOutcome::Error(_) => BatchStatus::Failed,
    }
}

/// 單一專案的輪替預告（D20 決定 2）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotationState {
    /// 待輪替；列出多出與缺少的收件者
    Needed(Rotation),
    /// 收件者與本機可信清單相同
    NotNeeded,
    /// 尚未發布，無需輪替
    Unpublished,
    /// 無法取得狀態（已遮罩）
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RotationItem {
    pub repo: PathBuf,
    /// 路徑未登記時為 `None`
    pub project_id: Option<String>,
    pub state: RotationState,
    /// 輪替時會一併發布本機領先（或尚未發布）的 ref
    pub publishes_local: Vec<String>,
    /// 會擋住完整 checkpoint 的已發布 ref（本機沒有、落後、分歧、無共同歷史或 tag 不同；D18 決定 7）
    pub blocked: Vec<String>,
}

/// 由狀態預估輪替時會一併發布與會受阻的 ref（只是預告，實際以 Push 為準）。
fn rotation_item_refs(s: &StatusReport) -> (Vec<String>, Vec<String>) {
    let mut publishes = vec![];
    let mut blocked = vec![];
    for r in &s.refs {
        match (&r.local, &r.published) {
            (Some(_), None) => publishes.push(r.name.clone()),
            (_, Some(_)) => match r.relation {
                Some(Relation::Equal) => {}
                Some(Relation::Ahead(_)) => publishes.push(r.name.clone()),
                _ => blocked.push(r.name.clone()),
            },
            (None, None) => {}
        }
    }
    (publishes, blocked)
}

/// 信任清單檔匯出結果。`bytes` 為檔案內容（只含公開資訊）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustExport {
    pub bytes: Vec<u8>,
    pub storage_url: Option<String>,
    /// 帶有錨點的專案數（有信任點者）
    pub projects: usize,
    /// 已登記但尚無信任點、因此未列入的專案
    pub skipped_projects: Vec<String>,
}

/// 信任清單檔匯入結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustImported {
    pub signer_device_id: String,
    pub signer_fingerprint: String,
    pub devices: usize,
    pub recovery: usize,
    pub revoked: usize,
    /// 清單列為可信、但本機已撤銷而維持撤銷的裝置
    pub kept_revoked: Vec<String>,
    /// 本次新加入本機可信清單的裝置與復原金鑰（合併規則：只增不減）
    pub added: Vec<String>,
    /// 本機原本信任、因清單列為撤銷而移入已撤銷的裝置（撤銷單調）
    pub newly_revoked: Vec<String>,
    /// 新增或前進的錨點數
    pub anchors_written: usize,
    /// 本次寫入的保管庫 URL（本機原本未設定時）
    pub storage_url_set: Option<String>,
}

/// 由連網狀態預告批次動作（只是預告）。
fn plan_action(kind: BatchKind, s: &StatusReport, allow_dirty: bool) -> PlanAction {
    if !s.preflight.unsupported.is_empty() {
        return PlanAction::Skip(format!(
            "專案狀態不支援同步：{}",
            s.preflight.unsupported.join("；")
        ));
    }
    let any = |f: &dyn Fn(&RefStatus) -> bool| s.refs.iter().any(f);
    let rel = |r: &RefStatus, f: fn(&Relation) -> bool| r.relation.as_ref().is_some_and(f);
    let blocked_reason = || {
        if any(&|r| rel(r, |x| matches!(x, Relation::Diverged(..)))) {
            "版本分歧，需以 SourceTree 合併後再同步".to_string()
        } else if any(&|r| rel(r, |x| matches!(x, Relation::Unrelated))) {
            "本機與已發布版本沒有共同歷史".to_string()
        } else if any(&|r| r.conflict) {
            "本機 tag 與已發布值不同".to_string()
        } else {
            "已是最新".to_string()
        }
    };
    match kind {
        BatchKind::Fetch => PlanAction::Run,
        BatchKind::Push => {
            if s.preflight.dirty && !allow_dirty {
                return PlanAction::Skip(
                    "工作區有未提交變更（只同步已提交內容；確認後請加 --allow-dirty）".into(),
                );
            }
            let publishable = any(&|r| match (&r.local, &r.published) {
                (Some(_), None) => true,
                _ => rel(r, |x| matches!(x, Relation::Ahead(_))),
            });
            if publishable {
                PlanAction::Run
            } else if s.refs.iter().all(|r| r.local.is_none()) {
                PlanAction::Skip("選定分支尚未有任何 commit".into())
            } else if any(&|r| rel(r, |x| matches!(x, Relation::Behind(_)))) {
                PlanAction::Skip("本機落後已發布版本，請先 Pull".into())
            } else {
                PlanAction::Skip(blocked_reason())
            }
        }
        BatchKind::Pull => {
            if s.fetched.refs.is_empty() {
                return PlanAction::Skip("此專案尚未發布".into());
            }
            let pullable = any(&|r| {
                r.published.is_some()
                    && (r.local.is_none() || rel(r, |x| matches!(x, Relation::Behind(_))))
            });
            if pullable {
                PlanAction::Run
            } else {
                PlanAction::Skip(blocked_reason())
            }
        }
    }
}

/// 應用服務。持有資料目錄位置；每次呼叫各自開啟 journal 與取得鎖，不跨呼叫保留狀態。
pub struct Service {
    dir: PathBuf,
    /// 保管庫可見性的 HTTP 探測（S09）；預設為未登入查 GitHub API
    probe: Arc<dyn VisibilityProbe>,
    /// 唯讀操作的信任名單同步最短間隔（秒；D21）
    trust_sync_interval: u64,
    /// 最近一次發布類操作開始前，是否另外發布了本機的信任清單檔（r1 審查 R7）
    trust_published: std::sync::atomic::AtomicBool,
    /// 測試用：接上既有資料夾驗證完成、還原或正式登記之前呼叫一次（重現其他操作同時改動該資料夾）
    attach_probe: std::sync::Mutex<Option<AttachProbe>>,
    /// 測試用：信任名單同步每一輪整理完邀請之後呼叫；回傳 `Some` 即讓那次同步以錯誤結束
    tidy_fault: std::sync::Mutex<Option<TidyFault>>,
}

/// [`Service::with_tidy_fault`] 的掛鉤：回傳 `Some(原因)` 即讓那次同步出錯。
pub type TidyFault = Box<dyn FnMut() -> Option<String> + Send>;

/// [`Service::with_attach_probe`] 的掛鉤：參數為接上的資料夾。
pub type AttachProbe = Box<dyn FnOnce(&Path) + Send>;

/// 絕對化並正規化路徑（`\\?\` 長路徑前綴改回一般寫法，見 [`plain_path`]）。
///
/// 取「最深一層已存在的上層」的 canonical，再接回其餘尚不存在的部分（照輸入的寫法）：已存在的上層
/// 不論以短檔名（`RUNNER~1`）或不同大小寫寫成，都得到同一個結果。還原到新資料夾時先登記、後以登記的
/// 寫法建立，若只在存在時才取 canonical，登記與之後的查詢會對不上。
pub fn normalize(p: &Path) -> Res<PathBuf> {
    // Windows 上 `absolute` 也會解掉 `.` 與 `..`（不碰檔案系統）
    let abs = std::path::absolute(p).map_err(fail)?;
    let mut rest = vec![];
    let mut cur = abs.as_path();
    let c = loop {
        if cur.exists() {
            let mut c = std::fs::canonicalize(cur).map_err(fail)?;
            c.extend(rest.iter().rev());
            break c;
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                cur = parent;
            }
            // 連根都不存在（例如不存在的磁碟機）：維持絕對化的結果
            _ => break abs.clone(),
        }
    };
    Ok(PathBuf::from(plain_path(&c.to_string_lossy())))
}

/// `canonicalize` 的 `\\?\` 前綴改回一般寫法，結果仍為絕對路徑：`\\?\C:\…` → `C:\…`、
/// `\\?\UNC\server\share\…` → `\\server\share\…`；其他形式（如 `\\?\Volume{…}`）沒有對應的一般寫法，維持原樣。
fn plain_path(s: &str) -> String {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
        _ => s.to_string(),
    }
}

impl Service {
    /// `dir` 省略時使用 `%LOCALAPPDATA%\AmagiSync`；必須為絕對路徑。
    pub fn new(dir: Option<PathBuf>) -> Res<Service> {
        let dir = match dir {
            Some(d) => d,
            None => std::env::var_os("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("AmagiSync"))
                .ok_or_else(|| msg("找不到 LOCALAPPDATA，請以 --data-dir 指定資料目錄"))?,
        };
        if !dir.is_absolute() {
            return Err(msg("資料目錄須為絕對路徑"));
        }
        Ok(Service {
            dir,
            probe: Arc::new(GitHubApiProbe::default()),
            trust_sync_interval: TRUST_SYNC_INTERVAL_SECS,
            trust_published: std::sync::atomic::AtomicBool::new(false),
            attach_probe: std::sync::Mutex::new(None),
            tidy_fault: std::sync::Mutex::new(None),
        })
    }

    /// 最近一次 Push／輪替開始前，是否另外發布了本機的信任清單檔；讀取後歸零。
    ///
    /// 信任清單檔是獨立於專案的發布（r1 審查 R7）：即使緊接著的 Push 被拒或失敗，它也已經寫入保管庫。
    /// 介面據此向使用者交代，避免「Push 被拒卻多了一筆發布」看起來像異常。
    pub fn take_trust_published(&self) -> bool {
        self.trust_published
            .swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// 測試用：下一次接上既有資料夾時，在驗證完成、還原或正式登記之前呼叫一次 `probe`
    /// （重現其他操作同時改動該資料夾、或正式登記寫入失敗；r4 審查 H1）。
    pub fn with_attach_probe(self, probe: AttachProbe) -> Service {
        if let Ok(mut p) = self.attach_probe.lock() {
            *p = Some(probe);
        }
        self
    }

    pub(crate) fn take_attach_probe(&self) -> Option<AttachProbe> {
        self.attach_probe.lock().ok().and_then(|mut p| p.take())
    }

    /// 測試用：之後每一輪信任名單同步整理完邀請時呼叫 `fault`；回傳 `Some` 即讓那次同步出錯
    /// （重現「已在本機結案邀請，之後的步驟才失敗」；r5 審查 I2）。
    pub fn with_tidy_fault(self, fault: TidyFault) -> Service {
        if let Ok(mut f) = self.tidy_fault.lock() {
            *f = Some(fault);
        }
        self
    }

    pub(crate) fn tidy_fault(&self) -> Option<String> {
        self.tidy_fault
            .lock()
            .ok()
            .and_then(|mut f| f.as_mut().and_then(|f| f()))
    }

    /// 調整唯讀操作的信任名單同步最短間隔（測試用；0 表示每次都同步）。
    pub fn with_trust_sync_interval(mut self, secs: u64) -> Service {
        self.trust_sync_interval = secs;
        self
    }

    /// 改用指定的可見性探測（測試以假探測取代，不連外網）。
    pub fn with_probe(mut self, probe: Arc<dyn VisibilityProbe>) -> Service {
        self.probe = probe;
        self
    }

    pub fn data_dir(&self) -> &Path {
        &self.dir
    }

    /// 此資料目錄是否已初始化（存在設定檔）。
    pub fn is_initialized(&self) -> bool {
        self.config_path().exists()
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }
    fn db(&self) -> PathBuf {
        self.dir.join("amagi.db")
    }
    fn keys(&self) -> KeyStore {
        KeyStore::new(&self.dir.join("keys"))
    }
    fn tmp(&self) -> PathBuf {
        self.dir.join("tmp")
    }
    fn no_hooks(&self) -> PathBuf {
        self.dir.join("no-hooks")
    }
    fn mirror(&self, storage_id: &str) -> PathBuf {
        self.dir.join("mirrors").join(format!("{storage_id}.git"))
    }

    /// 取得 UI 與 CLI 共用的互斥鎖；已被持有時回 [`ServiceError::Busy`]。
    pub fn lock(&self) -> Res<SyncLock> {
        SyncLock::try_acquire(&self.dir.join("amagi.lock")).map_err(|e| match e {
            JournalError::Busy => ServiceError::Busy,
            other => fail(other),
        })
    }

    fn load_config(&self) -> Res<Config> {
        let bytes = std::fs::read(self.config_path())
            .map_err(|_| msg("尚未初始化，請先執行 amagi-sync init"))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| ServiceError::Failed(format!("config.json 格式錯誤：{e}")))
    }

    fn save_config(&self, c: &Config) -> Res<()> {
        let tmp = self.dir.join("config.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(c).map_err(fail)?).map_err(fail)?;
        std::fs::rename(&tmp, self.config_path()).map_err(fail)
    }

    fn git(&self, c: &Config) -> Res<Git> {
        let exe = GitExe::at(&c.git_path).map_err(fail)?;
        Ok(Git::new(exe, ConfigPolicy::Inherit))
    }

    fn journal(&self) -> Res<Journal> {
        Journal::open(&self.db()).map_err(fail)
    }

    fn storage_id(cfg: &Config) -> Res<String> {
        cfg.storage_id.clone().ok_or_else(|| msg("尚未設定保管庫"))
    }

    // ───────────── 初始化、裝置 ─────────────

    /// 產生裝置金鑰、建立資料庫、固定 Git 執行檔路徑。不覆蓋既有設定與金鑰。
    pub fn init(&self, git: Option<PathBuf>) -> Res<InitInfo> {
        std::fs::create_dir_all(&self.dir).map_err(fail)?;
        let _lock = self.lock()?;
        if self.config_path().exists() {
            return Err(msg("此資料目錄已初始化；不會覆蓋既有設定與金鑰"));
        }
        let exe = match git {
            Some(p) => GitExe::at(p),
            None => GitExe::discover(),
        }
        .map_err(fail)?;
        // 以邀請碼加入到一半又改走「第一台電腦」：已在保管庫領取的加入不可丟（那把金鑰已被其他裝置信任）；
        // 曾送出領取而結果未確認者先向保管庫核對；從未送出者直接作廢
        if let Some(p) = self.keys().join_pending().map_err(fail)? {
            self.drop_unfinished_join(&exe, p)?;
        }
        for d in [self.tmp(), self.no_hooks(), self.dir.join("mirrors")] {
            std::fs::create_dir_all(d).map_err(fail)?;
        }
        let public = self.keys().init_device().map_err(fail)?;
        Journal::open(&self.db()).map_err(fail)?;
        self.save_config(&Config {
            git_path: exe.path().to_path_buf(),
            storage_id: None,
        })?;
        Ok(InitInfo {
            fingerprint: public.fingerprint(),
            device_id: public.device_id,
            git_path: exe.path().to_path_buf(),
            git_version: exe.version().to_string(),
            data_dir: self.dir.clone(),
        })
    }

    /// 本機裝置的公開資訊（可交給另一台裝置配對）。
    pub fn device_public(&self) -> Res<DevicePublic> {
        Ok(self.keys().load_device().map_err(fail)?.public())
    }

    /// 加入對方裝置；`confirmed_fingerprint` 須為在對方裝置上看到的指紋。
    pub fn device_add(&self, public_json: &[u8], confirmed_fingerprint: &str) -> Res<String> {
        let _lock = self.lock()?;
        let p: DevicePublic = serde_json::from_slice(public_json)
            .map_err(|e| ServiceError::Failed(format!("裝置檔格式錯誤：{e}")))?;
        self.keys()
            .add_device(&p, confirmed_fingerprint)
            .map_err(fail)?;
        Ok(p.device_id)
    }

    /// 可信裝置、復原金鑰與已撤銷裝置。
    pub fn device_list(&self) -> Res<Vec<DeviceEntry>> {
        let ks = self.keys();
        let me = ks.load_device().map_err(fail)?;
        let t = ks.load_trust().map_err(fail)?;
        let row = |d: &DevicePublic, role: DeviceRole| DeviceEntry {
            device_id: d.device_id.clone(),
            fingerprint: d.fingerprint(),
            role,
            this_device: d.device_id == me.device_id(),
        };
        Ok(t.devices
            .iter()
            .map(|d| row(d, DeviceRole::Device))
            .chain(t.recovery.iter().map(|d| row(d, DeviceRole::Recovery)))
            .chain(t.revoked.iter().map(|d| row(d, DeviceRole::Revoked)))
            .collect())
    }

    /// 撤銷裝置：之後的發布不再加密給它。
    /// 撤銷後隨即嘗試發布本機的信任清單檔，讓其他裝置得知（D21）；離線或保管庫未確認為 Private 時
    /// 延後到下次發布類操作，不影響撤銷本身。
    pub fn device_revoke(&self, device_id: &str) -> Res<()> {
        let _lock = self.lock()?;
        self.keys().revoke_device(device_id).map_err(fail)?;
        self.trust_sync_quiet(true, true);
        Ok(())
    }

    /// 產生離線復原金鑰；祕密只在回傳值中出現一次，不寫入本機。
    pub fn create_recovery_key(&self) -> Res<RecoveryKey> {
        let _lock = self.lock()?;
        let (p, secret) = self.keys().create_recovery_key().map_err(fail)?;
        Ok(RecoveryKey {
            fingerprint: p.fingerprint(),
            recovery_id: p.device_id,
            secret,
        })
    }

    // ───────────── 保管庫、專案 ─────────────

    /// 設定保管庫遠端 URL（不得含帳密或參數）。M1 每台裝置只支援一個保管庫。
    pub fn storage_add(&self, url: &str) -> Res<String> {
        validate_remote_url(url).map_err(fail)?;
        let _lock = self.lock()?;
        self.storage_add_locked(url)
    }

    /// 同 [`Self::storage_add`]，呼叫端須已持有鎖並已驗證 URL。
    ///
    /// 冪等（M2 r1 審查 R2）：先寫 SQLite 的 storage 列、再寫 config，兩者不在同一交易。若上次在寫 config
    /// 時中斷，留下同 URL 的 storage 列，本次沿用其 id（連同其已驗證 head）再寫 config，而不是撞 UNIQUE。
    /// 只在 config 尚未設定保管庫時適用；已設定者（不論 URL 是否相同）仍照舊拒絕。
    fn storage_add_locked(&self, url: &str) -> Res<String> {
        let mut cfg = self.load_config()?;
        if cfg.storage_id.is_some() {
            return Err(msg("M1 每台裝置只支援一個保管庫，已設定"));
        }
        let j = self.journal()?;
        let id = match j.storage_by_url(url).map_err(fail)? {
            Some(row) => row.storage_id,
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                j.add_storage(&id, url, &self.mirror(&id)).map_err(fail)?;
                id
            }
        };
        cfg.storage_id = Some(id.clone());
        self.save_config(&cfg)?;
        Ok(id)
    }

    /// 保管庫設定與最後驗證的 head（不連網）。
    pub fn storage_info(&self) -> Res<StorageRow> {
        let id = Self::storage_id(&self.load_config()?)?;
        self.journal()?
            .storage(&id)
            .map_err(fail)?
            .ok_or_else(|| msg("保管庫資料遺失"))
    }

    /// 保管庫可見性（S09；連網）。規則見 [`visibility`]：本機路徑為 `Local`；GitHub 先未登入查 API，
    /// 404 時再以既有 Git 認證 `ls-remote` 確認；其他主機與任何無法確認的情況為 `Unconfirmed`。
    pub fn storage_visibility(&self) -> Res<StorageVisibility> {
        let _lock = self.lock()?;
        self.storage_visibility_locked()
    }

    /// 同 [`Self::storage_visibility`]，呼叫端須已持有鎖。
    fn storage_visibility_locked(&self) -> Res<StorageVisibility> {
        let cfg = self.load_config()?;
        let sid = Self::storage_id(&cfg)?;
        let row = self
            .journal()?
            .storage(&sid)
            .map_err(fail)?
            .ok_or_else(|| msg("保管庫資料遺失"))?;
        Ok(self.visibility_of(&row.url, Path::new(&row.mirror_path), self.git(&cfg)))
    }

    /// 指定保管庫位址的可見性。`git` 與 `mirror` 只在 GitHub 回「看不到」時用來確認以本機認證確實可存取。
    /// 以邀請碼加入時尚未寫入設定檔，領取前以此確認（D21，r1 審查 R4）。
    pub(crate) fn visibility_of(
        &self,
        url: &str,
        mirror: &Path,
        git: Res<Git>,
    ) -> StorageVisibility {
        let gh = match classify_storage_url(url) {
            StorageLocation::Local => return StorageVisibility::Local,
            StorageLocation::Other => return StorageVisibility::Unconfirmed(
                "保管庫不是可辨識的 GitHub repository URL（v1 只支援 GitHub Private repository）"
                    .into(),
            ),
            StorageLocation::GitHub(gh) => gh,
        };
        match self.probe.probe(&gh) {
            ProbeResult::Public => StorageVisibility::Public,
            ProbeResult::Indeterminate(why) => StorageVisibility::Unconfirmed(format!(
                "無法向 GitHub 確認 repository 是否公開：{why}"
            )),
            ProbeResult::NotFound => {
                // 未登入看不到：以與發布相同的 Git 設定與認證確認確實存在且可存取
                let checked = git.and_then(|git| {
                    GitStorage::open(git, mirror, url)
                        .and_then(|s| s.check_remote_access())
                        .map_err(fail)
                });
                match checked {
                    Ok(()) => StorageVisibility::Private,
                    Err(e) => StorageVisibility::Unconfirmed(format!(
                        "GitHub 未公開此 repository，但以本機 Git 認證也無法存取（可能不存在或認證失敗）：{e}"
                    )),
                }
            }
        }
    }

    /// 發布前檢查（呼叫端須已持有鎖）：不是 `Local`／`Private` 即回 [`ServiceError::StorageNotPrivate`]。
    fn ensure_storage_private(&self) -> Res<()> {
        let v = self.storage_visibility_locked()?;
        match v.block_reason() {
            None => Ok(()),
            Some(reason) => Err(ServiceError::StorageNotPrivate(reason)),
        }
    }

    /// 發布類操作（Push、輪替、批次 Push）開始前的信任名單同步（呼叫端須已持有鎖並已通過可見性檢查）。
    ///
    /// 與讀取類操作不同，這裡**必須取得有效的同步結果才往下**（r1 審查 R3／R4、r2 審查 F4）：
    /// - 同步出錯 → 無法確認可信清單是最新的，繼續發布可能把內容加密給已被撤銷的裝置，故中止；
    /// - 同步途中再次確認可見性，得到「不是 Private 或無法確認」→ 以較新的判定為準，中止；
    /// - 連不上保管庫 → 中止（若放行，連線隨即恢復時引擎會在沒看過最新撤銷的情況下發布）；
    /// - 保管庫同時有其他更新（本機清單檔發布被拒）→ 那次更新可能正帶著撤銷，重新同步；
    ///   數次仍未完成則請使用者重試。
    ///
    /// 只有本機一台、或尚未設定保管庫時沒有可同步的對象，直接放行。
    /// 途中若已發布本機的信任清單檔，記號由 [`Self::take_trust_published`] 取得（中止時亦然）。
    fn trust_sync_before_publish(&self) -> Res<()> {
        self.trust_sync_gate("本次不發布專案內容", "本次不發布")
    }

    /// 同 [`Self::trust_sync_before_publish`]，中止時的說明以 `stop`（完整）與 `short`（簡短）表示
    /// 不做的事。建立邀請也走這道把關（r3 審查 G2）：邀請會輪替全部專案並發布。
    pub(crate) fn trust_sync_gate(&self, stop: &str, short: &str) -> Res<()> {
        let mut last = String::new();
        for _ in 0..invite::PUBLISH_ATTEMPTS {
            let result = self.trust_sync_locked(true, true);
            if let Ok(j) = self.journal() {
                let _ = match &result {
                    Ok(_) => j.delete_meta(trust_sync::META_LAST_ERROR),
                    Err(e) => j.set_meta(trust_sync::META_LAST_ERROR, &e.to_string()),
                };
            }
            let r = result.map_err(|e| {
                ServiceError::Failed(format!(
                    "無法確認信任名單是否為最新，為避免把內容加密給已撤銷的裝置，{stop}：{e}"
                ))
            })?;
            if let Some(why) = r.not_private {
                return Err(ServiceError::StorageNotPrivate(why));
            }
            if r.offline() {
                return Err(ServiceError::Failed(format!(
                    "連不上保管庫，無法確認信任名單是否為最新；{short}，請確認網路後再試"
                )));
            }
            if !r.remote_moved {
                return Ok(());
            }
            last = r.publish_deferred.unwrap_or_default();
        }
        Err(ServiceError::Failed(format!(
            "保管庫持續有其他更新，無法確認信任名單是否為最新；{short}，請再試一次（{last}）"
        )))
    }

    /// 發布類操作開始時歸零「另外發布了信任清單檔」的記號（見 [`Self::take_trust_published`]）。
    fn begin_publishing(&self) {
        self.trust_published
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// 登記本機既有 repo；`project_id` 省略時產生新 ID（第二台裝置須沿用同一 ID）。
    pub fn project_add(
        &self,
        repo: &Path,
        branch: &str,
        project_id: Option<String>,
    ) -> Res<ProjectAdded> {
        self.project_add_refs(repo, &[branch.to_string()], &[], project_id)
    }

    /// 以多分支／tag allowlist 登記本機既有 repo（分支至少一個；D18）。
    pub fn project_add_refs(
        &self,
        repo: &Path,
        branches: &[String],
        tags: &[String],
        project_id: Option<String>,
    ) -> Res<ProjectAdded> {
        let _lock = self.lock()?;
        let sid = Self::storage_id(&self.load_config()?)?;
        let repo = normalize(repo)?;
        let id = project_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let b: Vec<&str> = branches.iter().map(String::as_str).collect();
        let t: Vec<&str> = tags.iter().map(String::as_str).collect();
        self.journal()?
            .add_project_refs(&id, &sid, &repo, &b, &t)
            .map_err(fail)?;
        Ok(ProjectAdded {
            project_id: id,
            repo,
            branch: branches.first().cloned().unwrap_or_default(),
            branches: branches.to_vec(),
            tags: tags.to_vec(),
            status_note: None,
        })
    }

    /// 增刪已登記專案的 allowlist：整組計算後一次寫入（任一項不合法即全部不變）。
    /// 移除已發布的 ref 後，Fetch 會因 manifest 含 allowlist 以外的 ref 而停止。
    pub fn allowlist_edit(&self, repo: &Path, edit: &AllowlistEdit) -> Res<ProjectRow> {
        let _lock = self.lock()?;
        let repo = normalize(repo)?;
        let mut j = self.journal()?;
        let p = j.project_by_path(&repo).map_err(fail)?.ok_or_else(|| {
            ServiceError::Failed(format!("此路徑尚未登記為專案：{}", repo.display()))
        })?;
        let apply = |cur: &[String], add: &[String], remove: &[String], what: &str| {
            let mut v = cur.to_vec();
            for r in remove {
                if !v.contains(r) {
                    return Err(ServiceError::Failed(format!("allowlist 沒有{what} {r:?}")));
                }
                v.retain(|x| x != r);
            }
            v.extend(add.iter().cloned());
            Ok(v)
        };
        let b = apply(
            &p.branches,
            &edit.add_branches,
            &edit.remove_branches,
            "分支",
        )?;
        let t = apply(&p.tags, &edit.add_tags, &edit.remove_tags, "tag")?;
        let br: Vec<&str> = b.iter().map(String::as_str).collect();
        let tr: Vec<&str> = t.iter().map(String::as_str).collect();
        j.set_allowlist(&p.project_id, &br, &tr).map_err(fail)?;
        j.project(&p.project_id)
            .map_err(fail)?
            .ok_or_else(|| msg("專案資料遺失"))
    }

    pub fn projects(&self) -> Res<Vec<ProjectRow>> {
        self.journal()?.projects().map_err(fail)
    }

    // ───────────── 同步 ─────────────

    fn engine_parts(&self) -> Res<(Config, GitStorage, DeviceSecret, TrustSet)> {
        let cfg = self.load_config()?;
        let sid = Self::storage_id(&cfg)?;
        let row = self
            .journal()?
            .storage(&sid)
            .map_err(fail)?
            .ok_or_else(|| msg("保管庫資料遺失"))?;
        let storage = GitStorage::open(self.git(&cfg)?, Path::new(&row.mirror_path), &row.url)
            .map_err(fail)?;
        let ks = self.keys();
        let device = ks.load_device().map_err(fail)?;
        let t = ks.load_trust().map_err(fail)?;
        let trust = TrustSet::full(t.devices, t.recovery, t.revoked).map_err(fail)?;
        Ok((cfg, storage, device, trust))
    }

    fn engine_config(&self) -> EngineConfig {
        EngineConfig {
            tmp_dir: self.tmp(),
            no_hooks_dir: self.no_hooks(),
            run_user_hooks: false,
            max_bundle_bytes: DEFAULT_MAX_BUNDLE_BYTES,
        }
    }

    /// 在互斥鎖之下，以 `repo` 對應的已登記專案建立引擎並執行 `f`。
    pub fn with_engine<T>(
        &self,
        repo: &Path,
        f: impl FnOnce(&mut Engine<'_, GitStorage>) -> Result<T, SyncError>,
    ) -> Res<T> {
        let _lock = self.lock()?;
        self.trust_sync_quiet(false, false);
        self.engine_run(repo, |e| f(e).map_err(sync_fail))
    }

    /// 同 [`Self::with_engine`] 但**不取鎖**：呼叫端須已持有 [`SyncLock`]（批次整批只取一次鎖）。
    /// `f` 自行把 [`SyncError`] 轉成 [`ServiceError`]（`status_view` 須先檢視錯誤種類）。
    fn engine_run<T>(
        &self,
        repo: &Path,
        f: impl FnOnce(&mut Engine<'_, GitStorage>) -> Res<T>,
    ) -> Res<T> {
        let mut j = self.journal()?;
        self.engine_run_in(&mut j, repo, f)
    }

    /// 同 [`Self::engine_run`]，但使用指定的 journal（接上既有資料夾時在暫存副本上驗證；r3 審查 G3）。
    fn engine_run_in<T>(
        &self,
        j: &mut Journal,
        repo: &Path,
        f: impl FnOnce(&mut Engine<'_, GitStorage>) -> Res<T>,
    ) -> Res<T> {
        let repo = normalize(repo)?;
        let (cfg, storage, device, trust) = self.engine_parts()?;
        let project = j.project_by_path(&repo).map_err(fail)?.ok_or_else(|| {
            ServiceError::Failed(format!("此路徑尚未登記為專案：{}", repo.display()))
        })?;
        let ecfg = self.engine_config();
        let git = self.git(&cfg)?;
        let mut e = Engine::new(
            &storage,
            j,
            &device,
            &trust,
            &ecfg,
            &project.project_id,
            git,
        )
        .map_err(fail)?;
        f(&mut e)
    }

    /// 取得保管庫最新版本並回報本機分支與已發布版本的關係（不改工作區）。
    pub fn status(&self, repo: &Path) -> Res<StatusReport> {
        self.with_engine(repo, |e| e.status())
    }

    /// 供顯示的狀態（D19）：先連網查詢，成功回 [`StatusView::Fresh`]；
    /// **只有**連不上保管庫（[`amagi_storage_git::StorageError::is_unreachable`]）且有快取時，
    /// 才回 [`StatusView::Stale`]（已發布值為最後確認狀態）。竄改、回滾、信任狀態缺失、
    /// 已撤銷簽署者等其餘錯誤一律照常回錯，不以快取遮蓋。
    pub fn status_view(&self, repo: &Path) -> Res<StatusView> {
        let _lock = self.lock()?;
        self.trust_sync_quiet(false, false);
        self.engine_run(repo, |e| match e.status() {
            Ok(report) => {
                let confirmed_at = e.confirmed_at().map_err(fail)?;
                Ok(StatusView::Fresh {
                    report,
                    confirmed_at,
                })
            }
            Err(SyncError::Storage(se)) if se.is_unreachable() => {
                let reason = se.to_string();
                match e.status_cached().map_err(fail)? {
                    Some(c) => Ok(StatusView::Stale {
                        report: c.report,
                        confirmed_at: c.confirmed_at,
                        reason,
                    }),
                    // 從未確認過：沒有可顯示的快取，照常回報連線錯誤
                    None => Err(fail(SyncError::Storage(se))),
                }
            }
            Err(other) => Err(sync_fail(other)),
        })
    }

    /// 只取得並驗證已發布版本到隔離 ref（不改工作區）。
    pub fn fetch(&self, repo: &Path) -> Res<Fetched> {
        self.with_engine(repo, |e| e.fetch())
    }

    /// 在條件成立時 fast-forward 本機分支。
    pub fn pull(&self, repo: &Path) -> Res<PullOutcome> {
        let _lock = self.lock()?;
        self.trust_sync_quiet(true, false);
        self.engine_run(repo, |e| e.pull().map_err(sync_fail))
    }

    /// 同 [`Self::pull`]，另回傳逐 ref 明細（D18）。
    pub fn pull_report(&self, repo: &Path) -> Res<PullReport> {
        let _lock = self.lock()?;
        self.trust_sync_quiet(true, false);
        self.engine_run(repo, |e| e.pull_report().map_err(sync_fail))
    }

    /// 發布本機已提交的新版本；`allow_dirty` 表示使用者已確認只同步已提交內容。
    /// 發布前先檢查保管庫可見性（S09）。
    pub fn push(&self, repo: &Path, allow_dirty: bool) -> Res<PushOutcome> {
        let _lock = self.lock()?;
        self.begin_publishing();
        self.ensure_storage_private()?;
        self.trust_sync_before_publish()?;
        self.engine_run(repo, |e| e.push(allow_dirty).map_err(sync_fail))
    }

    /// 同 [`Self::push`]，另回傳逐 ref 明細（D18）。
    pub fn push_report(&self, repo: &Path, allow_dirty: bool) -> Res<PushReport> {
        let _lock = self.lock()?;
        self.begin_publishing();
        self.ensure_storage_private()?;
        self.trust_sync_before_publish()?;
        self.engine_run(repo, |e| e.push_report(allow_dirty).map_err(sync_fail))
    }

    /// 清理殘留並查證中斷的操作。
    pub fn recover(&self, repo: &Path) -> Res<Vec<Recovered>> {
        self.with_engine(repo, |e| e.recover())
    }

    /// 新裝置：登記專案（若尚未登記）並由保管庫還原到不存在或空的目錄。
    /// `branch` 為還原後 checkout 的分支；manifest 的全部 ref 併入本機 allowlist（D18 決定 9）。
    pub fn restore(&self, project_id: &str, repo: &Path, branch: &str) -> Res<PullOutcome> {
        let _lock = self.lock()?;
        self.trust_sync_quiet(true, false);
        let repo = normalize(repo)?;
        let (cfg, storage, device, trust) = self.engine_parts()?;
        let sid = Self::storage_id(&cfg)?;
        let mut j = self.journal()?;
        if j.project(project_id).map_err(fail)?.is_none() {
            // D20 決定 7：有信任錨點且帶 allowlist 時，以錨點的分支與 tag 登記（仍與 manifest 取聯集）
            match j.anchor(project_id).map_err(fail)? {
                Some(a) => {
                    let mut b = a.branches.clone();
                    if !b.iter().any(|x| x == branch) {
                        b.push(branch.to_string());
                    }
                    let br: Vec<&str> = b.iter().map(String::as_str).collect();
                    let tr: Vec<&str> = a.tags.iter().map(String::as_str).collect();
                    j.add_project_refs(project_id, &sid, &repo, &br, &tr)
                        .map_err(fail)?;
                }
                None => j
                    .add_project(project_id, &sid, &repo, &[branch])
                    .map_err(fail)?,
            }
        }
        let ecfg = self.engine_config();
        cleanup_temp(&ecfg.tmp_dir).map_err(fail)?;
        let git = self.git(&cfg)?;
        let mut e =
            Engine::new(&storage, &mut j, &device, &trust, &ecfg, project_id, git).map_err(fail)?;
        e.restore_new_on(branch).map_err(sync_fail)
    }

    // ───────────── 批次（D19） ─────────────

    /// 批次對象：`repos` 為空時為全部已登記專案（依登記順序）；否則逐一正規化並查登記（重複者只取一次）。
    fn batch_targets(&self, repos: &[PathBuf]) -> Res<Vec<(PathBuf, Option<String>)>> {
        let j = self.journal()?;
        if repos.is_empty() {
            return Ok(j
                .projects()
                .map_err(fail)?
                .into_iter()
                .map(|p| (PathBuf::from(p.repo_path), Some(p.project_id)))
                .collect());
        }
        let mut out: Vec<(PathBuf, Option<String>)> = vec![];
        for r in repos {
            let n = normalize(r)?;
            if out.iter().any(|(x, _)| *x == n) {
                continue;
            }
            let id = j.project_by_path(&n).map_err(fail)?.map(|p| p.project_id);
            out.push((n, id));
        }
        Ok(out)
    }

    /// 批次計畫：逐專案取連網狀態並預告「將執行」或「略過＋原因」；取狀態失敗的專案列為略過，不中止計畫。
    /// 整批只取一次鎖。與 `status` 相同，可能前進隔離 ref 與已發布狀態快取，但不發布、不改分支與工作區。
    pub fn batch_plan(
        &self,
        kind: BatchKind,
        repos: &[PathBuf],
        allow_dirty: bool,
    ) -> Res<BatchPlan> {
        let _lock = self.lock()?;
        self.trust_sync_quiet(false, false);
        let mut items = vec![];
        for (repo, project_id) in self.batch_targets(repos)? {
            let action = match &project_id {
                None => PlanAction::Skip("此路徑尚未登記為專案".into()),
                Some(_) => match self.engine_run(&repo, |e| e.status().map_err(sync_fail)) {
                    Ok(s) => plan_action(kind, &s, allow_dirty),
                    Err(e) => PlanAction::Skip(format!("無法取得狀態：{e}")),
                },
            };
            items.push(BatchPlanItem {
                repo,
                project_id,
                action,
            });
        }
        Ok(BatchPlan { kind, items })
    }

    /// 批次執行：整批只取一次鎖（已被持有即整批回 `Busy`、不動任何專案）；逐專案依序執行實際的
    /// Push／Pull／Fetch，單一專案出錯或被拒不中止其餘。不信任計畫，各動作自行重新檢查。
    /// 每個專案開始與結束各呼叫一次 `on_event`。Push 在執行任何專案前檢查一次保管庫可見性（S09），
    /// 不通過即整批回 [`ServiceError::StorageNotPrivate`]、不動任何專案。
    pub fn batch_run(
        &self,
        kind: BatchKind,
        repos: &[PathBuf],
        allow_dirty: bool,
        on_event: &mut dyn FnMut(&BatchEvent),
    ) -> Res<BatchResult> {
        let _lock = self.lock()?;
        self.begin_publishing();
        if kind == BatchKind::Push {
            self.ensure_storage_private()?;
            self.trust_sync_before_publish()?;
        } else {
            self.trust_sync_quiet(true, false);
        }
        let targets = self.batch_targets(repos)?;
        let total = targets.len();
        let mut items = vec![];
        for (index, (repo, project_id)) in targets.into_iter().enumerate() {
            let shown = repo.display().to_string();
            on_event(&BatchEvent::Started {
                index,
                total,
                repo: shown.clone(),
            });
            let outcome = match &project_id {
                None => BatchOutcome::Error(format!("此路徑尚未登記為專案：{shown}")),
                Some(_) => {
                    let r = match kind {
                        BatchKind::Push => self
                            .engine_run(&repo, |e| e.push_report(allow_dirty).map_err(sync_fail))
                            .map(BatchOutcome::Push),
                        BatchKind::Pull => self
                            .engine_run(&repo, |e| e.pull_report().map_err(sync_fail))
                            .map(BatchOutcome::Pull),
                        BatchKind::Fetch => self
                            .engine_run(&repo, |e| e.fetch().map_err(sync_fail))
                            .map(BatchOutcome::Fetch),
                    };
                    r.unwrap_or_else(|e| BatchOutcome::Error(e.to_string()))
                }
            };
            let status = batch_status(&outcome);
            on_event(&BatchEvent::Finished {
                index,
                total,
                repo: shown,
                status,
            });
            items.push(BatchItem {
                repo,
                project_id,
                status,
                outcome,
            });
        }
        let all_ok = items.iter().all(|i| {
            !matches!(
                i.status,
                BatchStatus::Partial | BatchStatus::Refused | BatchStatus::Failed
            )
        });
        Ok(BatchResult {
            kind,
            items,
            all_ok,
            trust_published: self
                .trust_published
                .load(std::sync::atomic::Ordering::SeqCst),
        })
    }

    // ───────────── 裝置生命週期（D20） ─────────────

    /// 逐專案回報是否待輪替（連網；與 `status` 相同，可能前進隔離 ref、信任點與快取，但不發布）。
    /// `repos` 為空時為全部已登記專案。整批只取一次鎖；單一專案出錯不中止其餘。
    pub fn rotation_overview(&self, repos: &[PathBuf]) -> Res<Vec<RotationItem>> {
        let _lock = self.lock()?;
        self.trust_sync_quiet(false, false);
        let mut out = vec![];
        for (repo, project_id) in self.batch_targets(repos)? {
            let (state, publishes_local, blocked) = match &project_id {
                None => (
                    RotationState::Error("此路徑尚未登記為專案".into()),
                    vec![],
                    vec![],
                ),
                Some(_) => match self.engine_run(&repo, |e| e.status().map_err(sync_fail)) {
                    Ok(s) if s.fetched.generation.is_none() => {
                        (RotationState::Unpublished, vec![], vec![])
                    }
                    Ok(s) => {
                        let (p, b) = rotation_item_refs(&s);
                        match s.rotation {
                            Some(r) => (RotationState::Needed(r), p, b),
                            None => (RotationState::NotNeeded, vec![], vec![]),
                        }
                    }
                    Err(e) => (RotationState::Error(e.to_string()), vec![], vec![]),
                },
            };
            out.push(RotationItem {
                repo,
                project_id,
                state,
                publishes_local,
                blocked,
            });
        }
        Ok(out)
    }

    /// 輪替（D20 決定 3）：整批只取一次鎖，逐專案先取連網狀態，**只對待輪替者**執行 Push
    /// （完整 checkpoint；本機領先的 commit 會一併發布）；不需輪替或尚未發布者為 `unchanged`。
    /// 結果沿用批次型別（`kind` 為 `push`），受 D18 決定 7 阻擋者如實為 `refused`。
    /// 執行前檢查一次保管庫可見性（S09），不通過即整批回 [`ServiceError::StorageNotPrivate`]。
    pub fn rotate(
        &self,
        repos: &[PathBuf],
        allow_dirty: bool,
        on_event: &mut dyn FnMut(&BatchEvent),
    ) -> Res<BatchResult> {
        let _lock = self.lock()?;
        self.begin_publishing();
        self.ensure_storage_private()?;
        self.trust_sync_before_publish()?;
        self.rotate_locked(repos, allow_dirty, on_event)
    }

    /// [`Self::rotate`] 的逐專案輪替；呼叫端須已持有鎖並已檢查保管庫可見性。
    pub(crate) fn rotate_locked(
        &self,
        repos: &[PathBuf],
        allow_dirty: bool,
        on_event: &mut dyn FnMut(&BatchEvent),
    ) -> Res<BatchResult> {
        let targets = self.batch_targets(repos)?;
        let total = targets.len();
        let mut items = vec![];
        for (index, (repo, project_id)) in targets.into_iter().enumerate() {
            let shown = repo.display().to_string();
            on_event(&BatchEvent::Started {
                index,
                total,
                repo: shown.clone(),
            });
            let outcome = match &project_id {
                None => BatchOutcome::Error(format!("此路徑尚未登記為專案：{shown}")),
                Some(_) => self
                    .engine_run(&repo, |e| {
                        let s = e.status().map_err(sync_fail)?;
                        if s.rotation.is_none() {
                            return Ok(BatchOutcome::NoRotationNeeded);
                        }
                        e.push_report(allow_dirty)
                            .map(BatchOutcome::Push)
                            .map_err(sync_fail)
                    })
                    .unwrap_or_else(|e| BatchOutcome::Error(e.to_string())),
            };
            let status = batch_status(&outcome);
            on_event(&BatchEvent::Finished {
                index,
                total,
                repo: shown,
                status,
            });
            items.push(BatchItem {
                repo,
                project_id,
                status,
                outcome,
            });
        }
        let all_ok = items.iter().all(|i| {
            !matches!(
                i.status,
                BatchStatus::Partial | BatchStatus::Refused | BatchStatus::Failed
            )
        });
        Ok(BatchResult {
            kind: BatchKind::Push,
            items,
            all_ok,
            trust_published: self
                .trust_published
                .load(std::sync::atomic::Ordering::SeqCst),
        })
    }

    /// 匯出信任清單檔（D20 決定 4）：以本機裝置金鑰簽署完整可信清單、保管庫 URL 與各專案錨點
    /// （取自本機 journal 信任點；沒有信任點的專案不列）。不連網；只含公開資訊。
    pub fn trust_export(&self) -> Res<TrustExport> {
        let _lock = self.lock()?;
        self.trust_export_locked()
    }

    /// 同 [`Self::trust_export`]，呼叫端須已持有鎖。
    pub(crate) fn trust_export_locked(&self) -> Res<TrustExport> {
        let cfg = self.load_config()?;
        let j = self.journal()?;
        let storage_url = match &cfg.storage_id {
            Some(sid) => Some(
                j.storage(sid)
                    .map_err(fail)?
                    .ok_or_else(|| msg("保管庫資料遺失"))?
                    .url,
            ),
            None => None,
        };
        let mut projects = vec![];
        let mut skipped = vec![];
        for p in j.projects().map_err(fail)? {
            match j.trust(&p.project_id).map_err(fail)? {
                Some(t) => projects.push(ProjectAnchor {
                    project_id: p.project_id,
                    branches: p.branches,
                    tags: p.tags,
                    generation: t.generation,
                    manifest_digest: t.manifest_digest,
                    storage_head: t.storage_head,
                }),
                None => skipped.push(p.project_id),
            }
        }
        let n = projects.len();
        let bytes = self
            .keys()
            .sign_trust_bundle(storage_url.clone(), projects, now_secs())
            .map_err(fail)?;
        Ok(TrustExport {
            bytes,
            storage_url,
            projects: n,
            skipped_projects: skipped,
        })
    }

    /// 匯入信任清單檔（D20 決定 5）。先完成全部檢查（驗簽、格式、簽署者信任或指紋、本機在清單內且未被撤銷、
    /// URL、錨點只許前進），任一不符即整份拒絕、不做任何寫入；通過後依序寫入錨點、保管庫 URL、可信清單。
    /// 三者不是同一交易：中途失敗時，以同一份清單重試可完成（錨點同代同 digest 不重寫、保管庫設定冪等、
    /// 可信清單為合併），不需手動修資料（M2 r1 審查 R2）。
    ///
    /// 可信清單採「新增合併＋撤銷聯集」（D20 修訂，R4）：清單缺席不等於移除；移除須明確撤銷。
    pub fn trust_import(&self, bytes: &[u8], fingerprint: Option<&str>) -> Res<TrustImported> {
        let _lock = self.lock()?;
        let bundle = open_trust_bundle(bytes).map_err(fail)?;
        let ks = self.keys();
        let local_trust = ks.load_trust().map_err(fail)?;
        let new_trust = ks.plan_trust_import(&bundle, fingerprint).map_err(fail)?;
        let b = bundle.payload();
        let cfg = self.load_config()?;
        let mut j = self.journal()?;
        // 保管庫 URL：本機未設定時寫入（須通過 URL 規則）；已設定且不同即拒絕
        let mut set_url = None;
        match (&cfg.storage_id, &b.storage_url) {
            (Some(sid), Some(u)) => {
                let row = j
                    .storage(sid)
                    .map_err(fail)?
                    .ok_or_else(|| msg("保管庫資料遺失"))?;
                if row.url != *u {
                    return Err(msg(
                        "信任清單的保管庫 URL 與本機已設定者不同，拒絕匯入（未做任何變更）",
                    ));
                }
            }
            (None, Some(u)) => {
                validate_remote_url(u).map_err(fail)?;
                set_url = Some(u.clone());
            }
            (_, None) => {}
        }
        let anchors: Vec<TrustAnchor> = b
            .projects
            .iter()
            .map(|p| TrustAnchor {
                project_id: p.project_id.clone(),
                generation: p.generation,
                manifest_digest: p.manifest_digest.clone(),
                storage_head: p.storage_head.clone(),
                branches: p.branches.clone(),
                tags: p.tags.clone(),
                signer_device_id: b.signer.device_id.clone(),
            })
            .collect();
        j.check_anchors(&anchors).map_err(fail)?;
        // 錨點與本機已驗證的信任點同代卻不同 digest：清單與本機親自驗證的結果矛盾，拒絕
        for a in &anchors {
            if let Some(t) = j.trust(&a.project_id).map_err(fail)? {
                if t.generation == a.generation && t.manifest_digest != a.manifest_digest {
                    return Err(ServiceError::Failed(format!(
                        "信任清單中專案 {} 第 {} 代的 digest 與本機已驗證的信任點不同，拒絕匯入（未做任何變更）",
                        a.project_id, a.generation
                    )));
                }
            }
        }
        let kept_revoked: Vec<String> = b
            .devices
            .iter()
            .chain(b.recovery.iter())
            .filter(|d| new_trust.revoked.iter().any(|r| r.device_id == d.device_id))
            .map(|d| d.device_id.clone())
            .collect();
        let locally_trusted = |id: &str| {
            local_trust
                .devices
                .iter()
                .chain(local_trust.recovery.iter())
                .any(|d| d.device_id == id)
        };
        let added: Vec<String> = new_trust
            .devices
            .iter()
            .chain(new_trust.recovery.iter())
            .filter(|d| !locally_trusted(&d.device_id))
            .map(|d| d.device_id.clone())
            .collect();
        let newly_revoked: Vec<String> = new_trust
            .revoked
            .iter()
            .filter(|d| locally_trusted(&d.device_id))
            .map(|d| d.device_id.clone())
            .collect();
        // ── 以下為寫入（檢查已全部通過）──
        let anchors_written = j.record_anchors(&anchors).map_err(fail)?;
        if let Some(u) = &set_url {
            self.storage_add_locked(u)?;
        }
        ks.apply_trust(&new_trust).map_err(fail)?;
        Ok(TrustImported {
            signer_device_id: b.signer.device_id.clone(),
            signer_fingerprint: b.signer.fingerprint(),
            devices: new_trust.devices.len(),
            recovery: new_trust.recovery.len(),
            revoked: new_trust.revoked.len(),
            kept_revoked,
            added,
            newly_revoked,
            anchors_written,
            storage_url_set: set_url,
        })
    }

    /// 此專案首次信任是否經信任錨點（D20 決定 6）。`None`：尚未信任，或在記錄此資訊之前即已信任。只讀。
    pub fn trust_origin(&self, repo: &Path) -> Res<Option<bool>> {
        let repo = normalize(repo)?;
        let j = self.journal()?;
        let p = j.project_by_path(&repo).map_err(fail)?.ok_or_else(|| {
            ServiceError::Failed(format!("此路徑尚未登記為專案：{}", repo.display()))
        })?;
        j.first_trust_via_anchor(&p.project_id).map_err(fail)
    }

    /// 檢視已撤銷裝置簽署的版本（只讀；不寫 ref、信任點、快取、操作紀錄）。
    pub fn revoked_inspect(&self, repo: &Path) -> Res<RevokedInspection> {
        self.with_engine(repo, |e| e.inspect_revoked())
    }

    /// 明確接受已撤銷裝置簽署的版本到 `digest` 為止（須為完整 digest）；留操作紀錄。不自動 Pull。
    pub fn revoked_accept(&self, repo: &Path, digest: &str) -> Res<AcceptedRevoked> {
        self.with_engine(repo, |e| e.accept_revoked(digest))
    }

    /// 專案的本機操作紀錄（新到舊）。只讀，不取鎖。
    pub fn history(&self, repo: &Path) -> Res<Vec<Operation>> {
        let repo = normalize(repo)?;
        let j = self.journal()?;
        let p = j.project_by_path(&repo).map_err(fail)?.ok_or_else(|| {
            ServiceError::Failed(format!("此路徑尚未登記為專案：{}", repo.display()))
        })?;
        j.history(&p.project_id).map_err(fail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_path_keeps_paths_absolute() {
        let cases = [
            (r"\\?\C:\Users\a\repo", r"C:\Users\a\repo"),
            (r"\\?\C:\", r"C:\"),
            (
                r"\\?\UNC\server\share\parent\new",
                r"\\server\share\parent\new",
            ),
            (r"\\?\UNC\server\share", r"\\server\share"),
            (r"\\?\Volume{0000}\x", r"\\?\Volume{0000}\x"),
            (r"C:\already\plain", r"C:\already\plain"),
            (r"\\server\share\plain", r"\\server\share\plain"),
        ];
        for (input, want) in cases {
            let got = plain_path(input);
            assert_eq!(got, want, "{input}");
            if cfg!(windows) {
                assert!(Path::new(&got).is_absolute(), "{got}");
            }
        }
    }

    #[test]
    fn relative_data_dir_is_rejected() {
        let e = Service::new(Some(PathBuf::from("relative"))).err();
        assert_eq!(e, Some(ServiceError::Failed("資料目錄須為絕對路徑".into())));
    }

    #[test]
    fn uninitialized_dir_reports_clearly() {
        let d = tempfile::tempdir().unwrap();
        let s = Service::new(Some(d.path().to_path_buf())).unwrap();
        assert!(!s.is_initialized());
        let e = s.storage_info().unwrap_err();
        assert!(e.to_string().contains("尚未初始化"), "{e}");
    }

    #[test]
    fn second_holder_gets_busy() {
        let d = tempfile::tempdir().unwrap();
        let s = Service::new(Some(d.path().to_path_buf())).unwrap();
        let held = s.lock().unwrap();
        assert_eq!(s.lock().err(), Some(ServiceError::Busy));
        assert_eq!(s.device_revoke("x").err(), Some(ServiceError::Busy));
        drop(held);
        assert!(s.lock().is_ok());
    }
}
