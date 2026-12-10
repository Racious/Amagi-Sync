//! 以邀請碼加入時的暫存紀錄（D21，r1 審查 R1／R2）：`join.dpapi`，以 DPAPI 加密保存。
//!
//! 新電腦必須先在保管庫完成「領取」（刪除邀請包並發布自己的信任清單檔），才把金鑰與設定寫成正式狀態。
//! 領取完成前，從邀請包取得的內容只放在這筆紀錄裡：
//!
//! - 領取因離線等原因未完成時，資料目錄仍是「未初始化」；之後以同一組邀請碼再執行一次即可接續，
//!   不必再解一次邀請包（它可能已被自己上一次、結果不明的領取刪除）。
//! - `claim` 是本機準備發布的信任清單檔密文，固定不變：領取結果不明時，以「保管庫裡那一份是否就是這一份」
//!   判斷是自己領取成功，還是被別人搶先。
//! - `attempted`：領取的發布**送出前**先寫成真（r2 審查 F2）。送出後結果可能不明（回應遺失、剛好中斷），
//!   此時 `claimed` 還是假；有這個記號的紀錄在丟棄前必須先向保管庫核對，否則可能丟掉一筆其實已領取成功的加入。
//! - `attempt_head`／`attempted_at`：每次送出領取前一併記下當時的保管庫版本與時間（r3 審查 G1）。送出的發布
//!   以那個版本為條件，所以保管庫一旦前進、這台的清單檔又不在，那次領取就不可能再成功；保管庫仍停在那個
//!   版本時，那次發布可能還在路上，送出後一段時間內不可據此丟棄紀錄。
//! - 正式啟用後即刪除這筆紀錄。

use amagi_crypto::DeviceSecret;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::{KeyStore, KeyStoreError, Res};

const JOIN_FILE: &str = "join.dpapi";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    invite_id: String,
    device_secret: String,
    trust_bundle: String,
    storage_url: String,
    storage_id: String,
    expires_at: u64,
    claim: Vec<u8>,
    claimed: bool,
    #[serde(default)]
    attempted: bool,
    #[serde(default)]
    attempt_head: Option<String>,
    #[serde(default)]
    attempted_at: Option<u64>,
}

impl Drop for Stored {
    fn drop(&mut self) {
        self.device_secret.zeroize();
    }
}

/// 尚未完成的加入。含新裝置的祕密金鑰，只在加入流程中使用；刻意不實作 `Debug`。
pub struct PendingJoin {
    /// 邀請包在保管庫的識別碼（由邀請碼導出）：用來確認接續時輸入的是同一組邀請碼
    pub invite_id: String,
    pub device: DeviceSecret,
    /// 邀請端簽署的信任清單檔（原始位元組，UTF-8）
    pub trust_bundle: Vec<u8>,
    pub storage_url: String,
    /// 這次加入使用的保管庫登記 ID（決定本機鏡像的位置）
    pub storage_id: String,
    /// 邀請到期時間（Unix 秒）
    pub expires_at: u64,
    /// 本機要發布的信任清單檔密文（固定不變）
    pub claim: Vec<u8>,
    /// 是否已確認在保管庫完成領取
    pub claimed: bool,
    /// 是否曾送出領取（送出前即寫入）；為真而 `claimed` 為假表示結果尚未確認
    pub attempted: bool,
    /// 最近一次送出領取時的保管庫版本（那次發布的前提）
    pub attempt_head: Option<String>,
    /// 最近一次送出領取的時間（Unix 秒）
    pub attempted_at: Option<u64>,
}

impl KeyStore {
    /// 尚未完成的加入紀錄；沒有則為 `None`。
    pub fn join_pending(&self) -> Res<Option<PendingJoin>> {
        if !self.path(JOIN_FILE).exists() {
            return Ok(None);
        }
        let plain = self.read_protected(JOIN_FILE)?;
        let s: Stored = serde_json::from_slice(&plain)
            .map_err(|_| KeyStoreError::Format("加入紀錄格式錯誤".into()))?;
        let device = DeviceSecret::from_secret_string(&s.device_secret)?;
        Ok(Some(PendingJoin {
            invite_id: s.invite_id.clone(),
            device,
            trust_bundle: s.trust_bundle.clone().into_bytes(),
            storage_url: s.storage_url.clone(),
            storage_id: s.storage_id.clone(),
            expires_at: s.expires_at,
            claim: s.claim.clone(),
            claimed: s.claimed,
            attempted: s.attempted,
            attempt_head: s.attempt_head.clone(),
            attempted_at: s.attempted_at,
        }))
    }

    /// 寫入（或更新）加入紀錄。
    pub fn join_save(&self, p: &PendingJoin) -> Res<()> {
        let trust_bundle = String::from_utf8(p.trust_bundle.clone())
            .map_err(|_| KeyStoreError::Format("信任清單檔不是 UTF-8".into()))?;
        let s = Stored {
            invite_id: p.invite_id.clone(),
            device_secret: p.device.to_secret_string().as_str().to_string(),
            trust_bundle,
            storage_url: p.storage_url.clone(),
            storage_id: p.storage_id.clone(),
            expires_at: p.expires_at,
            claim: p.claim.clone(),
            claimed: p.claimed,
            attempted: p.attempted,
            attempt_head: p.attempt_head.clone(),
            attempted_at: p.attempted_at,
        };
        let json = Zeroizing::new(
            serde_json::to_vec(&s).map_err(|e| KeyStoreError::Format(e.to_string()))?,
        );
        self.write_protected(JOIN_FILE, &json)
    }

    /// 刪除加入紀錄（已正式啟用，或這次加入確定作廢）。不存在視為成功。
    pub fn join_clear(&self) -> Res<()> {
        let p = self.path(JOIN_FILE);
        if !p.exists() {
            return Ok(());
        }
        std::fs::remove_file(&p).map_err(|e| KeyStoreError::Io(e.to_string()))
    }
}
