//! M1 步驟 8：補齊驗收測試（G03、G06、G07、G08、G11、S05、S07、S10、T03、T05、T06、T08）。
//! 全部為合成 repo、執行時產生的測試金鑰、本機 bare storage。

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use amagi_crypto::{ObjectEntry, ObjectKind};
use amagi_journal::{Journal, OpState};
use amagi_storage_git::StoragePath;
use amagi_sync_core::*;
use common::*;

const P3: &str = "33333333-3333-4333-8333-333333333333";
const MARKER: &str = "SYNTHETIC-PLAINTEXT-MARKER-7f3a9c";

fn setup() -> (World, Dev, Dev) {
    let mut w = World::new();
    let a = w.device("a", &[P1, P2]);
    let b = w.device("b", &[P1, P2]);
    w.set_trust(&[&a, &b]);
    (w, a, b)
}

/// A 建立專案並首次發布；B 由空目錄還原。
fn bootstrap(w: &World, a: &Dev, b: &Dev) -> String {
    let ra = a.repo(P1);
    w.init_repo(&ra);
    w.commit(&ra, "README.md", b"synthetic project\n", "c1");
    let c2 = w.commit(&ra, "src/lib.rs", b"pub fn f() {}\n", "c2");
    assert!(matches!(
        w.run(a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published { generation: 1, .. }
    ));
    assert_eq!(
        w.run(b, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(c2.clone())
    );
    c2
}

fn head(w: &World, repo: &Path) -> String {
    w.g(repo, &["rev-parse", "HEAD"])
}

fn aref(w: &World, repo: &Path) -> Option<String> {
    w.try_g(
        repo,
        &["rev-parse", "--verify", "-q", "refs/remotes/amagi/main"],
    )
}

fn trust_gen(dev: &Dev, project: &str) -> Option<u64> {
    Journal::open(&dev.db())
        .unwrap()
        .trust(project)
        .unwrap()
        .map(|t| t.generation)
}

fn tmp_count(dev: &Dev) -> usize {
    std::fs::read_dir(dev.tmp()).unwrap().count()
}

fn path_str(p: &Path) -> String {
    p.to_str().unwrap().replace('\\', "/")
}

/// 工作區快照：HEAD、status、全部追蹤檔案的位元組（不含 .git）。
fn snapshot(w: &World, repo: &Path) -> (String, String, Vec<(String, Vec<u8>)>) {
    let files = w.g(repo, &["ls-files", "-z"]);
    let mut v: Vec<(String, Vec<u8>)> = files
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(|f| (f.to_string(), std::fs::read(repo.join(f)).unwrap()))
        .collect();
    v.sort();
    (head(w, repo), w.g(repo, &["status", "--porcelain"]), v)
}

// ───────────── G03、G11：origin／upstream 不影響判定、也不被寫入 ─────────────

#[test]
fn g03_g11_company_remotes_ignored_and_untouched() {
    let (w, a, b) = setup();
    let ra = a.repo(P1);
    w.init_repo(&ra);
    let c1 = w.commit(&ra, "README.md", b"r\n", "c1");

    // 模擬公司 origin 與個人 Gitea（upstream）：皆為本機 bare repo
    let origin = w.root.join("company-origin.git");
    let gitea = w.root.join("gitea.git");
    for r in [&origin, &gitea] {
        w.g(
            &w.root,
            &["init", "--bare", "-q", "-b", "main", r.to_str().unwrap()],
        );
    }
    w.g(&ra, &["remote", "add", "origin", &path_str(&origin)]);
    w.g(&ra, &["remote", "add", "upstream", &path_str(&gitea)]);
    w.g(&ra, &["config", "branch.main.remote", "origin"]);
    w.g(&ra, &["config", "branch.main.merge", "refs/heads/main"]);
    w.g(&ra, &["push", "-q", "origin", "main"]);
    // G03：c2 已推到 Gitea、未推 origin
    let c2 = w.commit(&ra, "a.txt", b"a\n", "c2");
    w.g(&ra, &["push", "-q", "upstream", "main"]);

    let remotes_snapshot = |w: &World| {
        (
            std::fs::read(ra.join(".git").join("config")).unwrap(),
            w.g(
                &ra,
                &[
                    "for-each-ref",
                    "--format=%(refname) %(objectname)",
                    "refs/remotes/origin/",
                    "refs/remotes/upstream/",
                ],
            ),
            w.g(
                &origin,
                &["for-each-ref", "--format=%(refname) %(objectname)"],
            ),
            w.g(
                &gitea,
                &["for-each-ref", "--format=%(refname) %(objectname)"],
            ),
        )
    };
    let initial = remotes_snapshot(&w);
    assert!(initial
        .1
        .contains(&format!("refs/remotes/origin/main {c1}")));
    assert!(initial
        .1
        .contains(&format!("refs/remotes/upstream/main {c2}")));

    // Amagi 依自身 refs：首次發布 c2（不因 origin 落後或 upstream 已有而跳過）
    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published { generation: 1, .. }
    ));
    let st = w.run(&a, P1, |e| e.status()).unwrap();
    assert_eq!(st.fetched.published.as_deref(), Some(c2.as_str()));
    assert_eq!(st.relation, Some(Relation::Equal));
    // G11（第一階段）：首次發布與 Status 前後不變（審查 m1-final r1 R1）
    assert_eq!(
        remotes_snapshot(&w),
        initial,
        "首次發布／Status 改動了公司 remote"
    );

    // 只推 origin 的新 commit，對 Amagi 而言仍是 ahead（此處為測試自己推 origin，故重取基準）
    let c3 = w.commit(&ra, "b.txt", b"b\n", "c3");
    w.g(&ra, &["push", "-q", "origin", "main"]);
    assert_eq!(
        w.run(&a, P1, |e| e.status()).unwrap().relation,
        Some(Relation::Ahead(1))
    );
    let before = remotes_snapshot(&w);
    w.run(&a, P1, |e| e.push(false)).unwrap();

    // B 還原：只得到 main 與 amagi ref，沒有任何 remote 設定
    assert_eq!(
        w.run(&b, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(c3.clone())
    );
    let rb = b.repo(P1);
    assert_eq!(w.g(&rb, &["remote"]), "");
    assert_eq!(
        w.g(&rb, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main\nrefs/remotes/amagi/main"
    );
    // B 推新版，A Pull（快轉）
    w.commit(&rb, "c.txt", b"c\n", "c4");
    w.run(&b, P1, |e| e.push(false)).unwrap();
    assert!(matches!(
        w.run(&a, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    w.run(&a, P1, |e| e.fetch()).unwrap();
    w.run(&a, P1, |e| e.recover()).unwrap();

    // G11（第二階段）：增量 Push／Pull／Fetch／Recover 前後，config 位元組、origin／upstream 追蹤 ref、兩個遠端皆不變
    assert_eq!(remotes_snapshot(&w), before);
    assert_eq!(
        w.g(&ra, &["config", "--get", "branch.main.remote"]),
        "origin"
    );
}

// ───────────── G06：刪檔、rename、binary、unicode、空格、特殊字元檔名 ─────────────

#[test]
fn g06_tree_edits_and_hostile_filenames_round_trip() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "gone.txt", b"to be deleted\n", "add gone");
    w.commit(&ra, "old name.txt", b"rename me\n", "add old");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.pull()).unwrap();

    // 刪檔與 rename（含中文、空格目錄）
    w.g(&ra, &["rm", "-q", "--", "gone.txt"]);
    std::fs::create_dir_all(ra.join("新 目錄")).unwrap();
    w.g(&ra, &["mv", "--", "old name.txt", "新 目錄/重新 命名.txt"]);
    w.commit_staged(&ra, "delete and rename");

    // binary（含 NUL、CRLF、非 UTF-8）
    let mut bin: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    bin.extend_from_slice(b"\r\n\0\xff\xfe");
    w.commit(&ra, "bin/資料 檔.bin", &bin, "binary");

    // shell／argv 特殊字元檔名（Windows 合法字元範圍內）
    let hostile = [
        "$(touch pwned1).txt",
        "`touch pwned2`.txt",
        "a;touch pwned3 & echo x.txt",
        "--upload-pack=touch pwned4",
        "-n",
        "'single' quote.txt",
        "%PATH% !x! ^caret.txt",
        "emoji 🚀 檔案.txt",
        "日本語ファイル.md",
    ];
    for (i, name) in hostile.iter().enumerate() {
        w.commit(&ra, name, format!("hostile {i}\n").as_bytes(), name);
    }
    let a_tip = head(&w, &ra);

    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: false,
            ..
        }
    ));
    assert!(matches!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));

    assert_eq!(head(&w, &rb), a_tip);
    assert_eq!(
        w.g(&rb, &["rev-parse", "HEAD^{tree}"]),
        w.g(&ra, &["rev-parse", "HEAD^{tree}"])
    );
    assert_eq!(w.g(&rb, &["status", "--porcelain"]), "");
    assert!(!rb.join("gone.txt").exists());
    assert!(!rb.join("old name.txt").exists());
    assert_eq!(
        std::fs::read(rb.join("新 目錄/重新 命名.txt")).unwrap(),
        b"rename me\n"
    );
    assert_eq!(std::fs::read(rb.join("bin/資料 檔.bin")).unwrap(), bin);
    for (i, name) in hostile.iter().enumerate() {
        assert_eq!(
            std::fs::read(rb.join(name)).unwrap(),
            format!("hostile {i}\n").as_bytes(),
            "{name}"
        );
    }
    // 工作區所有檔案位元組兩端一致
    assert_eq!(snapshot(&w, &ra).2, snapshot(&w, &rb).2);
    // 無命令注入副作用：任何可能的 cwd 都沒有 pwned* 檔案
    let cwd = std::env::current_dir().unwrap();
    for dir in [&cwd, &w.root, &ra, &rb, &a.dir, &b.dir] {
        for n in 1..=4 {
            assert!(!dir.join(format!("pwned{n}")).exists(), "{dir:?} pwned{n}");
        }
    }
    w.g(&rb, &["fsck", "--full", "--strict", "--no-progress"]);
}

