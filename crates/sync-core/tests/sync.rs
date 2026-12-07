//! 同步核心雙裝置整合測試（G01、G02、G04、G05、G09、G10、S02、S04、R1、T01、T02、T04、D12、A1）。

mod common;

use amagi_crypto::DeviceSecret;
use amagi_journal::{Journal, OpKind, OpState};
use amagi_storage_git::{StoragePath, StorageProvider};
use amagi_sync_core::*;
use common::*;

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
        PushOutcome::Published {
            generation: 1,
            checkpoint: true,
            ..
        }
    ));
    assert_eq!(
        w.run(b, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(c2.clone())
    );
    c2
}

fn head(w: &World, repo: &std::path::Path) -> String {
    w.g(repo, &["rev-parse", "HEAD"])
}

// ───────────── G01、G02 ─────────────

#[test]
fn g01_first_publish_and_restore_on_new_device() {
    let (w, a, b) = setup();
    let ra = a.repo(P1);
    w.init_repo(&ra);
    w.commit(&ra, "README.md", b"hello\n", "c1");
    w.commit(&ra, "資料/中文 空格.txt", "中文內容\n".as_bytes(), "c2");
    w.commit(&ra, "bin/blob.dat", &(0..=255u8).collect::<Vec<_>>(), "c3");
    // 未選定的分支不得外流
    w.g(&ra, &["branch", "not-selected"]);
    w.g(&ra, &["checkout", "-q", "not-selected"]);
    w.commit(&ra, "secret.txt", b"SYNTHETIC-UNSELECTED\n", "private");
    w.g(&ra, &["checkout", "-q", "main"]);

    let out = w.run(&a, P1, |e| e.push(false)).unwrap();
    assert!(
        matches!(
            out,
            PushOutcome::Published {
                generation: 1,
                checkpoint: true,
                attempts: 1
            }
        ),
        "{out:?}"
    );

    let rb = b.repo(P1);
    let r = w.run(&b, P1, |e| e.restore_new()).unwrap();
    assert_eq!(r, PullOutcome::Initialized(head(&w, &ra)));
    assert_eq!(head(&w, &rb), head(&w, &ra));
    assert_eq!(
        w.g(&rb, &["rev-parse", "HEAD^{tree}"]),
        w.g(&ra, &["rev-parse", "HEAD^{tree}"])
    );
    w.g(&rb, &["fsck", "--full", "--strict", "--no-progress"]);
    assert_eq!(w.g(&rb, &["status", "--porcelain"]), "");
    assert_eq!(
        w.g(&rb, &["rev-parse", "refs/remotes/amagi/main"]),
        head(&w, &ra)
    );
    // 未選定分支不在 B，B 的 refs 只有 main 與 amagi ref
    let refs = w.g(&rb, &["for-each-ref", "--format=%(refname)"]);
    assert_eq!(refs, "refs/heads/main\nrefs/remotes/amagi/main");
    assert!(w.try_g(&rb, &["cat-file", "-e", "not-selected"]).is_none());
    // 暫存目錄沒有殘留
    assert_eq!(std::fs::read_dir(b.tmp()).unwrap().count(), 0);
    assert_eq!(std::fs::read_dir(a.tmp()).unwrap().count(), 0);
}

#[test]
fn g02_incremental_round_trips_without_extra_merges() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let mut made = 2;
    for round in 0..3 {
        w.commit(
            &rb,
            &format!("b{round}.txt"),
            b"from b\n",
            &format!("b{round}"),
        );
        made += 1;
        let out = w.run(&b, P1, |e| e.push(false)).unwrap();
        assert!(
            matches!(
                out,
                PushOutcome::Published {
                    checkpoint: false,
                    ..
                }
            ),
            "{out:?}"
        );
        assert!(matches!(
            w.run(&a, P1, |e| e.pull()).unwrap(),
            PullOutcome::FastForwarded { .. }
        ));
        w.commit(
            &ra,
            &format!("a{round}.txt"),
            b"from a\n",
            &format!("a{round}"),
        );
        made += 1;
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
    }
    assert_eq!(head(&w, &ra), head(&w, &rb));
    assert_eq!(w.g(&ra, &["rev-list", "--count", "HEAD"]), made.to_string());
    assert_eq!(w.g(&ra, &["rev-list", "--count", "--merges", "HEAD"]), "0");
    // 增量只帶新物件：最後一個增量 bundle 遠小於 checkpoint
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    assert_eq!(m.generation, 7);
    assert_eq!(m.objects.len(), 7);
    assert!(
        m.objects[6].plaintext_len < m.objects[0].plaintext_len,
        "{:?}",
        m.objects
            .iter()
            .map(|o| o.plaintext_len)
            .collect::<Vec<_>>()
    );
    // 已是最新：再推送與再拉取皆無動作
    assert_eq!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::NothingToPush
    );
    assert_eq!(w.run(&a, P1, |e| e.pull()).unwrap(), PullOutcome::UpToDate);
}

// ───────────── G04 ─────────────

