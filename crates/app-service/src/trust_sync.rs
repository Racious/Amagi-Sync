//! 信任名單自動同步（D21）。
//!
//! 每台裝置把自己簽署的可信清單加密後放在保管庫的 `trust/<本機 device_id>.age`，其他裝置在連網操作
//! 開始時讀取並合併，三台以上時不必兩兩手動交換信任清單檔。
//!
//! - 只採用「簽署者已在本機可信裝置之列」的檔案；合併規則與手動匯入相同（新增合併＋撤銷聯集，
//!   見 [`amagi_keystore::KeyStore::plan_trust_import`]），因此較舊的檔案不會移除任何成員。
//! - 檔名的裝置 ID 必須等於簽署者：任何人都不能代替別的裝置發布清單。
//! - 解不開、格式錯誤、簽署者不可信或已撤銷的檔案一律略過並回報，**不讓同步或後續操作失敗**。
//! - 同一份內容（以 blob ID 判斷）處理過就不再處理；唯一例外是「簽署者尚未受信任」——之後可能因為
//!   別的檔案而變成可信，所以每次都重新判斷。
//! - 本機清單與自己已發布的檔案不同時重新發布；只有本機一台裝置時不發布（沒有讀者）。
//!   發布只在發布類操作、撤銷裝置與手動同步時進行（讀取類動作不發布、不檢查可見性）；
//!   發布前同樣檢查保管庫可見性（S09），不通過則延後、不視為錯誤。
//! - **撤銷先於新增**（r1 審查 R3）：處理一批清單檔之前，先在記憶體中算出這批檔案帶來的全部撤銷並套用，
//!   才採納任何新增。因此結果與檔案的處理順序無關：被撤銷的裝置在同一批裡新增的成員不會被採納。
//! - 順帶整理邀請：以「替該邀請產生的裝置已發布自己簽署的信任清單檔」作為**已被領取**的證據（新電腦在同一個
//!   commit 刪除邀請包並發布它）。沒有領取證據而逾期、邀請包不見或使用者已要求取消者一律作廢
//!   （撤銷替它產生的裝置、刪除邀請檔）。
//! - **作廢時先刪邀請包、後撤銷**（r2 審查 F1）：邀請包還在保管庫時，先以當下的 head 為條件發布「刪除邀請包」，
//!   成功後才在本機撤銷該裝置。新電腦若搶先領取，這次發布會被拒，下次同步即判定為已被使用——
//!   取消與到期都不會撤銷一台已經加入的電腦。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use amagi_crypto::{
    decrypt_bytes_checked, encrypt_bytes, open_trust_bundle, DevicePublic, DeviceSecret,
    VerifiedTrustBundle, MAX_TRUST_BUNDLE_BYTES,
};
use amagi_journal::{Journal, TrustEvent, TrustEventKind, TrustFileOutcome};
use amagi_keystore::{KeyStore, KeyStoreError, TrustConfig};
use amagi_storage_git::{
    GitStorage, PublishOutcome, StorageEntry, StorageError, StoragePath, StorageProvider,
};

use serde::Serialize;

use crate::{fail, now_secs, Res, Service, ServiceError};

/// 非強制同步的最短間隔（秒）：查狀態等唯讀操作在此間隔內不重複同步，避免每個專案各多一次連線。
pub const TRUST_SYNC_INTERVAL_SECS: u64 = 30;

const META_LAST_SYNC: &str = "trust_sync_at";
pub(crate) const META_LAST_ERROR: &str = "trust_sync_error";
/// 本機的信任清單檔曾發布到保管庫（之後即使只剩本機一台，也要讓那份檔案反映最新的撤銷）。
const META_PUBLISHED: &str = "trust_published";
/// 連不上保管庫而未同步時的原因文字。
pub(crate) const OFFLINE: &str = "連不上保管庫";

/// 被略過的信任清單檔。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IgnoredTrustFile {
    /// 檔名所示的裝置 ID
    pub device_id: String,
    pub reason: String,
}

/// 一次信任名單同步的結果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TrustSyncReport {
    /// 是否實際連上保管庫並完成比對
    pub ran: bool,
    /// 未執行的原因（尚未設定保管庫、只有本機一台、剛同步過、連不上保管庫）
    pub not_run_reason: Option<String>,
    /// 本次新加入本機可信清單的裝置
    pub added: Vec<String>,
    /// 本次新加入的復原金鑰
    pub recovery_added: Vec<String>,
    /// 本次因其他裝置的清單而撤銷的裝置
    pub revoked: Vec<String>,
    /// 本次檢視後略過的檔案（已記錄為「不必再處理」者之後不會重複出現）
    pub ignored: Vec<IgnoredTrustFile>,
    /// 是否發布了本機的信任清單檔
    pub published: bool,
    /// 需要發布但延後的原因（保管庫未確認為 Private、同時有其他更新、連線中斷）
    pub publish_deferred: Option<String>,
    /// 延後是因為保管庫未確認為 Private 時的原因；發布類操作據此中止（r1 審查 R4）
    pub not_private: Option<String>,
    /// 本機發出、已被使用的邀請所對應的裝置
    pub invites_used: Vec<String>,
    /// 本機發出、逾期作廢的邀請所對應的裝置
    pub invites_expired: Vec<String>,
    /// 本機發出、已取消並完成清理的邀請所對應的裝置
    pub invites_cancelled: Vec<String>,
    /// 發布被拒是因為保管庫同時有其他更新（發布類操作據此重新同步；r2 審查 F4）。不輸出。
    #[serde(skip)]
    pub remote_moved: bool,
    /// 同步到一半連不上保管庫，發布未送出（發布類操作視同離線）。不輸出。
    #[serde(skip)]
    pub lost_connection: bool,
}

