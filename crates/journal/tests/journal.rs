//! journal 測試：資料庫建在暫存目錄，內容皆為合成值。

use std::path::{Path, PathBuf};

use amagi_journal::*;

const S1: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const P1: &str = "bbbbbbbb-0000-4000-8000-000000000001";
const P2: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const OP1: &str = "cccccccc-0000-4000-8000-000000000001";
const OP2: &str = "cccccccc-0000-4000-8000-000000000002";

fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(20)
}

fn dg(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn abs(tmp: &Path, name: &str) -> PathBuf {
    tmp.join(name)
}

fn setup(tmp: &Path) -> Journal {
    let mut j = Journal::open(&tmp.join("amagi.db")).unwrap();
    j.add_storage(
        S1,
        "https://github.com/example/vault.git",
        &abs(tmp, "mirror.git"),
    )
    .unwrap();
    j.add_project(P1, S1, &abs(tmp, "repo1"), &["main"])
        .unwrap();
    j
}

#[test]
fn schema_is_created_once_and_reopens() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    // D18：user_version 由 1 升為 2（新增 tag allowlist 表）；D19：再升為 3（已發布狀態快取）；D20：再升為 4；
    // D21：再升為 5（信任清單檔處理紀錄、信任變動通知、雜項設定值）
    let j = Journal::open(&path).unwrap();
    assert_eq!(j.schema_version().unwrap(), 5);
    drop(j);
    let j = Journal::open(&path).unwrap();
    assert_eq!(j.schema_version().unwrap(), 5);
}

#[test]
fn newer_schema_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    drop(Journal::open(&path).unwrap());
    let c = rusqlite::Connection::open(&path).unwrap();
    c.pragma_update(None, "user_version", 99).unwrap();
    drop(c);
    assert!(matches!(
        Journal::open(&path),
        Err(JournalError::TooNew { found: 99, .. })
    ));
}

#[test]
fn storage_registration_rejects_credentials_in_url() {
    let tmp = tempfile::tempdir().unwrap();
    let j = Journal::open(&tmp.path().join("amagi.db")).unwrap();
    for bad in [
        "https://user:ghp_token@github.com/a/b.git",
        "https://ghp_token@github.com/a/b.git",
        "https://storage.invalid/repo.git?access_token=SYNTHETIC_QUERY_TOKEN",
        "https://storage.invalid/repo.git#SYNTHETIC_FRAGMENT",
        "",
        "--upload-pack=evil",
    ] {
        let err = j
            .add_storage(S1, bad, &abs(tmp.path(), "m.git"))
            .expect_err(bad)
            .to_string();
        assert!(!err.contains("SYNTHETIC"), "錯誤訊息含原值：{err}");
    }
    assert!(j
        .add_storage(
            "not-uuid",
            "https://github.com/a/b.git",
            &abs(tmp.path(), "m.git")
        )
        .is_err());
    assert!(j
        .add_storage(S1, "https://github.com/a/b.git", Path::new("relative.git"))
        .is_err());
    // 沒有寫入任何一筆
    assert_eq!(j.storage(S1).unwrap(), None);
}

#[test]
fn storage_head_is_compare_and_swap() {
    let tmp = tempfile::tempdir().unwrap();
    let j = setup(tmp.path());
    j.set_storage_head(S1, None, &sha(1)).unwrap();
    assert!(matches!(
        j.set_storage_head(S1, None, &sha(2)),
        Err(JournalError::Conflict { .. })
    ));
    j.set_storage_head(S1, Some(&sha(1)), &sha(2)).unwrap();
    assert_eq!(
        j.storage(S1).unwrap().unwrap().last_verified_head,
        Some(sha(2))
    );
    assert!(j.set_storage_head(S1, Some(&sha(2)), "HEAD").is_err());
}

#[test]
fn project_registration_validates_input() {
    let tmp = tempfile::tempdir().unwrap();
    let mut j = setup(tmp.path());
    let p = j.project(P1).unwrap().unwrap();
    assert_eq!(p.branches, vec!["main".to_string()]);
    assert_eq!(
        j.project_by_path(&abs(tmp.path(), "repo1"))
            .unwrap()
            .unwrap()
            .project_id,
        P1
    );

    // 同一路徑不得註冊兩次
    assert!(j
        .add_project(P2, S1, &abs(tmp.path(), "repo1"), &["main"])
        .is_err());
    // 分支名稱不安全
    assert!(j
        .add_project(P2, S1, &abs(tmp.path(), "repo2"), &["--evil"])
        .is_err());
    assert!(j
        .add_project(P2, S1, &abs(tmp.path(), "repo2"), &[])
        .is_err());
    // 相對路徑
    assert!(j
        .add_project(P2, S1, Path::new("repo2"), &["main"])
        .is_err());
    // storage 不存在（外鍵）
    assert!(j
        .add_project(
            P2,
            "aaaaaaaa-0000-4000-8000-0000000000ff",
            &abs(tmp.path(), "repo2"),
            &["main"]
        )
        .is_err());
    // 失敗的註冊不留下半筆資料
    assert_eq!(j.project(P2).unwrap(), None);
    j.add_project(P2, S1, &abs(tmp.path(), "repo2"), &["main", "develop"])
        .unwrap();
    assert_eq!(j.projects().unwrap().len(), 2);
    assert_eq!(
        j.project(P2).unwrap().unwrap().branches,
        vec!["develop".to_string(), "main".to_string()]
    );
}

