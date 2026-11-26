//! Amagi Sync 同步核心。不依賴 UI；CLI 與桌面程式共用。
//!
//! 流程概要（ARCHITECTURE.md §2）：
//! - **Fetch**：取得 storage head（只前進、與 journal 記錄比對）→ 解密驗簽 manifest →
//!   自持久化信任狀態起逐代驗證鏈接（S04）→ 逐物件驗密文 digest、解密到隔離暫存、驗明文 digest、
//!   比對 bundle 標頭、`bundle verify`、fetch 到一次性 ref 並確認 commit → 以 CAS 前進
//!   `refs/remotes/amagi/<branch>` → 記錄信任狀態。不碰工作區。
//! - **Push**：前置檢查 → Fetch → 只允許 ahead 或首次發布 → 建 bundle、加密、簽 manifest →
//!   `prepare` → journal 記 publishing → `publish_prepared`；被拒即重新計畫（上限 3 次）。
//! - **Pull**：Fetch → 僅在「目前分支＝選定分支、工作區乾淨、behind」時寫安全 ref 後 `merge --ff-only`。
//! - 「曾信任、現在缺失」一律拒絕，不得當成首次發布（D11）。
//!
//! M1 範圍：每個專案只同步一個分支（多分支排在 M2）。

mod repo;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use amagi_crypto::{
    check_follows, decrypt_bytes, decrypt_stream, encrypt_bytes, encrypt_stream, open, seal,
    AgeRecipient, CryptoError, DevicePublic, DeviceSecret, ManifestPayload, ObjectEntry,
    ObjectKind, VerifiedManifest, VerifyingKey, MAX_MANIFEST_BYTES, SCHEMA_VERSION,
};
use amagi_git_adapter::{validate_branch_name, Git, GitError};
use amagi_journal::{Journal, JournalError, OpKind, OpState, ProjectRow};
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReport {
    pub fetched: Fetched,
    pub preflight: Preflight,
    /// None：尚未發布或本機分支尚未誕生
    pub relation: Option<Relation>,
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullOutcome {
    NothingPublished,
    Initialized(String),
    UpToDate,
    FastForwarded { from: String, to: String },
    LocalAhead(u64),
    RefusedDiverged(u64, u64),
    RefusedUnrelated,
    RefusedDirty,
    RefusedNotOnBranch,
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
    branch: String,
    repo: ProjectRepo,
    /// 復原金鑰只能讀取（Fetch／Pull／還原），不能發布
    can_sign: bool,
    before_publish: Option<Hook<'a>>,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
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
        let [branch] = project.branches.as_slice() else {
            return Err(SyncError::Unsupported(
                "M1 每個專案只支援一個分支（多分支排在 M2）".into(),
            ));
        };
        validate_branch_name(branch).map_err(|e| SyncError::Unsupported(e.to_string()))?;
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
            branch: branch.clone(),
            project,
            repo,
            can_sign,
            before_publish: None,
        })
    }

    /// 測試用：第一次計畫完成、推送之前呼叫（重現競態）。
    pub fn set_before_publish(&mut self, hook: Hook<'a>) {
        self.before_publish = Some(hook);
    }

    pub fn repo(&self) -> &ProjectRepo {
        &self.repo
    }

    fn bref(&self) -> String {
        format!("refs/heads/{}", self.branch)
    }

    fn aref(&self) -> String {
        format!("refs/remotes/amagi/{}", self.branch)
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
    fn ensure_never_trusted(&self, what: &str) -> Res<()> {
        if let Some(t) = self.journal.trust(&self.project.project_id)? {
            return Err(SyncError::TrustedStateMissing(format!(
                "{what}，但本機曾驗證到 generation {}",
                t.generation
            )));
        }
        if self.repo.rev_opt(&self.aref())?.is_some() {
            return Err(SyncError::TrustedStateMissing(format!(
                "{what}，但專案 repo 已有 {}",
                self.aref()
            )));
        }
        Ok(())
    }

    fn open_manifest_at(&self, head: &str) -> Res<Option<VerifiedManifest>> {
        let Some(cipher) = self.storage.read(head, &self.manifest_path()?)? else {
            return Ok(None);
        };
        let plain = decrypt_bytes(&cipher, self.device.identity(), MAX_MANIFEST_BYTES)?;
        let m = open(&plain, &self.trust.signers()?)?;
        // D16：已撤銷裝置的簽章，只有在該版本正是本機已接受的信任點時才承認
        if self.trust.revoked.contains_key(&m.payload().device_id) {
            let anchor = self.journal.trust(&self.project.project_id)?;
            if anchor.map(|t| t.manifest_digest) != Some(m.digest().to_string()) {
                return Err(SyncError::RevokedSigner(m.payload().device_id.clone()));
            }
        }
        if m.payload().project_id != self.project.project_id {
            return Err(SyncError::ManifestMismatch("project_id 與路徑不符".into()));
        }
        let keys: BTreeSet<&String> = m.payload().target_refs.keys().collect();
        if keys != BTreeSet::from([&self.bref()]) {
            return Err(SyncError::ManifestMismatch(
                "manifest 的分支與本專案選定分支不符".into(),
            ));
        }
        Ok(Some(m))
    }

    /// 自持久化信任狀態起逐代驗證到 `latest`（S04）。
    fn verify_chain(&self, head: &str, latest: &VerifiedManifest) -> Res<()> {
        let Some(t) = self.journal.trust(&self.project.project_id)? else {
            // 首次信任（TOFU）：新裝置需由可信裝置提供 checkpoint 指紋才可宣稱偵測全部回滾（D13，未實作）
            return Ok(());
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
            return Ok(());
        }
        // 列出信任點之後的所有 manifest 版本，由舊到新逐代驗證
        let mut versions =
            self.storage
                .versions_of(head, &self.manifest_path()?, Some(&t.storage_head))?;
        versions.reverse();
        let (mut pg, mut pd) = (t.generation, t.manifest_digest.clone());
        for (i, commit) in versions.iter().enumerate() {
            let m = self
                .open_manifest_at(commit)?
                .ok_or_else(|| SyncError::TrustedStateMissing("中間版本的 manifest 缺失".into()))?;
            check_follows(&self.project.project_id, pg, &pd, &m)?;
            pg = m.payload().generation;
            pd = m.digest().to_string();
            if i + 1 == versions.len() && (pg != g || pd != latest.digest()) {
                return Err(CryptoError::BrokenChain("鏈的終點與目前 manifest 不符".into()).into());
            }
        }
        if pg != g {
            return Err(
                CryptoError::BrokenChain("信任點之後找不到完整的 manifest 鏈".into()).into(),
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
        };
        let Some(head) = self.sync_storage_head()? else {
            self.ensure_never_trusted("storage 分支不存在")?;
            return Ok(none(None));
        };
        let Some(m) = self.open_manifest_at(&head)? else {
            self.ensure_never_trusted("storage 上沒有此專案的 manifest")?;
            return Ok(none(Some(head)));
        };
        self.verify_chain(&head, &m)?;
        let payload = m.payload();
        let target = payload.target_refs[&self.bref()].clone();
        let mut applied = 0;
        for obj in &payload.objects {
            let tip = obj
                .refs
                .get(&self.bref())
                .ok_or_else(|| SyncError::ManifestMismatch("物件缺少選定分支".into()))?;
            if self.repo.commit_exists(tip)? {
                continue;
            }
            self.apply_object(&head, obj, tip)?;
            applied += 1;
        }
        if !self.repo.commit_exists(&target)? {
            return Err(SyncError::BundleMismatch(
                "套用物件後仍缺少目標 commit".into(),
            ));
        }
        let aref = self.aref();
        let cur = self.repo.rev_opt(&aref)?;
        if cur.as_deref() != Some(target.as_str()) {
            if let Some(c) = &cur {
                if !self.repo.is_ancestor(c, &target)? {
                    return Err(SyncError::ManifestMismatch(
                        "已發布 ref 非 fast-forward（疑似回滾或分叉）".into(),
                    ));
                }
            }
            self.repo.update_ref_cas(&aref, &target, cur.as_deref())?;
        }
        self.journal.record_trust(
            &self.project.project_id,
            payload.generation,
            m.digest(),
            &head,
        )?;
        Ok(Fetched {
            storage_head: Some(head),
            published: Some(target),
            generation: Some(payload.generation),
            applied,
        })
    }

    /// 驗密文 → 解密到隔離暫存 → 驗明文 → 比對 bundle 標頭 → bundle verify → fetch 到一次性 ref → 確認 commit。
    fn apply_object(&self, head: &str, obj: &ObjectEntry, tip: &str) -> Res<()> {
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
        let incoming = format!("refs/amagi/incoming/{}", random_hex32());
        let spec = format!("{}:{incoming}", self.bref());
        let r = (|| -> Res<()> {
            self.repo.ok(&[
                "-c",
                "fetch.fsckObjects=true",
                "-c",
                "transfer.fsckObjects=true",
                "fetch",
                "--no-tags",
                "--no-write-fetch-head",
                "--no-auto-gc",
                bundle,
                &spec,
            ])?;
            let got = self.repo.rev_opt(&incoming)?;
            if got.as_deref() != Some(tip) {
                return Err(SyncError::BundleMismatch(
                    "bundle 帶來的 commit 與 manifest 宣告不同".into(),
                ));
            }
            Ok(())
        })();
        let _ = self.repo.delete_ref(&incoming);
        r
    }

    // ───────────── Status ─────────────

    pub fn status(&mut self) -> Res<StatusReport> {
        let fetched = self.fetch()?;
        let preflight = self.repo.preflight(&self.branch)?;
        let relation = match (&preflight.local, &fetched.published) {
            (Some(l), Some(r)) => Some(self.repo.classify(l, r)?),
            _ => None,
        };
        Ok(StatusReport {
            fetched,
            preflight,
            relation,
        })
    }

    // ───────────── Push ─────────────

    /// `allow_dirty`：工作區有未提交變更時，使用者已明確確認只同步已提交內容（G05）。
    pub fn push(&mut self, allow_dirty: bool) -> Res<PushOutcome> {
        if !self.can_sign {
            return Err(SyncError::Unsupported(
                "離線復原金鑰只能讀取與還原，不能發布；請先以復原後的資料配對新的裝置金鑰".into(),
            ));
        }
        let pf = self.repo.preflight(&self.branch)?;
        if !pf.unsupported.is_empty() {
            return Err(SyncError::Unsupported(pf.unsupported.join("；")));
        }
        if pf.dirty && !allow_dirty {
            return Ok(PushOutcome::RefusedDirty);
        }
        let op = uuid::Uuid::new_v4().to_string();
        self.journal
            .begin_op(&op, &self.project.project_id, OpKind::Push)?;
        let result = self.push_attempts(&op);
        let (state, detail) = match &result {
            Ok(PushOutcome::Published { .. } | PushOutcome::NothingToPush) => {
                (Some(OpState::Succeeded), None)
            }
            Ok(other) => (Some(OpState::Failed), Some(format!("{other:?}"))),
            Err(SyncError::PublishUnknown { .. }) => (None, None),
            Err(e) => (Some(OpState::Failed), Some(e.to_string())),
        };
        if let Some(s) = state {
            self.journal.finish_op(&op, s, detail.as_deref())?;
        }
        result
    }

    fn push_attempts(&mut self, op: &str) -> Res<PushOutcome> {
        let mut rejections = vec![];
        for attempt in 1..=MAX_PUSH_ATTEMPTS {
            let f = self.fetch()?;
            let Some(local) = self.repo.rev_opt(&self.bref())? else {
                return Ok(PushOutcome::RefusedUnborn);
            };
            let base_commit = match &f.published {
                None => None,
                Some(r) => match self.repo.classify(&local, r)? {
                    Relation::Equal if !self.recipients_changed(&f)? => {
                        return Ok(PushOutcome::NothingToPush)
                    }
                    // 版本相同但可信裝置集合改變：以相同 tip 發布新一代 checkpoint（D12）
                    Relation::Equal => Some(r.clone()),
                    Relation::Ahead(_) => Some(r.clone()),
                    Relation::Behind(n) => return Ok(PushOutcome::RefusedBehind(n)),
                    Relation::Diverged(a, b) => return Ok(PushOutcome::RefusedDiverged(a, b)),
                    Relation::Unrelated => return Ok(PushOutcome::RefusedUnrelated),
                },
            };
            let (prepared, generation, checkpoint) =
                self.plan(op, &f, &local, base_commit.as_deref())?;
            self.journal
                .mark_publishing(op, prepared.base(), prepared.commit(), generation)?;
            if attempt == 1 {
                if let Some(h) = self.before_publish.as_mut() {
                    h().map_err(SyncError::Unexpected)?;
                }
            }
            match self.storage.publish_prepared(&prepared) {
                Ok(PublishOutcome::Published { .. }) => {
                    // 遠端已寫入：之後任何確認失敗都只能記為「結果未知」，不得記為失敗
                    if let Err(e) = self.confirm_published(prepared.commit()) {
                        let detail = format!("推送已被遠端接受，但讀回確認失敗：{e}");
                        return Err(self.mark_unknown(op, detail));
                    }
                    return Ok(PushOutcome::Published {
                        generation,
                        checkpoint,
                        attempts: attempt,
                    });
                }
                Ok(PublishOutcome::Rejected { reason }) => rejections.push(reason),
                Err(e) => {
                    return Err(self.mark_unknown(op, e.to_string()));
                }
            }
        }
        Ok(PushOutcome::GaveUp { rejections })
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

    /// 上一個物件的收件者與目前可信集合（含復原金鑰）不同。
    fn recipients_changed(&self, f: &Fetched) -> Res<bool> {
        let Some(head) = &f.storage_head else {
            return Ok(false);
        };
        let Some(m) = self.open_manifest_at(head)? else {
            return Ok(false);
        };
        let last = m.payload().objects.last().map(|o| {
            let mut r = o.recipients.clone();
            r.sort();
            r
        });
        Ok(last.as_ref() != Some(&self.trust.device_ids()))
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

    /// 建 bundle、加密、組 manifest、`prepare`。回傳 (prepared, generation, 是否為 checkpoint)。
    fn plan(
        &mut self,
        op: &str,
        f: &Fetched,
        local: &str,
        base: Option<&str>,
    ) -> Res<(amagi_storage_git::PreparedPublish, u64, bool)> {
        let head = f.storage_head.as_deref();
        let prev = match head {
            Some(h) => self.open_manifest_at(h)?,
            None => None,
        };
        let recipients_now = self.trust.device_ids();
        // D12：首次發布，或可信裝置集合與上一個物件的收件者不同 → 發布完整 checkpoint
        let checkpoint = match &prev {
            None => true,
            Some(m) => {
                let last = m.payload().objects.last().map(|o| {
                    let mut r = o.recipients.clone();
                    r.sort();
                    r
                });
                last.as_ref() != Some(&recipients_now)
            }
        };
        let bundle_base = if checkpoint { None } else { base };
        let tmp = TempFile::new(&self.cfg.tmp_dir, "push");
        let bundle = tmp
            .0
            .to_str()
            .ok_or_else(|| SyncError::Io("暫存路徑非 Unicode".into()))?;
        let range = match bundle_base {
            Some(b) => format!("{b}..{}", self.bref()),
            None => self.bref(),
        };
        self.repo.ok(&["bundle", "create", "-q", bundle, &range])?;
        let len = std::fs::metadata(&tmp.0).map_err(io)?.len();
        if len > self.cfg.max_bundle_bytes {
            return Err(SyncError::Unsupported(format!(
                "bundle {len} 位元組超過上限 {}（T05）",
                self.cfg.max_bundle_bytes
            )));
        }
        let hdr = read_bundle_header(&tmp.0)?;
        if hdr.refs != vec![(local.to_string(), self.bref())] {
            return Err(SyncError::BundleMismatch("bundle 內含非預期 refs".into()));
        }
        match bundle_base {
            None if !hdr.prerequisites.is_empty() => {
                return Err(SyncError::BundleMismatch(
                    "完整 bundle 不應有 prerequisites".into(),
                ))
            }
            Some(b) => {
                if hdr.prerequisites.is_empty() {
                    return Err(SyncError::BundleMismatch(
                        "增量 bundle 缺少 prerequisites".into(),
                    ));
                }
                for p in &hdr.prerequisites {
                    if !self.repo.is_ancestor(p, b)? {
                        return Err(SyncError::BundleMismatch(format!(
                            "prerequisite {p} 不在已發布歷史內"
                        )));
                    }
                }
            }
            None => {}
        }
        let mut prereqs = hdr.prerequisites.clone();
        prereqs.sort();
        prereqs.dedup();
        let recipients = self.trust.recipients()?;
        let mut cipher = Vec::new();
        let stats = encrypt_stream(File::open(&tmp.0).map_err(io)?, &mut cipher, &recipients)?;
        let object_id = random_hex32();
        let entry = ObjectEntry {
            object_id: object_id.clone(),
            kind: if checkpoint {
                ObjectKind::Full
            } else {
                ObjectKind::Incremental
            },
            ciphertext_sha256: stats.ciphertext.sha256,
            ciphertext_len: stats.ciphertext.len,
            plaintext_sha256: stats.plaintext.sha256,
            plaintext_len: stats.plaintext.len,
            prerequisites: prereqs,
            refs: BTreeMap::from([(self.bref(), local.to_string())]),
            recipients: recipients_now,
        };
        let (generation, previous, mut objects) = match &prev {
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
        objects.push(entry);
        let payload = ManifestPayload {
            schema_version: SCHEMA_VERSION,
            project_id: self.project.project_id.clone(),
            generation,
            previous_manifest_digest: previous,
            objects,
            target_refs: BTreeMap::from([(self.bref(), local.to_string())]),
            device_id: self.device.device_id().to_string(),
            operation_id: op.to_string(),
            created_at: now_secs(),
        };
        let (envelope, _digest) =
            seal(&payload, self.device.device_id(), self.device.signing_key())?;
        let manifest_cipher = encrypt_bytes(&envelope, &recipients)?;
        let files = vec![
            (
                StoragePath::object(&self.project.project_id, &object_id)?,
                cipher,
            ),
            (self.manifest_path()?, manifest_cipher),
        ];
        let prepared = self.storage.prepare(head, &files)?;
        Ok((prepared, generation, checkpoint))
    }

    // ───────────── Pull ─────────────

    pub fn pull(&mut self) -> Res<PullOutcome> {
        let pf = self.repo.preflight(&self.branch)?;
        if !pf.unsupported.is_empty() {
            return Err(SyncError::Unsupported(pf.unsupported.join("；")));
        }
        let op = uuid::Uuid::new_v4().to_string();
        self.journal
            .begin_op(&op, &self.project.project_id, OpKind::Pull)?;
        let result = self.pull_inner(&pf);
        let (state, detail) = match &result {
            Ok(
                PullOutcome::RefusedDiverged(..)
                | PullOutcome::RefusedUnrelated
                | PullOutcome::RefusedDirty
                | PullOutcome::RefusedNotOnBranch,
            ) => (
                OpState::Failed,
                result.as_ref().ok().map(|o| format!("{o:?}")),
            ),
            Ok(_) => (OpState::Succeeded, None),
            Err(e) => (OpState::Failed, Some(e.to_string())),
        };
        self.journal.finish_op(&op, state, detail.as_deref())?;
        result
    }

    fn pull_inner(&mut self, pf: &Preflight) -> Res<PullOutcome> {
        let f = self.fetch()?;
        let Some(remote) = f.published else {
            return Ok(PullOutcome::NothingPublished);
        };
        let Some(local) = pf.local.clone() else {
            // 分支尚未誕生（新裝置）
            if !pf.on_branch {
                return Ok(PullOutcome::RefusedNotOnBranch);
            }
            if pf.dirty {
                return Ok(PullOutcome::RefusedDirty);
            }
            self.fast_forward(&remote)?;
            return Ok(PullOutcome::Initialized(remote));
        };
        match self.repo.classify(&local, &remote)? {
            Relation::Equal => Ok(PullOutcome::UpToDate),
            Relation::Ahead(n) => Ok(PullOutcome::LocalAhead(n)),
            Relation::Diverged(a, b) => Ok(PullOutcome::RefusedDiverged(a, b)),
            Relation::Unrelated => Ok(PullOutcome::RefusedUnrelated),
            Relation::Behind(_) => {
                if !pf.on_branch {
                    return Ok(PullOutcome::RefusedNotOnBranch);
                }
                if pf.dirty {
                    return Ok(PullOutcome::RefusedDirty);
                }
                let safety = format!("refs/amagi/safety/{}", self.branch);
                self.repo.ok(&["update-ref", &safety, &local])?;
                self.fast_forward(&remote)?;
                Ok(PullOutcome::FastForwarded {
                    from: local,
                    to: remote,
                })
            }
        }
    }

    fn fast_forward(&self, target: &str) -> Res<()> {
        self.repo
            .ok(&["merge", "--ff-only", "--no-edit", "--quiet", target])?;
        let now = self.repo.rev_opt(&self.bref())?;
        if now.as_deref() != Some(target) {
            return Err(SyncError::Unexpected(
                "fast-forward 後分支未指向目標".into(),
            ));
        }
        Ok(())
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

    /// 新裝置還原（G01、D13）：在隔離目錄重建並驗證後，才放到登記的專案路徑。
    /// 專案路徑必須不存在或為空目錄；不會覆蓋任何既有內容。
    pub fn restore_new(&mut self) -> Res<PullOutcome> {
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
        let staging = parent.join(format!(".amagi-restore-{}", random_hex32()));
        let staging_s = staging
            .to_str()
            .ok_or_else(|| SyncError::Io("路徑非 Unicode".into()))?
            .to_string();
        self.repo
            .git()
            .run_ok(parent, &["init", "-q", "-b", &self.branch, &staging_s])?;
        self.repo.set_path(&staging);
        let result = (|| -> Res<PullOutcome> {
            let pf = self.repo.preflight(&self.branch)?;
            let outcome = self.pull_inner(&pf)?;
            if !matches!(outcome, PullOutcome::Initialized(_)) {
                return Err(SyncError::Unexpected(format!("還原未完成：{outcome:?}")));
            }
            self.repo
                .ok(&["fsck", "--full", "--strict", "--no-progress"])?;
            Ok(outcome)
        })();
        self.repo.set_path(&target);
        match result {
            Ok(o) => {
                if target.exists() {
                    std::fs::remove_dir(&target).map_err(io)?;
                }
                std::fs::rename(&staging, &target).map_err(io)?;
                Ok(o)
            }
            Err(e) => Err(e),
        }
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