impl TrustSyncReport {
    /// 本機可信清單是否因這次同步而改變。
    pub fn trust_changed(&self) -> bool {
        !(self.added.is_empty()
            && self.recovery_added.is_empty()
            && self.revoked.is_empty()
            && self.invites_expired.is_empty())
    }

    /// 是否因連不上保管庫而未同步，或同步到一半斷線。
    pub fn offline(&self) -> bool {
        self.not_run_reason.as_deref() == Some(OFFLINE) || self.lost_connection
    }

    fn not_run(reason: &str) -> TrustSyncReport {
        TrustSyncReport {
            not_run_reason: Some(reason.to_string()),
            ..TrustSyncReport::default()
        }
    }
}

/// 同步所需的本機資源。
pub(crate) struct TrustCtx {
    pub storage: GitStorage,
    pub ks: KeyStore,
    pub me: DeviceSecret,
    pub j: Journal,
}

/// 發布結果。
pub(crate) enum Published {
    /// 已發布
    Done,
    /// 與保管庫現況相同，不需發布
    Nothing,
    /// 需要發布但延後（讀取類動作不發布）；附原因
    Deferred(String),
    /// 保管庫同時有其他更新，這次發布被拒；附原因
    Raced(String),
    /// 連不上保管庫，未發布；附原因
    Offline(String),
    /// 保管庫未確認為 Private，未發布；附原因
    NotPrivate(String),
}

/// 一輪信任名單同步的結果。
enum Round {
    /// 已完成（含發布被拒、延後等已記入報告的情形）
    Settled,
    /// 連不上保管庫
    Offline,
    /// 收尾撤銷了裝置，需要再走一輪
    Again,
}

/// 一次信任名單同步最多走幾輪（第二輪只在收尾撤銷了裝置時才需要）。
const SYNC_ROUNDS: usize = 3;

enum Processed {
    Imported {
        changed: bool,
    },
    Skipped(String),
    /// 簽署者尚未在本機可信清單：不記錄，之後重新判斷
    SignerUnknown,
}

/// 發布成功（或確認不需發布）後才做的本機收尾。
#[derive(Default)]
struct AfterPublish {
    /// 邀請包確定已從保管庫刪除後才作廢的邀請：(invite_id, device_id, 逾期或取消)。
    /// 這時才撤銷替它產生的裝置並移除邀請紀錄
    closed_invites: Vec<(String, String, TrustEventKind)>,
}

fn key_set(list: &[DevicePublic]) -> BTreeSet<(&str, &str, &str)> {
    list.iter()
        .map(|d| {
            (
                d.device_id.as_str(),
                d.age_recipient.as_str(),
                d.verify_key.as_str(),
            )
        })
        .collect()
}

fn same_trust(
    a: &TrustConfig,
    devices: &[DevicePublic],
    recovery: &[DevicePublic],
    revoked: &[DevicePublic],
) -> bool {
    key_set(&a.devices) == key_set(devices)
        && key_set(&a.recovery) == key_set(recovery)
        && key_set(&a.revoked) == key_set(revoked)
}

impl TrustCtx {
    /// 以本機金鑰簽署目前的可信清單並加密給清單內全部裝置與復原金鑰。
    pub(crate) fn seal_own_trust(&self, created_at: u64) -> Res<(StoragePath, Vec<u8>)> {
        let local = self.ks.load_trust().map_err(fail)?;
        let bundle = self
            .ks
            .sign_trust_bundle(None, vec![], created_at)
            .map_err(fail)?;
        let mut recipients = vec![];
        for d in local.devices.iter().chain(local.recovery.iter()) {
            recipients.push(d.parse_keys().map_err(fail)?.0);
        }
        let cipher = encrypt_bytes(&bundle, &recipients).map_err(fail)?;
        Ok((
            StoragePath::trust(self.me.device_id()).map_err(fail)?,
            cipher,
        ))
    }

    /// 本機的信任清單檔是否需要（重新）發布；需要時回傳要寫入的檔案。
    /// 只有本機一台裝置時不發布：沒有其他讀者。
    pub(crate) fn own_trust_update(
        &self,
        head: Option<&str>,
        entries: &[StorageEntry],
        created_at: u64,
    ) -> Res<Option<(StoragePath, Vec<u8>)>> {
        let local = self.ks.load_trust().map_err(fail)?;
        let path = StoragePath::trust(self.me.device_id()).map_err(fail)?;
        let exists = entries.iter().any(|e| e.path == path);
        // 只有本機一台且從未發布過：沒有讀者，不發布。已發布過的檔案則要持續反映最新的撤銷（r1 審查 R3）
        if local.devices.len() <= 1 && !exists {
            return Ok(None);
        }
        if let (Some(h), true) = (head, exists) {
            let current = self
                .storage
                .read(h, &path)
                .ok()
                .flatten()
                .and_then(|bytes| {
                    decrypt_bytes_checked(&bytes, self.me.identity(), MAX_TRUST_BUNDLE_BYTES).ok()
                })
                .and_then(|plain| open_trust_bundle(&plain).ok());
            if let Some(b) = current {
                let p = b.payload();
                if p.signer == self.me.public()
                    && same_trust(&local, &p.devices, &p.recovery, &p.revoked)
                {
                    return Ok(None);
                }
            }
        }
        self.seal_own_trust(created_at).map(Some)
    }

