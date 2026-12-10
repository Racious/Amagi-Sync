//! storage-git 整合測試：遠端為暫存目錄內的本機 bare repo，內容皆為合成位元組。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use amagi_git_adapter::{ConfigPolicy, Git, GitExe, RunOpts};
use amagi_storage_git::*;

/// 測試便利：準備後立即推送（正式流程中兩步之間須先持久化 planned commit）。
trait PublishNow {
    fn publish(
        &self,
        base: Option<&str>,
        files: &[(StoragePath, Vec<u8>)],
    ) -> Result<PublishOutcome, StorageError>;
}

impl PublishNow for GitStorage {
    fn publish(
        &self,
        base: Option<&str>,
        files: &[(StoragePath, Vec<u8>)],
    ) -> Result<PublishOutcome, StorageError> {
        let prepared = self.prepare(base, files)?;
        self.publish_prepared(&prepared)
    }
}

const P1: &str = "11111111-1111-4111-8111-111111111111";
const P2: &str = "22222222-2222-4222-8222-222222222222";

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    remote: PathBuf,
    empty: PathBuf,
}

impl Env {
    fn new() -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let empty = root.join("empty.gitconfig");
        std::fs::write(&empty, b"").unwrap();
        let remote = root.join("remote.git");
        let e = Env {
            _tmp: tmp,
            root,
            remote,
            empty,
        };
        e.git()
            .run_ok(
                &e.root,
                &[
                    "init",
                    "--bare",
                    "-q",
                    "-b",
                    "main",
                    e.remote.to_str().unwrap(),
                ],
            )
            .unwrap();
        e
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

    fn storage(&self, name: &str) -> GitStorage {
        GitStorage::open(self.git(), &self.root.join(name), &self.url()).unwrap()
    }

    fn remote_head(&self) -> Option<String> {
        let o = self
            .git()
            .run(
                &self.remote,
                &["rev-parse", "--verify", "-q", "refs/heads/main"],
            )
            .unwrap();
        o.success().then(|| o.text())
    }

    fn remote_commit_count(&self) -> usize {
        self.git()
            .run_ok(&self.remote, &["rev-list", "--count", "refs/heads/main"])
            .unwrap()
            .parse()
            .unwrap()
    }

    /// 測試夾具：直接在遠端 bare repo 內造 commit 並移動 main（模擬遭竄改的遠端）。
    fn forge_remote(&self, parent: Option<&str>, entries: &[(&str, &str, &[u8])]) -> String {
        let parents: Vec<&str> = parent.into_iter().collect();
        self.forge_remote_parents(&parents, entries)
    }

    fn forge_remote_parents(&self, parents: &[&str], entries: &[(&str, &str, &[u8])]) -> String {
        let parent = parents.first().copied();
        let git = self.git();
        let idx = self.root.join("forge-index");
        let _ = std::fs::remove_file(&idx);
        let env = [("GIT_INDEX_FILE", idx.as_os_str())];
        let opts = RunOpts {
            env: &env,
            stdin: None,
        };
        match parent {
            Some(p) => git.run_ok_with(&self.remote, &["read-tree", p], &opts),
            None => git.run_ok_with(&self.remote, &["read-tree", "--empty"], &opts),
        }
        .unwrap();
        for (mode, path, bytes) in entries {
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
            git.run_ok_with(
                &self.remote,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("{mode},{blob},{path}"),
                ],
                &opts,
            )
            .unwrap();
        }
        let tree = git
            .run_ok_with(&self.remote, &["write-tree"], &opts)
            .unwrap();
        let ident = [
            ("GIT_AUTHOR_NAME", OsStr::new("forger")),
            ("GIT_AUTHOR_EMAIL", OsStr::new("f@x.invalid")),
            ("GIT_COMMITTER_NAME", OsStr::new("forger")),
            ("GIT_COMMITTER_EMAIL", OsStr::new("f@x.invalid")),
        ];
        let mut args = vec!["commit-tree", tree.as_str()];
        for p in parents {
            args.extend(["-p", p]);
        }
        args.extend(["-m", "forged"]);
        let c = git
            .run_ok_with(
                &self.remote,
                &args,
                &RunOpts {
                    env: &ident,
                    stdin: None,
                },
            )
            .unwrap();
        self.set_remote_main(&c);
        c
    }

    fn set_remote_main(&self, sha: &str) {
        self.git()
            .run_ok(&self.remote, &["update-ref", "refs/heads/main", sha])
            .unwrap();
    }
}

