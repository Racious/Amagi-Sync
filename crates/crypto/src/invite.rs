//! 邀請碼與邀請包（D21）：既有裝置替新裝置產生金鑰，連同簽署過的信任清單以邀請碼加密，
//! 新裝置輸入邀請碼即可取得自己的金鑰與信任清單。
//!
//! - 邀請碼為 120 位元隨機祕密，以 Crockford base32 顯示成 24 個字元，另加 1 個檢查字元（共 5 組、每組 5 字）。
//!   檢查字元只用來及早發現輸入錯誤，不提供任何安全性。
//! - 邀請包以 age 的 scrypt（通行碼）模式加密；祕密本身已有足夠亂度，工作因子固定、不需調高。
//! - 保管庫內的檔名（invite id）由邀請碼經 SHA-256 導出：持有邀請碼即可定位檔案，
//!   檔名本身不洩漏邀請碼（須對 120 位元祕密做原像攻擊）。
//! - 到期時間寫在加密內容中，由 [`open_invite`] 以呼叫端提供的現在時間檢查。
//! - 內含的信任清單**不在此驗簽**：呼叫端須以 [`crate::open_trust_bundle`] 驗證後才可使用。

use std::io::{Read, Write};

use age::secrecy::SecretString;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::keys::DeviceSecret;
use crate::CryptoError;

pub const INVITE_VERSION: u32 = 1;
/// 邀請包（密文）大小上限。
pub const MAX_INVITE_BYTES: u64 = 2 * 1024 * 1024;
/// 邀請碼的隨機祕密長度（位元組）；120 位元。
const SECRET_LEN: usize = 15;
/// 顯示用字元數：24 個資料字元 ＋ 1 個檢查字元。
const CODE_CHARS: usize = 25;
/// scrypt 工作因子（N = 2^15）。祕密為 120 位元隨機值，不靠工作因子抵抗猜測。
const SCRYPT_LOG_N: u8 = 15;
/// 解密時可接受的工作因子上限：避免被竄改的檔案以極大工作因子耗盡資源。
const SCRYPT_MAX_LOG_N: u8 = 18;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const ID_DOMAIN: &[u8] = b"amagi-sync/invite-id/v1\n";
const CHECK_DOMAIN: &[u8] = b"amagi-sync/invite-check/v1\n";
const PASS_DOMAIN: &str = "amagi-sync/invite/v1:";

fn bad(msg: impl Into<String>) -> CryptoError {
    CryptoError::BadInvite(msg.into())
}

/// 邀請碼。祕密在離開作用域時清零；不實作 `Debug`／`Display`，避免誤寫入日誌。
pub struct InviteCode {
    secret: Zeroizing<[u8; SECRET_LEN]>,
}

fn check_char(secret: &[u8; SECRET_LEN]) -> u8 {
    let mut h = Sha256::new();
    h.update(CHECK_DOMAIN);
    h.update(secret);
    ALPHABET[(h.finalize()[0] >> 3) as usize]
}

/// 120 位元 → 24 個 base32 字元（每 5 位元一字，高位在前）。
fn encode(secret: &[u8; SECRET_LEN]) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(CODE_CHARS));
    let mut acc: u32 = 0;
    let mut bits = 0;
    for b in secret {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize]);
        }
        acc &= (1 << bits) - 1;
    }
    out
}

/// 單一字元的值：不分大小寫；易混字元 `O`→0、`I`／`L`→1；不在字母表內回 `None`。
fn value_of(c: char) -> Option<u32> {
    let c = match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        other => other,
    };
    ALPHABET
        .iter()
        .position(|a| *a as char == c)
        .map(|p| p as u32)
}

impl InviteCode {
    pub fn generate() -> InviteCode {
        let mut secret = Zeroizing::new([0u8; SECRET_LEN]);
        rand::rngs::OsRng.fill_bytes(secret.as_mut());
        InviteCode { secret }
    }

    /// 解析使用者輸入：忽略空白與連字號、不分大小寫、校正易混字元；長度、字元或檢查字元不符即拒絕。
    pub fn parse(input: &str) -> Result<InviteCode, CryptoError> {
        let mut vals = Zeroizing::new(Vec::with_capacity(CODE_CHARS));
        for c in input.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            vals.push(value_of(c).ok_or(CryptoError::BadInviteCode)?);
        }
        if vals.len() != CODE_CHARS {
            return Err(CryptoError::BadInviteCode);
        }
        let mut secret = Zeroizing::new([0u8; SECRET_LEN]);
        let mut acc: u32 = 0;
        let mut bits = 0;
        let mut i = 0;
        for v in &vals[..CODE_CHARS - 1] {
            acc = (acc << 5) | v;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                secret[i] = ((acc >> bits) & 0xff) as u8;
                i += 1;
                acc &= (1 << bits) - 1;
            }
        }
        if ALPHABET[vals[CODE_CHARS - 1] as usize] != check_char(&secret) {
            return Err(CryptoError::BadInviteCode);
        }
        Ok(InviteCode { secret })
    }

    /// 顯示用字串：`XXXXX-XXXXX-XXXXX-XXXXX-XXXXX`。回傳值離開作用域時清零。
    pub fn display(&self) -> Zeroizing<String> {
        let mut chars = encode(&self.secret);
        chars.push(check_char(&self.secret));
        let mut s = Zeroizing::new(String::with_capacity(CODE_CHARS + 4));
        for (i, c) in chars.iter().enumerate() {
            if i > 0 && i % 5 == 0 {
                s.push('-');
            }
            s.push(*c as char);
        }
        s
    }

    /// 保管庫內的邀請檔識別碼：32 位小寫十六進位，由邀請碼導出，不可逆推。
    pub fn invite_id(&self) -> String {
        let mut h = Sha256::new();
        h.update(ID_DOMAIN);
        h.update(&self.secret[..]);
        hex::encode(&h.finalize()[..16])
    }

    fn passphrase(&self) -> SecretString {
        let chars = encode(&self.secret);
        let mut s = String::with_capacity(PASS_DOMAIN.len() + chars.len());
        s.push_str(PASS_DOMAIN);
        s.extend(chars.iter().map(|c| *c as char));
        SecretString::from(s)
    }
}

