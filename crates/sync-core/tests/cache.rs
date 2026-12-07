//! M2 步驟 3（D19、T08）：最後確認的已發布狀態快取與離線狀態查詢。
//! 全部為合成 repo、執行時產生的測試金鑰、本機 bare storage。

mod common;

use amagi_journal::{Journal, OpState, PublishedCache};
use amagi_storage_git::{
    PreparedPublish, PublishOutcome, StorageError, StoragePath, StorageProvider,
};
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
        PushOutcome::Published { generation: 1, .. }
    ));
    assert_eq!(
        w.run(b, P1, |e| e.restore_new()).unwrap(),
        PullOutcome::Initialized(c2.clone())
    );
    c2
}

fn cache(dev: &Dev, project: &str) -> Option<PublishedCache> {
    Journal::open(&dev.db())
        .unwrap()
        .published_cache(project)
        .unwrap()
}

fn go_offline(w: &World) -> std::path::PathBuf {
    let away = w.root.join("storage-offline.git");
    std::fs::rename(&w.remote, &away).unwrap();
    away
}

/// 任何呼叫都 panic 的 storage：證明 `status_cached` 完全不碰 storage（含本機鏡像）。
struct NoStorage;

impl StorageProvider for NoStorage {
    fn fetch_head(&self) -> Result<Option<String>, StorageError> {
        panic!("status_cached 不得呼叫 fetch_head")
    }
    fn last_verified_head(&self) -> Result<Option<String>, StorageError> {
        panic!("status_cached 不得讀鏡像")
    }
    fn read(&self, _: &str, _: &StoragePath) -> Result<Option<Vec<u8>>, StorageError> {
        panic!("status_cached 不得讀 storage")
    }
    fn prepare(
        &self,
        _: Option<&str>,
        _: &[(StoragePath, Vec<u8>)],
    ) -> Result<PreparedPublish, StorageError> {
        panic!("status_cached 不得 prepare")
    }
    fn publish_prepared(&self, _: &PreparedPublish) -> Result<PublishOutcome, StorageError> {
        panic!("status_cached 不得發布")
    }
    fn contains(&self, _: &str, _: &str) -> Result<bool, StorageError> {
        panic!("status_cached 不得查 storage")
    }
    fn versions_of(
        &self,
        _: &str,
        _: &StoragePath,
        _: Option<&str>,
    ) -> Result<Vec<String>, StorageError> {
        panic!("status_cached 不得列版本")
    }
    fn cleanup(&self) -> Result<usize, StorageError> {
        panic!("status_cached 不得清理 storage")
    }
}

fn cached_status(w: &World, dev: &Dev, project: &str) -> Option<CachedStatus> {
    let mut j = Journal::open(&dev.db()).unwrap();
    let cfg = w.cfg(dev);
    let mut e = Engine::new(
        &NoStorage,
        &mut j,
        &dev.secret,
        &w.trust,
        &cfg,
        project,
        w.git(),
    )
    .unwrap();
    e.status_cached().unwrap()
}

// ───────────── 快取寫入時機 ─────────────

#[test]
fn t08_cache_follows_successful_fetch_and_push() {
    let (w, a, b) = setup();
    let c2 = bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    // 發布端：Push 成功後快取＝manifest
    let (m1, _) = w.current_manifest(&a, &[&a, &b], P1);
    let ca = cache(&a, P1).expect("Push 成功後應有快取");
    assert_eq!(ca.generation, 1);
    assert_eq!(ca.refs, m1.target_refs);
    assert_eq!(Some(ca.storage_head.clone()), w.remote_head());
    // 接收端：還原（Fetch）成功後快取＝manifest 的 ref 集合
    let cb = cache(&b, P1).expect("Fetch 成功後應有快取");
    assert_eq!(cb.refs, m1.target_refs);
    assert_eq!(cb.refs.get("refs/heads/main"), Some(&c2));

    // A 再發布 → A 的快取前進；B 尚未 Fetch → 不變
    let c3 = w.commit(&ra, "c3.txt", b"c3\n", "c3");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let ca = cache(&a, P1).unwrap();
    assert_eq!(ca.generation, 2);
    assert_eq!(ca.refs.get("refs/heads/main"), Some(&c3));
    assert_eq!(cache(&b, P1).unwrap().generation, 1);
    // B Fetch 後前進；Fetch 不碰工作區
    let head_b = w.g(&rb, &["rev-parse", "HEAD"]);
    w.run(&b, P1, |e| e.fetch()).unwrap();
    let cb = cache(&b, P1).unwrap();
    assert_eq!(cb.generation, 2);
    assert_eq!(cb.refs, w.current_manifest(&b, &[&a, &b], P1).0.target_refs);
    assert_eq!(w.g(&rb, &["rev-parse", "HEAD"]), head_b);
    // 其他專案沒有快取
    assert!(cache(&b, P2).is_none());
}

