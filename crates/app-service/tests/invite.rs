//! D21：邀請碼加入新裝置（邀請、加入、取消、逾期作廢）。多台「裝置」各有獨立資料目錄，
//! 保管庫為本機 bare repo；全部為合成資料，不連網。

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use amagi_app_service::{
    BatchStatus, DeviceRole, InviteCreated, Service, ServiceError, StatusView, TrustEventKind,
    CLAIM_SETTLE_SECS, INVITE_TTL_SECS,
};
use amagi_crypto::{seal_invite, InviteCode};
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

    /// 保管庫目前的 head 是否有此路徑。
    fn vault_has(&self, path: &str) -> bool {
        self.git()
            .run(
                &self.remote,
                &["cat-file", "-e", &format!("refs/heads/main:{path}")],
            )
            .unwrap()
            .success()
    }

    /// 保管庫目前 head 下某檔案的內容。
    fn vault_read(&self, path: &str) -> Vec<u8> {
        self.git()
            .run(
                &self.remote,
                &["cat-file", "blob", &format!("refs/heads/main:{path}")],
            )
            .unwrap()
            .stdout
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

fn trust(me: &Service, peer: &Service) {
    let p = peer.device_public().unwrap();
    me.device_add(&serde_json::to_vec(&p).unwrap(), &p.fingerprint())
        .unwrap();
}

fn id(s: &Service) -> String {
    s.device_public().unwrap().device_id
}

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

fn published(o: PushOutcome) {
    assert!(matches!(o, PushOutcome::Published { .. }), "{o:?}");
}

fn invite(s: &Service) -> InviteCreated {
    s.invite(false, &mut |_| {}).unwrap()
}

fn err_text<T>(r: Result<T, ServiceError>) -> String {
    match r {
        Ok(_) => panic!("應該失敗"),
        Err(e) => e.to_string(),
    }
}

fn invite_path(invite_id: &str) -> String {
    format!("invites/{invite_id}.age")
}

fn trust_path(device_id: &str) -> String {
    format!("trust/{device_id}.age")
}

/// 資料目錄是否仍是「從未初始化」：沒有設定檔、沒有金鑰、沒有殘留的保管庫鏡像。
fn untouched(t: &T, dev: &str) -> bool {
    let home = t.home(dev);
    let mirrors = home.join("mirrors");
    let no_mirror = !mirrors.exists() || std::fs::read_dir(&mirrors).unwrap().next().is_none();
    !home.join("config.json").exists()
        && !home.join("keys").join("device.dpapi").exists()
        && no_mirror
}

#[test]
fn d21_invite_then_join_end_to_end_both_directions() {
    let t = T::new();
    let a = t.device("a");
    let ra = t.repo("proj");
    let pid = a.project_add(&ra, "main", None).unwrap().project_id;
    published(a.push(&ra, false).unwrap());
    assert_eq!(t.remote_commits(), 1);

    // A 建立邀請：輪替專案、發布邀請包與自己的信任清單檔
    let mut events = 0;
    let inv = a.invite(false, &mut |_| events += 1).unwrap();
    assert_eq!(events, 2, "輪替一個專案應有開始與結束兩個事件");
    assert_eq!(inv.code.len(), 29);
    assert_eq!(inv.code.matches('-').count(), 4);
    assert_eq!(inv.storage_url, t.url());
    assert!(inv.rotation.all_ok);
    assert_eq!(inv.rotation.items.len(), 1);
    assert_eq!(inv.rotation.items[0].status, BatchStatus::Succeeded);
    assert_eq!(t.remote_commits(), 3, "輪替 1 個 commit＋邀請 1 個 commit");
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
    assert!(t.vault_has(&trust_path(&id(&a))));
    // 邀請包是 age 密文，且不含邀請碼、裝置 ID 或金鑰字樣
    let blob = t.vault_read(&invite_path(&inv.invite_id));
    let text = String::from_utf8_lossy(&blob);
    assert!(text.starts_with("age-encryption.org/v1"));
    for needle in [
        inv.code.as_str(),
        inv.device_id.as_str(),
        "AMAGI-DEVICE-SECRET",
        "AGE-SECRET-KEY",
    ] {
        assert!(!text.contains(needle), "邀請包含明文 {needle}");
    }
    // 邀請端：新裝置已在可信清單；邀請紀錄為已發布
    assert_eq!(trusted(&a), [id(&a), inv.device_id.clone()].into());
    let listed = a.invites().unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].published);
    assert_eq!(listed[0].device_id, inv.device_id);
    assert_eq!(listed[0].fingerprint, inv.fingerprint);
    assert_eq!(listed[0].expires_at, inv.expires_at);
    assert_eq!(inv.expires_at - listed[0].created_at, INVITE_TTL_SECS);

    // C：全新資料目錄，只輸入保管庫位址與邀請碼（小寫、帶空白也可以）
    let c = t.svc("c");
    assert!(!c.is_initialized());
    let typed = format!("  {}  ", inv.code.to_lowercase().replace('-', " "));
    let j = c.join(&t.url(), &typed, None).unwrap();
    assert!(c.is_initialized());
    assert_eq!(j.device_id, inv.device_id);
    assert_eq!(j.fingerprint, inv.fingerprint);
    assert_eq!(j.inviter_device_id, id(&a));
    assert_eq!(
        j.inviter_fingerprint,
        a.device_public().unwrap().fingerprint()
    );
    assert_eq!((j.devices, j.anchors_written), (2, 1));
    assert_eq!(id(&c), inv.device_id);
    assert_eq!(trusted(&c), trusted(&a));
    // 邀請包用完即刪；C 發布了自己的信任清單檔
    assert!(!t.vault_has(&invite_path(&inv.invite_id)));
    assert!(t.vault_has(&trust_path(&inv.device_id)));

    // C 取回 A 的專案（經邀請包內的信任錨點，不是盲目信任第一次看到的版本）
    let rc = t.root.join("proj-c");
    c.restore(&pid, &rc, "main").unwrap();
    assert_eq!(t.head(&rc), t.head(&ra));
    assert_eq!(c.trust_origin(&rc).unwrap(), Some(true));

    // 反方向：C 提交並發布，A 取回
    let tip = t.commit(&rc, "c.txt", b"from c");
    published(c.push(&rc, false).unwrap());
    assert!(matches!(
        a.pull(&ra).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(t.head(&ra), tip);
    // A 得知邀請已被使用：紀錄移除並留下通知
    assert!(a.invites().unwrap().is_empty());
    let kinds: Vec<_> = a.trust_notices().unwrap().iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![TrustEventKind::InviteUsed]);
    // 再來回一次
    let tip = t.commit(&ra, "a.txt", b"from a");
    published(a.push(&ra, false).unwrap());
    assert!(matches!(
        c.pull(&rc).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(t.head(&rc), tip);
}

#[test]
fn d21_third_device_is_known_to_everyone_without_manual_pairing() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    trust(&a, &b);
    trust(&b, &a);
    // A 邀請 C；B 完全不參與
    let inv = invite(&a);
    let c = t.svc("c");
    let j = c.join(&t.url(), &inv.code, None).unwrap();
    assert_eq!(j.devices, 3, "邀請包內的信任清單已含 B");
    let all: BTreeSet<String> = [id(&a), id(&b), id(&c)].into();
    assert_eq!(trusted(&c), all);
    assert_eq!(trusted(&b), [id(&a), id(&b)].into());

    // B 之後才建立並發布專案：Push 前的同步讓 B 得知 C，內容直接加密給三台
    let rb = t.repo("b-proj");
    let pid = b.project_add(&rb, "main", None).unwrap().project_id;
    published(b.push(&rb, false).unwrap());
    assert_eq!(trusted(&b), all);
    let n = b.trust_notices().unwrap();
    assert_eq!(n.len(), 1);
    assert_eq!(
        (
            n[0].kind,
            n[0].device_id.as_str(),
            n[0].source_device_id.as_deref()
        ),
        (
            TrustEventKind::DeviceAdded,
            id(&c).as_str(),
            Some(id(&a).as_str())
        )
    );
    // C 取回 B 的專案、提交、發布；B 取回 C 的版本。B 與 C 從未手動配對
    let rc = t.root.join("b-proj-c");
    c.restore(&pid, &rc, "main").unwrap();
    assert_eq!(t.head(&rc), t.head(&rb));
    let tip = t.commit(&rc, "c.txt", b"from c");
    published(c.push(&rc, false).unwrap());
    assert!(matches!(
        b.pull(&rb).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(t.head(&rb), tip);
}

#[test]
fn d21_join_failures_leave_the_data_dir_uninitialized() {
    let t = T::new();
    let a = t.device("a");
    let inv = invite(&a);
    let c = t.svc("c");

    // 邀請碼打錯（格式不對、檢查字元不符）
    for bad in ["", "ABCDE", &inv.code[..28]] {
        let e = err_text(c.join(&t.url(), bad, None));
        assert!(e.contains("邀請碼格式錯誤"), "{e}");
    }
    assert!(!t.home("c").exists(), "格式錯誤時不應建立資料目錄");
    // 保管庫位址含帳密
    let e = err_text(c.join("https://user:pw@example.invalid/v.git", &inv.code, None));
    assert!(!e.contains("pw"), "{e}");
    assert!(!t.home("c").exists());
    // 格式正確但不存在的邀請碼
    let other = InviteCode::generate().display();
    let e = err_text(c.join(&t.url(), &other, None));
    assert!(e.contains("找不到這組邀請碼"), "{e}");
    assert!(untouched(&t, "c"));
    // 保管庫位址不對（另一個空的保管庫）
    let elsewhere = t.root.join("other.git");
    t.g(
        &t.root,
        &[
            "init",
            "--bare",
            "-q",
            "-b",
            "main",
            elsewhere.to_str().unwrap(),
        ],
    );
    let e = err_text(c.join(
        &elsewhere.to_str().unwrap().replace('\\', "/"),
        &inv.code,
        None,
    ));
    assert!(e.contains("找不到這組邀請碼"), "{e}");
    assert!(untouched(&t, "c"));
    assert!(!c.is_initialized());
    // 失敗的嘗試沒有動到保管庫；邀請仍然可用
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
    let j = c.join(&t.url(), &inv.code, None).unwrap();
    assert_eq!(j.device_id, inv.device_id);
}

#[test]
fn d21_invite_code_is_single_use_and_only_for_fresh_directories() {
    let t = T::new();
    let a = t.device("a");
    let inv = invite(&a);
    let c = t.svc("c");
    c.join(&t.url(), &inv.code, None).unwrap();
    let c_public = c.device_public().unwrap();

    // 同一組邀請碼不能再給另一台用
    let d = t.svc("d");
    let e = err_text(d.join(&t.url(), &inv.code, None));
    assert!(e.contains("找不到這組邀請碼"), "{e}");
    assert!(untouched(&t, "d"));
    // 已加入的 C 再輸入一次：資料目錄已初始化，直接拒絕，C 本身不受影響
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("已初始化"), "{e}");
    assert_eq!(c.device_public().unwrap(), c_public);
    // 已加入的資料目錄不能再初始化
    assert!(c.init(None).is_err());

    // 已自行初始化的資料目錄不能套用邀請：既有金鑰不被覆蓋，邀請也不會被消耗
    let inv2 = invite(&a);
    let x = t.svc("x");
    x.init(None).unwrap();
    let x_public = x.device_public().unwrap();
    let e = err_text(x.join(&t.url(), &inv2.code, None));
    assert!(e.contains("已初始化"), "{e}");
    assert_eq!(x.device_public().unwrap(), x_public);
    assert!(x.storage_info().is_err(), "不應替它設定保管庫");
    assert!(t.vault_has(&invite_path(&inv2.invite_id)));
    let e2 = t.svc("e");
    assert_eq!(
        e2.join(&t.url(), &inv2.code, None).unwrap().device_id,
        inv2.device_id
    );
    // A 同步後：兩筆邀請都已使用，三台互相信任
    a.trust_sync().unwrap();
    assert!(a.invites().unwrap().is_empty());
    assert_eq!(trusted(&a), [id(&a), id(&c), id(&e2)].into());
}

#[test]
fn d21_invite_resumes_with_the_same_key_after_a_failed_publish() {
    let t = T::new();
    let a = t.device("a");
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());

    // 保管庫連不上：邀請失敗，但已產生的金鑰留在本機待續
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    assert!(a.invite(false, &mut |_| {}).is_err());
    let pending = a.invites().unwrap();
    assert_eq!(pending.len(), 1);
    assert!(!pending[0].published);
    assert_eq!(trusted(&a).len(), 2);
    // 再失敗一次也不會多產生一把金鑰
    assert!(a.invite(false, &mut |_| {}).is_err());
    assert_eq!(a.invites().unwrap(), pending);
    assert_eq!(trusted(&a).len(), 2);

    // 恢復連線後再邀請：沿用同一把金鑰與同一個邀請檔，專案也完成輪替
    std::fs::rename(&away, &t.remote).unwrap();
    let inv = invite(&a);
    assert_eq!(inv.device_id, pending[0].device_id);
    assert_eq!(inv.invite_id, pending[0].invite_id);
    assert_eq!(inv.expires_at, pending[0].expires_at);
    assert!(inv.rotation.all_ok);
    assert_eq!(inv.rotation.items[0].status, BatchStatus::Succeeded);
    assert_eq!(trusted(&a).len(), 2);
    let listed = a.invites().unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].published);
    let c = t.svc("c");
    assert_eq!(
        c.join(&t.url(), &inv.code, None).unwrap().device_id,
        inv.device_id
    );
}

