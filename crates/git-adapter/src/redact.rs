//! log 與錯誤訊息的遮罩：URL 中的帳密、query／fragment、HTTP 授權標頭；以及遠端 URL 的格式驗證。
//!
//! 原則：寧可多遮。stdout 一律不進 log（只記長度），因為可能含原始碼或 bundle 內容。
//! 遮罩只是防禦縱深，**不是**輸入驗證；遠端 URL 須先經 [`validate_remote_url`]。

use thiserror::Error;

const MASK: &str = "***";
const MAX_LINES: usize = 20;
const MAX_CHARS: usize = 2000;
/// 單行上限（字元），避免單一超長行繞過總量上限。
const MAX_LINE_CHARS: usize = 500;

/// 遠端 URL 格式不符。錯誤內容刻意不含 URL 原值。
#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlError {
    #[error("遠端 URL 為空")]
    Empty,
    #[error("遠端 URL 不得以 '-' 開頭")]
    LeadingDash,
    #[error("遠端 URL 不得包含帳號、密碼或 token；請改用 Git Credential Manager 或 SSH")]
    Credentials,
    #[error("遠端 URL 不得包含 '?' 參數或 '#' 片段（可能夾帶 token）")]
    QueryOrFragment,
    #[error("遠端 URL 不得包含空白或控制字元")]
    BadChar,
}

/// 驗證要保存或傳給 Git 的遠端 URL：不得夾帶任何可能的祕密。
pub fn validate_remote_url(url: &str) -> Result<(), UrlError> {
    if url.is_empty() {
        return Err(UrlError::Empty);
    }
    if url.starts_with('-') {
        return Err(UrlError::LeadingDash);
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(UrlError::BadChar);
    }
    if url.contains('?') || url.contains('#') {
        return Err(UrlError::QueryOrFragment);
    }
    if let Some(pos) = url.find("://") {
        let tail = &url[pos + 3..];
        let authority = &tail[..tail.find('/').unwrap_or(tail.len())];
        if let Some(at) = authority.rfind('@') {
            // SSH 允許只有使用者名稱（如 `ssh://git@github.com/…`）；其餘一律不得帶 userinfo
            let is_ssh = url[..pos].eq_ignore_ascii_case("ssh");
            if !is_ssh || authority[..at].contains(':') {
                return Err(UrlError::Credentials);
            }
        }
    }
    Ok(())
}

/// 遮罩單一 argv 參數。
pub fn redact_arg(arg: &str) -> String {
    let lower = arg.to_ascii_lowercase();
    // 例如 `-c http.extraHeader=Authorization: Bearer xxx` 的值
    if lower.contains("extraheader") || lower.contains("authorization") {
        return match arg.split_once('=') {
            Some((k, _)) => format!("{k}={MASK}"),
            None => MASK.to_string(),
        };
    }
    redact_urls(arg)
}

/// 遮罩一段文字（stderr）並截斷：最多 20 行、約 2000 字元、每行 500 字元。
pub fn redact_text(text: &str) -> String {
    let mut out = String::new();
    for (i, line) in text.lines().enumerate() {
        if i >= MAX_LINES || out.len() >= MAX_CHARS {
            out.push_str("…(截斷)");
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        let lower = line.to_ascii_lowercase();
        let masked = if lower.contains("authorization:") {
            MASK.to_string()
        } else {
            redact_urls(line)
        };
        if masked.chars().count() > MAX_LINE_CHARS {
            out.extend(masked.chars().take(MAX_LINE_CHARS));
            out.push_str("…(截斷)");
        } else {
            out.push_str(&masked);
        }
    }
    out
}

/// 遮罩 URL：`scheme://user:pass@host` 的 userinfo，以及 `?query`、`#fragment` 的內容。
///
/// 以空白與引號切出 token 逐一處理：
/// - 含 `://` 的 token：遮 userinfo 與 query／fragment。
/// - 不含 `://` 但像遠端位址或路徑（含 `:`、`/`、`\`、`@`）的 token，例如 scp 形式
///   `git@host:repo.git?token=…` 或本機路徑：遮 `?`／`#` 之後的內容（審查 r2 的 R2-a）。
fn redact_urls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut tok_start = 0;
    for (i, c) in s.char_indices() {
        if c.is_whitespace() || c == '\'' || c == '"' {
            out.push_str(&redact_token(&s[tok_start..i]));
            out.push(c);
            tok_start = i + c.len_utf8();
        }
    }
    out.push_str(&redact_token(&s[tok_start..]));
    out
}