#[test]
fn g04_relations_and_refusals_keep_worktree() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    assert_eq!(
        w.run(&b, P1, |e| e.status()).unwrap().relation,
        Some(Relation::Equal)
    );

    w.commit(&ra, "x.txt", b"x\n", "ahead");
    assert_eq!(
        w.run(&a, P1, |e| e.status()).unwrap().relation,
        Some(Relation::Ahead(1))
    );
    w.run(&a, P1, |e| e.push(false)).unwrap();
    assert_eq!(
        w.run(&b, P1, |e| e.status()).unwrap().relation,
        Some(Relation::Behind(1))
    );
    // B 落後時不得 Push
    assert_eq!(
        w.run(&b, P1, |e| e.push(false)).unwrap(),
        PushOutcome::RefusedBehind(1)
    );

    // 分歧：B 在舊版上另行提交
    let b_head = w.commit(&rb, "y.txt", b"y\n", "diverge");
    assert_eq!(
        w.run(&b, P1, |e| e.status()).unwrap().relation,
        Some(Relation::Diverged(1, 1))
    );
    assert_eq!(
        w.run(&b, P1, |e| e.push(false)).unwrap(),
        PushOutcome::RefusedDiverged(1, 1)
    );
    assert_eq!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::RefusedDiverged(1, 1)
    );
    assert_eq!(head(&w, &rb), b_head);
    assert_eq!(w.g(&rb, &["status", "--porcelain"]), "");
    // 隔離 ref 已更新供使用者手動合併
    assert_eq!(
        w.g(&rb, &["rev-parse", "refs/remotes/amagi/main"]),
        head(&w, &ra)
    );

    // 無共同歷史：B 另建一份無關歷史的 repo
    let b2 = w.device("b2", &[P1]);
    w.init_repo(&b2.repo(P1));
    let lone = w.commit(&b2.repo(P1), "other.txt", b"unrelated\n", "root");
    let mut w2_trust = vec![a.secret.public(), b.secret.public(), b2.secret.public()];
    w2_trust.sort_by(|x, y| x.device_id.cmp(&y.device_id));
    let t = TrustSet::new(w2_trust).unwrap();
    // b2 不在 manifest 的收件者內 → 解不開，先由 A 以含 b2 的信任集合發布 checkpoint
    w.commit(&ra, "z.txt", b"z\n", "for b2");
    assert!(matches!(
        w.run_with(&a, P1, &t, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: true,
            ..
        }
    ));
    assert_eq!(
        w.run_with(&b2, P1, &t, |e| e.status()).unwrap().relation,
        Some(Relation::Unrelated)
    );
    assert_eq!(
        w.run_with(&b2, P1, &t, |e| e.push(false)).unwrap(),
        PushOutcome::RefusedUnrelated
    );
    assert_eq!(
        w.run_with(&b2, P1, &t, |e| e.pull()).unwrap(),
        PullOutcome::RefusedUnrelated
    );
    assert_eq!(head(&w, &b2.repo(P1)), lone);
}

// ───────────── G05、G09、G10 ─────────────

#[test]
fn g05_dirty_worktree() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "n.txt", b"n\n", "next");
    std::fs::write(ra.join("untracked.txt"), b"wip").unwrap();
    assert_eq!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::RefusedDirty
    );
    // 使用者確認只同步已提交內容
    assert!(matches!(
        w.run(&a, P1, |e| e.push(true)).unwrap(),
        PushOutcome::Published { .. }
    ));
    assert!(ra.join("untracked.txt").exists());

    std::fs::write(rb.join("README.md"), b"local edit\n").unwrap();
    let before = head(&w, &rb);
    assert_eq!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::RefusedDirty
    );
    assert_eq!(head(&w, &rb), before);
    assert_eq!(
        std::fs::read(rb.join("README.md")).unwrap(),
        b"local edit\n"
    );
    // Fetch 仍更新隔離 ref
    assert_eq!(
        w.g(&rb, &["rev-parse", "refs/remotes/amagi/main"]),
        head(&w, &ra)
    );
}

#[test]
fn g09_g10_unsupported_states_are_refused() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    let unsupported = |w: &World| match w.run(&a, P1, |e| e.push(false)) {
        Err(SyncError::Unsupported(m)) => m,
        other => panic!("應為 Unsupported：{other:?}"),
    };

    // LFS
    w.commit(
        &ra,
        ".gitattributes",
        b"*.bin filter=lfs diff=lfs merge=lfs -text\n",
        "lfs",
    );
    assert!(unsupported(&w).contains("LFS"));
    w.g(&ra, &["rm", "-q", ".gitattributes"]);
    w.commit_staged(&ra, "no lfs");

    // submodule（gitlink）
    let fake = "1".repeat(40);
    w.g(
        &ra,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{fake},vendor/sub"),
        ],
    );
    w.commit_staged(&ra, "submodule");
    assert!(unsupported(&w).contains("submodule"));
    w.g(&ra, &["rm", "-q", "--cached", "vendor/sub"]);
    w.commit_staged(&ra, "no submodule");

    // merge 進行中
    w.g(&ra, &["checkout", "-q", "-b", "side"]);
    w.commit(&ra, "README.md", b"side\n", "side");
    w.g(&ra, &["checkout", "-q", "main"]);
    w.commit(&ra, "README.md", b"main\n", "main");
    assert!(w.try_g_id(&ra, &["merge", "-q", "side"]).is_none());
    let before = head(&w, &ra);
    assert!(
        ra.join(".git").join("MERGE_HEAD").exists(),
        "夾具：應處於 merge 衝突狀態"
    );
    assert!(unsupported(&w).contains("merge"));
    assert!(matches!(
        w.run(&a, P1, |e| e.pull()),
        Err(SyncError::Unsupported(_))
    ));
    assert_eq!(head(&w, &ra), before);
    w.g(&ra, &["merge", "--abort"]);

    // shallow clone
    let shallow = a.dir.join("shallow");
    let src = format!("file://{}", ra.to_str().unwrap().replace('\\', "/"));
    w.g(
        &a.dir,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &src,
            shallow.to_str().unwrap(),
        ],
    );
    let mut j = Journal::open(&a.db()).unwrap();
    let p3 = "33333333-3333-4333-8333-333333333333";
    j.add_project(p3, S, &shallow, &["main"]).unwrap();
    drop(j);
    match w.run(&a, p3, |e| e.push(false)) {
        Err(SyncError::Unsupported(m)) => assert!(m.contains("shallow"), "{m}"),
        other => panic!("{other:?}"),
    }

    // 分支尚未誕生
    let unborn = a.dir.join("unborn");
    w.init_repo(&unborn);
    let p4 = "44444444-4444-4444-8444-444444444444";
    Journal::open(&a.db())
        .unwrap()
        .add_project(p4, S, &unborn, &["main"])
        .unwrap();
    assert_eq!(
        w.run(&a, p4, |e| e.push(false)).unwrap(),
        PushOutcome::RefusedUnborn
    );
    let _ = b;
}

