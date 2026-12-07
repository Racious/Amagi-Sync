//! M2 步驟 4（D20）：裝置生命週期——待輪替、新裝置信任錨點、已撤銷簽署者版本的檢視與接受。
//! 全部為合成資料與本機 bare storage；不連網。

mod common;

use amagi_crypto::CryptoError;
use amagi_journal::{Journal, OpKind, TrustAnchor};
use amagi_storage_git::StoragePath;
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
fn bootstrap(w: &World, a: &Dev, b: &Dev, project: &str) -> String {
    let ra = a.repo(project);
    w.init_repo(&ra);
    let c = w.commit(&ra, "README.md", b"synthetic project\n", "c1");
    assert!(matches!(
        w.run(a, project, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: true,
            ..
        }
    ));
    assert_eq!(
        w.run(b, project, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(c.clone())
    );
    c
}

fn head(w: &World, repo: &std::path::Path) -> String {
    w.g(repo, &["rev-parse", "HEAD"])
}

fn ids(devs: &[&Dev]) -> Vec<String> {
    let mut v: Vec<String> = devs
        .iter()
        .map(|d| d.secret.device_id().to_string())
        .collect();
    v.sort();
    v
}

fn uuid_like() -> String {
    amagi_crypto::DeviceSecret::generate()
        .device_id()
        .to_string()
}

// ───────────── 案例 1、2：待輪替 ─────────────

/// 案例 1：新增裝置後 A 的 status 顯示待輪替（missing 含新裝置）；輪替前新裝置得到「尚未加密給本機」；
/// 輪替後狀態消失，新裝置可還原且 SHA 一致。
#[test]
fn d20_added_device_shows_pending_rotation_until_rotated_then_restores() {
    let (mut w, a, b) = setup();
    bootstrap(&w, &a, &b, P1);
    let d = w.device("d", &[P1]);
    assert_eq!(w.run(&a, P1, |e| e.status()).unwrap().rotation, None);
    w.set_trust(&[&a, &b, &d]);
    let s = w.run(&a, P1, |e| e.status()).unwrap();
    assert_eq!(
        s.rotation,
        Some(Rotation {
            extra: vec![],
            missing: ids(&[&d]),
        })
    );
    // 輪替前：新裝置無法解開 manifest，錯誤型別為 NotARecipient（不比對字串）
    let r = w.run(&d, P1, |e| e.restore_new());
    assert!(
        matches!(r, Err(SyncError::Crypto(CryptoError::NotARecipient))),
        "{r:?}"
    );
    assert!(!d.repo(P1).exists());
    // 輪替（沒有新 commit 也發布完整 checkpoint）
    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: true,
            ..
        }
    ));
    assert_eq!(w.run(&a, P1, |e| e.status()).unwrap().rotation, None);
    assert!(matches!(
        w.run(&d, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(head(&w, &d.repo(P1)), head(&w, &a.repo(P1)));
}

/// 案例 2：撤銷後 status 顯示 extra 含被撤銷裝置；輪替後被撤銷裝置解不開新 manifest 與新物件；
/// 未輪替的專案持續顯示待輪替。
#[test]
fn d20_revoked_device_shows_extra_and_cannot_read_after_rotation() {
    let (mut w, a, b) = setup();
    bootstrap(&w, &a, &b, P1);
    bootstrap(&w, &a, &b, P2);
    w.trust = TrustSet::full([a.secret.public()], [], [b.secret.public()]).unwrap();
    for p in [P1, P2] {
        assert_eq!(
            w.run(&a, p, |e| e.status()).unwrap().rotation,
            Some(Rotation {
                extra: ids(&[&b]),
                missing: vec![],
            }),
            "{p}"
        );
    }
    // 只輪替 P1
    w.commit(&a.repo(P1), "after.txt", b"after revoke\n", "after");
    assert!(matches!(
        w.run(&a, P1, |e| e.push(false)).unwrap(),
        PushOutcome::Published {
            checkpoint: true,
            ..
        }
    ));
    assert_eq!(w.run(&a, P1, |e| e.status()).unwrap().rotation, None);
    assert!(w.run(&a, P2, |e| e.status()).unwrap().rotation.is_some());
    // B 解不開新 manifest 與新物件
    let man = w.remote_file(&StoragePath::manifest(P1).unwrap());
    assert!(matches!(
        amagi_crypto::decrypt_bytes_checked(&man, b.secret.identity(), 1 << 22),
        Err(CryptoError::NotARecipient)
    ));
    let (m, _) = w.current_manifest(&a, &[&a], P1);
    assert_eq!(m.objects.len(), 1);
    assert_eq!(m.objects[0].recipients, ids(&[&a]));
    let obj = w.remote_file(&StoragePath::object(P1, &m.objects[0].object_id).unwrap());
    assert!(matches!(
        amagi_crypto::decrypt_bytes_checked(&obj, b.secret.identity(), 1 << 30),
        Err(CryptoError::NotARecipient)
    ));
    // B 以舊的信任集合也拉不到
    let old = TrustSet::new([a.secret.public(), b.secret.public()]).unwrap();
    let before = head(&w, &b.repo(P1));
    assert!(matches!(
        w.run_with(&b, P1, &old, |e| e.pull()),
        Err(SyncError::Crypto(CryptoError::NotARecipient))
    ));
    assert_eq!(head(&w, &b.repo(P1)), before);
}

// ───────────── 案例 7：信任錨點 ─────────────

fn anchor_of(w: &World, dev: &Dev, project: &str) -> TrustAnchor {
    let _ = w;
    let j = Journal::open(&dev.db()).unwrap();
    let t = j.trust(project).unwrap().unwrap();
    TrustAnchor {
        project_id: project.into(),
        generation: t.generation,
        manifest_digest: t.manifest_digest,
        storage_head: t.storage_head,
        branches: vec!["main".into()],
        tags: vec![],
        signer_device_id: dev.secret.device_id().into(),
    }
}

fn put_anchor(dev: &Dev, a: &TrustAnchor) {
    Journal::open(&dev.db())
        .unwrap()
        .record_anchors(std::slice::from_ref(a))
        .unwrap();
}

fn via_anchor(dev: &Dev, project: &str) -> Option<bool> {
    Journal::open(&dev.db())
        .unwrap()
        .first_trust_via_anchor(project)
        .unwrap()
}

/// 案例 7：有錨點的新裝置還原成功並標記「經錨點」；沒有錨點維持 TOFU 並標記為未經錨點；
/// 保管庫回滾到錨點之前、錨點之後的 manifest 早於錨點、錨點同代換成另一份合法簽章的 manifest、
/// 錨點 digest 與實際不符 → 皆拒絕，且不建立專案目錄。
#[test]
fn d20_anchor_is_enforced_on_first_trust() {
    let mut w = World::new();
    let a = w.device("a", &[P1]);
    let b = w.device("b", &[P1]);
    let devs: Vec<Dev> = ["n1", "n2", "n3", "n4", "n5", "n6", "n7"]
        .iter()
        .map(|n| w.device(n, &[P1]))
        .collect();
    let all: Vec<&Dev> = [&a, &b].into_iter().chain(devs.iter()).collect();
    // 所有測試裝置都在可信清單（排除解密因素，只測錨點）
    w.set_trust(&all);
    let ra = a.repo(P1);
    w.init_repo(&ra);
    let man_path = StoragePath::manifest(P1).unwrap();
    w.commit(&ra, "1.txt", b"1\n", "g1");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    w.commit(&ra, "2.txt", b"2\n", "g2");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let gen2_commit = w.remote_head().unwrap();
    let gen2_bytes = w.remote_file(&man_path);
    w.commit(&ra, "3.txt", b"3\n", "g3");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let anchor = anchor_of(&w, &a, P1);
    assert_eq!(anchor.generation, 3);
    let good = w.remote_head().unwrap();
    let (n1, n2, n3, n4, n5, n6, n7) = (
        &devs[0], &devs[1], &devs[2], &devs[3], &devs[4], &devs[5], &devs[6],
    );

    // 1. 有錨點 → 還原成功、標記經錨點
    put_anchor(n1, &anchor);
    assert!(matches!(
        w.run(n1, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(via_anchor(n1, P1), Some(true));
    assert_eq!(head(&w, &n1.repo(P1)), head(&w, &ra));

    // 2. 沒有錨點 → TOFU，標記未經錨點
    assert!(matches!(
        w.run(n2, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(via_anchor(n2, P1), Some(false));

    // 3. 保管庫被回滾到錨點之前（storage 分支退回第 2 代的 commit）→ 拒絕
    put_anchor(n3, &anchor);
    w.set_remote_main(&gen2_commit);
    let r = w.run(n3, P1, |e| e.restore_new());
    assert!(matches!(r, Err(SyncError::AnchorRejected(_))), "{r:?}");
    assert!(!n3.repo(P1).exists());
    assert_eq!(via_anchor(n3, P1), None);
    w.set_remote_main(&good);

    // 4. 新的 storage commit 帶回第 2 代（合法簽章）的 manifest：generation 早於錨點 → 拒絕
    w.forge_storage(&[(&man_path, Some(&gen2_bytes))]);
    put_anchor(n4, &anchor);
    let r = w.run(n4, P1, |e| e.restore_new());
    assert!(matches!(r, Err(SyncError::AnchorRejected(_))), "{r:?}");
    assert!(!n4.repo(P1).exists());
    w.set_remote_main(&good);

    // 5. 錨點同一代換成另一份合法簽章、但 digest 不同的 manifest → 拒絕
    let (cur, _) = w.current_manifest(&a, &[&a], P1);
    let mut fork = cur.clone();
    fork.created_at += 1;
    fork.operation_id = uuid_like();
    let forged = w.seal_manifest(&a, &fork, &all);
    w.forge_storage(&[(&man_path, Some(&forged))]);
    put_anchor(n5, &anchor);
    let r = w.run(n5, P1, |e| e.restore_new());
    assert!(matches!(r, Err(SyncError::AnchorRejected(_))), "{r:?}");
    assert!(!n5.repo(P1).exists());
    w.set_remote_main(&good);

    // 6. 錨點的 digest 與錨點 storage head 上的 manifest 不符（之後還有新版本）→ 拒絕
    w.commit(&ra, "4.txt", b"4\n", "g4");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let mut wrong = anchor.clone();
    wrong.manifest_digest = "ab".repeat(32);
    put_anchor(n6, &wrong);
    let r = w.run(n6, P1, |e| e.restore_new());
    assert!(matches!(r, Err(SyncError::AnchorRejected(_))), "{r:?}");
    assert!(!n6.repo(P1).exists());
    // 正確的錨點（較新，只許前進）→ 自錨點起逐代驗證後可還原
    put_anchor(n6, &anchor_of(&w, &a, P1));
    assert!(matches!(
        w.run(n6, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(via_anchor(n6, P1), Some(true));
    // 錨點較舊（第 3 代）、目前較新（第 4 代）：自錨點逐代驗證通過後可還原
    put_anchor(n7, &anchor);
    assert!(matches!(
        w.run(n7, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(_)
    ));
    assert_eq!(via_anchor(n7, P1), Some(true));
    assert_eq!(head(&w, &n7.repo(P1)), head(&w, &ra));
}

// ───────────── 案例 9、10：已撤銷簽署者 ─────────────

/// 快照：專案 repo 全部 ref、信任點、快取、操作紀錄、storage head 記錄、接受紀錄。
fn snapshot(w: &World, dev: &Dev, project: &str) -> String {
    let refs = w.g(
        &dev.repo(project),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let j = Journal::open(&dev.db()).unwrap();
    format!(
        "{refs}\n{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
        j.trust(project).unwrap(),
        j.published_cache(project).unwrap(),
        j.history(project).unwrap(),
        j.storage(S).unwrap(),
        j.revoked_acceptances(project).unwrap(),
    )
}

/// 案例 9：`inspect_revoked` 列出正確的 generation／signer；呼叫前後 ref、信任點、快取、操作紀錄完全相同。
#[test]
fn d20_inspect_revoked_lists_versions_and_writes_nothing() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b, P1);
    let rb = b.repo(P1);
    w.commit(&rb, "b1.txt", b"b1\n", "b1");
    w.run(&b, P1, |e| e.push(false)).unwrap(); // 第 2 代，A 尚未接受
    let (m2, d2) = w.current_manifest(&a, &[&b], P1);
    let revoked = TrustSet::full([a.secret.public()], [], [b.secret.public()]).unwrap();
    let before = snapshot(&w, &a, P1);
    let r = w
        .run_with(&a, P1, &revoked, |e| e.inspect_revoked())
        .unwrap();
    assert_eq!(snapshot(&w, &a, P1), before);
    assert_eq!(r.trusted_generation, 1);
    assert_eq!(r.versions.len(), 1);
    assert_eq!(r.revoked_count, 1);
    let v = &r.versions[0];
    assert_eq!(
        (v.generation, v.digest.as_str(), v.signer.as_str()),
        (2, d2.as_str(), b.secret.device_id())
    );
    assert!(v.signer_revoked && !v.accepted);
    assert_eq!(r.latest_refs, m2.target_refs);
    // 再呼叫一次仍不變；Fetch 照舊被拒
    w.run_with(&a, P1, &revoked, |e| e.inspect_revoked())
        .unwrap();
    assert_eq!(snapshot(&w, &a, P1), before);
    assert!(matches!(
        w.run_with(&a, P1, &revoked, |e| e.fetch()),
        Err(SyncError::RevokedSigner(_))
    ));
}

/// 案例 10：接受至某版本後 Fetch 成功到該版本；已撤銷裝置其後再發布的版本仍被拒；
/// digest 不在鏈上或非完整 digest → 拒絕且不留紀錄；接受動作留下操作紀錄；只接受到指定的 generation 為止。
#[test]
fn d20_accept_revoked_only_up_to_digest_and_is_logged() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b, P1);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    w.commit(&rb, "b1.txt", b"b1\n", "b1");
    w.run(&b, P1, |e| e.push(false)).unwrap(); // 第 2 代
    let (_, d2) = w.current_manifest(&a, &[&b], P1);
    let c3 = w.commit(&rb, "b2.txt", b"b2\n", "b2");
    w.run(&b, P1, |e| e.push(false)).unwrap(); // 第 3 代
    let (_, d3) = w.current_manifest(&a, &[&b], P1);
    let revoked = TrustSet::full([a.secret.public()], [], [b.secret.public()]).unwrap();
    let before = snapshot(&w, &a, P1);
    // 非完整 digest、不在鏈上的 digest、信任點本身 → 拒絕，不留任何紀錄
    for bad in [&d2[..12], &"ef".repeat(32), "ZZ"] {
        let r = w.run_with(&a, P1, &revoked, |e| e.accept_revoked(bad));
        assert!(matches!(r, Err(SyncError::Unsupported(_))), "{bad}: {r:?}");
    }
    let (_, d1) = {
        let j = Journal::open(&a.db()).unwrap();
        let t = j.trust(P1).unwrap().unwrap();
        ((), t.manifest_digest)
    };
    assert!(w
        .run_with(&a, P1, &revoked, |e| e.accept_revoked(&d1))
        .is_err());
    assert_eq!(snapshot(&w, &a, P1), before);

    // 只接受到第 2 代：第 3 代（同為已撤銷裝置簽署）仍被拒
    let acc = w
        .run_with(&a, P1, &revoked, |e| e.accept_revoked(&d2))
        .unwrap();
    assert_eq!((acc.generation, acc.versions), (2, 1));
    let h = Journal::open(&a.db()).unwrap().history(P1).unwrap();
    assert_eq!(h[0].kind, OpKind::AcceptRevoked);
    assert_eq!(h[0].generation, Some(2));
    assert!(h[0].detail.as_deref().unwrap().contains(&d2));
    let r = w.run_with(&a, P1, &revoked, |e| e.fetch());
    assert!(matches!(r, Err(SyncError::RevokedSigner(_))), "{r:?}");
    let insp = w
        .run_with(&a, P1, &revoked, |e| e.inspect_revoked())
        .unwrap();
    assert_eq!(
        insp.versions.iter().map(|v| v.accepted).collect::<Vec<_>>(),
        [true, false]
    );

    // 接受到第 3 代 → Fetch／Pull 成功到該版本
    let acc = w
        .run_with(&a, P1, &revoked, |e| e.accept_revoked(&d3))
        .unwrap();
    assert_eq!((acc.generation, acc.versions), (3, 2));
    let f = w.run_with(&a, P1, &revoked, |e| e.fetch()).unwrap();
    assert_eq!(f.generation, Some(3));
    assert!(matches!(
        w.run_with(&a, P1, &revoked, |e| e.pull()).unwrap(),
        PullOutcome::FastForwarded { .. }
    ));
    assert_eq!(head(&w, &ra), c3);

    // 已撤銷裝置其後再發布（接續第 3 代、加密給 A）→ 仍被拒
    let (cur, digest) = w.current_manifest(&a, &[&b], P1);
    let mut forged = cur.clone();
    forged.generation += 1;
    forged.previous_manifest_digest = Some(digest);
    forged.operation_id = uuid_like();
    forged.created_at += 1;
    let bytes = w.seal_manifest(&b, &forged, &[&a, &b]);
    w.forge_storage(&[(&StoragePath::manifest(P1).unwrap(), Some(&bytes))]);
    let r = w.run_with(&a, P1, &revoked, |e| e.fetch());
    assert!(matches!(r, Err(SyncError::RevokedSigner(_))), "{r:?}");
    assert_eq!(head(&w, &ra), c3);
}

// ───────────── M2 r1 審查回歸（R1）：已匯入錨點的專案，遠端缺失時不得當成「從未發布」 ─────────────

/// R1 用快照：遠端 storage head、信任點、已發布快取、專案 repo 全部 ref。
fn m2r1_guarded(w: &World, dev: &Dev, project: &str) -> String {
    let refs = w.g(
        &dev.repo(project),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    );
    let j = Journal::open(&dev.db()).unwrap();
    format!(
        "{:?}\n{refs}\n{:?}\n{:?}",
        w.remote_head(),
        j.trust(project).unwrap(),
        j.published_cache(project).unwrap(),
    )
}

/// R1：B 已匯入 A 的錨點、尚無信任點；遠端此專案的 manifest 被刪除。
/// Fetch 與 Push 都必須在任何 prepare／publish 之前以 AnchorRejected 拒絕，遠端與本機狀態不變。
#[test]
fn m2r1_anchor_with_missing_manifest_rejects_before_publish() {
    let (w, a, b) = setup();
    w.init_repo(&a.repo(P1));
    w.commit(&a.repo(P1), "a.txt", b"trusted A", "a");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    put_anchor(&b, &anchor_of(&w, &a, P1));
    w.init_repo(&b.repo(P1));
    w.commit(&b.repo(P1), "b.txt", b"new B", "b");
    w.forge_storage(&[(&StoragePath::manifest(P1).unwrap(), None)]);
    let before = m2r1_guarded(&w, &b, P1);
    let fetch = w.run(&b, P1, |e| e.fetch());
    assert!(
        matches!(fetch, Err(SyncError::AnchorRejected(_))),
        "{fetch:?}"
    );
    let push = w.run(&b, P1, |e| e.push(false));
    assert!(
        matches!(push, Err(SyncError::AnchorRejected(_))),
        "{push:?}"
    );
    assert_eq!(m2r1_guarded(&w, &b, P1), before, "遠端或本機狀態被改動");
}

/// R1：B 已匯入錨點；整條 storage 分支消失。Fetch／Push 皆拒絕，遠端仍不存在、本機狀態不變。
#[test]
fn m2r1_anchor_with_missing_storage_branch_rejects_before_publish() {
    let (w, a, b) = setup();
    w.init_repo(&a.repo(P1));
    w.commit(&a.repo(P1), "a.txt", b"trusted A", "a");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    put_anchor(&b, &anchor_of(&w, &a, P1));
    w.init_repo(&b.repo(P1));
    w.commit(&b.repo(P1), "b.txt", b"new B", "b");
    w.g(&w.remote, &["update-ref", "-d", "refs/heads/main"]);
    let before = m2r1_guarded(&w, &b, P1);
    let fetch = w.run(&b, P1, |e| e.fetch());
    assert!(
        matches!(fetch, Err(SyncError::AnchorRejected(_))),
        "{fetch:?}"
    );
    let push = w.run(&b, P1, |e| e.push(false));
    assert!(
        matches!(push, Err(SyncError::AnchorRejected(_))),
        "{push:?}"
    );
    assert_eq!(m2r1_guarded(&w, &b, P1), before, "遠端或本機狀態被改動");
    assert_eq!(w.remote_head(), None);
}