#[test]
fn d21_invite_cancel_revokes_the_device_and_removes_the_invite() {
    let t = T::new();
    let a = t.device("a");
    let inv = invite(&a);
    assert!(t.vault_has(&invite_path(&inv.invite_id)));

    let r = a.invite_cancel(&inv.invite_id).unwrap();
    assert_eq!(r.device_id, inv.device_id);
    assert_eq!(r.pending, None);
    assert!(!t.vault_has(&invite_path(&inv.invite_id)));
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Revoked));
    assert!(a.invites().unwrap().is_empty());
    let kinds: Vec<_> = a.trust_notices().unwrap().iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![TrustEventKind::InviteCancelled]);
    // 取消後邀請碼無法使用
    let c = t.svc("c");
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("找不到這組邀請碼"), "{e}");
    assert!(untouched(&t, "c"));
    assert!(err_text(a.invite_cancel(&inv.invite_id)).contains("找不到這筆邀請"));

    // 離線時取消（以裝置 ID 指定）：只登記，不撤銷——無法確認新電腦是否已經加入（r2 審查 F1）。
    // 連上後的同步先刪除邀請包，成功了才撤銷
    let inv2 = invite(&a);
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    let r = a.invite_cancel(&inv2.device_id).unwrap();
    assert_eq!(r.pending.as_deref(), Some("連不上保管庫"));
    assert_eq!(role_of(&a, &inv2.device_id), Some(DeviceRole::Device));
    let listed = a.invites().unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].cancel_requested);
    std::fs::rename(&away, &t.remote).unwrap();
    assert!(t.vault_has(&invite_path(&inv2.invite_id)));
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_cancelled, vec![inv2.device_id.clone()]);
    assert!(r.published, "撤銷後的信任清單檔要在同一次同步發布：{r:?}");
    assert!(!t.vault_has(&invite_path(&inv2.invite_id)));
    assert_eq!(role_of(&a, &inv2.device_id), Some(DeviceRole::Revoked));
    assert!(a.invites().unwrap().is_empty());
    // 取消完成後，那組邀請碼無法使用
    let d = t.svc("d");
    let e = err_text(d.join(&t.url(), &inv2.code, None));
    assert!(e.contains("找不到這組邀請碼"), "{e}");
}

