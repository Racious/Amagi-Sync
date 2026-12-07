//! M2 步驟 2：多分支 allowlist 與選定 tag（G07、D18）。
//! 全部為合成 repo、執行時產生的測試金鑰、本機 bare storage。

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use amagi_crypto::{ObjectEntry, ObjectKind};
use amagi_journal::Journal;
use amagi_storage_git::StoragePath;
use amagi_sync_core::*;
use common::*;

const MAIN: &str = "refs/heads/main";
const DEV: &str = "refs/heads/dev";

/// 兩台裝置，P1 以指定 allowlist 登記（repo 路徑尚未建立）。
fn setup(branches: &[&str], tags: &[&str]) -> (World, Dev, Dev) {
    let mut w = World::new();
    let a = w.device("a", &[]);
    let b = w.device("b", &[]);
    register(&a, branches, tags);
    register(&b, branches, tags);
    w.set_trust(&[&a, &b]);
    (w, a, b)
}

fn register(d: &Dev, branches: &[&str], tags: &[&str]) {
    Journal::open(&d.db())
        .unwrap()
        .add_project_refs(P1, S, &d.repo(P1), branches, tags)
        .unwrap();
}

struct Boot {
    c1: String,
    c2: String,
    d1: String,
}

/// A：main（c1 → c2）、dev（自 c2 起 d1），首次發布；B 以 main 為 checkout 由空目錄還原。
fn boot(w: &World, a: &Dev, b: &Dev) -> Boot {
    let ra = a.repo(P1);
    w.init_repo(&ra);
    let c1 = w.commit(&ra, "README.md", b"synthetic multi\n", "c1");
    let c2 = w.commit(&ra, "src/lib.rs", b"pub fn f() {}\n", "c2");
    w.g(&ra, &["checkout", "-q", "-b", "dev"]);
    let d1 = w.commit(&ra, "dev.txt", b"dev 1\n", "d1");
    w.g(&ra, &["checkout", "-q", "main"]);
    let r = w.run(a, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 1,
                checkpoint: true,
                ..
            }
        ),
        "{r:?}"
    );
    assert_eq!(
        w.run(b, P1, |e| e.restore_new_on("main")).unwrap(),
        PullOutcome::Initialized(c2.clone())
    );
    Boot { c1, c2, d1 }
}

/// 切到 `branch`（不存在則建立）提交一次，再切回原分支。回傳新 commit。
fn commit_on(w: &World, repo: &Path, branch: &str, file: &str, msg: &str) -> String {
    let exists = w
        .try_g(
            repo,
            &[
                "rev-parse",
                "--verify",
                "-q",
                &format!("refs/heads/{branch}"),
            ],
        )
        .is_some();
    if exists {
        w.g(repo, &["checkout", "-q", branch]);
    } else {
        w.g(repo, &["checkout", "-q", "-b", branch]);
    }
    let c = w.commit(repo, file, format!("{msg}\n").as_bytes(), msg);
    w.g(repo, &["checkout", "-q", "-"]);
    c
}

/// ref 的原始值（tag 物件不剝殼）。
fn rp(w: &World, repo: &Path, r: &str) -> Option<String> {
    w.try_g(repo, &["rev-parse", "--verify", "-q", r])
}

fn all_refs(w: &World, repo: &Path) -> String {
    w.g(repo, &["for-each-ref", "--format=%(refname) %(objectname)"])
}

fn trust_gen(dev: &Dev) -> Option<u64> {
    Journal::open(&dev.db())
        .unwrap()
        .trust(P1)
        .unwrap()
        .map(|t| t.generation)
}

fn target(w: &World, a: &Dev, b: &Dev) -> BTreeMap<String, String> {
    w.current_manifest(a, &[a, b], P1).0.target_refs
}

fn push_res<'r>(r: &'r PushReport, name: &str) -> &'r RefPushResult {
    &r.refs
        .iter()
        .find(|x| x.name == name)
        .unwrap_or_else(|| panic!("缺少 {name}：{r:?}"))
        .result
}

fn pull_res<'r>(r: &'r PullReport, name: &str) -> &'r RefPullResult {
    &r.refs
        .iter()
        .find(|x| x.name == name)
        .unwrap_or_else(|| panic!("缺少 {name}：{r:?}"))
        .result
}

fn s(x: &str) -> String {
    x.to_string()
}