    /// 讀取、解密並驗證一個信任清單檔（含「檔名的裝置 ID＝簽署者」）。不可用時回略過原因；
    /// 只有本機 I/O 類錯誤才回 `Err`。
    fn open_file(
        &self,
        head: &str,
        device_id: &str,
        entry: &StorageEntry,
    ) -> Res<Result<VerifiedTrustBundle, String>> {
        let skip = |why: &str| Ok(Err(why.to_string()));
        let bytes = match self.storage.read(head, &entry.path) {
            Ok(Some(b)) => b,
            Ok(None) => return skip("檔案不存在"),
            Err(StorageError::TooLarge { .. }) => return skip("檔案過大"),
            Err(e) => return Err(fail(e)),
        };
        let plain = match decrypt_bytes_checked(&bytes, self.me.identity(), MAX_TRUST_BUNDLE_BYTES)
        {
            Ok(p) => p,
            Err(amagi_crypto::CryptoError::NotARecipient) => return skip("未加密給本機"),
            Err(_) => return skip("無法解密或內容損毀"),
        };
        let Ok(bundle) = open_trust_bundle(&plain) else {
            return skip("格式或簽章無效");
        };
        if bundle.payload().signer.device_id != device_id {
            return skip("檔名與簽署裝置不符");
        }
        Ok(Ok(bundle))
    }

    /// 處理單一信任清單檔。回傳值決定是否記錄為已處理；只有本機 I/O 類錯誤才回 `Err`。
    fn process_file(
        &self,
        head: &str,
        device_id: &str,
        entry: &StorageEntry,
        report: &mut TrustSyncReport,
    ) -> Res<Processed> {
        let skip = |why: &str| Ok(Processed::Skipped(why.to_string()));
        let bundle = match self.open_file(head, device_id, entry)? {
            Ok(b) => b,
            Err(why) => return Ok(Processed::Skipped(why)),
        };
        let signer = bundle.payload().signer.clone();
        let local = self.ks.load_trust().map_err(fail)?;
        if local
            .revoked
            .iter()
            .any(|d| d.device_id == signer.device_id)
        {
            return skip("簽署裝置已被撤銷");
        }
        if !local.devices.contains(&signer) {
            // 同一 device_id 但公鑰不同：不是「還不認識」，而是金鑰被替換
            if local
                .devices
                .iter()
                .chain(local.recovery.iter())
                .any(|d| d.device_id == signer.device_id)
            {
                return skip("簽署裝置的公鑰與本機記錄不同");
            }
            return Ok(Processed::SignerUnknown);
        }
        let new = match self.ks.plan_trust_import(&bundle, None) {
            Ok(n) => n,
            Err(KeyStoreError::SelfRevokedInBundle) => {
                self.j
                    .add_trust_event(
                        TrustEventKind::SelfRevoked,
                        self.me.device_id(),
                        Some(&signer.device_id),
                    )
                    .map_err(fail)?;
                return skip("該裝置把本機列為已撤銷");
            }
            Err(KeyStoreError::NotInBundle) => return skip("清單未包含本機"),
            Err(KeyStoreError::KeyMismatch(_)) => return skip("清單與本機記錄的同一裝置公鑰不同"),
            Err(KeyStoreError::SignerRevoked) => return skip("簽署裝置已被撤銷"),
            Err(e) => return Err(fail(e)),
        };
        if same_trust(&local, &new.devices, &new.recovery, &new.revoked) {
            return Ok(Processed::Imported { changed: false });
        }
        let was_trusted = |id: &str| {
            local
                .devices
                .iter()
                .chain(local.recovery.iter())
                .any(|d| d.device_id == id)
        };
        let added: Vec<&DevicePublic> = new
            .devices
            .iter()
            .filter(|d| !was_trusted(&d.device_id))
            .collect();
        let recovery_added: Vec<&DevicePublic> = new
            .recovery
            .iter()
            .filter(|d| !was_trusted(&d.device_id))
            .collect();
        let revoked: Vec<&DevicePublic> = new
            .revoked
            .iter()
            .filter(|d| was_trusted(&d.device_id))
            .collect();
        self.ks.apply_trust(&new).map_err(fail)?;
        let source = Some(signer.device_id.as_str());
        for (list, kind) in [
            (&added, TrustEventKind::DeviceAdded),
            (&recovery_added, TrustEventKind::RecoveryAdded),
            (&revoked, TrustEventKind::DeviceRevoked),
        ] {
            for d in list.iter() {
                self.j
                    .add_trust_event(kind, &d.device_id, source)
                    .map_err(fail)?;
            }
        }
        report
            .added
            .extend(added.iter().map(|d| d.device_id.clone()));
        report
            .recovery_added
            .extend(recovery_added.iter().map(|d| d.device_id.clone()));
        report
            .revoked
            .extend(revoked.iter().map(|d| d.device_id.clone()));
        Ok(Processed::Imported { changed: true })
    }