fn mpath(p: &str) -> StoragePath {
    StoragePath::manifest(p).unwrap()
}

fn opath(p: &str, n: u8) -> StoragePath {
    StoragePath::object(p, &format!("{:02x}", n).repeat(16)).unwrap()
}

fn published(o: PublishOutcome) -> String {
    match o {
        PublishOutcome::Published { commit } => commit,
        other => panic!("預期發布成功：{other:?}"),
    }
}

fn exists(p: &Path) -> bool {
    p.exists()
}

#[test]
fn first_publish_then_read_back() {
    let env = Env::new();
    let a = env.storage("a.git");
    assert!(exists(a.mirror()));
    assert_eq!(a.fetch_head().unwrap(), None);
    assert_eq!(a.last_verified_head().unwrap(), None);

    let c1 = published(
        a.publish(
            None,
            &[
                (opath(P1, 1), b"cipher-1".to_vec()),
                (mpath(P1), b"manifest-1".to_vec()),
            ],
        )
        .unwrap(),
    );
    assert_eq!(env.remote_head().as_deref(), Some(c1.as_str()));
    assert_eq!(a.fetch_head().unwrap().as_deref(), Some(c1.as_str()));
    assert_eq!(
        a.last_verified_head().unwrap().as_deref(),
        Some(c1.as_str())
    );
    assert_eq!(a.read(&c1, &mpath(P1)).unwrap().unwrap(), b"manifest-1");
    assert_eq!(a.read(&c1, &opath(P1, 1)).unwrap().unwrap(), b"cipher-1");
    assert_eq!(a.read(&c1, &mpath(P2)).unwrap(), None);

    // 外層 commit 只有通用身份與訊息
    let meta = env
        .git()
        .run_ok(
            &env.remote,
            &["log", "-1", "--format=%an <%ae>|%cn <%ce>|%s", &c1],
        )
        .unwrap();
    assert_eq!(
        meta,
        "amagi-sync <sync@amagi.invalid>|amagi-sync <sync@amagi.invalid>|amagi-sync: publish"
    );
}

#[test]
fn stale_base_is_rejected_and_fresh_base_succeeds() {
    let env = Env::new();
    let a = env.storage("a.git");
    let b = env.storage("b.git");
    let c1 = published(a.publish(None, &[(mpath(P1), b"m1".to_vec())]).unwrap());

    // B 以為遠端仍是空的
    match b.publish(None, &[(mpath(P2), b"x".to_vec())]).unwrap() {
        PublishOutcome::Rejected { reason } => assert!(!reason.is_empty()),
        o => panic!("應被拒：{o:?}"),
    }
    assert_eq!(env.remote_head().as_deref(), Some(c1.as_str()));

    // B 重新取得 head 後以新 base 發布：A 的檔案保留、B 的檔案加入
    let head = b.fetch_head().unwrap().unwrap();
    let c2 = published(
        b.publish(Some(&head), &[(mpath(P2), b"m2".to_vec())])
            .unwrap(),
    );
    assert_eq!(b.read(&c2, &mpath(P1)).unwrap().unwrap(), b"m1");
    assert_eq!(b.read(&c2, &mpath(P2)).unwrap().unwrap(), b"m2");
    assert_eq!(env.remote_commit_count(), 2);

    // A 拿舊 base 再發布 → 被拒
    assert!(matches!(
        a.publish(Some(&c1), &[(mpath(P1), b"m1b".to_vec())])
            .unwrap(),
        PublishOutcome::Rejected { .. }
    ));
    assert_eq!(env.remote_head().as_deref(), Some(c2.as_str()));
    // contains 只看本機鏡像：未取得 c2 前應明確報錯，取得後才可判斷
    assert!(a.contains(&c2, &c1).is_err());
    assert_eq!(a.fetch_head().unwrap().as_deref(), Some(c2.as_str()));
    assert!(a.contains(&c2, &c1).unwrap());
}