/// 以 `signer` 偽造一份「合法簽章」的下一代 checkpoint manifest：物件鏈只有一個 Full 物件，
/// refs 與 `target_refs` 一致（只用來測接收端的跨代 ref 規則，物件內容不會被讀到）。
fn forge_checkpoint(
    w: &World,
    signer: &Dev,
    readers: &[&Dev],
    edit: impl FnOnce(&mut BTreeMap<String, String>),
) {
    let (cur, digest) = w.current_manifest(signer, readers, P1);
    let mut next = cur.clone();
    next.generation += 1;
    next.previous_manifest_digest = Some(digest);
    next.operation_id = uuid::Uuid::new_v4().to_string();
    edit(&mut next.target_refs);
    next.objects = vec![ObjectEntry {
        object_id: uuid::Uuid::new_v4().simple().to_string(),
        kind: ObjectKind::Full,
        ciphertext_sha256: "ab".repeat(32),
        ciphertext_len: 100,
        plaintext_sha256: "cd".repeat(32),
        plaintext_len: 80,
        prerequisites: vec![],
        refs: next.target_refs.clone(),
        recipients: cur.objects.last().unwrap().recipients.clone(),
    }];
    let bytes = w.seal_manifest(signer, &next, readers);
    w.forge_storage(&[(&StoragePath::manifest(P1).unwrap(), Some(&bytes))]);
}

// ───────────── 1. 首次發布兩分支、新機還原；未選 ref 不外流 ─────────────

#[test]
fn g07_two_branches_first_publish_and_restore_without_leaking_unselected() {
    let (w, a, b) = setup(&["main", "dev"], &["v1"]);
    let ra = a.repo(P1);
    w.init_repo(&ra);
    w.commit(&ra, "README.md", b"r\n", "c1");
    let c2 = w.commit(&ra, "b.txt", b"b\n", "c2");
    w.g(&ra, &["checkout", "-q", "-b", "dev"]);
    let d1 = w.commit(&ra, "dev.txt", b"dev\n", "d1");
    w.g(&ra, &["checkout", "-q", "-b", "secret"]);
    let s1 = w.commit(&ra, "secret.txt", b"SYNTHETIC-UNSELECTED\n", "s1");
    assert!(w
        .try_g_id(&ra, &["tag", "-a", "v-secret", "-m", "private", &s1])
        .is_some());
    let secret_tag = w.g(&ra, &["rev-parse", "v-secret"]);
    w.g(&ra, &["tag", "v-hidden", &c2]);
    w.g(&ra, &["checkout", "-q", "main"]);

    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 1,
                checkpoint: true,
                attempts: 1
            }
        ),
        "{r:?}"
    );
    assert_eq!(
        push_res(&r, MAIN),
        &RefPushResult::Published {
            from: None,
            to: c2.clone()
        }
    );
    assert_eq!(
        push_res(&r, DEV),
        &RefPushResult::Published {
            from: None,
            to: d1.clone()
        }
    );
    assert_eq!(push_res(&r, "refs/tags/v1"), &RefPushResult::NotPresent);
    assert_eq!(
        target(&w, &a, &b),
        BTreeMap::from([(s(MAIN), c2.clone()), (s(DEV), d1.clone())])
    );

    let rb = b.repo(P1);
    assert_eq!(
        w.run(&b, P1, |e| e.restore_new_on("main")).unwrap(),
        PullOutcome::Initialized(c2.clone())
    );
    assert_eq!(w.g(&rb, &["symbolic-ref", "HEAD"]), MAIN);
    assert_eq!(rp(&w, &rb, MAIN).as_deref(), Some(c2.as_str()));
    assert_eq!(rp(&w, &rb, DEV).as_deref(), Some(d1.as_str()));
    assert_eq!(
        w.g(&rb, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/dev\nrefs/heads/main\nrefs/remotes/amagi/dev\nrefs/remotes/amagi/main"
    );
    assert_eq!(w.g(&rb, &["tag", "-l"]), "");
    assert!(w.try_g(&rb, &["cat-file", "-e", &s1]).is_none());
    assert!(w.try_g(&rb, &["cat-file", "-e", &secret_tag]).is_none());
    // 還原後 allowlist 含 manifest 的全部 ref（與既有登記合併）
    let p = Journal::open(&b.db())
        .unwrap()
        .project(P1)
        .unwrap()
        .unwrap();
    assert_eq!(p.branches, vec![s("dev"), s("main")]);
    assert_eq!(p.tags, vec![s("v1")]);
}

// ───────────── 2. 逐分支獨立：behind 的略過、ahead 的發布 ─────────────