#[test]
fn trust_state_only_moves_forward_and_survives_reopen() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    {
        let mut j = setup(tmp.path());
        assert_eq!(j.trust(P1).unwrap(), None);
        j.record_trust(P1, 1, &dg(1), &sha(1)).unwrap();
        j.record_trust(P1, 3, &dg(3), &sha(3)).unwrap();
        // 相同 generation、相同 digest：只更新 head
        j.record_trust(P1, 3, &dg(3), &sha(4)).unwrap();
        assert_eq!(j.trust(P1).unwrap().unwrap().storage_head, sha(4));
    }
    // 模擬重開機：重新開啟資料庫
    let mut j = Journal::open(&path).unwrap();
    let t = j.trust(P1).unwrap().unwrap();
    assert_eq!(
        (t.generation, t.manifest_digest.as_str()),
        (3, dg(3).as_str())
    );

    assert!(matches!(
        j.record_trust(P1, 2, &dg(2), &sha(5)),
        Err(JournalError::Rollback {
            trusted: 3,
            found: 2
        })
    ));
    assert!(matches!(
        j.record_trust(P1, 3, &dg(9), &sha(5)),
        Err(JournalError::Fork { generation: 3 })
    ));
    // 被拒的寫入沒有改動任何欄位
    assert_eq!(j.trust(P1).unwrap().unwrap(), t);

    // 格式錯誤
    assert!(j.record_trust(P1, 0, &dg(1), &sha(1)).is_err());
    assert!(j.record_trust(P1, 4, "short", &sha(1)).is_err());
    assert!(j.record_trust(P1, 4, &dg(4), "HEAD").is_err());
    // 未註冊的專案（外鍵）
    assert!(j
        .record_trust("bbbbbbbb-0000-4000-8000-0000000000ff", 1, &dg(1), &sha(1))
        .is_err());
}

#[test]
fn operations_lifecycle_and_recovery_listing() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    {
        let j = setup(tmp.path());
        j.begin_op(OP1, P1, OpKind::Push).unwrap();
        j.mark_publishing(OP1, Some(&sha(1)), &sha(2), 2).unwrap();
        j.begin_op(OP2, P1, OpKind::Fetch).unwrap();
        j.finish_op(OP2, OpState::Succeeded, None).unwrap();
        // 這裡「崩潰」：OP1 停在 publishing
    }
    let j = Journal::open(&path).unwrap();
    let pending = j.unfinished_ops().unwrap();
    assert_eq!(pending.len(), 1);
    let op = &pending[0];
    assert_eq!(op.operation_id, OP1);
    assert_eq!(op.state, OpState::Publishing);
    assert_eq!(op.planned_commit.as_deref(), Some(sha(2).as_str()));
    assert_eq!(op.generation, Some(2));

    // 查證後標記；unknown 之後仍可再定案
    j.finish_op(OP1, OpState::Unknown, Some("回應遺失"))
        .unwrap();
    assert_eq!(j.unfinished_ops().unwrap().len(), 1);
    j.finish_op(OP1, OpState::Succeeded, Some("遠端已含 planned commit"))
        .unwrap();
    assert!(j.unfinished_ops().unwrap().is_empty());
    // 已定案的操作不可再改
    assert!(j.finish_op(OP1, OpState::Failed, None).is_err());
    assert!(j.mark_publishing(OP1, None, &sha(3), 3).is_err());
    assert_eq!(j.history(P1).unwrap().len(), 2);

    // 非終態不可作為結束狀態；格式錯誤的 id 拒絕
    assert!(j.finish_op(OP2, OpState::Publishing, None).is_err());
    assert!(j.begin_op("op-1", P1, OpKind::Push).is_err());
}

#[test]
fn op_detail_is_redacted() {
    let tmp = tempfile::tempdir().unwrap();
    let j = setup(tmp.path());
    j.begin_op(OP1, P1, OpKind::Push).unwrap();
    j.finish_op(
        OP1,
        OpState::Failed,
        Some("fatal: unable to access 'https://me:ghp_s3cret@github.com/x/'"),
    )
    .unwrap();
    let d = j.operation(OP1).unwrap().unwrap().detail.unwrap();
    assert!(!d.contains("s3cret"), "{d}");
    assert!(d.contains("https://***@github.com/x/"), "{d}");
}

