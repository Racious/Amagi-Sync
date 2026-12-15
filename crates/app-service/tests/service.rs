//! M2 步驟 3（D19）：`Service` 層的離線狀態（T08）與批次（T07）。
//! 兩台「裝置」各有獨立資料目錄，保管庫為本機 bare repo；全部為合成資料，不連網。

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use amagi_app_service::dto::{BatchResultDto, StatusViewDto};
use amagi_app_service::{
    BatchEvent, BatchKind, BatchOutcome, BatchStatus, PlanAction, Service, ServiceError, StatusView,
};
use amagi_git_adapter::{ConfigPolicy, Git, GitExe, RunOpts};
use amagi_storage_git::StoragePath;
use amagi_sync_core::{PushOutcome, RefPushResult, Relation};

struct T {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    empty: PathBuf,
    remote: PathBuf,
}

const IDENT: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "t"),
    ("GIT_AUTHOR_EMAIL", "t@amagi.invalid"),
    ("GIT_COMMITTER_NAME", "t"),
    ("GIT_COMMITTER_EMAIL", "t@amagi.invalid"),
];

impl T {
    fn new() -> T {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let empty = root.join("empty.gitconfig");
        std::fs::write(&empty, b"").unwrap();
        let remote = root.join("vault.git");
        let t = T {
            _tmp: tmp,
            root,
            empty,
            remote,
        };
        t.g(
            &t.root,
            &[
                "init",
                "--bare",
                "-q",
                "-b",
                "main",
                t.remote.to_str().unwrap(),
            ],
        );
        t
    }

    fn git(&self) -> Git {
        Git::new(
            GitExe::discover().unwrap(),
            ConfigPolicy::Isolated {
                empty_config: self.empty.clone(),
            },
        )
    }

    fn g(&self, dir: &Path, args: &[&str]) -> String {
        self.git().run_ok(dir, args).unwrap()
    }

    fn g_id(&self, dir: &Path, args: &[&str]) -> String {
        let env: Vec<(&str, &OsStr)> = IDENT.iter().map(|(k, v)| (*k, OsStr::new(*v))).collect();
        self.git()
            .run_ok_with(
                dir,
                args,
                &RunOpts {
                    env: &env,
                    stdin: None,
                },
            )
            .unwrap()
    }

    fn url(&self) -> String {
        self.remote.to_str().unwrap().replace('\\', "/")
    }

    fn svc(&self, dev: &str) -> Service {
        Service::new(Some(self.root.join(format!("home-{dev}")))).unwrap()
    }

    /// 兩台裝置初始化、設定同一保管庫、互相配對。
    fn pair(&self) -> (Service, Service) {
        let (a, b) = (self.svc("a"), self.svc("b"));
        for s in [&a, &b] {
            s.init(None).unwrap();
            s.storage_add(&self.url()).unwrap();
        }
        for (me, peer) in [(&a, &b), (&b, &a)] {
            let p = peer.device_public().unwrap();
            let json = serde_json::to_vec(&p).unwrap();
            me.device_add(&json, &p.fingerprint()).unwrap();
        }
        (a, b)
    }

    fn repo(&self, name: &str) -> PathBuf {
        let r = self.root.join(name);
        std::fs::create_dir_all(&r).unwrap();
        self.g(&r, &["init", "-q", "-b", "main"]);
        self.commit(&r, "README.md", name.as_bytes());
        r
    }

    fn commit(&self, repo: &Path, file: &str, content: &[u8]) -> String {
        std::fs::write(repo.join(file), content).unwrap();
        self.g(repo, &["add", "--", file]);
        self.g_id(repo, &["commit", "-q", "-m", file]);
        self.head(repo)
    }

    fn head(&self, repo: &Path) -> String {
        self.g(repo, &["rev-parse", "HEAD"])
    }

    fn remote_head(&self) -> String {
        self.g(&self.remote, &["rev-parse", "refs/heads/main"])
    }

    fn remote_commits(&self) -> usize {
        self.g(&self.remote, &["rev-list", "--count", "refs/heads/main"])
            .parse()
            .unwrap()
    }

