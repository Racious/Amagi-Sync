//! Amagi Sync 的 Git 執行層。
//!
//! - Git 執行檔以**絕對路徑**固定，啟動時檢查最低版本（D14）。
//! - 一律以 argv 傳參，不經 shell 拼接。
//! - 清除會改變 repo 位置或行為的 `GIT_*` 環境變數；依情境選擇是否沿用使用者的 Git 設定（D09）。
//! - log 事件只含遮罩後的 argv 與 stderr；stdout 只記長度（可能含原始碼）。

mod redact;
mod refs;
mod version;

use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use thiserror::Error;

pub use redact::{redact_arg, redact_text, validate_remote_url, UrlError};
pub use refs::{is_full_sha1, validate_branch_name, validate_sha1, RefError};
pub use version::{GitVersion, MIN_GIT_VERSION};

/// 沿用使用者 Git 設定時仍允許保留的 `GIT_*` 環境變數（連線與認證相關）。
const INHERIT_ENV_ALLOW: &[&str] = &[
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_SSH_VARIANT",
    "GIT_ASKPASS",
];

#[derive(Debug, Error)]
pub enum GitError {
    #[error("找不到 Git 執行檔：{0}")]
    NotFound(String),
    #[error("Git 執行檔路徑必須是絕對路徑：{0}")]
    NotAbsolute(PathBuf),
    #[error("無法解析 Git 版本輸出")]
    UnknownVersion,
    #[error("Git 版本 {found} 低於最低需求 {min}，請升級 Git")]
    TooOld { found: GitVersion, min: GitVersion },
    #[error("無法啟動 Git：{0}")]
    Spawn(String),
    #[error("git {args} 失敗（{}）：{}", describe_exit(.code), describe_stderr(.stderr))]
    Failed {
        /// 已遮罩
        args: String,
        code: i32,
        /// 已遮罩並截斷
        stderr: String,
    },
}

/// 子行程沒有 exit code 時（Unix 上被訊號終止）[`GitOutput::code`] 的值。
/// Windows 的行程一律有 exit code：該平台上出現 `-1` 代表行程**實際**以 0xFFFFFFFF 結束，不是「無法取得」。
pub const NO_EXIT_CODE: i32 = i32::MIN;

/// 診斷用的 exit code 說明：區分「無 exit code」、一般 exit code，以及 Windows 上的負值
/// （另以十六進位呈現；0xC0000000 以上為 NTSTATUS，表示行程異常終止，例如 0xC0000142 DLL 初始化失敗）。
pub fn describe_exit(code: &i32) -> String {
    let code = *code;
    if code == NO_EXIT_CODE {
        return "無 exit code：行程被訊號終止".into();
    }
    if code >= 0 {
        return format!("exit {code}");
    }
    let hex = code as u32;
    let note = if code == -1 {
        "；行程實際回傳的結束碼，非無法取得"
    } else if hex >= 0xC000_0000 {
        "；NTSTATUS，行程異常終止"
    } else {
        ""
    };
    format!("exit {code}＝0x{hex:08X}{note}")
}

fn describe_stderr(stderr: &str) -> String {
    if stderr.trim().is_empty() {
        "（stderr 空白）".into()
    } else {
        stderr.to_string()
    }
}

/// 已驗證的 Git 執行檔：絕對路徑，版本不低於 [`MIN_GIT_VERSION`]。
#[derive(Debug, Clone)]
pub struct GitExe {
    path: PathBuf,
    version: GitVersion,
}

impl GitExe {
    /// 使用指定的絕對路徑。
    pub fn at(path: impl Into<PathBuf>) -> Result<GitExe, GitError> {
        let path = path.into();
        if !path.is_absolute() {
            return Err(GitError::NotAbsolute(path));
        }
        if !path.is_file() {
            return Err(GitError::NotFound(path.display().to_string()));
        }
        let out = base_command(&path)
            .arg("--version")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| GitError::Spawn(e.to_string()))?;
        if !out.status.success() {
            return Err(GitError::UnknownVersion);
        }
        let version = GitVersion::parse(&String::from_utf8_lossy(&out.stdout))
            .ok_or(GitError::UnknownVersion)?;
        if version < MIN_GIT_VERSION {
            return Err(GitError::TooOld {
                found: version,
                min: MIN_GIT_VERSION,
            });
        }
        Ok(GitExe { path, version })
    }

    /// 從 PATH 中**只看絕對路徑**的項目尋找 Git，解析一次後固定使用。
    /// 正式版應在設定中保存結果，之後以 [`GitExe::at`] 載入，不每次重新搜尋。
    pub fn discover() -> Result<GitExe, GitError> {
        let name = if cfg!(windows) { "git.exe" } else { "git" };
        let path_var = std::env::var_os("PATH").unwrap_or_default();
        for dir in std::env::split_paths(&path_var) {
            if !dir.is_absolute() {
                continue;
            }
            let cand = dir.join(name);
            if cand.is_file() {
                return GitExe::at(cand);
            }
        }
        Err(GitError::NotFound("PATH 中沒有可用的 Git".into()))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn version(&self) -> GitVersion {
        self.version
    }
}

/// 是否沿用使用者的 Git 設定。
#[derive(Debug, Clone)]
pub enum ConfigPolicy {
    /// 沿用 global／system 設定（專案 repo、需要認證的 storage 遠端）。
    Inherit,
    /// 忽略 global／system 設定；`empty_config` 須為一個存在的空檔（測試與內部暫存 repo）。
    Isolated { empty_config: PathBuf },
}