#[test]
fn sync_lock_is_exclusive_and_released_on_drop() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.lock");
    let first = SyncLock::try_acquire(&path).unwrap();
    assert!(matches!(
        SyncLock::try_acquire(&path),
        Err(JournalError::Busy)
    ));
    drop(first);
    let again = SyncLock::try_acquire(&path).unwrap();
    drop(again);
}

#[test]
fn op_detail_query_token_is_redacted() {
    let tmp = tempfile::tempdir().unwrap();
    let j = setup(tmp.path());
    j.begin_op(OP1, P1, OpKind::Push).unwrap();
    j.finish_op(
        OP1,
        OpState::Failed,
        Some("fatal: unable to access 'https://h/x.git?access_token=SYNTHETIC_QUERY_TOKEN'"),
    )
    .unwrap();
    let d = j.operation(OP1).unwrap().unwrap().detail.unwrap();
    assert!(!d.contains("SYNTHETIC_QUERY_TOKEN"), "{d}");
}

#[test]
fn op_detail_scp_query_token_is_redacted() {
    let tmp = tempfile::tempdir().unwrap();
    let j = setup(tmp.path());
    j.begin_op(OP1, P1, OpKind::Push).unwrap();
    j.finish_op(
        OP1,
        OpState::Failed,
        Some("fatal: 'git@storage.invalid:repo.git?access_token=SYNTH_SCP_TOKEN' not found"),
    )
    .unwrap();
    let d = j.operation(OP1).unwrap().unwrap().detail.unwrap();
    assert!(!d.contains("SYNTH_SCP_TOKEN"), "{d}");
    // 註冊入口仍拒絕同一字串，且不留資料列
    let j2 = Journal::open(&tmp.path().join("other.db")).unwrap();
    assert!(j2
        .add_storage(
            S1,
            "git@storage.invalid:repo.git?access_token=SYNTH_SCP_TOKEN",
            &abs(tmp.path(), "m2.git")
        )
        .is_err());
    assert_eq!(j2.storage(S1).unwrap(), None);
}

// ───────────── G07：allowlist（分支＋tag）、schema v2 ─────────────

/// 第 1 版 schema（照抄 v1 的建表語句），用來驗證 v1→v2 升級。
const SCHEMA_V1_COPY: &str = r#"
CREATE TABLE storages(storage_id TEXT PRIMARY KEY, url TEXT NOT NULL UNIQUE, mirror_path TEXT NOT NULL UNIQUE,
  last_verified_head TEXT, created_at INTEGER NOT NULL) STRICT;
CREATE TABLE projects(project_id TEXT PRIMARY KEY, storage_id TEXT NOT NULL REFERENCES storages(storage_id),
  repo_path TEXT NOT NULL UNIQUE, created_at INTEGER NOT NULL) STRICT;
CREATE TABLE project_branches(project_id TEXT NOT NULL REFERENCES projects(project_id), branch TEXT NOT NULL,
  PRIMARY KEY(project_id, branch)) STRICT;
CREATE TABLE trust_state(project_id TEXT PRIMARY KEY REFERENCES projects(project_id),
  generation INTEGER NOT NULL CHECK(generation >= 1), manifest_digest TEXT NOT NULL, storage_head TEXT NOT NULL,
  updated_at INTEGER NOT NULL) STRICT;
CREATE TABLE operations(operation_id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(project_id),
  kind TEXT NOT NULL CHECK(kind IN ('push','pull','fetch')),
  state TEXT NOT NULL CHECK(state IN ('started','publishing','succeeded','failed','unknown')),
  base_head TEXT, planned_commit TEXT, generation INTEGER, started_at INTEGER NOT NULL, finished_at INTEGER,
  detail TEXT) STRICT;
"#;