// ───────────── S02 竄改 ─────────────

#[test]
fn s02_tampered_ciphertext_manifest_and_signer_are_refused() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "n.txt", b"n\n", "n");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    let last = m.objects.last().unwrap();
    let obj_path = StoragePath::object(P1, &last.object_id).unwrap();
    let man_path = StoragePath::manifest(P1).unwrap();
    let b_before = head(&w, &rb);

    let check_refused = |w: &World, label: &str| {
        let r = w.run(&b, P1, |e| e.pull());
        assert!(r.is_err(), "{label} 應被拒：{r:?}");
        assert_eq!(head(w, &rb), b_before, "{label}");
        assert_eq!(w.g(&rb, &["status", "--porcelain"]), "", "{label}");
        assert_eq!(
            std::fs::read_dir(b.tmp()).unwrap().count(),
            0,
            "{label} 暫存殘留"
        );
        r.unwrap_err()
    };

    // 密文物件翻轉 1 bit
    let original_obj = w.remote_file(&obj_path);
    let mut cipher = original_obj.clone();
    let n = cipher.len();
    cipher[n / 2] ^= 1;
    w.forge_storage(&[(&obj_path, Some(&cipher))]);
    assert!(matches!(
        check_refused(&w, "密文翻轉"),
        SyncError::BundleMismatch(_)
    ));

    // manifest 翻轉 1 bit
    let mut mc = w.remote_file(&man_path);
    let n = mc.len();
    mc[n - 10] ^= 1;
    // B 已驗證過被竄改的 storage commit；退回舊 commit 會被視為回滾，故以新 commit 還原物件並翻轉 manifest
    w.forge_storage(&[(&obj_path, Some(&original_obj)), (&man_path, Some(&mc))]);
    assert!(matches!(
        check_refused(&w, "manifest 翻轉"),
        SyncError::Crypto(_)
    ));

    // 未受信任的簽章者（加密給 B，簽章者不在可信集合）
    let evil = w.device("evil", &[]);
    let mut forged = m.clone();
    forged.device_id = evil.secret.device_id().to_string();
    forged.generation += 1;
    forged.previous_manifest_digest = Some("ab".repeat(32));
    let bytes = w.seal_manifest(&evil, &forged, &[&a, &b]);
    w.forge_storage(&[(&man_path, Some(&bytes))]);
    assert!(matches!(
        check_refused(&w, "偽造簽章者"),
        SyncError::Crypto(_)
    ));
}

// ───────────── S04 回滾與分叉 ─────────────

#[test]
fn s04_rollback_fork_and_broken_chain_are_refused() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let man_path = StoragePath::manifest(P1).unwrap();
    let gen1_bytes = w.remote_file(&man_path);
    let gen1_commit = w.remote_head().unwrap();
    w.commit(&ra, "2.txt", b"2\n", "g2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    assert!(matches!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    let b_head = head(&w, &rb);
    let good = w.remote_head().unwrap();

    // 1. storage 分支被退回舊 commit
    w.set_remote_main(&gen1_commit);
    assert!(w.run(&b, P1, |e| e.fetch()).is_err());
    w.set_remote_main(&good);

    // 2. 新 storage commit 帶回第 1 代（合法簽章）的 manifest
    w.forge_storage(&[(&man_path, Some(&gen1_bytes))]);
    match w.run(&b, P1, |e| e.fetch()) {
        Err(SyncError::Journal(amagi_journal::JournalError::Rollback {
            trusted: 2,
            found: 1,
        })) => {}
        other => panic!("應為 Rollback：{other:?}"),
    }
    assert_eq!(head(&w, &rb), b_head);

    // 3. 同一代、不同內容（A 簽章、合法）→ 分叉
    // 取得 good commit 上真正的第 2 代
    let cur = {
        let bytes = w
            .git()
            .run(
                &w.remote,
                &["cat-file", "blob", &format!("{good}:{}", man_path.as_str())],
            )
            .unwrap()
            .stdout;
        let plain = amagi_crypto::decrypt_bytes(&bytes, a.secret.identity(), 1 << 22).unwrap();
        let keys = std::collections::BTreeMap::from([(
            a.secret.device_id().to_string(),
            a.secret.signing_key().verifying_key(),
        )]);
        amagi_crypto::open(&plain, &keys).unwrap().payload().clone()
    };
    let mut fork = cur.clone();
    fork.created_at += 1;
    fork.operation_id = uuid_like();
    let bytes = w.seal_manifest(&a, &fork, &[&a, &b]);
    w.forge_storage(&[(&man_path, Some(&bytes))]);
    match w.run(&b, P1, |e| e.fetch()) {
        Err(SyncError::Journal(amagi_journal::JournalError::Fork { generation: 2 })) => {}
        other => panic!("應為 Fork：{other:?}"),
    }

    // 4. 第 3 代的前代 digest 不符（跳過或偽造中間版本）
    let mut broken = cur.clone();
    broken.generation = 3;
    broken.previous_manifest_digest = Some("cd".repeat(32));
    broken.operation_id = uuid_like();
    let bytes = w.seal_manifest(&a, &broken, &[&a, &b]);
    w.forge_storage(&[(&man_path, Some(&bytes))]);
    match w.run(&b, P1, |e| e.fetch()) {
        Err(SyncError::Crypto(amagi_crypto::CryptoError::BrokenChain(_))) => {}
        other => panic!("應為 BrokenChain：{other:?}"),
    }
    assert_eq!(head(&w, &rb), b_head);
}