    /// 在遠端以目前 head 為 parent 造 commit，把 `path` 換成 `bytes`（模擬竄改）。
    fn forge(&self, path: &StoragePath, bytes: &[u8]) {
        let git = self.git();
        let parent = self.remote_head();
        let idx = self.root.join("forge-index");
        let env = [("GIT_INDEX_FILE", idx.as_os_str())];
        let opts = RunOpts {
            env: &env,
            stdin: None,
        };
        git.run_ok_with(&self.remote, &["read-tree", &parent], &opts)
            .unwrap();
        let blob = git
            .run_ok_with(
                &self.remote,
                &["hash-object", "-w", "--stdin"],
                &RunOpts {
                    env: &[],
                    stdin: Some(bytes),
                },
            )
            .unwrap();
        let info = format!("100644,{blob},{}", path.as_str());
        git.run_ok_with(
            &self.remote,
            &["update-index", "--add", "--cacheinfo", &info],
            &opts,
        )
        .unwrap();
        let tree = git
            .run_ok_with(&self.remote, &["write-tree"], &opts)
            .unwrap();
        let c = self.g_id(
            &self.remote,
            &["commit-tree", &tree, "-p", &parent, "-m", "forged"],
        );
        self.g(&self.remote, &["update-ref", "refs/heads/main", &c]);
        let _ = std::fs::remove_file(idx);
    }
}

fn stale(v: StatusView) -> (amagi_sync_core::StatusReport, i64, String) {
    match v {
        StatusView::Stale {
            report,
            confirmed_at,
            reason,
        } => (report, confirmed_at, reason),
        other => panic!("應為 Stale：{other:?}"),
    }
}

fn fresh(v: StatusView) -> (amagi_sync_core::StatusReport, Option<i64>) {
    match v {
        StatusView::Fresh {
            report,
            confirmed_at,
        } => (report, confirmed_at),
        other => panic!("應為 Fresh：{other:?}"),
    }
}

fn status_of(r: &amagi_app_service::BatchResult, repo: &Path) -> BatchStatus {
    let n = amagi_app_service::normalize(repo).unwrap();
    r.items
        .iter()
        .find(|i| i.repo == n)
        .unwrap_or_else(|| panic!("找不到 {}", repo.display()))
        .status
}

/// A 登記並首次發布 `name`；B 還原到 `<name>-b`。回傳 (A repo, B repo, project id)。
fn shared_project(t: &T, a: &Service, b: &Service, name: &str) -> (PathBuf, PathBuf, String) {
    let ra = t.repo(name);
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    assert!(matches!(
        a.push(&ra, false).unwrap(),
        PushOutcome::Published { .. }
    ));
    let rb = t.root.join(format!("{name}-b"));
    b.restore(&pid, &rb, "main").unwrap();
    (ra, rb, pid)
}

// ───────────── T08：status_view ─────────────

#[test]
fn t08_status_view_fresh_then_stale_offline_then_fresh_again() {
    let t = T::new();
    let (a, b) = t.pair();
    let (ra, rb, _) = shared_project(&t, &a, &b, "p1");
    let c1 = t.head(&rb);

    let (r, t0) = fresh(b.status_view(&rb).unwrap());
    let t0 = t0.expect("已發布專案的 Fresh 應有確認時間");
    assert_eq!(r.relation, Some(Relation::Equal));

    // A 之後再發布；B 離線
    let c2 = t.commit(&ra, "c2.txt", b"c2\n");
    a.push(&ra, false).unwrap();
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();

    // 離線＋有快取 → Stale：內容是離線前的確認值，不是遠端之後的新版本
    let (r, at, reason) = stale(b.status_view(&rb).unwrap());
    assert_eq!(at, t0);
    assert!(!reason.is_empty());
    assert_eq!(r.fetched.published.as_deref(), Some(c1.as_str()));
    assert_ne!(r.fetched.published.as_deref(), Some(c2.as_str()));
    assert_eq!(r.fetched.generation, Some(1));
    assert_eq!(r.relation, Some(Relation::Equal));
    // DTO：kind = stale
    let v = serde_json::to_value(StatusViewDto::from(b.status_view(&rb).unwrap())).unwrap();
    assert_eq!(v["kind"], "stale");
    assert_eq!(v["confirmed_at"], t0);
    assert_eq!(v["status"]["fetched"]["generation"], 1);
    // 既有 status 行為不變：離線照常回錯
    assert!(matches!(b.status(&rb), Err(ServiceError::Failed(_))));
    // 本機變更即時反映
    let local = t.commit(&rb, "local.txt", b"local\n");
    let (r, at, _) = stale(b.status_view(&rb).unwrap());
    assert_eq!(r.preflight.local.as_deref(), Some(local.as_str()));
    assert_eq!(r.relation, Some(Relation::Ahead(1)));
    assert_eq!(at, t0, "離線查詢不推進確認時間");

    // 離線且從未確認過（只在 B 登記、從未取得）→ 錯誤
    let lonely = t.repo("lonely");
    b.project_add(&lonely, "main", None).unwrap();
    assert!(matches!(
        b.status_view(&lonely),
        Err(ServiceError::Failed(_))
    ));

    // 恢復連線 → Fresh，看到新版本（B 本機另有 commit → 分歧）
    std::fs::rename(&away, &t.remote).unwrap();
    let (r, t1) = fresh(b.status_view(&rb).unwrap());
    assert!(t1.unwrap() >= t0);
    assert_eq!(r.fetched.published.as_deref(), Some(c2.as_str()));
    assert_eq!(r.fetched.generation, Some(2));
    assert_eq!(r.relation, Some(Relation::Diverged(1, 1)));
    // 從未發布的專案：Fresh、確認時間為 None
    let (_, none) = fresh(b.status_view(&lonely).unwrap());
    assert_eq!(none, None);
}