#[test]
fn d21_expired_invite_cannot_be_used_and_is_voided_on_sync() {
    let t = T::new();
    let a = t.device("a");
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());

    // 測試夾具：直接在 A 的金鑰庫建立一筆「早已過期」的邀請，並把對應的邀請包放進保管庫
    let ks = KeyStore::new(&t.home("a").join("keys"));
    let p = ks.invite_begin(1, 2).unwrap();
    let bundle = a.trust_export().unwrap().bytes;
    let cipher = seal_invite(&p.code, &p.device, &bundle, 1, 2).unwrap();
    t.forge(&StoragePath::invite(&p.record.invite_id).unwrap(), &cipher);
    ks.invite_confirm(&p.record.invite_id).unwrap();
    let dev = p.record.device.device_id.clone();
    assert_eq!(role_of(&a, &dev), Some(DeviceRole::Device));

    // 新電腦拿過期的邀請碼：拒絕，資料目錄不留痕跡
    let c = t.svc("c");
    let e = err_text(c.join(&t.url(), &p.code.display(), None));
    assert!(e.contains("邀請已過期"), "{e}");
    assert!(untouched(&t, "c"));

    // A 同步：自動作廢——撤銷該裝置、刪除邀請包、移除紀錄並留下通知
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_expired, vec![dev.clone()]);
    assert!(r.trust_changed());
    assert_eq!(role_of(&a, &dev), Some(DeviceRole::Revoked));
    assert!(!t.vault_has(&invite_path(&p.record.invite_id)));
    assert!(a.invites().unwrap().is_empty());
    let kinds: Vec<_> = a.trust_notices().unwrap().iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![TrustEventKind::InviteExpired]);

    // 從未發布成功就過期的邀請：同樣作廢（沒有邀請包可刪）
    let p2 = ks.invite_begin(1, 2).unwrap();
    let dev2 = p2.record.device.device_id.clone();
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_expired, vec![dev2.clone()]);
    assert_eq!(role_of(&a, &dev2), Some(DeviceRole::Revoked));
    assert!(a.invites().unwrap().is_empty());
}

// ───────────── 專案名稱與可取回專案清單 ─────────────

#[test]
fn d21_available_projects_lists_names_and_what_is_not_yet_readable() {
    let t = T::new();
    let (a, b) = (t.device("a"), t.device("b"));
    trust(&a, &b);
    trust(&b, &a);
    let (ra1, ra2) = (t.repo("alpha"), t.repo("beta"));
    let p1 = a.project_add(&ra1, "main", None).unwrap().project_id;
    let p2 = a.project_add(&ra2, "main", None).unwrap().project_id;
    published(a.push(&ra1, false).unwrap());
    published(a.push(&ra2, false).unwrap());
    // B 自己的專案：A 沒有登記，A 邀請時無法替它輪替
    let rb = t.repo("gamma");
    let p3 = b.project_add(&rb, "main", None).unwrap().project_id;
    published(b.push(&rb, false).unwrap());

    let inv = invite(&a);
    let c = t.svc("c");
    c.join(&t.url(), &inv.code, None).unwrap();

    // C 不必知道任何專案 ID：A 的兩個專案可取回且有名稱；B 的專案尚未加密給 C
    let list = c.available_projects().unwrap();
    let seen: Vec<(Option<&str>, &str, u64)> = list
        .projects
        .iter()
        .map(|p| (p.name.as_deref(), p.project_id.as_str(), p.generation))
        .collect();
    assert_eq!(
        seen,
        vec![
            (Some("alpha"), p1.as_str(), 2),
            (Some("beta"), p2.as_str(), 2)
        ]
    );
    assert_eq!((list.not_for_this_device, list.unverified), (1, 0));
    for p in &list.projects {
        assert_eq!(p.branches, vec!["main".to_string()]);
        assert!(p.tags.is_empty());
        assert_eq!(p.signer_device_id, id(&a));
        assert_eq!(p.registered_at, None);
        assert!(p.published_at > 0);
    }
    // 列清單不發布、不登記任何專案
    assert!(c.projects().unwrap().is_empty());

    // B 輪替之後（B 已自動得知 C），第三個專案也出現
    let r = b.rotate(&[], false, &mut |_| {}).unwrap();
    assert!(r.all_ok);
    let list = c.available_projects().unwrap();
    assert_eq!(list.not_for_this_device, 0);
    let names: Vec<_> = list.projects.iter().map(|p| p.name.as_deref()).collect();
    assert_eq!(names, vec![Some("alpha"), Some("beta"), Some("gamma")]);
    let gamma = &list.projects[2];
    assert_eq!(
        (gamma.project_id.as_str(), gamma.generation),
        (p3.as_str(), 2)
    );
    assert_eq!(gamma.signer_device_id, id(&b));

    // C 取回 alpha 到不同名稱的資料夾並發布：清單顯示已登記的位置，名稱維持原本的 alpha
    let rc = t.root.join("alpha-on-c");
    c.restore(&p1, &rc, "main").unwrap();
    t.commit(&rc, "c.txt", b"from c");
    published(c.push(&rc, false).unwrap());
    let list = c.available_projects().unwrap();
    let alpha = &list.projects[0];
    assert_eq!(alpha.name.as_deref(), Some("alpha"));
    assert_eq!(alpha.generation, 3);
    assert_eq!(alpha.signer_device_id, id(&c));
    assert_eq!(
        alpha.registered_at.as_deref(),
        Some(amagi_app_service::normalize(&rc).unwrap().as_path())
    );
    assert_eq!(list.projects[1].registered_at, None);

    // 被撤銷的裝置簽署的最新版本不列為可取回
    a.device_revoke(&id(&c)).unwrap();
    let list = a.available_projects().unwrap();
    assert_eq!(list.unverified, 1);
    assert!(!list.projects.iter().any(|p| p.project_id == p1));
}

#[test]
fn d21_available_projects_on_an_empty_vault_is_empty() {
    let t = T::new();
    let a = t.device("a");
    assert_eq!(
        a.available_projects().unwrap(),
        amagi_app_service::AvailableProjects::default()
    );
    let lone = t.svc("z");
    lone.init(None).unwrap();
    assert!(err_text(lone.available_projects()).contains("尚未設定保管庫"));
}

#[test]
fn d21_invite_whose_trust_list_omits_the_new_device_is_refused() {
    let t = T::new();
    let a = t.device("a");
    let ra = t.repo("proj");
    a.project_add(&ra, "main", None).unwrap();
    published(a.push(&ra, false).unwrap());
    // 測試夾具：先匯出信任清單（尚未列入新裝置），再產生新裝置金鑰，用舊清單封成邀請包
    let stale_bundle = a.trust_export().unwrap().bytes;
    let ks = KeyStore::new(&t.home("a").join("keys"));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let p = ks.invite_begin(now, now + 600).unwrap();
    let cipher = seal_invite(&p.code, &p.device, &stale_bundle, now, now + 600).unwrap();
    t.forge(&StoragePath::invite(&p.record.invite_id).unwrap(), &cipher);

    let c = t.svc("c");
    let e = err_text(c.join(&t.url(), &p.code.display(), None));
    assert!(e.contains("信任清單未列入這台新裝置"), "{e}");
    assert!(untouched(&t, "c"));
    assert!(!c.is_initialized());
}

// ───────────── r1 審查 R1／R2：先領取、後啟用 ─────────────

impl T {
    /// 讓保管庫暫時拒絕寫入（讀取不受影響）：鎖住分支 ref。回傳鎖檔路徑，刪除即恢復。
    fn block_writes(&self) -> PathBuf {
        let lock = self.remote.join("refs").join("heads").join("main.lock");
        std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
        std::fs::write(&lock, b"").unwrap();
        lock
    }

    /// 在遠端以目前 head 為 parent 造 commit，刪除 `path`（模擬檔案被外部刪除）。
    fn vault_remove(&self, path: &StoragePath) {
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
        // 裸庫沒有工作區：以 index-info（mode 0）移除該路徑
        let line = format!(
            "0 {}	{}
",
            "0".repeat(40),
            path.as_str()
        );
        git.run_ok_with(
            &self.remote,
            &["update-index", "--index-info"],
            &RunOpts {
                env: &env,
                stdin: Some(line.as_bytes()),
            },
        )
        .unwrap();
        let tree = git
            .run_ok_with(&self.remote, &["write-tree"], &opts)
            .unwrap();
        let c = self.g_id(
            &self.remote,
            &["commit-tree", &tree, "-p", &parent, "-m", "removed"],
        );
        self.g(&self.remote, &["update-ref", "refs/heads/main", &c]);
        let _ = std::fs::remove_file(idx);
    }

    /// 已發布一個專案的裝置 A。
    fn device_with_project(&self) -> (Service, String) {
        let a = self.device("a");
        let ra = self.repo("proj");
        let pid = a.project_add(&ra, "main", None).unwrap().project_id;
        published(a.push(&ra, false).unwrap());
        (a, pid)
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dst);
        } else {
            std::fs::copy(e.path(), &dst).unwrap();
        }
    }
}

