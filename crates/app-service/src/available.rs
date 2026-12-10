//! 可取回的專案清單（D21）：列出保管庫內本機解得開、且由可信裝置簽署的專案，讓新加入的電腦不必
//! 另外抄寫專案 ID 就能選擇要取回哪些專案。
//!
//! 這只是清單：每個專案只看最新一份 manifest 的簽章與格式。完整驗證（前代鏈接、信任錨點、回滾檢查）
//! 仍在實際取回（[`Service::restore`]）或 Pull 時由同步引擎進行。專案名稱取自 manifest 的顯示名稱
//! （發布端的資料夾名），只供顯示，不用於決定任何路徑。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use amagi_crypto::{decrypt_bytes_checked, open, CryptoError, VerifyingKey, MAX_MANIFEST_BYTES};
use amagi_git_adapter::Git;
use amagi_storage_git::StorageProvider;
use amagi_sync_core::{RefWrite, Relation};
use serde::Serialize;

use crate::{fail, msg, Res, Service};

/// 保管庫內一個可取回的專案。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AvailableProject {
    pub project_id: String,
    /// 顯示名稱；舊版程式發布、之後未再發布過的專案沒有名稱
    pub name: Option<String>,
    /// 最新一代
    pub generation: u64,
    /// 已發布的分支（短名）
    pub branches: Vec<String>,
    /// 已發布的 tag（短名）
    pub tags: Vec<String>,
    /// 最新一代的簽署裝置
    pub signer_device_id: String,
    /// 最新一代的發布時間（Unix 秒；僅供顯示）
    pub published_at: u64,
    /// 已登記在本機時，為本機的 repo 路徑
    pub registered_at: Option<PathBuf>,
}

/// 可取回專案清單。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AvailableProjects {
    /// 依名稱（無名稱者排最後）、再依專案 ID 排序
    pub projects: Vec<AvailableProject>,
    /// 尚未加密給本機的專案數：需在已有該專案的電腦上 Push 或輪替一次
    pub not_for_this_device: usize,
    /// 簽署者不可信、格式或簽章無效而未列出的專案數
    pub unverified: usize,
}