#[test]
fn g07_branches_are_independent_behind_skipped_ahead_published() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let m2 = w.commit(&ra, "m2.txt", b"m2\n", "m2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let dv2 = commit_on(&w, &rb, "dev", "dv2.txt", "dv2");

    let r = w.run(&b, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 3,
                checkpoint: false,
                ..
            }
        ),
        "{r:?}"
    );
    assert_eq!(push_res(&r, MAIN), &RefPushResult::Behind(1));
    assert_eq!(
        push_res(&r, DEV),
        &RefPushResult::Published {
            from: Some(k.d1.clone()),
            to: dv2.clone()
        }
    );
    // main 的已發布 tip 維持 A 的版本
    assert_eq!(
        target(&w, &a, &b),
        BTreeMap::from([(s(MAIN), m2.clone()), (s(DEV), dv2.clone())])
    );
    // 逐 ref 狀態
    let st = w.run(&b, P1, |e| e.status()).unwrap();
    let main_st = st.refs.iter().find(|x| x.name == MAIN).unwrap();
    assert_eq!(main_st.relation, Some(Relation::Behind(1)));
    let dev_st = st.refs.iter().find(|x| x.name == DEV).unwrap();
    assert_eq!(dev_st.relation, Some(Relation::Equal));
    // 單分支相容欄位：目前 checkout 的 main
    assert_eq!(st.relation, Some(Relation::Behind(1)));
    assert_eq!(st.fetched.published.as_deref(), Some(m2.as_str()));
}

// ───────────── 3. 兩分支皆 ahead：同一代發布 ─────────────

#[test]
fn g07_two_ahead_branches_publish_in_one_generation() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let m2 = w.commit(&ra, "m2.txt", b"m2\n", "m2");
    let d2 = commit_on(&w, &ra, "dev", "d2.txt", "d2");
    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 2,
                checkpoint: false,
                ..
            }
        ),
        "{r:?}"
    );
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    assert_eq!(m.objects.len(), 2, "一個 checkpoint ＋ 一個含兩分支的增量");
    assert_eq!(
        m.objects[1].refs,
        BTreeMap::from([(s(MAIN), m2.clone()), (s(DEV), d2.clone())])
    );

    // B（在 main、乾淨）：main 以 merge --ff-only、dev 以 update-ref 快轉
    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(
        p.outcome,
        PullOutcome::FastForwarded {
            from: k.c2.clone(),
            to: m2.clone()
        }
    );
    assert_eq!(
        pull_res(&p, DEV),
        &RefPullResult::FastForwarded {
            from: k.d1.clone(),
            to: d2.clone()
        }
    );
    assert_eq!(rp(&w, &rb, DEV).as_deref(), Some(d2.as_str()));
    assert_eq!(w.g(&rb, &["rev-parse", "HEAD"]), m2);
}

// ───────────── 4. 指向已發布 commit 的新分支：指標型 bundle；root 退回 checkpoint ─────────────

#[test]
fn g07_new_branch_on_published_commit_uses_pointer_bundle_root_falls_back_to_checkpoint() {
    let (w, a, b) = setup(&["main", "dev", "rel", "rootb"], &[]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));

    w.g(&ra, &["branch", "rel", &k.c2]);
    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 2,
                checkpoint: false,
                ..
            }
        ),
        "{r:?}"
    );
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    let last = m.objects.last().unwrap();
    assert_eq!(last.kind, ObjectKind::Incremental);
    assert_eq!(
        last.refs,
        BTreeMap::from([(s("refs/heads/rel"), k.c2.clone())])
    );
    assert_eq!(last.prerequisites, vec![k.c1.clone()], "排除 c2 的 parent");
    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(
        pull_res(&p, "refs/heads/rel"),
        &RefPullResult::Created(k.c2.clone())
    );
    assert_eq!(w.g(&rb, &["symbolic-ref", "HEAD"]), MAIN);

    // c1 是 root commit（無 parent）：整次發布退回完整 checkpoint
    w.g(&ra, &["branch", "rootb", &k.c1]);
    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 3,
                checkpoint: true,
                ..
            }
        ),
        "{r:?}"
    );
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    assert_eq!(m.objects.len(), 1);
    assert_eq!(m.objects[0].refs, m.target_refs);
    assert_eq!(m.target_refs.len(), 4);
    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(
        pull_res(&p, "refs/heads/rootb"),
        &RefPullResult::Created(k.c1.clone())
    );
}

// ───────────── 5. Pull 非 checkout 分支：快轉＋安全 ref，工作區與 index 不動 ─────────────

#[test]
fn g07_pull_fast_forwards_non_checkout_branch_keeping_head_worktree_and_index() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let d2 = commit_on(&w, &ra, "dev", "d2.txt", "d2");
    w.run(&a, P1, |e| e.push(false)).unwrap();

    // B 的 main 有 staged 變更（Pull 不得碰它）
    std::fs::write(rb.join("README.md"), b"staged edit\n").unwrap();
    w.g(&rb, &["add", "--", "README.md"]);
    let snap = |w: &World| {
        (
            w.g(&rb, &["symbolic-ref", "HEAD"]),
            w.g(&rb, &["rev-parse", "HEAD"]),
            w.g(&rb, &["ls-files", "--stage"]),
            w.g(&rb, &["status", "--porcelain"]),
            std::fs::read(rb.join("README.md")).unwrap(),
        )
    };
    let before = snap(&w);
    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(p.outcome, PullOutcome::RefsUpdated(vec![s(DEV)]));
    assert_eq!(pull_res(&p, MAIN), &RefPullResult::UpToDate);
    assert_eq!(
        pull_res(&p, DEV),
        &RefPullResult::FastForwarded {
            from: k.d1.clone(),
            to: d2.clone()
        }
    );
    assert_eq!(rp(&w, &rb, DEV).as_deref(), Some(d2.as_str()));
    assert_eq!(
        rp(&w, &rb, "refs/amagi/safety/dev").as_deref(),
        Some(k.d1.as_str())
    );
    assert_eq!(snap(&w), before);
}

