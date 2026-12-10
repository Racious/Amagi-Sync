//! D21：信任名單自動同步。多台「裝置」各有獨立資料目錄，保管庫為本機 bare repo；全部為合成資料，不連網。

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use amagi_app_service::{DeviceRole, Service, TrustEventKind, TrustSyncReport};
use amagi_crypto::{
    encrypt_bytes, seal_trust_bundle, DevicePublic, DeviceSecret, TrustBundlePayload,
    TRUST_BUNDLE_VERSION,
};
use amagi_git_adapter::{ConfigPolicy, Git, GitExe, RunOpts};
use amagi_keystore::KeyStore;
use amagi_storage_git::StoragePath;
use amagi_sync_core::{PullOutcome, PushOutcome};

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

    fn home(&self, dev: &str) -> PathBuf {
        self.root.join(format!("home-{dev}"))
    }

    fn svc(&self, dev: &str) -> Service {
        Service::new(Some(self.home(dev))).unwrap()
    }

    /// 初始化一台裝置並設定保管庫。
    fn device(&self, dev: &str) -> Service {
        let s = self.svc(dev);
        s.init(None).unwrap();
        s.storage_add(&self.url()).unwrap();
        s
    }

    /// 測試夾具：直接讀出某台裝置的祕密金鑰，用來偽造「由該裝置簽署」的檔案。
    fn secret(&self, dev: &str) -> DeviceSecret {
        KeyStore::new(&self.home(dev).join("keys"))
            .load_device()
            .unwrap()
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

    fn remote_commits(&self) -> usize {
        let o = self
            .git()
            .run(&self.remote, &["rev-list", "--count", "refs/heads/main"])
            .unwrap();
        if o.success() {
            o.text().parse().unwrap()
        } else {
            0
        }
    }

    /// 在遠端以目前 head 為 parent 造 commit，把 `path` 換成 `bytes`（模擬外部寫入或竄改）。
    fn forge(&self, path: &StoragePath, bytes: &[u8]) {
        let git = self.git();
        let parent = self.g(&self.remote, &["rev-parse", "refs/heads/main"]);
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

/// `me` 以指紋核對的方式手動加入 `peer`（單向）。
fn trust(me: &Service, peer: &Service) {
    let p = peer.device_public().unwrap();
    me.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
        .unwrap();
}

fn id(s: &Service) -> String {
    s.device_public().unwrap().device_id
}

/// 某台裝置目前信任的裝置 ID（不含復原金鑰與已撤銷）。
fn trusted(s: &Service) -> BTreeSet<String> {
    s.device_list()
        .unwrap()
        .into_iter()
        .filter(|d| d.role == DeviceRole::Device)
        .map(|d| d.device_id)
        .collect()
}

fn role_of(s: &Service, device_id: &str) -> Option<DeviceRole> {
    s.device_list()
        .unwrap()
        .into_iter()
        .find(|d| d.device_id == device_id)
        .map(|d| d.role)
}

fn ignored(r: &TrustSyncReport) -> Vec<(String, String)> {
    r.ignored
        .iter()
        .map(|i| (i.device_id.clone(), i.reason.clone()))
        .collect()
}

fn published(o: PushOutcome) {
    assert!(matches!(o, PushOutcome::Published { .. }), "{o:?}");
}

/// A、B 互相手動配對；C 只與 A 互相配對。B 與 C 彼此不認識。
fn star(t: &T) -> (Service, Service, Service) {
    let (a, b, c) = (t.device("a"), t.device("b"), t.device("c"));
    for (x, y) in [(&a, &b), (&b, &a), (&a, &c), (&c, &a)] {
        trust(x, y);
    }
    (a, b, c)
}

/// [`star`] 之後三台各同步一次，全部互相信任。
fn converged(t: &T) -> (Service, Service, Service) {
    let (a, b, c) = star(t);
    for s in [&a, &b, &c] {
        s.trust_sync().unwrap();
    }
    let all: BTreeSet<String> = [id(&a), id(&b), id(&c)].into();
    for s in [&a, &b, &c] {
        assert_eq!(trusted(s), all);
    }
    (a, b, c)
}

/// 以 `signer` 簽署一份列出 `devices` 的信任清單，加密給 `readers`。
fn forged_trust(
    signer: &DeviceSecret,
    devices: &[DevicePublic],
    readers: &[DevicePublic],
) -> Vec<u8> {
    let payload = TrustBundlePayload {
        format_version: TRUST_BUNDLE_VERSION,
        signer: signer.public(),
        created_at: 1,
        devices: devices.to_vec(),
        recovery: vec![],
        revoked: vec![],
        storage_url: None,
        projects: vec![],
    };
    let bundle = seal_trust_bundle(&payload, signer).unwrap();
    let recipients: Vec<_> = readers.iter().map(|d| d.parse_keys().unwrap().0).collect();
    encrypt_bytes(&bundle, &recipients).unwrap()
}

#[test]
fn d21_three_devices_converge_without_pairing_every_pair() {
    let t = T::new();
    let (a, b, c) = star(&t);
    let (ia, ib, ic) = (id(&a), id(&b), id(&c));
    assert_eq!(trusted(&b), [ia.clone(), ib.clone()].into());
    assert_eq!(trusted(&c), [ia.clone(), ic.clone()].into());

    // A：沒有可匯入的內容，發布自己的清單
    let r = a.trust_sync().unwrap();
    assert!(r.ran && r.published && !r.trust_changed(), "{r:?}");
    assert_eq!(t.remote_commits(), 1);

    // B：從 A 的清單得知 C，並留下通知（誰加入、消息來自誰）
    let r = b.trust_sync().unwrap();
    assert_eq!(r.added, vec![ic.clone()]);
    assert!(r.published && r.trust_changed() && r.ignored.is_empty());
    assert_eq!(trusted(&b), [ia.clone(), ib.clone(), ic.clone()].into());
    let notices = b.trust_notices().unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].kind, TrustEventKind::DeviceAdded);
    assert_eq!(notices[0].device_id, ic);
    assert_eq!(notices[0].source_device_id.as_deref(), Some(ia.as_str()));
    assert_eq!(b.trust_notices_ack(notices[0].event_id).unwrap(), 1);
    assert!(b.trust_notices().unwrap().is_empty());

    // C：先從 A 的清單得知 B，同一次同步內 B 的清單也因此變成可採用
    let r = c.trust_sync().unwrap();
    assert_eq!(r.added, vec![ib.clone()]);
    assert!(r.published && r.ignored.is_empty(), "{r:?}");
    assert_eq!(trusted(&c), [ia.clone(), ib.clone(), ic.clone()].into());
    assert_eq!(t.remote_commits(), 3);

    // 再同步：沒有任何變化，也不再產生 commit
    for s in [&a, &b, &c] {
        let r = s.trust_sync().unwrap();
        assert!(
            r.ran && !r.published && !r.trust_changed() && r.ignored.is_empty(),
            "{r:?}"
        );
        assert!(r.publish_deferred.is_none());
    }
    assert_eq!(t.remote_commits(), 3);
    assert!(a.trust_notices().unwrap().is_empty());

    // 實際效果：A 發布專案；C 取回、提交、發布；從未與 C 配對的 B 能驗證並取得 C 的版本
    let ra = t.repo("proj");
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    published(a.push(&ra, false).unwrap());
    let (rb, rc) = (t.root.join("proj-b"), t.root.join("proj-c"));
    b.restore(&pid, &rb, "main").unwrap();
    c.restore(&pid, &rc, "main").unwrap();
    let tip = t.commit(&rc, "c.txt", b"from c");
    published(c.push(&rc, false).unwrap());
    assert!(matches!(
        b.pull(&rb).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(t.head(&rb), tip);
}

#[test]
fn d21_revocation_propagates_and_a_revoked_signer_is_ignored() {
    let t = T::new();
    let (a, b, c) = converged(&t);
    let (ia, ib, ic) = (id(&a), id(&b), id(&c));
    let before = t.remote_commits();

    // A 撤銷 C：撤銷當下即發布 A 的清單
    a.device_revoke(&ic).unwrap();
    assert_eq!(t.remote_commits(), before + 1);
    assert_eq!(role_of(&a, &ic), Some(DeviceRole::Revoked));

    // B 同步後也撤銷 C，並留下通知
    let r = b.trust_sync().unwrap();
    assert_eq!(r.revoked, vec![ic.clone()]);
    assert!(r.added.is_empty() && r.published);
    assert_eq!(role_of(&b, &ic), Some(DeviceRole::Revoked));
    // B 先前得知 C 加入的通知仍在，後面接著撤銷通知
    let n = b.trust_notices().unwrap();
    assert_eq!(
        n.iter().map(|e| e.kind).collect::<Vec<_>>(),
        vec![TrustEventKind::DeviceAdded, TrustEventKind::DeviceRevoked]
    );
    let last = n.last().unwrap();
    assert_eq!(
        (last.device_id.as_str(), last.source_device_id.as_deref()),
        (ic.as_str(), Some(ia.as_str()))
    );

    // C：A、B 的新清單都不再加密給它，略過且清單不變；同一份內容第二次不再回報
    let r = c.trust_sync().unwrap();
    assert!(!r.trust_changed());
    let mut ig = ignored(&r);
    ig.sort();
    let mut want = vec![
        (ia.clone(), "未加密給本機".to_string()),
        (ib.clone(), "未加密給本機".to_string()),
    ];
    want.sort();
    assert_eq!(ig, want);
    assert_eq!(trusted(&c), [ia.clone(), ib.clone(), ic.clone()].into());
    assert!(c.trust_sync().unwrap().ignored.is_empty());

    // 已被撤銷的 C 改了自己的清單（多一把復原金鑰）並發布：A、B 都不採用
    let rk = c.create_recovery_key().unwrap();
    assert!(c.trust_sync().unwrap().published);
    for s in [&a, &b] {
        let r = s.trust_sync().unwrap();
        assert_eq!(
            ignored(&r),
            vec![(ic.clone(), "簽署裝置已被撤銷".to_string())]
        );
        assert!(!r.trust_changed());
        assert_eq!(role_of(s, &rk.recovery_id), None);
        assert_eq!(trusted(s), [ia.clone(), ib.clone()].into());
    }
}

#[test]
fn d21_abnormal_trust_files_are_skipped_and_never_break_operations() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    trust(&a, &b);
    trust(&b, &a);
    a.trust_sync().unwrap();
    b.trust_sync().unwrap();
    let (pa, pb) = (a.device_public().unwrap(), b.device_public().unwrap());
    let (ia, ib) = (pa.device_id.clone(), pb.device_id.clone());
    let b_slot = StoragePath::trust(&ib).unwrap();
    let both: BTreeSet<String> = [ia.clone(), ib.clone()].into();

    // (1) B 的檔案被換成亂碼：略過；同一份內容不再重複處理
    t.forge(&b_slot, b"not an age file");
    let r = a.trust_sync().unwrap();
    assert_eq!(
        ignored(&r),
        vec![(ib.clone(), "無法解密或內容損毀".to_string())]
    );
    assert!(a.trust_sync().unwrap().ignored.is_empty());

    // (2) 不認識的裝置 X 放了一份把自己列為可信的清單（加密給 A）：不採用，而且每次都重新判斷
    let x = DeviceSecret::generate();
    let x_file = forged_trust(&x, &[x.public(), pa.clone()], std::slice::from_ref(&pa));
    t.forge(&StoragePath::trust(x.device_id()).unwrap(), &x_file);
    for _ in 0..2 {
        let r = a.trust_sync().unwrap();
        assert_eq!(
            ignored(&r),
            vec![(
                x.device_id().to_string(),
                "簽署裝置不在本機可信清單中".to_string()
            )]
        );
        assert_eq!(trusted(&a), both);
    }

    // (3) 由 B 簽署、多列一台 Y 的清單，卻放在別台裝置的檔名下：檔名與簽署者不符，不採用
    let b_secret = t.secret("b");
    let y = DeviceSecret::generate();
    let with_y = forged_trust(
        &b_secret,
        &[pb.clone(), pa.clone(), y.public()],
        std::slice::from_ref(&pa),
    );
    t.forge(&StoragePath::trust(y.device_id()).unwrap(), &with_y);
    let r = a.trust_sync().unwrap();
    assert!(ignored(&r).contains(&(y.device_id().to_string(), "檔名與簽署裝置不符".to_string())));
    assert_eq!(trusted(&a), both);

    // (4) 密文被改一個位元組
    let mut tampered = with_y.clone();
    let n = tampered.len() - 1;
    tampered[n] ^= 1;
    t.forge(&b_slot, &tampered);
    let r = a.trust_sync().unwrap();
    assert!(ignored(&r).contains(&(ib.clone(), "無法解密或內容損毀".to_string())));
    assert_eq!(trusted(&a), both);

    // 以上異常檔案都在保管庫時，一般操作照常
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());
    a.status(&ra).unwrap();
    assert_eq!(a.trust_sync_last_error().unwrap(), None);

    // 對照：同一份內容放在 B 自己的檔名下就會被採用（證明 (3) 被拒是因為檔名）
    t.forge(&b_slot, &with_y);
    let r = a.trust_sync().unwrap();
    assert_eq!(r.added, vec![y.device_id().to_string()]);
    assert!(trusted(&a).contains(y.device_id()));
}

