//! 獨立測試二進位：此檔會改動行程環境變數，不與其他測試共用行程。

use std::path::Path;

use amagi_git_adapter::{ConfigPolicy, Git, GitExe};

fn canon(p: &Path) -> String {
    std::fs::canonicalize(p)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("//?/")
        .to_lowercase()
}

#[test]
fn inherited_git_env_cannot_redirect_the_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let decoy = tmp.path().join("decoy.git");
    let real = tmp.path().join("real");
    std::fs::create_dir(&real).unwrap();

    let empty = tmp.path().join("empty.gitconfig");
    std::fs::write(&empty, b"").unwrap();
    let git = Git::new(
        GitExe::discover().unwrap(),
        ConfigPolicy::Isolated {
            empty_config: empty,
        },
    );
    git.run_ok(
        tmp.path(),
        &["init", "--bare", "-q", decoy.to_str().unwrap()],
    )
    .unwrap();
    git.run_ok(&real, &["init", "-q", "-b", "main"]).unwrap();

    // 模擬呼叫端環境被污染：指向誘餌 repo、注入 -c 設定
    std::env::set_var("GIT_DIR", &decoy);
    std::env::set_var("GIT_WORK_TREE", tmp.path());
    std::env::set_var("GIT_CONFIG_COUNT", "1");
    std::env::set_var("GIT_CONFIG_KEY_0", "user.name");
    std::env::set_var("GIT_CONFIG_VALUE_0", "injected");

    let gd = git
        .run_ok(&real, &["rev-parse", "--absolute-git-dir"])
        .unwrap();
    assert_eq!(canon(Path::new(&gd)), canon(&real.join(".git")));
    let name = git.run(&real, &["config", "--get", "user.name"]).unwrap();
    assert_eq!(name.code, 1, "注入的設定生效了：{}", name.text());

    for k in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_CONFIG_COUNT",
        "GIT_CONFIG_KEY_0",
        "GIT_CONFIG_VALUE_0",
    ] {
        std::env::remove_var(k);
    }
}
