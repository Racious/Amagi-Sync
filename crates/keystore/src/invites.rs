//! 邀請紀錄（D21）：本機發出的邀請，以 DPAPI 加密保存於 `invites.dpapi`。
//!
//! - 邀請發布到保管庫前，新裝置的祕密金鑰與邀請碼暫存在此，讓「發布失敗後再試一次」沿用同一把金鑰與
//!   同一組邀請碼（同一個邀請檔名），不會在可信清單留下多把無主金鑰。
//! - 發布確認後即以 [`KeyStore::invite_confirm`] 清除祕密與邀請碼，只留邀請檔識別碼、裝置公鑰與到期時間，
//!   供日後取消邀請或判定邀請已被使用。
//! - 同一時間最多一筆「尚未發布」的紀錄；已發布的紀錄可有多筆。
//! - 取消邀請先在此記下「待取消」（r2 審查 F1）：撤銷替它產生的裝置要等保管庫裡的邀請包確定刪除之後才做，
//!   否則新電腦若已搶先加入，取消會變成撤銷一台正在使用的裝置。

use amagi_crypto::{DevicePublic, DeviceSecret, InviteCode};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::{KeyStore, KeyStoreError, Res};

const INVITES_FILE: &str = "invites.dpapi";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    invite_id: String,
    device: DevicePublic,
    created_at: u64,
    expires_at: u64,
    /// 新裝置的祕密金鑰；發布確認後清除
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device_secret: Option<String>,
    /// 邀請碼（顯示格式）；發布確認後清除
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    /// 使用者已要求取消，尚未在保管庫完成
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cancel_requested: bool,
}

impl Stored {
    fn clear_secrets(&mut self) {
        if let Some(s) = self.device_secret.as_mut() {
            s.zeroize();
        }
        if let Some(s) = self.code.as_mut() {
            s.zeroize();
        }
        self.device_secret = None;
        self.code = None;
    }

    fn record(&self) -> InviteRecord {
        InviteRecord {
            invite_id: self.invite_id.clone(),
            device: self.device.clone(),
            created_at: self.created_at,
            expires_at: self.expires_at,
            published: self.device_secret.is_none(),
            cancel_requested: self.cancel_requested,
        }
    }
}

impl Drop for Stored {
    fn drop(&mut self) {
        self.clear_secrets();
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct StoredFile {
    invites: Vec<Stored>,
}

/// 一筆邀請的公開資訊。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteRecord {
    /// 保管庫內邀請檔的識別碼（`invites/<invite_id>.age`）
    pub invite_id: String,
    /// 替新裝置產生的公鑰（已在本機可信清單中）
    pub device: DevicePublic,
    /// Unix 秒
    pub created_at: u64,
    /// Unix 秒
    pub expires_at: u64,
    /// 是否已確認發布到保管庫（已確認者本機不再保有祕密與邀請碼）
    pub published: bool,
    /// 使用者已要求取消，尚待在保管庫完成（刪除邀請包後才撤銷該裝置）
    pub cancel_requested: bool,
}

/// 尚未發布的邀請：含新裝置祕密金鑰與邀請碼，只在發布流程中短暫使用。
pub struct PendingInvite {
    pub record: InviteRecord,
    pub device: DeviceSecret,
    pub code: InviteCode,
}

impl KeyStore {
    fn load_invites(&self) -> Res<StoredFile> {
        if !self.path(INVITES_FILE).exists() {
            return Ok(StoredFile::default());
        }
        let plain = self.read_protected(INVITES_FILE)?;
        let f: StoredFile = serde_json::from_slice(&plain)
            .map_err(|_| KeyStoreError::Format("邀請紀錄格式錯誤".into()))?;
        for s in &f.invites {
            s.device.parse_keys()?;
            if s.device_secret.is_some() != s.code.is_some() {
                return Err(KeyStoreError::Format("邀請紀錄格式錯誤".into()));
            }
        }
        Ok(f)
    }

    fn save_invites(&self, f: &StoredFile) -> Res<()> {
        let json = Zeroizing::new(
            serde_json::to_vec(f).map_err(|e| KeyStoreError::Format(e.to_string()))?,
        );
        self.write_protected(INVITES_FILE, &json)
    }

    /// 本機發出的所有邀請（只含公開資訊）。
    pub fn invites(&self) -> Res<Vec<InviteRecord>> {
        Ok(self
            .load_invites()?
            .invites
            .iter()
            .map(Stored::record)
            .collect())
    }