#[test]
fn d21_read_operations_import_but_only_publishing_operations_publish() {
    let t = T::new();
    let (a, b, c) = star(&t);
    let (ic, ib) = (id(&c), id(&b));
    a.trust_sync().unwrap();
    let ra = t.repo("proj");
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    published(a.push(&ra, false).unwrap());
    assert_eq!(t.remote_commits(), 2);
    drop(b);

    // B 還原（取回類）：匯入 A 的清單，但不發布自己的
    let b = t.svc("b").with_trust_sync_interval(3600);
    let rb = t.root.join("proj-b");
    b.restore(&pid, &rb, "main").unwrap();
    assert!(trusted(&b).contains(&ic));
    assert_eq!(t.remote_commits(), 2, "取回類操作不得發布");

    // A 再加入 D。B 在間隔內查狀態不重新同步；Pull 則一定同步（仍不發布）
    let d = t.device("d");
    trust(&a, &d);
    trust(&d, &a);
    assert!(a.trust_sync().unwrap().published);
    assert_eq!(t.remote_commits(), 3);
    b.status(&rb).unwrap();
    b.status_view(&rb).unwrap();
    b.fetch(&rb).unwrap();
    assert!(
        !trusted(&b).contains(&id(&d)),
        "間隔內的唯讀查詢不應重新同步"
    );
    b.pull(&rb).unwrap();
    assert!(trusted(&b).contains(&id(&d)));
    assert_eq!(t.remote_commits(), 3);

    // 間隔設為 0 的唯讀查詢每次都同步（另一個資料目錄 C）
    let c = t.svc("c").with_trust_sync_interval(0);
    let rc = t.root.join("proj-c");
    c.restore(&pid, &rc, "main").unwrap();
    assert!(trusted(&c).contains(&ib));
    let e = t.device("e");
    trust(&a, &e);
    trust(&e, &a);
    assert!(a.trust_sync().unwrap().published);
    c.status(&rc).unwrap();
    assert!(trusted(&c).contains(&id(&e)));
    let n = t.remote_commits();
    assert_eq!(n, 4);

    // B Push：先發布自己的清單，再發布專案（收件者已含 D）
    t.commit(&rb, "b.txt", b"from b");
    published(b.push(&rb, false).unwrap());
    assert_eq!(t.remote_commits(), n + 2);
    // D 從未與 B 配對，仍能驗證 B 簽署的版本並取回
    let rd = t.root.join("proj-d");
    d.restore(&pid, &rd, "main").unwrap();
    assert_eq!(t.head(&rd), t.head(&rb));
}

