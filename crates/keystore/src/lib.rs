//! 裝置金鑰與可信裝置清單的本機保存、配對、撤銷與離線復原金鑰（S01、S03、S06）。
//!
//! - 兩個檔案都以 DPAPI（使用者範圍）加密：`device.dpapi`（本機祕密金鑰）、`trust.dpapi`（可信清單）。
//!   可信清單雖然只含公鑰，仍須加密保存：若可被任意改寫，攻擊者可把自己加入收件者，取得之後的同步內容。
//! - 寫入採「暫存檔 → rename」，避免寫到一半留下損毀檔。
//! - 資料目錄應位於 `%LOCALAPPDATA%` 之下（預設只有本人可讀寫）；本 crate 不另設 ACL。
//! - 離線復原金鑰的祕密只回傳給呼叫端顯示一次，**不**寫入本機。
//! - 信任清單檔（D20）：[`KeyStore::sign_trust_bundle`] 以本機裝置金鑰簽署完整可信清單（只含公開資訊）；
//!   [`KeyStore::plan_trust_import`] 只計算匯入後的清單、不寫入，[`KeyStore::apply_trust`] 才寫入。
//!   匯入採「新增合併＋撤銷聯集」：只會新增成員與撤銷，清單缺席不等於移除（D20 修訂）。
//! - 邀請（D21）：[`KeyStore::init_device_from_secret`] 讓新裝置以邀請包內的金鑰初始化；
//!   本機發出的邀請紀錄見 [`invites`] 模組（`invites.dpapi`）。新電腦加入時，領取完成前的內容暫存於
//!   `join.dpapi`（見 [`join`] 模組），領取確認後才以 [`KeyStore::adopt_device`] 寫成正式的金鑰與可信清單。

mod dpapi;
mod invites;
mod join;

pub use invites::{InviteRecord, PendingInvite};
pub use join::PendingJoin;

use std::path::{Path, PathBuf};