#[test]
fn g07_v1_database_upgrades_to_v2_keeping_data() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    let repo = abs(tmp.path(), "repo1");
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(SCHEMA_V1_COPY).unwrap();
        c.execute(
            "INSERT INTO storages VALUES(?1,'https://github.com/example/vault.git',?2,?3,1)",
            rusqlite::params![S1, abs(tmp.path(), "m.git").to_str().unwrap(), sha(7)],
        )
        .unwrap();
        c.execute(
            "INSERT INTO projects VALUES(?1,?2,?3,1)",
            rusqlite::params![P1, S1, repo.to_str().unwrap()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO project_branches VALUES(?1,'main')",
            rusqlite::params![P1],
        )
        .unwrap();
        c.execute(
            "INSERT INTO trust_state VALUES(?1,4,?2,?3,1)",
            rusqlite::params![P1, dg(4), sha(7)],
        )
        .unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
    }
    let mut j = Journal::open(&path).unwrap();
    // D19：v1 一路升到目前版本 3（原為 2）；D20：再升為 4
    assert_eq!(j.schema_version().unwrap(), 5);
    let p = j.project(P1).unwrap().unwrap();
    assert_eq!(p.branches, vec!["main".to_string()]);
    assert!(p.tags.is_empty());
    assert_eq!(p.repo_path, repo.to_str().unwrap());
    assert_eq!(j.trust(P1).unwrap().unwrap().generation, 4);
    assert_eq!(
        j.storage(S1).unwrap().unwrap().last_verified_head,
        Some(sha(7))
    );
    // 升級後可登記 tag
    j.add_tag(P1, "v1.0").unwrap();
    drop(j);
    let j = Journal::open(&path).unwrap();
    assert_eq!(
        j.project(P1).unwrap().unwrap().tags,
        vec!["v1.0".to_string()]
    );
}

#[test]
fn g07_allowlist_branches_and_tags_add_remove_and_case_rules() {
    let tmp = tempfile::tempdir().unwrap();
    let mut j = setup(tmp.path());
    j.add_project_refs(
        P2,
        S1,
        &abs(tmp.path(), "repo2"),
        &["main", "dev"],
        &["v1", "release/2.0"],
    )
    .unwrap();
    let p = j.project(P2).unwrap().unwrap();
    assert_eq!(p.branches, vec!["dev".to_string(), "main".to_string()]);
    assert_eq!(p.tags, vec!["release/2.0".to_string(), "v1".to_string()]);
    // 既有單分支專案沒有 tag
    assert!(j.project(P1).unwrap().unwrap().tags.is_empty());

    // 名稱只差大小寫：登記時、增加時皆拒絕（Windows 檔案系統不分大小寫）
    let p3 = "bbbbbbbb-0000-4000-8000-000000000003";
    assert!(j
        .add_project_refs(p3, S1, &abs(tmp.path(), "repo3"), &["main", "Main"], &[])
        .is_err());
    assert!(j
        .add_project_refs(p3, S1, &abs(tmp.path(), "repo3"), &["main"], &["v1", "V1"])
        .is_err());
    assert_eq!(j.project(p3).unwrap(), None, "失敗的登記不留半筆資料");
    assert!(j.add_branch(P2, "DEV").is_err());
    assert!(j.add_tag(P2, "V1").is_err());
    // 重複、不安全名稱、未登記專案
    assert!(j.add_branch(P2, "dev").is_err());
    assert!(j.add_tag(P2, "--evil").is_err());
    assert!(j.add_tag(P2, "a..b").is_err());
    assert!(j
        .add_branch("bbbbbbbb-0000-4000-8000-0000000000ff", "x")
        .is_err());
    assert_eq!(j.project(P2).unwrap().unwrap(), p, "被拒的變更不得改動資料");

    // 增刪
    j.add_branch(P2, "feature/x").unwrap();
    j.add_tag(P2, "v2").unwrap();
    j.remove_tag(P2, "v1").unwrap();
    j.remove_branch(P2, "dev").unwrap();
    let p = j.project(P2).unwrap().unwrap();
    assert_eq!(
        p.branches,
        vec!["feature/x".to_string(), "main".to_string()]
    );
    assert_eq!(p.tags, vec!["release/2.0".to_string(), "v2".to_string()]);
    // 移除不存在的項目、移除最後一個分支：拒絕
    assert!(j.remove_tag(P2, "v1").is_err());
    j.remove_branch(P2, "feature/x").unwrap();
    assert!(j.remove_branch(P2, "main").is_err(), "至少要保留一個分支");
    assert_eq!(j.project(P2).unwrap().unwrap().branches, vec!["main"]);

    // 整組替換（新機還原採用 manifest 的 ref 集合）
    j.set_allowlist(P2, &["main", "dev"], &["v3"]).unwrap();
    let p = j.project(P2).unwrap().unwrap();
    assert_eq!(p.branches, vec!["dev".to_string(), "main".to_string()]);
    assert_eq!(p.tags, vec!["v3".to_string()]);
    assert!(j.set_allowlist(P2, &[], &["v3"]).is_err());
    assert!(j.set_allowlist(P2, &["main", "MAIN"], &[]).is_err());
    assert_eq!(j.project(P2).unwrap().unwrap(), p);
    // 純檢查函式
    assert!(validate_allowlist(&["main"], &["v1"]).is_ok());
    assert!(validate_allowlist(&["a/b", "A/b"], &[]).is_err());
}

// ───────────── D19：已發布狀態快取（schema v3） ─────────────

fn refs_of(pairs: &[(&str, u8)]) -> std::collections::BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(r, n)| (r.to_string(), sha(*n)))
        .collect()
}

