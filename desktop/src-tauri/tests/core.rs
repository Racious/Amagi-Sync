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