#[test]
fn d21_single_device_does_not_sync_or_publish() {
    let t = T::new();
    let a = t.device("a");
    let r = a.trust_sync().unwrap();
    assert!(!r.ran);
    assert_eq!(r.not_run_reason.as_deref(), Some("只有本機一台裝置"));
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());
    assert_eq!(t.remote_commits(), 1, "單機不應多出信任清單的 commit");
    // 尚未設定保管庫
    let lone = t.svc("z");
    lone.init(None).unwrap();
    assert_eq!(
        lone.trust_sync().unwrap().not_run_reason.as_deref(),
        Some("尚未設定保管庫")
    );
}

#[test]
fn d21_offline_sync_is_skipped_and_recovers() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    trust(&a, &b);
    trust(&b, &a);
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    let r = a.trust_sync().unwrap();
    assert!(!r.ran && !r.published);
    assert_eq!(r.not_run_reason.as_deref(), Some("連不上保管庫"));
    // 離線時撤銷仍然成功（發布延後）
    let extra = t.svc("x");
    extra.init(None).unwrap();
    trust(&a, &extra);
    a.device_revoke(&id(&extra)).unwrap();
    assert_eq!(role_of(&a, &id(&extra)), Some(DeviceRole::Revoked));
    std::fs::rename(&away, &t.remote).unwrap();
    let r = a.trust_sync().unwrap();
    assert!(r.ran && r.published);
    // B 取得 A 的清單：撤銷也一併得知（B 原本不認識該裝置，因此不算「本機撤銷」，但會記入已撤銷）
    let r = b.trust_sync().unwrap();
    assert!(r.revoked.is_empty() && r.added.is_empty());
    assert_eq!(role_of(&b, &id(&extra)), Some(DeviceRole::Revoked));
}

