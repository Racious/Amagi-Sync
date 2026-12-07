//! 以真實 Git 執行的整合測試。全部在暫存目錄的合成 repo 內進行。

use std::ffi::OsStr;
use std::path::Path;
use std::sync::{Arc, Mutex};

use amagi_git_adapter::{ConfigPolicy, Git, GitError, GitEvent, GitExe, RunOpts, MIN_GIT_VERSION};

fn isolated(dir: &Path) -> Git {
    let empty = dir.join("empty.gitconfig");
    std::fs::write(&empty, b"").unwrap();
    Git::new(
        GitExe::discover().expect("本機須有 Git"),
        ConfigPolicy::Isolated {
            empty_config: empty,
        },
    )
}

const IDENT: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "amagi-test"),
    ("GIT_AUTHOR_EMAIL", "test@amagi.invalid"),
    ("GIT_COMMITTER_NAME", "amagi-test"),
    ("GIT_COMMITTER_EMAIL", "test@amagi.invalid"),
];

fn ident_env() -> Vec<(&'static str, &'static OsStr)> {
    IDENT.iter().map(|(k, v)| (*k, OsStr::new(*v))).collect()
}

#[test]
fn discover_returns_absolute_path_meeting_minimum() {
    let exe = GitExe::discover().unwrap();
    assert!(exe.path().is_absolute());
    assert!(exe.version() >= MIN_GIT_VERSION);
}

#[test]
fn relative_or_missing_exe_is_rejected() {
    assert!(matches!(
        GitExe::at("git.exe"),
        Err(GitError::NotAbsolute(_))
    ));
    let tmp = tempfile::tempdir().unwrap();
    assert!(matches!(
        GitExe::at(tmp.path().join("no-such-git.exe")),
        Err(GitError::NotFound(_))
    ));
}

#[test]
fn isolated_policy_ignores_user_config() {
    let tmp = tempfile::tempdir().unwrap();
    let git = isolated(tmp.path());
    // 隔離模式下 global／system 皆不讀，user.name 必然不存在
    let out = git
        .run(tmp.path(), &["config", "--get", "user.name"])
        .unwrap();
    assert_eq!(out.code, 1, "stdout={}", out.text());
}

