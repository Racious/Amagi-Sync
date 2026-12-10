//! `StorageProvider` 與其 Git 實作（D03、D04）。
//!
//! - 本機端是一個 **bare 鏡像**：沒有工作目錄，明文不可能落入。
//! - 發布分兩階段：`prepare` 以暫時 index + plumbing 組出**一個** commit（密文物件與 manifest
//!   同進同退），不碰遠端；呼叫端持久化 planned commit 後，`publish_prepared` 才
//!   `git push <url> <commit>:refs/heads/main`，不加 force；遠端已前進即被拒。
//! - storage 歷史必須線性（不得有 merge commit），讀取端也有大小上限。
//! - 取得遠端 head：先抓到一次性 ref，**顯式**驗證新 head 是舊 head 的後代，
//!   再以帶 old OID 的 `update-ref` 前進追蹤 ref。不依賴 fetch 不加 `+` 的隱含行為（風險 17）。
//! - 每次取得 head 都檢查整棵 tree：只能有 allowlist 路徑、且皆為一般檔案（S05、S08）。
//! - 連不上遠端（`ls-remote`／`fetch` 失敗）回 [`StorageError::Unreachable`]，供上層區分「離線」與竄改類錯誤（D19）。

mod path;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use amagi_git_adapter::{is_full_sha1, validate_remote_url, Git, GitError, RunOpts, UrlError};
use thiserror::Error;

pub use path::{is_object_id, is_project_id, StoragePath};

/// storage 遠端分支。
pub const REMOTE_BRANCH: &str = "refs/heads/main";
/// 鏡像內記錄「最後一次驗證過的遠端 head」的追蹤 ref。
pub const TRACKING_REF: &str = "refs/remotes/storage/main";
/// 外層 commit 訊息與身份固定為通用文字，不含專案名、分支或 SHA。
pub const COMMIT_MESSAGE: &str = "amagi-sync: publish";
const COMMIT_NAME: &str = "amagi-sync";
const COMMIT_EMAIL: &str = "sync@amagi.invalid";
const ZERO_OID: &str = "0000000000000000000000000000000000000000";

/// GitHub 一般 Git 單檔硬上限約 100 MiB；保守取 90 MiB（企劃 §7）。
pub const DEFAULT_MAX_FILE_BYTES: u64 = 90 * 1024 * 1024;
/// 單次發布的總量上限（保守值；GitHub 單次 push 上限遠高於此）。
pub const DEFAULT_MAX_PUBLISH_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("storage 路徑不在 allowlist：{0:?}")]
    BadPath(String),
    #[error("storage 內出現 allowlist 以外的項目：{0}")]
    UnexpectedEntry(String),
    #[error("storage 遠端 head 不是先前已驗證版本的後代（疑似回滾或改寫）：{old} → {new}")]
    Rewound { old: String, new: String },
    #[error("檔案 {path} 大小 {len} 超過上限 {limit}")]
    TooLarge { path: String, len: u64, limit: u64 },
    #[error("單次發布總量 {total} 超過上限 {limit}")]
    PublishTooLarge { total: u64, limit: u64 },
    #[error("這次發布不會改變 storage 的任何內容")]
    NoChange,
    #[error("同一路徑同時要寫入與刪除：{0}")]
    ConflictingChange(String),
    #[error("storage 歷史出現 merge commit（我方發布一律為線性歷史）：{0}")]
    NonLinearHistory(String),
    #[error("storage URL 無效：{0}")]
    BadUrl(#[from] UrlError),
    /// `detail`：判定依據的診斷（已遮罩的 Git exit code／stderr，或比對到的 parent）；不影響分類。
    #[error("待發布 commit 與準備時不符或已不在鏡像中{}", stale_detail(.detail))]
    StalePrepared { detail: Option<String> },
    #[error("鏡像不是 bare repository：{0}")]
    NotBare(PathBuf),
    #[error("Git 輸出無法解析：{0}")]
    Unexpected(String),
    #[error("I/O 錯誤：{0}")]
    Io(String),
    /// 連不上保管庫遠端：`ls-remote`／`fetch` 指令本身失敗（網路、認證、遠端不存在等）。
    /// 訊息與原本的 Git 錯誤相同；呼叫端以 [`StorageError::is_unreachable`] 判別，不得比對字串（D19）。
    #[error(transparent)]
    Unreachable(GitError),
}

