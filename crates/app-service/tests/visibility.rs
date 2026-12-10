//! M2 步驟 5（縮減版）：保管庫 Private 驗證（S09）。
//!
//! 全部為合成資料、不連外網：
//! - HTTP 探測一律以注入的假探測取代（[`Fake`]）。
//! - 「GitHub URL、但資料其實在本機」：在保管庫鏡像（bare repo）的 repo 設定中加
//!   `url.<本機 bare repo>.insteadOf <GitHub URL>`，讓產品原本的 `ls-remote`／fetch／push
//!   經 Git 自身的 URL 改寫落到本機 bare repo。產品邏輯不因測試而有任何分支。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use amagi_app_service::{
    BatchKind, GitHubRepo, ProbeResult, Service, ServiceError, StorageVisibility, VisibilityProbe,
};
use amagi_git_adapter::{ConfigPolicy, Git, GitExe, RunOpts};
use amagi_journal::Journal;
use amagi_sync_core::{PullOutcome, PushOutcome};

/// 測試用的 GitHub URL（實際內容經 insteadOf 落到本機 bare repo，永不連網）。
const GH_URL: &str = "https://github.com/amagi-test/vault.git";

/// 假探測：固定回傳 `result`，記錄被呼叫次數與查詢對象。
struct Fake {
    result: ProbeResult,
    calls: AtomicUsize,
    asked: Mutex<Vec<GitHubRepo>>,
}

impl Fake {
    fn new(result: ProbeResult) -> Arc<Fake> {
        Arc::new(Fake {
            result,
            calls: AtomicUsize::new(0),
            asked: Mutex::new(vec![]),
        })
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl VisibilityProbe for Fake {
    fn probe(&self, repo: &GitHubRepo) -> ProbeResult {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.asked.lock().unwrap().push(repo.clone());
        self.result.clone()
    }
}

struct T {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    empty: PathBuf,
    remote: PathBuf,
}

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
        t.bare(&t.remote);
        t
    }