fn redact_token(tok: &str) -> String {
    let mut out = String::with_capacity(tok.len());
    let path = match tok.find("://") {
        Some(pos) => {
            let (head, tail) = tok.split_at(pos + 3);
            out.push_str(head);
            let auth_end = tail.find(['/', '?', '#']).unwrap_or(tail.len());
            let authority = &tail[..auth_end];
            match authority.rfind('@') {
                Some(at) => {
                    out.push_str(MASK);
                    out.push_str(&authority[at..]);
                }
                None => out.push_str(authority),
            }
            &tail[auth_end..]
        }
        None if tok.contains([':', '/', '\\', '@']) => tok,
        // 一般文字（例如 "what?"）不動
        None => return tok.to_string(),
    };
    match path.find(['?', '#']) {
        Some(q) => {
            out.push_str(&path[..=q]);
            out.push_str(MASK);
        }
        None => out.push_str(path),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_userinfo_in_url() {
        assert_eq!(
            redact_arg("https://user:ghp_secret@github.com/a/b.git"),
            "https://***@github.com/a/b.git"
        );
        assert_eq!(
            redact_arg("https://ghp_token@github.com/a/b.git"),
            "https://***@github.com/a/b.git"
        );
    }

    #[test]
    fn keeps_urls_without_userinfo() {
        assert_eq!(
            redact_arg("https://github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(redact_arg("refs/heads/main"), "refs/heads/main");
        // '@' 出現在路徑而非 authority，不應誤遮
        assert_eq!(
            redact_arg("https://host/x@y/z.git"),
            "https://host/x@y/z.git"
        );
    }

    #[test]
    fn masks_multiple_urls_in_text() {
        let t = "fatal: unable to access 'https://u:p@h1/x/': failed\nfrom https://a:b@h2/y";
        let r = redact_text(t);
        assert!(!r.contains("u:p"));
        assert!(!r.contains("a:b"));
        assert!(r.contains("https://***@h1/x/"));
        assert!(r.contains("https://***@h2/y"));
    }

    #[test]
    fn masks_auth_header_args_and_lines() {
        assert_eq!(
            redact_arg("http.extraHeader=Authorization: Bearer abc"),
            "http.extraHeader=***"
        );
        assert_eq!(redact_text("> Authorization: Basic xyz"), "***");
    }

    #[test]
    fn clips_long_text() {
        let long = "x\n".repeat(100);
        let r = redact_text(&long);
        assert!(r.ends_with("…(截斷)"));
        assert!(r.lines().count() <= MAX_LINES + 1);
    }

    #[test]
    fn masks_query_and_fragment() {
        assert_eq!(
            redact_arg("https://h/repo.git?access_token=SYNTH_TOKEN&x=1"),
            "https://h/repo.git?***"
        );
        assert_eq!(
            redact_arg("https://h/repo.git#SYNTH_FRAG"),
            "https://h/repo.git#***"
        );
        assert_eq!(
            redact_arg("https://u:p@h?token=SYNTH_TOKEN"),
            "https://***@h?***"
        );
        let t = "fatal: unable to access 'https://h/x.git?token=SYNTH_TOKEN': failed";
        let r = redact_text(t);
        assert!(!r.contains("SYNTH_TOKEN"), "{r}");
        assert!(r.contains("'https://h/x.git?***'"), "{r}");
    }

    #[test]
    fn masks_query_and_fragment_without_scheme() {
        let cases = [
            (
                "git@storage.invalid:repo.git?access_token=SYNTH_SCP_TOKEN",
                "git@storage.invalid:repo.git?***",
            ),
            (
                "git@storage.invalid:repo.git#SYNTH_SCP_FRAG",
                "git@storage.invalid:repo.git#***",
            ),
            (
                "D:\\vault\\repo.git?token=SYNTH_WIN",
                "D:\\vault\\repo.git?***",
            ),
            ("/srv/repo.git#SYNTH_POSIX", "/srv/repo.git#***"),
        ];
        for (input, want) in cases {
            assert_eq!(redact_arg(input), want);
            let line = format!("fatal: '{input}' does not appear to be a git repository");
            let r = redact_text(&line);
            assert!(!r.contains("SYNTH_"), "{r}");
            assert!(r.contains(want), "{r}");
        }
        // 一般文字不受影響
        assert_eq!(redact_text("what? issue #12 done"), "what? issue #12 done");
        assert_eq!(redact_arg("refs/heads/main"), "refs/heads/main");
    }

    #[test]
    fn caps_single_long_line() {
        let r = redact_text(&"y".repeat(5000));
        assert!(r.chars().count() <= MAX_LINE_CHARS + 10, "{}", r.len());
        assert!(r.ends_with("…(截斷)"));
    }

    #[test]
    fn remote_url_validation() {
        for ok in [
            "https://github.com/example/vault.git",
            "git@github.com:example/vault.git",
            "ssh://git@github.com/example/vault.git",
            "D:/tmp/remote.git",
        ] {
            assert_eq!(validate_remote_url(ok), Ok(()), "{ok}");
        }
        let cases = [
            ("", UrlError::Empty),
            ("--upload-pack=x", UrlError::LeadingDash),
            ("https://u:p@h/x.git", UrlError::Credentials),
            ("https://ghp_x@h/x.git", UrlError::Credentials),
            (
                "https://h/x.git?access_token=SYNTH",
                UrlError::QueryOrFragment,
            ),
            ("https://h/x.git#frag", UrlError::QueryOrFragment),
            ("https://h/x .git", UrlError::BadChar),
            ("https://h/x\n.git", UrlError::BadChar),
            ("ssh://git:pw@h/x.git", UrlError::Credentials),
            ("http://git@h/x.git", UrlError::Credentials),
        ];
        for (url, want) in cases {
            let got = validate_remote_url(url).unwrap_err();
            assert_eq!(got, want, "{url:?}");
            assert!(
                url.is_empty() || !got.to_string().contains(url),
                "錯誤訊息含原值"
            );
        }
    }
}
