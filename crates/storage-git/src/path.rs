//! storage 內允許的路徑（allowlist，S05／S08）。
//!
//! 只有兩種：`projects/<uuid>/manifest.age`、`projects/<uuid>/objects/<32 hex>.age`。
//! 其餘任何路徑（含說明檔）一律拒絕；未來要加公開說明檔需另行定義並更新此處。

use std::fmt;

use crate::StorageError;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoragePath(String);

fn is_lower_hex(s: &str) -> bool {
    s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// 小寫 UUID：8-4-4-4-12。
pub fn is_project_id(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && is_lower_hex(p))
}

pub fn is_object_id(s: &str) -> bool {
    s.len() == 32 && is_lower_hex(s)
}

impl StoragePath {
    pub fn manifest(project_id: &str) -> Result<StoragePath, StorageError> {
        StoragePath::parse(&format!("projects/{project_id}/manifest.age"))
    }

    pub fn object(project_id: &str, object_id: &str) -> Result<StoragePath, StorageError> {
        StoragePath::parse(&format!("projects/{project_id}/objects/{object_id}.age"))
    }

    pub fn parse(s: &str) -> Result<StoragePath, StorageError> {
        let parts: Vec<&str> = s.split('/').collect();
        let ok = match parts.as_slice() {
            ["projects", p, "manifest.age"] => is_project_id(p),
            ["projects", p, "objects", f] => {
                is_project_id(p) && f.strip_suffix(".age").map(is_object_id).unwrap_or(false)
            }
            _ => false,
        };
        if ok {
            Ok(StoragePath(s.to_string()))
        } else {
            Err(StorageError::BadPath(s.to_string()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for StoragePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "0123abcd-0000-4000-8000-00000000abcd";

    #[test]
    fn accepts_allowlisted_paths() {
        assert!(StoragePath::manifest(P).is_ok());
        assert!(StoragePath::object(P, &"a".repeat(32)).is_ok());
    }

    #[test]
    fn rejects_everything_else() {
        let o = "a".repeat(32);
        let bad = [
            String::new(),
            "README.md".into(),
            format!("projects/{P}"),
            format!("projects/{P}/manifest.json"),
            format!("projects/{P}/../{P}/manifest.age"),
            "projects/../manifest.age".into(),
            format!("projects/{P}/objects/{o}.age/x"),
            format!("projects/{P}/objects/../manifest.age"),
            format!("projects/{P}/objects/{}.age", "A".repeat(32)),
            format!("projects/{P}/objects/{}.age", "a".repeat(31)),
            format!("/projects/{P}/manifest.age"),
            format!("projects//{P}/manifest.age"),
            format!("projects\\{P}\\manifest.age"),
            format!("projects/{}/manifest.age", P.to_uppercase()),
            "projects/0123abcd-0000-4000-8000-00000000abc/manifest.age".into(),
            format!("projects/{P}/manifest.age "),
            format!(".git/projects/{P}/manifest.age"),
        ];
        for b in bad {
            assert!(StoragePath::parse(&b).is_err(), "應拒絕 {b:?}");
        }
    }
}