fn stale_detail(detail: &Option<String>) -> String {
    match detail {
        Some(d) => format!("（{d}）"),
        None => String::new(),
    }
}

impl StorageError {
    /// 是否屬於「連不上保管庫」這一類。回滾、改寫、tree 不合規、解析失敗等一律為 `false`。
    pub fn is_unreachable(&self) -> bool {
        matches!(self, StorageError::Unreachable(_))
    }
}

/// 遠端指令（`ls-remote`／`fetch`）的失敗歸為「連不上保管庫」；無法啟動 Git 等本機問題維持原分類。
fn remote_failure(e: StorageError) -> StorageError {
    match e {
        StorageError::Git(g @ GitError::Failed { .. }) => StorageError::Unreachable(g),
        other => other,
    }
}

/// 發布結果。網路中斷等「結果未知」以 `Err` 回傳，呼叫端須以 [`StorageProvider::contains`] 查證。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishOutcome {
    Published {
        commit: String,
    },
    /// 遠端拒絕（通常是遠端已前進）。`reason` 為 Git 的拒絕說明。
    Rejected {
        reason: String,
    },
}

/// 已在本機組好、尚未推送的發布。只能由 [`StorageProvider::prepare`] 產生。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedPublish {
    base: Option<String>,
    commit: String,
    total_bytes: u64,
}

impl PreparedPublish {
    /// 發布前提的遠端 head；`None` 表示首次發布。
    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }
    /// 待發布的 storage commit；崩潰或回應遺失後以此查證遠端。
    pub fn commit(&self) -> &str {
        &self.commit
    }
    /// 本次新增或更新的檔案總位元組數。
    pub fn total_bytes(&self) -> u64 {
        self.total_bytes
    }
}

/// storage tree 內的一個檔案：路徑與其 blob 物件 ID（內容相同則 blob 相同，可用來判斷是否已處理過）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageEntry {
    pub path: StoragePath,
    pub blob: String,
}

/// storage 後端需提供的語意（ARCHITECTURE.md §5）。
pub trait StorageProvider {
    /// 取得遠端目前 head 並驗證只會前進；遠端分支不存在回傳 `None`。
    fn fetch_head(&self) -> Result<Option<String>, StorageError>;
    /// 最後一次驗證過的遠端 head（本機記錄，不連網）。
    fn last_verified_head(&self) -> Result<Option<String>, StorageError>;
    /// 讀取某 head 下的檔案；不存在回傳 `None`。
    fn read(&self, head: &str, path: &StoragePath) -> Result<Option<Vec<u8>>, StorageError>;
    /// 第一階段：以 `base` 為前提，在本機組出待發布 commit，**不碰遠端**。
    /// 呼叫端應先把 [`PreparedPublish::commit`] 與 operation_id 持久化成功，才進入第二階段（T03、T04）。
    fn prepare(
        &self,
        base: Option<&str>,
        files: &[(StoragePath, Vec<u8>)],
    ) -> Result<PreparedPublish, StorageError>;
    /// 第二階段：non-force push 已準備好的 commit。
    /// 網路中斷等「結果未知」以 `Err` 回傳，呼叫端以 `prepared.commit()` 經 [`StorageProvider::contains`] 查證。
    fn publish_prepared(&self, prepared: &PreparedPublish) -> Result<PublishOutcome, StorageError>;
    /// `commit` 是否已在 `head` 的歷史中（查證結果未知的發布，T04）。只看本機鏡像，`head` 須先經 `fetch_head` 取得。
    fn contains(&self, head: &str, commit: &str) -> Result<bool, StorageError>;
    /// 由新到舊列出 `head` 歷史中改動過 `path` 的 commit，遇到 `stop_at` 即停止（不含）。
    fn versions_of(
        &self,
        head: &str,
        path: &StoragePath,
        stop_at: Option<&str>,
    ) -> Result<Vec<String>, StorageError>;
    /// 啟動清理：刪除崩潰後可能殘留的一次性 ref。回傳刪除數量。
    fn cleanup(&self) -> Result<usize, StorageError>;
}