fn uuid_like() -> String {
    let s = DeviceSecret::generate();
    s.device_id().to_string()
}

// ───────────── R1：信任狀態持久化 ─────────────

#[test]
fn r1_trusted_state_missing_survives_restart_without_amagi_ref() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "2.txt", b"2\n", "g2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    // B 只做 Status：落後 1 代且已信任第 2 代
    assert_eq!(
        w.run(&b, P1, |e| e.status()).unwrap().relation,
        Some(Relation::Behind(1))
    );
    // 刪掉 B 的 amagi ref，確認拒絕依據是持久化的信任狀態而非 ref
    w.g(&rb, &["update-ref", "-d", "refs/remotes/amagi/main"]);

    // manifest 被刪、密文物件保留
    let man_path = StoragePath::manifest(P1).unwrap();
    let before = w.forge_storage(&[(&man_path, None)]);
    for label in ["status", "pull", "push"] {
        let r = w.run(&b, P1, |e| match label {
            "status" => e.status().map(|_| ()),
            "pull" => e.pull().map(|_| ()),
            _ => e.push(false).map(|_| ()),
        });
        assert!(
            matches!(r, Err(SyncError::TrustedStateMissing(_))),
            "{label}：{r:?}"
        );
    }
    assert_eq!(w.remote_head().as_deref(), Some(before.as_str()));

    // storage 分支整個消失
    w.g(&w.remote, &["update-ref", "-d", "refs/heads/main"]);
    for label in ["status", "push"] {
        let r = w.run(&b, P1, |e| match label {
            "status" => e.status().map(|_| ()),
            _ => e.push(false).map(|_| ()),
        });
        assert!(
            matches!(r, Err(SyncError::TrustedStateMissing(_))),
            "{label}：{r:?}"
        );
    }
    assert_eq!(w.remote_head(), None, "不得重建 storage 分支");
}

/// 競態測試：A 計畫完成、推送前，先讓另一裝置完成發布。
fn push_with_hook<'h>(
    w: &'h World,
    dev: &'h Dev,
    project: &str,
    hook: impl FnMut() -> Result<(), String> + 'h,
) -> Result<PushOutcome, SyncError> {
    let storage = w.storage(dev);
    let mut j = Journal::open(&dev.db()).unwrap();
    let cfg = w.cfg(dev);
    let mut e = Engine::new(
        &storage,
        &mut j,
        &dev.secret,
        &w.trust,
        &cfg,
        project,
        w.git(),
    )
    .unwrap();
    e.set_before_publish(Box::new(hook));
    e.push(false)
}

// ───────────── T01、T02 ─────────────

#[test]
fn t01_same_branch_race_one_wins_other_refuses_diverged() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "a.txt", b"a\n", "a");
    let b_tip = w.commit(&rb, "b.txt", b"b\n", "b");
    let a_tip = head(&w, &ra);
    let out = push_with_hook(&w, &a, P1, || match w.run(&b, P1, |eb| eb.push(false)) {
        Ok(PushOutcome::Published { .. }) => Ok(()),
        other => Err(format!("B 未發布：{other:?}")),
    });
    assert_eq!(out.unwrap(), PushOutcome::RefusedDiverged(1, 1));
    let (m, _) = w.current_manifest(&a, &[&a, &b], P1);
    assert_eq!(m.target_refs["refs/heads/main"], b_tip);
    assert_eq!(head(&w, &ra), a_tip, "A 的分支不被改動");
    assert_eq!(w.g(&ra, &["status", "--porcelain"]), "");
    // A 的操作紀錄為失敗、沒有未定案操作
    let j = Journal::open(&a.db()).unwrap();
    assert!(j.unfinished_ops().unwrap().is_empty());
}

#[test]
fn t02_different_projects_race_both_land() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    let rb2 = b.repo(P2);
    w.init_repo(&rb2);
    w.commit(&rb2, "p2.txt", b"project two\n", "p2");
    w.commit(&ra, "more.txt", b"more\n", "more");
    let out = push_with_hook(&w, &a, P1, || match w.run(&b, P2, |eb| eb.push(false)) {
        Ok(PushOutcome::Published { .. }) => Ok(()),
        other => Err(format!("{other:?}")),
    });
    assert!(matches!(
        out.unwrap(),
        PushOutcome::Published {
            attempts: 2,
            generation: 2,
            ..
        }
    ));
    assert_eq!(w.current_manifest(&a, &[&a, &b], P1).0.generation, 2);
    assert_eq!(w.current_manifest(&a, &[&a, &b], P2).0.generation, 1);
    assert_eq!(
        w.g(&w.remote, &["rev-list", "--count", "--merges", "main"]),
        "0"
    );
}