/// 加密前的邀請包內容。含新裝置的祕密金鑰：只在記憶體中短暫存在。
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InviteWire {
    format_version: u32,
    /// [`DeviceSecret::to_secret_string`] 的內容
    device_secret: String,
    /// 簽署過的信任清單（[`crate::seal_trust_bundle`] 的輸出，UTF-8 JSON）
    trust_bundle: String,
    /// Unix 秒
    created_at: u64,
    /// Unix 秒；超過即不得使用
    expires_at: u64,
}

/// 解開後的邀請包。`trust_bundle` 尚未驗簽。
pub struct OpenedInvite {
    pub device: DeviceSecret,
    pub trust_bundle: Vec<u8>,
    pub created_at: u64,
    pub expires_at: u64,
}

/// 以邀請碼加密邀請包。`trust_bundle` 須為 UTF-8（信任清單檔本身即 JSON）。
pub fn seal_invite(
    code: &InviteCode,
    device: &DeviceSecret,
    trust_bundle: &[u8],
    created_at: u64,
    expires_at: u64,
) -> Result<Vec<u8>, CryptoError> {
    if expires_at <= created_at {
        return Err(bad("到期時間須晚於建立時間"));
    }
    let bundle = std::str::from_utf8(trust_bundle).map_err(|_| bad("信任清單不是 UTF-8"))?;
    let secret = device.to_secret_string();
    let mut wire = InviteWire {
        format_version: INVITE_VERSION,
        device_secret: secret.as_str().to_string(),
        trust_bundle: bundle.to_string(),
        created_at,
        expires_at,
    };
    let plain = serde_json::to_vec(&wire).map(Zeroizing::new);
    zeroize::Zeroize::zeroize(&mut wire.device_secret);
    let plain = plain.map_err(|e| bad(e.to_string()))?;

    let mut recipient = age::scrypt::Recipient::new(code.passphrase());
    recipient.set_work_factor(SCRYPT_LOG_N);
    let enc = age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
        .map_err(|e| CryptoError::Encrypt(format!("{e:?}")))?;
    let mut out = Vec::new();
    let mut w = enc
        .wrap_output(&mut out)
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    w.write_all(&plain)
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    w.finish()
        .map_err(|e| CryptoError::Encrypt(e.to_string()))?;
    if out.len() as u64 > MAX_INVITE_BYTES {
        return Err(bad("邀請包過大"));
    }
    Ok(out)
}

/// 以邀請碼解開邀請包並檢查格式與到期（`now` 為 Unix 秒）。失敗時不回傳任何內容。
pub fn open_invite(
    code: &InviteCode,
    cipher: &[u8],
    now: u64,
) -> Result<OpenedInvite, CryptoError> {
    if cipher.len() as u64 > MAX_INVITE_BYTES {
        return Err(bad("邀請包過大"));
    }
    let dec = age::Decryptor::new(cipher).map_err(|_| bad("不是有效的邀請包"))?;
    if !dec.is_scrypt() {
        return Err(bad("不是以邀請碼加密的邀請包"));
    }
    let mut identity = age::scrypt::Identity::new(code.passphrase());
    identity.set_max_work_factor(SCRYPT_MAX_LOG_N);
    let reader = dec
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|_| bad("邀請碼無法解開此邀請包"))?;
    let mut plain = Zeroizing::new(Vec::new());
    reader
        .take(MAX_INVITE_BYTES + 1)
        .read_to_end(&mut plain)
        .map_err(|_| bad("邀請包內容損毀"))?;
    if plain.len() as u64 > MAX_INVITE_BYTES {
        return Err(bad("邀請包過大"));
    }
    let mut wire: InviteWire = serde_json::from_slice(&plain).map_err(|_| bad("邀請包格式錯誤"))?;
    let secret = Zeroizing::new(std::mem::take(&mut wire.device_secret));
    if wire.format_version != INVITE_VERSION {
        return Err(bad(format!("不支援的格式版本 {}", wire.format_version)));
    }
    if wire.expires_at <= wire.created_at {
        return Err(bad("到期時間格式錯誤"));
    }
    if now > wire.expires_at {
        return Err(CryptoError::InviteExpired);
    }
    let device = DeviceSecret::from_secret_string(&secret)?;
    Ok(OpenedInvite {
        device,
        trust_bundle: wire.trust_bundle.into_bytes(),
        created_at: wire.created_at,
        expires_at: wire.expires_at,
    })
}
