//! Amagi Sync 本機資料庫（SQLite）。
//!
//! - 只存快取、路徑對應、**信任狀態**與操作紀錄；不存任何金鑰、token 或原始碼。
//! - 遠端 manifest 才是共享狀態；本機資料不能取代遠端版本檢查（企劃 §3）。
//! - 信任狀態持久化是 R1 的後續（D11）：曾驗證過的 generation／digest 不因重開機、
//!   刪除 amagi ref 或重新 clone 而消失；只會前進，倒退與分叉一律拒絕。
//! - 專案 allowlist（D18）：分支（至少一個）＋ tag（可為空）；同類內名稱不得只有大小寫不同。
//!   schema v2 新增 `project_tags` 表，v1 資料原樣保留。
//! - 已發布狀態快取（D19）：每專案「最後一次確認的已發布狀態」（generation、storage head、確認時間、
//!   ref → SHA）。**只供顯示**（離線時標記「未確認」），任何同步判斷都不得讀取；schema v3 新增，v2 資料原樣保留。
//! - 裝置生命週期（D20）：schema v4 新增信任錨點（匯入信任清單檔時寫入；不以 `projects` 為外鍵，
//!   專案尚未登記也可保存；只許前進）、首次信任是否經錨點、已接受的已撤銷簽署者版本（逐一記 digest），
//!   並重建 `operations` 表以加入 `accept_revoked` 操作種類。v3 資料原樣保留。

mod lock;

use std::collections::BTreeMap;
use std::path::Path;

use amagi_git_adapter::{is_full_sha1, redact_text, validate_branch_name, validate_remote_url};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use thiserror::Error;

pub use lock::SyncLock;

const SCHEMA_VERSION: i64 = 5;