#[test]
fn concurrent_publish_exactly_one_wins() {
    let env = Env::new();
    let seed = env.storage("seed.git");
    let base = published(seed.publish(None, &[(mpath(P1), b"m".to_vec())]).unwrap());
    let a = env.storage("a.git");
    let b = env.storage("b.git");
    a.fetch_head().unwrap();
    b.fetch_head().unwrap();
    let barrier = std::sync::Barrier::new(2);
    let (ra, rb) = std::thread::scope(|s| {
        let ha = s.spawn(|| {
            barrier.wait();
            a.publish(Some(&base), &[(mpath(P1), b"from-a".to_vec())])
                .unwrap()
        });
        let hb = s.spawn(|| {
            barrier.wait();
            b.publish(Some(&base), &[(mpath(P2), b"from-b".to_vec())])
                .unwrap()
        });
        (ha.join().unwrap(), hb.join().unwrap())
    });
    let wins = [&ra, &rb]
        .iter()
        .filter(|o| matches!(o, PublishOutcome::Published { .. }))
        .count();
    assert_eq!(wins, 1, "a={ra:?} b={rb:?}");
    assert_eq!(env.remote_commit_count(), 2);
}

#[test]
fn rewound_or_rewritten_remote_is_refused() {
    let env = Env::new();
    let a = env.storage("a.git");
    let c1 = published(a.publish(None, &[(mpath(P1), b"g1".to_vec())]).unwrap());
    let c2 = published(
        a.publish(Some(&c1), &[(mpath(P1), b"g2".to_vec())])
            .unwrap(),
    );
    assert_eq!(a.fetch_head().unwrap().as_deref(), Some(c2.as_str()));

    // 遠端被退回到舊版本
    env.set_remote_main(&c1);
    match a.fetch_head() {
        Err(StorageError::Rewound { old, new }) => {
            assert_eq!(old, c2);
            assert_eq!(new, c1);
        }
        r => panic!("應拒絕回滾：{r:?}"),
    }
    assert_eq!(
        a.last_verified_head().unwrap().as_deref(),
        Some(c2.as_str())
    );

    // 遠端被改寫成無關歷史
    let forged = env.forge_remote(None, &[("100644", mpath(P1).as_str(), b"forged")]);
    assert!(matches!(a.fetch_head(), Err(StorageError::Rewound { .. })));
    assert_eq!(
        a.last_verified_head().unwrap().as_deref(),
        Some(c2.as_str())
    );
    assert_ne!(forged, c2);

    // 一次性 incoming ref 不殘留
    let refs = env
        .git()
        .run_ok(a.mirror(), &["for-each-ref", "--format=%(refname)"])
        .unwrap();
    assert!(!refs.contains("refs/amagi/incoming"), "{refs}");
}

#[test]
fn unexpected_tree_entries_are_refused() {
    let cases: [(&str, &str); 4] = [
        ("100644", "README.md"),
        (
            "100755",
            "projects/11111111-1111-4111-8111-111111111111/manifest.age",
        ),
        (
            "120000",
            "projects/11111111-1111-4111-8111-111111111111/manifest.age",
        ),
        (
            "100644",
            "projects/11111111-1111-4111-8111-111111111111/plain.txt",
        ),
    ];
    for (mode, path) in cases {
        let env = Env::new();
        let a = env.storage("a.git");
        let c1 = published(a.publish(None, &[(mpath(P1), b"ok".to_vec())]).unwrap());
        a.fetch_head().unwrap();
        env.forge_remote(Some(&c1), &[(mode, path, b"synthetic plaintext")]);
        match a.fetch_head() {
            Err(StorageError::UnexpectedEntry(e)) => assert!(e.contains(path), "{e}"),
            r => panic!("{mode} {path} 應被拒：{r:?}"),
        }
        assert_eq!(
            a.last_verified_head().unwrap().as_deref(),
            Some(c1.as_str())
        );
    }
}