/// 5（續）：非 checkout 分支以帶舊值的 `update-ref` 快轉——判定後本機 ref 若被同時改動，不得覆寫。
#[test]
fn g07_pull_update_ref_with_old_value_never_clobbers_concurrent_local_change() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    commit_on(&w, &ra, "dev", "d2.txt", "d2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let side = commit_on(&w, &rb, "side", "side.txt", "side");

    let storage = w.storage(&b);
    let mut j = Journal::open(&b.db()).unwrap();
    let cfg = w.cfg(&b);
    let mut e = Engine::new(&storage, &mut j, &b.secret, &w.trust, &cfg, P1, w.git()).unwrap();
    let (wr, rb2, side2) = (&w, rb.clone(), side.clone());
    e.set_before_ref_update(Box::new(move || {
        wr.g(&rb2, &["update-ref", "refs/heads/dev", &side2]);
        Ok(())
    }));
    let r = e.pull_report();
    assert!(r.is_err(), "本機 ref 已被改動，update-ref 應失敗：{r:?}");
    drop(e);
    assert_eq!(
        rp(&w, &rb, DEV).as_deref(),
        Some(side.as_str()),
        "同時發生的本機變更不得被覆寫"
    );
    assert_eq!(
        rp(&w, &rb, "refs/amagi/safety/dev").as_deref(),
        Some(k.d1.as_str())
    );
}

// ───────────── 6. Pull 建立本機不存在的分支與 tag，不切換分支 ─────────────