// ───────────── G07：多分支、tag、不自動切分支 ─────────────

#[test]
fn g07_only_selected_branch_no_tags_no_branch_switch() {
    let (w, a, b) = setup();

    // 一個專案登記兩個分支：M2 起支援（D18；原為 M1 明確拒絕），引擎可建立
    Journal::open(&a.db())
        .unwrap()
        .add_project(P3, S, &a.repo(P3), &["main", "dev"])
        .unwrap();
    w.run(&a, P3, |_e| ());

    // 選定非預設分支 dev：只有 dev 被同步
    let p4 = "44444444-4444-4444-8444-444444444444";
    for d in [&a, &b] {
        Journal::open(&d.db())
            .unwrap()
            .add_project(p4, S, &d.repo(p4), &["dev"])
            .unwrap();
    }
    let ra = a.repo(p4);
    w.init_repo(&ra);
    let m1 = w.commit(&ra, "main.txt", b"main only\n", "main-1");
    w.g(&ra, &["checkout", "-q", "-b", "dev"]);
    let d1 = w.commit(&ra, "dev.txt", b"dev\n", "dev-1");
    w.g(&ra, &["checkout", "-q", "main"]);
    let m2 = w.commit(&ra, "main2.txt", b"main only 2\n", "main-2");
    w.g(&ra, &["checkout", "-q", "dev"]);
    // tag：輕量與附註，皆不得外流
    w.g(&ra, &["tag", "v-light", &d1]);
    assert!(w
        .try_g_id(
            &ra,
            &["tag", "-a", "v-annotated", "-m", "release note", &d1]
        )
        .is_some());
    let tag_obj = w.g(&ra, &["rev-parse", "v-annotated"]);
    w.g(&ra, &["tag", "v-main", &m2]);

    assert!(matches!(
        w.run(&a, p4, |e| e.push(false)).unwrap(),
        PushOutcome::Published { generation: 1, .. }
    ));
    let rb = b.repo(p4);
    assert_eq!(
        w.run(&b, p4, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(d1.clone())
    );
    assert_eq!(
        w.g(&rb, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/dev\nrefs/remotes/amagi/dev"
    );
    assert_eq!(w.g(&rb, &["symbolic-ref", "HEAD"]), "refs/heads/dev");
    assert_eq!(w.g(&rb, &["tag", "-l"]), "");
    // dev 的祖先 main-1 會在，但 main-2 與附註 tag 物件不在
    assert!(w.try_g(&rb, &["cat-file", "-e", &m1]).is_some());
    assert!(w.try_g(&rb, &["cat-file", "-e", &m2]).is_none());
    assert!(w.try_g(&rb, &["cat-file", "-e", &tag_obj]).is_none());

    // 不自動切分支：B 在別的分支時 Pull 不切換。
    // D18 決定 8：非 checkout 的選定分支改以「安全 ref ＋ 帶舊值的 update-ref」快轉（原為 RefusedNotOnBranch、dev 不動）
    w.g(&rb, &["checkout", "-q", "-b", "feature"]);
    let d2 = w.commit(&ra, "dev2.txt", b"dev2\n", "dev-2");
    w.run(&a, p4, |e| e.push(false)).unwrap();
    assert_eq!(
        w.run(&b, p4, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded {
            from: d1.clone(),
            to: d2.clone()
        }
    );
    assert_eq!(w.g(&rb, &["symbolic-ref", "HEAD"]), "refs/heads/feature");
    assert_eq!(w.g(&rb, &["rev-parse", "refs/heads/dev"]), d2);
    assert_eq!(w.g(&rb, &["rev-parse", "refs/amagi/safety/dev"]), d1);
    assert_eq!(w.g(&rb, &["rev-parse", "refs/remotes/amagi/dev"]), d2);
}

// ───────────── G08：missing prerequisite ─────────────

#[test]
fn g08_missing_prerequisite_fails_safely() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "g2.txt", b"g2\n", "g2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.pull()).unwrap();
    assert_eq!(trust_gen(&b, P1), Some(2));

    // A 有、B 沒有的 commit（未同步的分支）
    w.g(&ra, &["checkout", "-q", "-b", "unsynced"]);
    let z = w.commit(&ra, "z.txt", b"z\n", "z");
    let z2 = w.commit(&ra, "z2.txt", b"z2\n", "z2");
    w.g(&ra, &["checkout", "-q", "main"]);

    // 合法簽章、結構正確的第 3 代：最後一個增量物件的 prerequisite 是 B 沒有的 z
    let (cur, digest) = w.current_manifest(&a, &[&a, &b], P1);
    let mut next = cur.clone();
    next.generation = 3;
    next.previous_manifest_digest = Some(digest);
    next.operation_id = uuid::Uuid::new_v4().to_string();
    let recipients = cur.objects.last().unwrap().recipients.clone();
    next.objects.push(ObjectEntry {
        object_id: uuid::Uuid::new_v4().simple().to_string(),
        kind: ObjectKind::Incremental,
        ciphertext_sha256: "ab".repeat(32),
        ciphertext_len: 100,
        plaintext_sha256: "cd".repeat(32),
        plaintext_len: 80,
        prerequisites: vec![z.clone()],
        refs: [("refs/heads/main".to_string(), z2.clone())].into(),
        recipients,
    });
    next.target_refs = [("refs/heads/main".to_string(), z2.clone())].into();
    let bytes = w.seal_manifest(&a, &next, &[&a, &b]);
    w.forge_storage(&[(&StoragePath::manifest(P1).unwrap(), Some(&bytes))]);

    let before = snapshot(&w, &rb);
    let aref_before = aref(&w, &rb);
    for label in ["fetch", "pull"] {
        let r = if label == "fetch" {
            w.run(&b, P1, |e| e.fetch()).map(|_| ())
        } else {
            w.run(&b, P1, |e| e.pull()).map(|_| ())
        };
        match r {
            Err(SyncError::MissingPrerequisite(p)) => assert_eq!(p, z, "{label}"),
            other => panic!("{label} 應為 MissingPrerequisite：{other:?}"),
        }
        assert_eq!(snapshot(&w, &rb), before, "{label}");
        assert_eq!(aref(&w, &rb), aref_before, "{label}");
        assert_eq!(trust_gen(&b, P1), Some(2), "{label} 信任點不得前進");
        assert_eq!(tmp_count(&b), 0, "{label}");
        assert!(w.try_g(&rb, &["cat-file", "-e", &z2]).is_none());
    }
}

// ───────────── T06：storage 物件被刪 ─────────────

#[test]
fn t06_deleted_storage_object_reports_and_keeps_local() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let a_tip = w.commit(&ra, "t6.txt", b"t6\n", "t6");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    let obj = StoragePath::object(P1, &m.objects.last().unwrap().object_id).unwrap();
    let original = w.remote_file(&obj);
    w.forge_storage(&[(&obj, None)]);

    let before = snapshot(&w, &rb);
    match w.run(&b, P1, |e| e.pull()) {
        Err(SyncError::TrustedStateMissing(m)) => assert!(m.contains("物件"), "{m}"),
        other => panic!("應回報物件缺失：{other:?}"),
    }
    assert_eq!(snapshot(&w, &rb), before);
    assert_eq!(trust_gen(&b, P1), Some(1));
    // A 本機不受影響，也不會因此重新發布。
    // A 已擁有全部 commit，Fetch 會略過缺失物件（不下載即不需要）——storage 損壞只在需要該物件的裝置上才會被發現
    assert_eq!(head(&w, &ra), a_tip);
    let remote_before = w.remote_head();
    assert_eq!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::NothingToPush
    );
    assert_eq!(w.remote_head(), remote_before);

    // 物件補回後恢復正常
    w.forge_storage(&[(&obj, Some(&original))]);
    assert!(matches!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(head(&w, &rb), a_tip);
}

// ───────────── S05：storage 全歷史掃描 ─────────────

#[test]
fn s05_storage_history_has_no_plaintext_or_secrets() {
    let (w, a, b) = setup();
    let ra = a.repo(P1);
    w.init_repo(&ra);
    w.commit(&ra, "README.md", format!("{MARKER}\n").as_bytes(), "c1");
    w.commit(&ra, "機密/設定 檔.txt", MARKER.as_bytes(), MARKER);
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.restore_new()).unwrap();
    let rb = b.repo(P1);
    w.commit(
        &rb,
        "b.txt",
        format!("from b {MARKER}\n").as_bytes(),
        MARKER,
    );
    w.run(&b, P1, |e| e.push(false)).unwrap();
    // 第二個專案
    let r2 = a.repo(P2);
    w.init_repo(&r2);
    w.commit(&r2, "p2.txt", MARKER.as_bytes(), "p2");
    w.run(&a, P2, |e| e.push(false)).unwrap();

    let commits = w.g(&w.remote, &["rev-list", "--all"]);
    let commits: Vec<&str> = commits.lines().collect();
    assert_eq!(commits.len(), 3);
    let mut blobs = BTreeSet::new();
    let mut paths = BTreeSet::new();
    for c in &commits {
        // commit 外層：通用身份與訊息
        let meta = w.g(
            &w.remote,
            &["log", "-1", "--format=%an <%ae>|%cn <%ce>|%B", c],
        );
        assert_eq!(
            meta.trim(),
            "amagi-sync <sync@amagi.invalid>|amagi-sync <sync@amagi.invalid>|amagi-sync: publish",
            "{c}"
        );
        for line in w.g(&w.remote, &["ls-tree", "-r", c]).lines() {
            let (meta, path) = line.split_once('\t').unwrap();
            let sha = meta.split_whitespace().nth(2).unwrap().to_string();
            blobs.insert(sha);
            paths.insert(path.to_string());
        }
    }
    assert!(blobs.len() >= 5, "{blobs:?}");
    for p in &paths {
        assert!(p.starts_with("projects/"), "{p}");
        assert!(p.ends_with(".age"), "{p}");
    }

    let forbidden: Vec<Vec<u8>> = [
        MARKER.to_string(),
        "README.md".into(),
        "機密".into(),
        "refs/heads".into(),
        "# v2 git bundle".into(),
        "AGE-SECRET-KEY".into(),
        "amagi-test".into(),
        "repo-1111".into(),
        path_str(&ra),
        a.secret.device_id().to_string(),
        b.secret.device_id().to_string(),
    ]
    .into_iter()
    .map(String::into_bytes)
    .collect();
    for sha in &blobs {
        let o = w.git().run(&w.remote, &["cat-file", "blob", sha]).unwrap();
        assert!(o.success());
        assert!(
            o.stdout.starts_with(b"age-encryption.org/v1\n"),
            "{sha} 不是 age 密文"
        );
        for f in &forbidden {
            assert!(
                !o.stdout.windows(f.len()).any(|win| win == f.as_slice()),
                "{sha} 含 {:?}",
                String::from_utf8_lossy(f)
            );
        }
    }
    w.g(&w.remote, &["fsck", "--full", "--strict", "--no-progress"]);
}

