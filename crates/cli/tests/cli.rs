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
        self.cli_in(dev, args, "")
    }

    /// 同 [`Self::cli`]，另把 `input` 送進標準輸入（邀請碼只從標準輸入讀取）。
    fn cli_in(&self, dev: &str, args: &[&str], input: &str) -> Run {
        use std::io::Write;
        let mut cmd = Command::new(BIN);
        cmd.arg("--json")
            .args(args)
            .env("AMAGI_SYNC_HOME", self.home(dev))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let o = child.wait_with_output().unwrap();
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

impl T {
    /// 不加 `--json`，取人類可讀文字。
    fn text(&self, dev: &str, args: &[&str]) -> (i32, String) {
        let o = Command::new(BIN)
            .args(args)
            .env("AMAGI_SYNC_HOME", self.home(dev))
            .output()
            .unwrap();
        (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).trim().to_string(),
        )
    }

    fn g(&self, repo: &Path, args: &[&str]) -> String {
        self.git().run_ok(repo, args).unwrap()
    }
}

// ───────────── G07：多分支與 tag 登記、逐 ref 明細 ─────────────

#[test]
fn g07_single_branch_output_unchanged_plus_per_ref_detail() {
    let t = T::new();
    let (ra, pid) = t.pair();
    let ra_s = ra.to_str().unwrap();
    // 單分支專案：文字輸出與既有一致；JSON 的 outcome 不變，另加 refs 明細
    let (code, text) = t.text("a", &["push", "--repo", ra_s]);
    assert_eq!(code, 0);
    // 配對後第一次 Push 會順帶發布本機的信任清單檔，另起一行交代（r1 審查 R7）；Push 本身的文字不變
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("已發布第 1 代（完整 checkpoint），並已確認遠端可讀")
    );
    assert!(lines
        .next()
        .unwrap()
        .starts_with("另已發布本機的信任清單檔"));
    assert_eq!(lines.next(), None);
    t.commit(&ra, "n.txt", b"n\n");
    let v = t.ok("a", &["push", "--repo", ra_s]);
    assert!(
        v["outcome"].as_str().unwrap().starts_with("Published"),
        "{v}"
    );
    let refs = v["refs"].as_array().unwrap();
    assert_eq!(refs.len(), 1, "{v}");
    assert_eq!(refs[0]["name"], "refs/heads/main");
    assert_eq!(refs[0]["result"]["kind"], "published");
    let s = t.ok("a", &["status", "--repo", ra_s]);
    assert_eq!(s["relation"], "Equal");
    assert_eq!(s["on_branch"], true);
    assert_eq!(s["refs"].as_array().unwrap().len(), 1);
    let list = t.ok("a", &["project", "list"]);
    assert_eq!(list["projects"][0]["branches"], serde_json::json!(["main"]));
    assert_eq!(list["projects"][0]["tags"], serde_json::json!([]));
    let _ = pid;
}