// ───────────── r1 審查 R3／R7 ─────────────

impl T {
    fn remote_head(&self) -> String {
        self.g(&self.remote, &["rev-parse", "refs/heads/main"])
    }

    /// 保管庫兩個 commit 之間變動的路徑。
    fn changed(&self, from: &str, to: &str) -> Vec<String> {
        self.g(&self.remote, &["diff", "--name-only", from, to])
            .lines()
            .map(str::to_string)
            .collect()
    }
}

fn trust_file(device_id: &str) -> String {
    format!("trust/{device_id}.age")
}

/// 以 `signer` 簽署一份列出 `devices`、撤銷 `revoked` 的信任清單，加密給 `readers`。
fn forged_list(
    signer: &DeviceSecret,
    devices: &[DevicePublic],
    revoked: &[DevicePublic],
    readers: &[DevicePublic],
) -> Vec<u8> {
    let payload = TrustBundlePayload {
        format_version: TRUST_BUNDLE_VERSION,
        signer: signer.public(),
        created_at: 1,
        devices: devices.to_vec(),
        recovery: vec![],
        revoked: revoked.to_vec(),
        storage_url: None,
        projects: vec![],
    };
    let bundle = seal_trust_bundle(&payload, signer).unwrap();
    let recipients: Vec<_> = readers.iter().map(|d| d.parse_keys().unwrap().0).collect();
    encrypt_bytes(&bundle, &recipients).unwrap()
}