// ───────────── S07：暫存清理與 crash recovery ─────────────

#[test]
fn s07_recover_cleans_crash_leftovers_only() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    let tip = head(&w, &ra);

    // 模擬崩潰殘留：明文暫存檔、專案 repo 與鏡像的一次性 ref
    let leftovers: Vec<PathBuf> = ["amagi-tmp-pull-deadbeef", "amagi-tmp-push-cafebabe"]
        .iter()
        .map(|n| a.tmp().join(n))
        .collect();
    for p in &leftovers {
        std::fs::write(p, MARKER).unwrap();
    }
    let keep = a.tmp().join("user-note.txt");
    std::fs::write(&keep, b"not ours").unwrap();
    w.g(&ra, &["update-ref", "refs/amagi/incoming/crashed", &tip]);
    let storage_head = w.storage_head_of(&a).unwrap();
    let mirror = a.mirror();
    w.g(
        &a.dir,
        &[
            "--git-dir",
            mirror.to_str().unwrap(),
            "update-ref",
            "refs/amagi/incoming/crashed",
            &storage_head,
        ],
    );
    let before = snapshot(&w, &ra);

    assert_eq!(w.run(&a, P1, |e| e.recover()).unwrap(), vec![]);
    for p in &leftovers {
        assert!(!p.exists(), "{p:?} 應被清除");
    }
    assert!(keep.exists(), "不屬於本程式的檔案不得刪除");
    assert_eq!(
        w.g(&ra, &["for-each-ref", "refs/amagi/incoming/"]),
        "",
        "專案 repo 一次性 ref"
    );
    assert_eq!(
        w.g(
            &a.dir,
            &[
                "--git-dir",
                mirror.to_str().unwrap(),
                "for-each-ref",
                "refs/amagi/incoming/"
            ]
        ),
        "",
        "鏡像一次性 ref"
    );
    // 工作區、分支、信任點不受清理影響
    assert_eq!(snapshot(&w, &ra), before);
    assert_eq!(trust_gen(&a, P1), Some(1));

    // 明文只出現在 tmp_dir：同步後專案 repo 與鏡像內沒有暫存檔名
    w.commit(&ra, "s7.txt", b"s7\n", "s7");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.pull()).unwrap();
    for root in [&ra, &b.repo(P1), &a.mirror(), &b.mirror()] {
        assert!(!contains_temp_name(root), "{root:?}");
    }
    assert_eq!(tmp_count(&b), 0);
}