// ───────────── T04 恢復 ─────────────

#[test]
fn t04_recover_resolves_unfinished_operations_and_cleans_up() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let storage = w.storage(&a);
    let head0 = storage.fetch_head().unwrap().unwrap();
    let mp = StoragePath::manifest(P2).unwrap();
    // 已推送但未記結果
    let landed = storage
        .prepare(Some(&head0), &[(mp.clone(), b"synthetic".to_vec())])
        .unwrap();
    // 未推送
    let lost = storage
        .prepare(Some(&head0), &[(mp, b"synthetic-2".to_vec())])
        .unwrap();
    {
        let j = Journal::open(&a.db()).unwrap();
        let (o1, o2) = (uuid_like(), uuid_like());
        j.begin_op(&o1, P1, OpKind::Push).unwrap();
        j.mark_publishing(&o1, landed.base(), landed.commit(), 9)
            .unwrap();
        j.begin_op(&o2, P1, OpKind::Push).unwrap();
        j.mark_publishing(&o2, lost.base(), lost.commit(), 9)
            .unwrap();
    }
    storage.publish_prepared(&landed).unwrap();
    // 殘留的暫存檔與一次性 ref
    std::fs::write(a.tmp().join("amagi-tmp-crash-leftover"), b"plaintext").unwrap();
    w.g(
        &a.repo(P1),
        &["update-ref", "refs/amagi/incoming/leftover", "HEAD"],
    );

    let rec = w.run(&a, P1, |e| e.recover()).unwrap();
    let mut states: Vec<_> = rec.iter().map(|r| r.state).collect();
    states.sort_by_key(|s| format!("{s:?}"));
    assert_eq!(states, vec![OpState::Failed, OpState::Succeeded]);
    assert!(Journal::open(&a.db())
        .unwrap()
        .unfinished_ops()
        .unwrap()
        .is_empty());
    assert_eq!(std::fs::read_dir(a.tmp()).unwrap().count(), 0);
    assert_eq!(
        w.g(&a.repo(P1), &["for-each-ref", "refs/amagi/incoming/"]),
        ""
    );
    let _ = b;
}

// ───────────── D12 checkpoint ─────────────

#[test]
fn d12_new_device_gets_checkpoint_and_can_restore() {
    let (mut w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    for i in 0..3 {
        w.commit(&ra, &format!("{i}.txt"), b"i\n", &format!("i{i}"));
        w.run(&a, P1, |e| e.push(false)).unwrap();
    }
    assert_eq!(w.current_manifest(&a, &[&a, &b], P1).0.objects.len(), 4);
    // 新增裝置 C
    let c = w.device("c", &[P1]);
    w.set_trust(&[&a, &b, &c]);
    w.commit(&ra, "c.txt", b"for c\n", "for c");
    let out = w.run(&a, P1, |e| e.push(false)).unwrap();
    assert!(
        matches!(
            out,
            PushOutcome::Published {
                checkpoint: true,
                generation: 5,
                ..
            }
        ),
        "{out:?}"
    );
    let (m, _) = w.current_manifest(&c, &[&a, &b, &c], P1);
    assert_eq!(m.objects.len(), 1);
    let mut r = m.objects[0].recipients.clone();
    r.sort();
    assert_eq!(r, w.trust.device_ids());
    assert!(matches!(
        w.run(&c, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(head(&w, &c.repo(P1)), head(&w, &ra));
    // B 已有舊歷史：checkpoint 之後一般 Pull 仍正常
    assert!(matches!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(head(&w, &b.repo(P1)), head(&w, &ra));
}

// ───────────── 其他邊界 ─────────────

#[test]
fn pull_not_on_branch_only_updates_isolated_ref() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&ra, "n.txt", b"n\n", "n");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.g(&rb, &["checkout", "-q", "-b", "feature"]);
    let before = w.g(&rb, &["rev-parse", "main"]);
    // D18 決定 8：不在選定分支時，選定分支改以帶舊值的 update-ref 快轉（原為 RefusedNotOnBranch、main 不動）；
    // 目前 checkout 的 feature 與工作區不受影響
    assert_eq!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded {
            from: before.clone(),
            to: head(&w, &ra)
        }
    );
    assert_eq!(w.g(&rb, &["rev-parse", "main"]), head(&w, &ra));
    assert_eq!(w.g(&rb, &["rev-parse", "refs/amagi/safety/main"]), before);
    assert_eq!(w.g(&rb, &["symbolic-ref", "HEAD"]), "refs/heads/feature");
    assert_eq!(head(&w, &rb), before);
    assert_eq!(w.g(&rb, &["status", "--porcelain"]), "");
    assert_eq!(
        w.g(&rb, &["rev-parse", "refs/remotes/amagi/main"]),
        head(&w, &ra)
    );
}

#[test]
fn a1_user_hooks_do_not_run_by_default() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let hooks = rb.join(".git").join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let marker = rb.join("HOOK-RAN");
    std::fs::write(
        hooks.join("post-merge"),
        format!(
            "#!/bin/sh\necho ran > \"{}\"\n",
            marker.to_str().unwrap().replace('\\', "/")
        ),
    )
    .unwrap();
    w.commit(&ra, "n.txt", b"n\n", "n");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    assert!(matches!(
        w.run(&b, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert!(!marker.exists(), "使用者 hook 不應被執行");
    // 安全 ref 已記錄 Pull 前的位置
    assert!(w
        .try_g(&rb, &["rev-parse", "refs/amagi/safety/main"])
        .is_some());
}

#[test]
fn restore_refuses_non_empty_target() {
    let (w, a, b) = setup();
    let ra = a.repo(P1);
    w.init_repo(&ra);
    w.commit(&ra, "f.txt", b"f\n", "c1");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let rb = b.repo(P1);
    std::fs::create_dir_all(&rb).unwrap();
    std::fs::write(rb.join("keep.txt"), b"existing user data").unwrap();
    assert!(matches!(
        w.run(&b, P1, |e| e.restore_new()),
        Err(SyncError::TargetExists(_))
    ));
    assert_eq!(
        std::fs::read(rb.join("keep.txt")).unwrap(),
        b"existing user data"
    );
    // 沒有留下 staging 目錄
    let leftovers = std::fs::read_dir(&b.dir)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".amagi-restore")
        })
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn s04_rewind_detected_even_after_mirror_is_recreated() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    let gen1_commit = w.remote_head().unwrap();
    w.commit(&ra, "2.txt", b"2\n", "g2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.run(&b, P1, |e| e.fetch()).unwrap();
    // 鏡像被刪（例如使用者清理），追蹤 ref 一併消失；只剩 journal 記錄的 storage head
    std::fs::remove_dir_all(b.mirror()).unwrap();
    w.set_remote_main(&gen1_commit);
    assert!(matches!(
        w.run(&b, P1, |e| e.fetch()),
        Err(SyncError::StorageRewound)
    ));
}

/// storage 層級的 D11：本裝置從未信任過 P1，但曾驗證過 storage head（因 P2）；
/// storage 分支消失時，P1 的首次 Push 不得重建 storage 分支。
#[test]
fn r1_storage_branch_missing_blocks_first_push_of_another_project() {
    let (w, a, b) = setup();
    let rb2 = b.repo(P2);
    w.init_repo(&rb2);
    w.commit(&rb2, "p2.txt", b"p2\n", "p2");
    assert!(matches!(
        w.run(&b, P2, |e| e.push(false)).unwrap(),
        PushOutcome::Published { .. }
    ));
    w.g(&w.remote, &["update-ref", "-d", "refs/heads/main"]);
    let ra = a.repo(P1);
    let _ = ra;
    let rb1 = b.repo(P1);
    w.init_repo(&rb1);
    w.commit(&rb1, "p1.txt", b"p1\n", "p1");
    assert!(matches!(
        w.run(&b, P1, |e| e.push(false)),
        Err(SyncError::TrustedStateMissing(_))
    ));
    assert_eq!(w.remote_head(), None, "不得重建 storage 分支");
}

// ───────────── S01 撤銷、S06 離線復原金鑰 ─────────────

#[test]
fn s01_revoked_device_cannot_read_new_data() {
    let (mut w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    // A 撤銷 B：之後的發布只加密給 A，並強制發布新 checkpoint
    w.set_trust(&[&a]);
    w.commit(&ra, "after-revoke.txt", b"secret after revoke\n", "after");
    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: true,
            ..
        }
    ));
    let before = head(&w, &rb);
    // B 仍以舊的信任集合嘗試讀取：無法解開新 manifest
    let old_trust = TrustSet::new([a.secret.public(), b.secret.public()]).unwrap();
    let r = w.run_with(&b, P1, &old_trust, |e| e.pull());
    assert!(matches!(r, Err(SyncError::Crypto(_))), "{r:?}");
    assert_eq!(head(&w, &rb), before);
}