#[test]
fn d21_revocations_in_a_batch_apply_before_additions_in_any_order() {
    // 檔案依裝置 ID 排序處理。被撤銷的一方排在前或排在後，結果都必須相同
    for victim_first in [true, false] {
        let t = T::new();
        let (a, _b, _c) = (t.device("a"), t.device("b"), t.device("c"));
        let (sb, sc) = (t.secret("b"), t.secret("c"));
        for s in [&sb, &sc] {
            let p = s.public();
            a.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
                .unwrap();
        }
        assert!(a.trust_sync().unwrap().published);
        let x = t.device("x").device_public().unwrap();
        let me = a.device_public().unwrap();
        let mut pair = [sb, sc];
        pair.sort_by_key(|s| s.public().device_id);
        if !victim_first {
            pair.reverse();
        }
        let [victim, revoker] = pair;
        let (vp, rp) = (victim.public(), revoker.public());
        // 被撤銷的一方：清單多列一台 X。另一方：清單撤銷了前者。A 在同一次同步看到這兩份
        t.forge(
            &StoragePath::trust(&vp.device_id).unwrap(),
            &forged_list(
                &victim,
                &[me.clone(), vp.clone(), x.clone()],
                &[],
                std::slice::from_ref(&me),
            ),
        );
        t.forge(
            &StoragePath::trust(&rp.device_id).unwrap(),
            &forged_list(
                &revoker,
                &[me.clone(), rp.clone()],
                std::slice::from_ref(&vp),
                std::slice::from_ref(&me),
            ),
        );
        let r = a.trust_sync().unwrap();
        assert_eq!(r.revoked, vec![vp.device_id.clone()], "{r:?}");
        assert!(r.added.is_empty(), "已撤銷裝置引入的 X 不得加入：{r:?}");
        assert_eq!(
            ignored(&r),
            vec![(vp.device_id.clone(), "簽署裝置已被撤銷".to_string())]
        );
        assert_eq!(role_of(&a, &vp.device_id), Some(DeviceRole::Revoked));
        assert_eq!(role_of(&a, &x.device_id), None);
        assert_eq!(trusted(&a), [id(&a), rp.device_id.clone()].into());
    }
}

#[test]
fn d21_two_devices_revoking_each_other_are_both_revoked() {
    let t = T::new();
    let (a, _b, _c) = (t.device("a"), t.device("b"), t.device("c"));
    let (sb, sc) = (t.secret("b"), t.secret("c"));
    for s in [&sb, &sc] {
        let p = s.public();
        a.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
            .unwrap();
    }
    assert!(a.trust_sync().unwrap().published);
    let me = a.device_public().unwrap();
    let (bp, cp) = (sb.public(), sc.public());
    for (signer, other) in [(&sb, &cp), (&sc, &bp)] {
        let sp = signer.public();
        t.forge(
            &StoragePath::trust(&sp.device_id).unwrap(),
            &forged_list(
                signer,
                &[me.clone(), sp.clone()],
                std::slice::from_ref(other),
                std::slice::from_ref(&me),
            ),
        );
    }
    let r = a.trust_sync().unwrap();
    let mut got = r.revoked.clone();
    got.sort();
    let mut want = vec![bp.device_id.clone(), cp.device_id.clone()];
    want.sort();
    assert_eq!(got, want, "{r:?}");
    assert_eq!(trusted(&a), [id(&a)].into());
}

#[test]
fn d21_revoked_recovery_key_is_not_restored_by_a_stale_list() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    trust(&a, &b);
    trust(&b, &a);
    let rk = a.create_recovery_key().unwrap();
    a.trust_sync().unwrap();
    // B 採用並發布：保管庫裡 B 的清單檔列有這把復原金鑰
    let r = b.trust_sync().unwrap();
    assert_eq!(r.recovery_added, vec![rk.recovery_id.clone()], "{r:?}");
    assert!(r.published);
    assert_eq!(role_of(&b, &rk.recovery_id), Some(DeviceRole::Recovery));

    // A 撤銷復原金鑰。撤銷當下的同步會讀到 B 那份仍列著它的清單：不得加回
    a.device_revoke(&rk.recovery_id).unwrap();
    assert_eq!(role_of(&a, &rk.recovery_id), Some(DeviceRole::Revoked));
    let r = a.trust_sync().unwrap();
    assert!(r.recovery_added.is_empty(), "{r:?}");
    assert_eq!(role_of(&a, &rk.recovery_id), Some(DeviceRole::Revoked));

    // B 同步後也撤銷，而不是繼續把內容加密給它
    let r = b.trust_sync().unwrap();
    assert_eq!(r.revoked, vec![rk.recovery_id.clone()], "{r:?}");
    assert_eq!(role_of(&b, &rk.recovery_id), Some(DeviceRole::Revoked));
    // 再同步一輪也不會回來
    a.trust_sync().unwrap();
    assert_eq!(role_of(&a, &rk.recovery_id), Some(DeviceRole::Revoked));
}

