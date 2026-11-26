//! Git 版本解析與最低版本檢查（DECISIONS.md D14）。

use std::fmt;

/// Amagi Sync 支援的最低 Git 版本。
pub const MIN_GIT_VERSION: GitVersion = GitVersion {
    major: 2,
    minor: 45,
    patch: 0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl fmt::Display for GitVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl GitVersion {
    /// 解析 `git --version` 的輸出，例如 `git version 2.45.1.windows.1`。
    /// 只取前三段數字；平台後綴忽略。格式不符回傳 None。
    pub fn parse(output: &str) -> Option<GitVersion> {
        let rest = output.trim().strip_prefix("git version ")?;
        let token = rest.split_whitespace().next()?;
        let mut nums = token.split('.');
        let mut next = || -> Option<u32> {
            let part = nums.next()?;
            // 例如 "2.46.0-rc1"：只取開頭的數字
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                None
            } else {
                digits.parse().ok()
            }
        };
        let major = next()?;
        let minor = next()?;
        let patch = next().unwrap_or(0);
        Some(GitVersion {
            major,
            minor,
            patch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(major: u32, minor: u32, patch: u32) -> GitVersion {
        GitVersion {
            major,
            minor,
            patch,
        }
    }

    #[test]
    fn parses_windows_suffix() {
        assert_eq!(
            GitVersion::parse("git version 2.45.1.windows.1\n"),
            Some(v(2, 45, 1))
        );
    }

    #[test]
    fn parses_plain_and_rc() {
        assert_eq!(GitVersion::parse("git version 2.47.0"), Some(v(2, 47, 0)));
        assert_eq!(
            GitVersion::parse("git version 2.48.0-rc1"),
            Some(v(2, 48, 0))
        );
        assert_eq!(GitVersion::parse("git version 2.50"), Some(v(2, 50, 0)));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(GitVersion::parse(""), None);
        assert_eq!(GitVersion::parse("version 2.45.1"), None);
        assert_eq!(GitVersion::parse("git version x.y"), None);
    }

    #[test]
    fn ordering_against_minimum() {
        assert!(v(2, 45, 1) >= MIN_GIT_VERSION);
        assert!(v(2, 45, 0) >= MIN_GIT_VERSION);
        assert!(v(2, 44, 9) < MIN_GIT_VERSION);
        assert!(v(3, 0, 0) >= MIN_GIT_VERSION);
    }
}