#[test]
fn t08_failed_fetch_and_offline_actions_do_not_touch_cache() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let before = cache(&b, P1).unwrap();

    // 離線：Fetch／Status／Pull／Push 一律以 storage 連線錯誤失敗，快取不變
    let away = go_offline(&w);
    w.commit(&rb, "offline.txt", b"offline\n", "offline");
    let offline = |r: Result<(), SyncError>, label: &str| match r {
        Err(SyncError::Storage(e)) if e.is_unreachable() => {}
        other => panic!("{label} 離線應回報連不上保管庫：{other:?}"),
    };
    offline(w.run(&b, P1, |e| e.fetch()).map(|_| ()), "fetch");
    offline(w.run(&b, P1, |e| e.status()).map(|_| ()), "status");
    offline(w.run(&b, P1, |e| e.pull()).map(|_| ()), "pull");
    // Push 不得以快取代替連網確認（否則會進到發布階段、留下 publishing／unknown 操作）
    offline(w.run(&b, P1, |e| e.push(false)).map(|_| ()), "push");
    let j = Journal::open(&b.db()).unwrap();
    assert!(j.unfinished_ops().unwrap().is_empty());
    assert!(j
        .history(P1)
        .unwrap()
        .iter()
        .all(|o| o.planned_commit.is_none() || o.state == OpState::Succeeded));
    drop(j);
    assert_eq!(cache(&b, P1).unwrap(), before);
    std::fs::rename(&away, &w.remote).unwrap();

    // 鏈接不符的偽造 manifest（簽章有效）：Fetch 失敗、快取不變
    let man_path = StoragePath::manifest(P1).unwrap();
    let (cur, _) = w.current_manifest(&b, &[&a, &b], P1);
    let good_head = w.remote_head().unwrap();
    let mut broken = cur.clone();
    broken.generation = 2;
    broken.previous_manifest_digest = Some("cd".repeat(32));
    broken.operation_id = "99999999-9999-4999-8999-999999999999".into();
    let bytes = w.seal_manifest(&a, &broken, &[&a, &b]);
    w.forge_storage(&[(&man_path, Some(&bytes))]);
    assert!(w.run(&b, P1, |e| e.fetch()).is_err());
    assert_eq!(cache(&b, P1).unwrap(), before);
    w.set_remote_main(&good_head);

    // 合法發布、但新物件被刪除：驗證鏈通過後套用物件失敗 → 快取不變
    w.commit(&ra, "c3.txt", b"c3\n", "c3");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    let (m2, _) = w.current_manifest(&a, &[&a, &b], P1);
    let newest = m2.objects.last().unwrap();
    let obj = StoragePath::object(P1, &newest.object_id).unwrap();
    w.forge_storage(&[(&obj, None)]);
    assert!(w.run(&b, P1, |e| e.fetch()).is_err());
    assert_eq!(cache(&b, P1).unwrap(), before);
}

// ───────────── status_cached ─────────────

#[test]
fn t08_status_cached_never_touches_storage_and_reflects_local_state() {
    let (w, a, b) = setup();
    let c2 = bootstrap(&w, &a, &b);
    let (ra, rb) = (a.repo(P1), b.repo(P1));
    let before = cache(&b, P1).unwrap();

    // 遠端之後前進（B 不知道）；B 離線、遠端與 B 的鏡像都搬走
    let c3 = w.commit(&ra, "c3.txt", b"c3\n", "c3");
    w.run(&a, P1, |e| e.push(false)).unwrap();
    go_offline(&w);
    std::fs::rename(b.mirror(), b.dir.join("mirror-away.git")).unwrap();

    // 本機新增 commit 後即時反映（Ahead），已發布值為離線前的確認值（不是遠端之後的 c3）
    let local = w.commit(&rb, "local.txt", b"local\n", "local");
    let s = cached_status(&w, &b, P1).expect("有快取");
    assert_eq!(s.confirmed_at, before.confirmed_at);
    assert_eq!(s.report.fetched.published.as_deref(), Some(c2.as_str()));
    assert_ne!(s.report.fetched.published.as_deref(), Some(c3.as_str()));
    assert_eq!(s.report.fetched.generation, Some(1));
    assert_eq!(s.report.fetched.applied, 0);
    assert_eq!(s.report.preflight.local.as_deref(), Some(local.as_str()));
    assert_eq!(s.report.relation, Some(Relation::Ahead(1)));
    assert_eq!(s.report.refs.len(), 1);
    assert_eq!(s.report.refs[0].relation, Some(Relation::Ahead(1)));
    assert!(!s.report.preflight.dirty);
    // 工作區變更即時反映
    std::fs::write(rb.join("wip.txt"), b"wip").unwrap();
    assert!(cached_status(&w, &b, P1).unwrap().report.preflight.dirty);
    // 離線查詢不推進確認時間
    assert_eq!(cache(&b, P1).unwrap(), before);
}

#[test]
fn t08_status_cached_none_without_cache_and_missing_object_is_unknown() {
    let (w, a, b) = setup();
    bootstrap(&w, &a, &b);
    // 從未確認過的專案：None
    let r2 = b.repo(P2);
    w.init_repo(&r2);
    w.commit(&r2, "x.txt", b"x\n", "x");
    assert!(cached_status(&w, &b, P2).is_none());

    // 快取中的 SHA 在本機物件庫不存在：關係為 None（不報錯、不當成相同）
    let ghost = "ab".repeat(20);
    let mut j = Journal::open(&b.db()).unwrap();
    let mut refs = std::collections::BTreeMap::new();
    refs.insert("refs/heads/main".to_string(), ghost.clone());
    let head = cache(&b, P1).unwrap().storage_head;
    j.record_published(P1, 5, &head, &refs).unwrap();
    drop(j);
    let s = cached_status(&w, &b, P1).unwrap();
    assert_eq!(s.report.fetched.published.as_deref(), Some(ghost.as_str()));
    assert_eq!(s.report.relation, None);
    assert_eq!(s.report.refs[0].relation, None);
    assert_eq!(s.report.refs[0].published.as_deref(), Some(ghost.as_str()));
    assert!(s.report.refs[0].local.is_some());
}