fn contains_temp_name(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        e.file_name().to_string_lossy().starts_with("amagi-tmp-")
            || (e.file_type().unwrap().is_dir() && contains_temp_name(&e.path()))
    })
}

// ───────────── S10：未授權（未登記）專案 ─────────────

#[test]
fn s10_unregistered_project_and_untrusted_device_are_refused() {
    let (mut w, a, b) = setup();
    match w.engine_new_err(&a, P3) {
        SyncError::NotRegistered(m) => assert!(m.contains(P3), "{m}"),
        other => panic!("{other:?}"),
    }
    // 本裝置不在可信集合
    w.set_trust(&[&b]);
    match w.engine_new_err(&a, P1) {
        SyncError::Unsupported(m) => assert!(m.contains("可信"), "{m}"),
        other => panic!("{other:?}"),
    }
}

// ───────────── T03（部分）：發布前遠端不可達（非傳輸途中斷線） ─────────────

#[test]
fn t03_remote_unreachable_before_publish_leaves_no_half_publish() {
    let (w, a, b) = setup();
    let c2 = bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let new_tip = w.commit(&ra, "t3.txt", b"t3\n", "t3");
    let remote_before = w.remote_head();
    let commits_before = w.remote_commits();

    // 計畫完成、推送前遠端變得不可達（模擬網路中斷）
    let (online, offline) = (w.remote.clone(), w.root.join("storage-offline.git"));
    let (from, to) = (online.clone(), offline.clone());
    let r = w.run(&a, P1, move |e| {
        e.set_before_publish(Box::new(move || {
            std::fs::rename(&from, &to).map_err(|e| e.to_string())
        }));
        e.push(false)
    });
    let op_id = match r {
        Err(SyncError::PublishUnknown { operation_id, .. }) => operation_id,
        other => panic!("應為 PublishUnknown：{other:?}"),
    };
    let op = Journal::open(&a.db())
        .unwrap()
        .operation(&op_id)
        .unwrap()
        .unwrap();
    assert_eq!(op.state, OpState::Unknown);
    assert!(op.planned_commit.is_some());
    assert_eq!(tmp_count(&a), 0);

    // 網路恢復：遠端沒有半發布，舊版本完整可用
    std::fs::rename(&offline, &online).unwrap();
    assert_eq!(w.remote_head(), remote_before);
    assert_eq!(w.remote_commits(), commits_before);
    assert_eq!(w.run(&b, P1, |e| e.pull()).unwrap(), PullOutcome::UpToDate);
    assert_eq!(head(&w, &rb), c2);

    // 恢復查證：遠端不含 planned commit → 定案為未發布
    let rec = w.run(&a, P1, |e| e.recover()).unwrap();
    assert_eq!(
        rec,
        vec![Recovered {
            operation_id: op_id.clone(),
            state: OpState::Failed
        }]
    );
    assert!(Journal::open(&a.db())
        .unwrap()
        .unfinished_ops()
        .unwrap()
        .is_empty());

    // 重推成功，B 快轉
    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            generation: 2,
            attempts: 1,
            ..
        }
    ));
    assert!(matches!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(head(&w, &rb), new_tip);
}