#[test]
fn t08_status_view_never_masks_tampering_rollback_missing_trust_or_revoked_signer() {
    for case in ["rollback", "tampered", "trust_missing", "revoked"] {
        let t = T::new();
        let (a, b) = t.pair();
        let (ra, rb, pid) = shared_project(&t, &a, &b, "p1");
        let g1 = t.remote_head();
        t.commit(&ra, "c2.txt", b"c2\n");
        a.push(&ra, false).unwrap();
        // B 確認到第 2 代（有快取）
        let (r, _) = fresh(b.status_view(&rb).unwrap());
        assert_eq!(r.fetched.generation, Some(2), "{case}");
        match case {
            "rollback" => {
                t.g(&t.remote, &["update-ref", "refs/heads/main", &g1]);
            }
            "tampered" => t.forge(&StoragePath::manifest(&pid).unwrap(), b"not a manifest"),
            "trust_missing" => {
                t.g(&t.remote, &["update-ref", "-d", "refs/heads/main"]);
            }
            "revoked" => {
                let a_id = a.device_public().unwrap().device_id;
                b.device_revoke(&a_id).unwrap();
                t.commit(&ra, "c3.txt", b"c3\n");
                a.push(&ra, false).unwrap();
            }
            _ => unreachable!(),
        }
        match b.status_view(&rb) {
            Err(ServiceError::Failed(m)) => assert!(!m.is_empty(), "{case}"),
            other => panic!("{case}：status_view 必須回錯、不得以快取遮蓋：{other:?}"),
        }
    }
}

// ───────────── T07：批次 ─────────────