    /// 先決定並套用這批清單檔帶來的全部撤銷，才採納任何新增（r1 審查 R3）。
    ///
    /// 逐檔立即套用時，結果會取決於處理順序：被撤銷的裝置若剛好排在撤銷它的清單之前，它新增的成員就會被
    /// 採納並留下來。這裡改在記憶體中求固定點：
    ///
    /// 1. 可信簽署者＝本機仍可信的裝置，加上「被採用的清單所列出」的裝置，扣除已撤銷者；
    /// 2. 撤銷＝本機已撤銷 ∪ 被採用的清單所列撤銷；
    /// 3. 有新的撤銷就回到 1 重算（撤銷只增不減，必定收斂；互相撤銷時兩邊都撤銷）。
    ///
    /// **一份清單是否被採用，與正式合併用同一套判定**（r2 審查 F3，見 [`Self::acceptable`]）：簽署者必須與
    /// 已知的可信裝置**完全相同（裝置 ID 與兩把公鑰）**，清單內任何裝置的公鑰都不得與已知紀錄牴觸。
    /// 裝置 ID 只是隨機識別碼、不綁定金鑰；只比對 ID 會讓「冒用某台可信裝置的 ID、以另一把金鑰簽署」的
    /// 清單在這裡被採信，而撤銷寫入後無法收回。
    ///
    /// 撤銷從寬認定：某份清單在計算過程中曾被採用，它所列的撤銷就保留，即使簽署者稍後在同一批被別台撤銷
    /// （互相撤銷的延伸；失敗方向是多撤銷，可重新邀請）。
    ///
    /// 算出的撤銷一次寫入本機（原本可信者移入 `revoked`，還不認得者留下撤銷記號），之後才逐檔匯入。
    /// 之後能成為可信簽署者的，正是第 1 步算出的那些，它們的撤銷都已套用，因此匯入順序不影響結果。
    fn apply_revocations_first(
        &self,
        head: &str,
        pending: &[(&str, &StorageEntry)],
        report: &mut TrustSyncReport,
    ) -> Res<()> {
        let me = self.me.public();
        let mut bundles = vec![];
        for (dev, e) in pending {
            if let Ok(b) = self.open_file(head, dev, e)? {
                // 不含本機或把本機列為撤銷的清單不會被採用，也不參與計算
                let p = b.payload();
                let usable = p.devices.contains(&me)
                    && !p.revoked.iter().any(|d| d.device_id == me.device_id);
                if usable {
                    bundles.push(b);
                }
            }
        }
        if bundles.is_empty() {
            return Ok(());
        }
        let local = self.ks.load_trust().map_err(fail)?;
        // device_id → (公鑰, 消息來源)；來源為 None 者是本機原本就已撤銷的
        let mut revoked: BTreeMap<String, (DevicePublic, Option<String>)> = local
            .revoked
            .iter()
            .map(|d| (d.device_id.clone(), (d.clone(), None)))
            .collect();
        loop {
            // 可信簽署者與已知身分都以完整的 DevicePublic 記錄，不只記 ID
            let mut valid: BTreeMap<String, DevicePublic> = local
                .devices
                .iter()
                .filter(|d| !revoked.contains_key(&d.device_id))
                .map(|d| (d.device_id.clone(), d.clone()))
                .collect();
            let mut known: BTreeMap<String, DevicePublic> = local
                .devices
                .iter()
                .chain(local.recovery.iter())
                .chain(revoked.values().map(|(d, _)| d))
                .chain(std::iter::once(&me))
                .map(|d| (d.device_id.clone(), d.clone()))
                .collect();
            let mut accepted: BTreeSet<usize> = BTreeSet::new();
            loop {
                let mut grew = false;
                for (i, b) in bundles.iter().enumerate() {
                    let p = b.payload();
                    if accepted.contains(&i) || !Self::acceptable(p, &valid, &known) {
                        continue;
                    }
                    accepted.insert(i);
                    grew = true;
                    for d in p
                        .devices
                        .iter()
                        .chain(p.recovery.iter())
                        .chain(p.revoked.iter())
                    {
                        known
                            .entry(d.device_id.clone())
                            .or_insert_with(|| d.clone());
                    }
                    for d in &p.devices {
                        if !revoked.contains_key(&d.device_id) {
                            valid
                                .entry(d.device_id.clone())
                                .or_insert_with(|| d.clone());
                        }
                    }
                }
                if !grew {
                    break;
                }
            }
            let mut grew = false;
            for i in &accepted {
                let p = bundles[*i].payload();
                for d in &p.revoked {
                    if d.device_id != me.device_id && !revoked.contains_key(&d.device_id) {
                        revoked.insert(
                            d.device_id.clone(),
                            (d.clone(), Some(p.signer.device_id.clone())),
                        );
                        grew = true;
                    }
                }
            }
            if !grew {
                break;
            }
        }
        let new: Vec<(DevicePublic, String)> = revoked
            .into_values()
            .filter_map(|(d, source)| source.map(|s| (d, s)))
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        let list: Vec<DevicePublic> = new.iter().map(|(d, _)| d.clone()).collect();
        for id in self.ks.add_revocations(&list).map_err(fail)? {
            let source = new
                .iter()
                .find(|(d, _)| d.device_id == id)
                .map(|(_, s)| s.as_str());
            self.j
                .add_trust_event(TrustEventKind::DeviceRevoked, &id, source)
                .map_err(fail)?;
            report.revoked.push(id);
        }
        Ok(())
    }