    fn bare(&self, p: &Path) {
        self.g(
            &self.root,
            &["init", "--bare", "-q", "-b", "main", p.to_str().unwrap()],
        );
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

    fn local_url(&self) -> String {
        self.remote.to_str().unwrap().replace('\\', "/")
    }

    fn home(&self, dev: &str) -> PathBuf {
        self.root.join(format!("home-{dev}"))
    }

    /// 以指定探測開啟裝置（同一資料目錄可換不同探測重開）。
    fn svc(&self, dev: &str, probe: Arc<Fake>) -> Service {
        Service::new(Some(self.home(dev)))
            .unwrap()
            .with_probe(probe)
    }

    /// 初始化裝置並設定保管庫 URL。
    fn device(&self, dev: &str, url: &str) -> Service {
        let s = Service::new(Some(self.home(dev))).unwrap();
        s.init(None).unwrap();
        s.storage_add(url).unwrap();
        s
    }

    /// 裝置以 GitHub URL 設定保管庫，並讓鏡像的 Git 把該 URL 改寫到 `target`（本機路徑）。
    fn github_device(&self, dev: &str, target: &Path) -> Service {
        let s = self.device(dev, GH_URL);
        let mirror = PathBuf::from(s.storage_info().unwrap().mirror_path);
        self.bare(&mirror);
        let key = format!(
            "url.{}.insteadOf",
            target.to_str().unwrap().replace('\\', "/")
        );
        let gd = format!("--git-dir={}", mirror.to_str().unwrap());
        self.g(&self.root, &[&gd, "config", &key, GH_URL]);
        s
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
        let env: Vec<(&str, &OsStr)> = [
            ("GIT_AUTHOR_NAME", "t"),
            ("GIT_AUTHOR_EMAIL", "t@amagi.invalid"),
            ("GIT_COMMITTER_NAME", "t"),
            ("GIT_COMMITTER_EMAIL", "t@amagi.invalid"),
        ]
        .iter()
        .map(|(k, v)| (*k, OsStr::new(*v)))
        .collect();
        self.git()
            .run_ok_with(
                repo,
                &["commit", "-q", "-m", file],
                &RunOpts {
                    env: &env,
                    stdin: None,
                },
            )
            .unwrap();
        self.g(repo, &["rev-parse", "HEAD"])
    }

    /// 保管庫（本機 bare repo）的 head；尚無發布時為 `None`。
    fn remote_head(&self) -> Option<String> {
        self.git()
            .run(
                &self.remote,
                &["rev-parse", "--verify", "-q", "refs/heads/main"],
            )
            .ok()
            .filter(|o| o.success())
            .map(|o| o.text())
    }

    /// 裝置的保管庫列（含最後驗證 head）、專案、各專案信任點與操作紀錄筆數（只讀快照）。
    fn journal_state(&self, dev: &str, pids: &[&str]) -> String {
        let s = Service::new(Some(self.home(dev))).unwrap();
        let j = Journal::open(&self.home(dev).join("amagi.db")).unwrap();
        let per: Vec<String> = pids
            .iter()
            .map(|p| format!("{:?}|{}", j.trust(p).unwrap(), j.history(p).unwrap().len()))
            .collect();
        format!(
            "{:?}
{:?}
{}",
            s.storage_info().unwrap(),
            j.projects().unwrap(),
            per.join(
                "
"
            )
        )
    }
}

fn not_private(e: ServiceError) -> String {
    match e {
        ServiceError::StorageNotPrivate(r) => r,
        other => panic!("應為 StorageNotPrivate：{other:?}"),
    }
}

fn published(o: PushOutcome) {
    assert!(matches!(o, PushOutcome::Published { .. }), "{o:?}");
}

// ───────────── 判定規則 ─────────────

#[test]
fn s09_local_path_is_local_and_never_probes() {
    let t = T::new();
    let s = t.device("a", &t.local_url());
    let probe = Fake::new(ProbeResult::Public);
    let s2 = t.svc("a", probe.clone());
    assert_eq!(s2.storage_visibility().unwrap(), StorageVisibility::Local);
    assert_eq!(probe.calls(), 0, "本機路徑不應探測");
    // 本機路徑放行：可正常發布
    let r = t.repo("p1");
    s.project_add(&r, "main", None).unwrap();
    published(s2.push(&r, false).unwrap());
    assert_eq!(probe.calls(), 0);
}

#[test]
fn s09_not_found_and_ls_remote_ok_is_private_and_allows_push() {
    let t = T::new();
    t.github_device("a", &t.remote);
    let probe = Fake::new(ProbeResult::NotFound);
    let s = t.svc("a", probe.clone());
    assert_eq!(s.storage_visibility().unwrap(), StorageVisibility::Private);
    assert_eq!(
        probe.asked.lock().unwrap().as_slice(),
        &[GitHubRepo {
            owner: "amagi-test".into(),
            repo: "vault".into()
        }]
    );
    let r = t.repo("p1");
    s.project_add(&r, "main", None).unwrap();
    published(s.push(&r, false).unwrap());
    assert!(t.remote_head().is_some(), "應已發布到保管庫");
}

#[test]
fn s09_not_found_and_ls_remote_fails_is_unconfirmed_and_blocks() {
    let t = T::new();
    // 改寫到不存在的本機路徑：ls-remote 必定失敗（不連網）
    t.github_device("a", &t.root.join("no-such-vault.git"));
    let s = t.svc("a", Fake::new(ProbeResult::NotFound));
    match s.storage_visibility().unwrap() {
        StorageVisibility::Unconfirmed(r) => assert!(r.contains("無法存取"), "{r}"),
        other => panic!("應為 Unconfirmed：{other:?}"),
    }
    let r = t.repo("p1");
    s.project_add(&r, "main", None).unwrap();
    let reason = not_private(s.push(&r, false).unwrap_err());
    assert!(reason.contains("無法存取"), "{reason}");
}

#[test]
fn s09_public_blocks_every_publish_path() {
    let t = T::new();
    t.github_device("a", &t.remote);
    let r = t.repo("p1");
    let pid = {
        let s = t.svc("a", Fake::new(ProbeResult::NotFound));
        let pid = s.project_add(&r, "main", None).unwrap().project_id;
        published(s.push(&r, false).unwrap());
        pid
    };
    t.commit(&r, "c2.txt", b"c2\n");
    let head0 = t.remote_head();
    let state0 = t.journal_state("a", &[&pid]);

    let probe = Fake::new(ProbeResult::Public);
    let s = t.svc("a", probe.clone());
    assert_eq!(s.storage_visibility().unwrap(), StorageVisibility::Public);
    let reason = not_private(s.push(&r, false).unwrap_err());
    assert!(reason.contains("公開"), "{reason}");
    not_private(s.push_report(&r, false).unwrap_err());
    let mut events = 0;
    not_private(
        s.batch_run(BatchKind::Push, &[], false, &mut |_| events += 1)
            .unwrap_err(),
    );
    assert_eq!(events, 0, "被擋的批次不應開始任何專案");
    not_private(s.rotate(&[], false, &mut |_| {}).unwrap_err());
    assert_eq!(t.remote_head(), head0, "保管庫 head 不得改變");
    assert_eq!(t.journal_state("a", &[&pid]), state0, "journal 不得改變");
}

#[test]
fn s09_indeterminate_probe_blocks() {
    for why in ["逾時", "HTTP 429（限流）", "HTTP 503"] {
        let t = T::new();
        t.github_device("a", &t.remote);
        let s = t.svc("a", Fake::new(ProbeResult::Indeterminate(why.into())));
        match s.storage_visibility().unwrap() {
            StorageVisibility::Unconfirmed(r) => assert!(r.contains(why), "{r}"),
            other => panic!("應為 Unconfirmed：{other:?}"),
        }
        let r = t.repo("p1");
        s.project_add(&r, "main", None).unwrap();
        let reason = not_private(s.push(&r, false).unwrap_err());
        assert!(reason.contains(why), "{reason}");
        assert_eq!(t.remote_head(), None, "不得發布");
    }
}

#[test]
fn s09_non_github_remote_blocks_without_probing() {
    let t = T::new();
    t.device("a", "https://git.example.invalid/amagi/vault.git");
    let probe = Fake::new(ProbeResult::NotFound);
    let s = t.svc("a", probe.clone());
    match s.storage_visibility().unwrap() {
        StorageVisibility::Unconfirmed(r) => assert!(r.contains("GitHub"), "{r}"),
        other => panic!("應為 Unconfirmed：{other:?}"),
    }
    let r = t.repo("p1");
    s.project_add(&r, "main", None).unwrap();
    not_private(s.push(&r, false).unwrap_err());
    not_private(
        s.batch_run(BatchKind::Push, &[], false, &mut |_| {})
            .unwrap_err(),
    );
    assert_eq!(probe.calls(), 0, "非 GitHub 主機不應探測");
}

// ───────────── 範圍：整批只查一次、讀取類不受影響、輪替 ─────────────

#[test]
fn s09_batch_push_checks_once_for_the_whole_batch() {
    let t = T::new();
    t.github_device("a", &t.remote);
    let probe = Fake::new(ProbeResult::NotFound);
    let s = t.svc("a", probe.clone());
    for name in ["p1", "p2", "p3"] {
        let r = t.repo(name);
        s.project_add(&r, "main", None).unwrap();
    }
    let res = s
        .batch_run(BatchKind::Push, &[], false, &mut |_| {})
        .unwrap();
    assert!(res.all_ok, "{res:?}");
    assert_eq!(probe.calls(), 1, "整批只查一次");
}

#[test]
fn s09_fetch_pull_status_and_plan_are_not_checked() {
    let t = T::new();
    // A 在 Private 時發布；之後同一保管庫被判為公開
    t.github_device("a", &t.remote);
    let ra = t.repo("p1");
    let pid = {
        let a = t.svc("a", Fake::new(ProbeResult::NotFound));
        let pid = a.project_add(&ra, "main", None).unwrap().project_id;
        published(a.push(&ra, false).unwrap());
        pid
    };
    let c2 = t.commit(&ra, "c2.txt", b"c2\n");
    published(
        t.svc("a", Fake::new(ProbeResult::NotFound))
            .push(&ra, false)
            .unwrap(),
    );

    // B：還原後以「公開」探測重開，讀取類動作照常
    let b0 = t.github_device("b", &t.remote);
    let a = t.svc("a", Fake::new(ProbeResult::NotFound));
    for (me, peer) in [(&a, &b0), (&b0, &a)] {
        let p = peer.device_public().unwrap();
        me.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
            .unwrap();
    }
    // A 加入 B 後需輪替才能讓 B 解密：在 Private 下輪替
    a.rotate(&[], false, &mut |_| {}).unwrap();

    let probe = Fake::new(ProbeResult::Public);
    let b = t.svc("b", probe.clone());
    let rb = t.root.join("p1-b");
    b.restore(&pid, &rb, "main").unwrap();
    assert_eq!(t.g(&rb, &["rev-parse", "HEAD"]), c2);
    b.fetch(&rb).unwrap();
    b.status(&rb).unwrap();
    b.status_view(&rb).unwrap();
    assert!(matches!(b.pull(&rb).unwrap(), PullOutcome::UpToDate));
    b.pull_report(&rb).unwrap();
    b.batch_plan(BatchKind::Push, &[], false).unwrap();
    assert!(
        b.batch_run(BatchKind::Fetch, &[], false, &mut |_| {})
            .unwrap()
            .all_ok
    );
    assert!(
        b.batch_run(BatchKind::Pull, &[], false, &mut |_| {})
            .unwrap()
            .all_ok
    );
    assert_eq!(probe.calls(), 0, "讀取類動作不應檢查可見性");
}

#[test]
fn s09_rotate_is_blocked_before_publishing() {
    let t = T::new();
    t.github_device("a", &t.remote);
    let r = t.repo("p1");
    let pid = {
        let a = t.svc("a", Fake::new(ProbeResult::NotFound));
        let pid = a.project_add(&r, "main", None).unwrap().project_id;
        published(a.push(&r, false).unwrap());
        // 加入新裝置 → 此專案待輪替
        let c = t.device("c", &t.local_url());
        let p = c.device_public().unwrap();
        a.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
            .unwrap();
        pid
    };
    let head0 = t.remote_head();
    let state0 = t.journal_state("a", &[&pid]);

    let a = t.svc("a", Fake::new(ProbeResult::Public));
    let reason = not_private(a.rotate(&[], false, &mut |_| {}).unwrap_err());
    assert!(reason.contains("公開"), "{reason}");
    assert_eq!(t.remote_head(), head0, "輪替被擋時保管庫 head 不得改變");
    assert_eq!(t.journal_state("a", &[&pid]), state0);

    // 對照：Private 時同一輪替確實會發布（證明上面的不變是因為被擋）
    let a = t.svc("a", Fake::new(ProbeResult::NotFound));
    a.rotate(&[], false, &mut |_| {}).unwrap();
    assert_ne!(t.remote_head(), head0);
}

// ───────────── D21：信任清單檔的發布同樣受 S09 約束 ─────────────

#[test]
fn s09_trust_file_is_not_published_until_private() {
    let t = T::new();
    t.github_device("a", &t.remote);
    let c = t.device("c", &t.local_url());
    {
        let a = t.svc("a", Fake::new(ProbeResult::NotFound));
        let p = c.device_public().unwrap();
        a.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
            .unwrap();
    }
    assert_eq!(t.remote_head(), None);

    // 公開：同步照常完成，但本機的信任清單檔不發布
    let probe = Fake::new(ProbeResult::Public);
    let a = t.svc("a", probe.clone());
    let r = a.trust_sync().unwrap();
    assert!(r.ran && !r.published, "{r:?}");
    assert!(
        r.publish_deferred
            .as_deref()
            .is_some_and(|w| w.contains("Private")),
        "{r:?}"
    );
    assert_eq!(t.remote_head(), None, "未確認為 Private 時不得寫入保管庫");
    assert_eq!(probe.calls(), 1);

    // 對照：Private 時同一同步確實會發布
    let a = t.svc("a", Fake::new(ProbeResult::NotFound));
    let r = a.trust_sync().unwrap();
    assert!(r.published && r.publish_deferred.is_none(), "{r:?}");
    assert!(t.remote_head().is_some());
}

// ───────────── r1 審查 R4：發布途中重新確認 ─────────────

/// 假探測：依序回傳 `results`，用完後重複最後一個。
struct Seq {
    results: Vec<ProbeResult>,
    calls: AtomicUsize,
}

impl VisibilityProbe for Seq {
    fn probe(&self, _: &GitHubRepo) -> ProbeResult {
        let i = self.calls.fetch_add(1, Ordering::SeqCst);
        self.results[i.min(self.results.len() - 1)].clone()
    }
}

#[test]
fn s09_push_stops_when_the_vault_stops_being_private_during_the_trust_sync() {
    let t = T::new();
    t.github_device("a", &t.remote);
    let c = t.device("c", &t.local_url());
    let r = t.repo("proj");
    {
        let a = t.svc("a", Fake::new(ProbeResult::NotFound));
        let p = c.device_public().unwrap();
        a.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
            .unwrap();
        a.project_add(&r, "main", None).unwrap();
    }
    // 入口檢查時還是 Private；發布信任清單檔前再查，已變成公開
    let probe = Arc::new(Seq {
        results: vec![ProbeResult::NotFound, ProbeResult::Public],
        calls: AtomicUsize::new(0),
    });
    let a = Service::new(Some(t.home("a")))
        .unwrap()
        .with_probe(probe.clone());
    let why = not_private(a.push(&r, false).unwrap_err());
    assert!(why.contains("公開"), "{why}");
    assert_eq!(probe.calls.load(Ordering::SeqCst), 2);
    assert_eq!(t.remote_head(), None, "信任清單檔與專案都不得發布");

    // 對照：一直是 Private 時同一操作會發布
    let a = t.svc("a", Fake::new(ProbeResult::NotFound));
    published(a.push(&r, false).unwrap());
    assert!(t.remote_head().is_some());
}

#[test]
fn s09_join_does_not_claim_the_invite_until_the_vault_is_private() {
    let t = T::new();
    t.github_device("a", &t.remote);
    let a = t.svc("a", Fake::new(ProbeResult::NotFound));
    let inv = a.invite(false, &mut |_| {}).unwrap();
    let h = t.remote_head();
    assert!(h.is_some());

    // 新電腦：先前中斷的設定留下了同一位址的保管庫登記（加入時須沿用，不得重複登記）。
    // 測試藉這筆登記讓鏡像把 GitHub URL 改寫到本機 bare repo
    let home = t.home("c");
    let seed = "11111111-1111-4111-8111-111111111111";
    let mirror = home.join("mirrors").join(seed);
    std::fs::create_dir_all(mirror.parent().unwrap()).unwrap();
    t.bare(&mirror);
    let key = format!("url.{}.insteadOf", t.local_url());
    let gd = format!("--git-dir={}", mirror.to_str().unwrap());
    t.g(&t.root, &[&gd, "config", &key, GH_URL]);
    Journal::open(&home.join("amagi.db"))
        .unwrap()
        .add_storage(seed, GH_URL, &mirror)
        .unwrap();

    // 保管庫是公開的：邀請驗證通過，但不領取、不寫入保管庫，這台電腦維持未加入
    let c = t.svc("c", Fake::new(ProbeResult::Public));
    let e = c.join(GH_URL, &inv.code, None).unwrap_err().to_string();
    assert!(e.contains("尚未完成加入") && e.contains("Private"), "{e}");
    assert!(!c.is_initialized());
    assert_eq!(t.remote_head(), h);

    // 確認為 Private 後，以同一組邀請碼接續
    let c = t.svc("c", Fake::new(ProbeResult::NotFound));
    let j = c.join(GH_URL, &inv.code, None).unwrap();
    assert_eq!(j.device_id, inv.device_id);
    assert_ne!(t.remote_head(), h);
    let info = c.storage_info().unwrap();
    assert_eq!(info.url, GH_URL);
    assert_eq!(
        PathBuf::from(info.mirror_path),
        mirror,
        "沿用既有的保管庫登記"
    );
}

#[test]
fn s09_invite_is_not_published_when_the_vault_stops_being_private() {
    let t = T::new();
    t.github_device("a", &t.remote);
    // 入口檢查時還是 Private；真正發布邀請包前再查，已變成公開
    let probe = Arc::new(Seq {
        results: vec![ProbeResult::NotFound, ProbeResult::Public],
        calls: AtomicUsize::new(0),
    });
    let a = Service::new(Some(t.home("a")))
        .unwrap()
        .with_probe(probe.clone());
    let why = match a.invite(false, &mut |_| {}) {
        Ok(_) => panic!("保管庫已公開，不應建立邀請"),
        Err(e) => not_private(e),
    };
    assert!(why.contains("公開"), "{why}");
    assert!(probe.calls.load(Ordering::SeqCst) >= 2);
    assert_eq!(t.remote_head(), None, "邀請包不得發布");
    // 邀請停在「尚未發布」；確認為 Private 後再執行一次，沿用同一把金鑰完成
    let list = a.invites().unwrap();
    assert_eq!(list.len(), 1);
    assert!(!list[0].published);
    let a = t.svc("a", Fake::new(ProbeResult::NotFound));
    let inv = a.invite(false, &mut |_| {}).unwrap();
    assert_eq!(inv.device_id, list[0].device_id);
    assert!(t.remote_head().is_some());
}