#[test]
fn stdin_is_passed_and_large_output_does_not_deadlock() {
    let tmp = tempfile::tempdir().unwrap();
    let git = isolated(tmp.path());
    let repo = tmp.path().join("bare.git");
    git.run_ok(
        tmp.path(),
        &["init", "--bare", "-q", repo.to_str().unwrap()],
    )
    .unwrap();
    let sha = git
        .run_ok_with(
            &repo,
            &["hash-object", "-w", "--stdin"],
            &RunOpts {
                stdin: Some(b"hello\n"),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(sha, "ce013625030ba8dba906f756967f9e9ca394464a");

    // 8 MiB 輸入、經 cat-file 原樣輸出：stdin 與 stdout 同時大量傳輸
    let big: Vec<u8> = (0..8 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
    let big_sha = git
        .run_ok_with(
            &repo,
            &["hash-object", "-w", "--stdin"],
            &RunOpts {
                stdin: Some(&big),
                ..Default::default()
            },
        )
        .unwrap();
    let out = git.run(&repo, &["cat-file", "blob", &big_sha]).unwrap();
    assert!(out.success());
    assert_eq!(out.stdout, big);
}

#[test]
fn failure_error_and_events_are_redacted() {
    let tmp = tempfile::tempdir().unwrap();
    let events: Arc<Mutex<Vec<GitEvent>>> = Arc::default();
    let sink_events = events.clone();
    let git = isolated(tmp.path()).with_sink(Arc::new(move |e: &GitEvent| {
        sink_events.lock().unwrap().push(e.clone());
    }));
    // 連到本機必定拒絕連線的埠；URL 內含假帳密
    let url = "https://someone:s3cr3t-token@127.0.0.1:9/x.git";
    let err = git.run_ok(tmp.path(), &["ls-remote", url]).unwrap_err();
    let msg = err.to_string();
    assert!(matches!(err, GitError::Failed { .. }), "{msg}");
    assert!(!msg.contains("s3cr3t"), "錯誤訊息洩漏帳密：{msg}");
    assert!(msg.contains("https://***@127.0.0.1:9/x.git"), "{msg}");

    let ev = events.lock().unwrap();
    assert_eq!(ev.len(), 1);
    let dump = format!("{:?}", ev[0]);
    assert!(!dump.contains("s3cr3t"), "log 事件洩漏帳密：{dump}");
    assert_ne!(ev[0].code, 0);
    assert_eq!(git.calls(), 1);
}

#[test]
fn stdout_is_never_logged() {
    let tmp = tempfile::tempdir().unwrap();
    let events: Arc<Mutex<Vec<GitEvent>>> = Arc::default();
    let sink_events = events.clone();
    let git = isolated(tmp.path()).with_sink(Arc::new(move |e: &GitEvent| {
        sink_events.lock().unwrap().push(e.clone());
    }));
    let repo = tmp.path().join("bare.git");
    git.run_ok(
        tmp.path(),
        &["init", "--bare", "-q", repo.to_str().unwrap()],
    )
    .unwrap();
    let marker = b"SYNTHETIC-SOURCE-MARKER-7f3a\n";
    let sha = git
        .run_ok_with(
            &repo,
            &["hash-object", "-w", "--stdin"],
            &RunOpts {
                stdin: Some(marker),
                ..Default::default()
            },
        )
        .unwrap();
    git.run_ok(&repo, &["cat-file", "blob", &sha]).unwrap();
    let ev = events.lock().unwrap();
    let last = ev.last().unwrap();
    assert_eq!(last.stdout_len, marker.len());
    assert!(!format!("{ev:?}").contains("SYNTHETIC-SOURCE-MARKER"));
}

#[test]
fn argv_is_not_interpreted_by_a_shell() {
    let tmp = tempfile::tempdir().unwrap();
    let git = isolated(tmp.path());
    let repo = tmp.path().join("工作 區");
    std::fs::create_dir(&repo).unwrap();
    git.run_ok(&repo, &["init", "-q", "-b", "main"]).unwrap();
    // 檔名含空白、中文與各種 shell 特殊字元；若經 shell 解讀會被拆開或執行
    let names = [
        "中文 空格.txt",
        "$(echo pwned).txt",
        "a & b ; c.txt",
        "quote'\"mix.txt",
        "pct%PATH%.txt",
    ];
    let names: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| !(cfg!(windows) && n.contains('"')))
        .collect();
    for n in &names {
        std::fs::write(repo.join(n), n.as_bytes()).unwrap();
    }
    let mut add = vec!["add", "--"];
    add.extend(names.iter().copied());
    git.run_ok(&repo, &add).unwrap();
    let env = ident_env();
    git.run_ok_with(
        &repo,
        &["commit", "-q", "-m", "合成提交 $(x) & y"],
        &RunOpts {
            env: &env,
            ..Default::default()
        },
    )
    .unwrap();
    let listed = git
        .run_ok(&repo, &["-c", "core.quotepath=false", "ls-files", "-z"])
        .unwrap();
    let mut got: Vec<&str> = listed.split('\0').filter(|s| !s.is_empty()).collect();
    got.sort();
    let mut want = names.clone();
    want.sort();
    assert_eq!(got, want);
    let msg = git.run_ok(&repo, &["log", "-1", "--format=%s"]).unwrap();
    assert_eq!(msg, "合成提交 $(x) & y");
    assert!(!tmp.path().join("pwned.txt").exists());
}

#[test]
fn query_token_is_redacted_in_error_and_event() {
    let tmp = tempfile::tempdir().unwrap();
    let events: Arc<Mutex<Vec<GitEvent>>> = Arc::default();
    let sink_events = events.clone();
    let git = isolated(tmp.path()).with_sink(Arc::new(move |e: &GitEvent| {
        sink_events.lock().unwrap().push(e.clone());
    }));
    let url = "https://127.0.0.1:9/x.git?access_token=SYNTH_QUERY_TOKEN";
    let err = git.run_ok(tmp.path(), &["ls-remote", url]).unwrap_err();
    let msg = err.to_string();
    assert!(!msg.contains("SYNTH_QUERY_TOKEN"), "錯誤訊息洩漏：{msg}");
    let dump = format!("{:?}", events.lock().unwrap());
    assert!(!dump.contains("SYNTH_QUERY_TOKEN"), "log 事件洩漏：{dump}");
}

/// M2 r1：錯誤訊息須能分辨「無 exit code」、一般 exit code、Windows 的負值結束碼（含 NTSTATUS），
/// 以及 stderr 空白（審查曾見 `code: -1`、stderr 空白而無從判斷）。
#[test]
fn m2r1_failed_message_distinguishes_exit_kinds_and_empty_stderr() {
    use amagi_git_adapter::{describe_exit, NO_EXIT_CODE};
    assert_eq!(describe_exit(&1), "exit 1");
    assert!(describe_exit(&NO_EXIT_CODE).contains("無 exit code"));
    let m1 = describe_exit(&-1);
    assert!(
        m1.contains("0xFFFFFFFF") && m1.contains("非無法取得"),
        "{m1}"
    );
    let nt = describe_exit(&(0xC000_0142_u32 as i32));
    assert!(nt.contains("0xC0000142") && nt.contains("NTSTATUS"), "{nt}");
    let e = GitError::Failed {
        args: "rev-parse".into(),
        code: -1,
        stderr: String::new(),
    };
    let s = e.to_string();
    assert!(s.contains("0xFFFFFFFF") && s.contains("stderr 空白"), "{s}");
}