// ───────────── T05：大小上限預檢 ─────────────

/// 不可壓縮的合成位元組（xorshift）。
fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

#[test]
fn t05_oversized_bundle_stops_before_publish() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    w.commit(&ra, "big.bin", &noise(256 * 1024, 42), "big");
    let remote_before = w.remote_head();
    let commits_before = w.remote_commits();

    let r = w.run_cfg(
        &a,
        P1,
        |c| c.max_bundle_bytes = 64 * 1024,
        |e| e.push(false),
    );
    match r {
        Err(SyncError::Unsupported(m)) => assert!(m.contains("T05"), "{m}"),
        other => panic!("應在預檢停止：{other:?}"),
    }
    assert_eq!(w.remote_head(), remote_before);
    assert_eq!(w.remote_commits(), commits_before);
    assert_eq!(tmp_count(&a), 0, "超限的 bundle 暫存須清除");
    let j = Journal::open(&a.db()).unwrap();
    assert!(j.unfinished_ops().unwrap().is_empty());
    // history 為新到舊
    let last = j.history(P1).unwrap().into_iter().next().unwrap();
    assert_eq!(last.state, OpState::Failed);
    assert!(last.planned_commit.is_none(), "未進入發布階段");
    drop(j);
    assert_eq!(trust_gen(&a, P1), Some(1));

    // 預設上限下可正常發布
    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published { .. }
    ));
}

