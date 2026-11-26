//! 裝置金鑰與可信裝置清單的本機保存、配對、撤銷與離線復原金鑰（S01、S03、S06）。
//!
//! - 兩個檔案都以 DPAPI（使用者範圍）加密：`device.dpapi`（本機祕密金鑰）、`trust.dpapi`（可信清單）。
//!   可信清單雖然只含公鑰，仍須加密保存：若可被任意改寫，攻擊者可把自己加入收件者，取得之後的同步內容。
//! - 寫入採「暫存檔 → rename」，避免寫到一半留下損毀檔。
//! - 資料目錄應位於 `%LOCALAPPDATA%` 之下（預設只有本人可讀寫）；本 crate 不另設 ACL。
//! - 離線復原金鑰的祕密只回傳給呼叫端顯示一次，**不**寫入本機。

mod dpapi;

use std::path::{Path, PathBuf};

use amagi_crypto::{DevicePublic, DeviceSecret};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::Zeroizing;

const DEVICE_FILE: &str = "device.dpapi";
const TRUST_FILE: &str = "trust.dpapi";

#[derive(Debug, Error)]
pub enum KeyStoreError {
    #[error("金鑰保存失敗：{0}")]
    Protect(String),
    #[error("金鑰無法解開（檔案損毀、被改動，或不是同一個 Windows 使用者）：{0}")]
    Unprotect(String),
    #[error("I/O 錯誤：{0}")]
    Io(String),
    #[error("本機已有裝置金鑰；不會覆蓋")]
    AlreadyInitialized,
    #[error("本機尚未建立裝置金鑰")]
    NotInitialized,
    #[error("指紋不符：請重新核對對方裝置顯示的指紋")]
    FingerprintMismatch,
    #[error("裝置已在可信清單中")]
    AlreadyTrusted,
    #[error("可信清單中沒有此裝置")]
    UnknownDevice,
    #[error("不能撤銷本機自己")]
    CannotRevokeSelf,
    #[error("格式錯誤：{0}")]
    Format(String),
    #[error(transparent)]
    Crypto(#[from] amagi_crypto::CryptoError),
}

type Res<T> = Result<T, KeyStoreError>;

/// 可信清單。`devices` 可簽章與解密；`recovery` 只作為加密收件者（離線復原金鑰）；
/// `revoked` 為已撤銷裝置的公鑰，只用來驗證本機已接受過的歷史版本（D16）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustConfig {
    pub devices: Vec<DevicePublic>,
    pub recovery: Vec<DevicePublic>,
    #[serde(default)]
    pub revoked: Vec<DevicePublic>,
}

impl TrustConfig {
    fn contains(&self, id: &str) -> bool {
        self.devices
            .iter()
            .chain(self.recovery.iter())
            .chain(self.revoked.iter())
            .any(|d| d.device_id == id)
    }
}

pub struct KeyStore {
    dir: PathBuf,
}

/// 指紋比對：忽略大小寫、空白與連字號，其餘須完全相同。
fn normalize_fp(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .flat_map(char::to_uppercase)
        .collect()
}