impl Service {
    /// 把本機既有的 clone 接上保管庫裡的同一專案（連網；不發布、不動工作區；r1 審查 R6）。
    ///
    /// 沿用保管庫裡的專案 ID，並以最新一代所列的**全部分支與 tag** 登記——接收端的登記必須涵蓋已發布的 ref
    /// （D18），只登記其中一個分支會讓多分支專案無法取得狀態。`branch` 為主要分支，須是已發布的分支。
    /// 本機尚未有的其他分支會顯示為待下載，Pull 時建立。
    ///
    /// **先確認這個資料夾真的是同一個專案，通過才登記**（r2 審查 F5、r3 審查 G3；`PROJECT_PLAN.md` 要求驗證
    /// 共同歷史）。整個流程只取一次鎖：
    /// 1. 必須是 Git 專案；
    /// 2. 在正式登記資料的暫存副本上試登記，取得保管庫的版本到隔離 ref（等同 Pull 的前半段，不動工作區與
    ///    分支），確認主要分支存在於本機，且沒有任何分支與已發布的歷史「沒有共同祖先」；
    /// 3. 通過才寫入正式登記。
    ///
    /// 第 2 步不過、或第 3 步寫不進去時，正式登記資料沒有變動；驗證時引擎**實際寫入**的隔離 ref 逐筆還原
    /// （寫入前不存在的刪除、原本有值的改回），且只動「目前仍是這次寫入的值」者——驗證期間其他操作寫的
    /// ref（例如另一個資料目錄的 Pull 留下的復原點）一律不碰（r4 審查 H1）。已被改動而未還原者連同原因一起回報。
    ///
    /// 通過後在正式登記資料上再查一次狀態，補上信任點、已發布快取與首次信任來源（驗證只寫在副本；
    /// r4 審查 H2）。這一步盡力而為：失敗不撤銷登記，原因放在 `status_note`。
    pub fn project_attach(
        &self,
        project_id: &str,
        repo: &Path,
        branch: &str,
    ) -> Res<crate::ProjectAdded> {
        let repo = crate::normalize(repo)?;
        // `.git` 可能是目錄（一般 repo）或檔案（worktree／submodule）
        if !repo.join(".git").exists() {
            return Err(msg(
                "找不到 Git 專案：接上既有資料夾需要已經 clone 好的資料夾；這台還沒有這個專案時請改用取回",
            ));
        }
        let _lock = self.lock()?;
        let found = self
            .available_projects_locked()?
            .projects
            .into_iter()
            .find(|p| p.project_id == project_id)
            .ok_or_else(|| msg("保管庫裡找不到這個專案，或這台電腦還讀不到它"))?;
        if let Some(at) = &found.registered_at {
            return Err(crate::ServiceError::Failed(format!(
                "這個專案已登記在本機：{}",
                at.display()
            )));
        }
        if !found.branches.iter().any(|b| b == branch) {
            return Err(crate::ServiceError::Failed(format!(
                "保管庫裡的這個專案沒有分支 {branch}；已發布的分支：{}",
                found.branches.join("、")
            )));
        }
        let mut branches = vec![branch.to_string()];
        branches.extend(found.branches.into_iter().filter(|b| b != branch));
        let tags = found.tags;
        let cfg = self.load_config()?;
        let sid = Self::storage_id(&cfg)?;
        let git = self.git(&cfg)?;
        let b: Vec<&str> = branches.iter().map(String::as_str).collect();
        let t: Vec<&str> = tags.iter().map(String::as_str).collect();
        let (checked, writes) = self.verify_attach(project_id, &sid, &repo, &b, &t, branch);
        if let Some(probe) = self.take_attach_probe() {
            probe(&repo);
        }
        let registered = checked.and_then(|()| {
            self.journal()?
                .add_project_refs(project_id, &sid, &repo, &b, &t)
                .map(|_| ())
                .map_err(fail)
        });
        if let Err(e) = registered {
            return Err(match undo_ref_writes(&git, &repo, &writes) {
                Ok(()) => e,
                Err(left) => crate::ServiceError::Failed(format!(
                    "{e}\n另外，驗證時寫入這個資料夾的 Amagi 參照 {left} 已被其他操作改動或無法寫入，保留未還原；不影響工作區與分支"
                )),
            });
        }
        let status_note = self
            .engine_run(&repo, |e| e.status().map_err(crate::sync_fail))
            .err()
            .map(|e| {
                format!("已接上，但尚未取得保管庫的最新狀態（{e}）；下次連線查詢狀態時會補上")
            });
        Ok(crate::ProjectAdded {
            project_id: project_id.to_string(),
            repo,
            branch: branch.to_string(),
            branches,
            tags,
            status_note,
        })
    }

    /// 在正式登記資料的暫存副本上試登記，取得保管庫的版本並確認 `repo` 與它有共同歷史。
    /// 只寫隔離 ref，不動工作區、分支與正式登記資料；副本用完即刪。
    /// 連同結果回傳引擎實際寫入的隔離 ref（不論成敗），供呼叫端在不登記時還原。
    fn verify_attach(
        &self,
        project_id: &str,
        storage_id: &str,
        repo: &Path,
        branches: &[&str],
        tags: &[&str],
        branch: &str,
    ) -> (Res<()>, Vec<RefWrite>) {
        let mut writes = vec![];
        if let Err(e) = std::fs::create_dir_all(self.tmp()) {
            return (Err(fail(e)), writes);
        }
        let copy = self
            .tmp()
            .join(format!("attach-{}.db", uuid::Uuid::new_v4()));
        let result = (|| {
            self.journal()?.copy_to(&copy).map_err(fail)?;
            let mut j = amagi_journal::Journal::open(&copy).map_err(fail)?;
            j.add_project_refs(project_id, storage_id, repo, branches, tags)
                .map_err(fail)?;
            let status = self
                .engine_run_in(&mut j, repo, |e| {
                    let s = e.status();
                    writes.extend_from_slice(e.isolated_ref_writes());
                    s.map_err(crate::sync_fail)
                })
                .map_err(|e| match e {
                    crate::ServiceError::Failed(m) => crate::ServiceError::Failed(format!(
                        "無法確認這個資料夾與保管庫裡的專案是同一個，未登記：{m}"
                    )),
                    other => other,
                })?;
            let unrelated = |r: &Option<Relation>| matches!(r, Some(Relation::Unrelated));
            if unrelated(&status.relation) || status.refs.iter().any(|r| unrelated(&r.relation)) {
                return Err(msg(
                    "這個資料夾與保管庫裡的專案沒有共同歷史，看起來不是同一個專案；未登記",
                ));
            }
            if status.relation.is_none() {
                return Err(crate::ServiceError::Failed(format!(
                    "這個資料夾沒有分支 {branch}（或它還沒有任何提交），無法確認是同一個專案；未登記。請改選這個資料夾已有的分支，或改用取回"
                )));
            }
            Ok(())
        })();
        for suffix in ["", "-wal", "-shm"] {
            let mut p = copy.clone().into_os_string();
            p.push(suffix);
            let _ = std::fs::remove_file(PathBuf::from(p));
        }
        (result, writes)
    }