    /// 預先計算撤銷時，一份清單是否會被採用。條件與正式合併（[`Self::process_file`]、
    /// [`KeyStore::plan_trust_merge`]）一致：
    /// - 簽署者與可信裝置清單中的同 ID 紀錄**完全相同**（ID、加密公鑰、簽章公鑰）；
    /// - 清單所列的每一台裝置（可信、復原、撤銷），公鑰都不得與已知的同 ID 紀錄不同。
    ///
    /// 「清單須包含本機、且未把本機列為撤銷」由呼叫端先行過濾。
    fn acceptable(
        p: &amagi_crypto::TrustBundlePayload,
        valid: &BTreeMap<String, DevicePublic>,
        known: &BTreeMap<String, DevicePublic>,
    ) -> bool {
        // 驗證過的清單一定把簽署者列在 devices 裡（`TrustBundlePayload` 的格式檢查），所以冒用可信裝置 ID
        // 的清單也會被下面的「與已知金鑰矛盾」擋下；這裡仍直接比對簽署者，不依賴那條格式規則
        if valid.get(&p.signer.device_id) != Some(&p.signer) {
            return false;
        }
        p.devices
            .iter()
            .chain(p.recovery.iter())
            .chain(p.revoked.iter())
            .all(|d| known.get(&d.device_id).is_none_or(|k| k == d))
    }

    /// 讀取並合併其他裝置的信任清單檔，反覆到不再有變化為止（新認識的裝置可能讓原本不可信的檔案變成可信）。
    /// 匯入前先套用這批檔案帶來的全部撤銷（見 [`Self::apply_revocations_first`]）。
    pub(crate) fn import_trust_files(
        &self,
        head: &str,
        entries: &[StorageEntry],
        report: &mut TrustSyncReport,
    ) -> Res<()> {
        let mut pending: Vec<(&str, &StorageEntry)> = vec![];
        for e in entries {
            let Some(dev) = e.path.trust_device_id() else {
                continue;
            };
            if dev == self.me.device_id() {
                continue;
            }
            let seen = self.j.trust_file(dev).map_err(fail)?;
            if seen.is_some_and(|(blob, _)| blob == e.blob) {
                continue;
            }
            pending.push((dev, e));
        }
        if pending.is_empty() {
            return Ok(());
        }
        self.apply_revocations_first(head, &pending, report)?;
        loop {
            let mut progressed = false;
            let mut next = vec![];
            for (dev, e) in pending {
                match self.process_file(head, dev, e, report)? {
                    Processed::Imported { changed } => {
                        self.j
                            .record_trust_file(dev, &e.blob, TrustFileOutcome::Imported)
                            .map_err(fail)?;
                        progressed |= changed;
                    }
                    Processed::Skipped(reason) => {
                        self.j
                            .record_trust_file(dev, &e.blob, TrustFileOutcome::Skipped)
                            .map_err(fail)?;
                        report.ignored.push(IgnoredTrustFile {
                            device_id: dev.to_string(),
                            reason,
                        });
                    }
                    Processed::SignerUnknown => next.push((dev, e)),
                }
            }
            pending = next;
            if !progressed || pending.is_empty() {
                break;
            }
        }
        for (dev, _) in pending {
            report.ignored.push(IgnoredTrustFile {
                device_id: dev.to_string(),
                reason: "簽署裝置不在本機可信清單中".to_string(),
            });
        }
        Ok(())
    }

    fn close_invite(
        &self,
        invite_id: &str,
        device_id: &str,
        kind: TrustEventKind,
        report: &mut TrustSyncReport,
    ) -> Res<()> {
        self.ks.invite_remove(invite_id).map_err(fail)?;
        self.j
            .add_trust_event(kind, device_id, None)
            .map_err(fail)?;
        if kind == TrustEventKind::InviteExpired {
            report.invites_expired.push(device_id.to_string());
        } else {
            report.invites_cancelled.push(device_id.to_string());
        }
        Ok(())
    }

    pub(crate) fn revoke_if_trusted(&self, device_id: &str) -> Res<bool> {
        let t = self.ks.load_trust().map_err(fail)?;
        if !t.devices.iter().any(|d| d.device_id == device_id) {
            return Ok(false);
        }
        self.ks.revoke_device(device_id).map_err(fail)?;
        Ok(true)
    }

    /// 替邀請產生的裝置是否已在保管庫發布自己簽署的信任清單檔（＝邀請已被領取）。
    ///
    /// 直接驗證保管庫裡那一份：解得開、簽章有效、簽署者就是該裝置（裝置 ID 與兩把公鑰都相同）。
    /// 只有持有邀請碼的人拿得到那把金鑰。不依賴 journal 對該檔的處理紀錄——那只記最後一次，
    /// 檔案之後被覆寫且新版未被採用時會誤判為未領取（r2 審查 F1）。
    fn invite_claimed(
        &self,
        head: Option<&str>,
        entries: &[StorageEntry],
        device: &DevicePublic,
    ) -> Res<bool> {
        let Some(head) = head else {
            return Ok(false);
        };
        let path = StoragePath::trust(&device.device_id).map_err(fail)?;
        let Some(entry) = entries.iter().find(|e| e.path == path) else {
            return Ok(false);
        };
        Ok(self
            .open_file(head, &device.device_id, entry)?
            .is_ok_and(|b| &b.payload().signer == device))
    }