#[test]
fn t08_v2_database_upgrades_to_v3_keeping_data() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    {
        let mut j = setup(tmp.path());
        j.add_tag(P1, "v1").unwrap();
        j.record_trust(P1, 3, &dg(3), &sha(9)).unwrap();
        j.begin_op(OP1, P1, OpKind::Fetch).unwrap();
    }
    // 模擬 v2 資料庫：移除 v3 的表並退回版本號
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "DROP TABLE published_cache_refs; DROP TABLE published_cache; PRAGMA user_version=2;",
        )
        .unwrap();
    }
    let mut j = Journal::open(&path).unwrap();
    assert_eq!(j.schema_version().unwrap(), 5);
    let p = j.project(P1).unwrap().unwrap();
    assert_eq!(p.branches, vec!["main".to_string()]);
    assert_eq!(p.tags, vec!["v1".to_string()]);
    assert_eq!(j.trust(P1).unwrap().unwrap().generation, 3);
    assert_eq!(j.unfinished_ops().unwrap().len(), 1);
    // 升級後尚無快取；可寫入
    assert_eq!(j.published_cache(P1).unwrap(), None);
    j.record_published(P1, 3, &sha(9), &refs_of(&[("refs/heads/main", 1)]))
        .unwrap();
    assert_eq!(j.published_cache(P1).unwrap().unwrap().generation, 3);
}

#[test]
fn t08_published_cache_roundtrip_replace_and_guards() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    let mut j = setup(tmp.path());
    // 從未確認過
    assert_eq!(j.published_cache(P1).unwrap(), None);

    let r1 = refs_of(&[("refs/heads/main", 1), ("refs/tags/v1", 2)]);
    j.record_published(P1, 1, &sha(9), &r1).unwrap();
    let c = j.published_cache(P1).unwrap().unwrap();
    assert_eq!(c.generation, 1);
    assert_eq!(c.storage_head, sha(9));
    assert_eq!(c.refs, r1);
    assert!(c.confirmed_at > 0);

    // 整筆取代（ref 集合縮小時舊 ref 不殘留），且重開後仍在
    let r2 = refs_of(&[("refs/heads/main", 3)]);
    j.record_published(P1, 2, &sha(10), &r2).unwrap();
    drop(j);
    let mut j = Journal::open(&path).unwrap();
    let c = j.published_cache(P1).unwrap().unwrap();
    assert_eq!(
        (c.generation, c.storage_head.as_str()),
        (2, sha(10).as_str())
    );
    assert_eq!(c.refs, r2);

    // 防呆：generation 倒退、格式錯誤、非 heads／tags 命名空間、未登記專案 → 拒絕且不改資料
    assert!(matches!(
        j.record_published(P1, 1, &sha(11), &r2),
        Err(JournalError::Rollback {
            trusted: 2,
            found: 1
        })
    ));
    assert!(j.record_published(P1, 0, &sha(11), &r2).is_err());
    assert!(j.record_published(P1, 3, "not-a-sha", &r2).is_err());
    assert!(j
        .record_published(P1, 3, &sha(11), &refs_of(&[("refs/notes/x", 1)]))
        .is_err());
    let mut bad = r2.clone();
    bad.insert("refs/heads/dev".into(), "zz".into());
    assert!(j.record_published(P1, 3, &sha(11), &bad).is_err());
    assert!(j
        .record_published("bbbbbbbb-0000-4000-8000-0000000000ff", 1, &sha(1), &r2)
        .is_err());
    assert_eq!(j.published_cache(P1).unwrap().unwrap(), c);
    // 其他專案互不影響
    assert_eq!(j.published_cache(P2).unwrap(), None);
}

// ───────────── D20：信任錨點、首次信任來源、已接受的已撤銷簽署者版本（schema v4） ─────────────

const DEV1: &str = "dddddddd-0000-4000-8000-000000000001";

fn anchor(pid: &str, g: u64, d: u8) -> TrustAnchor {
    TrustAnchor {
        project_id: pid.into(),
        generation: g,
        manifest_digest: dg(d),
        storage_head: sha(d),
        branches: vec!["main".into(), "dev".into()],
        tags: vec!["v1".into()],
        signer_device_id: DEV1.into(),
    }
}

