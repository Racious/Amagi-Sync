//! CLI 端到端測試：真的執行 `amagi-sync` 執行檔，兩台「裝置」各有獨立資料目錄，
//! 保管庫為本機 bare repo。全部為合成資料；不連網。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use amagi_git_adapter::{ConfigPolicy, Git, GitExe, RunOpts};
use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_amagi-sync");

struct T {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    empty: PathBuf,
    remote: PathBuf,
}

struct Run {
    code: i32,
    json: Value,
    stdout: String,
    stderr: String,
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
        t.git()
            .run_ok(
                &t.root,
                &[
                    "init",
                    "--bare",
                    "-q",
                    "-b",
                    "main",
                    t.remote.to_str().unwrap(),
                ],
            )
            .unwrap();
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

    fn url(&self) -> String {
        self.remote.to_str().unwrap().replace('\\', "/")
    }

    fn home(&self, dev: &str) -> PathBuf {
        self.root.join(format!("home-{dev}"))
    }

    fn cli(&self, dev: &str, args: &[&str]) -> Run {
        let mut cmd = Command::new(BIN);
        cmd.arg("--json")
            .args(args)
            .env("AMAGI_SYNC_HOME", self.home(dev));
        let o = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&o.stdout).to_string();
        Run {
            code: o.status.code().unwrap_or(-1),
            json: serde_json::from_str(stdout.trim()).unwrap_or(Value::Null),
            stdout,
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        }
    }

    fn ok(&self, dev: &str, args: &[&str]) -> Value {
        let r = self.cli(dev, args);
        assert_eq!(r.code, 0, "{args:?} → {}\n{}", r.stdout, r.stderr);
        r.json
    }

    fn commit(&self, repo: &Path, file: &str, content: &[u8]) -> String {
        std::fs::write(repo.join(file), content).unwrap();
        let g = self.git();
        g.run_ok(repo, &["add", "--", file]).unwrap();
        let env: Vec<(&str, &OsStr)> = [
            ("GIT_AUTHOR_NAME", "t"),
            ("GIT_AUTHOR_EMAIL", "t@amagi.invalid"),
            ("GIT_COMMITTER_NAME", "t"),
            ("GIT_COMMITTER_EMAIL", "t@amagi.invalid"),
        ]
        .iter()
        .map(|(k, v)| (*k, OsStr::new(*v)))
        .collect();
        g.run_ok_with(
            repo,
            &["commit", "-q", "-m", file],
            &RunOpts {
                env: &env,
                stdin: None,
            },
        )
        .unwrap();
        g.run_ok(repo, &["rev-parse", "HEAD"]).unwrap()
    }

    fn head(&self, repo: &Path) -> String {
        self.git().run_ok(repo, &["rev-parse", "HEAD"]).unwrap()
    }

    /// 兩台裝置初始化、設定同一保管庫、互相配對。回傳 A 的專案 repo 與 project id。
    fn pair(&self) -> (PathBuf, String) {
        for d in ["a", "b"] {
            let v = self.ok(d, &["init"]);
            assert!(v["fingerprint"].as_str().unwrap().len() == 39);
            self.ok(d, &["storage", "add", "--url", &self.url()]);
        }
        for (me, peer) in [("a", "b"), ("b", "a")] {
            let export = self.cli(peer, &["device", "export"]);
            let file = self.root.join(format!("{peer}.device.json"));
            std::fs::write(&file, export.stdout.trim()).unwrap();
            let fp = self.ok(peer, &["device", "show"])["fingerprint"]
                .as_str()
                .unwrap()
                .to_string();
            self.ok(
                me,
                &[
                    "device",
                    "add",
                    file.to_str().unwrap(),
                    "--fingerprint",
                    &fp,
                ],
            );
        }
        let repo = self.root.join("專案 A");
        std::fs::create_dir_all(&repo).unwrap();
        self.git()
            .run_ok(&repo, &["init", "-q", "-b", "main"])
            .unwrap();
        self.commit(&repo, "README.md", b"synthetic\n");
        let v = self.ok("a", &["project", "add", "--repo", repo.to_str().unwrap()]);
        (repo, v["project_id"].as_str().unwrap().to_string())
    }
}

#[test]
fn end_to_end_two_devices() {
    let t = T::new();
    let (ra, pid) = t.pair();
    let ra_s = ra.to_str().unwrap();
    let v = t.ok("a", &["push", "--repo", ra_s]);
    assert!(
        v["outcome"].as_str().unwrap().starts_with("Published"),
        "{v}"
    );

    let rb = t.root.join("家中 專案");
    let rb_s = rb.to_str().unwrap();
    let v = t.ok("b", &["restore", "--project-id", &pid, "--repo", rb_s]);
    assert!(
        v["outcome"].as_str().unwrap().starts_with("Initialized"),
        "{v}"
    );
    assert_eq!(t.head(&rb), t.head(&ra));

    // B 提交並發布，A 拉回
    t.commit(&rb, "home.txt", b"from home\n");
    t.ok("b", &["push", "--repo", rb_s]);
    let s = t.ok("a", &["status", "--repo", ra_s]);
    assert_eq!(s["relation"], "Behind(1)");
    let v = t.ok("a", &["pull", "--repo", ra_s]);
    assert!(
        v["outcome"].as_str().unwrap().starts_with("FastForwarded"),
        "{v}"
    );
    assert_eq!(t.head(&ra), t.head(&rb));

    // 歷史
    let h = t.ok("a", &["history", "--repo", ra_s]);
    assert!(h["history"].as_array().unwrap().len() >= 2);
    let info = t.ok("a", &["storage", "info"]);
    assert!(info["last_verified_head"].as_str().is_some());
    let list = t.ok("a", &["device", "list"]);
    assert_eq!(list["devices"].as_array().unwrap().len(), 2);
}