#[test]
fn d21_last_remaining_device_still_publishes_its_revocations() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    trust(&a, &b);
    trust(&b, &a);
    a.trust_sync().unwrap();
    b.trust_sync().unwrap();
    let before = t.remote_commits();
    let h0 = t.remote_head();

    // A 撤銷 B 後只剩自己；保管庫裡 A 先前發布的清單仍須更新，否則其他裝置看不到這次撤銷
    a.device_revoke(&id(&b)).unwrap();
    assert_eq!(trusted(&a), [id(&a)].into());
    assert_eq!(t.remote_commits(), before + 1);
    assert_eq!(t.changed(&h0, &t.remote_head()), vec![trust_file(&id(&a))]);
    // 之後仍照常同步，不因只剩本機而停止
    let r = a.trust_sync().unwrap();
    assert!(r.ran && !r.published, "{r:?}");
}

#[test]
fn d21_refused_push_still_publishes_the_pending_trust_list_and_nothing_else() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());
    let h0 = t.remote_head();

    // A 加入 B（信任清單檔尚未發布），工作區又有未提交變更
    trust(&a, &b);
    std::fs::write(ra.join("README.md"), b"uncommitted").unwrap();
    let o = a.push(&ra, false).unwrap();
    assert!(matches!(o, PushOutcome::RefusedDirty), "{o:?}");
    assert!(a.take_trust_published(), "應回報信任清單檔已發布");
    // Push 被拒，但信任清單檔是獨立的發布：保管庫多一個 commit，只動到 A 的清單檔
    let h1 = t.remote_head();
    assert_eq!(t.remote_commits(), 2);
    assert_eq!(t.changed(&h0, &h1), vec![trust_file(&id(&a))]);

    // 排除後再 Push：信任清單已是最新，只多出專案那一筆
    std::fs::write(ra.join("README.md"), b"proj").unwrap();
    t.commit(&ra, "f.txt", b"x");
    published(a.push(&ra, false).unwrap());
    assert!(!a.take_trust_published());
    assert_eq!(t.remote_commits(), 3);
    let paths = t.changed(&h1, &t.remote_head());
    assert!(
        !paths.is_empty() && paths.iter().all(|p| !p.starts_with("trust/")),
        "{paths:?}"
    );
}

#[test]
fn d21_successful_push_publishes_the_pending_trust_list_as_its_own_commit() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());
    let h0 = t.remote_head();

    trust(&a, &b);
    t.commit(&ra, "f.txt", b"x");
    published(a.push(&ra, false).unwrap());
    assert!(a.take_trust_published());
    // 兩個 commit：先是 A 的信任清單檔，再是專案
    assert_eq!(t.remote_commits(), 3);
    let h2 = t.remote_head();
    let mid = format!("{h2}~1");
    assert_eq!(t.changed(&h0, &mid), vec![trust_file(&id(&a))]);
    let paths = t.changed(&mid, &h2);
    assert!(
        !paths.is_empty() && paths.iter().all(|p| !p.starts_with("trust/")),
        "{paths:?}"
    );
}

/// 以另一把金鑰冒用 `device_id` 的簽署者（裝置 ID 只是隨機識別碼，不綁定金鑰）。
fn impostor(device_id: &str) -> DeviceSecret {
    let fresh = DeviceSecret::generate();
    let text = fresh.to_secret_string();
    let mut lines: Vec<&str> = text.lines().collect();
    lines[1] = device_id;
    DeviceSecret::from_secret_string(&format!("{}\n", lines.join("\n"))).unwrap()
}

/// A 手動信任 `names` 所列的裝置並發布自己的清單；回傳各裝置的公開資訊。
fn a_trusting(t: &T, names: &[&str]) -> (Service, Vec<DevicePublic>) {
    let a = t.device("a");
    let mut out = vec![];
    for n in names {
        t.device(n);
        let p = t.secret(n).public();
        a.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
            .unwrap();
        out.push(p);
    }
    assert!(a.trust_sync().unwrap().published);
    (a, out)
}