    /// 整理本機發出的邀請。需要從保管庫刪除的邀請檔放入 `remove`。
    ///
    /// 「已被領取」的證據見 [`Self::invite_claimed`]。只憑「邀請包不見了」無法分辨是被領取、被取消還是被誤刪
    /// （r1 審查 R1）。
    ///
    /// 作廢（逾期、使用者要求取消、裝置已被撤銷）時，邀請包**還在保管庫**者只排入刪除，撤銷與結案留到這次
    /// 發布成功之後（[`Self::finish`]）：刪除以當下的 head 為條件，新電腦若搶先領取就會被拒（r2 審查 F1）。
    /// 邀請包已不在保管庫、又沒有領取證據者不可能再被領取，直接作廢。
    fn tidy_invites(
        &self,
        head: Option<&str>,
        entries: &[StorageEntry],
        now: u64,
        report: &mut TrustSyncReport,
        remove: &mut Vec<StoragePath>,
        after: &mut AfterPublish,
    ) -> Res<()> {
        let present: BTreeSet<&str> = entries.iter().filter_map(|e| e.path.invite_id()).collect();
        for rec in self.ks.invites().map_err(fail)? {
            let in_vault = present.contains(rec.invite_id.as_str());
            let dev = rec.device.device_id.clone();
            let invite_path = StoragePath::invite(&rec.invite_id).map_err(fail)?;
            let claimed = self.invite_claimed(head, entries, &rec.device)?;
            if claimed {
                self.ks.invite_remove(&rec.invite_id).map_err(fail)?;
                self.j
                    .add_trust_event(TrustEventKind::InviteUsed, &dev, None)
                    .map_err(fail)?;
                report.invites_used.push(dev);
                if in_vault {
                    remove.push(invite_path);
                }
                continue;
            }
            let still_trusted = self
                .ks
                .load_trust()
                .map_err(fail)?
                .devices
                .iter()
                .any(|d| d.device_id == dev);
            let expired = now > rec.expires_at;
            // 仍有效：未到期、未要求取消、裝置仍可信，且邀請包還在（尚未確認發布者由下一次「建立邀請」接續）
            if still_trusted && !expired && !rec.cancel_requested && (in_vault || !rec.published) {
                continue;
            }
            // 作廢：使用者要求取消或已自行撤銷該裝置 → 取消；逾期未領取 → 逾期；
            // 邀請包不見了卻沒有領取證據 → 取消
            let kind = if still_trusted && expired && !rec.cancel_requested {
                TrustEventKind::InviteExpired
            } else {
                TrustEventKind::InviteCancelled
            };
            if in_vault {
                remove.push(invite_path);
                after.closed_invites.push((rec.invite_id, dev, kind));
            } else {
                self.revoke_if_trusted(&dev)?;
                self.close_invite(&rec.invite_id, &dev, kind, report)?;
            }
        }
        Ok(())
    }

    /// 發布成功後的收尾：邀請包已確定從保管庫刪除，這時才撤銷替它產生的裝置並結案。
    /// 回傳是否有裝置因此被撤銷（本機的信任清單檔需要再發布一次）。
    fn finish(&self, after: AfterPublish, report: &mut TrustSyncReport) -> Res<bool> {
        let mut revoked = false;
        for (invite_id, dev, kind) in after.closed_invites {
            revoked |= self.revoke_if_trusted(&dev)?;
            self.close_invite(&invite_id, &dev, kind, report)?;
        }
        Ok(revoked)
    }
}

impl Service {
    /// 同步所需的本機資源；尚未設定保管庫時為 `None`。
    pub(crate) fn trust_ctx(&self) -> Res<Option<TrustCtx>> {
        let cfg = self.load_config()?;
        let Some(sid) = cfg.storage_id.clone() else {
            return Ok(None);
        };
        let j = self.journal()?;
        let row = j
            .storage(&sid)
            .map_err(fail)?
            .ok_or_else(|| crate::msg("保管庫資料遺失"))?;
        let storage = GitStorage::open(self.git(&cfg)?, Path::new(&row.mirror_path), &row.url)
            .map_err(fail)?;
        let ks = self.keys();
        let me = ks.load_device().map_err(fail)?;
        Ok(Some(TrustCtx { storage, ks, me, j }))
    }