/// 一次 Git 呼叫的 log 事件（已遮罩）。
#[derive(Debug, Clone)]
pub struct GitEvent {
    pub seq: u64,
    pub cwd: PathBuf,
    pub args: Vec<String>,
    pub code: i32,
    pub stdout_len: usize,
    pub stderr: String,
    pub millis: u128,
}

pub type EventSink = Arc<dyn Fn(&GitEvent) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct GitOutput {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl GitOutput {
    pub fn success(&self) -> bool {
        self.code == 0
    }

    /// stdout 轉為去頭尾空白的文字（非 UTF-8 以替代字元呈現）。
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_string()
    }
}

/// 單次呼叫的額外選項。
#[derive(Default)]
pub struct RunOpts<'a> {
    pub env: &'a [(&'a str, &'a OsStr)],
    pub stdin: Option<&'a [u8]>,
}

pub struct Git {
    exe: GitExe,
    policy: ConfigPolicy,
    sink: Option<EventSink>,
    seq: AtomicU64,
}

impl Git {
    pub fn new(exe: GitExe, policy: ConfigPolicy) -> Git {
        Git {
            exe,
            policy,
            sink: None,
            seq: AtomicU64::new(0),
        }
    }

    pub fn with_sink(mut self, sink: EventSink) -> Git {
        self.sink = Some(sink);
        self
    }

    pub fn exe(&self) -> &GitExe {
        &self.exe
    }

    /// 已執行的 Git 呼叫次數。
    pub fn calls(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    /// 執行 Git。非零 exit 以 `Ok` 回傳，由呼叫端判斷；只有無法啟動時回傳 `Err`。
    pub fn run(&self, dir: &Path, args: &[&str]) -> Result<GitOutput, GitError> {
        self.run_with(dir, args, &RunOpts::default())
    }

    /// 必須成功的呼叫；回傳去頭尾空白的 stdout。
    pub fn run_ok(&self, dir: &Path, args: &[&str]) -> Result<String, GitError> {
        self.run_ok_with(dir, args, &RunOpts::default())
    }

    pub fn run_ok_with(
        &self,
        dir: &Path,
        args: &[&str],
        opts: &RunOpts,
    ) -> Result<String, GitError> {
        let out = self.run_with(dir, args, opts)?;
        if out.success() {
            Ok(out.text())
        } else {
            Err(failed(args, &out))
        }
    }

    pub fn run_with(
        &self,
        dir: &Path,
        args: &[&str],
        opts: &RunOpts,
    ) -> Result<GitOutput, GitError> {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let start = Instant::now();
        let mut cmd = base_command(self.exe.path());
        cmd.current_dir(dir).args(args);
        self.apply_env(&mut cmd);
        for (k, v) in opts.env {
            cmd.env(k, v);
        }
        cmd.stdin(if opts.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| GitError::Spawn(e.to_string()))?;
        // 另開執行緒寫入 stdin，避免與 stdout 讀取互相等待而卡死
        let writer = match (opts.stdin, child.stdin.take()) {
            (Some(bytes), Some(mut pipe)) => {
                let bytes = bytes.to_vec();
                Some(std::thread::spawn(move || {
                    let _ = pipe.write_all(&bytes);
                }))
            }
            _ => None,
        };
        let raw = child
            .wait_with_output()
            .map_err(|e| GitError::Spawn(e.to_string()))?;
        if let Some(w) = writer {
            let _ = w.join();
        }
        let out = GitOutput {
            // Unix 上被訊號終止時沒有 exit code；以 NO_EXIT_CODE 標記，與真實的 -1 區分
            code: raw.status.code().unwrap_or(NO_EXIT_CODE),
            stdout: raw.stdout,
            stderr: String::from_utf8_lossy(&raw.stderr).into_owned(),
        };
        if let Some(sink) = &self.sink {
            sink(&GitEvent {
                seq,
                cwd: dir.to_path_buf(),
                args: args.iter().map(|a| redact_arg(a)).collect(),
                code: out.code,
                stdout_len: out.stdout.len(),
                stderr: redact_text(&out.stderr),
                millis: start.elapsed().as_millis(),
            });
        }
        Ok(out)
    }

    fn apply_env(&self, cmd: &mut Command) {
        let allow: &[&str] = match self.policy {
            ConfigPolicy::Inherit => INHERIT_ENV_ALLOW,
            ConfigPolicy::Isolated { .. } => &[],
        };
        for (key, _) in std::env::vars_os() {
            let k = key.to_string_lossy().to_ascii_uppercase();
            if k.starts_with("GIT_") && !allow.contains(&k.as_str()) {
                cmd.env_remove(&key);
            }
        }
        cmd.env("GIT_TERMINAL_PROMPT", "0")
            // replace 物件可讓同一 SHA 呈現不同內容，驗證時一律停用
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            // 不因 partial clone 隱式連網抓物件
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("LC_ALL", "C");
        if let ConfigPolicy::Isolated { empty_config } = &self.policy {
            cmd.env("GIT_CONFIG_GLOBAL", empty_config)
                .env("GIT_CONFIG_NOSYSTEM", "1");
        }
    }
}

fn failed(args: &[&str], out: &GitOutput) -> GitError {
    GitError::Failed {
        args: args
            .iter()
            .map(|a| redact_arg(a))
            .collect::<Vec<_>>()
            .join(" "),
        code: out.code,
        stderr: redact_text(out.stderr.trim()),
    }
}

fn base_command(exe: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
