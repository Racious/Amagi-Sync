//! Amagi Sync 本機資料庫（SQLite）。
//!
//! - 只存快取、路徑對應、**信任狀態**與操作紀錄；不存任何金鑰、token 或原始碼。
//! - 遠端 manifest 才是共享狀態；本機資料不能取代遠端版本檢查（企劃 §3）。
//! - 信任狀態持久化是 R1 的後續（D11）：曾驗證過的 generation／digest 不因重開機、
//!   刪除 amagi ref 或重新 clone 而消失；只會前進，倒退與分叉一律拒絕。

mod lock;

use std::path::Path;

use amagi_git_adapter::{is_full_sha1, redact_text, validate_branch_name, validate_remote_url};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use thiserror::Error;

pub use lock::SyncLock;

const SCHEMA_VERSION: i64 = 1;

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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustState {
    pub generation: u64,
    pub manifest_digest: String,
    pub storage_head: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    Push,
    Pull,
    Fetch,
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
        }
    }
    fn parse(s: &str) -> Res<OpKind> {
        Ok(match s {
            "push" => OpKind::Push,
            "pull" => OpKind::Pull,
            "fetch" => OpKind::Fetch,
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
        if !is_uuid(project_id) {
            return Err(invalid("project_id 須為小寫 UUID"));
        }
        let repo = repo_path
            .to_str()
            .filter(|_| repo_path.is_absolute())
            .ok_or_else(|| invalid("專案路徑須為絕對路徑且為有效 Unicode"))?;
        if branches.is_empty() {
            return Err(invalid("至少要選定一個分支"));
        }
        for b in branches {
            validate_branch_name(b).map_err(|e| invalid(format!("分支 {b:?}：{e}")))?;
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO projects(project_id,storage_id,repo_path,created_at) VALUES(?1,?2,?3,?4)",
            params![project_id, storage_id, repo, now()],
        )?;
        for b in branches {
            tx.execute(
                "INSERT INTO project_branches(project_id,branch) VALUES(?1,?2)",
                params![project_id, b],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn branches_of(&self, project_id: &str) -> Res<Vec<String>> {
        let mut st = self
            .conn
            .prepare("SELECT branch FROM project_branches WHERE project_id=?1 ORDER BY branch")?;
        let rows = st.query_map(params![project_id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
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
        tx.commit()?;
        Ok(())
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