#[test]
fn s06_recovery_key_restores_but_cannot_publish() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let ra = a.repo(P1);
    // 產生離線復原金鑰（只作收件者）
    let r = w.device("recovery", &[P1]);
    let trust =
        TrustSet::with_recovery([a.secret.public(), b.secret.public()], [r.secret.public()])
            .unwrap();
    w.commit(&ra, "x.txt", b"x\n", "x");
    assert!(matches!(
        w.run_with(&a, P1, &trust, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: true,
            ..
        }
    ));
    // 新機器只有復原金鑰：可由空目錄還原
    assert!(matches!(
        w.run_with(&r, P1, &trust, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(head(&w, &r.repo(P1)), head(&w, &ra));
    // 但不能發布，也不被接受為簽章者
    w.commit(&r.repo(P1), "y.txt", b"y\n", "y");
    assert!(matches!(
        w.run_with(&r, P1, &trust, |e| e.push(false)),
        Err(SyncError::Unsupported(_))
    ));
    assert!(TrustSet::with_recovery([a.secret.public()], [a.secret.public()]).is_err());
    // 沒有復原金鑰也不在可信清單的機器：連 Engine 都建不起來
    let stranger = w.device("stranger", &[P1]);
    let storage = w.storage(&stranger);
    let mut j = Journal::open(&stranger.db()).unwrap();
    let cfg = w.cfg(&stranger);
    assert!(Engine::new(
        &storage,
        &mut j,
        &stranger.secret,
        &trust,
        &cfg,
        P1,
        w.git()
    )
    .is_err());
}

// ───────────── 審查 m1-core r1 的回歸測試 ─────────────

/// R1（D16）：最新版本由後來被撤銷的裝置簽署、但本機已接受 → 仍可接續並發布新 checkpoint。
#[test]
fn core_r1_revoked_latest_signer_already_accepted_can_rotate() {
    let (mut w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&rb, "from-b.txt", b"b\n", "b");
    w.run(&b, P1, |e| e.push(false)).unwrap();
    assert!(matches!(
        w.run(&a, P1, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    // A 撤銷 B
    let revoked = TrustSet::full([a.secret.public()], [], [b.secret.public()]).unwrap();
    w.trust = revoked.clone();
    // 沒有新 commit 也要能輪替（同時涵蓋 R2）
    let out = w.run(&a, P1, |e| e.push(false)).unwrap();
    assert!(
        matches!(
            out,
            PushOutcome::Published {
                checkpoint: true,
                ..
            }
        ),
        "{out:?}"
    );
    let (m, _) = w.current_manifest(&a, &[&a], P1);
    assert_eq!(m.device_id, a.secret.device_id());
    assert_eq!(m.objects.len(), 1);
    assert_eq!(
        m.objects[0].recipients,
        vec![a.secret.device_id().to_string()]
    );
    // 之後正常同步
    w.commit(&ra, "after.txt", b"after\n", "after");
    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: false,
            ..
        }
    ));
}

/// R1（D16）：被撤銷裝置發布、本機從未接受的版本 → 拒絕，工作區不動。
#[test]
fn core_r1_unseen_publish_by_revoked_device_is_refused() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&rb, "from-b.txt", b"b\n", "b");
    w.run(&b, P1, |e| e.push(false)).unwrap();
    let before = head(&w, &ra);
    let revoked = TrustSet::full([a.secret.public()], [], [b.secret.public()]).unwrap();
    for label in ["fetch", "pull", "push"] {
        let r = w.run_with(&a, P1, &revoked, |e| match label {
            "fetch" => e.fetch().map(|_| ()),
            "pull" => e.pull().map(|_| ()),
            _ => e.push(false).map(|_| ()),
        });
        assert!(
            matches!(r, Err(SyncError::RevokedSigner(_))),
            "{label}：{r:?}"
        );
    }
    assert_eq!(head(&w, &ra), before);
    assert_eq!(w.g(&ra, &["status", "--porcelain"]), "");
}