    /// 開始（或接續）一筆邀請：
    /// - 已有尚未發布的紀錄 → 沿用同一把金鑰、同一組邀請碼與原本的到期時間；
    ///   但該裝置若已被本機撤銷（例如使用者自行撤銷），則丟棄該筆、改建新的。
    /// - 否則產生新裝置金鑰與邀請碼並寫入紀錄。
    ///
    /// 不論新建或沿用，回傳前都確保新裝置已在本機可信清單的裝置之列。
    pub fn invite_begin(&self, created_at: u64, expires_at: u64) -> Res<PendingInvite> {
        self.load_device()?;
        let mut trust = self.load_trust()?;
        let mut file = self.load_invites()?;
        // 尚未發布、但裝置已被撤銷的紀錄不可再用
        let before = file.invites.len();
        file.invites.retain(|s| {
            s.device_secret.is_none()
                || !trust
                    .revoked
                    .iter()
                    .any(|d| d.device_id == s.device.device_id)
        });
        let mut dirty = file.invites.len() != before;
        // 尚未發布、又已要求取消的紀錄不可沿用：等它在保管庫清理完成
        if file
            .invites
            .iter()
            .any(|s| s.device_secret.is_some() && s.cancel_requested)
        {
            return Err(KeyStoreError::Format(
                "有一筆待取消的邀請尚未清理完成；請連上保管庫同步後再建立邀請".into(),
            ));
        }
        if !file.invites.iter().any(|s| s.device_secret.is_some()) {
            let device = DeviceSecret::generate();
            let code = InviteCode::generate();
            file.invites.push(Stored {
                invite_id: code.invite_id(),
                device: device.public(),
                created_at,
                expires_at,
                device_secret: Some(device.to_secret_string().as_str().to_string()),
                code: Some(code.display().as_str().to_string()),
                cancel_requested: false,
            });
            dirty = true;
        }
        if dirty {
            // 先落檔再改可信清單：中途失敗時，重試會沿用這筆紀錄而不是再產生一把金鑰
            self.save_invites(&file)?;
        }
        let stored = file
            .invites
            .iter()
            .find(|s| s.device_secret.is_some())
            .ok_or_else(|| KeyStoreError::Format("邀請紀錄格式錯誤".into()))?;
        let (Some(secret), Some(code)) = (&stored.device_secret, &stored.code) else {
            return Err(KeyStoreError::Format("邀請紀錄格式錯誤".into()));
        };
        let device = DeviceSecret::from_secret_string(secret)?;
        let code = InviteCode::parse(code)?;
        if device.public() != stored.device || code.invite_id() != stored.invite_id {
            return Err(KeyStoreError::Format("邀請紀錄內容不一致".into()));
        }
        match trust
            .devices
            .iter()
            .chain(trust.recovery.iter())
            .chain(trust.revoked.iter())
            .find(|d| d.device_id == stored.device.device_id)
        {
            None => {
                trust.devices.push(stored.device.clone());
                self.save_trust(&trust)?;
            }
            Some(d) if *d == stored.device && trust.devices.contains(d) => {}
            Some(d) => return Err(KeyStoreError::KeyMismatch(d.device_id.clone())),
        }
        Ok(PendingInvite {
            record: stored.record(),
            device,
            code,
        })
    }

    /// 邀請已確認發布：清除本機保存的新裝置祕密金鑰與邀請碼。已清除過視為成功。
    pub fn invite_confirm(&self, invite_id: &str) -> Res<()> {
        let mut file = self.load_invites()?;
        let s = file
            .invites
            .iter_mut()
            .find(|s| s.invite_id == invite_id)
            .ok_or(KeyStoreError::UnknownInvite)?;
        if s.device_secret.is_none() {
            return Ok(());
        }
        s.clear_secrets();
        self.save_invites(&file)
    }

    /// 記下「使用者要求取消這筆邀請」。只動紀錄：撤銷該裝置與刪除邀請包由信任同步在保管庫確認後進行。
    /// 已記過視為成功。
    pub fn invite_request_cancel(&self, invite_id: &str) -> Res<()> {
        let mut file = self.load_invites()?;
        let s = file
            .invites
            .iter_mut()
            .find(|s| s.invite_id == invite_id)
            .ok_or(KeyStoreError::UnknownInvite)?;
        if s.cancel_requested {
            return Ok(());
        }
        s.cancel_requested = true;
        self.save_invites(&file)
    }

    /// 移除一筆邀請紀錄（邀請已被使用、已取消或已作廢）。回傳是否確實移除了一筆。
    /// 只動紀錄本身：是否撤銷該裝置由呼叫端決定。
    pub fn invite_remove(&self, invite_id: &str) -> Res<bool> {
        let mut file = self.load_invites()?;
        let before = file.invites.len();
        file.invites.retain(|s| s.invite_id != invite_id);
        if file.invites.len() == before {
            return Ok(false);
        }
        self.save_invites(&file)?;
        Ok(true)
    }
}
