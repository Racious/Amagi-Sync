//! Amagi Sync 加密層。只使用成熟 library：`age`（X25519）與 `ed25519-dalek`；不自行設計演算法。

mod keys;
mod manifest;
mod stream;

use thiserror::Error;

pub use keys::{validate_device_id, DevicePublic, DeviceSecret};
pub use manifest::{
    check_follows, check_successor, open, seal, ManifestPayload, ObjectEntry, ObjectKind,
    VerifiedManifest, MAX_MANIFEST_BYTES, SCHEMA_VERSION,
};
pub use stream::{
    decrypt_bytes, decrypt_stream, encrypt_bytes, encrypt_stream, sha256_hex, CipherStats,
    StreamDigest,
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
}
