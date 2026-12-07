//! 保管庫 Private 驗證（S09；M2 步驟 5 縮減版）。
//!
//! 規則（D17 核可的做法）：
//! 1. 保管庫 URL 為本機路徑 → [`StorageVisibility::Local`]，不適用、放行。
//! 2. GitHub URL → 未登入查 `https://api.github.com/repos/<owner>/<repo>`：
//!    - 200 且 `private == false` → [`StorageVisibility::Public`]，禁止發布；
//!    - 404 → 再以既有 Git 認證 `ls-remote`：成功 → [`StorageVisibility::Private`]，失敗 → `Unconfirmed`；
//!    - 其他（逾時、限流、5xx、轉址、格式異常）→ `Unconfirmed`，禁止發布。
//! 3. 其他遠端主機 → `Unconfirmed`，禁止發布（v1 只支援 GitHub Private repository）。
//!
//! 不做快取、不需 GitHub token；HTTP 請求不帶任何認證、cookie 或使用者資訊，只帶泛用 User-Agent。
//! 本模組只做 URL 判讀與 HTTP 探測；`ls-remote` 由 [`crate::Service`] 經既有 Git 執行層執行。

use std::time::Duration;

use amagi_git_adapter::validate_remote_url;

/// HTTP 探測的泛用 User-Agent（GitHub API 要求必帶；不含版本以外的任何資訊）。
pub const PROBE_USER_AGENT: &str = "amagi-sync";
/// HTTP 探測逾時。
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// 保管庫的可見性判定。只有 `Local` 與 `Private` 允許發布。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageVisibility {
    /// 本機路徑（例如測試用 bare repo），不適用
    Local,
    /// GitHub 未公開此 repository，且以本機 Git 認證可存取
    Private,
    /// 公開的 GitHub repository
    Public,
    /// 無法確認（原因已遮罩，可直接顯示）
    Unconfirmed(String),
}

impl StorageVisibility {
    /// 是否允許發布（Push／批次 Push／輪替）。
    pub fn allows_publish(&self) -> bool {
        matches!(self, StorageVisibility::Local | StorageVisibility::Private)
    }

    /// 不允許發布時的原因（允許時為 `None`）。
    pub fn block_reason(&self) -> Option<String> {
        match self {
            _ if self.allows_publish() => None,
            StorageVisibility::Public => Some(
                "保管庫是公開的 GitHub repository，任何人都能下載密文；請先在 GitHub 改為 Private"
                    .into(),
            ),
            StorageVisibility::Unconfirmed(r) => Some(r.clone()),
            StorageVisibility::Local | StorageVisibility::Private => None,
        }
    }
}

/// GitHub repository 識別（owner／repo 已通過字元限制，可安全組進 API 路徑）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRepo {
    pub owner: String,
    pub repo: String,
}

/// 保管庫 URL 的分類。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageLocation {
    /// 本機路徑
    Local,
    /// `github.com` 上的 repository
    GitHub(GitHubRepo),
    /// 其他主機、無法辨識或不合規的 URL（一律不放行）
    Other,
}

/// GitHub 帳號／組織名稱：1–39 個英數或 `-`，不得以 `-` 開頭或結尾。
fn valid_owner(s: &str) -> bool {
    (1..=39).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// GitHub repository 名稱：1–100 個英數、`.`、`_`、`-`，不得為 `.` 或 `..`。
fn valid_repo(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && s != "."
        && s != ".."
}

/// `<owner>/<repo>[.git]`，恰好兩段、不得有多餘路徑或結尾斜線。
fn parse_owner_repo(rest: &str) -> Option<GitHubRepo> {
    let (owner, repo) = rest.split_once('/')?;
    let repo = match repo.len().checked_sub(4) {
        Some(n) if repo.is_char_boundary(n) && repo[n..].eq_ignore_ascii_case(".git") => &repo[..n],
        _ => repo,
    };
    (valid_owner(owner) && valid_repo(repo)).then(|| GitHubRepo {
        owner: owner.to_string(),
        repo: repo.to_string(),
    })
}

/// 去掉不分大小寫的前綴。
fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

/// 是否為本機路徑：Windows 磁碟機絕對路徑（`C:/…`、`C:\…`；僅 Windows）、POSIX 絕對路徑（`/…`，
/// 不含 `//` 開頭的網路路徑）、`file:///…`。相對路徑、UNC（`\\server`、`//server`）一律不算。
fn is_local_path(url: &str) -> bool {
    if let Some(rest) = strip_prefix_ci(url, "file://") {
        return rest.starts_with('/') && !rest.starts_with("//");
    }
    let b = url.as_bytes();
    // Git 在 Windows 才把 `C:/…` 視為本機路徑；其他平台會當成 scp 形式的主機 `C`
    if cfg!(windows) && b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return b[2] == b'/' || b[2] == b'\\';
    }
    url.starts_with('/') && !url.starts_with("//")
}

