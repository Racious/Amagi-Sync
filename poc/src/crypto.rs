//! 加密與 manifest 簽章。僅使用成熟 library：`age`（X25519 recipients）與 `ed25519-dalek`。
//! 不自行設計任何密碼演算法。

use std::collections::BTreeMap;
use std::io::{Read, Write};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::gitx::Res;

pub fn sha256_hex(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

pub fn age_encrypt(plain: &[u8], recipients: &[age::x25519::Recipient]) -> Res<Vec<u8>> {
    let enc = age::Encryptor::with_recipients(recipients.iter().map(|r| r as &dyn age::Recipient))
        .map_err(|e| format!("age encrypt: {e:?}"))?;
    let mut out = vec![];
    let mut w = enc.wrap_output(&mut out).map_err(|e| e.to_string())?;
    w.write_all(plain).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// 解密失敗一律回傳 Err，不回傳任何部分明文。
pub fn age_decrypt(cipher: &[u8], id: &age::x25519::Identity) -> Res<Vec<u8>> {
    let dec = age::Decryptor::new(cipher).map_err(|e| format!("age header: {e:?}"))?;
    let mut r = dec
        .decrypt(std::iter::once(id as &dyn age::Identity))
        .map_err(|e| format!("age decrypt: {e:?}"))?;
    let mut out = vec![];
    r.read_to_end(&mut out)
        .map_err(|e| format!("age payload: {e}"))?;
    Ok(out)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ObjectEntry {
    pub object_id: String,
    /// "full" 或 "incremental"
    pub kind: String,
    pub ciphertext_sha256: String,
    pub plaintext_sha256: String,
    pub plaintext_len: u64,
    /// bundle 前置 commit（增量為 BASE；完整為空）
    pub prerequisites: Vec<String>,
    /// 此 bundle 帶來的 ref → commit SHA
    pub refs: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ManifestPayload {
    pub schema_version: u32,
    pub project_id: String,
    pub generation: u64,
    pub previous_manifest_digest: Option<String>,
    pub objects: Vec<ObjectEntry>,
    pub target_refs: BTreeMap<String, String>,
    pub device_id: String,
    pub operation_id: String,
    pub created_at: String,
}

/// 簽章信封：簽的是 `payload_json` 的原始位元組（避免重新序列化的 canonical 歧義）。
#[derive(Serialize, Deserialize)]
pub struct SignedManifest {
    pub payload_json: String,
    pub signer_device_id: String,
    pub signature_hex: String,
}

const DOMAIN: &[u8] = b"amagi-sync/manifest/v1\n";

fn signed_bytes(payload_json: &str) -> Vec<u8> {
    let mut v = DOMAIN.to_vec();
    v.extend_from_slice(payload_json.as_bytes());
    v
}

/// 回傳 (信封明文位元組, manifest digest)。digest = SHA-256(payload_json)。
pub fn seal(
    payload: &ManifestPayload,
    key: &SigningKey,
    device_id: &str,
) -> Res<(Vec<u8>, String)> {
    let payload_json = serde_json::to_string(payload).map_err(|e| e.to_string())?;
    let sig = key.sign(&signed_bytes(&payload_json));
    let digest = sha256_hex(payload_json.as_bytes());
    let env = SignedManifest {
        payload_json,
        signer_device_id: device_id.to_string(),
        signature_hex: hex::encode(sig.to_bytes()),
    };
    Ok((serde_json::to_vec(&env).map_err(|e| e.to_string())?, digest))
}

/// 先驗簽（pin 住的可信公鑰），通過後才解析 payload。
pub fn open(
    plain: &[u8],
    signers: &BTreeMap<String, VerifyingKey>,
) -> Res<(ManifestPayload, String)> {
    let env: SignedManifest =
        serde_json::from_slice(plain).map_err(|e| format!("manifest envelope 格式錯誤: {e}"))?;
    let vk = signers
        .get(&env.signer_device_id)
        .ok_or_else(|| format!("untrusted signer: {}", env.signer_device_id))?;
    let sig_bytes = hex::decode(&env.signature_hex).map_err(|_| "signature 非 hex".to_string())?;
    let sig = Signature::from_slice(&sig_bytes).map_err(|_| "signature 長度錯誤".to_string())?;
    vk.verify_strict(&signed_bytes(&env.payload_json), &sig)
        .map_err(|_| "manifest signature verification failed".to_string())?;
    let payload: ManifestPayload = serde_json::from_str(&env.payload_json)
        .map_err(|e| format!("manifest payload 格式錯誤: {e}"))?;
    if payload.device_id != env.signer_device_id {
        return Err("manifest device_id 與簽章者不符".into());
    }
    let digest = sha256_hex(env.payload_json.as_bytes());
    Ok((payload, digest))
}