#[test]
fn d20_v3_database_upgrades_to_v4_keeping_data_and_operations() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    {
        let mut j = setup(tmp.path());
        j.record_trust(P1, 3, &dg(3), &sha(9)).unwrap();
        j.record_published(P1, 3, &sha(9), &refs_of(&[("refs/heads/main", 1)]))
            .unwrap();
        j.begin_op(OP1, P1, OpKind::Push).unwrap();
        j.finish_op(OP1, OpState::Succeeded, None).unwrap();
        j.begin_op(OP2, P1, OpKind::Fetch).unwrap();
    }
    // 模擬 v3 資料庫：移除 v4 的表、以 v3 的 CHECK 重建 operations（保留資料）、退回版本號
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "DROP TABLE trust_anchor_refs; DROP TABLE trust_anchors; DROP TABLE first_trust;
             DROP TABLE revoked_acceptances;
             CREATE TABLE ops_v3(
               operation_id TEXT PRIMARY KEY,
               project_id TEXT NOT NULL REFERENCES projects(project_id),
               kind TEXT NOT NULL CHECK(kind IN ('push','pull','fetch')),
               state TEXT NOT NULL CHECK(state IN ('started','publishing','succeeded','failed','unknown')),
               base_head TEXT, planned_commit TEXT, generation INTEGER,
               started_at INTEGER NOT NULL, finished_at INTEGER, detail TEXT) STRICT;
             INSERT INTO ops_v3 SELECT * FROM operations ORDER BY rowid;
             DROP TABLE operations; ALTER TABLE ops_v3 RENAME TO operations;
             PRAGMA user_version=3;",
        )
        .unwrap();
        // v3 的 CHECK 不接受新種類
        assert!(c
            .execute(
                "INSERT INTO operations(operation_id,project_id,kind,state,started_at) VALUES('x',?1,'accept_revoked','started',1)",
                rusqlite::params![P1],
            )
            .is_err());
    }
    let mut j = Journal::open(&path).unwrap();
    assert_eq!(j.schema_version().unwrap(), 5);
    assert_eq!(j.trust(P1).unwrap().unwrap().generation, 3);
    assert_eq!(j.published_cache(P1).unwrap().unwrap().generation, 3);
    let h = j.history(P1).unwrap();
    assert_eq!(h.len(), 2);
    assert_eq!(h.iter().filter(|o| o.kind == OpKind::Push).count(), 1);
    assert_eq!(j.unfinished_ops().unwrap().len(), 1);
    // 升級後：錨點、首次信任、接受紀錄皆可讀寫，且新操作種類可寫入
    assert_eq!(j.anchor(P1).unwrap(), None);
    assert_eq!(j.first_trust_via_anchor(P1).unwrap(), None);
    j.record_anchors(&[anchor(P1, 3, 3)]).unwrap();
    j.accept_revoked(
        P1,
        "cccccccc-0000-4000-8000-000000000003",
        &[(4, dg(4))],
        "t",
    )
    .unwrap();
    assert_eq!(j.history(P1).unwrap()[0].kind, OpKind::AcceptRevoked);
}

#[test]
fn d20_anchor_roundtrip_forward_only_and_unregistered_project() {
    let tmp = tempfile::tempdir().unwrap();
    let mut j = setup(tmp.path());
    // 專案尚未登記（P2）也可保存錨點
    assert_eq!(
        j.record_anchors(&[anchor(P1, 3, 3), anchor(P2, 1, 1)])
            .unwrap(),
        2
    );
    let a = j.anchor(P2).unwrap().unwrap();
    assert_eq!(a, {
        let mut x = anchor(P2, 1, 1);
        x.branches.sort();
        x
    });
    // 倒退 → Rollback，整批不寫（P2 的前進也不生效）
    let r = j.record_anchors(&[anchor(P2, 2, 2), anchor(P1, 2, 2)]);
    assert!(
        matches!(
            r,
            Err(JournalError::Rollback {
                trusted: 3,
                found: 2
            })
        ),
        "{r:?}"
    );
    assert_eq!(j.anchor(P2).unwrap().unwrap().generation, 1);
    // 同代不同 digest → Fork
    assert!(matches!(
        j.record_anchors(&[anchor(P1, 3, 4)]),
        Err(JournalError::Fork { generation: 3 })
    ));
    // 同代同 digest → 不變；較新 → 前進並取代 allowlist
    assert_eq!(j.record_anchors(&[anchor(P1, 3, 3)]).unwrap(), 0);
    let mut newer = anchor(P1, 5, 5);
    newer.tags = vec![];
    assert_eq!(j.record_anchors(&[newer]).unwrap(), 1);
    let a = j.anchor(P1).unwrap().unwrap();
    assert_eq!((a.generation, a.tags.len()), (5, 0));
    // 格式不合：同批重複、allowlist 無分支、digest 錯
    assert!(j
        .record_anchors(&[anchor(P2, 4, 4), anchor(P2, 5, 5)])
        .is_err());
    let mut bad = anchor(P2, 4, 4);
    bad.branches.clear();
    assert!(j.record_anchors(&[bad]).is_err());
    let mut bad = anchor(P2, 4, 4);
    bad.manifest_digest = "xyz".into();
    assert!(j.record_anchors(&[bad]).is_err());
    assert_eq!(j.anchor(P2).unwrap().unwrap().generation, 1);
}