/// 判讀保管庫 URL。帶帳密、參數、空白等不合規者、`<transport>::<address>` 形式一律為 [`StorageLocation::Other`]。
pub fn classify_storage_url(url: &str) -> StorageLocation {
    if validate_remote_url(url).is_err() || url.contains("::") {
        return StorageLocation::Other;
    }
    if is_local_path(url) {
        return StorageLocation::Local;
    }
    // scheme 與主機不分大小寫；ssh／scp 形式的使用者名稱必須恰為 `git`（GitHub 固定）
    let rest = strip_prefix_ci(url, "https://github.com/")
        .or_else(|| {
            strip_prefix_ci(url, "ssh://")
                .and_then(|r| r.strip_prefix("git@"))
                .and_then(|r| strip_prefix_ci(r, "github.com/"))
        })
        .or_else(|| {
            url.strip_prefix("git@")
                .and_then(|r| strip_prefix_ci(r, "github.com:"))
        });
    rest.and_then(parse_owner_repo)
        .map(StorageLocation::GitHub)
        .unwrap_or(StorageLocation::Other)
}

/// HTTP 探測結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeResult {
    /// 未登入可讀且 `private == false`
    Public,
    /// 未登入看不到（不存在或非公開）
    NotFound,
    /// 無法判定（逾時、限流、5xx、轉址、格式異常等）
    Indeterminate(String),
}

/// 查詢 GitHub repository 是否公開的探測。`Service` 可注入（測試以假探測取代，不連外網）。
pub trait VisibilityProbe: Send + Sync {
    fn probe(&self, repo: &GitHubRepo) -> ProbeResult;
}

/// 預設探測：未登入 GET `https://api.github.com/repos/<owner>/<repo>`。
/// 不帶任何認證、cookie 或使用者資訊；不跟隨轉址（已更名或移轉的 repository 視為無法確認）；
/// 不使用環境變數中的 proxy 設定。
#[derive(Debug, Clone)]
pub struct GitHubApiProbe {
    pub timeout: Duration,
}

impl Default for GitHubApiProbe {
    fn default() -> Self {
        GitHubApiProbe {
            timeout: PROBE_TIMEOUT,
        }
    }
}

impl VisibilityProbe for GitHubApiProbe {
    fn probe(&self, repo: &GitHubRepo) -> ProbeResult {
        let agent = ureq::AgentBuilder::new()
            .timeout(self.timeout)
            .user_agent(PROBE_USER_AGENT)
            .redirects(0)
            .https_only(true)
            .try_proxy_from_env(false)
            .build();
        let url = format!("https://api.github.com/repos/{}/{}", repo.owner, repo.repo);
        match agent
            .get(&url)
            .set("Accept", "application/vnd.github+json")
            .call()
        {
            Ok(resp) => {
                let status = resp.status();
                match resp.into_string() {
                    Ok(body) => interpret_response(status, &body),
                    Err(e) => ProbeResult::Indeterminate(format!("讀取 GitHub API 回應失敗：{e}")),
                }
            }
            Err(ureq::Error::Status(code, _)) => interpret_response(code, ""),
            Err(ureq::Error::Transport(t)) => {
                ProbeResult::Indeterminate(format!("無法連線 GitHub API（逾時或網路問題）：{t}"))
            }
        }
    }
}