// ───────────── T08：離線 ─────────────

#[test]
fn t08_offline_never_reports_remote_state() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "t8.txt", b"t8\n", "t8");
    w.run(&a, P1, |e| e.push(false)).unwrap();

    let offline = w.root.join("storage-offline.git");
    std::fs::rename(&w.remote, &offline).unwrap();
    let before = snapshot(&w, &rb);
    let aref_before = aref(&w, &rb);
    let storage_before = Journal::open(&b.db())
        .unwrap()
        .storage(S)
        .unwrap()
        .unwrap()
        .last_verified_head;

    // 離線：status／fetch／pull 一律報錯，不得回報「已是最新」或任何遠端關係
    // 且須回報為連線（storage）錯誤，不得誤報成「信任狀態缺失」等竄改類錯誤
    let offline_err = |r: Result<(), SyncError>, label: &str| match r {
        Err(SyncError::Storage(_)) => {}
        other => panic!("{label} 離線應回報 storage 連線錯誤：{other:?}"),
    };
    offline_err(w.run(&b, P1, |e| e.status()).map(|_| ()), "status");
    offline_err(w.run(&b, P1, |e| e.fetch()).map(|_| ()), "fetch");
    offline_err(w.run(&b, P1, |e| e.pull()).map(|_| ()), "pull");
    assert_eq!(snapshot(&w, &rb), before);
    assert_eq!(aref(&w, &rb), aref_before);
    assert_eq!(trust_gen(&b, P1), Some(1));
    assert_eq!(
        Journal::open(&b.db())
            .unwrap()
            .storage(S)
            .unwrap()
            .unwrap()
            .last_verified_head,
        storage_before
    );

    // 恢復連線後才看到新版本
    std::fs::rename(&offline, &w.remote).unwrap();
    assert_eq!(
        w.run(&b, P1, |e| e.status()).unwrap().relation,
        Some(Relation::Behind(1))
    );
}