#[test]
fn g07_pull_creates_missing_branch_and_tag_without_switching() {
    let (w, a, b) = setup(&["main", "dev", "feat"], &["v1"]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let f1 = commit_on(&w, &ra, "feat", "f1.txt", "f1");
    w.g(&ra, &["tag", "v1", &k.c2]);
    w.run(&a, P1, |e| e.push(false)).unwrap();

    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(
        p.outcome,
        PullOutcome::RefsUpdated(vec![s("refs/heads/feat"), s("refs/tags/v1")])
    );
    assert_eq!(
        pull_res(&p, "refs/heads/feat"),
        &RefPullResult::Created(f1.clone())
    );
    assert_eq!(
        pull_res(&p, "refs/tags/v1"),
        &RefPullResult::Created(k.c2.clone())
    );
    assert_eq!(w.g(&rb, &["symbolic-ref", "HEAD"]), MAIN);
    assert_eq!(rp(&w, &rb, "refs/heads/feat").as_deref(), Some(f1.as_str()));
    assert_eq!(rp(&w, &rb, "refs/tags/v1").as_deref(), Some(k.c2.as_str()));
    assert_eq!(w.g(&rb, &["status", "--porcelain"]), "");
}

// ───────────── 7. Pull 部分受阻：其餘 ref 照常更新 ─────────────

#[test]
fn g07_pull_partial_refusals_leave_blocked_refs_untouched() {
    let (w, a, b) = setup(&["main", "dev", "feat", "rel"], &[]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let f1 = commit_on(&w, &ra, "feat", "f1.txt", "f1");
    let r1 = commit_on(&w, &ra, "rel", "r1.txt", "r1");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.pull()).unwrap();
    assert_eq!(rp(&w, &rb, "refs/heads/rel").as_deref(), Some(r1.as_str()));

    let m3 = w.commit(&ra, "m3.txt", b"m3\n", "m3");
    let d3 = commit_on(&w, &ra, "dev", "d3.txt", "d3");
    let f2 = commit_on(&w, &ra, "feat", "f2.txt", "f2");
    let r2 = commit_on(&w, &ra, "rel", "r2.txt", "r2");
    w.run(&a, P1, |e| e.push(false)).unwrap();

    // B：feat 分歧、dev 被另一個 worktree checkout、main 工作區不乾淨
    let fb = commit_on(&w, &rb, "feat", "fb.txt", "fb");
    let wt = b.dir.join("wt-dev");
    w.g(&rb, &["worktree", "add", "-q", wt.to_str().unwrap(), "dev"]);
    std::fs::write(rb.join("wip.txt"), b"wip\n").unwrap();

    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(p.outcome, PullOutcome::RefusedDirty);
    assert_eq!(pull_res(&p, MAIN), &RefPullResult::RefusedDirty);
    assert_eq!(pull_res(&p, DEV), &RefPullResult::CheckedOutElsewhere);
    assert_eq!(
        pull_res(&p, "refs/heads/feat"),
        &RefPullResult::Diverged(1, 1)
    );
    assert_eq!(
        pull_res(&p, "refs/heads/rel"),
        &RefPullResult::FastForwarded {
            from: r1.clone(),
            to: r2.clone()
        }
    );
    assert_eq!(rp(&w, &rb, MAIN).as_deref(), Some(k.c2.as_str()));
    assert_eq!(rp(&w, &rb, DEV).as_deref(), Some(k.d1.as_str()));
    assert_eq!(rp(&w, &rb, "refs/heads/feat").as_deref(), Some(fb.as_str()));
    assert_eq!(rp(&w, &rb, "refs/heads/rel").as_deref(), Some(r2.as_str()));
    assert_eq!(
        w.g(&wt, &["rev-parse", "HEAD"]),
        k.d1,
        "另一個 worktree 不動"
    );
    // 隔離 ref 全部前進
    for (r, v) in [
        ("refs/remotes/amagi/main", &m3),
        ("refs/remotes/amagi/dev", &d3),
        ("refs/remotes/amagi/feat", &f2),
        ("refs/remotes/amagi/rel", &r2),
    ] {
        assert_eq!(rp(&w, &rb, r).as_deref(), Some(v.as_str()), "{r}");
    }
    let _ = f1;
}

// ───────────── 8. 選定的 lightweight 與 annotated tag ─────────────

#[test]
fn g07_selected_light_and_annotated_tags_round_trip_unselected_stay_private() {
    let (w, a, b) = setup(&["main", "dev"], &["v-light", "v-ann"]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.g(&ra, &["tag", "v-light", &k.c2]);
    let c3 = w.commit(&ra, "c3.txt", b"c3\n", "c3");
    assert!(w
        .try_g_id(&ra, &["tag", "-a", "v-ann", "-m", "release", &c3])
        .is_some());
    assert!(w
        .try_g_id(&ra, &["tag", "-a", "v-hidden", "-m", "private", &c3])
        .is_some());
    w.g(&ra, &["tag", "v-hidden-light", &c3]);
    let ann = w.g(&ra, &["rev-parse", "refs/tags/v-ann"]);
    let hidden = w.g(&ra, &["rev-parse", "refs/tags/v-hidden"]);
    assert_ne!(ann, c3, "夾具：annotated tag 應有自己的物件");

    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(r.outcome, PushOutcome::Published { generation: 2, .. }),
        "{r:?}"
    );
    assert_eq!(
        push_res(&r, "refs/tags/v-ann"),
        &RefPushResult::Published {
            from: None,
            to: ann.clone()
        }
    );
    assert_eq!(
        push_res(&r, "refs/tags/v-light"),
        &RefPushResult::Published {
            from: None,
            to: k.c2.clone()
        }
    );
    let t = target(&w, &a, &b);
    assert_eq!(t["refs/tags/v-ann"], ann);
    assert_eq!(t["refs/tags/v-light"], k.c2);
    assert!(!t.keys().any(|x| x.contains("hidden")));

    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(
        pull_res(&p, "refs/tags/v-ann"),
        &RefPullResult::Created(ann.clone())
    );
    assert_eq!(
        rp(&w, &rb, "refs/tags/v-ann").as_deref(),
        Some(ann.as_str())
    );
    assert_eq!(w.g(&rb, &["cat-file", "-t", &ann]), "tag");
    assert_eq!(
        rp(&w, &rb, "refs/tags/v-light").as_deref(),
        Some(k.c2.as_str())
    );
    assert_eq!(w.g(&rb, &["tag", "-l"]), "v-ann\nv-light");
    assert!(w.try_g(&rb, &["cat-file", "-e", &hidden]).is_none());
    w.g(&rb, &["fsck", "--full", "--strict", "--no-progress"]);
}

// ───────────── 9. tag 指向未發布歷史：回報原因、不發布 ─────────────

#[test]
fn g07_tag_outside_published_history_is_reported_not_published() {
    let (w, a, b) = setup(&["main", "dev"], &["v-new"]);
    boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let w1 = commit_on(&w, &ra, "wip", "w1.txt", "w1");
    w.g(&ra, &["tag", "v-new", &w1]);
    let remote_before = w.remote_head();

    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert_eq!(r.outcome, PushOutcome::RefusedTagUnpublishable);
    assert_eq!(
        push_res(&r, "refs/tags/v-new"),
        &RefPushResult::TagNotInPublishedHistory
    );
    assert_eq!(w.remote_head(), remote_before);
    assert!(!target(&w, &a, &b).contains_key("refs/tags/v-new"));

    // main 快轉到 w1 後，tag 位於「本次發布後的已發布歷史」內：可同次發布
    w.g(&ra, &["merge", "-q", "--ff-only", "wip"]);
    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(matches!(r.outcome, PushOutcome::Published { .. }), "{r:?}");
    assert_eq!(
        push_res(&r, "refs/tags/v-new"),
        &RefPushResult::Published {
            from: None,
            to: w1.clone()
        }
    );
    w.run(&b, P1, |e| e.pull()).unwrap();
    assert_eq!(rp(&w, &rb, "refs/tags/v-new").as_deref(), Some(w1.as_str()));
}

// ───────────── 10. tag 不可變：本機移動、偽造 manifest、對端同名不同值 ─────────────

#[test]
fn g07_published_tags_are_immutable() {
    let (w, a, b) = setup(&["main", "dev"], &["v-light", "v-two"]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.g(&ra, &["tag", "v-light", &k.c2]);
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.pull()).unwrap();

    // (a) 本機移動已發布 tag → 衝突、不發布
    w.g(&ra, &["tag", "-f", "v-light", &k.d1]);
    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert_eq!(r.outcome, PushOutcome::RefusedTagConflict);
    assert_eq!(
        push_res(&r, "refs/tags/v-light"),
        &RefPushResult::TagConflict {
            local: k.d1.clone(),
            published: k.c2.clone()
        }
    );
    assert_eq!(target(&w, &a, &b)["refs/tags/v-light"], k.c2);
    w.g(&ra, &["tag", "-f", "v-light", &k.c2]);

    // (c) 對端已有同名不同值的 tag → Pull 不覆寫；對端 Push 也回報衝突
    w.g(&rb, &["tag", "v-two", &k.d1]);
    w.g(&ra, &["tag", "v-two", &k.c2]);
    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(matches!(r.outcome, PushOutcome::Published { .. }), "{r:?}");
    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(
        p.outcome,
        PullOutcome::PartiallyRefused(vec![s("refs/tags/v-two")])
    );
    assert_eq!(
        pull_res(&p, "refs/tags/v-two"),
        &RefPullResult::TagConflict {
            local: k.d1.clone(),
            published: k.c2.clone()
        }
    );
    assert_eq!(
        rp(&w, &rb, "refs/tags/v-two").as_deref(),
        Some(k.d1.as_str())
    );
    let r = w.run(&b, P1, |e| e.push_report(false)).unwrap();
    assert_eq!(
        push_res(&r, "refs/tags/v-two"),
        &RefPushResult::TagConflict {
            local: k.d1.clone(),
            published: k.c2.clone()
        }
    );

    // (b) 偽造（合法簽章的）下一代 checkpoint 把 tag 改指向 → Fetch 拒絕、無任何 ref 變動
    let before = all_refs(&w, &rb);
    let g = trust_gen(&b);
    let d1 = k.d1.clone();
    forge_checkpoint(&w, &a, &[&a, &b], |t| {
        t.insert(s("refs/tags/v-light"), d1);
    });
    let e = w.run(&b, P1, |e| e.fetch());
    assert!(e.is_err(), "{e:?}");
    assert_eq!(all_refs(&w, &rb), before);
    assert_eq!(trust_gen(&b), g);

    // (d) 本機信任狀態遺失（等同重新 TOFU）時，隔離 tag ref 仍擋住改指向（第二道防線）
    rusqlite::Connection::open(b.db())
        .unwrap()
        .execute("DELETE FROM trust_state WHERE project_id=?1", [P1])
        .unwrap();
    match w.run(&b, P1, |e| e.fetch()) {
        Err(SyncError::ManifestMismatch(m)) => assert!(m.contains("refs/tags/v-light"), "{m}"),
        other => panic!("應為 ManifestMismatch：{other:?}"),
    }
    assert_eq!(all_refs(&w, &rb), before);
    assert_eq!(trust_gen(&b), None);
}

// ───────────── 11. manifest 含 allowlist 以外的 ref ─────────────

#[test]
fn g07_manifest_ref_outside_allowlist_stops_fetch_until_allowed() {
    let mut w = World::new();
    let a = w.device("a", &[]);
    let b = w.device("b", &[]);
    register(&a, &["main", "dev", "extra"], &[]);
    register(&b, &["main", "dev"], &[]);
    w.set_trust(&[&a, &b]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.g(&ra, &["branch", "extra", &k.c2]);
    w.run(&a, P1, |e| e.push(false)).unwrap();

    let before = all_refs(&w, &rb);
    for label in ["fetch", "pull", "status"] {
        let r = w.run(&b, P1, |e| match label {
            "fetch" => e.fetch().map(|_| ()),
            "pull" => e.pull().map(|_| ()),
            _ => e.status().map(|_| ()),
        });
        match r {
            Err(SyncError::ManifestMismatch(m)) => {
                assert!(m.contains("refs/heads/extra"), "{label}：{m}")
            }
            other => panic!("{label} 應為 ManifestMismatch：{other:?}"),
        }
        assert_eq!(all_refs(&w, &rb), before, "{label}");
        assert_eq!(trust_gen(&b), Some(1), "{label}");
    }

    Journal::open(&b.db())
        .unwrap()
        .add_branch(P1, "extra")
        .unwrap();
    w.run(&b, P1, |e| e.fetch()).unwrap();
    assert_eq!(
        rp(&w, &rb, "refs/remotes/amagi/extra").as_deref(),
        Some(k.c2.as_str())
    );
    let p = w.run(&b, P1, |e| e.pull_report()).unwrap();
    assert_eq!(
        pull_res(&p, "refs/heads/extra"),
        &RefPullResult::Created(k.c2.clone())
    );
}

// ───────────── 12. 偽造 manifest 讓已發布 ref 消失 ─────────────

#[test]
fn g07_forged_manifest_dropping_published_ref_is_refused() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    boot(&w, &a, &b);
    let rb = b.repo(P1);
    let before = all_refs(&w, &rb);
    forge_checkpoint(&w, &a, &[&a, &b], |t| {
        t.remove(DEV);
    });
    for label in ["fetch", "pull"] {
        let r = w.run(&b, P1, |e| match label {
            "fetch" => e.fetch().map(|_| ()),
            _ => e.pull().map(|_| ()),
        });
        assert!(r.is_err(), "{label}：{r:?}");
        assert_eq!(all_refs(&w, &rb), before, "{label}");
        assert_eq!(trust_gen(&b), Some(1), "{label}");
    }
}

// ───────────── 13. 收件者改變觸發 checkpoint：帶齊全部 ref；有 ref 落後時被擋 ─────────────

#[test]
fn g07_recipient_change_checkpoint_carries_all_refs_and_is_blocked_by_behind_ref() {
    let (mut w, a, b) = setup(&["main", "dev"], &["v-light"]);
    let k = boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.g(&ra, &["tag", "v-light", &k.c2]);
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.pull()).unwrap();

    let c = w.device("c", &[]);
    register(&c, &["main"], &[]);
    w.set_trust(&[&a, &b, &c]);
    let r = w.run(&a, P1, |e| e.push_report(false)).unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 3,
                checkpoint: true,
                ..
            }
        ),
        "{r:?}"
    );
    let (m, _) = w.current_manifest(&c, &[&a, &b, &c], P1);
    assert_eq!(m.objects.len(), 1);
    assert_eq!(m.objects[0].refs, m.target_refs);
    assert_eq!(
        m.target_refs,
        BTreeMap::from([
            (s(MAIN), k.c2.clone()),
            (s(DEV), k.d1.clone()),
            (s("refs/tags/v-light"), k.c2.clone()),
        ])
    );
    assert_eq!(
        w.run(&c, P1, |e| e.restore_new_on("main")).unwrap(),
        PullOutcome::Initialized(k.c2.clone())
    );
    let rc = c.repo(P1);
    assert_eq!(rp(&w, &rc, DEV).as_deref(), Some(k.d1.as_str()));
    assert_eq!(
        rp(&w, &rc, "refs/tags/v-light").as_deref(),
        Some(k.c2.as_str())
    );

    // A 推進 dev；B 的 dev 落後。此時再新增裝置 → B 需發布 checkpoint，但被 dev 擋住
    commit_on(&w, &ra, "dev", "d2.txt", "d2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let e = w.device("e", &[]);
    w.set_trust(&[&a, &b, &c, &e]);
    let remote_before = w.remote_head();
    let r = w.run(&b, P1, |e| e.push_report(false)).unwrap();
    assert_eq!(
        r.outcome,
        PushOutcome::RefusedCheckpointBlocked(vec![s(DEV)])
    );
    assert_eq!(push_res(&r, DEV), &RefPushResult::Behind(1));
    assert_eq!(w.remote_head(), remote_before);
    let _ = rb;
}