#[test]
fn size_limits_stop_before_anything_is_published() {
    let env = Env::new();
    let a = env.storage("a.git").with_limits(10, 15);
    assert!(matches!(
        a.publish(None, &[(mpath(P1), vec![0; 11])]),
        Err(StorageError::TooLarge {
            len: 11,
            limit: 10,
            ..
        })
    ));
    assert!(matches!(
        a.publish(None, &[(mpath(P1), vec![0; 8]), (opath(P1, 1), vec![0; 8])]),
        Err(StorageError::PublishTooLarge {
            total: 16,
            limit: 15
        })
    ));
    assert_eq!(env.remote_head(), None);
    assert!(a.publish(None, &[(mpath(P1), vec![0; 10])]).is_ok());
}

#[test]
fn transport_failure_is_an_error_not_a_rejection() {
    let env = Env::new();
    let missing = env.root.join("no-such-remote.git");
    let a = GitStorage::open(
        env.git(),
        &env.root.join("a.git"),
        &missing.to_str().unwrap().replace('\\', "/"),
    )
    .unwrap();
    // D19：連不上遠端歸為可區分的 Unreachable（原為 Git(_)）；push 失敗維持 Git(_)（結果未知，不得當成離線）
    assert!(matches!(a.fetch_head(), Err(StorageError::Unreachable(_))));
    assert!(matches!(
        a.publish(None, &[(mpath(P1), b"m".to_vec())]),
        Err(StorageError::Git(_))
    ));
}

#[test]
fn versions_of_lists_changes_newest_first_and_stops() {
    let env = Env::new();
    let a = env.storage("a.git");
    let c1 = published(a.publish(None, &[(mpath(P1), b"g1".to_vec())]).unwrap());
    let c2 = published(
        a.publish(Some(&c1), &[(mpath(P2), b"other".to_vec())])
            .unwrap(),
    );
    let c3 = published(
        a.publish(Some(&c2), &[(mpath(P1), b"g2".to_vec())])
            .unwrap(),
    );
    let c4 = published(
        a.publish(Some(&c3), &[(mpath(P1), b"g3".to_vec())])
            .unwrap(),
    );
    assert_eq!(
        a.versions_of(&c4, &mpath(P1), None).unwrap(),
        vec![c4.clone(), c3.clone(), c1.clone()]
    );
    assert_eq!(
        a.versions_of(&c4, &mpath(P1), Some(&c3)).unwrap(),
        vec![c4.clone()]
    );
    assert_eq!(
        a.versions_of(&c4, &mpath(P2), None).unwrap(),
        vec![c2.clone()]
    );
    assert!(a.contains(&c4, &c1).unwrap());
    assert!(!a.contains(&c1, &c4).unwrap());
    assert!(!a.contains(&c4, &"ab".repeat(20)).unwrap());
}

#[test]
fn bad_inputs_are_rejected() {
    let env = Env::new();
    let a = env.storage("a.git");
    assert!(a.read("HEAD", &mpath(P1)).is_err());
    assert!(a.contains("main", &"ab".repeat(20)).is_err());
    assert!(a
        .publish(Some("--force"), &[(mpath(P1), b"m".to_vec())])
        .is_err());
    assert!(a.publish(None, &[]).is_err());
    assert_eq!(env.remote_head(), None);

    // 非 bare 目錄不能當鏡像
    let wt = env.root.join("worktree");
    std::fs::create_dir(&wt).unwrap();
    env.git().run_ok(&wt, &["init", "-q"]).unwrap();
    assert!(matches!(
        GitStorage::open(env.git(), &wt, &env.url()),
        Err(StorageError::NotBare(_))
    ));
}