// ───────────── G05、G09、G10 其餘子情境（審查 m1-final r1 R2） ─────────────

#[test]
fn g05_staged_changes_are_kept_and_not_published() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let c3 = w.commit(&ra, "c3.txt", b"c3\n", "c3");
    // 只 stage、不 commit
    std::fs::write(ra.join("staged.txt"), b"staged only\n").unwrap();
    w.g(&ra, &["add", "--", "staged.txt"]);
    assert_eq!(w.g(&ra, &["status", "--porcelain"]), "A  staged.txt");
    // index 內容（mode／blob OID／stage）＋相關工作檔位元組；不比對 index 原始位元組（stat cache 會合法更新）
    let index_of = |repo: &Path, file: &str| {
        (
            w.g(repo, &["ls-files", "--stage"]),
            w.g(repo, &["status", "--porcelain"]),
            std::fs::read(repo.join(file)).unwrap(),
        )
    };
    let a_index = index_of(&ra, "staged.txt");
    assert!(
        a_index.0.contains("\tstaged.txt"),
        "夾具：staged.txt 應在 index"
    );
    assert_eq!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::RefusedDirty
    );
    assert_eq!(index_of(&ra, "staged.txt"), a_index, "拒絕後 index 須不變");
    // 明確確認後只同步已提交內容；index 保留
    assert!(matches!(
        w.run(&a, P1, |e| e.push(true)).unwrap(),
        PushOutcome::Published { .. }
    ));
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    assert_eq!(m.target_refs["refs/heads/main"], c3);
    assert_eq!(index_of(&ra, "staged.txt"), a_index, "發布後 index 須不變");
    assert_eq!(head(&w, &ra), c3);
    assert!(
        w.try_g(&ra, &["cat-file", "-e", &format!("{c3}:staged.txt")])
            .is_none(),
        "已發布的 commit 不得含 staged 檔"
    );

    // Pull：staged 變更時拒絕，index、工作檔與 HEAD 不動
    std::fs::write(rb.join("README.md"), b"staged edit\n").unwrap();
    w.g(&rb, &["add", "--", "README.md"]);
    let before = head(&w, &rb);
    let b_index = index_of(&rb, "README.md");
    assert_eq!(b_index.1, "M  README.md");
    assert_eq!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::RefusedDirty
    );
    assert_eq!(head(&w, &rb), before);
    assert_eq!(
        index_of(&rb, "README.md"),
        b_index,
        "Pull 拒絕後 index 須不變"
    );
    assert_eq!(aref(&w, &rb).as_deref(), Some(c3.as_str()));
}

