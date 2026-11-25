//! Git 程序呼叫層：一律以 argv 傳參（`Command::args`），不經 shell 字串拼接。
//! 每次呼叫都寫入證據 log，並以環境變數隔離使用者的 global／system git config。

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub type Res<T> = Result<T, String>;

pub struct Ctx {
    pub git_exe: String,
    /// 本次執行的隔離工作根目錄（poc/work/run-*）
    pub root: PathBuf,
    empty_cfg: PathBuf,
    log: Mutex<File>,
    clock: AtomicU64,
    pub git_calls: AtomicU64,
}

pub struct GitOut {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl GitOut {
    pub fn ok(&self) -> bool {
        self.code == 0
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_string()
    }
    pub fn all(&self) -> String {
        format!("{}\n{}", self.text(), self.stderr.trim())
            .trim()
            .to_string()
    }
}

pub fn p2s(p: &Path) -> &str {
    p.to_str().expect("POC 路徑須為有效 Unicode")
}

/// 本機路徑轉為 git 可接受的 URL 形式（正斜線）。
pub fn url_of(p: &Path) -> String {
    p2s(p).replace('\\', "/")
}

fn clip(s: &str) -> String {
    let mut out = String::new();
    for (i, line) in s.lines().enumerate() {
        if i >= 16 || out.len() > 1600 {
            out.push_str("    …(截斷)\n");
            break;
        }
        out.push_str("    ");
        out.push_str(line);
        out.push('\n');
    }
    out
}

impl Ctx {
    pub fn new(git_exe: String, root: PathBuf, log_path: &Path) -> Res<Ctx> {
        let empty_cfg = root.join("empty.gitconfig");
        std::fs::write(&empty_cfg, b"").map_err(|e| e.to_string())?;
        let log = File::create(log_path).map_err(|e| e.to_string())?;
        Ok(Ctx {
            git_exe,
            root,
            empty_cfg,
            log: Mutex::new(log),
            clock: AtomicU64::new(0),
            git_calls: AtomicU64::new(0),
        })
    }

    pub fn log(&self, line: &str) {
        let mut f = self.log.lock().unwrap();
        let _ = writeln!(f, "{line}");
    }

    /// 執行 git。`who` 僅為 log 標籤；`envs` 可覆寫作者身份或指定 GIT_INDEX_FILE。
    pub fn git_full(&self, dir: &Path, who: &str, args: &[&str], envs: &[(&str, &str)]) -> GitOut {
        let n = self.clock.fetch_add(1, Ordering::SeqCst);
        self.git_calls.fetch_add(1, Ordering::SeqCst);
        // 固定且遞增的時間，讓合成 commit SHA 可重現
        let date = format!("{} +0000", 1_767_225_600u64 + n * 60);
        let mut cmd = Command::new(&self.git_exe);
        cmd.current_dir(dir)
            .args(args)
            .stdin(Stdio::null())
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env("GIT_CONFIG_GLOBAL", &self.empty_cfg)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .env("GIT_AUTHOR_NAME", "amagi-poc")
            .env("GIT_AUTHOR_EMAIL", "poc@amagi.invalid")
            .env("GIT_COMMITTER_NAME", "amagi-poc")
            .env("GIT_COMMITTER_EMAIL", "poc@amagi.invalid")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date);
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let shown: Vec<String> = args
            .iter()
            .map(|a| {
                if a.contains(' ') {
                    format!("\"{a}\"")
                } else {
                    a.to_string()
                }
            })
            .collect();
        let rel = dir.strip_prefix(&self.root).unwrap_or(dir);
        let out = match cmd.output() {
            Ok(o) => GitOut {
                code: o.status.code().unwrap_or(-1),
                stdout: o.stdout,
                stderr: String::from_utf8_lossy(&o.stderr).to_string(),
            },
            Err(e) => GitOut {
                code: -1,
                stdout: vec![],
                stderr: format!("spawn failed: {e}"),
            },
        };
        let so = String::from_utf8_lossy(&out.stdout);
        let so = if std::str::from_utf8(&out.stdout).is_err() || so.contains('\u{fffd}') {
            format!("<binary {} bytes>", out.stdout.len())
        } else {
            so.to_string()
        };
        self.log(&format!(
            "[{who}] (cwd={}) $ git {}\n  exit={}\n{}{}",
            rel.display(),
            shown.join(" "),
            out.code,
            clip(&so),
            clip(&out.stderr)
        ));
        out
    }

    pub fn git(&self, dir: &Path, who: &str, args: &[&str]) -> GitOut {
        self.git_full(dir, who, args, &[])
    }

    /// 必須成功的呼叫；失敗回傳含 stderr 的錯誤。
    pub fn git_ok(&self, dir: &Path, who: &str, args: &[&str]) -> Res<String> {
        let o = self.git(dir, who, args);
        if o.ok() {
            Ok(o.text())
        } else {
            Err(format!(
                "git {:?} 失敗 (exit {}): {}",
                args,
                o.code,
                o.stderr.trim()
            ))
        }
    }
}
