//! 裝置金鑰：age X25519（解密）＋ Ed25519（簽 manifest）。
//!
//! 祕密金鑰的序列化只產生 [`Zeroizing`] 字串；落地保存（DPAPI）由上層負責（M1 步驟 6）。

use ed25519_dalek::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use age::secrecy::ExposeSecret;

use crate::CryptoError;

const SECRET_HEADER: &str = "AMAGI-DEVICE-SECRET-1";
const FINGERPRINT_DOMAIN: &str = "amagi-sync/device/v1";

/// 裝置的祕密金鑰組。
pub struct DeviceSecret {
    device_id: String,
    identity: age::x25519::Identity,
    signing: SigningKey,
}

/// 可公開交換的裝置資訊。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DevicePublic {
    pub device_id: String,
    /// `age1…`
    pub age_recipient: String,
    /// Ed25519 公鑰，64 位小寫十六進位
    pub verify_key: String,
}

impl DeviceSecret {
    /// 產生新的裝置金鑰；`device_id` 為隨機 UUID。
    pub fn generate() -> DeviceSecret {
        DeviceSecret {
            device_id: uuid::Uuid::new_v4().to_string(),
            identity: age::x25519::Identity::generate(),
            signing: SigningKey::generate(&mut rand::rngs::OsRng),
        }
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    pub fn identity(&self) -> &age::x25519::Identity {
        &self.identity
    }

    pub fn signing_key(&self) -> &SigningKey {
        &self.signing
    }

    pub fn public(&self) -> DevicePublic {
        DevicePublic {
            device_id: self.device_id.clone(),
            age_recipient: self.identity.to_public().to_string(),
            verify_key: hex::encode(self.signing.verifying_key().to_bytes()),
        }
    }

    /// 序列化祕密金鑰（供上層加密保存）。回傳值離開作用域時會清零。
    pub fn to_secret_string(&self) -> Zeroizing<String> {
        let sk = Zeroizing::new(hex::encode(self.signing.to_bytes()));
        Zeroizing::new(format!(
            "{SECRET_HEADER}\n{}\n{}\n{}\n",
            self.device_id,
            self.identity.to_string().expose_secret(),
            sk.as_str()
        ))
    }

    pub fn from_secret_string(s: &str) -> Result<DeviceSecret, CryptoError> {
        let bad = || CryptoError::BadKey("裝置祕密金鑰格式錯誤".into());
        let mut lines = s.lines();
        if lines.next() != Some(SECRET_HEADER) {
            return Err(bad());
        }
        let device_id = lines.next().ok_or_else(bad)?;
        let age_secret = lines.next().ok_or_else(bad)?;
        let sk_hex = Zeroizing::new(lines.next().ok_or_else(bad)?.to_string());
        if lines.any(|l| !l.is_empty()) {
            return Err(bad());
        }
        validate_device_id(device_id)?;
        let identity: age::x25519::Identity = age_secret.parse().map_err(|_| bad())?;
        let mut sk = Zeroizing::new([0u8; 32]);
        hex::decode_to_slice(sk_hex.as_str(), sk.as_mut()).map_err(|_| bad())?;
        Ok(DeviceSecret {
            device_id: device_id.to_string(),
            identity,
            signing: SigningKey::from_bytes(&sk),
        })
    }
}

impl DevicePublic {
    /// 驗證格式並解析出可用的公鑰。
    pub fn parse_keys(&self) -> Result<(age::x25519::Recipient, VerifyingKey), CryptoError> {
        validate_device_id(&self.device_id)?;
        let r: age::x25519::Recipient = self
            .age_recipient
            .parse()
            .map_err(|_| CryptoError::BadKey("age 公鑰格式錯誤".into()))?;
        let mut vk = [0u8; 32];
        hex::decode_to_slice(&self.verify_key, &mut vk)
            .map_err(|_| CryptoError::BadKey("簽章公鑰格式錯誤".into()))?;
        let vk = VerifyingKey::from_bytes(&vk)
            .map_err(|_| CryptoError::BadKey("簽章公鑰無效".into()))?;
        if vk.is_weak() {
            return Err(CryptoError::BadKey("簽章公鑰為弱金鑰".into()));
        }
        Ok((r, vk))
    }

    /// 配對時供人工核對的指紋：涵蓋 device_id 與兩把公鑰。
    /// 格式為 8 組、每組 4 位大寫十六進位（128 位元）。
    pub fn fingerprint(&self) -> String {
        let mut h = Sha256::new();
        for part in [
            FINGERPRINT_DOMAIN,
            &self.device_id,
            &self.age_recipient,
            &self.verify_key,
        ] {
            h.update(part.as_bytes());
            h.update(b"\n");
        }
        let hex = hex::encode_upper(&h.finalize()[..16]);
        hex.as_bytes()
            .chunks(4)
            .map(|c| std::str::from_utf8(c).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("-")
    }
}

/// device_id 必須是小寫 UUID 形式（36 字元）。
pub fn validate_device_id(id: &str) -> Result<(), CryptoError> {
    let ok = uuid::Uuid::parse_str(id)
        .map(|u| u.hyphenated().to_string() == id)
        .unwrap_or(false);
    if ok {
        Ok(())
    } else {
        Err(CryptoError::BadKey(format!("device_id 格式錯誤：{id:?}")))
    }
}