#[test]
fn g09_partial_clone_is_refused() {
    let (w, a, _b) = setup();
    let src = a.dir.join("partial-src");
    w.init_repo(&src);
    w.commit(&src, "f.txt", b"blob\n", "c1");
    w.g(&src, &["config", "uploadpack.allowFilter", "true"]);
    // 目錄名含空白與中文：alternates 路徑會經 Git 引號處理
    let partial = a.dir.join("partial 空格");
    let url = format!("file://{}", path_str(&src));
    w.g(
        &a.dir,
        &[
            "clone",
            "-q",
            // git-adapter 強制 GIT_NO_LAZY_FETCH，checkout 無法延遲抓 blob；不 checkout，仍為真正的 partial clone
            "--no-checkout",
            "--filter=blob:none",
            &url,
            partial.to_str().unwrap(),
        ],
    );
    assert!(
        w.try_g(&partial, &["config", "--get", "remote.origin.promisor"])
            .is_some(),
        "夾具：應為 partial clone"
    );
    let p5 = "55555555-5555-4555-8555-555555555555";
    Journal::open(&a.db())
        .unwrap()
        .add_project(p5, S, &partial, &["main"])
        .unwrap();
    let remote_before = w.remote_head();
    for label in ["push", "pull"] {
        let r = if label == "push" {
            w.run(&a, p5, |e| e.push(false)).map(|_| ())
        } else {
            w.run(&a, p5, |e| e.pull()).map(|_| ())
        };
        match r {
            Err(SyncError::Unsupported(m)) => assert!(m.contains("partial"), "{label}：{m}"),
            other => panic!("{label} 應為 Unsupported：{other:?}"),
        }
    }
    // 設定被移除後，仍以 .promisor pack 檔認出
    w.g(&partial, &["config", "--unset", "remote.origin.promisor"]);
    match w.run(&a, p5, |e| e.push(false)) {
        Err(SyncError::Unsupported(m)) => assert!(m.contains("partial"), "{m}"),
        other => panic!("移除 promisor 設定後仍應拒絕：{other:?}"),
    }
    assert_eq!(w.remote_head(), remote_before);

    // 沒有 .promisor pack、只有設定：兩種設定各自都須認出
    let p6 = "66666666-6666-4666-8666-666666666666";
    let plain = a.dir.join("promisor-config-only");
    w.init_repo(&plain);
    w.commit(&plain, "f.txt", b"f\n", "c1");
    Journal::open(&a.db())
        .unwrap()
        .add_project(p6, S, &plain, &["main"])
        .unwrap();
    for (key, val) in [
        ("remote.origin.promisor", "true"),
        ("extensions.partialClone", "origin"),
    ] {
        w.g(&plain, &["config", key, val]);
        match w.run(&a, p6, |e| e.push(false)) {
            Err(SyncError::Unsupported(m)) => assert!(m.contains("partial"), "{key}：{m}"),
            other => panic!("{key} 應拒絕：{other:?}"),
        }
        w.g(&plain, &["config", "--unset", key]);
    }
    assert_eq!(w.remote_head(), remote_before);

    // alternates（審查 m1-final r2 R2-1）：借用 partial repo 物件庫的 shared clone 本身沒有 promisor 設定／pack，仍須拒絕
    let p7 = "77777777-7777-4777-8777-777777777777";
    let borrower = a.dir.join("borrower-of-partial");
    w.g(
        &a.dir,
        &[
            "clone",
            "-q",
            "--shared",
            "--no-checkout",
            partial.to_str().unwrap(),
            borrower.to_str().unwrap(),
        ],
    );
    assert!(
        borrower.join(".git/objects/info/alternates").exists(),
        "夾具：應有 alternates"
    );
    assert!(w
        .try_g(&borrower, &["config", "--get", "remote.origin.promisor"])
        .is_none());
    Journal::open(&a.db())
        .unwrap()
        .add_project(p7, S, &borrower, &["main"])
        .unwrap();
    match w.run(&a, p7, |e| e.push(true)) {
        Err(SyncError::Unsupported(m)) => assert!(m.contains("partial"), "{m}"),
        other => panic!("借用 partial 物件庫應拒絕：{other:?}"),
    }
    assert_eq!(w.remote_head(), remote_before);

    // 對照：借用完整 repo 物件庫的 shared clone 不得被誤擋
    let p8 = "88888888-8888-4888-8888-888888888888";
    let full_borrower = a.dir.join("borrower of full");
    w.g(
        &a.dir,
        &[
            "clone",
            "-q",
            "--shared",
            plain.to_str().unwrap(),
            full_borrower.to_str().unwrap(),
        ],
    );
    assert!(full_borrower.join(".git/objects/info/alternates").exists());
    Journal::open(&a.db())
        .unwrap()
        .add_project(p8, S, &full_borrower, &["main"])
        .unwrap();
    assert!(matches!(
        w.run(&a, p8, |e| e.push(false)).unwrap(),
        PushOutcome::Published { generation: 1, .. }
    ));
}

#[test]
fn g10_rebase_in_progress_is_refused() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    // 製造衝突：side 與 main 改同一檔
    w.g(&ra, &["checkout", "-q", "-b", "side"]);
    w.commit(&ra, "README.md", b"side\n", "side");
    w.g(&ra, &["checkout", "-q", "main"]);
    w.commit(&ra, "README.md", b"main\n", "main");
    w.g(&ra, &["checkout", "-q", "side"]);

    for (mode, dir) in [("--merge", "rebase-merge"), ("--apply", "rebase-apply")] {
        assert!(
            w.try_g_id(&ra, &["rebase", mode, "main"]).is_none(),
            "夾具：{mode} 應衝突"
        );
        assert!(ra.join(".git").join(dir).exists(), "夾具：應有 .git/{dir}");
        let snap = (
            w.g(&ra, &["rev-parse", "HEAD"]),
            w.g(&ra, &["rev-parse", "refs/heads/main"]),
            w.g(&ra, &["rev-parse", "refs/heads/side"]),
        );
        let remote_before = w.remote_head();
        for label in ["push", "pull"] {
            let r = if label == "push" {
                w.run(&a, P1, |e| e.push(false)).map(|_| ())
            } else {
                w.run(&a, P1, |e| e.pull()).map(|_| ())
            };
            match r {
                Err(SyncError::Unsupported(m)) => {
                    assert!(m.contains("rebase"), "{mode} {label}：{m}")
                }
                other => panic!("{mode} {label} 應為 Unsupported：{other:?}"),
            }
        }
        assert_eq!(
            (
                w.g(&ra, &["rev-parse", "HEAD"]),
                w.g(&ra, &["rev-parse", "refs/heads/main"]),
                w.g(&ra, &["rev-parse", "refs/heads/side"]),
            ),
            snap,
            "{mode}"
        );
        assert!(ra.join(".git").join(dir).exists(), "{mode} 原狀態須保留");
        assert_eq!(w.remote_head(), remote_before);
        w.g(&ra, &["rebase", "--abort"]);
    }
}