#[test]
fn d21_a_list_signed_with_another_key_under_a_trusted_id_revokes_nobody() {
    // r2 審查 F3：預先套用撤銷時只比對裝置 ID，會採信「冒用可信裝置 B 的 ID、以另一把金鑰簽署」的清單，
    // 而撤銷寫入後無法收回
    let t = T::new();
    let (a, peers) = a_trusting(&t, &["b", "c"]);
    let (b, c) = (&peers[0], &peers[1]);
    let me = a.device_public().unwrap();
    let fake_b = impostor(&b.device_id);
    assert_ne!(&fake_b.public(), b);
    t.forge(
        &StoragePath::trust(&b.device_id).unwrap(),
        &forged_list(
            &fake_b,
            &[me.clone(), fake_b.public()],
            std::slice::from_ref(c),
            std::slice::from_ref(&me),
        ),
    );
    let r = a.trust_sync().unwrap();
    assert!(r.revoked.is_empty(), "{r:?}");
    assert_eq!(
        ignored(&r),
        vec![(
            b.device_id.clone(),
            "簽署裝置的公鑰與本機記錄不同".to_string()
        )]
    );
    assert_eq!(role_of(&a, &c.device_id), Some(DeviceRole::Device));
    assert_eq!(role_of(&a, &b.device_id), Some(DeviceRole::Device));
    assert_eq!(
        trusted(&a),
        [id(&a), b.device_id.clone(), c.device_id.clone()].into()
    );
}

#[test]
fn d21_a_list_contradicting_a_known_key_revokes_nobody() {
    // 簽署者是真的 B，但清單裡 C 的公鑰與本機紀錄不同：正式合併整份不採用，預先套用撤銷時也不得採用
    let t = T::new();
    let (a, peers) = a_trusting(&t, &["b", "c", "d"]);
    let (b, c, d) = (&peers[0], &peers[1], &peers[2]);
    let me = a.device_public().unwrap();
    let fake_c = impostor(&c.device_id).public();
    t.forge(
        &StoragePath::trust(&b.device_id).unwrap(),
        &forged_list(
            &t.secret("b"),
            &[me.clone(), b.clone(), fake_c],
            std::slice::from_ref(d),
            std::slice::from_ref(&me),
        ),
    );
    let r = a.trust_sync().unwrap();
    assert!(r.revoked.is_empty(), "{r:?}");
    assert_eq!(
        ignored(&r),
        vec![(
            b.device_id.clone(),
            "清單與本機記錄的同一裝置公鑰不同".to_string()
        )]
    );
    assert_eq!(role_of(&a, &d.device_id), Some(DeviceRole::Device));
    assert_eq!(role_of(&a, &c.device_id), Some(DeviceRole::Device));
}

#[test]
fn d21_a_list_that_revokes_or_omits_this_device_revokes_nobody_else() {
    // 正式合併不採用「把本機列為撤銷」或「沒有包含本機」的清單；預先套用撤銷時也不得採用它們所列的撤銷
    let t = T::new();
    let (a, peers) = a_trusting(&t, &["b", "c", "d"]);
    let (b, c, d) = (&peers[0], &peers[1], &peers[2]);
    let me = a.device_public().unwrap();
    // B 的清單把本機與 D 都列為撤銷
    t.forge(
        &StoragePath::trust(&b.device_id).unwrap(),
        &forged_list(
            &t.secret("b"),
            std::slice::from_ref(b),
            &[me.clone(), d.clone()],
            std::slice::from_ref(&me),
        ),
    );
    // C 的清單沒有包含本機，並撤銷 D
    t.forge(
        &StoragePath::trust(&c.device_id).unwrap(),
        &forged_list(
            &t.secret("c"),
            std::slice::from_ref(c),
            std::slice::from_ref(d),
            std::slice::from_ref(&me),
        ),
    );
    let r = a.trust_sync().unwrap();
    assert!(r.revoked.is_empty(), "{r:?}");
    assert_eq!(role_of(&a, &d.device_id), Some(DeviceRole::Device));
    assert_eq!(r.ignored.len(), 2, "{r:?}");
}

// ───────────── r2 審查 F4／F6：發布前必須取得有效的同步結果 ─────────────

fn err_text<T>(r: Result<T, amagi_app_service::ServiceError>) -> String {
    match r {
        Ok(_) => panic!("應回錯"),
        Err(e) => e.to_string(),
    }
}

/// A 已發布一個專案、信任 B，且有一個尚未發布的新 commit。
fn a_with_unpushed_commit(t: &T) -> (Service, PathBuf) {
    let (a, b) = (t.device("a"), t.device("b"));
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());
    trust(&a, &b);
    assert!(a.trust_sync().unwrap().published);
    t.commit(&ra, "f.txt", b"x");
    (a, ra)
}