// ───────────── 14. 競態：A 推 main、B 同時推 dev ─────────────

fn push_with_hook<'h>(
    w: &'h World,
    dev: &'h Dev,
    hook: impl FnMut() -> Result<(), String> + 'h,
) -> Result<PushReport, SyncError> {
    let storage = w.storage(dev);
    let mut j = Journal::open(&dev.db()).unwrap();
    let cfg = w.cfg(dev);
    let mut e = Engine::new(&storage, &mut j, &dev.secret, &w.trust, &cfg, P1, w.git()).unwrap();
    e.set_before_publish(Box::new(hook));
    e.push_report(false)
}

#[test]
fn g07_concurrent_pushes_of_different_branches_both_land() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    boot(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let m2 = w.commit(&ra, "m2.txt", b"m2\n", "m2");
    let dv2 = commit_on(&w, &rb, "dev", "dv2.txt", "dv2");
    let r = push_with_hook(&w, &a, || match w.run(&b, P1, |eb| eb.push(false)) {
        Ok(PushOutcome::Published { .. }) => Ok(()),
        other => Err(format!("B 未發布：{other:?}")),
    })
    .unwrap();
    assert!(
        matches!(
            r.outcome,
            PushOutcome::Published {
                generation: 3,
                attempts: 2,
                ..
            }
        ),
        "{r:?}"
    );
    assert_eq!(
        target(&w, &a, &b),
        BTreeMap::from([(s(MAIN), m2), (s(DEV), dv2)])
    );
}