#[test]
fn d21_join_that_cannot_claim_stays_uninitialized_and_resumes() {
    let t = T::new();
    let (a, pid) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let keys = t.home("c").join("keys");

    // 保管庫讀得到、寫不進去：邀請包驗證通過，但無法領取
    let lock = t.block_writes();
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("尚未完成加入"), "{e}");
    // 這台電腦還不算加入：沒有設定檔、沒有裝置金鑰，只留下受保護的加入紀錄
    assert!(!c.is_initialized());
    assert!(!keys.join("device.dpapi").exists());
    assert!(keys.join("join.dpapi").exists());
    assert!(c.device_public().is_err());
    // 保管庫沒有被動到：邀請包還在，也沒有這台裝置的信任清單檔
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
    assert!(!t.vault_has(&trust_path(&inv.device_id)));
    // 邀請端同步：邀請仍然有效，不會把它當成已使用
    let r = a.trust_sync().unwrap();
    assert!(r.invites_used.is_empty(), "{r:?}");
    assert_eq!(a.invites().unwrap().len(), 1);
    // 再試一次仍失敗，狀態不變
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    assert!(!c.is_initialized() && !keys.join("device.dpapi").exists());

    // 排除原因後，以同一組邀請碼接續
    std::fs::remove_file(&lock).unwrap();
    let j = c.join(&t.url(), &inv.code, None).unwrap();
    assert_eq!(j.device_id, inv.device_id);
    assert!(c.is_initialized());
    assert!(!keys.join("join.dpapi").exists());
    assert!(!t.vault_has(&invite_path(&inv.invite_id)));
    assert!(t.vault_has(&trust_path(&inv.device_id)));
    assert_eq!(trusted(&c), [id(&a), id(&c)].into());
    // 金鑰確實可用：取回 A 的專案
    let rc = t.root.join("proj-c");
    c.restore(&pid, &rc, "main").unwrap();
    assert!(rc.join("README.md").exists());
}

#[test]
fn d21_join_interrupted_after_claim_resumes_without_the_invite() {
    let t = T::new();
    let (a, pid) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let home = t.home("c");

    // 讓設定檔寫不進去：領取已完成，啟用在最後一步失敗
    std::fs::create_dir_all(home.join("config.json.tmp")).unwrap();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    assert!(!c.is_initialized());
    // 保管庫已記錄領取：邀請包已刪、這台裝置的信任清單檔已發布
    assert!(!t.vault_has(&invite_path(&inv.invite_id)));
    assert!(t.vault_has(&trust_path(&inv.device_id)));
    // 邀請端據此判定為已使用，不會日後當成逾期而撤銷它
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_used, vec![inv.device_id.clone()]);
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Device));
    assert!(a.invites().unwrap().is_empty());
    // 已領取的加入不能丟：不可改走「第一台電腦」，也不可換另一組邀請
    assert!(c.init(None).is_err());
    let other = invite(&a);
    let e = err_text(c.join(&t.url(), &other.code, None));
    assert!(e.contains("已領取、尚未完成"), "{e}");
    assert!(
        t.vault_has(&invite_path(&other.invite_id)),
        "另一組邀請不應被消耗"
    );

    // 排除原因後以同一組邀請碼接續：邀請包已不在保管庫，仍能完成
    std::fs::remove_dir_all(home.join("config.json.tmp")).unwrap();
    let j = c.join(&t.url(), &inv.code, None).unwrap();
    assert_eq!(j.device_id, inv.device_id);
    assert!(c.is_initialized());
    assert!(!home.join("keys").join("join.dpapi").exists());
    assert!(trusted(&c).contains(&id(&a)));
    let rc = t.root.join("proj-c");
    c.restore(&pid, &rc, "main").unwrap();
    assert!(rc.join("README.md").exists());
}

#[test]
fn d21_two_computers_with_the_same_code_only_one_joins() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    // C 先讀到邀請包，但還沒能領取
    let c = t.svc("c");
    let lock = t.block_writes();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    std::fs::remove_file(&lock).unwrap();
    // D 用同一組邀請碼完成加入
    let d = t.svc("d");
    assert_eq!(
        d.join(&t.url(), &inv.code, None).unwrap().device_id,
        inv.device_id
    );
    // C 接續時發現已被領取：這次加入作廢，資料目錄恢復成全新的樣子
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("已被另一台電腦使用"), "{e}");
    assert!(untouched(&t, "c"));
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("找不到這組邀請碼"), "{e}");
    assert!(untouched(&t, "c"));
    // D 不受影響
    assert_eq!(trusted(&d), [id(&a), id(&d)].into());
    a.trust_sync().unwrap();
    assert_eq!(trusted(&a), [id(&a), id(&d)].into());
}

#[test]
fn d21_cancel_after_the_invite_was_used_is_refused() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    c.join(&t.url(), &inv.code, None).unwrap();
    // A 還沒同步，清單上仍列著這筆邀請；這時按取消不得撤銷已加入的電腦
    assert_eq!(a.invites().unwrap().len(), 1);
    let e = err_text(a.invite_cancel(&inv.invite_id));
    assert!(e.contains("已被新電腦使用"), "{e}");
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Device));
    assert!(a.invites().unwrap().is_empty());
    assert_eq!(trusted(&c), [id(&a), id(&c)].into());
}

#[test]
fn d21_expiry_spares_a_claimed_invite_and_a_missing_package_voids_it() {
    let t = T::new();
    let (a, _) = t.device_with_project();

    // 測試夾具：新電腦在到期前加入、邀請端到期後才同步。為免等待，邀請端的紀錄記為早已到期，
    // 邀請包本身則仍在有效期內（實際上兩者相同，差別只在各自檢查的時間點）
    let ks = KeyStore::new(&t.home("a").join("keys"));
    let now = unix_now();
    let p = ks.invite_begin(1, 2).unwrap();
    let bundle = a.trust_export().unwrap().bytes;
    let cipher = seal_invite(&p.code, &p.device, &bundle, now, now + INVITE_TTL_SECS).unwrap();
    t.forge(&StoragePath::invite(&p.record.invite_id).unwrap(), &cipher);
    ks.invite_confirm(&p.record.invite_id).unwrap();
    let dev = p.record.device.device_id.clone();
    let c = t.svc("c");
    c.join(&t.url(), &p.code.display(), None).unwrap();
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_used, vec![dev.clone()], "{r:?}");
    assert!(r.invites_expired.is_empty());
    assert_eq!(role_of(&a, &dev), Some(DeviceRole::Device));

    // 邀請包被刪除卻沒有領取證據：無法分辨是誰刪的，一律作廢並撤銷替它產生的裝置
    let inv = invite(&a);
    t.vault_remove(&StoragePath::invite(&inv.invite_id).unwrap());
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_cancelled, vec![inv.device_id.clone()], "{r:?}");
    assert!(r.invites_used.is_empty());
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Revoked));
    assert!(a.invites().unwrap().is_empty());
}

#[test]
fn d21_join_refuses_an_invite_made_for_another_vault() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    // 把整個保管庫複製到另一個位址：邀請包一樣解得開，但它是為原位址簽署的
    let copy = t.root.join("vault-copy.git");
    copy_dir(&t.remote, &copy);
    let url = copy.to_str().unwrap().replace('\\', "/");
    let c = t.svc("c");
    let e = err_text(c.join(&url, &inv.code, None));
    assert!(e.contains("另一個保管庫位址"), "{e}");
    assert!(untouched(&t, "c"));
    // 原位址的邀請不受影響
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
    assert_eq!(
        c.join(&t.url(), &inv.code, None).unwrap().device_id,
        inv.device_id
    );
}

#[test]
fn d21_first_computer_setup_discards_an_unclaimed_join() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let lock = t.block_writes();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    std::fs::remove_file(&lock).unwrap();
    // 送出的領取以當時的保管庫版本為前提。保管庫還停在那個版本、送出未滿等待上限時，那次發布可能還在路上：
    // 改走「第一台電腦」也不可丟（r3 審查 G1）
    let rec = keys_of(&t, "c").join_pending().unwrap().unwrap();
    assert_eq!(rec.attempt_head.as_deref(), Some(t.remote_head().as_str()));
    let e = err_text(c.init(None));
    assert!(e.contains("尚未確定"), "{e}");
    assert!(keys_of(&t, "c").join_pending().unwrap().is_some());
    assert!(!c.is_initialized());
    // 過了等待上限：那次發布不會再生效，加入紀錄作廢，產生的是另一把金鑰
    age_claim_attempt(&t, "c");
    let info = c.init(None).unwrap();
    assert_ne!(info.device_id, inv.device_id);
    assert!(!t.home("c").join("keys").join("join.dpapi").exists());
    // 邀請沒有被消耗
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
}