#[test]
fn d20_first_trust_origin_and_revoked_acceptances() {
    let tmp = tempfile::tempdir().unwrap();
    let mut j = setup(tmp.path());
    j.record_first_trust(P1, true).unwrap();
    // 只記第一次
    j.record_first_trust(P1, false).unwrap();
    assert_eq!(j.first_trust_via_anchor(P1).unwrap(), Some(true));
    assert!(!j.is_revoked_accepted(P1, &dg(5)).unwrap());
    j.accept_revoked(P1, OP1, &[(4, dg(4)), (5, dg(5))], "接受至第 5 代")
        .unwrap();
    assert!(j.is_revoked_accepted(P1, &dg(4)).unwrap());
    assert!(j.is_revoked_accepted(P1, &dg(5)).unwrap());
    assert!(!j.is_revoked_accepted(P1, &dg(6)).unwrap());
    assert_eq!(
        j.revoked_acceptances(P1).unwrap(),
        vec![(4, dg(4)), (5, dg(5))]
    );
    let op = j.operation(OP1).unwrap().unwrap();
    assert_eq!(
        (op.kind, op.state, op.generation),
        (OpKind::AcceptRevoked, OpState::Succeeded, Some(5))
    );
    // 未登記專案、空清單、格式錯誤皆拒絕且不寫入
    assert!(j.accept_revoked(P2, OP2, &[(1, dg(1))], "x").is_err());
    assert!(j.accept_revoked(P1, OP2, &[], "x").is_err());
    assert!(j.accept_revoked(P1, OP2, &[(0, dg(1))], "x").is_err());
    assert!(j.operation(OP2).unwrap().is_none());
}

// ───────────── D21：信任清單檔處理紀錄、信任變動通知、雜項設定值 ─────────────

const D1: &str = "dddddddd-0000-4000-8000-000000000001";
const D2: &str = "dddddddd-0000-4000-8000-000000000002";

#[test]
fn d21_v4_database_upgrades_to_v5_keeping_data() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("amagi.db");
    {
        let j = setup(tmp.path());
        j.begin_op(OP1, P1, OpKind::Push).unwrap();
    }
    // 模擬 v4 資料庫：移除 v5 的表、退回版本號
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "DROP TABLE trust_files; DROP TABLE trust_events; DROP TABLE meta; PRAGMA user_version=4;",
        )
        .unwrap();
    }
    let j = Journal::open(&path).unwrap();
    assert_eq!(j.schema_version().unwrap(), 5);
    // 既有資料原封不動
    assert_eq!(j.projects().unwrap().len(), 1);
    assert_eq!(j.unfinished_ops().unwrap().len(), 1);
    // 新表可讀寫
    assert_eq!(j.trust_file(D1).unwrap(), None);
    assert!(j.trust_events(false).unwrap().is_empty());
    assert_eq!(j.meta("k").unwrap(), None);
}

#[test]
fn d21_trust_file_records_keep_only_the_latest_per_device() {
    let tmp = tempfile::tempdir().unwrap();
    let j = setup(tmp.path());
    assert_eq!(j.trust_file(D1).unwrap(), None);
    j.record_trust_file(D1, &sha(1), TrustFileOutcome::Skipped)
        .unwrap();
    assert_eq!(
        j.trust_file(D1).unwrap(),
        Some((sha(1), TrustFileOutcome::Skipped))
    );
    j.record_trust_file(D1, &sha(2), TrustFileOutcome::Imported)
        .unwrap();
    assert_eq!(
        j.trust_file(D1).unwrap(),
        Some((sha(2), TrustFileOutcome::Imported))
    );
    // 各裝置互不影響
    assert_eq!(j.trust_file(D2).unwrap(), None);
    // 格式錯誤的輸入一律拒絕
    assert!(j
        .record_trust_file("not-a-uuid", &sha(1), TrustFileOutcome::Imported)
        .is_err());
    assert!(j
        .record_trust_file(D2, "zz", TrustFileOutcome::Imported)
        .is_err());
    assert_eq!(j.trust_file(D2).unwrap(), None);
}