#[test]
fn merge_commits_in_storage_history_are_refused() {
    let env = Env::new();
    let a = env.storage("a.git");
    let c1 = published(a.publish(None, &[(mpath(P1), b"g1".to_vec())]).unwrap());
    a.fetch_head().unwrap();
    let side = env.forge_remote(None, &[("100644", mpath(P2).as_str(), b"side")]);
    let merge = env.forge_remote_parents(
        &[&c1, &side],
        &[("100644", mpath(P1).as_str(), b"g2-on-merge")],
    );
    match a.fetch_head() {
        Err(StorageError::NonLinearHistory(m)) => assert_eq!(m, merge),
        r => panic!("應拒絕 merge：{r:?}"),
    }
    assert_eq!(
        a.last_verified_head().unwrap().as_deref(),
        Some(c1.as_str())
    );

    // 首次取得（無舊 head）也檢查全歷史
    let fresh = env.storage("fresh.git");
    assert!(matches!(
        fresh.fetch_head(),
        Err(StorageError::NonLinearHistory(_))
    ));
}

#[test]
fn read_refuses_oversized_blob() {
    let env = Env::new();
    let writer = env.storage("w.git");
    let c1 = published(writer.publish(None, &[(mpath(P1), vec![7; 11])]).unwrap());
    let reader = env.storage("r.git").with_limits(10, 100);
    reader.fetch_head().unwrap();
    assert!(matches!(
        reader.read(&c1, &mpath(P1)),
        Err(StorageError::TooLarge {
            len: 11,
            limit: 10,
            ..
        })
    ));
    assert_eq!(writer.read(&c1, &mpath(P1)).unwrap().unwrap().len(), 11);
}

#[test]
fn url_with_secret_parts_is_refused_at_open() {
    let env = Env::new();
    for bad in [
        format!("{}?access_token=SYNTHETIC_QUERY_TOKEN", env.url()),
        format!("{}#frag", env.url()),
        "https://user:pw@example.invalid/x.git".to_string(),
    ] {
        match GitStorage::open(env.git(), &env.root.join("u.git"), &bad) {
            Err(StorageError::BadUrl(e)) => {
                assert!(!e.to_string().contains("SYNTHETIC"), "{e}")
            }
            Err(e) => panic!("應為 BadUrl：{e}"),
            Ok(_) => panic!("應拒絕"),
        }
    }
    assert!(!env.root.join("u.git").exists(), "被拒時不應建立鏡像");
}

#[test]
fn prepare_has_no_remote_side_effect_and_prepared_is_bound_to_its_mirror() {
    let env = Env::new();
    let a = env.storage("a.git");
    let p = a.prepare(None, &[(mpath(P1), b"m".to_vec())]).unwrap();
    assert_eq!(p.base(), None);
    assert_eq!(p.total_bytes(), 1);
    // 只準備、未推送：遠端仍是空的
    assert_eq!(env.remote_head(), None);
    assert_eq!(a.fetch_head().unwrap(), None);

    // 另一個鏡像沒有這個 commit，不得代為推送
    let b = env.storage("b.git");
    // M2 r1：分類不變，另保留經遮罩的 rev-list exit code 與 stderr 供診斷
    match b.publish_prepared(&p) {
        Err(StorageError::StalePrepared { detail: Some(d) }) => {
            assert!(d.contains("rev-list") && d.contains("exit 128"), "{d}");
            assert!(!d.contains("stderr 空白"), "{d}");
        }
        other => panic!("應為帶診斷的 StalePrepared：{other:?}"),
    }
    assert_eq!(env.remote_head(), None);

    assert_eq!(
        a.publish_prepared(&p).unwrap(),
        PublishOutcome::Published {
            commit: p.commit().to_string()
        }
    );
    // 同一份 prepared 再推一次：遠端已是該 commit，push 為 no-op，不產生第二個發布
    assert!(matches!(
        a.publish_prepared(&p).unwrap(),
        PublishOutcome::Published { .. }
    ));
    assert_eq!(env.remote_commit_count(), 1);
}

