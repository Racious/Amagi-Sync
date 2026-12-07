//! 信任清單檔（TrustBundle，D20）：可信裝置以自身 Ed25519 金鑰簽署的完整可信清單與各專案信任錨點。
//!
//! - 沿用 manifest 的做法（D02）：簽章範圍為網域前綴 ＋ `payload_json` 的**原始位元組**；
//!   信封另帶簽署者公開資訊，先以該公鑰驗簽，通過才解析 payload。
//! - 驗簽只證明「此檔由該公鑰簽署」；簽署者是否可信（指紋核對或本機可信清單）由呼叫端判定。
//! - 內容只有公開資訊（裝置公鑰、URL、generation、digest、storage head、allowlist），**不含任何祕密**。
//! - 解析時拒絕未知欄位；任何格式異常一律拒絕整份。

use std::collections::BTreeSet;

use ed25519_dalek::{Signature, Signer, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::keys::{DevicePublic, DeviceSecret};
use crate::manifest::{is_hex, is_safe_short_name, is_uuid};
use crate::stream::sha256_hex;
use crate::CryptoError;

pub const TRUST_BUNDLE_VERSION: u32 = 1;
const TRUST_DOMAIN: &[u8] = b"amagi-sync/trust-bundle/v1\n";
/// 信任清單檔大小上限。
pub const MAX_TRUST_BUNDLE_BYTES: u64 = 1024 * 1024;

/// 單一專案的信任錨點（取自簽署裝置的 journal 信任點）與 allowlist。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectAnchor {
    pub project_id: String,
    pub branches: Vec<String>,
    pub tags: Vec<String>,
    pub generation: u64,
    pub manifest_digest: String,
    pub storage_head: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustBundlePayload {
    pub format_version: u32,
    /// 簽署裝置（須在 `devices` 之列）
    pub signer: DevicePublic,
    /// Unix 秒；僅供顯示
    pub created_at: u64,
    pub devices: Vec<DevicePublic>,
    pub recovery: Vec<DevicePublic>,
    pub revoked: Vec<DevicePublic>,
    /// 保管庫 URL（簽署裝置尚未設定時為 None）
    pub storage_url: Option<String>,
    pub projects: Vec<ProjectAnchor>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TrustEnvelope {
    payload_json: String,
    signer: DevicePublic,
    signature: String,
}

/// 已驗簽並通過結構驗證的信任清單。只能由 [`open_trust_bundle`] 產生。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedTrustBundle {
    payload: TrustBundlePayload,
    /// SHA-256(payload_json)
    digest: String,
}

impl VerifiedTrustBundle {
    pub fn payload(&self) -> &TrustBundlePayload {
        &self.payload
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }
}

fn bad(msg: impl Into<String>) -> CryptoError {
    CryptoError::BadTrustBundle(msg.into())
}

fn signed_bytes(payload_json: &str) -> Vec<u8> {
    let mut v = TRUST_DOMAIN.to_vec();
    v.extend_from_slice(payload_json.as_bytes());
    v
}

impl TrustBundlePayload {
    /// 結構驗證：版本、全部公鑰可解析、device_id 不重複（跨三個清單）、簽署者在 `devices` 且公鑰相同、
    /// 錨點格式與 allowlist 名稱規則。
    pub fn validate(&self) -> Result<(), CryptoError> {
        if self.format_version != TRUST_BUNDLE_VERSION {
            return Err(bad(format!("不支援的格式版本 {}", self.format_version)));
        }
        if self.devices.is_empty() {
            return Err(bad("devices 為空"));
        }
        let mut ids = BTreeSet::new();
        for d in self
            .devices
            .iter()
            .chain(self.recovery.iter())
            .chain(self.revoked.iter())
        {
            d.parse_keys()?;
            if !ids.insert(d.device_id.as_str()) {
                return Err(bad(format!("device_id 重複：{}", d.device_id)));
            }
        }
        self.signer.parse_keys()?;
        if !self.devices.contains(&self.signer) {
            return Err(bad("簽署裝置不在清單的 devices 中"));
        }
        let mut pids = BTreeSet::new();
        for p in &self.projects {
            if !is_uuid(&p.project_id) || !pids.insert(p.project_id.as_str()) {
                return Err(bad("project_id 格式錯誤或重複"));
            }
            if p.generation == 0 || !is_hex(&p.manifest_digest, 64) || !is_hex(&p.storage_head, 40)
            {
                return Err(bad("錨點的 generation、digest 或 storage head 格式錯誤"));
            }
            if p.branches.is_empty() {
                return Err(bad("錨點的 allowlist 至少要有一個分支"));
            }
            if p.branches
                .iter()
                .chain(p.tags.iter())
                .any(|n| !is_safe_short_name(n))
            {
                return Err(bad("錨點的 allowlist 名稱不合法"));
            }
        }
        if let Some(u) = &self.storage_url {
            if u.is_empty() || u.len() > 2048 {
                return Err(bad("保管庫 URL 格式錯誤"));
            }
        }
        Ok(())
    }
}

/// 以 `signer` 簽署信任清單，回傳檔案位元組（JSON 信封）。payload 的 `signer` 須為 `signer` 的公開資訊。
pub fn seal_trust_bundle(
    payload: &TrustBundlePayload,
    signer: &DeviceSecret,
) -> Result<Vec<u8>, CryptoError> {
    payload.validate()?;
    let me = signer.public();
    if payload.signer != me {
        return Err(bad("payload.signer 與簽署金鑰不符"));
    }
    let payload_json = serde_json::to_string(payload).map_err(|e| bad(e.to_string()))?;
    let sig = signer.signing_key().sign(&signed_bytes(&payload_json));
    let env = TrustEnvelope {
        payload_json,
        signer: me,
        signature: hex::encode(sig.to_bytes()),
    };
    serde_json::to_vec_pretty(&env).map_err(|e| bad(e.to_string()))
}

/// 以信封內的簽署者公鑰驗簽，通過才解析 payload，再要求 payload 的簽署者與信封相同並做結構驗證。
/// **不判定簽署者是否可信**：呼叫端須另以指紋或本機可信清單確認。
pub fn open_trust_bundle(bytes: &[u8]) -> Result<VerifiedTrustBundle, CryptoError> {
    if bytes.len() as u64 > MAX_TRUST_BUNDLE_BYTES {
        return Err(bad("檔案過大"));
    }
    let env: TrustEnvelope = serde_json::from_slice(bytes).map_err(|_| bad("信封格式錯誤"))?;
    let (_, vk): (_, VerifyingKey) = env.signer.parse_keys()?;
    let mut sig = [0u8; 64];
    hex::decode_to_slice(&env.signature, &mut sig).map_err(|_| CryptoError::BadSignature)?;
    vk.verify_strict(
        &signed_bytes(&env.payload_json),
        &Signature::from_bytes(&sig),
    )
    .map_err(|_| CryptoError::BadSignature)?;
    let payload: TrustBundlePayload = serde_json::from_str(&env.payload_json)
        .map_err(|e| bad(format!("payload 格式錯誤：{e}")))?;
    if payload.signer != env.signer {
        return Err(bad("payload 的簽署者與信封不符"));
    }
    payload.validate()?;
    let digest = sha256_hex(env.payload_json.as_bytes());
    Ok(VerifiedTrustBundle { payload, digest })
}