#[test]
fn d21_trust_events_are_ordered_and_acknowledged_up_to_an_id() {
    let tmp = tempfile::tempdir().unwrap();
    let j = setup(tmp.path());
    j.add_trust_event(TrustEventKind::DeviceAdded, D1, Some(D2))
        .unwrap();
    j.add_trust_event(TrustEventKind::InviteUsed, D1, None)
        .unwrap();
    j.add_trust_event(TrustEventKind::DeviceRevoked, D2, Some(D1))
        .unwrap();
    let all = j.trust_events(false).unwrap();
    assert_eq!(all.len(), 3);
    assert!(all.windows(2).all(|w| w[0].event_id < w[1].event_id));
    assert_eq!(all[0].kind, TrustEventKind::DeviceAdded);
    assert_eq!(all[0].device_id, D1);
    assert_eq!(all[0].source_device_id.as_deref(), Some(D2));
    assert_eq!(all[1].kind, TrustEventKind::InviteUsed);
    assert_eq!(all[1].source_device_id, None);
    assert!(all.iter().all(|e| !e.acknowledged && e.at > 0));

    // 確認到第 2 筆為止：之後產生的第 3 筆不受影響
    assert_eq!(j.acknowledge_trust_events(all[1].event_id).unwrap(), 2);
    assert_eq!(j.acknowledge_trust_events(all[1].event_id).unwrap(), 0);
    let pending = j.trust_events(true).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].event_id, all[2].event_id);
    assert_eq!(
        j.trust_events(false)
            .unwrap()
            .iter()
            .filter(|e| e.acknowledged)
            .count(),
        2
    );
    // 每一種通知都能寫入並讀回
    for kind in [
        TrustEventKind::DeviceAdded,
        TrustEventKind::RecoveryAdded,
        TrustEventKind::DeviceRevoked,
        TrustEventKind::SelfRevoked,
        TrustEventKind::InviteUsed,
        TrustEventKind::InviteExpired,
        TrustEventKind::InviteCancelled,
    ] {
        j.add_trust_event(kind, D1, None).unwrap();
        assert_eq!(j.trust_events(false).unwrap().last().unwrap().kind, kind);
    }
    // 格式錯誤的裝置 ID
    assert!(j
        .add_trust_event(TrustEventKind::DeviceAdded, "x", None)
        .is_err());
    assert!(j
        .add_trust_event(TrustEventKind::DeviceAdded, D1, Some("x"))
        .is_err());
}

#[test]
fn d21_meta_set_get_delete() {
    let tmp = tempfile::tempdir().unwrap();
    let j = setup(tmp.path());
    assert_eq!(j.meta("a").unwrap(), None);
    j.set_meta("a", "1").unwrap();
    j.set_meta("b", "x").unwrap();
    j.set_meta("a", "2").unwrap();
    assert_eq!(j.meta("a").unwrap().as_deref(), Some("2"));
    assert_eq!(j.meta("b").unwrap().as_deref(), Some("x"));
    j.delete_meta("a").unwrap();
    j.delete_meta("a").unwrap();
    assert_eq!(j.meta("a").unwrap(), None);
    assert_eq!(j.meta("b").unwrap().as_deref(), Some("x"));
}

#[test]
fn d21_copy_to_makes_an_independent_snapshot() {
    // r3 審查 G3：接上既有資料夾時在副本上試登記，正式資料不受影響
    let tmp = tempfile::tempdir().unwrap();
    let mut j = setup(tmp.path());
    j.record_anchors(&[anchor(P2, 3, 3)]).unwrap();
    let copy = tmp.path().join("copy.db");
    j.copy_to(&copy).unwrap();
    let mut c = Journal::open(&copy).unwrap();
    assert!(c.project(P1).unwrap().is_some());
    assert_eq!(c.anchor(P2).unwrap().unwrap().generation, 3);
    c.add_project_refs(P2, S1, &abs(tmp.path(), "repo2"), &["main"], &[])
        .unwrap();
    assert!(c.project(P2).unwrap().is_some());
    assert_eq!(j.project(P2).unwrap(), None);
    // 目的地已存在時不覆蓋
    assert!(j.copy_to(&copy).is_err());
}

/// 首次信任的來源與信任點同一筆交易寫入（r5 審查 I3）：寫入被拒時兩者都不留；之後成功時兩者一起出現。
#[test]
fn d21_first_trust_origin_is_written_together_with_the_trust_point() {
    let tmp = tempfile::tempdir().unwrap();
    let mut j = setup(tmp.path());
    // 信任點寫入被拒（格式錯誤）：來源也不留
    assert!(j.record_trust_first(P1, 0, &dg(1), &sha(1), true).is_err());
    assert!(j.trust(P1).unwrap().is_none());
    assert_eq!(j.first_trust_via_anchor(P1).unwrap(), None);
    // 成功：兩者一起出現
    j.record_trust_first(P1, 3, &dg(3), &sha(3), true).unwrap();
    assert_eq!(j.trust(P1).unwrap().unwrap().generation, 3);
    assert_eq!(j.first_trust_via_anchor(P1).unwrap(), Some(true));
    // 回滾被拒：信任點不變
    assert!(j.record_trust_first(P1, 2, &dg(2), &sha(4), false).is_err());
    assert_eq!(j.trust(P1).unwrap().unwrap().generation, 3);
    // 只記第一次
    j.record_trust_first(P1, 4, &dg(4), &sha(4), false).unwrap();
    assert_eq!(j.first_trust_via_anchor(P1).unwrap(), Some(true));
}