#[test]
fn g07_multi_branch_and_tag_registration_push_pull_and_allowlist_edit() {
    let t = T::new();
    t.pair();
    // 另一個 repo 以多分支＋tag 登記
    let rm = t.root.join("多分支");
    std::fs::create_dir_all(&rm).unwrap();
    t.g(&rm, &["init", "-q", "-b", "main"]);
    t.commit(&rm, "README.md", b"m\n");
    t.g(&rm, &["branch", "dev"]);
    t.g(&rm, &["tag", "v1"]);
    let rm_s = rm.to_str().unwrap();
    let v = t.ok(
        "a",
        &[
            "project", "add", "--repo", rm_s, "--branch", "main", "--branch", "dev", "--tag", "v1",
        ],
    );
    assert_eq!(v["branch"], "main", "既有欄位保留（第一個分支）");
    assert_eq!(v["branches"], serde_json::json!(["main", "dev"]));
    assert_eq!(v["tags"], serde_json::json!(["v1"]));
    let pid = v["project_id"].as_str().unwrap().to_string();
    // 大小寫重複拒絕（且不留登記）
    let case_repo = t.root.join("case-repo");
    let case_s = case_repo.to_str().unwrap();
    let r = t.cli(
        "a",
        &[
            "project", "add", "--repo", case_s, "--branch", "x", "--branch", "X",
        ],
    );
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert_eq!(
        t.ok("a", &["project", "list"])["projects"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let v = t.ok("a", &["push", "--repo", rm_s]);
    let names: Vec<&str> = v["refs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["refs/heads/dev", "refs/heads/main", "refs/tags/v1"]);
    // 多 ref 時文字輸出逐 ref 列出
    t.commit(&rm, "m2.txt", b"m2\n");
    let (code, text) = t.text("a", &["push", "--repo", rm_s]);
    assert_eq!(code, 0);
    assert!(text.contains("refs/heads/main"), "{text}");

    // B 還原（checkout dev）
    let rb = t.root.join("b-multi");
    let rb_s = rb.to_str().unwrap();
    let v = t.ok(
        "b",
        &[
            "restore",
            "--project-id",
            &pid,
            "--repo",
            rb_s,
            "--branch",
            "dev",
        ],
    );
    assert!(
        v["outcome"].as_str().unwrap().starts_with("Initialized"),
        "{v}"
    );
    assert_eq!(t.g(&rb, &["symbolic-ref", "HEAD"]), "refs/heads/dev");
    assert_eq!(
        t.g(&rb, &["rev-parse", "main"]),
        t.g(&rm, &["rev-parse", "main"])
    );
    assert_eq!(t.g(&rb, &["tag", "-l"]), "v1");
    let list = t.ok("b", &["project", "list"]);
    let p = list["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["project_id"] == pid.as_str())
        .unwrap()
        .clone();
    assert_eq!(p["branches"], serde_json::json!(["dev", "main"]));
    assert_eq!(p["tags"], serde_json::json!(["v1"]));

    // A 再推 main；B 在 dev 上 Pull：main（非 checkout）快轉
    t.commit(&rm, "m3.txt", b"m3\n");
    t.ok("a", &["push", "--repo", rm_s]);
    let v = t.ok("b", &["pull", "--repo", rb_s]);
    assert!(
        v["outcome"].as_str().unwrap().starts_with("RefsUpdated"),
        "{v}"
    );
    assert_eq!(
        t.g(&rb, &["rev-parse", "main"]),
        t.g(&rm, &["rev-parse", "main"])
    );
    assert_eq!(t.g(&rb, &["symbolic-ref", "HEAD"]), "refs/heads/dev");

    // 增刪 allowlist
    let v = t.ok(
        "b",
        &[
            "project",
            "allow",
            "--repo",
            rb_s,
            "--add-tag",
            "v2",
            "--remove-tag",
            "v1",
            "--add-branch",
            "feature/x",
        ],
    );
    assert_eq!(
        v["branches"],
        serde_json::json!(["dev", "feature/x", "main"])
    );
    assert_eq!(v["tags"], serde_json::json!(["v2"]));
    let r = t.cli(
        "b",
        &["project", "allow", "--repo", rb_s, "--add-branch", "MAIN"],
    );
    assert_eq!(r.code, 3, "{}", r.stdout);
}

// ───────────── T07、T08：batch 與 status 離線輸出（D19） ─────────────

#[test]
fn t07_t08_batch_plan_run_exit_codes_and_offline_status() {
    let t = T::new();
    let (ra, pid) = t.pair();
    let ra_s = ra.to_str().unwrap();
    t.ok("a", &["push", "--repo", ra_s]);
    let r2 = t.root.join("第二個專案");
    std::fs::create_dir_all(&r2).unwrap();
    t.g(&r2, &["init", "-q", "-b", "main"]);
    t.commit(&r2, "README.md", b"two\n");
    let r2_s = r2.to_str().unwrap();
    t.ok("a", &["project", "add", "--repo", r2_s]);
    t.ok("a", &["push", "--repo", r2_s]);
    let rb = t.root.join("b-repo");
    let rb_s = rb.to_str().unwrap();
    t.ok("b", &["restore", "--project-id", &pid, "--repo", rb_s]);

    // ra 可發布；r2 有新 commit 但工作區不乾淨
    t.commit(&ra, "n.txt", b"n\n");
    t.commit(&r2, "m.txt", b"m\n");
    std::fs::write(r2.join("wip.txt"), b"wip").unwrap();
    let remote_commits = |t: &T| t.g(&t.remote, &["rev-list", "--count", "refs/heads/main"]);
    let history = |t: &T| {
        t.ok("a", &["history", "--repo", ra_s])["history"]
            .as_array()
            .unwrap()
            .len()
            + t.ok("a", &["history", "--repo", r2_s])["history"]
                .as_array()
                .unwrap()
                .len()
    };
    let (c0, h0, heads0) = (remote_commits(&t), history(&t), (t.head(&ra), t.head(&r2)));

    // --plan：exit 0，不發布、不動分支、不留操作紀錄
    let v = t.ok("a", &["batch", "push", "--plan"]);
    let items = v["plan"]["items"].as_array().unwrap();
    assert_eq!(v["plan"]["kind"], "push");
    assert_eq!(items.len(), 2, "{v}");
    let kinds: Vec<&str> = items
        .iter()
        .map(|i| i["action"]["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["run", "skip"], "{v}");
    assert!(items[1]["action"]["reason"]
        .as_str()
        .unwrap()
        .contains("未提交"));
    assert_eq!(remote_commits(&t), c0);
    assert_eq!(history(&t), h0);
    assert_eq!((t.head(&ra), t.head(&r2)), heads0);
    let (code, text) = t.text("a", &["batch", "push", "--plan"]);
    assert_eq!(code, 0);
    assert!(text.contains("將執行 1 個、略過 1 個"), "{text}");

    // 執行：有被拒 → exit 1；JSON 逐專案＋彙總
    let r = t.cli("a", &["batch", "push"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert_eq!(r.json["all_ok"], false);
    assert_eq!(r.json["counts"]["succeeded"], 1);
    assert_eq!(r.json["counts"]["refused"], 1);
    let st: Vec<&str> = r.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["status"].as_str().unwrap())
        .collect();
    assert_eq!(st, ["succeeded", "refused"]);
    assert_eq!(r.json["items"][0]["outcome"]["kind"], "push");
    assert_eq!(
        r.json["items"][0]["outcome"]["report"]["outcome"]["kind"],
        "published"
    );
    assert_eq!(
        remote_commits(&t).parse::<u64>().unwrap(),
        c0.parse::<u64>().unwrap() + 1
    );
    // 全數成功 → exit 0；指定 --repo
    let v = t.ok("a", &["batch", "fetch", "--repo", ra_s]);
    assert_eq!(v["all_ok"], true);
    assert_eq!(v["items"].as_array().unwrap().len(), 1);
    // 有失敗（未登記路徑）→ 錯誤碼 3
    let r = t.cli(
        "a",
        &[
            "batch",
            "fetch",
            "--repo",
            t.root.to_str().unwrap(),
            "--repo",
            ra_s,
        ],
    );
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert_eq!(r.json["counts"]["failed"], 1);
    assert_eq!(r.json["counts"]["succeeded"], 1);
    // 鎖被持有 → 4
    let lock = amagi_journal::SyncLock::try_acquire(&t.home("a").join("amagi.lock")).unwrap();
    assert_eq!(t.cli("a", &["batch", "push"]).code, 4);
    assert_eq!(t.cli("a", &["batch", "push", "--plan"]).code, 4);
    drop(lock);

    // status 離線且有快取：印出快取狀態並標記未確認；exit code 與離線錯誤相同（3）
    let fresh = t.ok("b", &["status", "--repo", rb_s]);
    assert!(
        fresh.get("stale").is_none(),
        "連網結果的 JSON 欄位不變：{fresh}"
    );
    let published = fresh["published"].clone();
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    let r = t.cli("b", &["status", "--repo", rb_s]);
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert_eq!(r.json["stale"], true);
    assert!(r.json["confirmed_at"].as_i64().unwrap() > 0);
    assert_eq!(r.json["published"], published);
    assert!(r.json["error"].as_str().is_some());
    assert_eq!(r.json["relation"], fresh["relation"]);
    assert_eq!(r.json["generation"], fresh["generation"]);
    let o = Command::new(BIN)
        .args(["status", "--repo", rb_s])
        .env("AMAGI_SYNC_HOME", t.home("b"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(3));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("未確認（最後確認於 "), "{err}");
    assert!(err.contains("UTC）"), "{err}");
    assert!(err.contains("已發布："), "{err}");
    // 離線的 fetch／pull／push 照舊為錯誤、無快取輸出
    for cmd in ["fetch", "pull", "push"] {
        let r = t.cli("b", &[cmd, "--repo", rb_s]);
        assert_eq!(r.code, 3, "{cmd}: {}", r.stdout);
        assert!(r.json.get("stale").is_none());
    }
    std::fs::rename(&away, &t.remote).unwrap();
    assert!(t
        .ok("b", &["status", "--repo", rb_s])
        .get("stale")
        .is_none());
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

// ───────────── D20：裝置生命週期 ─────────────

#[test]
fn d20_status_rotation_rotate_trust_export_import_and_restore() {
    let t = T::new();
    let (ra, pid) = t.pair();
    let ra_s = ra.to_str().unwrap();
    t.ok("a", &["push", "--repo", ra_s]);
    // 不待輪替：JSON 多一個 rotation: null，文字不含待輪替
    let s = t.ok("a", &["status", "--repo", ra_s]);
    assert_eq!(s["rotation"], Value::Null);
    assert_eq!(s["relation"], "Equal");
    let (code, text) = t.text("a", &["status", "--repo", ra_s]);
    assert_eq!(code, 0);
    assert!(!text.contains("待輪替"), "{text}");
    assert!(text.starts_with("已發布："), "{text}");

    // 新裝置 N：A 加入 N（文字提示輪替）→ status 待輪替
    t.ok("n", &["init"]);
    let export = t.cli("n", &["device", "export"]);
    let file = t.root.join("n.device.json");
    std::fs::write(&file, export.stdout.trim()).unwrap();
    let nfp = t.ok("n", &["device", "show"])["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    let nid = t.ok("n", &["device", "show"])["device_id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = Command::new(BIN)
        .args([
            "device",
            "add",
            file.to_str().unwrap(),
            "--fingerprint",
            &nfp,
        ])
        .env("AMAGI_SYNC_HOME", t.home("a"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stdout).contains("device rotate"));
    let s = t.ok("a", &["status", "--repo", ra_s]);
    assert_eq!(s["rotation"]["missing"], serde_json::json!([nid]));
    assert_eq!(s["rotation"]["extra"], serde_json::json!([]));
    let (code, text) = t.text("a", &["status", "--repo", ra_s]);
    assert_eq!(code, 0);
    assert!(text.contains("待輪替：尚未加密給"), "{text}");

    // D21：可信清單改變後，發布類指令會先發布本機的信任清單檔（1 個 commit）。
    // 先同步一次，讓下方量到的只有輪替本身的發布
    assert_eq!(t.ok("a", &["device", "sync"])["published"], true);
    // device rotate --plan：exit 0、不發布
    let commits = || t.g(&t.remote, &["rev-list", "--count", "refs/heads/main"]);
    let c0 = commits();
    let v = t.ok("a", &["device", "rotate", "--plan"]);
    assert_eq!(v["rotation_plan"][0]["state"]["kind"], "needed");
    assert_eq!(commits(), c0);
    let (code, text) = t.text("a", &["device", "rotate", "--plan"]);
    assert_eq!(code, 0);
    assert!(text.contains("待輪替 1 個"), "{text}");

    // trust-export：輪替前匯出（N 已在清單），檔案不含祕密；不覆蓋既有檔
    let bundle = t.root.join("trust.json");
    let b_s = bundle.to_str().unwrap();
    let v = t.ok("a", &["device", "trust-export", "--out", b_s]);
    assert_eq!(v["projects"], 1);
    let bytes = std::fs::read(&bundle).unwrap();
    let txt = String::from_utf8_lossy(&bytes);
    assert!(!txt.contains("AGE-SECRET-KEY") && !txt.contains("AMAGI-DEVICE-SECRET"));
    assert_eq!(
        t.cli("a", &["device", "trust-export", "--out", b_s]).code,
        3
    );

    // 輪替前，新裝置匯入後還原 → 明確的「尚未加密給本機」訊息
    let r = t.cli("n", &["device", "trust-import", "--file", b_s]);
    assert_eq!(r.code, 3, "未提供指紋應拒絕：{}", r.stdout);
    let afp = t.ok("a", &["device", "show"])["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    let v = t.ok(
        "n",
        &[
            "device",
            "trust-import",
            "--file",
            b_s,
            "--fingerprint",
            &afp,
        ],
    );
    assert_eq!(v["anchors_written"], 1);
    assert_eq!(v["storage_url_set"], t.url());
    let rn = t.root.join("新裝置 專案");
    let rn_s = rn.to_str().unwrap();
    let r = t.cli("n", &["restore", "--project-id", &pid, "--repo", rn_s]);
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert_eq!(r.json["not_recipient"], true);
    assert!(r.json["error"].as_str().unwrap().contains("尚未加密給本機"));

    // device rotate：exit 0、發布一次、之後不待輪替
    let v = t.ok("a", &["device", "rotate"]);
    assert_eq!(v["all_ok"], true);
    assert_eq!(v["counts"]["succeeded"], 1);
    assert_eq!(
        commits().parse::<u64>().unwrap(),
        c0.parse::<u64>().unwrap() + 1
    );
    assert_eq!(
        t.ok("a", &["status", "--repo", ra_s])["rotation"],
        Value::Null
    );
    let v = t.ok("a", &["device", "rotate"]);
    assert_eq!(v["items"][0]["status"], "unchanged");
    assert_eq!(v["items"][0]["outcome"]["kind"], "no_rotation_needed");

    // 輪替前匯出的錨點（第 1 代）未加密給 N：無法自錨點逐代驗證 → 明確拒絕（不退回 TOFU）
    let r = t.cli("n", &["restore", "--project-id", &pid, "--repo", rn_s]);
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert!(
        r.json["error"]
            .as_str()
            .unwrap()
            .contains("重新匯出信任清單"),
        "{}",
        r.stdout
    );
    assert!(!rn.exists());
    // 輪替後重新匯出、匯入（A 已是 N 的可信裝置，不需指紋）→ 錨點前進到第 2 代
    let bundle2 = t.root.join("trust-2.json");
    let b2 = bundle2.to_str().unwrap();
    t.ok("a", &["device", "trust-export", "--out", b2]);
    let v = t.ok("n", &["device", "trust-import", "--file", b2]);
    assert_eq!(v["anchors_written"], 1);
    // 新裝置還原（經錨點）
    let v = t.ok("n", &["restore", "--project-id", &pid, "--repo", rn_s]);
    assert!(v["outcome"].as_str().unwrap().starts_with("Initialized"));
    assert_eq!(t.head(&rn), t.head(&ra));
}

#[test]
fn d20_revoked_inspect_and_accept() {
    let t = T::new();
    let (ra, pid) = t.pair();
    let ra_s = ra.to_str().unwrap();
    t.ok("a", &["push", "--repo", ra_s]);
    let rb = t.root.join("b-repo");
    let rb_s = rb.to_str().unwrap();
    t.ok("b", &["restore", "--project-id", &pid, "--repo", rb_s]);
    t.commit(&rb, "b.txt", b"b\n");
    t.ok("b", &["push", "--repo", rb_s]);
    let bid = t.ok("b", &["device", "show"])["device_id"]
        .as_str()
        .unwrap()
        .to_string();
    // A 撤銷 B（尚未接受 B 的第 2 代）
    let o = Command::new(BIN)
        .args(["device", "revoke", &bid])
        .env("AMAGI_SYNC_HOME", t.home("a"))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&o.stdout).contains("device rotate"));
    assert_eq!(t.cli("a", &["pull", "--repo", ra_s]).code, 3);
    let history_len = |t: &T| {
        t.ok("a", &["history", "--repo", ra_s])["history"]
            .as_array()
            .unwrap()
            .len()
    };
    let h0 = history_len(&t);
    // inspect：exit 0、列出版本、不改狀態
    let v = t.ok("a", &["revoked", "inspect", ra_s]);
    assert_eq!(v["trusted_generation"], 1);
    assert_eq!(v["revoked_count"], 1);
    assert_eq!(v["versions"][0]["generation"], 2);
    assert_eq!(v["versions"][0]["signer"], bid.as_str());
    assert_eq!(v["versions"][0]["signer_revoked"], true);
    let digest = v["versions"][0]["digest"].as_str().unwrap().to_string();
    assert_eq!(history_len(&t), h0);
    let (code, text) = t.text("a", &["revoked", "inspect", ra_s]);
    assert_eq!(code, 0);
    assert!(
        text.contains("（已撤銷）") && text.contains("未改變任何狀態"),
        "{text}"
    );
    // accept：非完整 digest → 3；完整 → 0，留紀錄；之後 pull 成功
    assert_eq!(
        t.cli("a", &["revoked", "accept", ra_s, "--digest", &digest[..16]])
            .code,
        3
    );
    assert_eq!(history_len(&t), h0);
    let v = t.ok("a", &["revoked", "accept", ra_s, "--digest", &digest]);
    assert_eq!(v["generation"], 2);
    let h = t.ok("a", &["history", "--repo", ra_s]);
    assert_eq!(h["history"][0]["kind"], "AcceptRevoked");
    let v = t.ok("a", &["pull", "--repo", ra_s]);
    assert!(v["outcome"].as_str().unwrap().starts_with("FastForwarded"));
    assert_eq!(t.head(&ra), t.head(&rb));
    // 輪替後狀態不再待輪替
    t.ok("a", &["device", "rotate"]);
    assert_eq!(
        t.ok("a", &["status", "--repo", ra_s])["rotation"],
        Value::Null
    );
}

/// 不加 `--json` 執行（檢查文字輸出）。
fn cli_text(t: &T, dev: &str, args: &[&str]) -> Run {
    let o = Command::new(BIN)
        .args(args)
        .env("AMAGI_SYNC_HOME", t.home(dev))
        .output()
        .unwrap();
    Run {
        code: o.status.code().unwrap_or(-1),
        json: Value::Null,
        stdout: String::from_utf8_lossy(&o.stdout).to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).to_string(),
    }
}

#[test]
fn s09_storage_check_reports_local_vault() {
    let t = T::new();
    t.ok("a", &["init"]);
    t.ok("a", &["storage", "add", "--url", &t.url()]);
    let v = t.ok("a", &["storage", "check"]);
    assert_eq!(v["visibility"]["kind"], "local", "{v}");
    assert_eq!(v["publish_allowed"], true);
    assert_eq!(v["url"], t.url());
    let r = cli_text(&t, "a", &["storage", "check"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(r.stdout.contains("本機路徑"), "{}", r.stdout);
}

/// 非 GitHub 主機的保管庫：判定不經任何網路即為「無法確認」；Push 與批次 Push 被擋（exit 1）。
#[test]
fn s09_push_is_blocked_when_vault_is_not_confirmed_private() {
    let t = T::new();
    t.ok("a", &["init"]);
    let url = "https://git.example.invalid/amagi/vault.git";
    t.ok("a", &["storage", "add", "--url", url]);
    let repo = t.root.join("p1");
    std::fs::create_dir_all(&repo).unwrap();
    t.git()
        .run_ok(&repo, &["init", "-q", "-b", "main"])
        .unwrap();
    t.commit(&repo, "README.md", b"synthetic\n");
    let rs = repo.to_str().unwrap();
    t.ok("a", &["project", "add", "--repo", rs]);

    let r = t.cli("a", &["storage", "check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert_eq!(r.json["visibility"]["kind"], "unconfirmed");
    assert_eq!(r.json["publish_allowed"], false);

    let r = t.cli("a", &["push", "--repo", rs]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert_eq!(r.json["storage_not_private"], true, "{}", r.json);
    assert!(r.json["error"].as_str().unwrap().contains("Private"));
    let r = cli_text(&t, "a", &["push", "--repo", rs]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("已停止發布"), "{}", r.stdout);
    assert!(r.stdout.contains("處理方式"), "{}", r.stdout);
    assert_eq!(t.cli("a", &["batch", "push"]).code, 1);
    assert_eq!(t.cli("a", &["device", "rotate"]).code, 1);
    // 未發布任何東西
    let h = t.ok("a", &["history", "--repo", rs]);
    assert_eq!(h["history"].as_array().unwrap().len(), 0, "{h}");
}

// ───────────── D21：邀請碼加入、信任名單同步、可取回專案 ─────────────

#[test]
fn d21_invite_join_available_restore_sync_and_notices() {
    let t = T::new();
    t.ok("a", &["init"]);
    t.ok("a", &["storage", "add", "--url", &t.url()]);
    let repo = t.root.join("demo-proj");
    std::fs::create_dir_all(&repo).unwrap();
    t.g(&repo, &["init", "-q", "-b", "main"]);
    t.commit(&repo, "README.md", b"synthetic\n");
    let pid = t.ok("a", &["project", "add", "--repo", repo.to_str().unwrap()])["project_id"]
        .as_str()
        .unwrap()
        .to_string();
    t.ok("a", &["push", "--repo", repo.to_str().unwrap()]);

    // A 建立邀請
    let inv = t.ok("a", &["device", "invite"]);
    let code = inv["code"].as_str().unwrap().to_string();
    let new_id = inv["device_id"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 29);
    assert_eq!(inv["storage_url"], t.url());
    assert_eq!(inv["rotation"]["all_ok"], true);
    assert_eq!(inv["rotation"]["counts"]["succeeded"], 1);
    assert!(inv["expires_at"].as_u64().unwrap() > 0);
    let list = t.ok("a", &["device", "invites"]);
    assert_eq!(list["invites"].as_array().unwrap().len(), 1);
    assert_eq!(list["invites"][0]["device_id"], new_id);
    assert_eq!(list["invites"][0]["published"], true);
    // 邀請碼只出現在建立當下：之後任何指令的輸出都不含邀請碼
    for args in [
        &["device", "invites"][..],
        &["device", "list"],
        &["device", "notices"],
    ] {
        let r = t.cli("a", args);
        assert!(!r.stdout.contains(&code), "{args:?}");
    }

    // 邀請碼打錯：exit 3，新電腦的資料目錄不留設定
    let r = t.cli_in("c", &["device", "join", "--url", &t.url()], "ABCDE\n");
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert!(r.json["error"].as_str().unwrap().contains("邀請碼格式錯誤"));
    assert!(!t.home("c").join("config.json").exists());

    // C：全新資料目錄，只輸入保管庫位址與邀請碼
    // 邀請碼不接受命令列參數（r1 審查 R5）：帶 --code 是用法錯誤，資料目錄不留設定
    let r = t.cli("c", &["device", "join", "--url", &t.url(), "--code", &code]);
    assert_ne!(r.code, 0);
    assert!(!r.stdout.contains(&code) && !t.home("c").join("config.json").exists());
    // 沒有輸入：視同格式錯誤
    let r = t.cli_in("c", &["device", "join", "--url", &t.url()], "");
    assert_eq!(r.code, 3, "{}", r.stdout);
    let r = t.cli_in(
        "c",
        &["device", "join", "--url", &t.url()],
        &format!("  {}\r\n", code.to_lowercase()),
    );
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(!r.stdout.contains(&code) && !r.stderr.contains(&code));
    let j = r.json;
    assert_eq!(j["device_id"], new_id);
    assert_eq!(j["devices"], 2);
    assert_eq!(j["anchors_written"], 1);
    assert_eq!(t.ok("c", &["device", "show"])["device_id"], new_id);
    // 同一組邀請碼不能再用
    let r = t.cli_in(
        "d",
        &["device", "join", "--url", &t.url()],
        &format!("{code}\n"),
    );
    assert_eq!(r.code, 3);
    assert!(!t.home("d").join("config.json").exists());

    // C 不必知道專案 ID 即可列出並取回
    let av = t.ok("c", &["project", "available"]);
    assert_eq!(av["projects"].as_array().unwrap().len(), 1);
    assert_eq!(av["projects"][0]["name"], "demo-proj");
    assert_eq!(av["projects"][0]["project_id"], pid.as_str());
    assert_eq!(av["projects"][0]["generation"], 2);
    assert_eq!(av["projects"][0]["registered_at"], Value::Null);
    assert_eq!(av["not_for_this_device"], 0);
    let (code_av, text) = t.text("c", &["project", "available"]);
    assert_eq!(code_av, 0);
    assert!(
        text.contains("demo-proj") && text.contains("可取回"),
        "{text}"
    );
    assert!(text.contains("amagi-sync restore --name"), "{text}");
    let rc = t.root.join("demo-on-c");
    // 名稱對不上：exit 3，不登記任何專案
    let r = t.cli(
        "c",
        &[
            "restore",
            "--name",
            "no-such-project",
            "--repo",
            rc.to_str().unwrap(),
        ],
    );
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert!(r.json["error"]
        .as_str()
        .unwrap()
        .contains("no-such-project"));
    assert!(!rc.exists());
    // --name 與 --project-id 不可並用（用法錯誤）
    let r = t.cli(
        "c",
        &[
            "restore",
            "--name",
            "demo-proj",
            "--project-id",
            &pid,
            "--repo",
            rc.to_str().unwrap(),
        ],
    );
    assert_ne!(r.code, 0);
    assert!(!rc.exists());
    // 以名稱取回：不必抄專案 ID
    let (restore_code, text) = t.text(
        "c",
        &[
            "restore",
            "--name",
            "demo-proj",
            "--repo",
            rc.to_str().unwrap(),
            "--branch",
            "main",
        ],
    );
    assert_eq!(restore_code, 0, "{text}");
    // 訊息說明取回到哪裡，不用「建立分支」這種會被誤解的說法
    assert!(text.starts_with("已取回專案：main 位於 "), "{text}");
    assert!(
        text.contains("demo-on-c") && text.contains(&t.head(&repo)),
        "{text}"
    );
    assert_eq!(t.head(&rc), t.head(&repo));
    let av = t.ok("c", &["project", "available"]);
    assert!(av["projects"][0]["registered_at"].is_string());
    // 反方向：C 發布，A 取回
    let tip = t.commit(&rc, "c.txt", b"from c\n");
    t.ok("c", &["push", "--repo", rc.to_str().unwrap()]);
    t.ok("a", &["pull", "--repo", repo.to_str().unwrap()]);
    assert_eq!(t.head(&repo), tip);

    // A：邀請已被使用；文字輸出有提示，查看並標示後提示消失
    assert!(t.ok("a", &["device", "invites"])["invites"]
        .as_array()
        .unwrap()
        .is_empty());
    let n = t.ok("a", &["device", "notices"]);
    assert_eq!(n["notices"].as_array().unwrap().len(), 1);
    assert_eq!(n["notices"][0]["kind"], "invite_used");
    assert_eq!(n["notices"][0]["device_id"], new_id);
    assert_eq!(n["acknowledged"], 0);
    let (_, text) = t.text("a", &["device", "list"]);
    assert!(text.contains("有 1 則信任名單變動尚未查看"), "{text}");
    let (_, text) = t.text("a", &["device", "notices"]);
    assert!(text.contains("邀請已被使用"), "{text}");
    assert!(!text.contains("尚未查看，請執行"), "{text}");
    assert_eq!(
        t.ok("a", &["device", "notices", "--ack"])["acknowledged"],
        1
    );
    let (_, text) = t.text("a", &["device", "list"]);
    assert!(!text.contains("信任名單變動"), "{text}");
    assert!(t.ok("a", &["device", "notices"])["notices"]
        .as_array()
        .unwrap()
        .is_empty());
    // 手動同步：已是最新
    let s = t.ok("a", &["device", "sync"]);
    assert_eq!(s["ran"], true);
    assert_eq!(s["added"].as_array().unwrap().len(), 0);
}

#[test]
fn d21_invite_text_output_cancel_and_single_device_sync() {
    let t = T::new();
    t.ok("a", &["init"]);
    // 尚未設定保管庫：無法邀請
    let r = t.cli("a", &["device", "invite"]);
    assert_eq!(r.code, 3, "{}", r.stdout);
    t.ok("a", &["storage", "add", "--url", &t.url()]);
    // 只有本機一台：同步不執行，exit 0
    let s = t.ok("a", &["device", "sync"]);
    assert_eq!(s["ran"], false);

    // 文字輸出：含保管庫位址、邀請碼與下一步指令；不含任何金鑰字樣
    let r = cli_text(&t, "a", &["device", "invite"]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(r.stdout.contains(&format!("保管庫位址：{}", t.url())));
    assert!(r.stdout.contains("amagi-sync device join --url"));
    assert!(r.stdout.contains("本機沒有已登記的專案"));
    assert!(!r.stdout.contains("AGE-SECRET-KEY") && !r.stdout.contains("AMAGI-DEVICE-SECRET"));
    let code = r
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("邀請碼："))
        .unwrap()
        .trim()
        .to_string();
    assert_eq!(code.len(), 29);

    // 取消：以裝置 ID 指定
    let list = t.ok("a", &["device", "invites"]);
    let dev = list["invites"][0]["device_id"]
        .as_str()
        .unwrap()
        .to_string();
    let c = t.ok("a", &["device", "invite-cancel", &dev]);
    assert_eq!(c["device_id"], dev.as_str());
    assert_eq!(c["pending"], Value::Null);
    assert!(t.ok("a", &["device", "invites"])["invites"]
        .as_array()
        .unwrap()
        .is_empty());
    let devices = t.ok("a", &["device", "list"]);
    let role = devices["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["device_id"] == dev.as_str())
        .unwrap()["role"]
        .clone();
    assert_eq!(role, "revoked");
    // 已取消的邀請碼無法使用；不存在的邀請無法取消
    let r = t.cli_in(
        "c",
        &["device", "join", "--url", &t.url()],
        &format!("{code}\n"),
    );
    assert_eq!(r.code, 3);
    assert!(r.json["error"]
        .as_str()
        .unwrap()
        .contains("找不到這組邀請碼"));
    assert!(!t.home("c").join("config.json").exists());
    assert_eq!(t.cli("a", &["device", "invite-cancel", &dev]).code, 3);
    let n = t.ok("a", &["device", "notices"]);
    assert_eq!(n["notices"][0]["kind"], "invite_cancelled");

    // 連不上保管庫時取消（r2 審查 F1）：只登記，不撤銷；文字不可說成已撤銷
    let inv = t.ok("a", &["device", "invite"]);
    let dev = inv["device_id"].as_str().unwrap().to_string();
    let away = t.root.join("vault-away.git");
    std::fs::rename(&t.remote, &away).unwrap();
    let (code, text) = t.text("a", &["device", "invite-cancel", &dev]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("已登記取消") && text.contains("尚未撤銷"),
        "{text}"
    );
    assert!(!text.contains("已取消邀請"), "{text}");
    let role_of = |id: &str| {
        t.ok("a", &["device", "list"])["devices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["device_id"] == id)
            .unwrap()["role"]
            .clone()
    };
    assert_eq!(role_of(&dev), "device");
    let list = t.ok("a", &["device", "invites"]);
    assert_eq!(list["invites"][0]["cancel_requested"], true);
    let (_, text) = t.text("a", &["device", "invites"]);
    assert!(text.contains("取消中"), "{text}");
    // 連上後的同步完成取消：刪除邀請包，接著才撤銷
    std::fs::rename(&away, &t.remote).unwrap();
    let s = t.ok("a", &["device", "sync"]);
    assert_eq!(s["invites_cancelled"], serde_json::json!([dev]));
    assert_eq!(role_of(&dev), "revoked");
    assert!(t.ok("a", &["device", "invites"])["invites"]
        .as_array()
        .unwrap()
        .is_empty());
}

// ───────────── r1 審查 R3／R6／R7 ─────────────

#[test]
fn d21_attach_existing_clone_by_name_push_note_and_revoke_lists_introduced() {
    let t = T::new();
    t.ok("a", &["init"]);
    t.ok("a", &["storage", "add", "--url", &t.url()]);
    let repo = t.root.join("demo-proj");
    std::fs::create_dir_all(&repo).unwrap();
    t.g(&repo, &["init", "-q", "-b", "main"]);
    t.commit(&repo, "README.md", b"synthetic\n");
    let pid = t.ok("a", &["project", "add", "--repo", repo.to_str().unwrap()])["project_id"]
        .as_str()
        .unwrap()
        .to_string();
    let pushed = t.ok("a", &["push", "--repo", repo.to_str().unwrap()]);
    assert_eq!(pushed["trust_published"], false, "單機沒有信任清單檔要發布");

    // A 邀請 C；C 加入
    let inv = t.ok("a", &["device", "invite"]);
    let c_id = inv["device_id"].as_str().unwrap().to_string();
    let join = |dev: &str, code: &str| {
        let r = t.cli_in(
            dev,
            &["device", "join", "--url", &t.url()],
            &format!("{code}\n"),
        );
        assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    };
    join("c", inv["code"].as_str().unwrap());

    // C 這台早就有同一專案的 clone：以名稱接上，不必取回到新資料夾，也不必抄專案 ID
    let clone = t.root.join("demo-clone-on-c");
    t.g(
        &t.root,
        &[
            "clone",
            "-q",
            repo.to_str().unwrap(),
            clone.to_str().unwrap(),
        ],
    );
    let (code, text) = t.text(
        "c",
        &[
            "project",
            "add",
            "--name",
            "demo-proj",
            "--repo",
            clone.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{text}");
    assert!(text.contains(&pid) && text.contains("已接上"), "{text}");
    let listed = t.ok("c", &["project", "list"]);
    assert_eq!(listed["projects"][0]["project_id"], pid.as_str());
    let (code, text) = t.text("c", &["pull", "--repo", clone.to_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("已是最新"), "{text}");
    assert!(t.ok("c", &["project", "available"])["projects"][0]["registered_at"].is_string());

    // C 再邀請 D；D 加入。A 經由 C 的清單得知 D
    let inv2 = t.ok("c", &["device", "invite"]);
    let d_id = inv2["device_id"].as_str().unwrap().to_string();
    join("d", inv2["code"].as_str().unwrap());
    t.ok("a", &["device", "sync"]);

    // A 撤銷 C：D 不連帶撤銷，但輸出列出「C 曾引入 D」
    let r = t.ok("a", &["device", "revoke", &c_id]);
    assert_eq!(r["introduced"], serde_json::json!([d_id]));
    let roles: Vec<(String, String)> = t.ok("a", &["device", "list"])["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["device_id"].as_str().unwrap().to_string(),
                d["role"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert!(
        roles.contains(&(c_id.clone(), "revoked".to_string())),
        "{roles:?}"
    );
    assert!(
        roles.contains(&(d_id.clone(), "device".to_string())),
        "{roles:?}"
    );
    // 撤銷 D：本機沒有它引入其他裝置的紀錄——不列清單，但註明這份紀錄可能不完整
    let (code, text) = t.text("a", &["device", "revoke", &d_id]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("逐一執行"), "{text}");
    assert!(text.contains("紀錄可能不完整"), "{text}");
}

#[test]
fn d21_attach_by_name_verifies_shared_history_and_rejects_unused_options() {
    let t = T::new();
    t.ok("a", &["init"]);
    t.ok("a", &["storage", "add", "--url", &t.url()]);
    let repo = t.root.join("demo-proj");
    std::fs::create_dir_all(&repo).unwrap();
    t.g(&repo, &["init", "-q", "-b", "main"]);
    t.commit(&repo, "README.md", b"synthetic\n");
    let repo_s = repo.to_str().unwrap();
    t.ok("a", &["project", "add", "--repo", repo_s]);
    t.ok("a", &["push", "--repo", repo_s]);
    let inv = t.ok("a", &["device", "invite"]);
    let r = t.cli_in(
        "c",
        &["device", "join", "--url", &t.url()],
        &format!("{}\n", inv["code"].as_str().unwrap()),
    );
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);

    // 以名稱接上時，分支與 tag 依保管庫登記：帶了用不上的選項要明講，不靜默忽略
    let clone = t.root.join("demo-clone-on-c");
    t.g(&t.root, &["clone", "-q", repo_s, clone.to_str().unwrap()]);
    let clone_s = clone.to_str().unwrap();
    for extra in [
        vec!["--tag", "v1"],
        vec!["--branch", "main", "--branch", "dev"],
    ] {
        let mut args = vec!["project", "add", "--name", "demo-proj", "--repo", clone_s];
        args.extend(extra);
        let r = t.cli("c", &args);
        assert_eq!(r.code, 3, "{}", r.stdout);
        assert!(
            r.json["error"]
                .as_str()
                .unwrap()
                .contains("以 --name 接上時"),
            "{}",
            r.stdout
        );
    }
    // 接錯資料夾：毫無關係的另一個專案。被擋下，登記不留
    let wrong = t.root.join("unrelated-on-c");
    std::fs::create_dir_all(&wrong).unwrap();
    t.g(&wrong, &["init", "-q", "-b", "main"]);
    t.commit(&wrong, "other.txt", b"something else entirely\n");
    let r = t.cli(
        "c",
        &[
            "project",
            "add",
            "--name",
            "demo-proj",
            "--repo",
            wrong.to_str().unwrap(),
        ],
    );
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert!(
        r.json["error"].as_str().unwrap().contains("沒有共同歷史"),
        "{}",
        r.stdout
    );
    assert!(t.ok("c", &["project", "list"])["projects"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(t.ok("c", &["project", "available"])["projects"][0]["registered_at"].is_null());
    // 正確的資料夾仍可接上
    t.ok(
        "c",
        &["project", "add", "--name", "demo-proj", "--repo", clone_s],
    );
}

#[test]
fn d21_failed_and_batch_commands_also_say_when_the_trust_list_was_published() {
    let t = T::new();
    let (repo, _pid) = t.pair();
    let repo_s = repo.to_str().unwrap();
    // pair() 之後 A 有一份待發布的信任清單檔：批次 Push 開始前另外發布了它，結果要交代
    let (code, text) = t.text("a", &["batch", "push", "--repo", repo_s]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("另已發布本機的信任清單檔"), "{text}");
    let r = t.cli("a", &["batch", "push", "--repo", repo_s]);
    assert!(r.json.get("trust_published").is_none(), "{}", r.stdout);

    // A 再加入一台 C：又有一份待發布的清單檔。Push 一個沒登記的資料夾——指令出錯，但清單檔已先發布
    t.ok("c", &["init"]);
    let export = t.cli("c", &["device", "export"]);
    let file = t.root.join("c.device.json");
    std::fs::write(&file, export.stdout.trim()).unwrap();
    let fp = t.ok("c", &["device", "show"])["fingerprint"]
        .as_str()
        .unwrap()
        .to_string();
    t.ok(
        "a",
        &[
            "device",
            "add",
            file.to_str().unwrap(),
            "--fingerprint",
            &fp,
        ],
    );
    let stray = t.root.join("not-registered");
    std::fs::create_dir_all(&stray).unwrap();
    t.g(&stray, &["init", "-q", "-b", "main"]);
    t.commit(
        &stray, "x.txt", b"x
",
    );
    let r = t.cli("a", &["push", "--repo", stray.to_str().unwrap()]);
    assert_eq!(r.code, 3, "{}", r.stdout);
    assert!(r.json["error"].is_string(), "{}", r.stdout);
    assert_eq!(r.json["trust_published"], true, "{}", r.stdout);
    // 已無待發布的清單檔：同樣的錯誤不再帶這個欄位
    let r = t.cli("a", &["push", "--repo", stray.to_str().unwrap()]);
    assert_eq!(r.code, 3);
    assert!(r.json.get("trust_published").is_none(), "{}", r.stdout);
}

#[test]
fn d21_cancel_text_says_separately_whether_other_computers_were_told() {
    let t = T::new();
    t.ok("a", &["init"]);
    t.ok("a", &["storage", "add", "--url", &t.url()]);
    let invite_dev = |t: &T| -> String {
        assert_eq!(cli_text(t, "a", &["device", "invite"]).code, 0);
        let list = t.ok("a", &["device", "invites"]);
        list["invites"][0]["device_id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    // 全部完成：已撤銷，其他電腦下次同步時會得知
    let dev = invite_dev(&t);
    let r = cli_text(&t, "a", &["device", "invite-cancel", &dev]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("並撤銷替它產生的裝置") && r.stdout.contains("其他電腦下次同步時會得知"),
        "{}",
        r.stdout
    );
    // 刪除邀請包成功、之後的發布一律被拒：已在本機撤銷，但撤銷尚未通知其他電腦（r3 審查 G4）
    let dev = invite_dev(&t);
    let hooks = t.remote.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let dir = hooks.to_str().unwrap().replace('\\', "/");
    t.git()
        .run_ok(&t.remote, &["config", "core.hooksPath", &dir])
        .unwrap();
    std::fs::write(
        hooks.join("pre-receive"),
        "#!/bin/sh\nn=$(cat push-count 2>/dev/null || echo 0)\nn=$((n+1))\necho $n > push-count\n[ \"$n\" -le 1 ] && exit 0\nexit 1\n",
    )
    .unwrap();
    let r = cli_text(&t, "a", &["device", "invite-cancel", &dev]);
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("在本機撤銷") && r.stdout.contains("還無法確認其他電腦已得知"),
        "{}",
        r.stdout
    );
    assert!(
        !r.stdout.contains("其他電腦下次同步時會得知") && !r.stdout.contains("尚未撤銷"),
        "{}",
        r.stdout
    );
    std::fs::remove_dir_all(&hooks).unwrap();
    let s = t.ok("a", &["device", "sync"]);
    assert_eq!(s["published"], true);
    // 離線時先手動撤銷、再取消：取消尚未完成，但裝置已撤銷，不可說成尚未撤銷（r4 審查 H3）
    let dev = invite_dev(&t);
    let away = t.root.join("vault-away");
    std::fs::rename(&t.remote, &away).unwrap();
    assert_eq!(cli_text(&t, "a", &["device", "revoke", &dev]).code, 0);
    let r = cli_text(&t, "a", &["device", "invite-cancel", &dev]);
    std::fs::rename(&away, &t.remote).unwrap();
    assert_eq!(r.code, 0, "{}\n{}", r.stdout, r.stderr);
    assert!(
        r.stdout.contains("已登記取消") && r.stdout.contains("已在本機撤銷"),
        "{}",
        r.stdout
    );
    assert!(
        !r.stdout.contains("尚未撤銷") && !r.stdout.contains("device revoke"),
        "{}",
        r.stdout
    );
    // 本機紀錄還在不代表邀請包還在保管庫：不斷言（r5 審查 I2）
    assert!(!r.stdout.contains("尚未從保管庫移除"), "{}", r.stdout);
}
