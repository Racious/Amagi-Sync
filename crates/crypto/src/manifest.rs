//! manifest v1：格式、結構驗證、簽章封裝與前代鏈接檢查。
//!
//! - 簽章範圍：網域前綴 ＋ `payload_json` 的**原始位元組**（D02）；先驗簽，通過才解析。
//! - 物件清單：最近一份完整 checkpoint 起，之後的增量依序排列（D12）。
//! - 解析時拒絕未知欄位；任何格式異常一律視為不可信。
//! - ref 只接受 `refs/heads/*` 與 `refs/tags/*`（至少一個分支）；同一物件鏈內 tag 不得改值，
//!   跨代規則（已發布 ref 不得消失、tag 不得移動）見 [`check_refs_follow`]（D18）。

use std::collections::{BTreeMap, BTreeSet};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::keys::validate_device_id;
use crate::stream::sha256_hex;
use crate::CryptoError;

pub const SCHEMA_VERSION: u32 = 1;
const DOMAIN: &[u8] = b"amagi-sync/manifest/v1\n";
/// 解密後的 manifest 信封大小上限。
pub const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    /// 完整 bundle（checkpoint），無 prerequisites
    Full,
    /// 增量 bundle，prerequisites 須在已發布歷史內
    Incremental,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectEntry {
    /// 32 位小寫十六進位，隨機產生
    pub object_id: String,
    pub kind: ObjectKind,
    pub ciphertext_sha256: String,
    pub ciphertext_len: u64,
    pub plaintext_sha256: String,
    pub plaintext_len: u64,
    pub prerequisites: Vec<String>,
    /// 此 bundle 帶來的 `refs/heads/<branch>` → commit SHA、`refs/tags/<tag>` → tag 物件或 commit SHA
    pub refs: BTreeMap<String, String>,
    /// 此物件加密給哪些裝置（device_id）
    pub recipients: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestPayload {
    pub schema_version: u32,
    pub project_id: String,
    pub generation: u64,
    pub previous_manifest_digest: Option<String>,
    /// objects[0] 為最近一份 checkpoint（Full），其後為增量
    pub objects: Vec<ObjectEntry>,
    pub target_refs: BTreeMap<String, String>,
    pub device_id: String,
    pub operation_id: String,
    /// Unix 秒；僅供顯示，不參與新舊判斷
    pub created_at: u64,
    /// 專案顯示名稱（發布端的 repo 資料夾名；D21）。僅供其他裝置列出可取回專案時顯示，
    /// 不參與任何驗證或路徑決定。舊版發布的 manifest 沒有此欄位。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
}

/// 簽章信封。`payload_json` 以原始字串保存，驗簽不需重新序列化。
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedEnvelope {
    payload_json: String,
    signer_device_id: String,
    signature: String,
}

/// 已驗簽並通過結構驗證的 manifest。只能由 [`open`] 產生（欄位私有）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedManifest {
    payload: ManifestPayload,
    /// SHA-256(payload_json)，供下一代的 `previous_manifest_digest` 引用
    digest: String,
}

impl VerifiedManifest {
    pub fn payload(&self) -> &ManifestPayload {
        &self.payload
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }
}

pub(crate) fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn is_uuid(s: &str) -> bool {
    validate_device_id(s).is_ok()
}

/// `refs/heads/<branch>`，branch 需符合 git-adapter 的嚴格規則（此處重複同一組限制以免循環相依）。
fn is_branch_ref(r: &str) -> bool {
    r.strip_prefix("refs/heads/")
        .is_some_and(is_safe_short_name)
}

/// `refs/tags/<tag>`，短名規則與分支相同（D18）。
fn is_tag_ref(r: &str) -> bool {
    r.strip_prefix("refs/tags/").is_some_and(is_safe_short_name)
}

/// 只接受分支與 tag 兩個命名空間；`refs/notes`、`refs/remotes` 等一律拒絕。
fn is_allowed_ref(r: &str) -> bool {
    is_branch_ref(r) || is_tag_ref(r)
}

pub(crate) fn is_safe_short_name(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 200
        && b.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        && !b.starts_with(['-', '/'])
        && !b.ends_with(['/', '.'])
        && !b.contains("//")
        && !b.contains("..")
        && b != "HEAD"
        && !b.starts_with("refs/")
        && b.split('/')
            .all(|c| !c.starts_with('.') && !c.ends_with(".lock"))
}

/// 顯示名稱：非空、至多 200 個字元、不含控制字元。只供顯示，不得用於組路徑。
pub fn is_display_name(n: &str) -> bool {
    !n.is_empty() && n.chars().count() <= 200 && !n.chars().any(char::is_control)
}

fn bad(msg: impl Into<String>) -> CryptoError {
    CryptoError::BadManifest(msg.into())
}