/// 依 HTTP 狀態與內容判定（不連網，可單獨測試）。
pub fn interpret_response(status: u16, body: &str) -> ProbeResult {
    match status {
        200 => {
            let v: serde_json::Value = match serde_json::from_str(body) {
                Ok(v) => v,
                Err(_) => return ProbeResult::Indeterminate("GitHub API 回應格式異常".into()),
            };
            match v.get("private").and_then(serde_json::Value::as_bool) {
                Some(false) => ProbeResult::Public,
                Some(true) => {
                    ProbeResult::Indeterminate("未登入查詢卻回報為 private，結果異常".into())
                }
                None => ProbeResult::Indeterminate("GitHub API 回應缺少 private 欄位".into()),
            }
        }
        404 => ProbeResult::NotFound,
        301 | 302 | 307 | 308 => ProbeResult::Indeterminate(format!(
            "GitHub API 回應 HTTP {status}（repository 可能已更名或移轉，請更新保管庫 URL）"
        )),
        403 | 429 => ProbeResult::Indeterminate(format!(
            "GitHub API 回應 HTTP {status}（可能為未登入查詢的限流，請稍後再試）"
        )),
        s => ProbeResult::Indeterminate(format!("GitHub API 回應 HTTP {s}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gh(owner: &str, repo: &str) -> StorageLocation {
        StorageLocation::GitHub(GitHubRepo {
            owner: owner.into(),
            repo: repo.into(),
        })
    }

    #[test]
    fn s09_url_table() {
        let cases: Vec<(&str, StorageLocation)> = vec![
            // GitHub 三種形式，`.git` 可有可無
            ("https://github.com/amagi/vault.git", gh("amagi", "vault")),
            ("https://github.com/amagi/vault", gh("amagi", "vault")),
            ("git@github.com:amagi/vault.git", gh("amagi", "vault")),
            ("git@github.com:amagi/vault", gh("amagi", "vault")),
            ("ssh://git@github.com/amagi/vault.git", gh("amagi", "vault")),
            ("ssh://git@github.com/amagi/vault", gh("amagi", "vault")),
            // 主機與 scheme 不分大小寫；owner／repo 保留原樣
            ("HTTPS://GitHub.COM/Amagi/Vault.GIT", gh("Amagi", "Vault")),
            ("git@GITHUB.com:A-1/r_2.x", gh("A-1", "r_2.x")),
            ("SSH://git@github.com/o/.github", gh("o", ".github")),
            // 多餘路徑、結尾斜線、缺段、空段
            (
                "https://github.com/amagi/vault/tree/main",
                StorageLocation::Other,
            ),
            ("https://github.com/amagi/vault/", StorageLocation::Other),
            ("https://github.com/amagi", StorageLocation::Other),
            ("https://github.com//vault", StorageLocation::Other),
            ("https://github.com/amagi/.git", StorageLocation::Other),
            ("https://github.com/amagi/..", StorageLocation::Other),
            // owner／repo 字元限制
            ("https://github.com/-amagi/vault", StorageLocation::Other),
            ("https://github.com/amagi-/vault", StorageLocation::Other),
            ("https://github.com/am_agi/vault", StorageLocation::Other),
            ("https://github.com/amagi/va%2Fult", StorageLocation::Other),
            ("https://github.com/amagi/vault~1", StorageLocation::Other),
            ("https://github.com/amagi/vault?x=1", StorageLocation::Other),
            (
                "https://github.com/amagi/vault#frag",
                StorageLocation::Other,
            ),
            // 帶帳密或非 git 使用者
            (
                "https://user:pw@github.com/amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "https://token@github.com/amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "ssh://git:pw@github.com/amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "ssh://alice@github.com/amagi/vault.git",
                StorageLocation::Other,
            ),
            ("ssh://github.com/amagi/vault.git", StorageLocation::Other),
            ("alice@github.com:amagi/vault.git", StorageLocation::Other),
            ("GIT@github.com:amagi/vault.git", StorageLocation::Other),
            // 相似網域、子網域、埠號、非 https
            (
                "https://github.com.evil.example/amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "https://evilgithub.com/amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "https://www.github.com/amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "https://github.com.:443/amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "https://github.com:443/amagi/vault.git",
                StorageLocation::Other,
            ),
            ("http://github.com/amagi/vault.git", StorageLocation::Other),
            (
                "git@github.com.evil.example:amagi/vault.git",
                StorageLocation::Other,
            ),
            (
                "ssh://git@github.com.evil.example/amagi/vault.git",
                StorageLocation::Other,
            ),
            // 其他主機
            ("https://gitlab.com/amagi/vault.git", StorageLocation::Other),
            ("git@bitbucket.org:amagi/vault.git", StorageLocation::Other),
            (
                "https://git.example.invalid/amagi/vault.git",
                StorageLocation::Other,
            ),
            // 本機路徑；相對路徑、UNC、file://host、transport:: 不算
            ("/srv/vault.git", StorageLocation::Local),
            ("file:///srv/vault.git", StorageLocation::Local),
            ("FILE:///C:/vault.git", StorageLocation::Local),
            ("file://server/vault.git", StorageLocation::Other),
            ("file:////server/share/vault.git", StorageLocation::Other),
            ("//server/share/vault.git", StorageLocation::Other),
            (r"\\server\share\vault.git", StorageLocation::Other),
            ("vault.git", StorageLocation::Other),
            ("./vault.git", StorageLocation::Other),
            ("../vault.git", StorageLocation::Other),
            ("ext::sh -c x", StorageLocation::Other),
            ("/srv/x::y", StorageLocation::Other),
            ("", StorageLocation::Other),
            ("-u/x", StorageLocation::Other),
        ];
        for (url, want) in cases {
            assert_eq!(classify_storage_url(url), want, "{url:?}");
        }
    }

    #[test]
    fn s09_windows_drive_paths_are_local_only_on_windows() {
        let want = if cfg!(windows) {
            StorageLocation::Local
        } else {
            StorageLocation::Other
        };
        for url in ["C:/vault.git", r"D:\x\vault.git", "c:/Users/t/vault.git"] {
            assert_eq!(classify_storage_url(url), want, "{url:?}");
        }
        // 磁碟機代號後不是路徑分隔字元：scp 形式的單字母主機，不是本機路徑
        assert_eq!(classify_storage_url("C:vault.git"), StorageLocation::Other);
        assert_eq!(
            classify_storage_url("ab:/vault.git"),
            StorageLocation::Other
        );
    }

    #[test]
    fn s09_api_response_interpretation() {
        assert_eq!(
            interpret_response(200, r#"{"private": false, "full_name": "o/r"}"#),
            ProbeResult::Public
        );
        assert_eq!(interpret_response(404, ""), ProbeResult::NotFound);
        for (status, body) in [
            (200, r#"{"private": true}"#),
            (200, r#"{"full_name": "o/r"}"#),
            (200, "not json"),
            (200, r#"{"private": "false"}"#),
            (301, ""),
            (403, ""),
            (429, ""),
            (500, ""),
            (502, ""),
            (204, ""),
        ] {
            assert!(
                matches!(
                    interpret_response(status, body),
                    ProbeResult::Indeterminate(_)
                ),
                "{status} {body}"
            );
        }
    }

    #[test]
    fn s09_only_local_and_private_allow_publish() {
        assert!(StorageVisibility::Local.allows_publish());
        assert!(StorageVisibility::Private.allows_publish());
        assert!(!StorageVisibility::Public.allows_publish());
        assert!(!StorageVisibility::Unconfirmed("x".into()).allows_publish());
        assert_eq!(StorageVisibility::Private.block_reason(), None);
        assert!(StorageVisibility::Public.block_reason().is_some());
        assert_eq!(
            StorageVisibility::Unconfirmed("原因".into()).block_reason(),
            Some("原因".into())
        );
    }
}