// ───────────── M2 r1 審查回歸（R3）：非 checkout 分支快轉時，checkout 狀態也須在 CAS 前重新確認 ─────────────

/// R3：Pull 判定 dev 未被 checkout 後、CAS 之前，本工作區被切到 dev（OID 未變）。
/// CAS 前一刻的重查必須擋下：dev 不前進、回報 CheckedOutElsewhere、工作區與 index 維持乾淨。
#[test]
fn m2r1_checkout_switched_before_cas_is_refused_and_worktree_stays_clean() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    let k = boot(&w, &a, &b);
    commit_on(&w, &a.repo(P1), "dev", "dev.txt", "dev 2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let rb = b.repo(P1);
    let storage = w.storage(&b);
    let mut j = Journal::open(&b.db()).unwrap();
    let cfg = w.cfg(&b);
    let mut e = Engine::new(&storage, &mut j, &b.secret, &w.trust, &cfg, P1, w.git()).unwrap();
    let (git, rb2) = (w.git(), rb.clone());
    e.set_before_ref_update(Box::new(move || {
        git.run_ok(&rb2, &["checkout", "-q", "dev"])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }));
    let p = e.pull_report().unwrap();
    drop(e);
    assert_eq!(
        pull_res(&p, DEV),
        &RefPullResult::CheckedOutElsewhere,
        "{p:?}"
    );
    assert_eq!(p.outcome, PullOutcome::PartiallyRefused(vec![s(DEV)]));
    assert_eq!(
        rp(&w, &rb, DEV).as_deref(),
        Some(k.d1.as_str()),
        "dev 不得前進"
    );
    assert_eq!(w.g(&rb, &["symbolic-ref", "HEAD"]), DEV);
    assert_eq!(
        w.g(&rb, &["status", "--porcelain"]),
        "",
        "工作區或 index 被弄髒"
    );
}