impl KeyStore {
    pub fn new(dir: &Path) -> KeyStore {
        KeyStore {
            dir: dir.to_path_buf(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn write_protected(&self, name: &str, plain: &[u8]) -> Res<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| KeyStoreError::Io(e.to_string()))?;
        let blob = dpapi::protect(plain).map_err(KeyStoreError::Protect)?;
        let tmp = self.path(&format!("{name}.tmp"));
        std::fs::write(&tmp, &blob).map_err(|e| KeyStoreError::Io(e.to_string()))?;
        std::fs::rename(&tmp, self.path(name)).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            KeyStoreError::Io(e.to_string())
        })
    }

    fn read_protected(&self, name: &str) -> Res<Zeroizing<Vec<u8>>> {
        let p = self.path(name);
        if !p.exists() {
            return Err(KeyStoreError::NotInitialized);
        }
        let blob = std::fs::read(&p).map_err(|e| KeyStoreError::Io(e.to_string()))?;
        dpapi::unprotect(&blob).map_err(KeyStoreError::Unprotect)
    }

    pub fn is_initialized(&self) -> bool {
        self.path(DEVICE_FILE).exists()
    }

    /// 產生本機裝置金鑰並建立只含自己的可信清單。已存在則拒絕，不覆蓋。
    pub fn init_device(&self) -> Res<DevicePublic> {
        if self.is_initialized() || self.path(TRUST_FILE).exists() {
            return Err(KeyStoreError::AlreadyInitialized);
        }
        let secret = DeviceSecret::generate();
        let public = secret.public();
        self.write_protected(DEVICE_FILE, secret.to_secret_string().as_bytes())?;
        self.save_trust(&TrustConfig {
            devices: vec![public.clone()],
            recovery: vec![],
            revoked: vec![],
        })?;
        Ok(public)
    }

    pub fn load_device(&self) -> Res<DeviceSecret> {
        let plain = self.read_protected(DEVICE_FILE)?;
        let s = std::str::from_utf8(&plain)
            .map_err(|_| KeyStoreError::Format("裝置金鑰不是 UTF-8".into()))?;
        Ok(DeviceSecret::from_secret_string(s)?)
    }

    pub fn load_trust(&self) -> Res<TrustConfig> {
        let plain = self.read_protected(TRUST_FILE)?;
        let t: TrustConfig = serde_json::from_slice(&plain)
            .map_err(|e| KeyStoreError::Format(format!("可信清單：{e}")))?;
        for d in t
            .devices
            .iter()
            .chain(t.recovery.iter())
            .chain(t.revoked.iter())
        {
            d.parse_keys()?;
        }
        Ok(t)
    }

    fn save_trust(&self, t: &TrustConfig) -> Res<()> {
        let json = Zeroizing::new(
            serde_json::to_vec(t).map_err(|e| KeyStoreError::Format(e.to_string()))?,
        );
        self.write_protected(TRUST_FILE, &json)
    }

    /// 配對：使用者必須輸入在對方裝置上看到的指紋；與公鑰算出的指紋不符即拒絕（S03）。
    pub fn add_device(&self, public: &DevicePublic, confirmed_fingerprint: &str) -> Res<()> {
        public.parse_keys()?;
        if normalize_fp(confirmed_fingerprint) != normalize_fp(&public.fingerprint()) {
            return Err(KeyStoreError::FingerprintMismatch);
        }
        let mut t = self.load_trust()?;
        if t.contains(&public.device_id) {
            return Err(KeyStoreError::AlreadyTrusted);
        }
        t.devices.push(public.clone());
        self.save_trust(&t)
    }

    /// 撤銷：之後的發布不再加密給該裝置，也不再接受其新簽章；裝置公鑰移入 `revoked`，
    /// 只用來驗證本機已接受過的歷史版本（D16）。撤銷前已取得的舊密文無法追回。
    pub fn revoke_device(&self, device_id: &str) -> Res<()> {
        let me = self.load_device()?;
        if me.device_id() == device_id {
            return Err(KeyStoreError::CannotRevokeSelf);
        }
        let mut t = self.load_trust()?;
        if let Some(pos) = t.devices.iter().position(|d| d.device_id == device_id) {
            let d = t.devices.remove(pos);
            t.revoked.push(d);
        } else if let Some(pos) = t.recovery.iter().position(|d| d.device_id == device_id) {
            // 復原金鑰不簽章，撤銷後不需保留
            t.recovery.remove(pos);
        } else {
            return Err(KeyStoreError::UnknownDevice);
        }
        self.save_trust(&t)
    }

    /// 產生離線復原金鑰：公鑰加入可信清單（只作收件者），祕密只回傳一次供使用者離線保存。
    pub fn create_recovery_key(&self) -> Res<(DevicePublic, Zeroizing<String>)> {
        let mut t = self.load_trust()?;
        let secret = DeviceSecret::generate();
        let public = secret.public();
        t.recovery.push(public.clone());
        self.save_trust(&t)?;
        Ok((public, secret.to_secret_string()))
    }
}