#[test]
fn t07_batch_push_mixed_projects_plan_then_run() {
    let t = T::new();
    let (a, b) = t.pair();
    let (p_ok, _, _) = shared_project(&t, &a, &b, "ok");
    let (p_dirty, _, _) = shared_project(&t, &a, &b, "dirty");
    let (p_div, p_div_b, _) = shared_project(&t, &a, &b, "div");
    let (p_gone, _, _) = shared_project(&t, &a, &b, "gone");
    // 可發布
    let ok_new = t.commit(&p_ok, "n.txt", b"n\n");
    // dirty：有新 commit 但工作區不乾淨
    t.commit(&p_dirty, "d.txt", b"d\n");
    std::fs::write(p_dirty.join("wip.txt"), b"wip").unwrap();
    // 分歧：B 先發布、A 另有本機 commit
    t.commit(&p_div_b, "b.txt", b"b\n");
    b.push(&p_div_b, false).unwrap();
    t.commit(&p_div, "a.txt", b"a\n");
    // repo 目錄已不存在
    std::fs::remove_dir_all(&p_gone).unwrap();

    let heads = |ps: &[&PathBuf]| -> Vec<String> { ps.iter().map(|p| t.head(p)).collect() };
    let commits0 = t.remote_commits();
    let heads0 = heads(&[&p_ok, &p_dirty, &p_div]);

    // 計畫：只是預告，不發布、不動分支
    let plan = a.batch_plan(BatchKind::Push, &[], false).unwrap();
    assert_eq!(plan.items.len(), 4);
    let action = |p: &Path| {
        let n = amagi_app_service::normalize(p).unwrap();
        plan.items
            .iter()
            .find(|i| i.repo == n)
            .unwrap()
            .action
            .clone()
    };
    assert_eq!(action(&p_ok), PlanAction::Run);
    assert!(matches!(action(&p_dirty), PlanAction::Skip(r) if r.contains("未提交")));
    assert!(matches!(action(&p_div), PlanAction::Skip(r) if r.contains("分歧")));
    assert!(matches!(action(&p_gone), PlanAction::Skip(r) if r.contains("無法取得狀態")));
    assert_eq!(t.remote_commits(), commits0);
    assert_eq!(heads(&[&p_ok, &p_dirty, &p_div]), heads0);

    // 執行：整批只取一次鎖（每個事件發生時鎖都仍被持有）、單一專案失敗不中止其餘
    let mut events: Vec<BatchEvent> = vec![];
    let r = a
        .batch_run(BatchKind::Push, &[], false, &mut |e| {
            assert_eq!(
                a.lock().err(),
                Some(ServiceError::Busy),
                "批次期間鎖須持續持有"
            );
            events.push(e.clone());
        })
        .unwrap();
    assert_eq!(r.items.len(), 4);
    assert_eq!(status_of(&r, &p_ok), BatchStatus::Succeeded);
    assert_eq!(status_of(&r, &p_dirty), BatchStatus::Refused);
    assert_eq!(status_of(&r, &p_div), BatchStatus::Refused);
    assert_eq!(status_of(&r, &p_gone), BatchStatus::Failed);
    assert!(!r.all_ok);
    // 事件：每個專案開始、結束各一次，依序
    assert_eq!(events.len(), 8);
    for (i, pair) in events.chunks(2).enumerate() {
        assert!(matches!(&pair[0], BatchEvent::Started { index, total: 4, .. } if *index == i));
        assert!(
            matches!(&pair[1], BatchEvent::Finished { index, total: 4, status, .. } if *index == i && *status == r.items[i].status)
        );
    }
    // 只有可發布者確實發布（遠端恰多一個 commit）；其餘已發布狀態不變
    assert_eq!(t.remote_commits(), commits0 + 1);
    let (s_ok, _) = fresh(a.status_view(&p_ok).unwrap());
    assert_eq!(s_ok.fetched.published.as_deref(), Some(ok_new.as_str()));
    let (s_dirty, _) = fresh(a.status_view(&p_dirty).unwrap());
    assert_eq!(s_dirty.fetched.generation, Some(1));
    let (s_div, _) = fresh(a.status_view(&p_div).unwrap());
    assert_eq!(s_div.fetched.generation, Some(2));
    assert_eq!(
        s_div.fetched.published.as_deref(),
        Some(t.head(&p_div_b).as_str())
    );
    // 本機分支未被改動
    assert_eq!(t.head(&p_dirty), heads0[1]);
    assert_eq!(t.head(&p_div), heads0[2]);
    // DTO：彙總與逐專案
    let v = serde_json::to_value(BatchResultDto::from(r)).unwrap();
    assert_eq!(v["kind"], "push");
    assert_eq!(v["all_ok"], false);
    assert_eq!(v["counts"]["succeeded"], 1);
    assert_eq!(v["counts"]["refused"], 2);
    assert_eq!(v["counts"]["failed"], 1);
    let gone = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["status"] == "failed")
        .unwrap();
    assert_eq!(gone["outcome"]["kind"], "error");
}