    /// 列出保管庫內可取回的專案（連網；不發布、不改任何專案狀態）。
    pub fn available_projects(&self) -> Res<AvailableProjects> {
        let _lock = self.lock()?;
        self.available_projects_locked()
    }

    /// 同 [`Self::available_projects`]，呼叫端須已持有鎖。
    fn available_projects_locked(&self) -> Res<AvailableProjects> {
        self.trust_sync_quiet(true, false);
        let ctx = self.trust_ctx()?.ok_or_else(|| msg("尚未設定保管庫"))?;
        let mut out = AvailableProjects::default();
        let Some(head) = ctx.storage.fetch_head().map_err(fail)? else {
            return Ok(out);
        };
        let trust = ctx.ks.load_trust().map_err(fail)?;
        let mut signers: BTreeMap<String, VerifyingKey> = BTreeMap::new();
        for d in &trust.devices {
            signers.insert(d.device_id.clone(), d.parse_keys().map_err(fail)?.1);
        }
        let local = ctx.j.projects().map_err(fail)?;
        for e in ctx.storage.list(&head).map_err(fail)? {
            let Some(pid) = e.path.manifest_project_id() else {
                continue;
            };
            let Ok(Some(cipher)) = ctx.storage.read(&head, &e.path) else {
                out.unverified += 1;
                continue;
            };
            let plain = match decrypt_bytes_checked(&cipher, ctx.me.identity(), MAX_MANIFEST_BYTES)
            {
                Ok(p) => p,
                Err(CryptoError::NotARecipient) => {
                    out.not_for_this_device += 1;
                    continue;
                }
                Err(_) => {
                    out.unverified += 1;
                    continue;
                }
            };
            let m = match open(&plain, &signers) {
                Ok(m) if m.payload().project_id == pid => m,
                _ => {
                    out.unverified += 1;
                    continue;
                }
            };
            let p = m.payload();
            let short = |prefix: &str| -> Vec<String> {
                p.target_refs
                    .keys()
                    .filter_map(|r| r.strip_prefix(prefix))
                    .map(str::to_string)
                    .collect()
            };
            out.projects.push(AvailableProject {
                project_id: pid.to_string(),
                name: p.project_name.clone(),
                generation: p.generation,
                branches: short("refs/heads/"),
                tags: short("refs/tags/"),
                signer_device_id: p.device_id.clone(),
                published_at: p.created_at,
                registered_at: local
                    .iter()
                    .find(|l| l.project_id == pid)
                    .map(|l| PathBuf::from(&l.repo_path)),
            });
        }
        out.projects.sort_by(|a, b| {
            (a.name.is_none(), &a.name, &a.project_id).cmp(&(
                b.name.is_none(),
                &b.name,
                &b.project_id,
            ))
        });
        Ok(out)
    }
}

/// 還原引擎這次寫入的隔離 ref（r4 審查 H1）：由後往前，以帶舊值的 `update-ref` 把「目前仍是這次寫入的值」者
/// 改回寫入前的值（原本不存在的刪除）。已被其他操作改動者 Git 會拒絕，保留不動並回傳其名稱（以「、」分隔）。
fn undo_ref_writes(git: &Git, repo: &Path, writes: &[RefWrite]) -> Result<(), String> {
    let mut left: Vec<String> = vec![];
    for w in writes.iter().rev() {
        let r = match &w.old {
            None => git.run_ok(repo, &["update-ref", "-d", &w.name, &w.new]),
            Some(old) => git.run_ok(repo, &["update-ref", &w.name, old, &w.new]),
        };
        if r.is_err() && !left.contains(&w.name) {
            left.push(w.name.clone());
        }
    }
    if left.is_empty() {
        Ok(())
    } else {
        Err(left.join("、"))
    }
}