#[test]
fn exit_codes_for_refusals_errors_and_busy() {
    let t = T::new();
    let (ra, pid) = t.pair();
    let ra_s = ra.to_str().unwrap();
    t.ok("a", &["push", "--repo", ra_s]);
    let rb = t.root.join("b-repo");
    let rb_s = rb.to_str().unwrap();
    t.ok("b", &["restore", "--project-id", &pid, "--repo", rb_s]);

    // 分歧 → 1
    t.commit(&ra, "a.txt", b"a\n");
    t.ok("a", &["push", "--repo", ra_s]);
    t.commit(&rb, "b.txt", b"b\n");
    let r = t.cli("b", &["push", "--repo", rb_s]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.json["outcome"]
        .as_str()
        .unwrap()
        .starts_with("RefusedDiverged"));

    // 工作區不乾淨 → 1；加 --allow-dirty 的語意由引擎測試涵蓋
    std::fs::write(ra.join("wip.txt"), b"wip").unwrap();
    t.commit(&ra, "c.txt", b"c\n");
    std::fs::write(ra.join("wip2.txt"), b"wip").unwrap();
    assert_eq!(t.cli("a", &["push", "--repo", ra_s]).code, 1);
    assert_eq!(
        t.cli("a", &["push", "--repo", ra_s, "--allow-dirty"]).code,
        0
    );

    // 未登記路徑 → 3
    let r = t.cli("a", &["status", "--repo", t.root.to_str().unwrap()]);
    assert_eq!(r.code, 3);
    assert!(r.json["error"].as_str().unwrap().contains("尚未登記"));

    // 參數錯誤 → 2（clap）
    assert_eq!(t.cli("a", &["push"]).code, 2);

    // 另一操作持有鎖 → 4
    let lock = amagi_journal::SyncLock::try_acquire(&t.home("a").join("amagi.lock")).unwrap();
    let r = t.cli("a", &["status", "--repo", ra_s]);
    assert_eq!(r.code, 4, "{}", r.stdout);
    drop(lock);
    assert_eq!(t.cli("a", &["status", "--repo", ra_s]).code, 0);
}

#[test]
fn init_and_storage_guards() {
    let t = T::new();
    t.ok("a", &["init"]);
    // 不覆蓋既有初始化
    let r = t.cli("a", &["init"]);
    assert_eq!(r.code, 3);
    // URL 帶 token：拒絕、不保存、錯誤訊息不含原值
    let r = t.cli(
        "a",
        &[
            "storage",
            "add",
            "--url",
            "https://example.invalid/v.git?access_token=SYNTHETIC_CLI_TOKEN",
        ],
    );
    assert_eq!(r.code, 3);
    assert!(!r.stdout.contains("SYNTHETIC_CLI_TOKEN") && !r.stderr.contains("SYNTHETIC_CLI_TOKEN"));
    assert_eq!(t.cli("a", &["storage", "info"]).code, 3);
    // 資料目錄內不含 token
    for e in walk(&t.home("a")) {
        let bytes = std::fs::read(&e).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes).contains("SYNTHETIC_CLI_TOKEN"),
            "{}",
            e.display()
        );
    }
    t.ok("a", &["storage", "add", "--url", &t.url()]);
    // 只支援一個保管庫
    assert_eq!(t.cli("a", &["storage", "add", "--url", &t.url()]).code, 3);
}

#[test]
fn pairing_and_recovery_key_require_explicit_confirmation() {
    let t = T::new();
    t.ok("a", &["init"]);
    t.ok("b", &["init"]);
    let export = t.cli("b", &["device", "export"]);
    let file = t.root.join("b.json");
    std::fs::write(&file, export.stdout.trim()).unwrap();
    // 指紋錯誤 → 拒絕
    let wrong = t.ok("a", &["device", "show"])["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t.cli(
        "a",
        &[
            "device",
            "add",
            file.to_str().unwrap(),
            "--fingerprint",
            &wrong,
        ],
    );
    assert_eq!(r.code, 3);
    assert_eq!(
        t.ok("a", &["device", "list"])["devices"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // 復原金鑰：沒有 --show-secret 不產生
    let r = t.cli("a", &["device", "recovery-key"]);
    assert_eq!(r.code, 3);
    assert_eq!(
        t.ok("a", &["device", "list"])["devices"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let v = t.ok("a", &["device", "recovery-key", "--show-secret"]);
    let secret = v["secret"].as_str().unwrap();
    assert!(secret.starts_with("AMAGI-DEVICE-SECRET-1"));
    // 祕密未寫入資料目錄
    for e in walk(&t.home("a")) {
        let bytes = std::fs::read(&e).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes).contains("AGE-SECRET-KEY"),
            "{}",
            e.display()
        );
    }
    // 其他指令的輸出不含任何祕密
    for args in [
        &["device", "show"][..],
        &["device", "export"],
        &["device", "list"],
    ] {
        let r = t.cli("a", args);
        assert!(!r.stdout.contains("AGE-SECRET-KEY") && !r.stdout.contains("AMAGI-DEVICE-SECRET"));
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out
}