// ───────────── r2 審查 F1／F2 ─────────────

fn keys_of(t: &T, dev: &str) -> KeyStore {
    KeyStore::new(&t.home(dev).join("keys"))
}

/// 測試夾具：把加入紀錄改成「曾送出領取、結果未確認」（保管庫其實已接受，但本機還沒記下）。
fn forget_claim_result(t: &T, dev: &str) {
    let ks = keys_of(t, dev);
    let mut rec = ks.join_pending().unwrap().expect("應有加入紀錄");
    assert!(rec.attempted, "送出領取前就該記下 attempted");
    rec.claimed = false;
    ks.join_save(&rec).unwrap();
}

#[test]
fn d21_offline_cancel_does_not_revoke_a_computer_that_already_joined() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    c.join(&t.url(), &inv.code, None).unwrap();
    // A 還沒同步到「已被使用」，此時離線按下取消：只登記，不撤銷
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    let r = a.invite_cancel(&inv.invite_id).unwrap();
    assert_eq!(r.pending.as_deref(), Some("連不上保管庫"));
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Device));
    std::fs::rename(&away, &t.remote).unwrap();
    // 連上後判定為已被使用：新電腦維持可信，取消作罷
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_used, vec![inv.device_id.clone()]);
    assert!(
        r.invites_cancelled.is_empty() && r.revoked.is_empty(),
        "{r:?}"
    );
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Device));
    assert!(a.invites().unwrap().is_empty());
    assert_eq!(trusted(&c), [id(&a), id(&c)].into());
}

#[test]
fn d21_cancel_revokes_only_after_the_invite_is_removed_from_the_vault() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    // 刪除邀請包的發布被拒（保管庫同時有其他更新）：取消尚未完成，裝置不得先被撤銷
    let lock = t.block_writes();
    let r = a.invite_cancel(&inv.invite_id).unwrap();
    assert!(r.pending.is_some(), "{r:?}");
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Device));
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
    assert!(a.invites().unwrap()[0].cancel_requested);
    std::fs::remove_file(&lock).unwrap();
    // 新電腦搶在取消完成前加入：取消輸了，不撤銷
    let c = t.svc("c");
    c.join(&t.url(), &inv.code, None).unwrap();
    let e = err_text(a.invite_cancel(&inv.device_id));
    assert!(e.contains("已被新電腦使用"), "{e}");
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Device));
    assert!(a.invites().unwrap().is_empty());

    // 沒有人搶先時：解除阻擋後的同步刪除邀請包，接著才撤銷並發布
    let inv2 = invite(&a);
    let lock = t.block_writes();
    assert!(a.invite_cancel(&inv2.invite_id).unwrap().pending.is_some());
    assert_eq!(role_of(&a, &inv2.device_id), Some(DeviceRole::Device));
    std::fs::remove_file(&lock).unwrap();
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_cancelled, vec![inv2.device_id.clone()]);
    assert_eq!(role_of(&a, &inv2.device_id), Some(DeviceRole::Revoked));
    assert!(!t.vault_has(&invite_path(&inv2.invite_id)));
    // C 從 A 的清單得知撤銷
    c.trust_sync().unwrap();
    assert_eq!(role_of(&c, &inv2.device_id), Some(DeviceRole::Revoked));
}

#[test]
fn d21_expiry_revokes_only_after_the_invite_is_removed_from_the_vault() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    // 測試夾具：一筆早已過期、邀請包仍在保管庫的邀請
    let ks = keys_of(&t, "a");
    let p = ks.invite_begin(1, 2).unwrap();
    let bundle = a.trust_export().unwrap().bytes;
    let cipher = seal_invite(&p.code, &p.device, &bundle, 1, 2).unwrap();
    t.forge(&StoragePath::invite(&p.record.invite_id).unwrap(), &cipher);
    ks.invite_confirm(&p.record.invite_id).unwrap();
    let dev = p.record.device.device_id.clone();

    // 刪除邀請包的發布被拒：逾期尚未成立，裝置不得先被撤銷
    let lock = t.block_writes();
    let r = a.trust_sync().unwrap();
    assert!(
        r.invites_expired.is_empty() && r.publish_deferred.is_some(),
        "{r:?}"
    );
    assert_eq!(role_of(&a, &dev), Some(DeviceRole::Device));
    assert_eq!(a.invites().unwrap().len(), 1);
    std::fs::remove_file(&lock).unwrap();
    let r = a.trust_sync().unwrap();
    assert_eq!(r.invites_expired, vec![dev.clone()]);
    assert!(r.published, "{r:?}");
    assert_eq!(role_of(&a, &dev), Some(DeviceRole::Revoked));
    assert!(!t.vault_has(&invite_path(&p.record.invite_id)));
    assert!(a.invites().unwrap().is_empty());
}

#[test]
fn d21_claim_evidence_is_the_signed_file_itself_not_the_last_journal_entry() {
    use amagi_crypto::{
        encrypt_bytes, seal_trust_bundle, TrustBundlePayload, TRUST_BUNDLE_VERSION,
    };
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    c.join(&t.url(), &inv.code, None).unwrap();
    // A 還沒同步。新電腦的信任清單檔之後被它自己覆寫成一份 A 不會採用的內容（清單未包含 A）
    let sc = keys_of(&t, "c").load_device().unwrap();
    let me = a.device_public().unwrap();
    let payload = TrustBundlePayload {
        format_version: TRUST_BUNDLE_VERSION,
        signer: sc.public(),
        created_at: 9,
        devices: vec![sc.public()],
        recovery: vec![],
        revoked: vec![],
        storage_url: None,
        projects: vec![],
    };
    let signed = seal_trust_bundle(&payload, &sc).unwrap();
    let cipher = encrypt_bytes(&signed, &[me.parse_keys().unwrap().0]).unwrap();
    t.forge(&StoragePath::trust(&inv.device_id).unwrap(), &cipher);
    // 仍是「已被使用」：由該裝置的金鑰簽署的檔案就是領取證據，取消不得撤銷它
    let e = err_text(a.invite_cancel(&inv.invite_id));
    assert!(e.contains("已被新電腦使用"), "{e}");
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Device));
    assert!(a.invites().unwrap().is_empty());
}

#[test]
fn d21_join_with_an_unconfirmed_claim_is_kept_until_the_vault_answers() {
    let t = T::new();
    let (a, pid) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let home = t.home("c");
    // 領取成功、啟用在最後一步失敗；再把紀錄改成「結果未確認」
    std::fs::create_dir_all(home.join("config.json.tmp")).unwrap();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    assert!(t.vault_has(&trust_path(&inv.device_id)));
    a.trust_sync().unwrap();
    let other = invite(&a);

    // 改走第一台電腦設定：先向保管庫核對，發現其實已領取 → 不丟，改記為已領取
    forget_claim_result(&t, "c");
    let e = err_text(c.init(None));
    assert!(e.contains("已領取、尚未完成"), "{e}");
    assert!(keys_of(&t, "c").join_pending().unwrap().unwrap().claimed);
    // 改輸入另一組邀請碼：同上，另一組邀請不被消耗
    forget_claim_result(&t, "c");
    let e = err_text(c.join(&t.url(), &other.code, None));
    assert!(e.contains("已領取、尚未完成"), "{e}");
    assert!(t.vault_has(&invite_path(&other.invite_id)));
    // 連不上保管庫、無法核對：保留紀錄，不可當成未領取丟掉
    forget_claim_result(&t, "c");
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    let e = err_text(c.init(None));
    assert!(e.contains("結果尚未確認"), "{e}");
    assert!(keys_of(&t, "c").join_pending().unwrap().is_some());
    assert!(!c.is_initialized());
    std::fs::rename(&away, &t.remote).unwrap();

    // 以原本的邀請碼接續：完成加入
    std::fs::remove_dir_all(home.join("config.json.tmp")).unwrap();
    let j = c.join(&t.url(), &inv.code, None).unwrap();
    assert_eq!(j.device_id, inv.device_id);
    let rc = t.root.join("proj-c");
    c.restore(&pid, &rc, "main").unwrap();
    assert!(rc.join("README.md").exists());
}