#[test]
fn d21_push_does_not_publish_when_the_trust_sync_cannot_reach_the_vault() {
    let t = T::new();
    let (a, ra) = a_with_unpushed_commit(&t);
    let h0 = t.remote_head();
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    // 同步連不上：不可當成「沒事」放行（連線若隨即恢復，就會在沒看過最新撤銷的情況下發布）
    let e = err_text(a.push(&ra, false));
    assert!(e.contains("連不上保管庫，無法確認信任名單"), "{e}");
    assert!(!a.take_trust_published());
    std::fs::rename(&away, &t.remote).unwrap();
    assert_eq!(t.remote_head(), h0);
    published(a.push(&ra, false).unwrap());
}

#[test]
fn d21_push_does_not_publish_when_the_trust_sync_fails() {
    let t = T::new();
    let (a, ra) = a_with_unpushed_commit(&t);
    let h0 = t.remote_head();
    // 讓同步出錯：邀請紀錄檔損毀（Push 本身用不到這個檔，若不把關就會照常發布）
    let broken = t.home("a").join("keys").join("invites.dpapi");
    std::fs::write(&broken, b"not a protected blob").unwrap();
    let e = err_text(a.push(&ra, false));
    assert!(e.contains("無法確認信任名單是否為最新"), "{e}");
    assert!(!e.contains("未做任何變更"), "{e}");
    assert_eq!(t.remote_head(), h0, "同步出錯時不得發布專案內容");
    assert!(
        a.trust_sync_last_error().unwrap().is_some(),
        "錯誤原因要留給診斷"
    );
    // 批次與重新加密走同一道把關
    assert!(a
        .batch_run(amagi_app_service::BatchKind::Push, &[], false, &mut |_| {})
        .is_err());
    assert!(a.rotate(&[], false, &mut |_| {}).is_err());
    assert_eq!(t.remote_head(), h0);
    std::fs::remove_file(&broken).unwrap();
    published(a.push(&ra, false).unwrap());
    assert!(a.trust_sync_last_error().unwrap().is_none());
}

#[test]
fn d21_push_resyncs_when_the_vault_moves_and_stops_if_it_keeps_moving() {
    let t = T::new();
    let (a, ra) = a_with_unpushed_commit(&t);
    // 再加一台 C：A 有一份待發布的信任清單檔
    let c = t.device("c");
    trust(&a, &c);
    let h0 = t.remote_head();
    // 信任清單檔的發布一再被拒（保管庫同時有其他更新）：那些更新可能帶著撤銷，未確認前不發布
    let lock = t.remote.join("refs").join("heads").join("main.lock");
    std::fs::write(&lock, b"").unwrap();
    let e = err_text(a.push(&ra, false));
    assert!(e.contains("保管庫持續有其他更新"), "{e}");
    assert!(!a.take_trust_published());
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(t.remote_head(), h0);
    // 排除後：先發布信任清單檔，再發布專案
    published(a.push(&ra, false).unwrap());
    assert!(a.take_trust_published());
    assert_eq!(t.remote_commits(), 4);
}

#[test]
fn d21_batch_and_rotate_results_say_when_the_trust_list_was_published() {
    let t = T::new();
    let (a, ra) = a_with_unpushed_commit(&t);
    let c = t.device("c");
    trust(&a, &c);
    // 批次 Push：開始前另外發布了信任清單檔，結果要帶出來
    let r = a
        .batch_run(
            amagi_app_service::BatchKind::Push,
            std::slice::from_ref(&ra),
            false,
            &mut |_| {},
        )
        .unwrap();
    assert!(r.trust_published && r.all_ok, "{r:?}");
    let json = serde_json::to_value(amagi_app_service::dto::BatchResultDto::from(r)).unwrap();
    assert_eq!(json["trust_published"], serde_json::Value::Bool(true));
    // 沒有待發布的信任清單時不帶這個欄位
    t.commit(&ra, "g.txt", b"y");
    let r = a
        .batch_run(
            amagi_app_service::BatchKind::Push,
            std::slice::from_ref(&ra),
            false,
            &mut |_| {},
        )
        .unwrap();
    assert!(!r.trust_published);
    let json = serde_json::to_value(amagi_app_service::dto::BatchResultDto::from(r)).unwrap();
    assert!(json.get("trust_published").is_none(), "{json}");
    // 重新加密亦同
    let d = t.device("d");
    trust(&a, &d);
    let r = a
        .rotate(std::slice::from_ref(&ra), false, &mut |_| {})
        .unwrap();
    assert!(r.trust_published, "{r:?}");
    // 讀取類的批次不發布信任清單檔
    let e = t.device("e");
    trust(&a, &e);
    let r = a
        .batch_run(
            amagi_app_service::BatchKind::Pull,
            std::slice::from_ref(&ra),
            false,
            &mut |_| {},
        )
        .unwrap();
    assert!(!r.trust_published);
}