use amagi_crypto::{
    seal_trust_bundle, DevicePublic, DeviceSecret, ProjectAnchor, TrustBundlePayload,
    VerifiedTrustBundle, TRUST_BUNDLE_VERSION,
};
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
    #[error("信任清單的簽署裝置不在本機可信清單中：須輸入簽署裝置的指紋核對")]
    FingerprintRequired,
    #[error("信任清單的簽署裝置已被本機撤銷，拒絕匯入")]
    SignerRevoked,
    #[error("本機不在信任清單的可信裝置之列，拒絕匯入（請先在簽署裝置上加入本機）")]
    NotInBundle,
    #[error("信任清單把本機列為已撤銷，拒絕匯入")]
    SelfRevokedInBundle,
    #[error("信任清單與本機記錄的同一裝置公鑰不同（device_id {0}），拒絕匯入")]
    KeyMismatch(String),
    #[error("格式錯誤：{0}")]
    Format(String),
    #[error("找不到這筆邀請紀錄")]
    UnknownInvite,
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
        self.init_device_from_secret(&DeviceSecret::generate())
    }

    /// 以既有的祕密金鑰初始化本機（D21：新裝置使用邀請包內、由邀請端產生的金鑰）。
    /// 可信清單一開始只含自己；已存在任何金鑰或可信清單則拒絕，不覆蓋。
    pub fn init_device_from_secret(&self, secret: &DeviceSecret) -> Res<DevicePublic> {
        if self.is_initialized() || self.path(TRUST_FILE).exists() {
            return Err(KeyStoreError::AlreadyInitialized);
        }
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

    /// 以邀請包內的金鑰與已算好的可信清單正式啟用本機（D21，r1 審查 R2）。可重複執行：
    /// 金鑰檔已存在且是同一把即沿用，再整檔寫入可信清單——上次若只寫成金鑰、可信清單沒寫成，這次會補上。
    /// 已有另一把金鑰，或只有可信清單而沒有金鑰（來源不明）時拒絕，不覆蓋。
    pub fn adopt_device(&self, secret: &DeviceSecret, trust: &TrustConfig) -> Res<()> {
        if self.is_initialized() {
            if self.load_device()?.public() != secret.public() {
                return Err(KeyStoreError::AlreadyInitialized);
            }
        } else {
            if self.path(TRUST_FILE).exists() {
                return Err(KeyStoreError::AlreadyInitialized);
            }
            self.write_protected(DEVICE_FILE, secret.to_secret_string().as_bytes())?;
        }
        self.apply_trust(trust)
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
            // 復原金鑰不簽章，但仍須留下撤銷記號（r1 審查 R3）：信任名單會自動同步，若不留記號，
            // 其他裝置較舊的清單會在合併時把它加回來
            let d = t.recovery.remove(pos);
            t.revoked.push(d);
        } else {
            return Err(KeyStoreError::UnknownDevice);
        }
        self.save_trust(&t)
    }

    /// 一次寫入多筆撤銷（D21，r1 審查 R3：信任名單同步時「撤銷先於新增」）。
    /// - 本機仍信任（裝置或復原金鑰）且公鑰相同者：移入 `revoked`，其 device_id 列入回傳值；
    /// - 本機還不認得者：直接留下撤銷記號，之後任何清單都無法把它加進來；
    /// - 本機自己、已撤銷者、同一 device_id 但公鑰不同者：略過（後者交由匯入檢查回報）。
    pub fn add_revocations(&self, list: &[DevicePublic]) -> Res<Vec<String>> {
        let me = self.load_device()?;
        let mut t = self.load_trust()?;
        let mut moved = vec![];
        let mut dirty = false;
        for d in list {
            d.parse_keys()?;
            if d.device_id == me.device_id() || t.revoked.iter().any(|r| r.device_id == d.device_id)
            {
                continue;
            }
            if let Some(pos) = t.devices.iter().position(|x| x.device_id == d.device_id) {
                if t.devices[pos] != *d {
                    continue;
                }
                let x = t.devices.remove(pos);
                t.revoked.push(x);
                moved.push(d.device_id.clone());
            } else if let Some(pos) = t.recovery.iter().position(|x| x.device_id == d.device_id) {
                if t.recovery[pos] != *d {
                    continue;
                }
                let x = t.recovery.remove(pos);
                t.revoked.push(x);
                moved.push(d.device_id.clone());
            } else {
                t.revoked.push(d.clone());
            }
            dirty = true;
        }
        if dirty {
            self.save_trust(&t)?;
        }
        Ok(moved)
    }

    /// 以本機裝置金鑰簽署信任清單檔（D20）：完整可信清單＋保管庫 URL＋各專案錨點。只含公開資訊。
    pub fn sign_trust_bundle(
        &self,
        storage_url: Option<String>,
        projects: Vec<ProjectAnchor>,
        created_at: u64,
    ) -> Res<Vec<u8>> {
        let me = self.load_device()?;
        let t = self.load_trust()?;
        let payload = TrustBundlePayload {
            format_version: TRUST_BUNDLE_VERSION,
            signer: me.public(),
            created_at,
            devices: t.devices,
            recovery: t.recovery,
            revoked: t.revoked,
            storage_url,
            projects,
        };
        Ok(seal_trust_bundle(&payload, &me)?)
    }

    /// 計算匯入信任清單後的可信清單，**不寫入**（D20 決定 5）。任一條件不符即回錯：
    /// - 簽署者已被本機撤銷 → [`KeyStoreError::SignerRevoked`]
    /// - 簽署者不在本機可信裝置中：必須提供指紋且相符；已在其中：可不提供，提供則須相符
    /// - 同一 device_id 在本機與清單中的公鑰不同 → [`KeyStoreError::KeyMismatch`]
    /// - 清單把本機列為撤銷 → [`KeyStoreError::SelfRevokedInBundle`]；本機不在清單裝置中 → [`KeyStoreError::NotInBundle`]
    ///
    /// 套用規則為「新增合併＋撤銷聯集」（D20 修訂，M2 r1 審查 R4）：
    /// - revoked ＝ 本機已撤銷 ∪ 清單所列撤銷（單調，只增不減）；
    /// - devices／recovery ＝（本機既有 ∪ 清單所列）扣除上述 revoked。
    ///
    /// 清單缺席不等於移除：較舊的有效清單不會移除後來加入的成員；要移除須明確撤銷。
    /// 清單把本機仍信任的裝置列為撤銷時，該裝置移入 revoked。
    pub fn plan_trust_import(
        &self,
        bundle: &VerifiedTrustBundle,
        confirmed_fingerprint: Option<&str>,
    ) -> Res<TrustConfig> {
        let me = self.load_device()?.public();
        let local = self.load_trust()?;
        Self::plan_trust_merge(me, local, bundle, confirmed_fingerprint)
    }

    /// 同 [`Self::plan_trust_import`]，但以呼叫端提供的本機身分與可信清單計算，不讀寫任何檔案。
    /// 供尚未寫入金鑰的新電腦在加入前先完成全部檢查（D21，r1 審查 R2）。
    pub fn plan_trust_merge(
        me: DevicePublic,
        local: TrustConfig,
        bundle: &VerifiedTrustBundle,
        confirmed_fingerprint: Option<&str>,
    ) -> Res<TrustConfig> {
        let b = bundle.payload();
        let signer = &b.signer;
        if local
            .revoked
            .iter()
            .any(|d| d.device_id == signer.device_id)
        {
            return Err(KeyStoreError::SignerRevoked);
        }
        // 同一 device_id 的公鑰必須一致（不論在哪個清單），否則可能是金鑰替換
        let local_all: Vec<&DevicePublic> = local
            .devices
            .iter()
            .chain(local.recovery.iter())
            .chain(local.revoked.iter())
            .chain(std::iter::once(&me))
            .collect();
        for d in b
            .devices
            .iter()
            .chain(b.recovery.iter())
            .chain(b.revoked.iter())
        {
            if local_all
                .iter()
                .any(|l| l.device_id == d.device_id && *l != d)
            {
                return Err(KeyStoreError::KeyMismatch(d.device_id.clone()));
            }
        }
        let signer_trusted = local.devices.contains(signer);
        match confirmed_fingerprint {
            Some(fp) => {
                if normalize_fp(fp) != normalize_fp(&signer.fingerprint()) {
                    return Err(KeyStoreError::FingerprintMismatch);
                }
            }
            None if signer_trusted => {}
            None => return Err(KeyStoreError::FingerprintRequired),
        }
        if b.revoked.iter().any(|d| d.device_id == me.device_id) {
            return Err(KeyStoreError::SelfRevokedInBundle);
        }
        if !b.devices.contains(&me) {
            return Err(KeyStoreError::NotInBundle);
        }
        // 撤銷聯集（單調）：本機已撤銷 ∪ 清單所列撤銷
        let mut revoked = local.revoked.clone();
        for d in &b.revoked {
            if !revoked.iter().any(|r| r.device_id == d.device_id) {
                revoked.push(d.clone());
            }
        }
        // 清單把本機仍信任的裝置列為撤銷：上面已以清單的公鑰併入 revoked（公鑰一致已於前面檢查）
        let is_revoked = |d: &DevicePublic| revoked.iter().any(|r| r.device_id == d.device_id);
        // 新增合併：本機既有 ∪ 清單所列，再扣除撤銷聯集。清單缺席不等於移除（M2 r1 審查 R4：
        // 較舊但簽章有效的清單不得靜默移除較新加入的成員）。
        let merge = |local_list: &[DevicePublic], bundle_list: &[DevicePublic]| {
            let mut out: Vec<DevicePublic> = vec![];
            for d in local_list.iter().chain(bundle_list.iter()) {
                if !is_revoked(d) && !out.iter().any(|x| x.device_id == d.device_id) {
                    out.push(d.clone());
                }
            }
            out
        };
        Ok(TrustConfig {
            devices: merge(&local.devices, &b.devices),
            recovery: merge(&local.recovery, &b.recovery),
            revoked,
        })
    }

    /// 寫入可信清單（以 plan 結果整檔寫入；合併已在 plan 完成）。呼叫端須先以 [`Self::plan_trust_import`] 取得並檢查過；
    /// 此處再確認本機仍在 devices、且三個清單的 device_id 互不重複。
    pub fn apply_trust(&self, t: &TrustConfig) -> Res<()> {
        let me = self.load_device()?;
        if !t.devices.iter().any(|d| d.device_id == me.device_id()) {
            return Err(KeyStoreError::NotInBundle);
        }
        let mut ids = std::collections::BTreeSet::new();
        for d in t
            .devices
            .iter()
            .chain(t.recovery.iter())
            .chain(t.revoked.iter())
        {
            d.parse_keys()?;
            if !ids.insert(d.device_id.as_str()) {
                return Err(KeyStoreError::Format(format!(
                    "device_id 重複：{}",
                    d.device_id
                )));
            }
        }
        self.save_trust(t)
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