#[test]
fn d21_leftover_join_record_after_activation_is_swept_and_does_not_fail_the_join() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let home = t.home("c");
    let record = home.join("keys").join("join.dpapi");
    // 取得一份「已領取」的加入紀錄（啟用在最後一步失敗時留下的）
    std::fs::create_dir_all(home.join("config.json.tmp")).unwrap();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    let saved = std::fs::read(&record).unwrap();
    std::fs::remove_dir_all(home.join("config.json.tmp")).unwrap();
    c.join(&t.url(), &inv.code, None).unwrap();
    assert!(!record.exists());
    // 模擬「設定檔已寫入、清除暫存前中斷」：暫存還在，但這台已正式啟用
    std::fs::write(&record, &saved).unwrap();
    assert!(c.is_initialized());
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("已初始化"), "{e}");
    // 之後任何一次同步都會把它清掉
    c.trust_sync().unwrap();
    assert!(!record.exists(), "已啟用後殘留的加入暫存應被清除");
    assert_eq!(trusted(&c), [id(&a), id(&c)].into());
}

#[test]
fn d21_join_that_cannot_save_its_record_leaves_nothing_behind() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let home = t.home("c");
    // 加入紀錄寫不進去（暫存檔的位置被一個資料夾占住）
    std::fs::create_dir_all(home.join("keys").join("join.dpapi.tmp")).unwrap();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    assert!(!home.join("config.json").exists());
    let mirrors = home.join("mirrors");
    assert!(
        !mirrors.exists() || std::fs::read_dir(&mirrors).unwrap().next().is_none(),
        "鏡像也要清掉"
    );
    // 邀請沒有被消耗；排除後可正常加入
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
    std::fs::remove_dir_all(home.join("keys").join("join.dpapi.tmp")).unwrap();
    c.join(&t.url(), &inv.code, None).unwrap();
}

// ───────────── r3 審查 G1–G4 ─────────────

impl T {
    fn remote_head(&self) -> String {
        self.g(&self.remote, &["rev-parse", "refs/heads/main"])
    }

    /// 在保管庫裝一個 hook（`kind`：post-receive／pre-receive）。保管庫是本機 bare repo，hook 由 Git 在
    /// 推送時於保管庫那一端執行，用來模擬「另一台電腦剛好在這時候也動了保管庫」。
    fn vault_hook(&self, kind: &str, script: &str) {
        let hooks = self.remote.join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let dir = hooks.to_str().unwrap().replace('\\', "/");
        self.g(&self.remote, &["config", "core.hooksPath", &dir]);
        std::fs::write(hooks.join(kind), format!("#!/bin/sh\n{script}")).unwrap();
    }

    /// 下一次有裝置推送成功後（只一次），立刻在保管庫疊上一個 commit，把 `path` 換成既有物件 `blob`。
    fn inject_after_next_push(&self, path: &str, blob: &str) {
        self.vault_hook(
            "post-receive",
            &format!(
                r#"[ -f injected ] && exit 0
touch injected
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@amagi.invalid GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@amagi.invalid
export GIT_INDEX_FILE="$PWD/inject-index"
parent=$(git rev-parse refs/heads/main)
git read-tree "$parent"
git update-index --add --cacheinfo "100644,{blob},{path}"
tree=$(git write-tree)
commit=$(git commit-tree "$tree" -p "$parent" -m injected)
git update-ref refs/heads/main "$commit" "$parent"
rm -f "$GIT_INDEX_FILE"
"#
            ),
        );
    }

    fn injected(&self) -> bool {
        self.remote.join("injected").exists()
    }

    /// 保管庫接受接下來的 `n` 次推送，之後一律拒絕（模擬同時有其他更新）。
    fn accept_pushes(&self, n: usize) {
        self.vault_hook(
            "pre-receive",
            &format!(
                r#"n=$(cat push-count 2>/dev/null || echo 0)
n=$((n+1))
echo $n > push-count
[ "$n" -le {n} ] && exit 0
echo "declined by test" >&2
exit 1
"#
            ),
        );
    }

    fn remove_vault_hooks(&self) {
        let _ = std::fs::remove_dir_all(self.remote.join("hooks"));
    }
}

/// 測試夾具：把最近一次送出領取的時間往前推到等待上限之外。
fn age_claim_attempt(t: &T, dev: &str) {
    let ks = keys_of(t, dev);
    let mut rec = ks.join_pending().unwrap().unwrap();
    rec.attempted_at = rec.attempted_at.map(|at| at - CLAIM_SETTLE_SECS - 1);
    ks.join_save(&rec).unwrap();
}

#[test]
fn d21_unsettled_claim_is_honoured_even_after_the_invite_expired() {
    let t = T::new();
    let (a, pid) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let lock = t.block_writes();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    std::fs::remove_file(&lock).unwrap();
    // 邀請在這之間到期：保管庫仍停在送出時的版本，上一次的領取可能還會生效 → 回報尚未完成，不丟紀錄
    let ks = keys_of(&t, "c");
    let mut rec = ks.join_pending().unwrap().unwrap();
    rec.expires_at = 1;
    ks.join_save(&rec).unwrap();
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("尚未完成加入") && e.contains("尚未確定"), "{e}");
    assert!(ks.join_pending().unwrap().is_some());
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
    // 那次領取隨後才在保管庫生效（同一份清單檔、邀請包被刪）：以同一組邀請碼接續即完成加入
    t.forge(
        &StoragePath::trust(&inv.device_id).unwrap(),
        &ks.join_pending().unwrap().unwrap().claim,
    );
    t.vault_remove(&StoragePath::invite(&inv.invite_id).unwrap());
    let j = c.join(&t.url(), &inv.code, None).unwrap();
    assert_eq!(j.device_id, inv.device_id);
    let rc = t.root.join("proj-c");
    c.restore(&pid, &rc, "main").unwrap();
    assert!(rc.join("README.md").exists());
}

#[test]
fn d21_expired_claim_is_dropped_once_it_can_no_longer_land() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let lock = t.block_writes();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    std::fs::remove_file(&lock).unwrap();
    let ks = keys_of(&t, "c");
    let mut rec = ks.join_pending().unwrap().unwrap();
    rec.expires_at = 1;
    ks.join_save(&rec).unwrap();
    // 送出已超過等待上限：那次發布不會再生效，逾期就作廢
    age_claim_attempt(&t, "c");
    let e = err_text(c.join(&t.url(), &inv.code, None));
    assert!(e.contains("邀請已過期"), "{e}");
    assert!(ks.join_pending().unwrap().is_none());
    assert!(untouched(&t, "c"));
}

#[test]
fn d21_claim_sent_before_the_vault_moved_can_be_dropped_at_once() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    let lock = t.block_writes();
    assert!(c.join(&t.url(), &inv.code, None).is_err());
    std::fs::remove_file(&lock).unwrap();
    // 保管庫之後前進了（A 又發了一組邀請），而 C 的清單檔不在：以舊版本為前提的那次領取已不可能成功，
    // 不必等待上限即可改用另一組邀請碼
    let other = invite(&a);
    let j = c.join(&t.url(), &other.code, None).unwrap();
    assert_eq!(j.device_id, other.device_id);
    // 第一組邀請沒有被消耗
    assert!(t.vault_has(&invite_path(&inv.invite_id)));
}

#[test]
fn d21_cancel_republish_first_imports_what_others_published_meanwhile() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let b = t.device("b");
    let d = t.device("d");
    trust(&a, &b);
    trust(&b, &a);
    trust(&a, &d);
    trust(&b, &d);
    let inv = invite(&a);
    // B 撤銷 D 的清單檔：先取得它的內容，再把保管庫退回 B 發布之前，留待稍後「剛好」出現
    let before = t.remote_head();
    b.device_revoke(&id(&d)).unwrap();
    let blob = t.g(
        &t.remote,
        &[
            "rev-parse",
            &format!("refs/heads/main:{}", trust_path(&id(&b))),
        ],
    );
    t.g(&t.remote, &["update-ref", "refs/heads/main", &before]);
    // A 取消邀請：刪除邀請包的那次發布成功後，B 的清單才出現在保管庫。之後撤銷 C、再發布本機清單的那一輪
    // 必須先匯入 B 的清單（r3 審查 G2）
    t.inject_after_next_push(&trust_path(&id(&b)), &blob);
    let r = a.invite_cancel(&inv.invite_id).unwrap();
    assert!(
        t.injected(),
        "測試情境沒有成立：B 的清單沒有在兩次發布之間出現"
    );
    assert_eq!(
        (r.pending.as_deref(), r.unannounced.as_deref()),
        (None, None)
    );
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Revoked));
    assert_eq!(
        role_of(&a, &id(&d)),
        Some(DeviceRole::Revoked),
        "再發布前要先匯入這段期間其他裝置的清單"
    );
    // A 發布出去的清單就是匯入後的結果：D 已撤銷
    t.remove_vault_hooks();
    let s = a.trust_sync().unwrap();
    assert!(!s.published, "A 的清單已是最新，不需再發布：{s:?}");
}