/// R3（殘餘時間差）：CAS 之後才發現分支被 checkout（以 after hook 模擬「讀到舊 OID 更新工作區、
/// 之後才寫 HEAD」的外部 checkout）。不得回報一般成功：回 AdvancedWorktreeStale，彙總為需要注意。
#[test]
fn m2r1_checkout_detected_after_cas_reports_worktree_stale_not_success() {
    let (w, a, b) = setup(&["main", "dev"], &[]);
    let k = boot(&w, &a, &b);
    let d2 = commit_on(&w, &a.repo(P1), "dev", "dev.txt", "dev 2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let rb = b.repo(P1);
    let storage = w.storage(&b);
    let mut j = Journal::open(&b.db()).unwrap();
    let cfg = w.cfg(&b);
    let mut e = Engine::new(&storage, &mut j, &b.secret, &w.trust, &cfg, P1, w.git()).unwrap();
    let (git, rb2, c2, d1) = (w.git(), rb.clone(), k.c2.clone(), k.d1.clone());
    e.set_after_ref_update(Box::new(move || {
        git.run_ok(&rb2, &["read-tree", "-m", "-u", &c2, &d1])
            .and_then(|_| git.run_ok(&rb2, &["symbolic-ref", "HEAD", "refs/heads/dev"]))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }));
    let p = e.pull_report().unwrap();
    drop(e);
    assert_eq!(
        pull_res(&p, DEV),
        &RefPullResult::AdvancedWorktreeStale {
            from: k.d1.clone(),
            to: d2.clone()
        },
        "{p:?}"
    );
    assert_eq!(p.outcome, PullOutcome::PartiallyRefused(vec![s(DEV)]));
    assert_eq!(rp(&w, &rb, DEV).as_deref(), Some(d2.as_str()));
    let h = Journal::open(&b.db()).unwrap().history(P1).unwrap();
    assert_eq!(h[0].state, amagi_journal::OpState::Failed, "不得記為成功");
}