#[test]
fn t07_batch_pull_one_refused_others_fast_forward_and_fetch_all_ok() {
    let t = T::new();
    let (a, b) = t.pair();
    let (a1, b1, _) = shared_project(&t, &a, &b, "q1");
    let (a2, b2, _) = shared_project(&t, &a, &b, "q2");
    let (a3, b3, _) = shared_project(&t, &a, &b, "q3");
    let n1 = t.commit(&a1, "n.txt", b"n\n");
    t.commit(&a2, "n.txt", b"n\n");
    let n3 = t.commit(&a3, "n.txt", b"n\n");
    for r in [&a1, &a2, &a3] {
        a.push(r, false).unwrap();
    }
    // b2 工作區不乾淨 → Pull 被拒
    std::fs::write(b2.join("README.md"), b"local edit").unwrap();
    let b2_head = t.head(&b2);
    let r = b
        .batch_run(BatchKind::Pull, &[], false, &mut |_| {})
        .unwrap();
    assert_eq!(status_of(&r, &b1), BatchStatus::Succeeded);
    assert_eq!(status_of(&r, &b2), BatchStatus::Refused);
    assert_eq!(status_of(&r, &b3), BatchStatus::Succeeded);
    assert!(!r.all_ok);
    assert_eq!(t.head(&b1), n1);
    assert_eq!(t.head(&b3), n3);
    assert_eq!(t.head(&b2), b2_head);
    assert_eq!(std::fs::read(b2.join("README.md")).unwrap(), b"local edit");

    // 批次 Fetch：全數成功 → all_ok
    t.commit(&a1, "m.txt", b"m\n");
    a.push(&a1, false).unwrap();
    let r = b
        .batch_run(BatchKind::Fetch, &[], false, &mut |_| {})
        .unwrap();
    assert!(
        r.items.iter().all(|i| i.status == BatchStatus::Succeeded),
        "{r:?}"
    );
    assert!(r.all_ok);
    // Fetch 不碰工作區
    assert_eq!(t.head(&b1), n1);
    // 指定 --repo：只處理指定專案（重複只算一次）
    let r = b
        .batch_run(
            BatchKind::Fetch,
            &[b3.clone(), b3.clone()],
            false,
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(r.items.len(), 1);
    // 未登記的路徑 → failed，不影響其他
    let r = b
        .batch_run(
            BatchKind::Fetch,
            &[t.root.clone(), b1.clone()],
            false,
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(r.items[0].status, BatchStatus::Failed);
    assert_eq!(r.items[1].status, BatchStatus::Succeeded);
    assert!(!r.all_ok);
}

#[test]
fn t07_batch_result_follows_reality_when_state_changes_after_plan() {
    let t = T::new();
    let (a, b) = t.pair();
    let (ra, rb, _) = shared_project(&t, &a, &b, "race");
    t.commit(&rb, "b.txt", b"b\n");
    let plan = b
        .batch_plan(BatchKind::Push, std::slice::from_ref(&rb), false)
        .unwrap();
    assert_eq!(plan.items[0].action, PlanAction::Run);
    // 計畫之後，另一裝置搶先發布
    t.commit(&ra, "a.txt", b"a\n");
    a.push(&ra, false).unwrap();
    // D21：發布類操作會先發布本機尚未發布的信任清單檔（與專案內容無關）；先讓 B 發布完，
    // 下面才能以 commit 數確認「被拒的 Push 沒有發布任何東西」
    b.trust_sync().unwrap();
    let commits = t.remote_commits();
    let r = b
        .batch_run(
            BatchKind::Push,
            std::slice::from_ref(&rb),
            false,
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(r.items[0].status, BatchStatus::Refused);
    assert!(matches!(
        &r.items[0].outcome,
        BatchOutcome::Push(p) if matches!(p.outcome, PushOutcome::RefusedDiverged(1, 1))
    ));
    assert!(!r.all_ok);
    assert_eq!(t.remote_commits(), commits);
}

#[test]
fn t07_batch_is_busy_as_a_whole_when_lock_is_held() {
    let t = T::new();
    let (a, b) = t.pair();
    let (r1, _, _) = shared_project(&t, &a, &b, "l1");
    let (r2, _, _) = shared_project(&t, &a, &b, "l2");
    t.commit(&r1, "n.txt", b"n\n");
    t.commit(&r2, "n.txt", b"n\n");
    let commits = t.remote_commits();
    let history = a.history(&r1).unwrap().len() + a.history(&r2).unwrap().len();
    let held = a.lock().unwrap();
    let mut called = false;
    assert_eq!(
        a.batch_run(BatchKind::Push, &[], false, &mut |_| called = true)
            .err(),
        Some(ServiceError::Busy)
    );
    assert_eq!(
        a.batch_plan(BatchKind::Push, &[], false).err(),
        Some(ServiceError::Busy)
    );
    assert!(!called, "整批 Busy 時不得開始任何專案");
    assert_eq!(t.remote_commits(), commits);
    assert_eq!(
        a.history(&r1).unwrap().len() + a.history(&r2).unwrap().len(),
        history
    );
    drop(held);
    let r = a
        .batch_run(BatchKind::Push, &[], false, &mut |_| {})
        .unwrap();
    assert!(r.all_ok);
    assert_eq!(t.remote_commits(), commits + 2);
}

#[test]
fn t07_multi_branch_project_with_skipped_ref_is_partial() {
    let t = T::new();
    let (a, b) = t.pair();
    let ra = t.repo("multi");
    t.g(&ra, &["branch", "dev"]);
    let pid = a
        .project_add_refs(&ra, &["main".into(), "dev".into()], &[], None)
        .unwrap()
        .project_id;
    a.push(&ra, false).unwrap();
    let rb = t.root.join("multi-b");
    b.restore(&pid, &rb, "main").unwrap();
    // B 推進 main → A 的 main 落後；A 的 dev 領先
    t.commit(&rb, "b.txt", b"b\n");
    b.push(&rb, false).unwrap();
    t.g(&ra, &["checkout", "-q", "dev"]);
    let dev_new = t.commit(&ra, "dev.txt", b"dev\n");
    let r = a
        .batch_run(BatchKind::Push, &[], false, &mut |_| {})
        .unwrap();
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].status, BatchStatus::Partial);
    assert!(!r.all_ok);
    let BatchOutcome::Push(p) = &r.items[0].outcome else {
        panic!("{r:?}")
    };
    assert!(matches!(p.outcome, PushOutcome::Published { .. }));
    let by: BTreeMap<&str, &RefPushResult> = p
        .refs
        .iter()
        .map(|x| (x.name.as_str(), &x.result))
        .collect();
    assert!(matches!(by["refs/heads/main"], RefPushResult::Behind(1)));
    assert!(matches!(by["refs/heads/dev"], RefPushResult::Published { to, .. } if *to == dev_new));
}

// ───────────── 路徑正規化（0.2.1：CI 暫存目錄為 8.3 短檔名時還原後查不到專案） ─────────────

/// 把路徑最後一段改成大寫：在 Windows（不分大小寫）上仍指同一個資料夾，但寫法與 canonical 不同。
fn other_spelling(p: &Path) -> PathBuf {
    let name = p.file_name().unwrap().to_str().unwrap().to_uppercase();
    p.with_file_name(name)
}

#[test]
fn normalize_is_the_same_before_and_after_the_folder_exists() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("existing");
    std::fs::create_dir(&base).unwrap();
    // 上層以不同寫法表示、中間夾 `..`、目標還不存在
    let typed = other_spelling(&base)
        .join("skip")
        .join("..")
        .join("new")
        .join("deeper");
    let before = amagi_app_service::normalize(&typed).unwrap();
    std::fs::create_dir_all(base.join("new").join("deeper")).unwrap();
    let after = amagi_app_service::normalize(&typed).unwrap();
    assert_eq!(before, after);
    assert_eq!(
        after,
        amagi_app_service::normalize(&base.join("new").join("deeper")).unwrap()
    );
    assert!(!after.to_string_lossy().contains(".."));
    assert!(!after.to_string_lossy().starts_with(r"\\?\"));
}

#[test]
fn restore_to_a_path_spelled_differently_is_found_afterwards() {
    let t = T::new();
    let (a, b) = t.pair();
    let ra = t.repo("spelled");
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    assert!(matches!(
        a.push(&ra, false).unwrap(),
        PushOutcome::Published { .. }
    ));
    // 以不同寫法的上層還原到尚不存在的資料夾（模擬 CI 的 RUNNER~1）
    let typed = other_spelling(&t.root).join("spelled-b");
    b.restore(&pid, &typed, "main").unwrap();
    // 用還原時的寫法、或資料夾建好後的實際路徑，都查得到同一個專案
    // 新資料夾照輸入的寫法建立；建好後末段換大小寫也查得到（甲案：末段不要求建立前就一致）
    for p in [
        typed.clone(),
        t.root.join("spelled-b"),
        t.root.join("SPELLED-B"),
    ] {
        assert!(b.status(&p).is_ok(), "{}", p.display());
        assert!(b.history(&p).is_ok(), "{}", p.display());
    }
}