#[test]
fn d21_invite_does_not_rotate_when_the_trust_list_cannot_be_confirmed() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let b = t.device("b");
    // A 有一份待發布的信任清單檔，而保管庫一再拒絕寫入（同時有其他更新）
    trust(&a, &b);
    let h0 = t.remote_head();
    let lock = t.block_writes();
    let e = err_text(a.invite(false, &mut |_| {}));
    assert!(
        e.contains("保管庫持續有其他更新") && e.contains("本次不建立邀請"),
        "{e}"
    );
    std::fs::remove_file(&lock).unwrap();
    // 沒有建立邀請，也沒有輪替任何專案（與 Push 共用同一道把關；r3 審查 G2）
    assert!(a.invites().unwrap().is_empty());
    assert_eq!(t.remote_head(), h0);
    invite(&a);
}

#[test]
fn d21_cancel_says_when_the_revocation_has_not_reached_other_computers() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    // 刪除邀請包的那次發布成功，之後的發布一律被拒
    t.accept_pushes(1);
    let r = a.invite_cancel(&inv.invite_id).unwrap();
    // 已取消、已在本機撤銷，但撤銷還沒發布給其他電腦：要分開說，不可說成全部完成或尚未撤銷（r3 審查 G4）
    assert_eq!(r.pending, None);
    let why = r
        .unannounced
        .clone()
        .expect("撤銷尚未通知其他電腦，要說出來");
    assert!(r.revoked);
    assert!(why.contains("保管庫同時有其他更新"), "{why}");
    assert_eq!(role_of(&a, &inv.device_id), Some(DeviceRole::Revoked));
    assert!(a.invites().unwrap().is_empty());
    assert!(!t.vault_has(&invite_path(&inv.invite_id)));
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["pending"], serde_json::Value::Null);
    assert!(json["unannounced"].is_string(), "{json}");
    // 之後的同步補發布
    t.remove_vault_hooks();
    assert!(a.trust_sync().unwrap().published);
}

#[test]
fn d21_attach_check_never_touches_the_registry_and_keeps_existing_amagi_refs() {
    let t = T::new();
    let (a, pid) = t.device_with_project();
    let inv = invite(&a);
    let c = t.svc("c");
    c.join(&t.url(), &inv.code, None).unwrap();
    // 接錯的資料夾：與專案沒有共同歷史，且原本就有 Amagi 的復原點（例如 Pull 前留下的）
    let wrong = t.repo("unrelated");
    let h = t.head(&wrong);
    t.g(&wrong, &["update-ref", "refs/amagi/safety/main", &h]);
    let refs = |r: &Path| t.g(r, &["for-each-ref", "--format=%(objectname) %(refname)"]);
    let before = refs(&wrong);
    let e = err_text(c.project_attach(&pid, &wrong, "main"));
    assert!(e.contains("沒有共同歷史"), "{e}");
    // 驗證時取得保管庫版本而新增的隔離參照不留下，原本就有的復原點原樣保留（r3 審查 G3）
    assert_eq!(refs(&wrong), before);
    // 原本就有隔離參照（例如別的資料目錄寫的）：無法快轉即不寫入，同樣原樣保留
    t.g(&wrong, &["update-ref", "refs/remotes/amagi/main", &h]);
    let before = refs(&wrong);
    let e = err_text(c.project_attach(&pid, &wrong, "main"));
    assert!(e.contains("未登記"), "{e}");
    assert_eq!(refs(&wrong), before);
    // 正式登記資料沒有變動；驗證用的暫存副本已刪除
    let listed = c.available_projects().unwrap();
    assert!(listed.projects[0].registered_at.is_none(), "{listed:?}");
    let tmp = t.home("c").join("tmp");
    let left: Vec<_> = std::fs::read_dir(&tmp)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with("attach-"))
                .collect()
        })
        .unwrap_or_default();
    assert!(left.is_empty(), "{left:?}");
    // 正確的資料夾接得上
    let right = t.root.join("proj-c");
    t.g(
        &t.root,
        &[
            "clone",
            "-q",
            t.root.join("proj").to_str().unwrap(),
            right.to_str().unwrap(),
        ],
    );
    let added = c.project_attach(&pid, &right, "main").unwrap();
    assert_eq!(added.project_id, pid);
    let listed = c.available_projects().unwrap();
    assert!(listed.projects[0].registered_at.is_some(), "{listed:?}");
    assert!(c.status(&right).is_ok());
}

// ───────────── r4 審查 H1–H3 ─────────────

/// 在 `repo` 執行 git（給接上掛鉤用：掛鉤須自帶所需資料，不能借用測試夾具）。
fn git_in(repo: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .status()
        .unwrap()
        .success();
    assert!(ok, "{args:?}");
}

impl T {
    /// 參照目前的值；不存在為 None。
    fn ref_of(&self, repo: &Path, name: &str) -> Option<String> {
        let o = self
            .git()
            .run(repo, &["rev-parse", "--verify", "-q", name])
            .unwrap();
        o.success().then(|| o.text())
    }

    /// A 已發布專案 proj、C 以邀請加入完成；回傳專案 ID 與一份可接上的 clone（尚未登記）。
    fn joined_c_with_clone(&self) -> (Service, String, PathBuf) {
        let (a, pid) = self.device_with_project();
        let inv = invite(&a);
        self.svc("c").join(&self.url(), &inv.code, None).unwrap();
        let right = self.root.join("proj-c");
        self.g(
            &self.root,
            &[
                "clone",
                "-q",
                self.root.join("proj").to_str().unwrap(),
                right.to_str().unwrap(),
            ],
        );
        (a, pid, right)
    }
}

fn registered_at(c: &Service) -> Option<PathBuf> {
    c.available_projects().unwrap().projects[0]
        .registered_at
        .clone()
}

#[test]
fn d21_attach_undo_leaves_refs_written_by_others_meanwhile() {
    let t = T::new();
    let (_a, pid, _right) = t.joined_c_with_clone();
    let wrong = t.repo("unrelated");
    let h = t.head(&wrong);
    let later = t.commit(&wrong, "x.txt", b"x");
    // 驗證期間，另一個操作在這個資料夾留下復原點（例如另一個資料目錄的 Pull）：接上失敗時不可刪除
    let probe_h = h.clone();
    let c = t.svc("c").with_attach_probe(Box::new(move |repo| {
        git_in(repo, &["update-ref", "refs/amagi/safety/main", &probe_h])
    }));
    let e = err_text(c.project_attach(&pid, &wrong, "main"));
    assert!(e.contains("沒有共同歷史"), "{e}");
    assert_eq!(t.ref_of(&wrong, "refs/amagi/safety/main"), Some(h.clone()));
    // 引擎這次寫入的隔離參照（原本不存在）已還原
    assert_eq!(t.ref_of(&wrong, "refs/remotes/amagi/main"), None);
    // 驗證寫入之後，同一個隔離參照又被其他操作改寫：不倒退，保留並說明（r4 審查 H1）
    let probe_later = later.clone();
    let c = t.svc("c").with_attach_probe(Box::new(move |repo| {
        git_in(
            repo,
            &["update-ref", "refs/remotes/amagi/main", &probe_later],
        )
    }));
    let e = err_text(c.project_attach(&pid, &wrong, "main"));
    assert!(
        e.contains("沒有共同歷史")
            && e.contains("refs/remotes/amagi/main")
            && e.contains("保留未還原"),
        "{e}"
    );
    assert_eq!(t.ref_of(&wrong, "refs/remotes/amagi/main"), Some(later));
    assert_eq!(t.ref_of(&wrong, "refs/amagi/safety/main"), Some(h));
    assert!(registered_at(&c).is_none());
}

