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
    let j = Journal::open(&path).unwrap();
    assert_eq!(j.schema_version().unwrap(), 1);
    drop(j);
    let j = Journal::open(&path).unwrap();
    assert_eq!(j.schema_version().unwrap(), 1);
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
