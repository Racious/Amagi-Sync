//! Amagi Sync 加密層。只使用成熟 library：`age`（X25519）與 `ed25519-dalek`；不自行設計演算法。

mod invite;
mod keys;
mod manifest;
mod stream;
mod trust;

use thiserror::Error;

pub use invite::{
    open_invite, seal_invite, InviteCode, OpenedInvite, INVITE_VERSION, MAX_INVITE_BYTES,
};
pub use keys::{validate_device_id, DevicePublic, DeviceSecret};
pub use manifest::{
    check_follows, check_refs_follow, check_successor, is_display_name, open, seal,
    ManifestPayload, ObjectEntry, ObjectKind, VerifiedManifest, MAX_MANIFEST_BYTES, SCHEMA_VERSION,
};
pub use stream::{
    decrypt_bytes, decrypt_bytes_checked, decrypt_stream, encrypt_bytes, encrypt_stream,
    sha256_hex, CipherStats, StreamDigest,
};
pub use trust::{
    open_trust_bundle, seal_trust_bundle, ProjectAnchor, TrustBundlePayload, VerifiedTrustBundle,
    MAX_TRUST_BUNDLE_BYTES, TRUST_BUNDLE_VERSION,
};

/// 對外重新匯出，讓上層不必直接相依 age／ed25519-dalek 的版本。
pub use age::x25519::{Identity as AgeIdentity, Recipient as AgeRecipient};
pub use ed25519_dalek::{SigningKey, VerifyingKey};

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("沒有任何加密對象")]
    NoRecipients,
    #[error("加密失敗：{0}")]
    Encrypt(String),
    #[error("密文標頭無效：{0}")]
    Header(String),
    #[error("解密失敗：{0}")]
    Decrypt(String),
    #[error("明文超過上限 {limit} 位元組")]
    TooLarge { limit: u64 },
    #[error("金鑰格式錯誤：{0}")]
    BadKey(String),
    #[error("manifest 格式錯誤：{0}")]
    BadManifest(String),
    #[error("未受信任的簽章者：{0}")]
    UntrustedSigner(String),
    #[error("manifest 簽章驗證失敗")]
    BadSignature,
    #[error("manifest 鏈接斷裂：{0}")]
    BrokenChain(String),
    /// 密文的收件者不含本機金鑰（age 的 NoMatchingKeys）；只由 [`decrypt_bytes_checked`] 產生
    #[error("此資料未加密給本機金鑰")]
    NotARecipient,
    #[error("信任清單檔格式錯誤：{0}")]
    BadTrustBundle(String),
    #[error("邀請碼格式錯誤：請確認共 25 個字元且沒有打錯")]
    BadInviteCode,
    #[error("邀請包無效：{0}")]
    BadInvite(String),
    #[error("邀請已過期：請在已加入的電腦上重新邀請")]
    InviteExpired,
}