#[test]
#[allow(clippy::permissions_set_readonly_false)]
fn d21_attach_undoes_its_refs_when_registration_cannot_be_written() {
    let t = T::new();
    let (_a, pid, right) = t.joined_c_with_clone();
    // 驗證通過，但正式登記寫不進去（資料庫唯讀）：驗證時寫入的隔離參照不留下（r4 審查 H1）
    let db = t.home("c").join("amagi.db");
    let probe_db = db.clone();
    let c = t.svc("c").with_attach_probe(Box::new(move |_| {
        let mut p = std::fs::metadata(&probe_db).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&probe_db, p).unwrap();
    }));
    let r = c.project_attach(&pid, &right, "main");
    let mut p = std::fs::metadata(&db).unwrap().permissions();
    p.set_readonly(false);
    std::fs::set_permissions(&db, p).unwrap();
    let e = err_text(r);
    assert_eq!(t.ref_of(&right, "refs/remotes/amagi/main"), None, "{e}");
    assert!(registered_at(&c).is_none());
    // 恢復後接得上
    c.project_attach(&pid, &right, "main").unwrap();
    assert!(t.ref_of(&right, "refs/remotes/amagi/main").is_some());
}

#[test]
fn d21_attach_keeps_the_checked_state_for_offline_display() {
    let t = T::new();
    let (_a, pid, right) = t.joined_c_with_clone();
    let c = t.svc("c");
    let added = c.project_attach(&pid, &right, "main").unwrap();
    assert_eq!(added.status_note, None);
    // 不先查狀態：首次信任來源已記錄；斷線時有最後確認的狀態可顯示（r4 審查 H2）
    assert!(c.trust_origin(&right).unwrap().is_some());
    let away = t.root.join("vault-away");
    std::fs::rename(&t.remote, &away).unwrap();
    let v = c.status_view(&right);
    std::fs::rename(&away, &t.remote).unwrap();
    assert!(
        matches!(v, Ok(StatusView::Stale { .. })),
        "斷線時應顯示最後確認的狀態"
    );
}

#[test]
fn d21_attach_still_registers_when_the_follow_up_status_fails() {
    let t = T::new();
    let (_a, pid, right) = t.joined_c_with_clone();
    // 驗證通過之後保管庫才連不上：登記照常完成，交代尚未取得最新狀態
    let remote = t.remote.clone();
    let away = t.root.join("vault-away");
    let probe_away = away.clone();
    let c = t.svc("c").with_attach_probe(Box::new(move |_| {
        std::fs::rename(&remote, &probe_away).unwrap()
    }));
    let added = c.project_attach(&pid, &right, "main");
    std::fs::rename(&away, &t.remote).unwrap();
    let note = added.unwrap().status_note.expect("要交代尚未取得狀態");
    assert!(note.contains("尚未取得保管庫的最新狀態"), "{note}");
    assert_eq!(
        registered_at(&c).map(|p| p.canonicalize().unwrap()),
        Some(right.canonicalize().unwrap())
    );
    assert!(c.status(&right).is_ok());
}

#[test]
fn d21_cancel_reports_a_device_revoked_beforehand_as_revoked() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    // 離線時先手動撤銷那台裝置，再取消邀請：取消尚未完成，但裝置已撤銷（r4 審查 H3）
    let away = t.root.join("vault-away");
    std::fs::rename(&t.remote, &away).unwrap();
    a.device_revoke(&inv.device_id).unwrap();
    let r = a.invite_cancel(&inv.invite_id).unwrap();
    std::fs::rename(&away, &t.remote).unwrap();
    assert!(r.pending.is_some() && r.revoked, "{r:?}");
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["revoked"], serde_json::Value::Bool(true));
    // 連上後完成
    a.trust_sync().unwrap();
    assert!(a.invites().unwrap().is_empty());
    assert!(!t.vault_has(&invite_path(&inv.invite_id)));
}

// ───────────── r5 審查 I2：取消的結果不可把本機紀錄推論成保管庫狀態 ─────────────

/// 新電腦已領取、發邀請端先手動撤銷：取消要說「已被使用」，且不再要求撤銷。
#[test]
fn d21_cancel_after_a_claim_and_a_manual_revoke_says_used_without_asking_to_revoke() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    t.svc("c").join(&t.url(), &inv.code, None).unwrap();
    let away = t.root.join("vault-away");
    std::fs::rename(&t.remote, &away).unwrap();
    a.device_revoke(&inv.device_id).unwrap();
    // 離線：只知道本機紀錄還在，不可斷言邀請包還在保管庫
    let r = a.invite_cancel(&inv.invite_id).unwrap();
    assert!(r.pending.is_some() && r.revoked, "{r:?}");
    std::fs::rename(&away, &t.remote).unwrap();
    // 連上後：同步認出已被領取
    let e = err_text(a.invite_cancel(&inv.invite_id));
    assert!(
        e.contains("已被新電腦使用") && e.contains("已在本機撤銷"),
        "{e}"
    );
    assert!(!e.contains("請撤銷該裝置"), "{e}");
}

/// 同步在本機結案邀請（認出已被領取）之後才出錯：這次的回傳隨錯誤遺失，仍要以結案事件判定為已被使用，
/// 不可因「紀錄不在且已撤銷」說成已取消（r5 審查 I2）。
#[test]
fn d21_cancel_reads_the_closing_event_when_the_sync_fails_after_tidying() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    t.svc("c").join(&t.url(), &inv.code, None).unwrap();
    let away = t.root.join("vault-away");
    std::fs::rename(&t.remote, &away).unwrap();
    a.device_revoke(&inv.device_id).unwrap();
    std::fs::rename(&away, &t.remote).unwrap();
    let a = t
        .svc("a")
        .with_tidy_fault(Box::new(|| Some("模擬整理邀請之後的失敗".to_string())));
    let e = err_text(a.invite_cancel(&inv.invite_id));
    assert!(e.contains("已被新電腦使用"), "{e}");
    assert!(!e.contains("請撤銷該裝置"), "{e}");
    assert!(a.invites().unwrap().is_empty());
}

/// 對照：真的被取消（沒有領取）而同步在結案之後才出錯：仍回報已取消，並說無法確認是否已發布。
#[test]
fn d21_cancel_still_reports_cancelled_when_the_sync_fails_after_closing() {
    let t = T::new();
    let (a, _) = t.device_with_project();
    let inv = invite(&a);
    drop(a);
    // 第一輪：刪包、發布、收尾撤銷並結案為取消；第二輪整理後才出錯
    let mut calls = 0;
    let a = t.svc("a").with_tidy_fault(Box::new(move || {
        calls += 1;
        (calls >= 2).then(|| "模擬結案之後的失敗".to_string())
    }));
    let r = a.invite_cancel(&inv.invite_id).unwrap();
    assert!(r.pending.is_none() && r.revoked, "{r:?}");
    let why = r.unannounced.expect("出錯時要說無法確認");
    assert!(why.contains("無法確認是否已發布"), "{why}");
    assert!(!t.vault_has(&invite_path(&inv.invite_id)));
}

/// 匯入物件用的一次性參照刪不掉時（鎖定等），不可靜默留在接錯的資料夾：併入錯誤列名（r5 審查 I4）。
#[test]
fn d21_attach_names_one_time_refs_it_could_not_clean_up() {
    let t = T::new();
    let (_a, pid, _right) = t.joined_c_with_clone();
    let wrong = t.repo("unrelated-locked");
    // 刪除參照需要 packed-refs 的鎖；預先佔住，讓清除失敗
    let lock = wrong.join(".git").join("packed-refs.lock");
    std::fs::write(&lock, b"").unwrap();
    let c = t.svc("c");
    let r = c.project_attach(&pid, &wrong, "main");
    std::fs::remove_file(&lock).unwrap();
    let e = err_text(r);
    assert!(
        e.contains("沒有共同歷史")
            && e.contains("refs/amagi/incoming/")
            && e.contains("保留未還原"),
        "{e}"
    );
    assert!(registered_at(&c).is_none());
    // 列出的確實是還留在那裡的一次性參照
    let left = t
        .git()
        .run(
            &wrong,
            &["for-each-ref", "--format=%(refname)", "refs/amagi/incoming"],
        )
        .unwrap()
        .text();
    assert!(
        !left.is_empty() && left.lines().all(|l| e.contains(l)),
        "{left}\n{e}"
    );
}