    /// 以單一 commit 寫入 `files`、刪除 `remove`（呼叫端須已持有鎖）。先在本機組好，確認有實際變更後
    /// 才檢查保管庫可見性（S09）並推送；不是 Private、遠端同時前進或連線中斷各有對應的結果，都不視為錯誤。
    pub(crate) fn publish_trust_changes(
        &self,
        ctx: &TrustCtx,
        head: Option<&str>,
        files: &[(StoragePath, Vec<u8>)],
        remove: &[StoragePath],
    ) -> Res<Published> {
        if files.is_empty() && remove.is_empty() {
            return Ok(Published::Nothing);
        }
        let prepared = match ctx.storage.prepare_changes(head, files, remove) {
            Ok(p) => p,
            Err(StorageError::NoChange) => return Ok(Published::Nothing),
            Err(e) => return Err(fail(e)),
        };
        match self.ensure_storage_private() {
            Ok(()) => {}
            Err(ServiceError::StorageNotPrivate(why)) => return Ok(Published::NotPrivate(why)),
            Err(e) => return Err(e),
        }
        match ctx.storage.publish_prepared(&prepared) {
            Ok(PublishOutcome::Published { .. }) => Ok(Published::Done),
            Ok(PublishOutcome::Rejected { .. }) => Ok(Published::Raced(
                "保管庫同時有其他更新，下次同步時再發布".to_string(),
            )),
            Err(e) if e.is_unreachable() => Ok(Published::Offline(
                "連不上保管庫，下次同步時再發布".to_string(),
            )),
            Err(e) => Err(fail(e)),
        }
    }

    /// 立即同步信任名單（連網）；需要時發布本機的信任清單檔。
    pub fn trust_sync(&self) -> Res<TrustSyncReport> {
        let _lock = self.lock()?;
        self.trust_sync_locked(true, true)
    }

    /// 同 [`Self::trust_sync`]，呼叫端須已持有鎖。`force` 為假時，距上次同步不到
    /// [`Self::with_trust_sync_interval`] 設定的間隔即略過（不連網）。`may_publish` 為假時只匯入：
    /// 有內容待發布則記為延後（讀取類動作不發布、不檢查保管庫可見性）。
    pub(crate) fn trust_sync_locked(&self, force: bool, may_publish: bool) -> Res<TrustSyncReport> {
        let Some(ctx) = self.trust_ctx()? else {
            return Ok(TrustSyncReport::not_run("尚未設定保管庫"));
        };
        // 以邀請碼加入後殘留的暫存（啟用完成、清除前中斷）：已正式啟用就不再需要，這裡補清（r2 審查 F2）
        if let Ok(Some(left)) = ctx.ks.join_pending() {
            if left.device.device_id() == ctx.me.device_id() {
                let _ = ctx.ks.join_clear();
            }
        }
        // 只有本機一台、也沒有待整理的邀請：沒有可採用的清單，也沒有要發布的內容，不必連網
        // 曾發布過信任清單檔者不算：那份檔案還要反映之後的撤銷（r1 審查 R3）
        let alone = ctx.ks.load_trust().map_err(fail)?.devices.len() <= 1
            && ctx.ks.invites().map_err(fail)?.is_empty()
            && ctx.j.meta(META_PUBLISHED).map_err(fail)?.is_none();
        if alone {
            return Ok(TrustSyncReport::not_run("只有本機一台裝置"));
        }
        let now = now_secs();
        if !force {
            let last = ctx
                .j
                .meta(META_LAST_SYNC)
                .map_err(fail)?
                .and_then(|v| v.parse::<u64>().ok());
            if last.is_some_and(|l| now.saturating_sub(l) < self.trust_sync_interval) {
                return Ok(TrustSyncReport::not_run("剛同步過"));
            }
        }
        let mut report = TrustSyncReport::default();
        // 收尾時才撤銷的裝置（邀請包剛確定刪除）：本機的信任清單檔要再發布一次，讓其他裝置得知撤銷。
        // 再發布一律從取得 head 開始重走完整的一輪（匯入 → 整理 → 發布）：只重發本機的清單而不匯入，
        // 會在沒看過這段期間其他裝置清單的情況下發布並放行（r3 審查 G2）
        let mut round = 0;
        loop {
            round += 1;
            match self.trust_sync_round(&ctx, now, may_publish, &mut report)? {
                Round::Settled => break,
                Round::Offline if round == 1 => return Ok(TrustSyncReport::not_run(OFFLINE)),
                Round::Offline => {
                    report.publish_deferred = Some("連不上保管庫，下次同步時再發布".to_string());
                    report.lost_connection = true;
                    break;
                }
                Round::Again if round < SYNC_ROUNDS => {}
                Round::Again => {
                    report.publish_deferred =
                        Some("本機的信任清單仍有變更待發布，下次同步時再發布".to_string());
                    report.remote_moved = true;
                    break;
                }
            }
        }
        // 每一輪都可能回報同一個「簽署者尚未受信任」的檔案（這類不記錄為已處理）
        let mut seen = vec![];
        report.ignored.retain(|i| {
            let first = !seen.contains(i);
            if first {
                seen.push(i.clone());
            }
            first
        });
        ctx.j
            .set_meta(META_LAST_SYNC, &now.to_string())
            .map_err(fail)?;
        Ok(report)
    }

