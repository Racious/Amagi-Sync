//! M2 步驟 4（D20）：`Service` 層的裝置生命週期——輪替、信任清單檔的匯出與匯入、錨點與明確的解密失敗訊息。
//! 每台「裝置」各有獨立資料目錄，保管庫為本機 bare repo；全部為合成資料，不連網。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use amagi_app_service::{BatchOutcome, BatchStatus, RotationState, Service, ServiceError};
use amagi_git_adapter::{ConfigPolicy, Git, GitExe, RunOpts};
use amagi_journal::Journal;
use amagi_sync_core::{PullOutcome, PushOutcome, Relation};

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

    fn url(&self) -> String {
        self.remote.to_str().unwrap().replace('\\', "/")
    }

    fn home(&self, dev: &str) -> PathBuf {
        self.root.join(format!("home-{dev}"))
    }

    fn svc(&self, dev: &str) -> Service {
        Service::new(Some(self.home(dev))).unwrap()
    }

    /// 初始化裝置；`storage` 為真時設定保管庫。
    fn device(&self, dev: &str, storage: bool) -> Service {
        let s = self.svc(dev);
        s.init(None).unwrap();
        if storage {
            s.storage_add(&self.url()).unwrap();
        }
        s
    }

    /// `me` 加入 `peer`（以正確指紋）。
    fn trust(me: &Service, peer: &Service) {
        let p = peer.device_public().unwrap();
        me.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
            .unwrap();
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
        let env: Vec<(&str, &OsStr)> = IDENT.iter().map(|(k, v)| (*k, OsStr::new(*v))).collect();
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
        self.head(repo)
    }

    fn head(&self, repo: &Path) -> String {
        self.g(repo, &["rev-parse", "HEAD"])
    }

    /// 裝置的本機狀態快照：可信清單、設定檔、保管庫、各專案錨點與信任點、專案登記。
    fn snapshot(&self, dev: &str, s: &Service, pids: &[&str]) -> String {
        let home = self.home(dev);
        let cfg = std::fs::read(home.join("config.json")).unwrap();
        let trust = std::fs::read(home.join("keys").join("trust.dpapi")).unwrap();
        let j = Journal::open(&home.join("amagi.db")).unwrap();
        let per: Vec<String> = pids
            .iter()
            .map(|p| {
                format!(
                    "{:?}|{:?}|{:?}",
                    j.anchor(p).unwrap(),
                    j.trust(p).unwrap(),
                    j.project(p).unwrap()
                )
            })
            .collect();
        format!(
            "{:?}\n{}\n{:?}\n{:?}\n{}",
            s.device_list().unwrap(),
            String::from_utf8_lossy(&cfg),
            trust,
            j.projects().unwrap(),
            per.join("\n")
        )
    }
}

fn pair(t: &T) -> (Service, Service) {
    let a = t.device("a", true);
    let b = t.device("b", true);
    T::trust(&a, &b);
    T::trust(&b, &a);
    (a, b)
}

fn fp(s: &Service) -> String {
    s.device_public().unwrap().fingerprint()
}

fn id(s: &Service) -> String {
    s.device_public().unwrap().device_id
}