/// 以本機 bare 鏡像操作 Git 遠端的 storage。
pub struct GitStorage {
    git: Git,
    mirror: PathBuf,
    /// `--git-dir=<鏡像>`：明確指定 repo，不依賴 cwd 探索。
    /// 使用者若設定 `safe.bareRepository=explicit`，以 cwd 探索 bare repo 會被 Git 拒絕。
    git_dir_arg: String,
    url: String,
    no_hooks: PathBuf,
    max_file: u64,
    max_publish: u64,
}

static SEQ: AtomicU64 = AtomicU64::new(0);

fn unique(tag: &str) -> String {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{tag}-{}-{t}-{n}", std::process::id())
}

impl GitStorage {
    /// 開啟（不存在則建立）`mirror` 這個 bare 鏡像，對應遠端 `url`。
    /// 不寫入任何 remote 設定；URL 每次呼叫時明確傳入。
    pub fn open(git: Git, mirror: &Path, url: &str) -> Result<GitStorage, StorageError> {
        validate_remote_url(url)?;
        if !mirror.exists() {
            let parent = mirror
                .parent()
                .ok_or_else(|| StorageError::Io("鏡像路徑沒有上層目錄".into()))?;
            let m = mirror
                .to_str()
                .ok_or_else(|| StorageError::Io("鏡像路徑非 Unicode".into()))?;
            git.run_ok(parent, &["init", "--bare", "-q", "-b", "main", m])?;
        }
        let git_dir_arg = format!(
            "--git-dir={}",
            mirror
                .to_str()
                .ok_or_else(|| StorageError::Io("鏡像路徑非 Unicode".into()))?
        );
        // 以 --git-dir 指向非 Git 目錄（例如一般工作目錄的根）時 rev-parse 會失敗，同樣視為非 bare
        let bare = git.run(mirror, &[&git_dir_arg, "rev-parse", "--is-bare-repository"])?;
        if !bare.success() || bare.text() != "true" {
            return Err(StorageError::NotBare(mirror.to_path_buf()));
        }
        // 空的 hooks 目錄：避免使用者 global 的 core.hooksPath 在鏡像上執行
        let no_hooks = mirror.join("amagi-no-hooks");
        std::fs::create_dir_all(&no_hooks).map_err(|e| StorageError::Io(e.to_string()))?;
        Ok(GitStorage {
            git,
            mirror: mirror.to_path_buf(),
            git_dir_arg,
            url: url.to_string(),
            no_hooks,
            max_file: DEFAULT_MAX_FILE_BYTES,
            max_publish: DEFAULT_MAX_PUBLISH_BYTES,
        })
    }

    /// 調整大小上限（測試用，或日後依官方限制調整）。
    pub fn with_limits(mut self, max_file: u64, max_publish: u64) -> GitStorage {
        self.max_file = max_file;
        self.max_publish = max_publish;
        self
    }

    pub fn mirror(&self) -> &Path {
        &self.mirror
    }

    /// 以與發布相同的 Git 設定與認證（同一鏡像、同一 URL）執行 `ls-remote`，確認遠端可存取。
    /// 只讀取遠端 ref 清單，不寫入鏡像或遠端；失敗回 [`StorageError::Unreachable`]（訊息已遮罩）。
    pub fn check_remote_access(&self) -> Result<(), StorageError> {
        self.run_ok(&["ls-remote", "--", &self.url, REMOTE_BRANCH])
            .map(|_| ())
            .map_err(remote_failure)
    }