/// R1（D16）：撤銷並輪替後，以被撤銷者金鑰發布的新內容仍被拒絕。
#[test]
fn core_r1_new_content_signed_by_revoked_key_is_refused() {
    let (mut w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let revoked = TrustSet::full([a.secret.public()], [], [b.secret.public()]).unwrap();
    w.trust = revoked;
    w.run(&a, P1, |e| e.push(false)).unwrap(); // 輪替 checkpoint
    let (cur, digest) = w.current_manifest(&a, &[&a], P1);
    // B 以自己的金鑰接續 A 的最新版本，偽造下一代
    let mut forged = cur.clone();
    forged.device_id = b.secret.device_id().to_string();
    forged.generation += 1;
    forged.previous_manifest_digest = Some(digest);
    forged.operation_id = uuid_like();
    let bytes = w.seal_manifest(&b, &forged, &[&a]);
    w.forge_storage(&[(&StoragePath::manifest(P1).unwrap(), Some(&bytes))]);
    let r = w.run(&a, P1, |e| e.fetch());
    assert!(matches!(r, Err(SyncError::RevokedSigner(_))), "{r:?}");
}

/// R2：加入裝置後沒有新 commit 也發布 checkpoint；專案 commit 不變、只有 generation 前進。
#[test]
fn core_r2_pairing_without_new_commit_publishes_checkpoint() {
    let (mut w, a, b) = setup();
    let tip = bootstrap(&w, &a, &b);
    let c = w.device("c", &[P1]);
    w.set_trust(&[&a, &b, &c]);
    let out = w.run(&a, P1, |e| e.push(false)).unwrap();
    assert!(
        matches!(
            out,
            PushOutcome::Published {
                checkpoint: true,
                generation: 2,
                ..
            }
        ),
        "{out:?}"
    );
    assert_eq!(head(&w, &a.repo(P1)), tip, "專案 commit 不得改變");
    assert_eq!(
        w.run(&c, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(tip.clone())
    );
    // 集合沒變時仍是 no-op
    assert_eq!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::NothingToPush
    );
    // B 已有該版本：Pull 為最新
    assert_eq!(w.run(&b, P1, |e| e.pull()).unwrap(), PullOutcome::UpToDate);
}

/// 包住 GitStorage：發布成功後，第一次讀回時注入錯誤（模擬網路中斷）。
struct FlakyAfterPublish {
    inner: amagi_storage_git::GitStorage,
    published: std::cell::Cell<bool>,
    failed_once: std::cell::Cell<bool>,
}

impl StorageProvider for FlakyAfterPublish {
    fn fetch_head(&self) -> Result<Option<String>, amagi_storage_git::StorageError> {
        if self.published.get() && !self.failed_once.get() {
            self.failed_once.set(true);
            return Err(amagi_storage_git::StorageError::Io(
                "synthetic network failure".into(),
            ));
        }
        self.inner.fetch_head()
    }
    fn last_verified_head(&self) -> Result<Option<String>, amagi_storage_git::StorageError> {
        self.inner.last_verified_head()
    }
    fn read(
        &self,
        head: &str,
        path: &StoragePath,
    ) -> Result<Option<Vec<u8>>, amagi_storage_git::StorageError> {
        self.inner.read(head, path)
    }
    fn prepare(
        &self,
        base: Option<&str>,
        files: &[(StoragePath, Vec<u8>)],
    ) -> Result<amagi_storage_git::PreparedPublish, amagi_storage_git::StorageError> {
        self.inner.prepare(base, files)
    }
    fn publish_prepared(
        &self,
        p: &amagi_storage_git::PreparedPublish,
    ) -> Result<amagi_storage_git::PublishOutcome, amagi_storage_git::StorageError> {
        let r = self.inner.publish_prepared(p);
        if matches!(r, Ok(amagi_storage_git::PublishOutcome::Published { .. })) {
            self.published.set(true);
        }
        r
    }
    fn contains(&self, head: &str, commit: &str) -> Result<bool, amagi_storage_git::StorageError> {
        self.inner.contains(head, commit)
    }
    fn versions_of(
        &self,
        head: &str,
        path: &StoragePath,
        stop_at: Option<&str>,
    ) -> Result<Vec<String>, amagi_storage_git::StorageError> {
        self.inner.versions_of(head, path, stop_at)
    }
    fn cleanup(&self) -> Result<usize, amagi_storage_git::StorageError> {
        self.inner.cleanup()
    }
}

/// R3：推送成功但讀回失敗 → 記為未知、保留查證資格；recover 查證為成功，不重複發布。
#[test]
fn core_r3_readback_failure_after_publish_stays_recoverable() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    w.commit(&a.repo(P1), "n.txt", b"n\n", "n");
    let commits_before = w.remote_commits();
    let flaky = FlakyAfterPublish {
        inner: w.storage(&a),
        published: std::cell::Cell::new(false),
        failed_once: std::cell::Cell::new(false),
    };
    let r = {
        let mut j = Journal::open(&a.db()).unwrap();
        let cfg = w.cfg(&a);
        let mut e = Engine::new(&flaky, &mut j, &a.secret, &w.trust, &cfg, P1, w.git()).unwrap();
        e.push(false)
    };
    assert!(matches!(r, Err(SyncError::PublishUnknown { .. })), "{r:?}");
    assert_eq!(w.remote_commits(), commits_before + 1, "遠端確實已寫入");
    let pending = Journal::open(&a.db()).unwrap().unfinished_ops().unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].state, OpState::Unknown);
    let rec = w.run(&a, P1, |e| e.recover()).unwrap();
    assert_eq!(rec.len(), 1);
    assert_eq!(rec[0].state, OpState::Succeeded);
    assert_eq!(w.remote_commits(), commits_before + 1, "查證不得重新發布");
    assert_eq!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::NothingToPush
    );
}