/// R1 驗收：journal 先記 publishing 再推送；回應「遺失」並重開後，以 planned commit 查證，不重複發布。
#[test]
fn journal_recovery_with_planned_commit() {
    use amagi_journal::{Journal, OpKind, OpState};
    const S: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const OP_OK: &str = "cccccccc-0000-4000-8000-000000000001";
    const OP_LOST: &str = "cccccccc-0000-4000-8000-000000000002";

    let env = Env::new();
    let db = env.root.join("amagi.db");
    let mirror = env.root.join("a.git");
    {
        let mut j = Journal::open(&db).unwrap();
        j.add_storage(S, &env.url(), &mirror).unwrap();
        j.add_project(P1, S, &env.root.join("repo"), &["main"])
            .unwrap();
        let a = env.storage("a.git");

        // 情境一：推送成功，但「回應遺失」——呼叫端沒能記錄結果就崩潰
        j.begin_op(OP_OK, P1, OpKind::Push).unwrap();
        let p = a.prepare(None, &[(mpath(P1), b"g1".to_vec())]).unwrap();
        j.mark_publishing(OP_OK, p.base(), p.commit(), 1).unwrap();
        a.publish_prepared(&p).unwrap();

        // 情境二：已記 publishing，但推送前就崩潰
        j.begin_op(OP_LOST, P1, OpKind::Push).unwrap();
        let head = a.fetch_head().unwrap().unwrap();
        let p2 = a
            .prepare(Some(&head), &[(mpath(P1), b"g2".to_vec())])
            .unwrap();
        j.mark_publishing(OP_LOST, p2.base(), p2.commit(), 2)
            .unwrap();
    }
    assert_eq!(env.remote_commit_count(), 1);

    // 重開：依 journal 逐一查證
    let j = Journal::open(&db).unwrap();
    let a = env.storage("a.git");
    let head = a.fetch_head().unwrap().unwrap();
    let pending = j.unfinished_ops().unwrap();
    assert_eq!(pending.len(), 2);
    for op in pending {
        let planned = op.planned_commit.as_deref().unwrap();
        let landed = a.contains(&head, planned).unwrap();
        let state = if landed {
            OpState::Succeeded
        } else {
            OpState::Failed
        };
        j.finish_op(&op.operation_id, state, None).unwrap();
    }
    assert_eq!(
        j.operation(OP_OK).unwrap().unwrap().state,
        OpState::Succeeded
    );
    assert_eq!(
        j.operation(OP_LOST).unwrap().unwrap().state,
        OpState::Failed
    );
    // 查證過程沒有重新發布任何東西
    assert_eq!(env.remote_commit_count(), 1);
    assert!(j.unfinished_ops().unwrap().is_empty());
}

/// 使用者全域設定 `safe.bareRepository=explicit` 時，鏡像操作仍須正常（以 --git-dir 明確指定）。
#[test]
fn works_under_safe_bare_repository_explicit() {
    let env = Env::new();
    let strict = env.root.join("strict.gitconfig");
    std::fs::write(&strict, b"[safe]\n\tbareRepository = explicit\n").unwrap();
    let git = Git::new(
        GitExe::discover().unwrap(),
        ConfigPolicy::Isolated {
            empty_config: strict,
        },
    );
    let a = GitStorage::open(git, &env.root.join("strict.git"), &env.url()).unwrap();
    let c1 = published(a.publish(None, &[(mpath(P1), b"m".to_vec())]).unwrap());
    assert_eq!(a.fetch_head().unwrap().as_deref(), Some(c1.as_str()));
    assert_eq!(a.read(&c1, &mpath(P1)).unwrap().unwrap(), b"m");
    assert!(a.contains(&c1, &c1).unwrap());
}

