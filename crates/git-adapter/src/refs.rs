//! 分支名稱與 SHA 的嚴格驗證（S08）。
//!
//! 刻意比 `git check-ref-format` 更嚴：只接受常見安全字元，
//! 寧可拒絕少見但合法的名稱，也不讓異常字元進入 argv、路徑或 ref。

use thiserror::Error;

const MAX_BRANCH_LEN: usize = 200;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RefError {
    #[error("分支名稱為空")]
    Empty,
    #[error("分支名稱過長（上限 {MAX_BRANCH_LEN} 字元）")]
    TooLong,
    #[error("分支名稱含不支援的字元：{0:?}")]
    BadChar(char),
    #[error("分支名稱格式不安全：{0}")]
    BadShape(&'static str),
    #[error("不是 40 位小寫十六進位的 SHA-1")]
    BadSha,
}

/// 驗證「短分支名稱」（不含 `refs/heads/` 前綴），例如 `main`、`feature/login`。
pub fn validate_branch_name(name: &str) -> Result<(), RefError> {
    if name.is_empty() {
        return Err(RefError::Empty);
    }
    if name.len() > MAX_BRANCH_LEN {
        return Err(RefError::TooLong);
    }
    if let Some(c) = name
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/')))
    {
        return Err(RefError::BadChar(c));
    }
    if name.starts_with('-') {
        return Err(RefError::BadShape("不得以 '-' 開頭（會被當成選項）"));
    }
    if name.starts_with('/') || name.ends_with('/') || name.contains("//") {
        return Err(RefError::BadShape("'/' 位置不正確"));
    }
    if name.contains("..") {
        return Err(RefError::BadShape("不得含 '..'"));
    }
    if name.ends_with('.') {
        return Err(RefError::BadShape("不得以 '.' 結尾"));
    }
    if name == "HEAD" || name.starts_with("refs/") {
        return Err(RefError::BadShape("保留名稱"));
    }
    for comp in name.split('/') {
        if comp.starts_with('.') {
            return Err(RefError::BadShape("路徑段不得以 '.' 開頭"));
        }
        if comp.ends_with(".lock") {
            return Err(RefError::BadShape("路徑段不得以 '.lock' 結尾"));
        }
    }
    Ok(())
}

/// 40 位小寫十六進位（v1 只支援 SHA-1 repo）。
pub fn is_full_sha1(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn validate_sha1(s: &str) -> Result<(), RefError> {
    if is_full_sha1(s) {
        Ok(())
    } else {
        Err(RefError::BadSha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_common_names() {
        for n in ["main", "develop", "feature/login", "release-1.2", "a_b/c.d"] {
            assert_eq!(validate_branch_name(n), Ok(()), "{n}");
        }
    }

    #[test]
    fn rejects_unsafe_names() {
        let bad = [
            "",
            "-x",
            "--upload-pack=evil",
            "a..b",
            "../x",
            "a/../b",
            "/a",
            "a/",
            "a//b",
            ".hidden",
            "a/.b",
            "x.lock",
            "a/b.lock",
            "end.",
            "HEAD",
            "refs/heads/main",
            "a b",
            "a~1",
            "a^",
            "a:b",
            "a\\b",
            "a*",
            "a?",
            "a[",
            "中文",
            "a\u{0}b",
            "a\nb",
            "a@{1}",
        ];
        for n in bad {
            assert!(validate_branch_name(n).is_err(), "應拒絕 {n:?}");
        }
        assert_eq!(
            validate_branch_name(&"a".repeat(201)),
            Err(RefError::TooLong)
        );
    }

    #[test]
    fn sha1_shape() {
        assert!(is_full_sha1("ce013625030ba8dba906f756967f9e9ca394464a"));
        assert!(!is_full_sha1("CE013625030BA8DBA906F756967F9E9CA394464A"));
        assert!(!is_full_sha1("ce01362"));
        assert!(!is_full_sha1(
            "ce013625030ba8dba906f756967f9e9ca394464ace013625030ba8dba906f756"
        ));
        assert!(!is_full_sha1("ce013625030ba8dba906f756967f9e9ca394464g"));
    }
}
