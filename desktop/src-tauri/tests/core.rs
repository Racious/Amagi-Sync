//! 視窗指令邏輯（`core`）的測試：合成 repo＋本機 bare 保管庫，不連網。

use std::path::{Path, PathBuf};
use std::process::Command;

use amagi_app_service::dto::{PullResult, PushResult, RelationDto, StatusViewDto};
use amagi_app_service::Service;
use amagi_sync_desktop::core::{self, ErrorKind};

struct T {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

/// 測試自己下的 Git 指令一律不讀使用者的全域／系統設定（例如 `safe.bareRepository`）。
fn isolated(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir).env("GIT_CONFIG_NOSYSTEM", "1").env(
        "GIT_CONFIG_GLOBAL",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
    );
    c
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = isolated(dir)
        .args(["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@amagi.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@amagi.invalid")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} 失敗：{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

impl T {
    fn new() -> T {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        // Windows 的 canonicalize 會帶 `\\?\` 前綴，Git 不接受
        let root = PathBuf::from(root.to_str().unwrap().trim_start_matches(r"\\?\"));
        git(&root, &["init", "--bare", "-q", "-b", "main", "vault.git"]);
        T { _tmp: tmp, root }
    }

    fn svc(&self) -> Service {
        Service::new(Some(self.root.join("home"))).unwrap()
    }

    /// 另一台「電腦」：獨立的資料目錄。
    fn other(&self, name: &str) -> Service {
        Service::new(Some(self.root.join(format!("home-{name}")))).unwrap()
    }

    fn url(&self) -> String {
        self.vault().to_str().unwrap().replace('\\', "/")
    }

    fn vault(&self) -> PathBuf {
        self.root.join("vault.git")
    }

    fn vault_head(&self) -> Option<String> {
        let out = isolated(&self.root)
            .arg(format!("--git-dir={}", self.vault().display()))
            .args(["rev-parse", "--verify", "-q", "refs/heads/main"])
            .output()
            .unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// 已初始化並設定本機保管庫的服務。
    fn ready(&self) -> Service {
        let svc = self.svc();
        svc.init(None).unwrap();
        svc.storage_add(&self.vault().to_str().unwrap().replace('\\', "/"))
            .unwrap();
        svc
    }

    /// 建立含一個 commit 的合成 repo。
    fn repo(&self, name: &str) -> String {
        let dir = self.root.join(name);
        std::fs::create_dir(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        self.commit(&dir, "a.txt", "one\n");
        dir.to_str().unwrap().to_string()
    }

    fn commit(&self, dir: &Path, file: &str, content: &str) {
        std::fs::write(dir.join(file), content).unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "synthetic"]);
    }
}

fn relation(v: &StatusViewDto) -> Option<RelationDto> {
    match v {
        StatusViewDto::Fresh { status, .. } | StatusViewDto::Stale { status, .. } => {
            status.relation
        }
    }
}

#[test]
fn app_info_reports_uninitialized_then_identity_and_storage() {
    let t = T::new();
    let svc = t.svc();
    let before = core::app_info(&svc).unwrap();
    assert!(!before.initialized);
    assert_eq!(before.device_id, None);
    assert_eq!(before.fingerprint, None);

    let init = svc.init(None).unwrap();
    let no_storage = core::app_info(&svc).unwrap();
    assert!(no_storage.initialized);
    assert_eq!(
        no_storage.device_id.as_deref(),
        Some(init.device_id.as_str())
    );
    assert_eq!(
        no_storage.fingerprint.as_deref(),
        Some(init.fingerprint.as_str())
    );
    assert_eq!(no_storage.storage_url, None);

    let url = t.vault().to_str().unwrap().replace('\\', "/");
    svc.storage_add(&url).unwrap();
    assert_eq!(core::app_info(&svc).unwrap().storage_url, Some(url));
}

#[test]
fn project_add_rejects_bad_input_without_registering() {
    let t = T::new();
    let svc = t.ready();
    let repo = t.repo("proj");

    for (path, branch) in [
        ("", "main"),
        ("   ", "main"),
        ("relative\\proj", "main"),
        (repo.as_str(), "  "),
    ] {
        let e = core::project_add(&svc, path, branch).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{path:?} {branch:?}");
    }
    assert!(core::list_projects(&svc).unwrap().is_empty());

    // 不存在的資料夾、不是 Git 專案的資料夾：不登記
    let plain = t.root.join("plain");
    std::fs::create_dir(&plain).unwrap();
    for path in [t.root.join("missing"), plain] {
        let e = core::project_add(&svc, path.to_str().unwrap(), "main").unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{path:?}");
    }
    assert!(core::list_projects(&svc).unwrap().is_empty());

    let added = core::project_add(&svc, &format!("  {repo}  "), " main ").unwrap();
    let listed = core::list_projects(&svc).unwrap();
    assert_eq!(listed, vec![added.clone()]);
    assert_eq!(added.branches, vec!["main".to_string()]);
}

#[test]
fn push_status_pull_round_trip_on_one_device() {
    let t = T::new();
    let svc = t.ready();
    let repo = t.repo("proj");
    core::project_add(&svc, &repo, "main").unwrap();

    // 尚未發布
    match core::project_status(&svc, &repo).unwrap() {
        StatusViewDto::Fresh { status, .. } => {
            assert_eq!(status.fetched.published, None);
            assert!(status.local.is_some());
            assert!(!status.dirty);
        }
        other => panic!("預期 fresh：{other:?}"),
    }
    assert_eq!(t.vault_head(), None);

    // 第一次發布
    let first = core::push(&svc, &repo, false).unwrap();
    assert!(
        matches!(first.outcome, PushResult::Published { generation: 1, .. }),
        "{first:?}"
    );
    let head1 = t.vault_head().expect("保管庫應已有發布");
    assert_eq!(
        relation(&core::project_status(&svc, &repo).unwrap()),
        Some(RelationDto::Equal)
    );
    assert_eq!(
        core::pull(&svc, &repo).unwrap().outcome,
        PullResult::UpToDate
    );

    // 新 commit → 待上傳 1 → 發布第 2 代
    t.commit(Path::new(&repo), "b.txt", "two\n");
    assert_eq!(
        relation(&core::project_status(&svc, &repo).unwrap()),
        Some(RelationDto::Ahead { local_ahead: 1 })
    );
    let second = core::push(&svc, &repo, false).unwrap();
    assert!(
        matches!(second.outcome, PushResult::Published { generation: 2, .. }),
        "{second:?}"
    );
    assert_ne!(t.vault_head(), Some(head1));
}

#[test]
fn dirty_push_is_refused_until_explicitly_allowed() {
    let t = T::new();
    let svc = t.ready();
    let repo = t.repo("proj");
    core::project_add(&svc, &repo, "main").unwrap();
    core::push(&svc, &repo, false).unwrap();

    t.commit(Path::new(&repo), "b.txt", "two\n");
    std::fs::write(Path::new(&repo).join("a.txt"), "uncommitted\n").unwrap();
    let head = t.vault_head();

    let refused = core::push(&svc, &repo, false).unwrap();
    assert_eq!(refused.outcome, PushResult::RefusedDirty);
    assert_eq!(t.vault_head(), head, "被擋下時保管庫不得改變");

    let allowed = core::push(&svc, &repo, true).unwrap();
    assert!(
        matches!(allowed.outcome, PushResult::Published { generation: 2, .. }),
        "{allowed:?}"
    );
    assert_ne!(t.vault_head(), head);
    // 未提交的內容仍留在工作區，沒有被動到
    assert_eq!(
        std::fs::read_to_string(Path::new(&repo).join("a.txt")).unwrap(),
        "uncommitted\n"
    );
}

#[test]
fn busy_lock_and_bad_paths_surface_as_typed_errors() {
    let t = T::new();
    let svc = t.ready();
    let repo = t.repo("proj");
    core::project_add(&svc, &repo, "main").unwrap();

    for e in [
        core::push(&svc, "relative", false).unwrap_err(),
        core::pull(&svc, "").unwrap_err(),
        core::project_status(&svc, "relative").unwrap_err(),
    ] {
        assert_eq!(e.kind, ErrorKind::InvalidInput);
    }

    // 未登記的路徑
    let other = t.repo("other");
    assert_eq!(
        core::push(&svc, &other, false).unwrap_err().kind,
        ErrorKind::Failed
    );
    assert_eq!(t.vault_head(), None);

    // 另一個操作持有鎖（例如 CLI 正在同步）
    let lock = svc.lock().unwrap();
    assert_eq!(
        core::push(&svc, &repo, false).unwrap_err().kind,
        ErrorKind::Busy
    );
    assert_eq!(core::pull(&svc, &repo).unwrap_err().kind, ErrorKind::Busy);
    assert_eq!(t.vault_head(), None);
    drop(lock);
    assert!(core::push(&svc, &repo, false).is_ok());
}

#[test]
fn json_shapes_match_frontend_types() {
    let t = T::new();
    let svc = t.ready();
    let repo = t.repo("proj");
    core::project_add(&svc, &repo, "main").unwrap();

    let err = serde_json::to_value(core::push(&svc, "relative", false).unwrap_err()).unwrap();
    assert_eq!(err["kind"], "invalid_input");
    assert!(err["message"].is_string());

    let info = serde_json::to_value(core::app_info(&svc).unwrap()).unwrap();
    for key in [
        "initialized",
        "data_dir",
        "device_id",
        "fingerprint",
        "storage_url",
    ] {
        assert!(info.get(key).is_some(), "缺少 {key}");
    }

    let pushed = serde_json::to_value(core::push(&svc, &repo, false).unwrap()).unwrap();
    assert_eq!(pushed["outcome"]["kind"], "published");
    assert_eq!(pushed["outcome"]["generation"], 1);

    let status = serde_json::to_value(core::project_status(&svc, &repo).unwrap()).unwrap();
    assert_eq!(status["kind"], "fresh");
    assert_eq!(status["status"]["relation"]["kind"], "equal");
    assert_eq!(status["status"]["dirty"], false);
    assert!(status["status"]["fetched"]["published"].is_string());

    let pulled = serde_json::to_value(core::pull(&svc, &repo).unwrap()).unwrap();
    assert_eq!(pulled["outcome"]["kind"], "up_to_date");
}

// ───────────── D21：第一次設定、邀請、加入、取回、重新加密、通知 ─────────────

#[test]
fn d21_first_computer_setup_from_the_window() {
    let t = T::new();
    let svc = t.svc();
    let done = core::init(&svc).unwrap();
    assert!(!done.git_path.is_empty() && !done.git_version.is_empty());
    // 再初始化一次：拒絕，不覆蓋
    assert_eq!(core::init(&svc).unwrap_err().kind, ErrorKind::Failed);
    assert_eq!(
        core::storage_add(&svc, "  ").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let bad = core::storage_add(&svc, "https://user:pw@example.invalid/v.git").unwrap_err();
    assert!(!bad.message.contains("pw"), "{}", bad.message);
    assert_eq!(core::app_info(&svc).unwrap().storage_url, None);
    core::storage_add(&svc, &format!("  {}  ", t.url())).unwrap();
    assert_eq!(core::app_info(&svc).unwrap().storage_url, Some(t.url()));
}

#[test]
fn d21_invite_join_available_restore_and_notices() {
    let t = T::new();
    let a = t.ready();
    let repo = t.repo("demo-proj");
    let pid = core::project_add(&a, &repo, "main").unwrap().project_id;
    core::push(&a, &repo, false).unwrap();

    // A 的視窗建立邀請
    let inv = core::invite_create(&a, true).unwrap();
    assert_eq!(inv.code.len(), 29);
    assert_eq!(inv.storage_url, t.url());
    assert!(inv.rotation.all_ok);
    let json = serde_json::to_value(&inv).unwrap();
    for key in [
        "code",
        "invite_id",
        "device_id",
        "fingerprint",
        "expires_at",
        "storage_url",
        "rotation",
    ] {
        assert!(json.get(key).is_some(), "缺少 {key}");
    }
    let listed = core::invites(&a).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].published);
    // 邀請清單不含邀請碼
    assert!(!serde_json::to_string(&listed).unwrap().contains(&inv.code));

    // 新電腦 C 的視窗：輸入不完整或錯誤都不會初始化
    let c = t.other("c");
    for (url, code) in [("", inv.code.as_str()), (t.url().as_str(), "  ")] {
        assert_eq!(
            core::join(&c, url, code).unwrap_err().kind,
            ErrorKind::InvalidInput
        );
    }
    assert_eq!(
        core::join(&c, &t.url(), "ABCDE").unwrap_err().kind,
        ErrorKind::Failed
    );
    assert!(!core::app_info(&c).unwrap().initialized);
    // 正確的保管庫位址與邀請碼
    let joined = core::join(&c, &t.url(), &inv.code).unwrap();
    assert_eq!(joined.device_id, inv.device_id);
    let info = core::app_info(&c).unwrap();
    assert!(info.initialized);
    assert_eq!(info.storage_url, Some(t.url()));
    assert_eq!(info.device_id, Some(inv.device_id.clone()));

    // C 列出可取回的專案並取回
    let av = core::available_projects(&c).unwrap();
    assert_eq!(av.projects.len(), 1);
    assert_eq!(av.projects[0].name.as_deref(), Some("demo-proj"));
    assert_eq!(av.projects[0].project_id, pid);
    assert_eq!(av.projects[0].registered_at, None);
    let av_json = serde_json::to_value(&av).unwrap();
    assert_eq!(av_json["projects"][0]["branches"][0], "main");
    assert_eq!(av_json["projects"][0]["generation"], 2);
    assert_eq!(av_json["not_for_this_device"], 0);
    let target = t.root.join("demo-on-c");
    let target_s = target.to_str().unwrap();
    assert_eq!(
        core::restore(&c, &pid, "relative", "main")
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
    assert_eq!(
        core::restore(&c, &pid, target_s, " ").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert!(core::list_projects(&c).unwrap().is_empty());
    // 「接上既有資料夾」只接受已經是 Git 專案的資料夾；選錯時不登記
    let empty_dir = t.root.join("not-a-repo");
    std::fs::create_dir_all(&empty_dir).unwrap();
    assert_eq!(
        core::attach(&c, &pid, empty_dir.to_str().unwrap(), "main")
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
    assert!(core::list_projects(&c).unwrap().is_empty());
    let restored = core::restore(&c, &pid, target_s, "main").unwrap();
    assert!(matches!(restored.result, PullResult::Initialized { .. }));
    assert_eq!(restored.project.project_id, pid);
    assert_eq!(restored.project.branches, vec!["main".to_string()]);
    let restored_json = serde_json::to_value(&restored).unwrap();
    assert_eq!(restored_json["result"]["kind"], "initialized");
    assert!(restored_json["project"]["repo"].is_string());
    assert_eq!(
        git(&target, &["rev-parse", "HEAD"]),
        git(Path::new(&repo), &["rev-parse", "HEAD"])
    );
    assert_eq!(
        relation(&core::project_status(&c, target_s).unwrap()),
        Some(RelationDto::Equal)
    );
    assert!(core::available_projects(&c).unwrap().projects[0]
        .registered_at
        .is_some());

    // A：Pull 時得知邀請已被使用 → 通知；標示已查看後清空
    assert!(matches!(
        core::pull(&a, &repo).unwrap().outcome,
        PullResult::UpToDate
    ));
    assert!(core::invites(&a).unwrap().is_empty());
    let notices = core::trust_notices(&a).unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].kind, "invite_used");
    assert_eq!(notices[0].device_id, inv.device_id);
    let n_json = serde_json::to_value(&notices).unwrap();
    assert_eq!(n_json[0]["source_device_id"], serde_json::Value::Null);
    assert!(n_json[0]["event_id"].is_i64() && n_json[0]["at"].is_i64());
    assert_eq!(core::trust_notices_ack(&a, notices[0].event_id).unwrap(), 1);
    assert!(core::trust_notices(&a).unwrap().is_empty());
}

#[test]
fn d21_rotate_from_the_window_and_invite_cancel() {
    let t = T::new();
    let a = t.ready();
    let repo = t.repo("proj");
    core::project_add(&a, &repo, "main").unwrap();
    core::push(&a, &repo, false).unwrap();

    // 邀請時工作區有未提交變更、未確認：該專案不輪替，邀請仍建立
    std::fs::write(Path::new(&repo).join("a.txt"), "uncommitted\n").unwrap();
    let inv = core::invite_create(&a, false).unwrap();
    assert!(!inv.rotation.all_ok);
    let status = serde_json::to_value(core::project_status(&a, &repo).unwrap()).unwrap();
    assert_eq!(
        status["status"]["rotation"]["missing"][0],
        inv.device_id.as_str()
    );
    // 視窗的「重新加密」：未確認時被拒（未發布），確認後完成
    let before = t.vault_head();
    let refused = serde_json::to_value(core::rotate(&a, &repo, false).unwrap()).unwrap();
    assert_eq!(refused["all_ok"], false);
    assert_eq!(refused["items"][0]["status"], "refused");
    assert_eq!(
        refused["items"][0]["outcome"]["report"]["outcome"]["kind"],
        "refused_dirty"
    );
    assert_eq!(t.vault_head(), before);
    let done = serde_json::to_value(core::rotate(&a, &repo, true).unwrap()).unwrap();
    assert_eq!(done["all_ok"], true);
    assert_eq!(done["items"][0]["status"], "succeeded");
    assert_ne!(t.vault_head(), before);
    let status = serde_json::to_value(core::project_status(&a, &repo).unwrap()).unwrap();
    assert_eq!(status["status"]["rotation"], serde_json::Value::Null);
    let again = serde_json::to_value(core::rotate(&a, &repo, true).unwrap()).unwrap();
    assert_eq!(again["items"][0]["outcome"]["kind"], "no_rotation_needed");
    assert_eq!(
        core::rotate(&a, "relative", true).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    // 取消邀請：新電腦無法再用該邀請碼
    assert_eq!(
        core::invite_cancel(&a, " ").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let cancelled = core::invite_cancel(&a, &inv.invite_id).unwrap();
    assert_eq!(cancelled.device_id, inv.device_id);
    assert_eq!(cancelled.pending, None);
    assert!(core::invites(&a).unwrap().is_empty());
    let c = t.other("c");
    assert_eq!(
        core::join(&c, &t.url(), &inv.code).unwrap_err().kind,
        ErrorKind::Failed
    );
    assert!(!core::app_info(&c).unwrap().initialized);
    let kinds: Vec<String> = core::trust_notices(&a)
        .unwrap()
        .into_iter()
        .map(|n| n.kind)
        .collect();
    assert_eq!(kinds, vec!["invite_cancelled".to_string()]);
}

#[test]
fn d21_attach_an_existing_clone_and_push_reports_trust_list() {
    let t = T::new();
    let a = t.ready();
    let repo = t.repo("demo-proj");
    let pid = core::project_add(&a, &repo, "main").unwrap().project_id;
    let first = core::push(&a, &repo, false).unwrap();
    assert!(!first.trust_published, "單機沒有信任清單檔要發布");
    assert!(serde_json::to_value(&first)
        .unwrap()
        .get("trust_published")
        .is_none());
    let inv = core::invite_create(&a, true).unwrap();
    let c = t.other("c");
    core::join(&c, &t.url(), &inv.code).unwrap();

    // C 這台早就有同一專案的 clone：接上後沿用同一個專案 ID，工作區不變
    let clone = t.root.join("demo-clone-on-c");
    git(
        &t.root,
        &["clone", "-q", repo.as_str(), clone.to_str().unwrap()],
    );
    let clone_s = clone.to_str().unwrap();
    let head = git(&clone, &["rev-parse", "HEAD"]);

    // 接錯資料夾（r2 審查 F5）：另一個毫無關係的 Git 專案。被擋下、登記不留、也不在那個資料夾留下任何 ref
    let wrong = t.root.join("unrelated-on-c");
    std::fs::create_dir(&wrong).unwrap();
    git(&wrong, &["init", "-q", "-b", "main"]);
    t.commit(&wrong, "other.txt", "something else entirely\n");
    let wrong_s = wrong.to_str().unwrap();
    let wrong_head = git(&wrong, &["rev-parse", "HEAD"]);
    let e = core::attach(&c, &pid, wrong_s, "main").unwrap_err();
    assert_eq!(e.kind, ErrorKind::Failed);
    assert!(e.message.contains("沒有共同歷史"), "{}", e.message);
    assert!(core::available_projects(&c).unwrap().projects[0]
        .registered_at
        .is_none());
    assert!(core::list_projects(&c).unwrap().is_empty());
    assert_eq!(git(&wrong, &["rev-parse", "HEAD"]), wrong_head);
    assert_eq!(
        git(
            &wrong,
            &["for-each-ref", "refs/remotes/amagi", "refs/amagi"]
        ),
        ""
    );
    // 資料夾有 Git、但沒有所選的分支：無從確認，同樣不登記
    git(&wrong, &["branch", "-m", "main", "trunk"]);
    let e = core::attach(&c, &pid, wrong_s, "main").unwrap_err();
    assert!(e.message.contains("沒有分支 main"), "{}", e.message);
    assert!(core::list_projects(&c).unwrap().is_empty());
    // 不是 Git 專案
    let plain = t.root.join("not-a-repo");
    std::fs::create_dir(&plain).unwrap();
    assert_eq!(
        core::attach(&c, &pid, plain.to_str().unwrap(), "main")
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );

    // 被擋下之後，正確的資料夾仍可接上
    let attached = core::attach(&c, &pid, clone_s, "main").unwrap();
    assert_eq!(attached.status_note, None);
    let attached = attached.project;
    assert_eq!(attached.project_id, pid);
    assert_eq!(attached.branches, vec!["main".to_string()]);
    assert_eq!(git(&clone, &["rev-parse", "HEAD"]), head);
    assert_eq!(
        relation(&core::project_status(&c, clone_s).unwrap()),
        Some(RelationDto::Equal)
    );
    assert!(matches!(
        core::pull(&c, clone_s).unwrap().outcome,
        PullResult::UpToDate
    ));
    assert!(core::available_projects(&c).unwrap().projects[0]
        .registered_at
        .is_some());
    // 多分支專案：登記須涵蓋已發布的全部分支，否則讀不到狀態（實機測試抓到的問題）
    let multi = t.repo("multi-proj");
    git(Path::new(&multi), &["branch", "dev"]);
    let mpid = a_project_with_branches(&a, &multi, &["main", "dev"]);
    core::push(&a, &multi, false).unwrap();
    core::pull(&c, clone_s).unwrap();
    let mclone = t.root.join("multi-clone-on-c");
    git(
        &t.root,
        &[
            "clone",
            "-q",
            "-b",
            "main",
            multi.as_str(),
            mclone.to_str().unwrap(),
        ],
    );
    let mclone_s = mclone.to_str().unwrap();
    assert_eq!(
        core::attach(&c, &mpid, mclone_s, "nope").unwrap_err().kind,
        ErrorKind::Failed
    );
    let attached = core::attach(&c, &mpid, mclone_s, "main").unwrap().project;
    assert_eq!(
        attached.branches,
        vec!["main".to_string(), "dev".to_string()]
    );
    // 既有 clone 還沒有本機的 dev 分支：狀態讀得到，Pull 後補上
    core::project_status(&c, mclone_s).unwrap();
    core::pull(&c, mclone_s).unwrap();
    assert_eq!(
        git(&mclone, &["rev-parse", "dev"]),
        git(Path::new(&multi), &["rev-parse", "dev"])
    );
    assert_eq!(
        relation(&core::project_status(&c, mclone_s).unwrap()),
        Some(RelationDto::Equal)
    );
    // 同一專案不能接第二次
    let other = t.root.join("another-clone");
    git(
        &t.root,
        &["clone", "-q", repo.as_str(), other.to_str().unwrap()],
    );
    assert!(core::attach(&c, &pid, other.to_str().unwrap(), "main").is_err());
}

#[test]
fn d21_errors_after_the_trust_list_was_published_say_so() {
    let t = T::new();
    let a = t.ready();
    let repo = t.repo("proj");
    core::project_add(&a, &repo, "main").unwrap();
    core::push(&a, &repo, false).unwrap();
    // 加入一台裝置：A 有一份待發布的信任清單檔
    let b = t.other("b");
    b.init(None).unwrap();
    let pb = b.device_public().unwrap();
    a.device_add(&serde_json::to_vec(&pb).unwrap(), &pb.fingerprint())
        .unwrap();
    let before = t.vault_head();
    // 對一個沒登記的資料夾按 Push：操作本身出錯，但信任清單檔已先發布——錯誤訊息要交代
    let stray = t.repo("not-registered");
    let e = core::push(&a, &stray, false).unwrap_err();
    assert!(
        e.message.contains(core::TRUST_PUBLISHED_NOTE),
        "{}",
        e.message
    );
    assert_ne!(t.vault_head(), before);
    // 已無待發布的信任清單：同樣的錯誤不再帶這句
    let e = core::push(&a, &stray, false).unwrap_err();
    assert!(!e.message.contains("信任清單"), "{}", e.message);

    // 重新加密：單一專案失敗不是整體出錯，結果裡同樣帶 trust_published
    let c = t.other("c");
    c.init(None).unwrap();
    let pc = c.device_public().unwrap();
    a.device_add(&serde_json::to_vec(&pc).unwrap(), &pc.fingerprint())
        .unwrap();
    let failed = serde_json::to_value(core::rotate(&a, &stray, false).unwrap()).unwrap();
    assert_eq!(failed["all_ok"], false, "{failed}");
    assert_eq!(failed["trust_published"], true, "{failed}");
    // 成功的重新加密：結果帶 trust_published
    let d = t.other("d");
    d.init(None).unwrap();
    let pd = d.device_public().unwrap();
    a.device_add(&serde_json::to_vec(&pd).unwrap(), &pd.fingerprint())
        .unwrap();
    let done = serde_json::to_value(core::rotate(&a, &repo, false).unwrap()).unwrap();
    assert_eq!(done["trust_published"], true, "{done}");
}

/// 以多個分支登記專案（視窗只能登記單一分支，多分支專案由服務層登記）。
fn a_project_with_branches(svc: &Service, repo: &str, branches: &[&str]) -> String {
    let list: Vec<String> = branches.iter().map(|b| b.to_string()).collect();
    svc.project_add_refs(Path::new(repo), &list, &[], None)
        .unwrap()
        .project_id
}

/// 接上後補查狀態失敗的說明要帶到畫面（r5 審查 I1）：之後畫面的重新查詢即使成功，那次的原因也不可遺失。
#[test]
fn d21_attach_passes_the_follow_up_status_note_to_the_window() {
    let t = T::new();
    let a = t.ready();
    let repo = t.repo("note-proj");
    let pid = core::project_add(&a, &repo, "main").unwrap().project_id;
    core::push(&a, &repo, false).unwrap();
    let inv = core::invite_create(&a, true).unwrap();
    core::join(&t.other("c"), &t.url(), &inv.code).unwrap();
    let clone = t.root.join("note-clone-on-c");
    git(
        &t.root,
        &["clone", "-q", repo.as_str(), clone.to_str().unwrap()],
    );
    let clone_s = clone.to_str().unwrap();

    // 驗證通過之後保管庫才連不上：登記完成，說明一路帶到視窗指令的回傳
    let vault = t.vault();
    let away = t.root.join("vault-away");
    let probe_away = away.clone();
    let c = t.other("c").with_attach_probe(Box::new(move |_| {
        std::fs::rename(&vault, &probe_away).unwrap()
    }));
    let attached = core::attach(&c, &pid, clone_s, "main");
    std::fs::rename(&away, t.vault()).unwrap();
    let attached = attached.unwrap();
    assert_eq!(attached.project.project_id, pid);
    let note = attached.status_note.clone().expect("補查失敗要交代");
    assert!(note.contains("尚未取得保管庫的最新狀態"), "{note}");
    // 畫面接著重新查詢，這次連得上：查得到狀態，但不影響上面那筆說明已送到畫面
    core::project_status(&c, clone_s).unwrap();
    let json = serde_json::to_value(&attached).unwrap();
    assert!(json["status_note"].is_string(), "{json}");
}

/// D22：更新錯誤只取更新器回報的第一行並限制長度；沒有原因時只說本機確知的結果。
#[test]
fn update_failed_keeps_first_line_and_bounds_length() {
    let e = core::update_failed("無法檢查更新", "連不上更新來源\n第二行不應出現");
    assert_eq!(e.kind, ErrorKind::Failed);
    assert_eq!(e.message, "無法檢查更新（連不上更新來源）");

    let long = "x".repeat(500);
    let e = core::update_failed("更新未完成，目前版本未變動", &long);
    assert!(e.message.starts_with("更新未完成，目前版本未變動（"));
    assert_eq!(e.message.chars().filter(|c| *c == 'x').count(), 200);

    assert_eq!(
        core::update_failed("無法檢查更新", "  \n").message,
        "無法檢查更新"
    );
}

/// D22 R1：安裝更新不論是否已初始化都取共用鎖——未初始化的空資料目錄也一樣，
/// 且與第一台設定（`init`）互斥；釋放後可再取得。
#[test]
fn update_lock_is_taken_even_before_init_and_excludes_init_both_ways() {
    let t = T::new();
    let a = t.svc();
    let b = t.svc();
    assert!(!a.is_initialized());
    assert!(!a.data_dir().exists(), "前提：資料目錄尚未建立");

    // 方向一：更新持鎖中，另一個行程的第一台設定被擋下，且不留下設定檔
    let held = core::lock_for_update(&a).expect("未初始化也要取得鎖");
    let busy = core::lock_for_update(&b).unwrap_err();
    assert_eq!(busy.kind, ErrorKind::Busy);
    assert!(busy.message.contains("正在進行"), "{}", busy.message);
    assert!(b.init(None).is_err(), "更新持鎖中不可開始初始化");
    assert!(!b.is_initialized());
    drop(held);

    // 釋放（含失敗返回）後可重新取得
    drop(core::lock_for_update(&b).expect("釋放後可重新取得"));

    // 方向二：另一個操作持鎖中（初始化、加入、同步皆取同一把鎖），更新不安裝
    let op = b.lock().unwrap();
    assert_eq!(core::lock_for_update(&a).unwrap_err().kind, ErrorKind::Busy);
    drop(op);

    // 已初始化後同樣取鎖
    b.init(None).unwrap();
    assert!(a.is_initialized());
    let held = core::lock_for_update(&a).unwrap();
    assert_eq!(core::lock_for_update(&b).unwrap_err().kind, ErrorKind::Busy);
    drop(held);
}

/// D22 R3：只有重查到的版本與畫面提示的相同才安裝。
#[test]
fn update_installs_only_the_version_that_was_offered() {
    use core::InstallDecision::{Changed, Gone, Proceed};
    assert_eq!(
        core::install_decision(Some("0.2.1"), Some("0.2.1")),
        Proceed
    );
    // 提示 A 之後發布了 B：不安裝，改提示 B
    assert_eq!(
        core::install_decision(Some("0.2.1"), Some("0.2.2")),
        Changed
    );
    // 從未提示過就要求安裝：不安裝
    assert_eq!(core::install_decision(None, Some("0.2.1")), Changed);
    // 提示 A 之後更新來源已無新版
    assert_eq!(core::install_decision(Some("0.2.1"), None), Gone);
    assert_eq!(core::install_decision(None, None), Gone);

    // 失敗後重試時換版：提示更新為 B 之後再按一次才安裝 B
    assert_eq!(
        core::install_decision(Some("0.2.2"), Some("0.2.2")),
        Proceed
    );

    let changed = core::InstallOutcome::Changed {
        info: core::UpdateInfo {
            version: "0.2.2".into(),
            current: "0.2.0".into(),
            notes: None,
        },
    };
    let json = serde_json::to_value(&changed).unwrap();
    assert_eq!(json["kind"], "changed");
    assert_eq!(json["info"]["version"], "0.2.2");
    assert_eq!(
        serde_json::to_value(core::InstallOutcome::Gone).unwrap()["kind"],
        "gone"
    );
}