impl ManifestPayload {
    /// 結構驗證：只看 manifest 本身，不需 Git 或遠端狀態。
    pub fn validate(&self) -> Result<(), CryptoError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(bad(format!(
                "不支援的 schema_version {}",
                self.schema_version
            )));
        }
        if !is_uuid(&self.project_id) {
            return Err(bad("project_id 格式錯誤"));
        }
        if !is_uuid(&self.device_id) || !is_uuid(&self.operation_id) {
            return Err(bad("device_id 或 operation_id 格式錯誤"));
        }
        if let Some(n) = &self.project_name {
            if !is_display_name(n) {
                return Err(bad("project_name 格式錯誤"));
            }
        }
        match (self.generation, &self.previous_manifest_digest) {
            (0, _) => return Err(bad("generation 不得為 0")),
            (1, None) => {}
            (1, Some(_)) => return Err(bad("第 1 代不應有前一代 digest")),
            (_, None) => return Err(bad("第 2 代以後必須有前一代 digest")),
            (_, Some(d)) if !is_hex(d, 64) => return Err(bad("前一代 digest 格式錯誤")),
            _ => {}
        }
        if self.target_refs.is_empty() {
            return Err(bad("target_refs 為空"));
        }
        for (r, sha) in &self.target_refs {
            if !is_allowed_ref(r) || !is_hex(sha, 40) {
                return Err(bad("target_refs 格式錯誤"));
            }
        }
        // allowlist 至少一個分支；tag 只能隨已發布分支存在（D18）
        if !self.target_refs.keys().any(|r| is_branch_ref(r)) {
            return Err(bad("target_refs 至少要有一個分支"));
        }
        let Some(first) = self.objects.first() else {
            return Err(bad("objects 為空"));
        };
        if first.kind != ObjectKind::Full {
            return Err(bad("第一個物件必須是完整 checkpoint"));
        }
        let mut seen = BTreeSet::new();
        // 依序累積每個 ref 目前指向的 commit，最後須等於 target_refs
        let mut tips: BTreeMap<&str, &str> = BTreeMap::new();
        for (i, o) in self.objects.iter().enumerate() {
            if !is_hex(&o.object_id, 32) || !seen.insert(o.object_id.as_str()) {
                return Err(bad("object_id 格式錯誤或重複"));
            }
            if !is_hex(&o.ciphertext_sha256, 64) || !is_hex(&o.plaintext_sha256, 64) {
                return Err(bad("物件 digest 格式錯誤"));
            }
            if o.ciphertext_len == 0 || o.plaintext_len == 0 {
                return Err(bad("物件長度為 0"));
            }
            match (i, o.kind) {
                (0, ObjectKind::Full) if o.prerequisites.is_empty() => {}
                (0, _) => return Err(bad("checkpoint 不得有 prerequisites")),
                (_, ObjectKind::Full) => return Err(bad("checkpoint 只能出現在第一個")),
                (_, ObjectKind::Incremental) if o.prerequisites.is_empty() => {
                    return Err(bad("增量物件缺少 prerequisites"))
                }
                _ => {}
            }
            if o.prerequisites.iter().any(|p| !is_hex(p, 40)) {
                return Err(bad("prerequisite 格式錯誤"));
            }
            if o.refs.is_empty() {
                return Err(bad("物件未帶任何 ref"));
            }
            for (r, sha) in &o.refs {
                if !is_allowed_ref(r) || !is_hex(sha, 40) {
                    return Err(bad("物件 refs 格式錯誤"));
                }
                // 同一物件鏈內 tag 不可改值（D18：tag 一經發布不可移動）
                if is_tag_ref(r) && tips.get(r.as_str()).is_some_and(|prev| *prev != sha) {
                    return Err(bad("同一物件鏈內 tag 改指向"));
                }
                tips.insert(r, sha);
            }
            if o.recipients.is_empty() || o.recipients.iter().any(|d| !is_uuid(d)) {
                return Err(bad("物件 recipients 格式錯誤"));
            }
        }
        let tips_owned: BTreeMap<String, String> = tips
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        if tips_owned != self.target_refs {
            return Err(bad("物件鏈的最終 refs 與 target_refs 不一致"));
        }
        Ok(())
    }
}

fn signed_bytes(payload_json: &str) -> Vec<u8> {
    let mut v = DOMAIN.to_vec();
    v.extend_from_slice(payload_json.as_bytes());
    v
}