    /// 信任名單同步的一輪：取得 head → 匯入 → 整理邀請 → 發布。發布成功後的收尾撤銷了裝置時回
    /// [`Round::Again`]，由呼叫端再走一輪。
    fn trust_sync_round(
        &self,
        ctx: &TrustCtx,
        now: u64,
        may_publish: bool,
        report: &mut TrustSyncReport,
    ) -> Res<Round> {
        let head = match ctx.storage.fetch_head() {
            Ok(h) => h,
            Err(e) if e.is_unreachable() => return Ok(Round::Offline),
            Err(e) => return Err(fail(e)),
        };
        report.ran = true;
        let entries = match &head {
            Some(h) => ctx.storage.list(h).map_err(fail)?,
            None => vec![],
        };
        let own_path = StoragePath::trust(ctx.me.device_id()).map_err(fail)?;
        if entries.iter().any(|e| e.path == own_path) {
            ctx.j.set_meta(META_PUBLISHED, "1").map_err(fail)?;
        }
        if let Some(h) = &head {
            ctx.import_trust_files(h, &entries, report)?;
        }
        let mut remove = vec![];
        let mut after = AfterPublish::default();
        ctx.tidy_invites(
            head.as_deref(),
            &entries,
            now,
            report,
            &mut remove,
            &mut after,
        )?;
        if let Some(e) = self.tidy_fault() {
            return Err(ServiceError::Failed(e));
        }
        let mut files = vec![];
        if let Some(f) = ctx.own_trust_update(head.as_deref(), &entries, now)? {
            files.push(f);
        }
        let outcome = if may_publish || (files.is_empty() && remove.is_empty()) {
            self.publish_trust_changes(ctx, head.as_deref(), &files, &remove)?
        } else {
            Published::Deferred("待下次發布類操作或手動同步時發布".to_string())
        };
        let again = match outcome {
            Published::Done => {
                if !files.is_empty() {
                    report.published = true;
                    // 保管庫已收到：先設記號再記帳，記帳失敗也不會漏報（r3 審查 G4）
                    self.trust_published
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    ctx.j.set_meta(META_PUBLISHED, "1").map_err(fail)?;
                }
                ctx.finish(after, report)?
            }
            Published::Nothing => ctx.finish(after, report)?,
            other => {
                Self::note_unpublished(other, report);
                false
            }
        };
        Ok(if again { Round::Again } else { Round::Settled })
    }

    /// 把「未能發布」的結果記入報告。
    fn note_unpublished(outcome: Published, report: &mut TrustSyncReport) {
        match outcome {
            Published::Done | Published::Nothing => {}
            Published::Deferred(why) => report.publish_deferred = Some(why),
            Published::Raced(why) => {
                report.publish_deferred = Some(why);
                report.remote_moved = true;
            }
            Published::Offline(why) => {
                report.publish_deferred = Some(why);
                report.lost_connection = true;
            }
            Published::NotPrivate(why) => {
                report.publish_deferred = Some(format!("保管庫未確認為 Private：{why}"));
                report.not_private = Some(why);
            }
        }
    }

    /// 連網操作開始前的自動同步：任何失敗都不影響後續操作（真正的保管庫問題會由操作本身回報）。
    /// 失敗原因留在 journal 供診斷，成功即清除。
    pub(crate) fn trust_sync_quiet(&self, force: bool, may_publish: bool) {
        let result = self.trust_sync_locked(force, may_publish);
        if let Ok(j) = self.journal() {
            let _ = match &result {
                Ok(_) => j.delete_meta(META_LAST_ERROR),
                Err(e) => j.set_meta(META_LAST_ERROR, &e.to_string()),
            };
        }
    }

    /// 最近一次自動同步失敗的原因；上次成功（或從未失敗）為 `None`。只讀，不取鎖。
    pub fn trust_sync_last_error(&self) -> Res<Option<String>> {
        self.journal()?.meta(META_LAST_ERROR).map_err(fail)
    }

    /// 經 `device_id` 簽署的信任清單檔才被本機認得、且目前仍可信的裝置與復原金鑰（只讀，不取鎖）。
    ///
    /// **這份清單不保證完整**（r2 審查 F3）：只記錄「本機第一次是從哪一台的清單得知」。同一台裝置若先經
    /// 別台的清單轉述、或在本機加入時由邀請包一併帶入，就不會記在原始引入者名下；空清單不代表它從未引入
    /// 其他裝置。
    ///
    /// 撤銷**不連帶**（r1 審查 R3，老爺 2026-12-09 裁決）：A 邀請 B、B 邀請 C，日後撤銷 B 並不會移除 C。
    /// 撤銷時以此列出「它曾引入誰」，由使用者決定是否一併撤銷。
    pub fn devices_introduced_by(&self, device_id: &str) -> Res<Vec<String>> {
        let trust = self.keys().load_trust().map_err(fail)?;
        let mut out: Vec<String> = vec![];
        for e in self.journal()?.trust_events(false).map_err(fail)? {
            let introduced = matches!(
                e.kind,
                TrustEventKind::DeviceAdded | TrustEventKind::RecoveryAdded
            ) && e.source_device_id.as_deref() == Some(device_id);
            let still_trusted = trust
                .devices
                .iter()
                .chain(trust.recovery.iter())
                .any(|d| d.device_id == e.device_id);
            if introduced && still_trusted && !out.contains(&e.device_id) {
                out.push(e.device_id);
            }
        }
        Ok(out)
    }

    /// 尚未確認的信任變動通知（舊到新）。只讀，不取鎖。
    pub fn trust_notices(&self) -> Res<Vec<TrustEvent>> {
        self.journal()?.trust_events(true).map_err(fail)
    }

    /// 把編號到 `up_to_event_id` 為止的通知標為已確認；回傳筆數。
    pub fn trust_notices_ack(&self, up_to_event_id: i64) -> Res<usize> {
        let _lock = self.lock()?;
        self.journal()?
            .acknowledge_trust_events(up_to_event_id)
            .map_err(fail)
    }
}