    fn args<'a>(&'a self, hooks: &'a str, rest: &[&'a str]) -> Vec<&'a str> {
        let mut v = vec![
            self.git_dir_arg.as_str(),
            "-c",
            hooks,
            "-c",
            "core.fsmonitor=false",
            "-c",
            "commit.gpgSign=false",
        ];
        v.extend_from_slice(rest);
        v
    }

    fn hooks_arg(&self) -> String {
        format!("core.hooksPath={}", self.no_hooks.display())
    }

    fn run(&self, rest: &[&str]) -> Result<amagi_git_adapter::GitOutput, StorageError> {
        let h = self.hooks_arg();
        Ok(self.git.run(&self.mirror, &self.args(&h, rest))?)
    }

    fn run_ok(&self, rest: &[&str]) -> Result<String, StorageError> {
        let h = self.hooks_arg();
        Ok(self.git.run_ok(&self.mirror, &self.args(&h, rest))?)
    }

    fn run_ok_with(&self, rest: &[&str], opts: &RunOpts) -> Result<String, StorageError> {
        let h = self.hooks_arg();
        Ok(self
            .git
            .run_ok_with(&self.mirror, &self.args(&h, rest), opts)?)
    }

    fn rev_opt(&self, rev: &str) -> Result<Option<String>, StorageError> {
        let o = self.run(&["rev-parse", "--verify", "-q", rev])?;
        Ok(if o.success() { Some(o.text()) } else { None })
    }

    fn sha(s: String) -> Result<String, StorageError> {
        if is_full_sha1(&s) {
            Ok(s)
        } else {
            Err(StorageError::Unexpected(format!("非 SHA-1：{s:?}")))
        }
    }

    /// 整棵 tree 只能有 allowlist 路徑，且皆為 `100644 blob`。
    fn check_tree(&self, commit: &str) -> Result<(), StorageError> {
        let out = self.run(&["ls-tree", "-r", "-z", "--full-tree", commit])?;
        if !out.success() {
            return Err(StorageError::Unexpected("無法列出 storage tree".into()));
        }
        for rec in out.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let rec = String::from_utf8_lossy(rec);
            let (meta, path) = rec
                .split_once('\t')
                .ok_or_else(|| StorageError::Unexpected("ls-tree 格式".into()))?;
            let mut m = meta.split(' ');
            let (mode, kind) = (m.next().unwrap_or(""), m.next().unwrap_or(""));
            if mode != "100644" || kind != "blob" || StoragePath::parse(path).is_err() {
                return Err(StorageError::UnexpectedEntry(format!(
                    "{mode} {kind} {path}"
                )));
            }
        }
        Ok(())
    }

    /// 列出 `head` 下所有檔案（路徑與 blob ID），依路徑排序。只看本機鏡像，`head` 須先經 `fetch_head` 取得。
    /// 出現 allowlist 以外的項目即回錯（與 [`Self::check_tree`] 相同標準）。
    pub fn list(&self, head: &str) -> Result<Vec<StorageEntry>, StorageError> {
        let head = Self::sha(head.to_string())?;
        let out = self.run(&["ls-tree", "-r", "-z", "--full-tree", &head])?;
        if !out.success() {
            return Err(StorageError::Unexpected("無法列出 storage tree".into()));
        }
        let mut entries = vec![];
        for rec in out.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let rec = String::from_utf8_lossy(rec);
            let (meta, path) = rec
                .split_once('\t')
                .ok_or_else(|| StorageError::Unexpected("ls-tree 格式".into()))?;
            let parts: Vec<&str> = meta.split(' ').collect();
            let parsed = StoragePath::parse(path);
            match (parts.as_slice(), parsed) {
                (["100644", "blob", blob], Ok(path)) => entries.push(StorageEntry {
                    path,
                    blob: Self::sha(blob.to_string())?,
                }),
                _ => return Err(StorageError::UnexpectedEntry(rec.to_string())),
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    /// 同 [`StorageProvider::prepare`]，另可刪除檔案（D21：邀請包用完即刪）。
    /// - `remove` 中不存在於 `base` 的路徑視為已刪除，不算錯誤；
    /// - 同一路徑不得同時出現在 `files` 與 `remove`；
    /// - 結果與 `base` 完全相同（沒有任何實際變更）回 [`StorageError::NoChange`]，不產生空 commit。
    pub fn prepare_changes(
        &self,
        base: Option<&str>,
        files: &[(StoragePath, Vec<u8>)],
        remove: &[StoragePath],
    ) -> Result<PreparedPublish, StorageError> {
        if files.is_empty() && remove.is_empty() {
            return Err(StorageError::Unexpected("沒有要發布的檔案".into()));
        }
        if let Some(p) = remove.iter().find(|r| files.iter().any(|(f, _)| f == *r)) {
            return Err(StorageError::ConflictingChange(p.to_string()));
        }
        // 預檢：任何檔案超限即停止，不建 commit、不 push（T05）
        let mut total = 0u64;
        for (p, bytes) in files {
            let len = bytes.len() as u64;
            if len > self.max_file {
                return Err(StorageError::TooLarge {
                    path: p.to_string(),
                    len,
                    limit: self.max_file,
                });
            }
            total += len;
        }
        if total > self.max_publish {
            return Err(StorageError::PublishTooLarge {
                total,
                limit: self.max_publish,
            });
        }
        let base = base.map(|b| Self::sha(b.to_string())).transpose()?;
        let index = self.mirror.join(unique("amagi-index"));
        let index_os = index.as_os_str().to_os_string();
        let env_index = [("GIT_INDEX_FILE", index_os.as_os_str())];
        let with_index = RunOpts {
            env: &env_index,
            stdin: None,
        };
        let commit = (|| -> Result<String, StorageError> {
            match &base {
                Some(b) => self.run_ok_with(&["read-tree", b], &with_index)?,
                None => self.run_ok_with(&["read-tree", "--empty"], &with_index)?,
            };
            if !remove.is_empty() {
                // bare 鏡像沒有工作目錄，`--force-remove` 不能用；以 `--index-info` 的 mode 0 移除項目。
                // 路徑皆經 allowlist 驗證（不含空白、控制字元或引號），可直接逐行寫入。
                let mut info = String::new();
                for p in remove {
                    info.push_str(&format!("0 {ZERO_OID}\t{}\n", p.as_str()));
                }
                self.run_ok_with(
                    &["update-index", "--index-info"],
                    &RunOpts {
                        env: &env_index,
                        stdin: Some(info.as_bytes()),
                    },
                )?;
            }
            for (p, bytes) in files {
                let blob = Self::sha(self.run_ok_with(
                    &["hash-object", "-w", "--no-filters", "--stdin"],
                    &RunOpts {
                        env: &[],
                        stdin: Some(bytes),
                    },
                )?)?;
                let info = format!("100644,{blob},{}", p.as_str());
                self.run_ok_with(
                    &["update-index", "--add", "--cacheinfo", &info],
                    &with_index,
                )?;
            }
            let tree = Self::sha(self.run_ok_with(&["write-tree"], &with_index)?)?;
            if let Some(b) = &base {
                let base_tree = Self::sha(self.run_ok(&["rev-parse", &format!("{b}^{{tree}}")])?)?;
                if base_tree == tree {
                    return Err(StorageError::NoChange);
                }
            }
            let ident = [
                ("GIT_AUTHOR_NAME", std::ffi::OsStr::new(COMMIT_NAME)),
                ("GIT_AUTHOR_EMAIL", std::ffi::OsStr::new(COMMIT_EMAIL)),
                ("GIT_COMMITTER_NAME", std::ffi::OsStr::new(COMMIT_NAME)),
                ("GIT_COMMITTER_EMAIL", std::ffi::OsStr::new(COMMIT_EMAIL)),
            ];
            let mut args = vec!["commit-tree", "--no-gpg-sign", &tree];
            if let Some(b) = &base {
                args.extend(["-p", b]);
            }
            args.extend(["-m", COMMIT_MESSAGE]);
            let commit = Self::sha(self.run_ok_with(
                &args,
                &RunOpts {
                    env: &ident,
                    stdin: None,
                },
            )?)?;
            // 上傳前 allowlist 檢查（整棵 tree，含沿用自 base 的檔案）
            self.check_tree(&commit)?;
            Ok(commit)
        })();
        let _ = std::fs::remove_file(&index);
        Ok(PreparedPublish {
            base,
            commit: commit?,
            total_bytes: total,
        })
    }

    fn is_ancestor(&self, a: &str, b: &str) -> Result<bool, StorageError> {
        let o = self.run(&["merge-base", "--is-ancestor", a, b])?;
        match o.code {
            0 => Ok(true),
            1 => Ok(false),
            _ => Err(StorageError::Unexpected(format!(
                "merge-base --is-ancestor 失敗：{}",
                o.stderr.trim()
            ))),
        }
    }
}

impl StorageProvider for GitStorage {
    fn fetch_head(&self) -> Result<Option<String>, StorageError> {
        let ls = self
            .run_ok(&["ls-remote", "--", &self.url, REMOTE_BRANCH])
            .map_err(remote_failure)?;
        if ls.is_empty() {
            return Ok(None);
        }
        let incoming = format!("refs/amagi/incoming/{}", unique("h"));
        // 抓到一次性 ref（允許任意移動），之後自行驗證 ancestry
        let spec = format!("+{REMOTE_BRANCH}:{incoming}");
        let result = (|| {
            self.run_ok(&[
                "fetch",
                "--no-tags",
                "--no-write-fetch-head",
                "--",
                &self.url,
                &spec,
            ])
            .map_err(remote_failure)?;
            let new = Self::sha(self.run_ok(&["rev-parse", "--verify", &incoming])?)?;
            let old = self.rev_opt(TRACKING_REF)?;
            if let Some(old) = &old {
                if old != &new && !self.is_ancestor(old, &new)? {
                    return Err(StorageError::Rewound {
                        old: old.clone(),
                        new,
                    });
                }
            }
            // 我方發布一律單一 parent；出現 merge 即拒絕，確保 versions_of 的 --first-parent 不漏版本
            let range = match &old {
                Some(o) => format!("{o}..{new}"),
                None => new.clone(),
            };
            let merges = self.run_ok(&["rev-list", "--merges", "--max-count=1", &range])?;
            if !merges.is_empty() {
                return Err(StorageError::NonLinearHistory(merges));
            }
            self.check_tree(&new)?;
            // 帶 old OID 的 compare-and-swap：期間若有人移動追蹤 ref 即失敗
            let expect = old.as_deref().unwrap_or(ZERO_OID);
            self.run_ok(&["update-ref", TRACKING_REF, &new, expect])?;
            Ok(Some(new))
        })();
        let _ = self.run(&["update-ref", "-d", &incoming]);
        result
    }

    fn last_verified_head(&self) -> Result<Option<String>, StorageError> {
        self.rev_opt(TRACKING_REF)
    }

    fn read(&self, head: &str, path: &StoragePath) -> Result<Option<Vec<u8>>, StorageError> {
        let head = Self::sha(head.to_string())?;
        let ls = self.run(&["ls-tree", "-z", &head, "--", path.as_str()])?;
        if !ls.success() {
            return Err(StorageError::Unexpected("ls-tree 失敗".into()));
        }
        let rec = String::from_utf8_lossy(&ls.stdout);
        let rec = rec.trim_end_matches('\0');
        if rec.is_empty() {
            return Ok(None);
        }
        let (meta, p) = rec
            .split_once('\t')
            .ok_or_else(|| StorageError::Unexpected("ls-tree 格式".into()))?;
        let parts: Vec<&str> = meta.split(' ').collect();
        if parts.len() != 3 || parts[0] != "100644" || parts[1] != "blob" || p != path.as_str() {
            return Err(StorageError::UnexpectedEntry(rec.to_string()));
        }
        let blob = Self::sha(parts[2].to_string())?;
        // 讀取端大小上限：惡意遠端可放入超大 blob，先查大小再讀
        let size: u64 = self
            .run_ok(&["cat-file", "-s", &blob])?
            .parse()
            .map_err(|_| StorageError::Unexpected("blob 大小無法解析".into()))?;
        if size > self.max_file {
            return Err(StorageError::TooLarge {
                path: path.to_string(),
                len: size,
                limit: self.max_file,
            });
        }
        let out = self.run(&["cat-file", "blob", &blob])?;
        if !out.success() {
            // 分類不變；保留經遮罩的 exit code 與 stderr（全套並行時曾在此偶發失敗，原本無任何診斷）
            let diag = GitError::Failed {
                args: format!("cat-file blob {blob}"),
                code: out.code,
                stderr: amagi_git_adapter::redact_text(out.stderr.trim()),
            };
            return Err(StorageError::Unexpected(format!("讀取 blob 失敗：{diag}")));
        }
        Ok(Some(out.stdout))
    }

    fn prepare(
        &self,
        base: Option<&str>,
        files: &[(StoragePath, Vec<u8>)],
    ) -> Result<PreparedPublish, StorageError> {
        if files.is_empty() {
            return Err(StorageError::Unexpected("沒有要發布的檔案".into()));
        }
        self.prepare_changes(base, files, &[])
    }

    fn publish_prepared(&self, prepared: &PreparedPublish) -> Result<PublishOutcome, StorageError> {
        // 防呆：commit 須仍在鏡像中，且 parent 與準備時的 base 一致
        let commit = Self::sha(prepared.commit.clone())?;
        let parents = self.run(&["rev-list", "--parents", "-n", "1", &commit])?;
        if !parents.success() {
            // 分類不變（仍為 StalePrepared），但保留經遮罩的 exit code 與 stderr：
            // 非零退出不一定代表 commit 已消失（審查曾見 exit -1、stderr 空白的子行程異常）
            let diag = GitError::Failed {
                args: format!("rev-list --parents -n 1 {commit}"),
                code: parents.code,
                stderr: amagi_git_adapter::redact_text(parents.stderr.trim()),
            };
            return Err(StorageError::StalePrepared {
                detail: Some(diag.to_string()),
            });
        }
        let line = parents.text();
        let mut it = line.split(' ');
        let listed = it.next();
        let parent: Vec<&str> = it.collect();
        let expected: Vec<&str> = prepared.base.iter().map(String::as_str).collect();
        if listed != Some(commit.as_str()) || parent != expected {
            return Err(StorageError::StalePrepared {
                detail: Some(format!(
                    "rev-list 回報 {line:?}，準備時的 base 為 {expected:?}"
                )),
            });
        }
        let spec = format!("{commit}:{REMOTE_BRANCH}");
        let out = self.run(&["push", "--porcelain", "--", &self.url, &spec])?;
        if out.success() {
            return Ok(PublishOutcome::Published { commit });
        }
        // `--porcelain` 下被拒的 ref 以 '!' 開頭；其他失敗（網路等）結果未知
        let stdout = String::from_utf8_lossy(&out.stdout);
        if let Some(line) = stdout.lines().find(|l| l.starts_with('!')) {
            let reason = line.splitn(3, '\t').nth(2).unwrap_or(line).to_string();
            return Ok(PublishOutcome::Rejected { reason });
        }
        Err(StorageError::Git(GitError::Failed {
            args: format!("push --porcelain <storage> {spec}"),
            code: out.code,
            stderr: amagi_git_adapter::redact_text(out.stderr.trim()),
        }))
    }

    fn contains(&self, head: &str, commit: &str) -> Result<bool, StorageError> {
        let head = Self::sha(head.to_string())?;
        let commit = Self::sha(commit.to_string())?;
        if !self
            .run(&["cat-file", "-e", &format!("{head}^{{commit}}")])?
            .success()
        {
            return Err(StorageError::Unexpected(
                "head 不在本機鏡像，須先 fetch_head".into(),
            ));
        }
        let exists = self
            .run(&["cat-file", "-e", &format!("{commit}^{{commit}}")])?
            .success();
        if !exists {
            return Ok(false);
        }
        self.is_ancestor(&commit, &head)
    }

    fn versions_of(
        &self,
        head: &str,
        path: &StoragePath,
        stop_at: Option<&str>,
    ) -> Result<Vec<String>, StorageError> {
        let head = Self::sha(head.to_string())?;
        let stop = stop_at.map(|s| Self::sha(s.to_string())).transpose()?;
        let excl = stop.as_ref().map(|s| format!("^{s}"));
        let mut args = vec!["rev-list", "--first-parent", head.as_str()];
        if let Some(e) = &excl {
            args.push(e);
        }
        args.extend(["--", path.as_str()]);
        let out = self.run_ok(&args)?;
        out.lines()
            .map(|l| Self::sha(l.to_string()))
            .collect::<Result<Vec<_>, _>>()
    }

    fn cleanup(&self) -> Result<usize, StorageError> {
        let refs = self.run_ok(&[
            "for-each-ref",
            "--format=%(refname)",
            "refs/amagi/incoming/",
        ])?;
        let mut n = 0;
        for r in refs.lines().filter(|l| !l.is_empty()) {
            self.run_ok(&["update-ref", "-d", r])?;
            n += 1;
        }
        Ok(n)
    }
}