/// 驗證通過後簽章，回傳 (信封明文, digest)。信封須再以 age 加密才能上傳。
pub fn seal(
    payload: &ManifestPayload,
    signer_device_id: &str,
    key: &SigningKey,
) -> Result<(Vec<u8>, String), CryptoError> {
    payload.validate()?;
    if payload.device_id != signer_device_id {
        return Err(bad("payload.device_id 與簽章者不符"));
    }
    let payload_json = serde_json::to_string(payload).map_err(|e| bad(e.to_string()))?;
    let sig = key.sign(&signed_bytes(&payload_json));
    let digest = sha256_hex(payload_json.as_bytes());
    let env = SignedEnvelope {
        payload_json,
        signer_device_id: signer_device_id.to_string(),
        signature: hex::encode(sig.to_bytes()),
    };
    let bytes = serde_json::to_vec(&env).map_err(|e| bad(e.to_string()))?;
    Ok((bytes, digest))
}

/// 先以 pin 住的公鑰驗簽，通過才解析 payload，最後做結構驗證。
pub fn open(
    envelope: &[u8],
    trusted_signers: &BTreeMap<String, VerifyingKey>,
) -> Result<VerifiedManifest, CryptoError> {
    if envelope.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(bad("manifest 過大"));
    }
    let env: SignedEnvelope =
        serde_json::from_slice(envelope).map_err(|_| bad("manifest 信封格式錯誤"))?;
    let vk = trusted_signers
        .get(&env.signer_device_id)
        .ok_or_else(|| CryptoError::UntrustedSigner(env.signer_device_id.clone()))?;
    let mut sig = [0u8; 64];
    hex::decode_to_slice(&env.signature, &mut sig).map_err(|_| CryptoError::BadSignature)?;
    vk.verify_strict(
        &signed_bytes(&env.payload_json),
        &Signature::from_bytes(&sig),
    )
    .map_err(|_| CryptoError::BadSignature)?;
    let payload: ManifestPayload = serde_json::from_str(&env.payload_json)
        .map_err(|e| bad(format!("payload 格式錯誤：{e}")))?;
    if payload.device_id != env.signer_device_id {
        return Err(bad("payload.device_id 與簽章者不符"));
    }
    payload.validate()?;
    let digest = sha256_hex(env.payload_json.as_bytes());
    Ok(VerifiedManifest { payload, digest })
}

/// 以已持久化的上一代（generation、digest）檢查 `next` 是否為其直接下一代（S04）。
pub fn check_follows(
    project_id: &str,
    prev_generation: u64,
    prev_digest: &str,
    next: &VerifiedManifest,
) -> Result<(), CryptoError> {
    if next.payload.project_id != project_id {
        return Err(CryptoError::BrokenChain("project_id 不同".into()));
    }
    if next.payload.generation != prev_generation + 1 {
        return Err(CryptoError::BrokenChain(format!(
            "generation 不連續：{} → {}",
            prev_generation, next.payload.generation
        )));
    }
    if next.payload.previous_manifest_digest.as_deref() != Some(prev_digest) {
        return Err(CryptoError::BrokenChain(format!(
            "第 {} 代的前代 digest 與第 {} 代不符",
            next.payload.generation, prev_generation
        )));
    }
    Ok(())
}

/// 跨代 ref 規則（D18 決定 3）：`prev` 已發布的每個 ref 都須仍在 `next`，tag 須同值。
/// checkpoint 會重置物件鏈，鏈內檢查涵蓋不到跨代，因此接收端須逐代呼叫。
pub fn check_refs_follow(
    prev: &ManifestPayload,
    next: &ManifestPayload,
) -> Result<(), CryptoError> {
    for (r, sha) in &prev.target_refs {
        match next.target_refs.get(r) {
            None => {
                return Err(CryptoError::BrokenChain(format!(
                    "第 {} 代移除了已發布的 {r}",
                    next.generation
                )))
            }
            Some(n) if is_tag_ref(r) && n != sha => {
                return Err(CryptoError::BrokenChain(format!(
                    "第 {} 代移動了已發布的 tag {r}",
                    next.generation
                )))
            }
            _ => {}
        }
    }
    Ok(())
}

/// 檢查 `next` 是否為 `prev` 的直接下一代（S04）：同專案、generation + 1、前代 digest 相符。
pub fn check_successor(
    prev: &VerifiedManifest,
    next: &VerifiedManifest,
) -> Result<(), CryptoError> {
    if next.payload.project_id != prev.payload.project_id {
        return Err(CryptoError::BrokenChain("project_id 不同".into()));
    }
    if next.payload.generation != prev.payload.generation + 1 {
        return Err(CryptoError::BrokenChain(format!(
            "generation 不連續：{} → {}",
            prev.payload.generation, next.payload.generation
        )));
    }
    if next.payload.previous_manifest_digest.as_deref() != Some(prev.digest.as_str()) {
        return Err(CryptoError::BrokenChain(format!(
            "第 {} 代的前代 digest 與第 {} 代不符",
            next.payload.generation, prev.payload.generation
        )));
    }
    Ok(())
}