/// R3：遠端分支消失時，recover 不把已推送的操作定案為失敗。
#[test]
fn core_r3_recover_keeps_unknown_when_storage_branch_missing() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let storage = w.storage(&a);
    let head0 = storage.fetch_head().unwrap().unwrap();
    let p = storage
        .prepare(
            Some(&head0),
            &[(StoragePath::manifest(P2).unwrap(), b"x".to_vec())],
        )
        .unwrap();
    let op = uuid_like();
    {
        let j = Journal::open(&a.db()).unwrap();
        j.begin_op(&op, P1, OpKind::Push).unwrap();
        j.mark_publishing(&op, p.base(), p.commit(), 9).unwrap();
    }
    w.g(&w.remote, &["update-ref", "-d", "refs/heads/main"]);
    let rec = w.run(&a, P1, |e| e.recover()).unwrap();
    assert_eq!(rec[0].state, OpState::Unknown);
    assert_eq!(
        Journal::open(&a.db())
            .unwrap()
            .unfinished_ops()
            .unwrap()
            .len(),
        1
    );
}

/// R3 殘留項（審查 m1-core r2）：推送成功、讀回失敗，且連「記為未知」都寫入失敗時，
/// 操作仍須保留在未定案清單（publishing＋planned commit），之後 recover 可查證、不重發。
#[test]
fn core_r3_unknown_write_failure_keeps_operation_recoverable() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    w.commit(&a.repo(P1), "n.txt", b"n\n", "n");
    let commits_before = w.remote_commits();
    // 合成資料庫上的 trigger：只讓「改為 unknown」的更新失敗
    {
        let c = rusqlite::Connection::open(a.db()).unwrap();
        c.execute_batch(
            "CREATE TRIGGER fail_unknown BEFORE UPDATE ON operations
             WHEN NEW.state = 'unknown'
             BEGIN SELECT RAISE(ABORT, 'synthetic Unknown journal write failure'); END;",
        )
        .unwrap();
    }
    let flaky = FlakyAfterPublish {
        inner: w.storage(&a),
        published: std::cell::Cell::new(false),
        failed_once: std::cell::Cell::new(false),
    };
    let r = {
        let mut j = Journal::open(&a.db()).unwrap();
        let cfg = w.cfg(&a);
        let mut e = Engine::new(&flaky, &mut j, &a.secret, &w.trust, &cfg, P1, w.git()).unwrap();
        e.push(false)
    };
    match &r {
        Err(SyncError::PublishUnknown { detail, .. }) => {
            assert!(
                detail.contains("synthetic Unknown journal write failure"),
                "{detail}"
            )
        }
        other => panic!("應為 PublishUnknown：{other:?}"),
    }
    assert_eq!(w.remote_commits(), commits_before + 1, "遠端確實已寫入");
    let pending = Journal::open(&a.db()).unwrap().unfinished_ops().unwrap();
    assert_eq!(pending.len(), 1, "操作必須保留查證資格");
    assert_eq!(pending[0].state, OpState::Publishing);
    assert!(pending[0].planned_commit.is_some());
    // 故障排除後重開查證
    rusqlite::Connection::open(a.db())
        .unwrap()
        .execute_batch("DROP TRIGGER fail_unknown;")
        .unwrap();
    let rec = w.run(&a, P1, |e| e.recover()).unwrap();
    assert_eq!(rec.len(), 1);
    assert_eq!(rec[0].state, OpState::Succeeded);
    assert_eq!(w.remote_commits(), commits_before + 1, "查證不得重新發布");
}
