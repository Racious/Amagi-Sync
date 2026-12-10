//! storage 內允許的路徑（allowlist，S05／S08）。
//!
//! 只有四種，內容一律為 age 密文：
//! - `projects/<uuid>/manifest.age`、`projects/<uuid>/objects/<32 hex>.age`（專案版本）
//! - `trust/<device uuid>.age`：該裝置簽署的信任清單（D21，各裝置只寫自己的那一個）
//! - `invites/<32 hex>.age`：以邀請碼加密的邀請包（D21）
//!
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

    /// 某裝置的信任清單檔（D21）。裝置 ID 與專案 ID 同為小寫 UUID。
    pub fn trust(device_id: &str) -> Result<StoragePath, StorageError> {
        StoragePath::parse(&format!("trust/{device_id}.age"))
    }

    /// 邀請包（D21）。識別碼為 32 位小寫十六進位。
    pub fn invite(invite_id: &str) -> Result<StoragePath, StorageError> {
        StoragePath::parse(&format!("invites/{invite_id}.age"))
    }

    pub fn parse(s: &str) -> Result<StoragePath, StorageError> {
        let parts: Vec<&str> = s.split('/').collect();
        let ok = match parts.as_slice() {
            ["projects", p, "manifest.age"] => is_project_id(p),
            ["projects", p, "objects", f] => {
                is_project_id(p) && f.strip_suffix(".age").map(is_object_id).unwrap_or(false)
            }
            ["trust", f] => f.strip_suffix(".age").map(is_project_id).unwrap_or(false),
            ["invites", f] => f.strip_suffix(".age").map(is_object_id).unwrap_or(false),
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

    /// 若為專案的 manifest 路徑，回傳專案 ID。
    pub fn manifest_project_id(&self) -> Option<&str> {
        self.0
            .strip_prefix("projects/")?
            .strip_suffix("/manifest.age")
    }

    /// 若為信任清單檔，回傳其裝置 ID。
    pub fn trust_device_id(&self) -> Option<&str> {
        self.0.strip_prefix("trust/")?.strip_suffix(".age")
    }

    /// 若為邀請包，回傳其識別碼。
    pub fn invite_id(&self) -> Option<&str> {
        self.0.strip_prefix("invites/")?.strip_suffix(".age")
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
        assert!(StoragePath::trust(P).is_ok());
        assert!(StoragePath::invite(&"a".repeat(32)).is_ok());
    }

    #[test]
    fn classifies_paths() {
        let o = "a".repeat(32);
        let m = StoragePath::manifest(P).unwrap();
        let obj = StoragePath::object(P, &o).unwrap();
        let t = StoragePath::trust(P).unwrap();
        let i = StoragePath::invite(&o).unwrap();
        assert_eq!(m.manifest_project_id(), Some(P));
        assert_eq!(t.trust_device_id(), Some(P));
        assert_eq!(i.invite_id(), Some(o.as_str()));
        for other in [&obj, &t, &i] {
            assert_eq!(other.manifest_project_id(), None);
        }
        for other in [&m, &obj, &i] {
            assert_eq!(other.trust_device_id(), None);
        }
        for other in [&m, &obj, &t] {
            assert_eq!(other.invite_id(), None);
        }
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
            // D21 的兩種新路徑：形狀稍有不符即拒絕
            "trust".into(),
            format!("trust/{P}"),
            format!("trust/{P}.json"),
            format!("trust/{}.age", P.to_uppercase()),
            format!("trust/{P}/x.age"),
            format!("trust/{o}.age"),
            format!("trust/../trust/{P}.age"),
            format!("projects/{P}/trust/{P}.age"),
            "invites".into(),
            format!("invites/{o}"),
            format!("invites/{o}.txt"),
            format!("invites/{}.age", "A".repeat(32)),
            format!("invites/{}.age", "a".repeat(31)),
            format!("invites/{P}.age"),
            format!("invites/{o}.age/x"),
            format!("invite/{o}.age"),
        ];
        for b in bad {
            assert!(StoragePath::parse(&b).is_err(), "應拒絕 {b:?}");
        }
    }
}