/// D19：只有「連不上保管庫」歸為 unreachable；回滾、改寫、不合規 tree、push 結果未知一律不是。
#[test]
fn t08_only_connection_failures_are_unreachable() {
    let env = Env::new();
    let a = env.storage("a.git");
    let c1 = published(a.publish(None, &[(mpath(P1), b"g1".to_vec())]).unwrap());
    let c2 = published(
        a.publish(Some(&c1), &[(mpath(P1), b"g2".to_vec())])
            .unwrap(),
    );
    a.fetch_head().unwrap();

    // 遠端搬走：連不上
    let away = env.root.join("remote-away.git");
    std::fs::rename(&env.remote, &away).unwrap();
    let e = a.fetch_head().unwrap_err();
    assert!(e.is_unreachable(), "{e:?}");
    // push 失敗的結果未知，不得歸為連不上
    let prepared = a
        .prepare(Some(&c2), &[(mpath(P1), b"g3".to_vec())])
        .unwrap();
    let e = a.publish_prepared(&prepared).unwrap_err();
    assert!(!e.is_unreachable(), "{e:?}");
    std::fs::rename(&away, &env.remote).unwrap();

    // 回滾
    env.set_remote_main(&c1);
    let e = a.fetch_head().unwrap_err();
    assert!(matches!(e, StorageError::Rewound { .. }) && !e.is_unreachable());
    env.set_remote_main(&c2);
    // 不合規 tree
    env.forge_remote(Some(&c2), &[("100644", "README.md", b"x")]);
    let e = a.fetch_head().unwrap_err();
    assert!(matches!(e, StorageError::UnexpectedEntry(_)) && !e.is_unreachable());
}

// ───────────── D21：信任清單檔與邀請包路徑、列出、刪除 ─────────────

const D1: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";

fn ipath(n: u8) -> StoragePath {
    StoragePath::invite(&format!("{:02x}", n).repeat(16)).unwrap()
}

#[test]
fn d21_trust_and_invite_files_publish_list_and_remove() {
    let env = Env::new();
    let a = env.storage("a.git");
    let b = env.storage("b.git");
    let trust = StoragePath::trust(D1).unwrap();
    let c1 = published(
        a.publish(
            None,
            &[
                (mpath(P1), b"manifest-1".to_vec()),
                (trust.clone(), b"trust-1".to_vec()),
                (ipath(7), b"invite-7".to_vec()),
            ],
        )
        .unwrap(),
    );
    // 另一台取得 head 時整棵 tree 通過 allowlist 檢查，並能讀到新路徑
    assert_eq!(b.fetch_head().unwrap().as_deref(), Some(c1.as_str()));
    assert_eq!(b.read(&c1, &trust).unwrap().unwrap(), b"trust-1");
    assert_eq!(b.read(&c1, &ipath(7)).unwrap().unwrap(), b"invite-7");
    // 列出：依路徑排序，blob 可用來判斷內容是否相同
    let listed = b.list(&c1).unwrap();
    let paths: Vec<&str> = listed.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![ipath(7).as_str(), mpath(P1).as_str(), trust.as_str()]
    );
    assert!(listed.iter().all(|e| e.blob.len() == 40));

    // 刪除邀請包並更新信任清單檔：一個 commit 內完成，其餘檔案原封不動
    let p = b
        .prepare_changes(
            Some(&c1),
            &[(trust.clone(), b"trust-2".to_vec())],
            &[ipath(7)],
        )
        .unwrap();
    let c2 = published(b.publish_prepared(&p).unwrap());
    assert_eq!(env.remote_commit_count(), 2);
    assert_eq!(a.fetch_head().unwrap().as_deref(), Some(c2.as_str()));
    assert_eq!(a.read(&c2, &ipath(7)).unwrap(), None);
    assert_eq!(a.read(&c2, &trust).unwrap().unwrap(), b"trust-2");
    assert_eq!(a.read(&c2, &mpath(P1)).unwrap().unwrap(), b"manifest-1");
    let after = a.list(&c2).unwrap();
    assert_eq!(after.len(), 2);
    let blob_of = |list: &[StorageEntry], p: &StoragePath| {
        list.iter().find(|e| &e.path == p).map(|e| e.blob.clone())
    };
    assert_eq!(blob_of(&after, &mpath(P1)), blob_of(&listed, &mpath(P1)));
    assert_ne!(blob_of(&after, &trust), blob_of(&listed, &trust));
    // 舊版本仍可讀（歷史保留）
    assert_eq!(a.read(&c1, &ipath(7)).unwrap().unwrap(), b"invite-7");
}