/// v5（D21）：信任清單檔的處理紀錄、信任變動通知、雜項設定值。三張都是新表，不動既有資料。
const SCHEMA_V5: &str = r#"
CREATE TABLE IF NOT EXISTS trust_files(
  device_id    TEXT PRIMARY KEY,
  blob         TEXT NOT NULL,
  outcome      TEXT NOT NULL CHECK(outcome IN ('imported','skipped')),
  processed_at INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS trust_events(
  event_id         INTEGER PRIMARY KEY AUTOINCREMENT,
  at               INTEGER NOT NULL,
  kind             TEXT NOT NULL CHECK(kind IN (
                     'device_added','recovery_added','device_revoked','self_revoked',
                     'invite_used','invite_expired','invite_cancelled')),
  device_id        TEXT NOT NULL,
  source_device_id TEXT,
  acknowledged     INTEGER NOT NULL DEFAULT 0 CHECK(acknowledged IN (0,1))
) STRICT;

CREATE TABLE IF NOT EXISTS meta(
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
"#;

/// v4（D20）：信任錨點、首次信任來源、已接受的已撤銷簽署者版本；`operations` 加入 `accept_revoked`。
/// SQLite 無法修改 CHECK 條件，`operations` 以「建新表 → 依 rowid 複製 → 換名」重建（沒有其他表參照它）。
/// 新表用 `IF NOT EXISTS`：測試以「刪除較新表、退回版本號」模擬舊資料庫時，v4 的表仍在，重跑不得失敗。
const SCHEMA_V4: &str = r#"
CREATE TABLE IF NOT EXISTS trust_anchors(
  project_id       TEXT PRIMARY KEY,
  generation       INTEGER NOT NULL CHECK(generation >= 1),
  manifest_digest  TEXT NOT NULL,
  storage_head     TEXT NOT NULL,
  signer_device_id TEXT NOT NULL,
  imported_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS trust_anchor_refs(
  project_id TEXT NOT NULL REFERENCES trust_anchors(project_id),
  kind       TEXT NOT NULL CHECK(kind IN ('branch','tag')),
  name       TEXT NOT NULL,
  PRIMARY KEY(project_id, kind, name)
) STRICT;

CREATE TABLE IF NOT EXISTS first_trust(
  project_id  TEXT PRIMARY KEY REFERENCES projects(project_id),
  via_anchor  INTEGER NOT NULL CHECK(via_anchor IN (0,1)),
  recorded_at INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS revoked_acceptances(
  project_id      TEXT NOT NULL REFERENCES projects(project_id),
  manifest_digest TEXT NOT NULL,
  generation      INTEGER NOT NULL CHECK(generation >= 1),
  target_digest   TEXT NOT NULL,
  accepted_at     INTEGER NOT NULL,
  PRIMARY KEY(project_id, manifest_digest)
) STRICT;

CREATE TABLE operations_v4(
  operation_id   TEXT PRIMARY KEY,
  project_id     TEXT NOT NULL REFERENCES projects(project_id),
  kind           TEXT NOT NULL CHECK(kind IN ('push','pull','fetch','accept_revoked')),
  state          TEXT NOT NULL CHECK(state IN ('started','publishing','succeeded','failed','unknown')),
  base_head      TEXT,
  planned_commit TEXT,
  generation     INTEGER,
  started_at     INTEGER NOT NULL,
  finished_at    INTEGER,
  detail         TEXT
) STRICT;
INSERT INTO operations_v4(operation_id,project_id,kind,state,base_head,planned_commit,generation,started_at,finished_at,detail)
  SELECT operation_id,project_id,kind,state,base_head,planned_commit,generation,started_at,finished_at,detail
  FROM operations ORDER BY rowid;
DROP TABLE operations;
ALTER TABLE operations_v4 RENAME TO operations;
"#;

/// v3（D19）：最後確認的已發布狀態快取（只供顯示）。v2 資料原樣保留。
const SCHEMA_V3: &str = r#"
CREATE TABLE published_cache(
  project_id   TEXT PRIMARY KEY REFERENCES projects(project_id),
  generation   INTEGER NOT NULL CHECK(generation >= 1),
  storage_head TEXT NOT NULL,
  confirmed_at INTEGER NOT NULL
) STRICT;

CREATE TABLE published_cache_refs(
  project_id TEXT NOT NULL REFERENCES published_cache(project_id),
  ref_name   TEXT NOT NULL,
  sha        TEXT NOT NULL,
  PRIMARY KEY(project_id, ref_name)
) STRICT;
"#;

/// v2（D18）：專案層級的 tag allowlist。v1 資料原樣保留。
const SCHEMA_V2: &str = r#"
CREATE TABLE project_tags(
  project_id TEXT NOT NULL REFERENCES projects(project_id),
  tag        TEXT NOT NULL,
  PRIMARY KEY(project_id, tag)
) STRICT;
"#;

const SCHEMA_V1: &str = r#"
CREATE TABLE storages(
  storage_id         TEXT PRIMARY KEY,
  url                TEXT NOT NULL UNIQUE,
  mirror_path        TEXT NOT NULL UNIQUE,
  last_verified_head TEXT,
  created_at         INTEGER NOT NULL
) STRICT;

CREATE TABLE projects(
  project_id  TEXT PRIMARY KEY,
  storage_id  TEXT NOT NULL REFERENCES storages(storage_id),
  repo_path   TEXT NOT NULL UNIQUE,
  created_at  INTEGER NOT NULL
) STRICT;

CREATE TABLE project_branches(
  project_id TEXT NOT NULL REFERENCES projects(project_id),
  branch     TEXT NOT NULL,
  PRIMARY KEY(project_id, branch)
) STRICT;

-- 不設 ON DELETE CASCADE：信任狀態不應因專案設定變動而消失
CREATE TABLE trust_state(
  project_id      TEXT PRIMARY KEY REFERENCES projects(project_id),
  generation      INTEGER NOT NULL CHECK(generation >= 1),
  manifest_digest TEXT NOT NULL,
  storage_head    TEXT NOT NULL,
  updated_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE operations(
  operation_id   TEXT PRIMARY KEY,
  project_id     TEXT NOT NULL REFERENCES projects(project_id),
  kind           TEXT NOT NULL CHECK(kind IN ('push','pull','fetch')),
  state          TEXT NOT NULL CHECK(state IN ('started','publishing','succeeded','failed','unknown')),
  base_head      TEXT,
  planned_commit TEXT,
  generation     INTEGER,
  started_at     INTEGER NOT NULL,
  finished_at    INTEGER,
  detail         TEXT
) STRICT;
"#;

#[derive(Debug, Error)]
pub enum JournalError {
    #[error("資料庫錯誤：{0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("I/O 錯誤：{0}")]
    Io(String),
    #[error("資料庫版本 {found} 比程式支援的 {supported} 新，請更新 Amagi Sync")]
    TooNew { found: i64, supported: i64 },
    #[error("輸入無效：{0}")]
    Invalid(String),
    #[error("找不到：{0}")]
    NotFound(String),
    #[error("manifest 回滾：遠端 generation {found} 低於本機已信任的 {trusted}")]
    Rollback { trusted: u64, found: u64 },
    #[error("manifest 分叉：generation {generation} 與本機已信任版本的 digest 不同")]
    Fork { generation: u64 },
    #[error("狀態已被其他操作改變（預期 {expected:?}，實際 {actual:?}）")]
    Conflict {
        expected: Option<String>,
        actual: Option<String>,
    },
    #[error("另一個 Amagi Sync 操作正在進行（UI 或 CLI），請稍後再試")]
    Busy,
}

type Res<T> = Result<T, JournalError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageRow {
    pub storage_id: String,
    pub url: String,
    pub mirror_path: String,
    pub last_verified_head: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRow {
    pub project_id: String,
    pub storage_id: String,
    pub repo_path: String,
    pub branches: Vec<String>,
    pub tags: Vec<String>,
}

/// 檢查一組 allowlist（D18）：至少一個分支；名稱皆通過嚴格驗證；同類內不得重複、
/// 也不得只有大小寫不同（Windows 檔案系統不分大小寫，loose ref 會互相覆蓋）。
pub fn validate_allowlist(branches: &[&str], tags: &[&str]) -> Result<(), JournalError> {
    if branches.is_empty() {
        return Err(invalid("至少要選定一個分支"));
    }
    for (what, names) in [("分支", branches), ("tag", tags)] {
        let mut seen = std::collections::BTreeSet::new();
        for n in names {
            validate_branch_name(n).map_err(|e| invalid(format!("{what} {n:?}：{e}")))?;
            if !seen.insert(n.to_ascii_lowercase()) {
                return Err(invalid(format!(
                    "{what} {n:?} 與其他名稱重複或只有大小寫不同"
                )));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustState {
    pub generation: u64,
    pub manifest_digest: String,
    pub storage_head: String,
}

/// 最後一次確認的已發布狀態（D19）。只供顯示，不得作為同步判斷依據。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedCache {
    pub generation: u64,
    pub storage_head: String,
    /// 確認時間（Unix 秒）
    pub confirmed_at: i64,
    /// 已發布的全部 ref（完整名稱 → SHA；tag 為原始物件 SHA）
    pub refs: BTreeMap<String, String>,
}

/// 信任錨點（D20）：由可信裝置簽署的信任清單檔帶來的「此專案已知可信的版本」與 allowlist。
/// 只供新裝置首次信任時檢查 manifest 鏈；不是信任點，不代表本機已驗證過。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustAnchor {
    pub project_id: String,
    pub generation: u64,
    pub manifest_digest: String,
    pub storage_head: String,
    /// allowlist：分支（至少一個）
    pub branches: Vec<String>,
    /// allowlist：tag（可為空）
    pub tags: Vec<String>,
    /// 簽署信任清單檔的裝置
    pub signer_device_id: String,
}

/// 信任清單檔（`trust/<device_id>.age`）某一版內容的處理結果（D21）。
/// 只記「同一份內容不必再處理」的結果；簽署者尚未受信任等日後可能改變的情況不記錄。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustFileOutcome {
    /// 已驗證並併入本機可信清單（含「內容與本機相同、無變更」）
    Imported,
    /// 這份內容永遠不會被採用（解不開、格式錯誤、簽署者已撤銷等）
    Skipped,
}

impl TrustFileOutcome {
    fn as_str(self) -> &'static str {
        match self {
            TrustFileOutcome::Imported => "imported",
            TrustFileOutcome::Skipped => "skipped",
        }
    }
    fn parse(s: &str) -> Res<TrustFileOutcome> {
        Ok(match s {
            "imported" => TrustFileOutcome::Imported,
            "skipped" => TrustFileOutcome::Skipped,
            _ => return Err(JournalError::Invalid(format!("未知信任清單檔結果 {s}"))),
        })
    }
}

/// 信任變動通知的種類（D21）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrustEventKind {
    /// 經其他裝置的信任清單檔得知並加入的裝置
    DeviceAdded,
    /// 經其他裝置的信任清單檔得知並加入的復原金鑰
    RecoveryAdded,
    /// 經其他裝置的信任清單檔得知並撤銷的裝置
    DeviceRevoked,
    /// 其他裝置的信任清單檔把本機列為已撤銷（該檔不會被採用）
    SelfRevoked,
    /// 本機發出的邀請已被使用
    InviteUsed,
    /// 本機發出的邀請逾期未使用，已自動作廢
    InviteExpired,
    /// 本機發出的邀請已被取消
    InviteCancelled,
}

impl TrustEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TrustEventKind::DeviceAdded => "device_added",
            TrustEventKind::RecoveryAdded => "recovery_added",
            TrustEventKind::DeviceRevoked => "device_revoked",
            TrustEventKind::SelfRevoked => "self_revoked",
            TrustEventKind::InviteUsed => "invite_used",
            TrustEventKind::InviteExpired => "invite_expired",
            TrustEventKind::InviteCancelled => "invite_cancelled",
        }
    }
    fn parse(s: &str) -> Res<TrustEventKind> {
        Ok(match s {
            "device_added" => TrustEventKind::DeviceAdded,
            "recovery_added" => TrustEventKind::RecoveryAdded,
            "device_revoked" => TrustEventKind::DeviceRevoked,
            "self_revoked" => TrustEventKind::SelfRevoked,
            "invite_used" => TrustEventKind::InviteUsed,
            "invite_expired" => TrustEventKind::InviteExpired,
            "invite_cancelled" => TrustEventKind::InviteCancelled,
            _ => return Err(JournalError::Invalid(format!("未知信任通知種類 {s}"))),
        })
    }
}

/// 一筆信任變動通知。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustEvent {
    pub event_id: i64,
    /// Unix 秒
    pub at: i64,
    pub kind: TrustEventKind,
    /// 受影響的裝置（或復原金鑰）
    pub device_id: String,
    /// 消息來源：簽署該信任清單檔的裝置；本機自己的動作為 `None`
    pub source_device_id: Option<String>,
    pub acknowledged: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    Push,
    Pull,
    Fetch,
    /// 明確接受已撤銷裝置簽署的版本（D20）
    AcceptRevoked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpState {
    Started,
    /// 已組好 storage commit、即將或正在 push；崩潰後須查證遠端（T04）
    Publishing,
    Succeeded,
    Failed,
    /// 結果未知（例如 push 回應遺失），須以 planned_commit 查證
    Unknown,
}

impl OpKind {
    fn as_str(self) -> &'static str {
        match self {
            OpKind::Push => "push",
            OpKind::Pull => "pull",
            OpKind::Fetch => "fetch",
            OpKind::AcceptRevoked => "accept_revoked",
        }
    }
    fn parse(s: &str) -> Res<OpKind> {
        Ok(match s {
            "push" => OpKind::Push,
            "pull" => OpKind::Pull,
            "fetch" => OpKind::Fetch,
            "accept_revoked" => OpKind::AcceptRevoked,
            _ => return Err(JournalError::Invalid(format!("未知操作種類 {s}"))),
        })
    }
}

impl OpState {
    fn as_str(self) -> &'static str {
        match self {
            OpState::Started => "started",
            OpState::Publishing => "publishing",
            OpState::Succeeded => "succeeded",
            OpState::Failed => "failed",
            OpState::Unknown => "unknown",
        }
    }
    fn parse(s: &str) -> Res<OpState> {
        Ok(match s {
            "started" => OpState::Started,
            "publishing" => OpState::Publishing,
            "succeeded" => OpState::Succeeded,
            "failed" => OpState::Failed,
            "unknown" => OpState::Unknown,
            _ => return Err(JournalError::Invalid(format!("未知操作狀態 {s}"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub operation_id: String,
    pub project_id: String,
    pub kind: OpKind,
    pub state: OpState,
    pub base_head: Option<String>,
    pub planned_commit: Option<String>,
    pub generation: Option<u64>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub detail: Option<String>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

fn invalid(msg: impl Into<String>) -> JournalError {
    JournalError::Invalid(msg.into())
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')))
}

fn is_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

fn check_sha(s: &str, what: &str) -> Res<()> {
    if is_full_sha1(s) {
        Ok(())
    } else {
        Err(invalid(format!("{what} 不是 SHA-1")))
    }
}

fn gen_u64(v: i64) -> Res<u64> {
    u64::try_from(v).map_err(|_| invalid("generation 為負數"))
}

fn gen_i64(v: u64) -> Res<i64> {
    i64::try_from(v).map_err(|_| invalid("generation 過大"))
}

/// 讀出某專案的分支或 tag 名稱（依名稱排序）。`table`／`col` 只由本模組以常數傳入。
fn names_of(conn: &Connection, table: &str, col: &str, project_id: &str) -> Res<Vec<String>> {
    let sql = format!("SELECT {col} FROM {table} WHERE project_id=?1 ORDER BY {col}");
    let mut st = conn.prepare(&sql)?;
    let rows = st.query_map(params![project_id], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn insert_refs(conn: &Connection, project_id: &str, branches: &[&str], tags: &[&str]) -> Res<()> {
    for b in branches {
        conn.execute(
            "INSERT INTO project_branches(project_id,branch) VALUES(?1,?2)",
            params![project_id, b],
        )?;
    }
    for t in tags {
        conn.execute(
            "INSERT INTO project_tags(project_id,tag) VALUES(?1,?2)",
            params![project_id, t],
        )?;
    }
    Ok(())
}

fn ensure_project(conn: &Connection, project_id: &str) -> Res<()> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM projects WHERE project_id=?1",
        params![project_id],
        |r| r.get(0),
    )?;
    if n == 1 {
        Ok(())
    } else {
        Err(JournalError::NotFound(format!("project {project_id}")))
    }
}

fn remove_name(list: &mut Vec<String>, name: &str, what: &str) -> Res<()> {
    let before = list.len();
    list.retain(|x| x != name);
    if list.len() == before {
        return Err(invalid(format!("allowlist 沒有{what} {name:?}")));
    }
    Ok(())
}

pub struct Journal {
    conn: Connection,
}

impl Journal {
    pub fn open(path: &Path) -> Res<Journal> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// 測試用的記憶體資料庫。
    pub fn open_in_memory() -> Res<Journal> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Res<Journal> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        let mut j = Journal { conn };
        j.migrate()?;
        Ok(j)
    }

    fn migrate(&mut self) -> Res<()> {
        let v: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if v > SCHEMA_VERSION {
            return Err(JournalError::TooNew {
                found: v,
                supported: SCHEMA_VERSION,
            });
        }
        if v < 1 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA_V1)?;
            tx.pragma_update(None, "user_version", 1)?;
            tx.commit()?;
        }
        if v < 2 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA_V2)?;
            tx.pragma_update(None, "user_version", 2)?;
            tx.commit()?;
        }
        if v < 3 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA_V3)?;
            tx.pragma_update(None, "user_version", 3)?;
            tx.commit()?;
        }
        if v < 4 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA_V4)?;
            tx.pragma_update(None, "user_version", 4)?;
            tx.commit()?;
        }
        if v < 5 {
            let tx = self
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate)?;
            tx.execute_batch(SCHEMA_V5)?;
            tx.pragma_update(None, "user_version", 5)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Res<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    // ───────────── storage ─────────────

    pub fn add_storage(&self, storage_id: &str, url: &str, mirror_path: &Path) -> Res<()> {
        if !is_uuid(storage_id) {
            return Err(invalid("storage_id 須為小寫 UUID"));
        }
        // URL 不得夾帶帳密或可能含 token 的參數；認證交給 Git Credential Manager 或 SSH
        validate_remote_url(url).map_err(|e| invalid(format!("storage URL：{e}")))?;
        let mirror = mirror_path
            .to_str()
            .filter(|_| mirror_path.is_absolute())
            .ok_or_else(|| invalid("鏡像路徑須為絕對路徑且為有效 Unicode"))?;
        self.conn.execute(
            "INSERT INTO storages(storage_id,url,mirror_path,created_at) VALUES(?1,?2,?3,?4)",
            params![storage_id, url, mirror, now()],
        )?;
        Ok(())
    }

    /// 以 URL 查 storage 列（`storages.url` 唯一）。供設定保管庫時沿用先前中斷留下的同 URL 列（冪等）。
    pub fn storage_by_url(&self, url: &str) -> Res<Option<StorageRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT storage_id,url,mirror_path,last_verified_head FROM storages WHERE url=?1",
                params![url],
                |r| {
                    Ok(StorageRow {
                        storage_id: r.get(0)?,
                        url: r.get(1)?,
                        mirror_path: r.get(2)?,
                        last_verified_head: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn storage(&self, storage_id: &str) -> Res<Option<StorageRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT storage_id,url,mirror_path,last_verified_head FROM storages WHERE storage_id=?1",
                params![storage_id],
                |r| {
                    Ok(StorageRow {
                        storage_id: r.get(0)?,
                        url: r.get(1)?,
                        mirror_path: r.get(2)?,
                        last_verified_head: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// 以 compare-and-swap 記錄最後驗證過的 storage head（呼叫端須已確認只前進）。
    pub fn set_storage_head(&self, storage_id: &str, expected: Option<&str>, new: &str) -> Res<()> {
        check_sha(new, "storage head")?;
        let n = self.conn.execute(
            "UPDATE storages SET last_verified_head=?1 WHERE storage_id=?2 AND last_verified_head IS ?3",
            params![new, storage_id, expected],
        )?;
        if n == 1 {
            return Ok(());
        }
        let actual = self
            .storage(storage_id)?
            .ok_or_else(|| JournalError::NotFound(format!("storage {storage_id}")))?
            .last_verified_head;
        Err(JournalError::Conflict {
            expected: expected.map(str::to_string),
            actual,
        })
    }

    // ───────────── projects ─────────────

    pub fn add_project(
        &mut self,
        project_id: &str,
        storage_id: &str,
        repo_path: &Path,
        branches: &[&str],
    ) -> Res<()> {
        self.add_project_refs(project_id, storage_id, repo_path, branches, &[])
    }

    /// 登記專案與其 allowlist（分支至少一個、tag 可為空；D18）。
    pub fn add_project_refs(
        &mut self,
        project_id: &str,
        storage_id: &str,
        repo_path: &Path,
        branches: &[&str],
        tags: &[&str],
    ) -> Res<()> {
        if !is_uuid(project_id) {
            return Err(invalid("project_id 須為小寫 UUID"));
        }
        let repo = repo_path
            .to_str()
            .filter(|_| repo_path.is_absolute())
            .ok_or_else(|| invalid("專案路徑須為絕對路徑且為有效 Unicode"))?;
        validate_allowlist(branches, tags)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO projects(project_id,storage_id,repo_path,created_at) VALUES(?1,?2,?3,?4)",
            params![project_id, storage_id, repo, now()],
        )?;
        insert_refs(&tx, project_id, branches, tags)?;
        tx.commit()?;
        Ok(())
    }

    /// 把整個資料庫寫成 `dest` 的一致快照（`VACUUM INTO`；`dest` 不可已存在）。
    ///
    /// 供「接上既有資料夾」在暫存的副本上試登記並驗證，正式資料在驗證通過前完全不動（r3 審查 G3）。
    pub fn copy_to(&self, dest: &Path) -> Res<()> {
        let dest = dest.to_str().ok_or_else(|| {
            JournalError::Invalid(format!("路徑不是有效的 UTF-8：{}", dest.display()))
        })?;
        self.conn.execute("VACUUM INTO ?1", params![dest])?;
        Ok(())
    }

    /// 以新的整組 allowlist 取代（新機還原時採用 manifest 的 ref 集合；D18 決定 9）。
    pub fn set_allowlist(&mut self, project_id: &str, branches: &[&str], tags: &[&str]) -> Res<()> {
        validate_allowlist(branches, tags)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_project(&tx, project_id)?;
        tx.execute(
            "DELETE FROM project_branches WHERE project_id=?1",
            params![project_id],
        )?;
        tx.execute(
            "DELETE FROM project_tags WHERE project_id=?1",
            params![project_id],
        )?;
        insert_refs(&tx, project_id, branches, tags)?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_branch(&mut self, project_id: &str, branch: &str) -> Res<()> {
        self.edit_allowlist(project_id, |b, _| {
            b.push(branch.to_string());
            Ok(())
        })
    }

    /// 移除分支；至少須保留一個。已發布的分支移除後，Fetch 會因 manifest 含 allowlist 以外的 ref 而停止。
    pub fn remove_branch(&mut self, project_id: &str, branch: &str) -> Res<()> {
        self.edit_allowlist(project_id, |b, _| remove_name(b, branch, "分支"))
    }

    pub fn add_tag(&mut self, project_id: &str, tag: &str) -> Res<()> {
        self.edit_allowlist(project_id, |_, t| {
            t.push(tag.to_string());
            Ok(())
        })
    }

    pub fn remove_tag(&mut self, project_id: &str, tag: &str) -> Res<()> {
        self.edit_allowlist(project_id, |_, t| remove_name(t, tag, "tag"))
    }

    /// 讀出目前 allowlist、套用變更、整組重新驗證後寫回（同一交易）。
    fn edit_allowlist(
        &mut self,
        project_id: &str,
        f: impl FnOnce(&mut Vec<String>, &mut Vec<String>) -> Res<()>,
    ) -> Res<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_project(&tx, project_id)?;
        let mut b = names_of(&tx, "project_branches", "branch", project_id)?;
        let mut t = names_of(&tx, "project_tags", "tag", project_id)?;
        f(&mut b, &mut t)?;
        let br: Vec<&str> = b.iter().map(String::as_str).collect();
        let tr: Vec<&str> = t.iter().map(String::as_str).collect();
        validate_allowlist(&br, &tr)?;
        tx.execute(
            "DELETE FROM project_branches WHERE project_id=?1",
            params![project_id],
        )?;
        tx.execute(
            "DELETE FROM project_tags WHERE project_id=?1",
            params![project_id],
        )?;
        insert_refs(&tx, project_id, &br, &tr)?;
        tx.commit()?;
        Ok(())
    }

    fn branches_of(&self, project_id: &str) -> Res<Vec<String>> {
        names_of(&self.conn, "project_branches", "branch", project_id)
    }

    fn tags_of(&self, project_id: &str) -> Res<Vec<String>> {
        names_of(&self.conn, "project_tags", "tag", project_id)
    }

    fn project_where(&self, sql_where: &str, arg: &str) -> Res<Option<ProjectRow>> {
        let sql = format!("SELECT project_id,storage_id,repo_path FROM projects WHERE {sql_where}");
        let row = self
            .conn
            .query_row(&sql, params![arg], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .optional()?;
        match row {
            None => Ok(None),
            Some((project_id, storage_id, repo_path)) => Ok(Some(ProjectRow {
                branches: self.branches_of(&project_id)?,
                tags: self.tags_of(&project_id)?,
                project_id,
                storage_id,
                repo_path,
            })),
        }
    }

    pub fn project(&self, project_id: &str) -> Res<Option<ProjectRow>> {
        self.project_where("project_id=?1", project_id)
    }

    pub fn project_by_path(&self, repo_path: &Path) -> Res<Option<ProjectRow>> {
        match repo_path.to_str() {
            Some(p) => self.project_where("repo_path=?1", p),
            None => Ok(None),
        }
    }

    pub fn projects(&self) -> Res<Vec<ProjectRow>> {
        let ids: Vec<String> = {
            let mut st = self
                .conn
                .prepare("SELECT project_id FROM projects ORDER BY created_at, project_id")?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        ids.iter()
            .map(|id| {
                self.project(id)?
                    .ok_or_else(|| JournalError::NotFound(format!("project {id}")))
            })
            .collect()
    }

    // ───────────── 信任狀態（R1 持久化） ─────────────

    pub fn trust(&self, project_id: &str) -> Res<Option<TrustState>> {
        let row = self
            .conn
            .query_row(
                "SELECT generation,manifest_digest,storage_head FROM trust_state WHERE project_id=?1",
                params![project_id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )
            .optional()?;
        row.map(|(g, d, h)| {
            Ok(TrustState {
                generation: gen_u64(g)?,
                manifest_digest: d,
                storage_head: h,
            })
        })
        .transpose()
    }

    /// 記錄剛驗證通過的 manifest。只允許前進：
    /// - generation 較小 → [`JournalError::Rollback`]
    /// - generation 相同但 digest 不同 → [`JournalError::Fork`]
    /// - generation 相同且 digest 相同 → 只更新 storage head（其他專案的發布會推進 head）
    pub fn record_trust(
        &mut self,
        project_id: &str,
        generation: u64,
        manifest_digest: &str,
        storage_head: &str,
    ) -> Res<()> {
        self.write_trust(project_id, generation, manifest_digest, storage_head, None)
    }

    /// 同 [`Self::record_trust`]，並在**同一筆交易**內記下首次信任的來源（經錨點或 TOFU；只記第一次）。
    ///
    /// 兩者分開寫時，若信任點已寫入而來源未寫入，之後的驗證就不再是「首次」，來源永遠補不回（r5 審查 I3）。
    pub fn record_trust_first(
        &mut self,
        project_id: &str,
        generation: u64,
        manifest_digest: &str,
        storage_head: &str,
        via_anchor: bool,
    ) -> Res<()> {
        self.write_trust(
            project_id,
            generation,
            manifest_digest,
            storage_head,
            Some(via_anchor),
        )
    }

    fn write_trust(
        &mut self,
        project_id: &str,
        generation: u64,
        manifest_digest: &str,
        storage_head: &str,
        first_via_anchor: Option<bool>,
    ) -> Res<()> {
        if generation == 0 || !is_digest(manifest_digest) {
            return Err(invalid("generation 或 manifest digest 格式錯誤"));
        }
        check_sha(storage_head, "storage head")?;
        let g = gen_i64(generation)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let cur: Option<(i64, String)> = tx
            .query_row(
                "SELECT generation,manifest_digest FROM trust_state WHERE project_id=?1",
                params![project_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((cg, cd)) = cur {
            let cg = gen_u64(cg)?;
            if generation < cg {
                return Err(JournalError::Rollback {
                    trusted: cg,
                    found: generation,
                });
            }
            if generation == cg && cd != manifest_digest {
                return Err(JournalError::Fork { generation });
            }
        }
        tx.execute(
            "INSERT INTO trust_state(project_id,generation,manifest_digest,storage_head,updated_at)
             VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(project_id) DO UPDATE SET
               generation=excluded.generation,
               manifest_digest=excluded.manifest_digest,
               storage_head=excluded.storage_head,
               updated_at=excluded.updated_at",
            params![project_id, g, manifest_digest, storage_head, now()],
        )?;
        if let Some(via_anchor) = first_via_anchor {
            tx.execute(
                "INSERT OR IGNORE INTO first_trust(project_id,via_anchor,recorded_at) VALUES(?1,?2,?3)",
                params![project_id, i64::from(via_anchor), now()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ───────────── 已發布狀態快取（D19，只供顯示） ─────────────

    /// 最後一次確認的已發布狀態；從未確認過回傳 `None`。
    pub fn published_cache(&self, project_id: &str) -> Res<Option<PublishedCache>> {
        let row = self
            .conn
            .query_row(
                "SELECT generation,storage_head,confirmed_at FROM published_cache WHERE project_id=?1",
                params![project_id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
            )
            .optional()?;
        let Some((g, head, at)) = row else {
            return Ok(None);
        };
        let mut st = self.conn.prepare(
            "SELECT ref_name,sha FROM published_cache_refs WHERE project_id=?1 ORDER BY ref_name",
        )?;
        let refs = st
            .query_map(params![project_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        Ok(Some(PublishedCache {
            generation: gen_u64(g)?,
            storage_head: head,
            confirmed_at: at,
            refs,
        }))
    }

    /// 記錄剛確認的已發布狀態（整筆取代，確認時間為現在）。呼叫端只能在 Fetch 完整驗證通過、
    /// 信任狀態已記錄之後呼叫。防呆：generation 不得低於既有快取。
    pub fn record_published(
        &mut self,
        project_id: &str,
        generation: u64,
        storage_head: &str,
        refs: &BTreeMap<String, String>,
    ) -> Res<()> {
        if generation == 0 {
            return Err(invalid("generation 格式錯誤"));
        }
        check_sha(storage_head, "storage head")?;
        for (r, sha) in refs {
            if !(r.starts_with("refs/heads/") || r.starts_with("refs/tags/")) {
                return Err(invalid(format!("不支援的 ref：{r:?}")));
            }
            check_sha(sha, "ref 目標")?;
        }
        let g = gen_i64(generation)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_project(&tx, project_id)?;
        let cur: Option<i64> = tx
            .query_row(
                "SELECT generation FROM published_cache WHERE project_id=?1",
                params![project_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(cg) = cur {
            let cg = gen_u64(cg)?;
            if generation < cg {
                return Err(JournalError::Rollback {
                    trusted: cg,
                    found: generation,
                });
            }
        }
        tx.execute(
            "DELETE FROM published_cache_refs WHERE project_id=?1",
            params![project_id],
        )?;
        tx.execute(
            "INSERT INTO published_cache(project_id,generation,storage_head,confirmed_at)
             VALUES(?1,?2,?3,?4)
             ON CONFLICT(project_id) DO UPDATE SET
               generation=excluded.generation,
               storage_head=excluded.storage_head,
               confirmed_at=excluded.confirmed_at",
            params![project_id, g, storage_head, now()],
        )?;
        for (r, sha) in refs {
            tx.execute(
                "INSERT INTO published_cache_refs(project_id,ref_name,sha) VALUES(?1,?2,?3)",
                params![project_id, r, sha],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ───────────── 信任錨點（D20） ─────────────

    pub fn anchor(&self, project_id: &str) -> Res<Option<TrustAnchor>> {
        let row = self
            .conn
            .query_row(
                "SELECT generation,manifest_digest,storage_head,signer_device_id FROM trust_anchors WHERE project_id=?1",
                params![project_id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()?;
        let Some((g, digest, head, signer)) = row else {
            return Ok(None);
        };
        let names = |kind: &str| -> Res<Vec<String>> {
            let mut st = self.conn.prepare(
                "SELECT name FROM trust_anchor_refs WHERE project_id=?1 AND kind=?2 ORDER BY name",
            )?;
            let rows = st.query_map(params![project_id, kind], |r| r.get::<_, String>(0))?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        };
        Ok(Some(TrustAnchor {
            project_id: project_id.to_string(),
            generation: gen_u64(g)?,
            manifest_digest: digest,
            storage_head: head,
            branches: names("branch")?,
            tags: names("tag")?,
            signer_device_id: signer,
        }))
    }

    /// 只檢查、不寫入：格式、allowlist，以及「只許前進」——既有錨點的 generation 較大 → `Rollback`；
    /// 相同 generation 但 digest 不同 → `Fork`。同一批內不得重複專案。
    pub fn check_anchors(&self, anchors: &[TrustAnchor]) -> Res<()> {
        let mut seen = std::collections::BTreeSet::new();
        for a in anchors {
            if !is_uuid(&a.project_id) || !is_uuid(&a.signer_device_id) {
                return Err(invalid("錨點的 project_id 或簽署裝置格式錯誤"));
            }
            if !seen.insert(a.project_id.as_str()) {
                return Err(invalid(format!("錨點重複：{}", a.project_id)));
            }
            if a.generation == 0 || !is_digest(&a.manifest_digest) {
                return Err(invalid("錨點的 generation 或 manifest digest 格式錯誤"));
            }
            gen_i64(a.generation)?;
            check_sha(&a.storage_head, "錨點的 storage head")?;
            let b: Vec<&str> = a.branches.iter().map(String::as_str).collect();
            let t: Vec<&str> = a.tags.iter().map(String::as_str).collect();
            validate_allowlist(&b, &t)?;
            if let Some(cur) = self.anchor(&a.project_id)? {
                if a.generation < cur.generation {
                    return Err(JournalError::Rollback {
                        trusted: cur.generation,
                        found: a.generation,
                    });
                }
                if a.generation == cur.generation && a.manifest_digest != cur.manifest_digest {
                    return Err(JournalError::Fork {
                        generation: a.generation,
                    });
                }
            }
        }
        Ok(())
    }

    /// 以單一交易寫入一批錨點（先整批檢查，任一不合即全部不寫）。相同 generation 且 digest 相同者不變。
    /// 回傳實際新增或前進的筆數。
    pub fn record_anchors(&mut self, anchors: &[TrustAnchor]) -> Res<usize> {
        self.check_anchors(anchors)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut n = 0;
        for a in anchors {
            let cur: Option<i64> = tx
                .query_row(
                    "SELECT generation FROM trust_anchors WHERE project_id=?1",
                    params![a.project_id],
                    |r| r.get(0),
                )
                .optional()?;
            let g = gen_i64(a.generation)?;
            if let Some(cg) = cur {
                // 交易內再檢查一次（防呆；check_anchors 已在交易外檢查過）
                if g < cg {
                    return Err(JournalError::Rollback {
                        trusted: gen_u64(cg)?,
                        found: a.generation,
                    });
                }
                if g == cg {
                    continue;
                }
            }
            tx.execute(
                "DELETE FROM trust_anchor_refs WHERE project_id=?1",
                params![a.project_id],
            )?;
            tx.execute(
                "INSERT INTO trust_anchors(project_id,generation,manifest_digest,storage_head,signer_device_id,imported_at)
                 VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(project_id) DO UPDATE SET
                   generation=excluded.generation,
                   manifest_digest=excluded.manifest_digest,
                   storage_head=excluded.storage_head,
                   signer_device_id=excluded.signer_device_id,
                   imported_at=excluded.imported_at",
                params![
                    a.project_id,
                    g,
                    a.manifest_digest,
                    a.storage_head,
                    a.signer_device_id,
                    now()
                ],
            )?;
            for (kind, names) in [("branch", &a.branches), ("tag", &a.tags)] {
                for name in names {
                    tx.execute(
                        "INSERT INTO trust_anchor_refs(project_id,kind,name) VALUES(?1,?2,?3)",
                        params![a.project_id, kind, name],
                    )?;
                }
            }
            n += 1;
        }
        tx.commit()?;
        Ok(n)
    }

    /// 記錄此專案首次信任的來源（經錨點或 TOFU）。只記第一次，之後呼叫不改變。
    pub fn record_first_trust(&self, project_id: &str, via_anchor: bool) -> Res<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO first_trust(project_id,via_anchor,recorded_at) VALUES(?1,?2,?3)",
            params![project_id, i64::from(via_anchor), now()],
        )?;
        Ok(())
    }

    /// 首次信任是否經錨點；`None` 表示尚未信任，或在 schema v4 之前即已信任（未記錄）。
    pub fn first_trust_via_anchor(&self, project_id: &str) -> Res<Option<bool>> {
        Ok(self
            .conn
            .query_row(
                "SELECT via_anchor FROM first_trust WHERE project_id=?1",
                params![project_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .map(|v| v == 1))
    }

    // ───────────── 信任清單檔與信任變動通知（D21） ─────────────

    /// 某裝置的信任清單檔上次處理的內容（blob ID）與結果；從未處理過為 `None`。
    pub fn trust_file(&self, device_id: &str) -> Res<Option<(String, TrustFileOutcome)>> {
        self.conn
            .query_row(
                "SELECT blob, outcome FROM trust_files WHERE device_id=?1",
                params![device_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
            .map(|(b, o)| Ok((b, TrustFileOutcome::parse(&o)?)))
            .transpose()
    }

    /// 記錄某裝置的信任清單檔這一版內容已處理（每台裝置只留最新一筆）。
    pub fn record_trust_file(
        &self,
        device_id: &str,
        blob: &str,
        outcome: TrustFileOutcome,
    ) -> Res<()> {
        if !is_uuid(device_id) {
            return Err(invalid("device_id 格式錯誤"));
        }
        check_sha(blob, "blob")?;
        self.conn.execute(
            "INSERT INTO trust_files(device_id,blob,outcome,processed_at) VALUES(?1,?2,?3,?4)
             ON CONFLICT(device_id) DO UPDATE SET blob=?2, outcome=?3, processed_at=?4",
            params![device_id, blob, outcome.as_str(), now()],
        )?;
        Ok(())
    }

    /// 新增一筆信任變動通知。
    pub fn add_trust_event(
        &self,
        kind: TrustEventKind,
        device_id: &str,
        source_device_id: Option<&str>,
    ) -> Res<()> {
        if !is_uuid(device_id) || source_device_id.is_some_and(|s| !is_uuid(s)) {
            return Err(invalid("device_id 格式錯誤"));
        }
        self.conn.execute(
            "INSERT INTO trust_events(at,kind,device_id,source_device_id) VALUES(?1,?2,?3,?4)",
            params![now(), kind.as_str(), device_id, source_device_id],
        )?;
        Ok(())
    }

    /// 信任變動通知，舊到新。`only_unacknowledged` 為真時只列尚未確認者。
    pub fn trust_events(&self, only_unacknowledged: bool) -> Res<Vec<TrustEvent>> {
        let sql = if only_unacknowledged {
            "SELECT event_id,at,kind,device_id,source_device_id,acknowledged FROM trust_events \
             WHERE acknowledged=0 ORDER BY event_id"
        } else {
            "SELECT event_id,at,kind,device_id,source_device_id,acknowledged FROM trust_events \
             ORDER BY event_id"
        };
        let mut st = self.conn.prepare(sql)?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(event_id, at, kind, device_id, source, ack)| {
                Ok(TrustEvent {
                    event_id,
                    at,
                    kind: TrustEventKind::parse(&kind)?,
                    device_id,
                    source_device_id: source,
                    acknowledged: ack == 1,
                })
            })
            .collect()
    }

    /// 把 `up_to_event_id`（含）之前的通知標為已確認；回傳本次標記的筆數。
    /// 以編號為界：確認當下之後才產生的通知不會被一併帶過。
    pub fn acknowledge_trust_events(&self, up_to_event_id: i64) -> Res<usize> {
        Ok(self.conn.execute(
            "UPDATE trust_events SET acknowledged=1 WHERE acknowledged=0 AND event_id<=?1",
            params![up_to_event_id],
        )?)
    }

    // ───────────── 雜項設定值 ─────────────

    pub fn meta(&self, key: &str) -> Res<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Res<()> {
        self.conn.execute(
            "INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn delete_meta(&self, key: &str) -> Res<()> {
        self.conn
            .execute("DELETE FROM meta WHERE key=?1", params![key])?;
        Ok(())
    }

    // ───────────── 已接受的已撤銷簽署者版本（D20） ─────────────

    /// 以單一交易記錄接受的版本（`versions`：信任點之後到目標為止、鏈上連續的每一代 (generation, digest)，
    /// 最後一筆為目標），並寫入一筆 `accept_revoked` 操作紀錄（狀態 succeeded）。
    pub fn accept_revoked(
        &mut self,
        project_id: &str,
        operation_id: &str,
        versions: &[(u64, String)],
        detail: &str,
    ) -> Res<()> {
        if !is_uuid(operation_id) {
            return Err(invalid("operation_id 須為小寫 UUID"));
        }
        let Some((target_gen, target)) = versions.last() else {
            return Err(invalid("沒有要接受的版本"));
        };
        for (g, d) in versions {
            if *g == 0 || !is_digest(d) {
                return Err(invalid("generation 或 manifest digest 格式錯誤"));
            }
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        ensure_project(&tx, project_id)?;
        let t = now();
        for (g, d) in versions {
            tx.execute(
                "INSERT OR IGNORE INTO revoked_acceptances(project_id,manifest_digest,generation,target_digest,accepted_at)
                 VALUES(?1,?2,?3,?4,?5)",
                params![project_id, d, gen_i64(*g)?, target, t],
            )?;
        }
        tx.execute(
            "INSERT INTO operations(operation_id,project_id,kind,state,generation,started_at,finished_at,detail)
             VALUES(?1,?2,'accept_revoked','succeeded',?3,?4,?4,?5)",
            params![
                operation_id,
                project_id,
                gen_i64(*target_gen)?,
                t,
                redact_text(detail)
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// 此 digest 是否為本機已明確接受的已撤銷簽署者版本。
    pub fn is_revoked_accepted(&self, project_id: &str, manifest_digest: &str) -> Res<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM revoked_acceptances WHERE project_id=?1 AND manifest_digest=?2",
            params![project_id, manifest_digest],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// 已接受的版本（generation、digest），依 generation 排序。
    pub fn revoked_acceptances(&self, project_id: &str) -> Res<Vec<(u64, String)>> {
        let mut st = self.conn.prepare(
            "SELECT generation,manifest_digest FROM revoked_acceptances WHERE project_id=?1 ORDER BY generation",
        )?;
        let rows = st
            .query_map(params![project_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(g, d)| Ok((gen_u64(g)?, d)))
            .collect()
    }

    // ───────────── 操作紀錄 ─────────────

    pub fn begin_op(&self, operation_id: &str, project_id: &str, kind: OpKind) -> Res<()> {
        if !is_uuid(operation_id) {
            return Err(invalid("operation_id 須為小寫 UUID"));
        }
        self.conn.execute(
            "INSERT INTO operations(operation_id,project_id,kind,state,started_at) VALUES(?1,?2,?3,'started',?4)",
            params![operation_id, project_id, kind.as_str(), now()],
        )?;
        Ok(())
    }

    /// push 前記錄即將發布的 storage commit；崩潰或回應遺失後據此查證（T03、T04）。
    pub fn mark_publishing(
        &self,
        operation_id: &str,
        base_head: Option<&str>,
        planned_commit: &str,
        generation: u64,
    ) -> Res<()> {
        if let Some(b) = base_head {
            check_sha(b, "base head")?;
        }
        check_sha(planned_commit, "planned commit")?;
        let n = self.conn.execute(
            "UPDATE operations SET state='publishing', base_head=?2, planned_commit=?3, generation=?4
             WHERE operation_id=?1 AND state IN ('started','publishing')",
            params![operation_id, base_head, planned_commit, gen_i64(generation)?],
        )?;
        if n == 1 {
            Ok(())
        } else {
            Err(JournalError::NotFound(format!(
                "進行中的操作 {operation_id}"
            )))
        }
    }

    /// 結束操作。`detail` 會再遮罩一次並截斷，避免錯誤訊息夾帶敏感資訊。
    pub fn finish_op(&self, operation_id: &str, state: OpState, detail: Option<&str>) -> Res<()> {
        if matches!(state, OpState::Started | OpState::Publishing) {
            return Err(invalid("結束狀態須為 succeeded、failed 或 unknown"));
        }
        let detail = detail.map(redact_text);
        let n = self.conn.execute(
            "UPDATE operations SET state=?2, finished_at=?3, detail=?4
             WHERE operation_id=?1 AND state IN ('started','publishing','unknown')",
            params![operation_id, state.as_str(), now(), detail],
        )?;
        if n == 1 {
            Ok(())
        } else {
            Err(JournalError::NotFound(format!(
                "未結束的操作 {operation_id}"
            )))
        }
    }

    pub fn operation(&self, operation_id: &str) -> Res<Option<Operation>> {
        self.ops_where("operation_id=?1", Some(operation_id))
            .map(|mut v| v.pop())
    }

    /// 尚未確定結果的操作（started／publishing／unknown），啟動時須逐一查證。
    pub fn unfinished_ops(&self) -> Res<Vec<Operation>> {
        self.ops_where("state IN ('started','publishing','unknown')", None)
    }

    /// 某專案的操作歷史，新到舊。
    pub fn history(&self, project_id: &str) -> Res<Vec<Operation>> {
        self.ops_where("project_id=?1", Some(project_id))
    }

    fn ops_where(&self, cond: &str, arg: Option<&str>) -> Res<Vec<Operation>> {
        let sql = format!(
            "SELECT operation_id,project_id,kind,state,base_head,planned_commit,generation,started_at,finished_at,detail
             FROM operations WHERE {cond} ORDER BY started_at DESC, rowid DESC"
        );
        let mut st = self.conn.prepare(&sql)?;
        let map = |r: &rusqlite::Row| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, Option<i64>>(8)?,
                r.get::<_, Option<String>>(9)?,
            ))
        };
        let rows = match arg {
            Some(a) => st
                .query_map(params![a], map)?
                .collect::<Result<Vec<_>, _>>()?,
            None => st.query_map([], map)?.collect::<Result<Vec<_>, _>>()?,
        };
        rows.into_iter()
            .map(|(id, p, k, s, b, c, g, sa, fa, d)| {
                Ok(Operation {
                    operation_id: id,
                    project_id: p,
                    kind: OpKind::parse(&k)?,
                    state: OpState::parse(&s)?,
                    base_head: b,
                    planned_commit: c,
                    generation: g.map(gen_u64).transpose()?,
                    started_at: sa,
                    finished_at: fa,
                    detail: d,
                })
            })
            .collect()
    }
}