/// A 登記並首次發布 `name`；B 還原。回傳 (A repo, B repo, project id)。
fn shared(t: &T, a: &Service, b: &Service, name: &str) -> (PathBuf, PathBuf, String) {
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

// ───────────── 案例 1：明確的「尚未加密給本機」訊息 ─────────────

#[test]
fn d20_service_new_device_gets_not_recipient_until_rotated() {
    let t = T::new();
    let (a, b) = pair(&t);
    let (ra, _rb, pid) = shared(&t, &a, &b, "p1");
    let d = t.device("d", true);
    T::trust(&a, &d);
    T::trust(&d, &a);
    let s = a.status(&ra).unwrap();
    assert_eq!(s.rotation.unwrap().missing, vec![id(&d)]);
    let rd = t.root.join("p1-d");
    let e = d.restore(&pid, &rd, "main").unwrap_err();
    assert_eq!(e, ServiceError::NotRecipient);
    assert!(e.to_string().contains("尚未加密給本機"), "{e}");
    let r = a.rotate(&[], false, &mut |_| {}).unwrap();
    assert!(r.all_ok);
    assert_eq!(r.items[0].status, BatchStatus::Succeeded);
    assert_eq!(a.status(&ra).unwrap().rotation, None);
    assert!(matches!(
        d.restore(&pid, &rd, "main").unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(t.head(&rd), t.head(&ra));
}

// ───────────── 案例 3：多專案輪替 ─────────────

#[test]
fn d20_rotate_runs_only_where_needed_and_reports_blocked() {
    let t = T::new();
    let (a, b) = pair(&t);
    let (r1, _, _) = shared(&t, &a, &b, "p1");
    let (r2, r2b, _) = shared(&t, &a, &b, "p2");
    let (r3, _, _) = shared(&t, &a, &b, "p3");
    // p2：B 先發布新 commit，A 不拉 → A 落後
    t.commit(&r2b, "b.txt", b"b\n");
    b.push(&r2b, false).unwrap();
    let d = t.device("d", true);
    T::trust(&a, &d);
    // p3 先單獨輪替 → 之後不需輪替
    let r = a
        .rotate(std::slice::from_ref(&r3), false, &mut |_| {})
        .unwrap();
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].status, BatchStatus::Succeeded);
    // p3 之後本機有新 commit（領先）：不需輪替，輪替指令不得順手發布它
    t.commit(&r3, "local.txt", b"local only\n");
    // 計畫：p1、p2 待輪替（p2 受阻），p3 不需
    let plan = a.rotation_overview(&[]).unwrap();
    let st = |p: &Path| {
        let n = amagi_app_service::normalize(p).unwrap();
        plan.iter().find(|i| i.repo == n).unwrap().clone()
    };
    assert!(matches!(st(&r1).state, RotationState::Needed(_)));
    assert!(st(&r1).blocked.is_empty());
    assert!(matches!(st(&r2).state, RotationState::Needed(_)));
    assert_eq!(st(&r2).blocked, vec!["refs/heads/main".to_string()]);
    assert_eq!(st(&r3).state, RotationState::NotNeeded);
    let gens_before = t.g(&t.remote, &["rev-list", "--count", "refs/heads/main"]);
    // 執行
    let mut events = 0;
    let r = a.rotate(&[], false, &mut |_| events += 1).unwrap();
    assert_eq!(events, 6);
    assert!(!r.all_ok);
    let by = |p: &Path| {
        let n = amagi_app_service::normalize(p).unwrap();
        r.items.iter().find(|i| i.repo == n).unwrap().clone()
    };
    assert_eq!(by(&r1).status, BatchStatus::Succeeded);
    assert!(matches!(
        &by(&r1).outcome,
        BatchOutcome::Push(p) if matches!(p.outcome, PushOutcome::Published { checkpoint: true, .. })
    ));
    assert_eq!(by(&r2).status, BatchStatus::Refused);
    assert!(matches!(
        &by(&r2).outcome,
        BatchOutcome::Push(p) if matches!(p.outcome, PushOutcome::RefusedCheckpointBlocked(_))
    ));
    assert_eq!(by(&r3).status, BatchStatus::Unchanged);
    assert_eq!(by(&r3).outcome, BatchOutcome::NoRotationNeeded);
    // 只多了 p1 的一次發布
    assert_eq!(
        t.g(&t.remote, &["rev-list", "--count", "refs/heads/main"])
            .parse::<u64>()
            .unwrap(),
        gens_before.parse::<u64>().unwrap() + 1
    );
    assert!(a.status(&r2).unwrap().rotation.is_some());
    // p3 的本機領先 commit 未被發布
    assert_eq!(a.status(&r3).unwrap().relation, Some(Relation::Ahead(1)));
}

// ───────────── 案例 4、7：信任清單檔匯入（新裝置）與錨點 ─────────────

#[test]
fn d20_trust_import_rejections_change_nothing_then_correct_import_restores_via_anchor() {
    let t = T::new();
    let a = t.device("a", true);
    let ra = t.repo("p1");
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    a.push(&ra, false).unwrap();
    let recovery = a.create_recovery_key().unwrap();
    let n = t.device("n", false);
    // A 尚未加入 N 時匯出：本機不在清單
    let not_listed = a.trust_export().unwrap().bytes;
    T::trust(&a, &n);
    a.rotate(&[], false, &mut |_| {}).unwrap();
    let good = a.trust_export().unwrap();
    assert_eq!(good.projects, 1);
    assert_eq!(good.storage_url.as_deref(), Some(t.url().as_str()));
    // 檔案不含任何祕密：本機私鑰、復原金鑰祕密
    let text = String::from_utf8_lossy(&good.bytes).to_string();
    assert!(!text.contains("AGE-SECRET-KEY") && !text.contains("AMAGI-DEVICE-SECRET"));
    for line in recovery.secret.lines().filter(|l| l.len() > 40) {
        assert!(!text.contains(line), "含復原金鑰祕密");
    }
    let a_secret = std::fs::read(t.home("a").join("keys").join("device.dpapi")).unwrap();
    assert!(!good
        .bytes
        .windows(32)
        .any(|w| a_secret.windows(32).any(|x| x == w)));

    let snap = || t.snapshot("n", &n, &[&pid]);
    let before = snap();
    let flip = |bytes: &[u8], field: &str| -> Vec<u8> {
        let mut v: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        let s = v[field].as_str().unwrap().to_string();
        let changed = if field == "signature" {
            format!("{}{}", if &s[..1] == "0" { "1" } else { "0" }, &s[1..])
        } else {
            s.replacen("\"generation\":2", "\"generation\":9", 1)
        };
        assert_ne!(changed, s, "{field} 未被改動");
        v[field] = changed.into();
        serde_json::to_vec(&v).unwrap()
    };
    let cases: Vec<(&str, Vec<u8>, Option<String>)> = vec![
        ("指紋錯誤", good.bytes.clone(), Some(fp(&n))),
        ("未提供指紋", good.bytes.clone(), None),
        (
            "簽章改一個位元",
            flip(&good.bytes, "signature"),
            Some(fp(&a)),
        ),
        ("內容被改", flip(&good.bytes, "payload_json"), Some(fp(&a))),
        ("本機不在清單", not_listed.clone(), Some(fp(&a))),
        ("不是 JSON", b"not a bundle".to_vec(), Some(fp(&a))),
    ];
    for (case, bytes, f) in &cases {
        let r = n.trust_import(bytes, f.as_deref());
        assert!(matches!(r, Err(ServiceError::Failed(_))), "{case}：{r:?}");
        assert_eq!(snap(), before, "{case}：狀態被改動");
    }
    // 簽署者已被本機撤銷 → 拒絕（另一台 M：先信任 A 再撤銷）
    let m = t.device("m", false);
    T::trust(&a, &m);
    T::trust(&m, &a);
    m.device_revoke(&id(&a)).unwrap();
    let for_m = a.trust_export().unwrap().bytes;
    let m_before = t.snapshot("m", &m, &[&pid]);
    let r = m.trust_import(&for_m, Some(&fp(&a)));
    assert!(r.is_err(), "{r:?}");
    assert_eq!(t.snapshot("m", &m, &[&pid]), m_before);

    // 正確指紋 → 成功：可信清單、保管庫 URL、錨點
    let imp = n.trust_import(&good.bytes, Some(&fp(&a))).unwrap();
    assert_eq!(imp.signer_device_id, id(&a));
    assert_eq!(imp.anchors_written, 1);
    assert_eq!(imp.storage_url_set.as_deref(), Some(t.url().as_str()));
    assert!(n
        .device_list()
        .unwrap()
        .iter()
        .any(|d| d.device_id == id(&a)));
    assert_eq!(n.storage_info().unwrap().url, t.url());
    // 還原經錨點
    let rn = t.root.join("p1-n");
    assert!(matches!(
        n.restore(&pid, &rn, "main").unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(t.head(&rn), t.head(&ra));
    assert_eq!(n.trust_origin(&rn).unwrap(), Some(true));
    // 對照：沒有錨點的裝置還原為 TOFU
    let b = t.device("b", true);
    T::trust(&a, &b);
    T::trust(&b, &a);
    a.rotate(&[], false, &mut |_| {}).unwrap();
    let rb = t.root.join("p1-b");
    b.restore(&pid, &rb, "main").unwrap();
    assert_eq!(b.trust_origin(&rb).unwrap(), Some(false));
}

// ───────────── 案例 5：既有裝置更新 ─────────────

#[test]
fn d20_existing_device_imports_without_fingerprint_and_push_adds_no_extra_checkpoint() {
    let t = T::new();
    let (a, b) = pair(&t);
    let (_ra, rb, _) = shared(&t, &a, &b, "p1");
    let d = t.device("d", true);
    T::trust(&a, &d);
    a.rotate(&[], false, &mut |_| {}).unwrap();
    // B 尚不知道 D：狀態顯示最新物件多加密給 D（extra）
    assert_eq!(b.status(&rb).unwrap().rotation.unwrap().extra, vec![id(&d)]);
    let bundle = a.trust_export().unwrap().bytes;
    let imp = b.trust_import(&bundle, None).unwrap();
    assert_eq!(imp.storage_url_set, None);
    assert!(b
        .device_list()
        .unwrap()
        .iter()
        .any(|x| x.device_id == id(&d)));
    // 收件者集合與 A 相同：不待輪替，下一次 Push 為增量（不觸發多餘 checkpoint）
    assert_eq!(b.status(&rb).unwrap().rotation, None);
    t.commit(&rb, "b.txt", b"b\n");
    assert!(matches!(
        b.push(&rb, false).unwrap(),
        PushOutcome::Published {
            checkpoint: false,
            ..
        }
    ));
}

// ───────────── 案例 6：單向規則 ─────────────

#[test]
fn d20_import_keeps_local_revocations_and_refuses_self_revoked() {
    let t = T::new();
    let (a, b) = pair(&t);
    let c = t.device("c", false);
    T::trust(&a, &c);
    T::trust(&b, &c);
    let with_c = a.trust_export().unwrap().bytes;
    b.device_revoke(&id(&c)).unwrap();
    let imp = b.trust_import(&with_c, None).unwrap();
    assert_eq!(imp.kept_revoked, vec![id(&c)]);
    let role = |s: &Service, who: &str| {
        s.device_list()
            .unwrap()
            .into_iter()
            .find(|d| d.device_id == who)
            .map(|d| d.role)
    };
    assert_eq!(
        role(&b, &id(&c)),
        Some(amagi_app_service::DeviceRole::Revoked)
    );
    // A 撤銷 B 後匯出：清單把 B 列為撤銷 → B 拒絕，狀態不變
    a.device_revoke(&id(&b)).unwrap();
    let revoking_b = a.trust_export().unwrap().bytes;
    let before = t.snapshot("b", &b, &[]);
    assert!(b.trust_import(&revoking_b, None).is_err());
    assert_eq!(t.snapshot("b", &b, &[]), before);
    assert_eq!(
        role(&b, &id(&b)),
        Some(amagi_app_service::DeviceRole::Device)
    );
}

// ───────────── 案例 8：錨點只許前進、URL 不同即拒絕 ─────────────

#[test]
fn d20_anchor_only_moves_forward_and_url_mismatch_is_refused() {
    let t = T::new();
    let a = t.device("a", true);
    let n = t.device("n", false);
    T::trust(&a, &n);
    let ra = t.repo("p1");
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    a.push(&ra, false).unwrap();
    let old = a.trust_export().unwrap().bytes;
    t.commit(&ra, "2.txt", b"2\n");
    a.push(&ra, false).unwrap();
    let new = a.trust_export().unwrap().bytes;
    n.trust_import(&new, Some(&fp(&a))).unwrap();
    let anchor_gen = |dev: &str| {
        Journal::open(&t.home(dev).join("amagi.db"))
            .unwrap()
            .anchor(&pid)
            .unwrap()
            .map(|x| x.generation)
    };
    assert_eq!(anchor_gen("n"), Some(2));
    let before = t.snapshot("n", &n, &[&pid]);
    let r = n.trust_import(&old, None);
    assert!(r.is_err(), "{r:?}");
    assert_eq!(t.snapshot("n", &n, &[&pid]), before);
    assert_eq!(anchor_gen("n"), Some(2));
    // 重新匯入同一份（同代同 digest）不視為錯誤，也不寫入新錨點
    assert_eq!(n.trust_import(&new, None).unwrap().anchors_written, 0);

    // 保管庫 URL 與本機已設定者不同 → 拒絕、不做任何變更
    let other = t.root.join("other.git");
    t.bare(&other);
    let m = t.svc("m");
    m.init(None).unwrap();
    m.storage_add(&other.to_str().unwrap().replace('\\', "/"))
        .unwrap();
    T::trust(&a, &m);
    let for_m = a.trust_export().unwrap().bytes;
    let before = t.snapshot("m", &m, &[&pid]);
    let e = m.trust_import(&for_m, Some(&fp(&a))).unwrap_err();
    assert!(e.to_string().contains("URL"), "{e}");
    assert_eq!(t.snapshot("m", &m, &[&pid]), before);
}

// ───────────── M2 r1 審查回歸（R2、R4） ─────────────

fn role_of(s: &Service, who: &str) -> Option<amagi_app_service::DeviceRole> {
    s.device_list()
        .unwrap()
        .into_iter()
        .find(|d| d.device_id == who)
        .map(|d| d.role)
}

/// R2：新裝置匯入時，錨點與 storage 列已寫入、config 寫入失敗（`config.json.tmp` 同名目錄注入 I/O 失敗）。
/// 排除障礙後以同一份清單重試必須成功，且得到完整一致的狀態（保管庫、可信清單、錨點、可經錨點還原）。
#[test]
fn m2r1_trust_import_retry_after_config_write_failure_completes() {
    let t = T::new();
    let a = t.device("a", true);
    let b = t.device("b", false);
    T::trust(&a, &b);
    let ra = t.repo("project-a");
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    a.push(&ra, false).unwrap();
    let export = a.trust_export().unwrap();
    let blocker = t.home("b").join("config.json.tmp");
    std::fs::create_dir(&blocker).unwrap();
    let first = b.trust_import(&export.bytes, Some(&fp(&a)));
    assert!(first.is_err(), "{first:?}");
    // 半套狀態確實存在：錨點已寫入、config 仍未設定保管庫
    let anchor = |dev: &str| {
        Journal::open(&t.home(dev).join("amagi.db"))
            .unwrap()
            .anchor(&pid)
            .unwrap()
    };
    assert!(anchor("b").is_some());
    assert!(b.storage_info().is_err());
    std::fs::remove_dir(&blocker).unwrap();
    let retry = b.trust_import(&export.bytes, Some(&fp(&a)));
    let imp = retry.unwrap_or_else(|e| panic!("排除障礙後重試仍失敗：{e}"));
    assert_eq!(imp.storage_url_set.as_deref(), Some(t.url().as_str()));
    assert_eq!(b.storage_info().unwrap().url, t.url());
    assert!(anchor("b").is_some());
    assert!(b
        .device_list()
        .unwrap()
        .iter()
        .any(|d| d.device_id == id(&a)));
    // 冪等只限同一份未完成的設定：已設定後再設定（即使同 URL）仍依原規則拒絕
    assert!(b.storage_add(&t.url()).is_err());
    let rb = t.root.join("project-a-b");
    assert!(matches!(
        b.restore(&pid, &rb, "main").unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(t.head(&rb), t.head(&ra));
    assert_eq!(b.trust_origin(&rb).unwrap(), Some(true));
}

/// R4：重放較舊（仍由可信裝置簽署）的信任清單，不得移除本機較新的成員（裝置與復原金鑰），
/// 也不得移除只有本機知道的裝置；清單缺席不等於移除。
#[test]
fn m2r1_old_trust_bundle_cannot_drop_newer_members() {
    let t = T::new();
    let (a, b) = pair(&t);
    let c = t.device("c", false);
    let d = t.device("d", false);
    let old = a.trust_export().unwrap().bytes;
    T::trust(&a, &c);
    let rec = a.create_recovery_key().unwrap();
    let newer = a.trust_export().unwrap().bytes;
    let imp = b.trust_import(&newer, None).unwrap();
    let mut added = imp.added.clone();
    added.sort();
    let mut want = vec![id(&c), rec.recovery_id.clone()];
    want.sort();
    assert_eq!(added, want);
    // 只有 B 知道的裝置 D
    T::trust(&b, &d);
    let imp = b.trust_import(&old, None).unwrap();
    assert!(
        imp.added.is_empty() && imp.newly_revoked.is_empty(),
        "{imp:?}"
    );
    use amagi_app_service::DeviceRole::{Device, Recovery};
    assert_eq!(
        role_of(&b, &id(&c)),
        Some(Device),
        "較舊清單移除了較新的裝置"
    );
    assert_eq!(
        role_of(&b, &rec.recovery_id),
        Some(Recovery),
        "較舊清單移除了復原金鑰"
    );
    assert_eq!(
        role_of(&b, &id(&d)),
        Some(Device),
        "清單缺席的本機裝置被移除"
    );
    assert_eq!(role_of(&b, &id(&a)), Some(Device));
    assert_eq!((imp.devices, imp.recovery, imp.revoked), (4, 1, 0));
}

/// R4：清單把本機仍信任的裝置列為撤銷 → 該裝置移入 revoked（撤銷單調）；
/// 之後再匯入把它列為可信的舊清單，也不會復活。
#[test]
fn m2r1_bundle_revocation_is_monotonic_and_old_bundle_cannot_revive() {
    let t = T::new();
    let (a, b) = pair(&t);
    let c = t.device("c", false);
    T::trust(&a, &c);
    T::trust(&b, &c);
    let with_c = a.trust_export().unwrap().bytes;
    a.device_revoke(&id(&c)).unwrap();
    let revoking_c = a.trust_export().unwrap().bytes;
    let imp = b.trust_import(&revoking_c, None).unwrap();
    assert_eq!(imp.newly_revoked, vec![id(&c)]);
    use amagi_app_service::DeviceRole::Revoked;
    assert_eq!(role_of(&b, &id(&c)), Some(Revoked));
    let imp = b.trust_import(&with_c, None).unwrap();
    assert_eq!(imp.kept_revoked, vec![id(&c)]);
    assert_eq!(role_of(&b, &id(&c)), Some(Revoked), "已撤銷的裝置被復活");
}