#[test]
fn d21_prepare_changes_refuses_noop_and_conflicts() {
    let env = Env::new();
    let a = env.storage("a.git");
    let trust = StoragePath::trust(D1).unwrap();
    let c1 = published(
        a.publish(
            None,
            &[
                (mpath(P1), b"manifest-1".to_vec()),
                (trust.clone(), b"trust-1".to_vec()),
            ],
        )
        .unwrap(),
    );
    // 沒有任何輸入
    assert!(matches!(
        a.prepare_changes(Some(&c1), &[], &[]),
        Err(StorageError::Unexpected(_))
    ));
    // 刪除不存在的檔案、寫入相同內容：沒有實際變更，不產生空 commit
    assert!(matches!(
        a.prepare_changes(Some(&c1), &[], &[ipath(9)]),
        Err(StorageError::NoChange)
    ));
    assert!(matches!(
        a.prepare_changes(Some(&c1), &[(trust.clone(), b"trust-1".to_vec())], &[]),
        Err(StorageError::NoChange)
    ));
    assert!(matches!(
        a.prepare(Some(&c1), &[(trust.clone(), b"trust-1".to_vec())]),
        Err(StorageError::NoChange)
    ));
    // 同一路徑同時寫入與刪除
    assert!(matches!(
        a.prepare_changes(
            Some(&c1),
            &[(trust.clone(), b"trust-2".to_vec())],
            std::slice::from_ref(&trust)
        ),
        Err(StorageError::ConflictingChange(_))
    ));
    // 刪除不存在的檔案＋其他實際變更：可以
    let p = a
        .prepare_changes(
            Some(&c1),
            &[(trust.clone(), b"trust-2".to_vec())],
            &[ipath(9)],
        )
        .unwrap();
    published(a.publish_prepared(&p).unwrap());
    // 以上被拒絕的情況都沒有留下暫存 index，也沒有碰遠端
    assert_eq!(env.remote_commit_count(), 2);
    let leftovers: Vec<String> = std::fs::read_dir(a.mirror())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("amagi-index"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn d21_malformed_trust_and_invite_entries_are_refused() {
    let o = "ab".repeat(16);
    for (path, mode) in [
        ("trust/README.md".to_string(), "100644"),
        (format!("trust/{D1}.json"), "100644"),
        (format!("trust/{D1}.age"), "100755"),
        (format!("trust/x/{D1}.age"), "100644"),
        (format!("invites/{o}.txt"), "100644"),
        (format!("invites/{D1}.age"), "100644"),
        (format!("invites/{o}.age"), "120000"),
    ] {
        let env = Env::new();
        env.forge_remote(None, &[(mode, path.as_str(), b"x")]);
        let a = env.storage("a.git");
        assert!(
            matches!(a.fetch_head(), Err(StorageError::UnexpectedEntry(_))),
            "應拒絕 {mode} {path}"
        );
    }
    // 合法的兩種新路徑由外部寫入時可正常取得
    let env = Env::new();
    let head = env.forge_remote(
        None,
        &[
            ("100644", &format!("trust/{D1}.age"), b"t"),
            ("100644", &format!("invites/{o}.age"), b"i"),
        ],
    );
    let a = env.storage("a.git");
    assert_eq!(a.fetch_head().unwrap().as_deref(), Some(head.as_str()));
    assert_eq!(a.list(&head).unwrap().len(), 2);
}
