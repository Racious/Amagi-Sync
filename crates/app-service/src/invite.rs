//! 邀請碼加入新裝置（D21）。
//!
//! - **邀請**（[`Service::invite`]，在已加入的電腦上）：替新裝置產生金鑰並加入可信清單、輪替本機全部專案
//!   （讓新裝置解得開）、把「新裝置金鑰＋簽署過的信任清單與各專案錨點」以邀請碼加密成邀請包，連同本機的
//!   信任清單檔以單一 commit 發布到保管庫，回傳邀請碼（只出現這一次）。
//!   發布確認前，新裝置金鑰與邀請碼暫存在本機（DPAPI）；中途失敗再執行一次會沿用同一把金鑰與同一組邀請碼。
//! - **加入**（[`Service::join`]，在全新的電腦上）分三段（r1 審查 R1／R2）：
//!   1. **檢查**：以保管庫位址＋邀請碼取得邀請包，完成全部驗證（解密、到期、簽章、清單列有新裝置、
//!      保管庫位址相符、信任合併、錨點）。這一段不寫入任何設定；失敗就不留痕跡。
//!   2. **領取**：以讀到邀請包的那個 head 為條件，在同一個 commit 內刪除邀請包並發布新裝置自己簽署的信任清單檔。
//!      同一組邀請碼被兩台電腦同時輸入時，只有一台的領取會成功。領取完成前，取得的內容只放在受保護的
//!      加入紀錄（`join.dpapi`）裡，資料目錄仍是「未初始化」。
//!   3. **啟用**：領取確認後才寫入金鑰、可信清單、保管庫登記與錨點，設定檔最後寫。
//!
//!   領取因離線等原因未完成時回報「尚未完成」，以同一組邀請碼再執行一次即可接續（不必再解一次邀請包）；
//!   啟用中途失敗亦同。
//! - **取消**（[`Service::invite_cancel`]）：先記下「待取消」，再由信任同步在保管庫刪除邀請包；刪除成功後才撤銷
//!   替該邀請產生的裝置（r2 審查 F1）。新電腦若已搶先加入，改回報「已被使用」。連不上保管庫時只登記，
//!   連上後自動完成。
//!
//! 邀請包的可信來源是邀請碼本身：只有持有邀請碼的人能產生或解開它，因此加入時直接採信包內信任清單的
//! 簽署者，不再另行核對指紋。邀請碼須以保管庫以外的管道交給新電腦，且等同新裝置的金鑰，請勿外流——
//! 保管庫的 Git 歷史留有邀請包密文，邀請碼即使用過或過期，仍須視同該裝置的金鑰保管。

use std::path::{Path, PathBuf};

use amagi_crypto::{
    encrypt_bytes, open_invite, open_trust_bundle, seal_invite, seal_trust_bundle, InviteCode,
    TrustBundlePayload, VerifiedTrustBundle, TRUST_BUNDLE_VERSION,
};
use amagi_git_adapter::{validate_remote_url, ConfigPolicy, Git, GitExe};
use amagi_journal::{Journal, TrustAnchor, TrustEventKind};
use amagi_keystore::{KeyStore, PendingJoin, TrustConfig};
use amagi_storage_git::{GitStorage, PublishOutcome, StoragePath, StorageProvider};
use serde::Serialize;
use zeroize::Zeroizing;

use crate::trust_sync::{TrustCtx, OFFLINE};
use crate::{fail, msg, now_secs, BatchEvent, BatchResult, Config, Res, Service, ServiceError};

/// 邀請有效期（秒）：7 天。
pub const INVITE_TTL_SECS: u64 = 7 * 24 * 60 * 60;
/// 發布邀請、領取邀請或發布前同步時，遠端同時前進的重試次數。
pub(crate) const PUBLISH_ATTEMPTS: usize = 3;
/// 送出領取後，保管庫仍停在送出時的版本時，要等多久才確定那次發布不會再生效（秒；r3 審查 G1）。
/// 一次 Git 推送不會在中斷後隔這麼久才完成；不設上限的話，保管庫長期沒有其他更新時紀錄會永遠卡住。
pub const CLAIM_SETTLE_SECS: u64 = 10 * 60;

/// 上一次送出的領取是否還可能在保管庫生效（r3 審查 G1）。呼叫端已確認這台的清單檔目前不在保管庫。
///
/// 那次發布以送出時的保管庫版本為條件：保管庫已不是那個版本（前進或清空），它就不可能再成功；
/// 仍是那個版本時，送出未滿 [`CLAIM_SETTLE_SECS`] 都視為可能還在路上。沒有記下版本與時間的舊紀錄
/// 無從判斷，比照先前的做法視為不會再生效。
fn claim_may_land(rec: &PendingJoin, head: Option<&str>, now: u64) -> bool {
    if !rec.attempted || rec.claimed {
        return false;
    }
    match (rec.attempt_head.as_deref(), head, rec.attempted_at) {
        (Some(sent), Some(h), Some(at)) if sent == h => now.saturating_sub(at) < CLAIM_SETTLE_SECS,
        _ => false,
    }
}

fn claim_unsettled(rec: &PendingJoin, now: u64) -> String {
    let left = rec
        .attempted_at
        .map(|at| CLAIM_SETTLE_SECS.saturating_sub(now.saturating_sub(at)))
        .unwrap_or(0);
    format!(
        "上一次送出的領取結果尚未確定（保管庫還停在送出時的版本），約 {} 分鐘後再試",
        left.div_ceil(60).max(1)
    )
}

/// 邀請建立結果。邀請碼只在此出現一次，本機不再保存；刻意不實作 `Serialize`／`Debug`。
pub struct InviteCreated {
    /// 顯示用邀請碼（`XXXXX-XXXXX-XXXXX-XXXXX-XXXXX`）
    pub code: Zeroizing<String>,
    pub invite_id: String,
    /// 替新裝置產生的裝置 ID 與指紋
    pub device_id: String,
    pub fingerprint: String,
    /// Unix 秒
    pub expires_at: u64,
    /// 新電腦加入時要輸入的保管庫位址
    pub storage_url: String,
    /// 逐專案的輪替結果（未能輪替的專案，新裝置暫時解不開）
    pub rotation: BatchResult,
}

/// 本機發出、尚未結束的邀請。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InviteInfo {
    pub invite_id: String,
    pub device_id: String,
    pub fingerprint: String,
    /// Unix 秒
    pub created_at: u64,
    /// Unix 秒
    pub expires_at: u64,
    /// 是否已確認發布到保管庫（否：上次邀請中途失敗，再執行一次邀請即可接續）
    pub published: bool,
    /// 已要求取消、尚待在保管庫完成（連上保管庫後自動完成；完成前該裝置尚未撤銷）
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cancel_requested: bool,
}

/// 取消邀請的結果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InviteCancelled {
    pub device_id: String,
    /// 取消尚未完成的原因（離線、保管庫未確認為 Private、同步出錯等）。取消已登記，之後的同步會自動完成；
    /// **完成前該裝置尚未撤銷**（要等邀請包確定刪除，才能確認新電腦沒有搶先加入）。`None` 表示已完成：
    /// 邀請包已不在保管庫，替它產生的裝置已在本機撤銷。
    pub pending: Option<String>,
    /// 已完成取消，但還無法確認這筆撤銷已發布給其他電腦的原因（連線中斷、保管庫同時有其他更新、同步出錯等；
    /// 同步出錯時可能其實已發布，只是之後的記錄失敗）。之後的同步會再核對並發布。`None` 表示已發布，
    /// 或不需要通知（r3 審查 G4、r4 審查 H3）。取消未完成時恆為 `None`。
    pub unannounced: Option<String>,
    /// 回傳當下，替邀請產生的裝置是否已在本機撤銷。取消未完成時通常為 `false`，但裝置可能已另行撤銷
    /// （手動撤銷、或收尾時撤銷成功而移除邀請紀錄失敗；r4 審查 H3）。`pending` 只代表本機的邀請紀錄
    /// 還在、收尾尚未確認，不代表邀請包一定還在保管庫（r5 審查 I2）。
    pub revoked: bool,
    /// 這次取消途中是否另外發布了本機的信任清單檔。取消未完成且裝置尚未撤銷時，那份清單還不含這筆取消；
    /// 已撤銷時是否含撤銷，看發布與撤銷的先後，這裡不斷言（r5 審查 I2）
    pub trust_published: bool,
}

/// 加入結果。回傳即表示已在保管庫完成領取並正式啟用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Joined {
    pub device_id: String,
    pub fingerprint: String,
    /// 發出邀請的裝置
    pub inviter_device_id: String,
    pub inviter_fingerprint: String,
    /// 加入後本機信任的裝置數（含自己）
    pub devices: usize,
    /// 寫入的專案信任錨點數
    pub anchors_written: usize,
    pub git_path: PathBuf,
    pub data_dir: PathBuf,
}

/// 一筆「曾送出領取、結果未確認」的加入，向保管庫核對後的狀態。
enum ClaimState {
    Claimed,
    NotClaimed,
    /// 目前無法確認；附原因
    Unknown(String),
}

/// 領取邀請的結果。
enum Claim {
    /// 已確認領取：保管庫裡的信任清單檔就是本機發布的那一份
    Done,
    /// 這次加入確定作廢（邀請已被別人領取、已取消或已過期）；附原因
    Lost(String),
    /// 尚未完成（離線、保管庫未確認為 Private、結果不明等）；附原因。之後可接續
    NotYet(String),
}

fn only_me(me: &amagi_crypto::DevicePublic) -> TrustConfig {
    TrustConfig {
        devices: vec![me.clone()],
        recovery: vec![],
        revoked: vec![],
    }
}

fn anchors_of(bundle: &VerifiedTrustBundle) -> Vec<TrustAnchor> {
    let b = bundle.payload();
    b.projects
        .iter()
        .map(|p| TrustAnchor {
            project_id: p.project_id.clone(),
            generation: p.generation,
            manifest_digest: p.manifest_digest.clone(),
            storage_head: p.storage_head.clone(),
            branches: p.branches.clone(),
            tags: p.tags.clone(),
            signer_device_id: b.signer.device_id.clone(),
        })
        .collect()
}

impl Service {
    /// 本機發出、尚未結束的邀請（只讀，不連網、不取鎖）。
    pub fn invites(&self) -> Res<Vec<InviteInfo>> {
        Ok(self
            .keys()
            .invites()
            .map_err(fail)?
            .into_iter()
            .map(|r| InviteInfo {
                fingerprint: r.device.fingerprint(),
                invite_id: r.invite_id,
                device_id: r.device.device_id,
                created_at: r.created_at,
                expires_at: r.expires_at,
                published: r.published,
                cancel_requested: r.cancel_requested,
            })
            .collect())
    }

    /// 建立邀請（連網；會發布）。流程見模組說明。`allow_dirty` 與輪替相同：工作區有未提交變更時是否仍輪替
    /// （只同步已提交內容）。每個專案輪替開始與結束各呼叫一次 `on_event`。
    ///
    /// 個別專案輪替被拒或失敗**不中止**邀請：結果列在 [`InviteCreated::rotation`]，新裝置加入後暫時
    /// 解不開那些專案，待原因排除並再次輪替或 Push 即可。
    pub fn invite(
        &self,
        allow_dirty: bool,
        on_event: &mut dyn FnMut(&BatchEvent),
    ) -> Res<InviteCreated> {
        let _lock = self.lock()?;
        self.ensure_storage_private()?;
        let storage_url = self.storage_info()?.url;
        // 先同步：取得其他裝置的清單，並整理先前已被領取、逾期或已取消的邀請。與 Push 相同的把關——
        // 同步出錯、連不上、非 Private，或保管庫持續有其他更新而無法確認名單為最新時，不輪替、不建立邀請
        // （r3 審查 G2）
        self.trust_sync_gate("本次不建立邀請", "本次不建立邀請")?;
        let now = now_secs();
        let pending = self
            .keys()
            .invite_begin(now, now + INVITE_TTL_SECS)
            .map_err(fail)?;
        // 輪替全部專案：之後的完整 checkpoint 才會加密給新裝置
        let rotation = self.rotate_locked(&[], allow_dirty, on_event)?;
        // 輪替後才匯出：錨點反映輪替後的最新一代
        let export = self.trust_export_locked()?;
        let cipher = seal_invite(
            &pending.code,
            &pending.device,
            &export.bytes,
            pending.record.created_at,
            pending.record.expires_at,
        )
        .map_err(fail)?;
        let ctx = self.trust_ctx()?.ok_or_else(|| msg("尚未設定保管庫"))?;
        let files = vec![
            (
                StoragePath::invite(&pending.record.invite_id).map_err(fail)?,
                cipher,
            ),
            ctx.seal_own_trust(now)?,
        ];
        self.publish_invite(&ctx, &files)?;
        self.keys()
            .invite_confirm(&pending.record.invite_id)
            .map_err(fail)?;
        Ok(InviteCreated {
            code: pending.code.display(),
            invite_id: pending.record.invite_id,
            fingerprint: pending.record.device.fingerprint(),
            device_id: pending.record.device.device_id,
            expires_at: pending.record.expires_at,
            storage_url,
            rotation,
        })
    }

    /// 以單一 commit 發布邀請包與本機的信任清單檔；遠端同時前進時重新取得 head 再試。
    /// 每次發布前都重新確認保管庫為 Private（r1 審查 R4）：前面的輪替可能已花去數分鐘，
    /// 入口那次檢查的結果不能一路沿用。
    fn publish_invite(&self, ctx: &TrustCtx, files: &[(StoragePath, Vec<u8>)]) -> Res<()> {
        for _ in 0..PUBLISH_ATTEMPTS {
            self.ensure_storage_private()?;
            let head = ctx.storage.fetch_head().map_err(fail)?;
            let prepared = ctx
                .storage
                .prepare_changes(head.as_deref(), files, &[])
                .map_err(fail)?;
            match ctx.storage.publish_prepared(&prepared).map_err(fail)? {
                PublishOutcome::Published { .. } => return Ok(()),
                PublishOutcome::Rejected { .. } => continue,
            }
        }
        Err(ServiceError::Failed(
            "保管庫持續有其他更新，邀請未能發布；請再執行一次（會沿用同一組邀請碼）".to_string(),
        ))
    }

    /// 取消邀請：`id` 可為邀請檔識別碼或替該邀請產生的裝置 ID。
    ///
    /// 取消不能撤銷一台已經加入的電腦（r1 審查 R1、r2 審查 F1），因此分兩步：
    /// 1. 先在本機記下「待取消」；
    /// 2. 同步：邀請已被領取 → 回報「已被使用」，要移除請明確撤銷該裝置；邀請包還在 → 以當下的保管庫狀態為
    ///    條件發布「刪除邀請包」，**成功後才撤銷**替該邀請產生的裝置並發布更新後的信任清單檔。新電腦若在這之間
    ///    搶先領取，刪除會被拒，重新同步後同樣回報「已被使用」。
    ///
    /// 連不上保管庫（或保管庫未確認為 Private 等）時第 2 步無法完成：取消維持「已登記」，回傳 `pending` 說明原因，
    /// 之後的同步會自動完成。這段期間該裝置尚未撤銷——離線時的本機撤銷本來就傳不到其他電腦，而發布類操作
    /// 開始前一定先同步，屆時取消會先生效。要不論是否已加入都立即封鎖，請改用撤銷裝置。
    pub fn invite_cancel(&self, id: &str) -> Res<InviteCancelled> {
        let _lock = self.lock()?;
        let ks = self.keys();
        let rec = ks
            .invites()
            .map_err(fail)?
            .into_iter()
            .find(|r| r.invite_id == id || r.device.device_id == id)
            .ok_or_else(|| msg("找不到這筆邀請"))?;
        let device_id = rec.device.device_id.clone();
        ks.invite_request_cancel(&rec.invite_id).map_err(fail)?;
        self.begin_publishing();
        let is_revoked = || -> Res<bool> {
            Ok(ks
                .load_trust()
                .map_err(fail)?
                .revoked
                .iter()
                .any(|d| d.device_id == device_id))
        };
        // 已被領取：無法取消。裝置已在本機撤銷（手動撤銷在先）時不再要求撤銷（r5 審查 I2）
        let used = |revoked: bool| {
            if revoked {
                msg(&format!(
                    "這筆邀請已被新電腦使用，無法取消；替它產生的裝置 {device_id} 已在本機撤銷，不需再撤銷（建議執行輪替）"
                ))
            } else {
                msg("這筆邀請已被新電腦使用，無法取消；若要移除那台電腦，請撤銷該裝置")
            }
        };
        // 邀請紀錄已結案時，是被領取還是被取消，以 journal 的結案事件為準：同步若在整理完邀請之後才出錯，
        // 這次的回傳（含 `invites_used`）會隨錯誤遺失，不能只憑「紀錄不在且已撤銷」就說成已取消（r5 審查 I2）
        let closed_as_used = || -> Res<bool> {
            let events = self.journal()?.trust_events(false).map_err(fail)?;
            Ok(events
                .iter()
                .rev()
                .find(|e| {
                    e.device_id == device_id
                        && matches!(
                            e.kind,
                            TrustEventKind::InviteUsed
                                | TrustEventKind::InviteCancelled
                                | TrustEventKind::InviteExpired
                        )
                })
                .is_some_and(|e| e.kind == TrustEventKind::InviteUsed))
        };
        let mut pending = None;
        let mut unannounced = None;
        let mut revoked = false;
        for _ in 0..PUBLISH_ATTEMPTS {
            // 同步出錯時，本機可能已做了一部分（邀請包已刪、甚至已撤銷）：一律以本機現況判斷做到哪裡，
            // 不以「出錯」概括成「尚未撤銷」（r3 審查 G4）
            let (r, err) = match self.trust_sync_locked(true, true) {
                Ok(r) => (Some(r), None),
                Err(e) => (None, Some(e.to_string())),
            };
            if r.as_ref()
                .is_some_and(|r| r.invites_used.contains(&device_id))
            {
                return Err(used(is_revoked()?));
            }
            let moved = r.as_ref().is_some_and(|r| r.remote_moved);
            let still_listed = ks
                .invites()
                .map_err(fail)?
                .iter()
                .any(|x| x.invite_id == rec.invite_id);
            // 每條路徑都以本機現況回報撤銷與否（r4 審查 H3）
            revoked = is_revoked()?;
            if still_listed {
                // 尚未完成：邀請包還沒確定刪除。裝置通常尚未撤銷，但可能已另行撤銷
                pending = Some(match (&r, err) {
                    (_, Some(e)) => e,
                    (Some(r), None) => r
                        .publish_deferred
                        .clone()
                        .or(r.not_run_reason.clone())
                        .unwrap_or_else(|| "保管庫尚未更新".to_string()),
                    (None, None) => unreachable!(),
                });
                unannounced = None;
            } else {
                // 已結案：結案而裝置仍可信，只會是被新電腦領取；已撤銷者也要看結案事件（r5 審查 I2）
                if !revoked || closed_as_used()? {
                    return Err(used(revoked));
                }
                pending = None;
                // 已撤銷；撤銷是否已發布給其他電腦，看這次同步最後有沒有待發布的內容。同步出錯時可能
                // 已發布、只是之後的記錄失敗：說「無法確認」，不說成未發布（r4 審查 H3）
                unannounced = match (&r, err) {
                    (_, Some(e)) => Some(format!("同步途中發生錯誤，無法確認是否已發布：{e}")),
                    (Some(r), None) => r.publish_deferred.clone(),
                    (None, None) => unreachable!(),
                };
                if unannounced.is_none() {
                    break;
                }
            }
            // 保管庫同時有其他更新（可能正是新電腦的領取）：重新同步再判定
            if !moved {
                break;
            }
        }
        Ok(InviteCancelled {
            device_id,
            pending,
            unannounced,
            revoked,
            trust_published: self.take_trust_published(),
        })
    }

    /// 以邀請碼加入（連網；會發布）。`storage_url` 為保管庫位址，`code` 為邀請碼；`git` 省略時自動尋找。
    /// 三段流程與接續方式見模組說明。回傳 `Ok` 即已完成領取並啟用。
    pub fn join(&self, storage_url: &str, code: &str, git: Option<PathBuf>) -> Res<Joined> {
        // 先檢查輸入：格式不對就不碰任何東西
        let code = InviteCode::parse(code).map_err(fail)?;
        let storage_url = storage_url.trim();
        validate_remote_url(storage_url).map_err(fail)?;
        std::fs::create_dir_all(&self.dir).map_err(fail)?;
        let _lock = self.lock()?;
        if self.config_path().exists() {
            return Err(msg("此資料目錄已初始化；邀請碼只能用在全新的資料目錄"));
        }
        let ks = self.keys();
        let invite_id = code.invite_id();
        let exe = match git {
            Some(p) => GitExe::at(p),
            None => GitExe::discover(),
        }
        .map_err(fail)?;
        for d in [self.tmp(), self.no_hooks(), self.dir.join("mirrors")] {
            std::fs::create_dir_all(d).map_err(fail)?;
        }
        // 上一次未完成的加入：同一組邀請碼與位址就接續；否則先確認它可以丟棄（見 drop_unfinished_join）
        let resumed = match ks.join_pending().map_err(fail)? {
            Some(r) if r.invite_id == invite_id && r.storage_url == storage_url => Some(r),
            Some(r) => {
                self.drop_unfinished_join(&exe, r)?;
                None
            }
            None => None,
        };
        if resumed.is_none() && ks.is_initialized() {
            return Err(msg(
                "此資料目錄已有另一台裝置的金鑰；邀請碼只能用在全新的資料目錄",
            ));
        }
        let now = now_secs();
        let mut rec = match resumed {
            Some(r) => r,
            None => {
                // 第一段：檢查。全部通過才留下加入紀錄；失敗則清掉這次建立的鏡像
                let (storage_id, mirror, registered) = self.join_storage(storage_url, None)?;
                let staged = self
                    .stage_join(&exe, &mirror, storage_url, &code, &storage_id, now)
                    .and_then(|r| ks.join_save(&r).map_err(fail).map(|()| r));
                match staged {
                    Ok(r) => r,
                    Err(e) => {
                        // 檢查沒過，或加入紀錄寫不進去：這次建立的鏡像一併清掉
                        if !registered {
                            let _ = std::fs::remove_dir_all(&mirror);
                        }
                        return Err(e);
                    }
                }
            }
        };
        // 第二段：領取
        if !rec.claimed {
            match self.claim_invite(&exe, &mut rec)? {
                Claim::Done => {
                    rec.claimed = true;
                    ks.join_save(&rec).map_err(fail)?;
                }
                Claim::Lost(why) => {
                    self.discard_join(&rec)?;
                    return Err(ServiceError::Failed(format!(
                        "無法加入：{why}。這台電腦未做任何設定；請向發出邀請的電腦重新索取邀請碼"
                    )));
                }
                Claim::NotYet(why) => {
                    return Err(ServiceError::Failed(format!(
                        "已取得邀請，但尚未完成加入：{why}。這台電腦還不能使用；排除原因後，請以同一組邀請碼再執行一次"
                    )));
                }
            }
        }
        // 第三段：啟用
        self.activate_join(&exe, &rec)
    }

    /// 這次加入要用的保管庫登記 ID 與鏡像位置。資料庫裡已有同一位址的登記（先前中斷所留）就沿用，
    /// 否則用 `preferred`（接續時為加入紀錄所記）或新的 ID。第三個值表示是否沿用既有登記。
    fn join_storage(
        &self,
        storage_url: &str,
        preferred: Option<&str>,
    ) -> Res<(String, PathBuf, bool)> {
        if self.db().exists() {
            let j = Journal::open(&self.db()).map_err(fail)?;
            if let Some(row) = j.storage_by_url(storage_url).map_err(fail)? {
                return Ok((row.storage_id, PathBuf::from(row.mirror_path), true));
            }
        }
        let id = preferred
            .map(str::to_string)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let mirror = self.mirror(&id);
        Ok((id, mirror, false))
    }

    /// 作廢一筆尚未啟用的加入：刪除這次建立的鏡像與加入紀錄。鏡像只是保管庫密文的本機副本，刪不掉不影響
    /// 正確性，故不因此失敗；加入紀錄含金鑰，最後才刪且必須成功。
    pub(crate) fn discard_join(&self, rec: &PendingJoin) -> Res<()> {
        let (_, mirror, registered) = self.join_storage(&rec.storage_url, Some(&rec.storage_id))?;
        if !registered {
            let _ = std::fs::remove_dir_all(&mirror);
        }
        self.keys().join_clear().map_err(fail)
    }

    /// 使用者改走別的流程（另一組邀請碼、另一個位址，或改做第一台電腦設定）時，處理資料目錄裡那筆未完成的加入。
    ///
    /// - 已領取：不可丟（那把金鑰已被其他裝置信任），回錯並請使用者以原本的邀請碼接續。
    /// - 曾送出領取、結果未確認（r2 審查 F2）：先向保管庫核對。其實已領取 → 改記為已領取並回同樣的錯；
    ///   確認沒有領取 → 作廢；目前無法確認 → 保留紀錄並回錯，不可在不知道結果的情況下丟掉唯一的續做依據。
    /// - 從未送出領取：直接作廢。
    pub(crate) fn drop_unfinished_join(&self, exe: &GitExe, mut rec: PendingJoin) -> Res<()> {
        if !rec.claimed && rec.attempted {
            match self.claim_state(exe, &rec)? {
                ClaimState::Claimed => {
                    rec.claimed = true;
                    self.keys().join_save(&rec).map_err(fail)?;
                }
                ClaimState::NotClaimed => {}
                ClaimState::Unknown(why) => {
                    return Err(ServiceError::Failed(format!(
                        "此資料目錄有一筆結果尚未確認的加入，目前無法向保管庫確認（{why}）；請稍後再試，或以原本的邀請碼與保管庫位址再執行一次"
                    )))
                }
            }
        }
        if rec.claimed {
            return Err(msg(
                "此資料目錄有一筆已領取、尚未完成的加入；請以原本的邀請碼與保管庫位址再執行一次",
            ));
        }
        self.discard_join(&rec)
    }

    /// 向保管庫核對一筆加入的領取結果（只讀）：保管庫裡這台裝置的信任清單檔就是本機準備發布的那一份，
    /// 即為已領取。
    fn claim_state(&self, exe: &GitExe, rec: &PendingJoin) -> Res<ClaimState> {
        let (_, mirror, _) = self.join_storage(&rec.storage_url, Some(&rec.storage_id))?;
        let storage = match GitStorage::open(
            Git::new(exe.clone(), ConfigPolicy::Inherit),
            &mirror,
            &rec.storage_url,
        ) {
            Ok(s) => s,
            Err(e) => return Ok(ClaimState::Unknown(e.to_string())),
        };
        let now = now_secs();
        // 這台的清單檔不在（或是別人的）時：上一次送出的領取若還可能生效，就還不能說「沒有領取」（r3 審查 G1）
        let absent = |head: Option<&str>| {
            if claim_may_land(rec, head, now) {
                ClaimState::Unknown(claim_unsettled(rec, now))
            } else {
                ClaimState::NotClaimed
            }
        };
        let head = match storage.fetch_head() {
            Ok(Some(h)) => h,
            Ok(None) => return Ok(absent(None)),
            Err(e) if e.is_unreachable() => return Ok(ClaimState::Unknown(OFFLINE.to_string())),
            Err(e) => return Ok(ClaimState::Unknown(e.to_string())),
        };
        let own_path = StoragePath::trust(rec.device.device_id()).map_err(fail)?;
        Ok(match storage.read(&head, &own_path) {
            Ok(Some(b)) if b == rec.claim => ClaimState::Claimed,
            Ok(Some(_)) => ClaimState::NotClaimed,
            Ok(None) => absent(Some(&head)),
            Err(e) => ClaimState::Unknown(e.to_string()),
        })
    }

    /// 第一段：取得並驗證邀請包，算好加入後的可信清單與要發布的信任清單檔。**不寫入任何設定。**
    fn stage_join(
        &self,
        exe: &GitExe,
        mirror: &Path,
        storage_url: &str,
        code: &InviteCode,
        storage_id: &str,
        now: u64,
    ) -> Res<PendingJoin> {
        let git = Git::new(exe.clone(), ConfigPolicy::Inherit);
        let storage = GitStorage::open(git, mirror, storage_url).map_err(fail)?;
        let not_found =
            || msg("保管庫裡找不到這組邀請碼對應的邀請：可能已被使用或取消，或保管庫位址不對");
        let head = storage.fetch_head().map_err(fail)?.ok_or_else(not_found)?;
        let path = StoragePath::invite(&code.invite_id()).map_err(fail)?;
        let cipher = storage
            .read(&head, &path)
            .map_err(fail)?
            .ok_or_else(not_found)?;
        let opened = open_invite(code, &cipher, now).map_err(fail)?;
        let bundle = open_trust_bundle(&opened.trust_bundle).map_err(fail)?;
        let b = bundle.payload();
        let me = opened.device.public();
        if !b.devices.contains(&me) || b.revoked.iter().any(|d| d.device_id == me.device_id) {
            return Err(msg("邀請包內容不一致：信任清單未列入這台新裝置"));
        }
        // 邀請包是為哪個保管庫建立的，由邀請端簽署在清單裡：必須就是現在連上的這一個
        match &b.storage_url {
            Some(u) if u == storage_url => {}
            Some(u) => {
                return Err(ServiceError::Failed(format!(
                    "邀請包是為另一個保管庫位址建立的；請輸入發出邀請的電腦所顯示的位址：{u}"
                )))
            }
            None => return Err(msg("邀請包內容不一致：未記載保管庫位址")),
        }
        // 信任清單：簽署者的可信來源是邀請碼（見模組說明），故以包內簽署者自身的指紋通過核對
        let new_trust = KeyStore::plan_trust_merge(
            me.clone(),
            only_me(&me),
            &bundle,
            Some(&b.signer.fingerprint()),
        )
        .map_err(fail)?;
        if self.db().exists() {
            Journal::open(&self.db())
                .map_err(fail)?
                .check_anchors(&anchors_of(&bundle))
                .map_err(fail)?;
        }
        // 新裝置自己簽署的信任清單檔：領取時發布，也是「已被領取」的證據
        let payload = TrustBundlePayload {
            format_version: TRUST_BUNDLE_VERSION,
            signer: me,
            created_at: now,
            devices: new_trust.devices.clone(),
            recovery: new_trust.recovery.clone(),
            revoked: new_trust.revoked.clone(),
            storage_url: None,
            projects: vec![],
        };
        let signed = seal_trust_bundle(&payload, &opened.device).map_err(fail)?;
        let mut recipients = vec![];
        for d in new_trust.devices.iter().chain(new_trust.recovery.iter()) {
            recipients.push(d.parse_keys().map_err(fail)?.0);
        }
        let claim = encrypt_bytes(&signed, &recipients).map_err(fail)?;
        Ok(PendingJoin {
            invite_id: code.invite_id(),
            trust_bundle: opened.trust_bundle.clone(),
            storage_url: storage_url.to_string(),
            storage_id: storage_id.to_string(),
            expires_at: opened.expires_at,
            claim,
            claimed: false,
            attempted: false,
            attempt_head: None,
            attempted_at: None,
            device: opened.device,
        })
    }

    /// 第二段：在保管庫領取邀請。以當下的 head 為條件，在同一個 commit 內刪除邀請包並發布本機的信任清單檔；
    /// 遠端同時前進就重新判斷。結果以保管庫現況為準，因此上一次結果不明的領取也能在這裡分辨。
    ///
    /// 發布送出前先把 `attempted` 寫入加入紀錄（r2 審查 F2）；是否逾期每次嘗試都以當下的時間判斷。
    fn claim_invite(&self, exe: &GitExe, rec: &mut PendingJoin) -> Res<Claim> {
        let (_, mirror, _) = self.join_storage(&rec.storage_url, Some(&rec.storage_id))?;
        let storage = GitStorage::open(
            Git::new(exe.clone(), ConfigPolicy::Inherit),
            &mirror,
            &rec.storage_url,
        )
        .map_err(fail)?;
        let invite_path = StoragePath::invite(&rec.invite_id).map_err(fail)?;
        let own_path = StoragePath::trust(rec.device.device_id()).map_err(fail)?;
        for _ in 0..PUBLISH_ATTEMPTS {
            let now = now_secs();
            // 要放棄這筆加入之前，先確認上一次送出的領取不會再生效（r3 審查 G1）
            let lost = |why: &str, head: Option<&str>| {
                if claim_may_land(rec, head, now) {
                    Claim::NotYet(claim_unsettled(rec, now))
                } else {
                    Claim::Lost(why.to_string())
                }
            };
            let head = match storage.fetch_head() {
                Ok(Some(h)) => h,
                Ok(None) => return Ok(lost("保管庫裡已沒有這筆邀請", None)),
                Err(e) if e.is_unreachable() => {
                    return Ok(Claim::NotYet("連不上保管庫".to_string()))
                }
                Err(e) => return Err(fail(e)),
            };
            let entries = storage.list(&head).map_err(fail)?;
            if entries.iter().any(|e| e.path == own_path) {
                // 這個裝置的信任清單檔已在保管庫：是本機發布的那一份 → 領取成功（上次結果不明）；
                // 不是 → 另一台電腦已用同一組邀請碼領取
                let same = storage
                    .read(&head, &own_path)
                    .map_err(fail)?
                    .is_some_and(|b| b == rec.claim);
                return Ok(if same {
                    Claim::Done
                } else {
                    Claim::Lost("這組邀請碼已被另一台電腦使用".to_string())
                });
            }
            if !entries.iter().any(|e| e.path == invite_path) {
                return Ok(lost("這筆邀請已被取消或已作廢", Some(&head)));
            }
            if now > rec.expires_at {
                return Ok(lost("邀請已過期", Some(&head)));
            }
            // 發布前確認保管庫為 Private（S09）；尚未有設定檔，直接以位址判斷
            let git = Ok(Git::new(exe.clone(), ConfigPolicy::Inherit));
            if let Some(why) = self
                .visibility_of(&rec.storage_url, &mirror, git)
                .block_reason()
            {
                return Ok(Claim::NotYet(format!("保管庫未確認為 Private：{why}")));
            }
            let prepared = storage
                .prepare_changes(
                    Some(&head),
                    &[(own_path.clone(), rec.claim.clone())],
                    std::slice::from_ref(&invite_path),
                )
                .map_err(fail)?;
            // 送出前記下：曾送出、以哪個保管庫版本為前提、何時送出（r2 審查 F2、r3 審查 G1）
            rec.attempted = true;
            rec.attempt_head = Some(head.clone());
            rec.attempted_at = Some(now_secs());
            self.keys().join_save(rec).map_err(fail)?;
            match storage.publish_prepared(&prepared) {
                Ok(PublishOutcome::Published { .. }) => return Ok(Claim::Done),
                Ok(PublishOutcome::Rejected { .. }) => continue,
                Err(e) if e.is_unreachable() => {
                    return Ok(Claim::NotYet("連不上保管庫".to_string()))
                }
                // 結果不明：下次接續時以保管庫現況判斷
                Err(e) => return Ok(Claim::NotYet(e.to_string())),
            }
        }
        Ok(Claim::NotYet("保管庫持續有其他更新".to_string()))
    }

    /// 第三段：正式啟用。每一步都可重複執行；設定檔最後才寫，寫成之前一般入口都視為未初始化。
    fn activate_join(&self, exe: &GitExe, rec: &PendingJoin) -> Res<Joined> {
        let ks = self.keys();
        let bundle = open_trust_bundle(&rec.trust_bundle).map_err(fail)?;
        let signer = bundle.payload().signer.clone();
        let me = rec.device.public();
        let new_trust = KeyStore::plan_trust_merge(
            me.clone(),
            only_me(&me),
            &bundle,
            Some(&signer.fingerprint()),
        )
        .map_err(fail)?;
        ks.adopt_device(&rec.device, &new_trust).map_err(fail)?;
        let (storage_id, mirror, registered) =
            self.join_storage(&rec.storage_url, Some(&rec.storage_id))?;
        let mut j = Journal::open(&self.db()).map_err(fail)?;
        if !registered {
            j.add_storage(&storage_id, &rec.storage_url, &mirror)
                .map_err(fail)?;
        }
        let anchors = anchors_of(&bundle);
        j.check_anchors(&anchors).map_err(fail)?;
        let anchors_written = j.record_anchors(&anchors).map_err(fail)?;
        drop(j);
        self.save_config(&Config {
            git_path: exe.path().to_path_buf(),
            storage_id: Some(storage_id),
        })?;
        // 設定檔寫成即已正式啟用。加入暫存清不掉不算加入失敗（r2 審查 F2）：之後的同步會再清一次
        let _ = ks.join_clear();
        // 啟用後同步一次，採納其他裝置的清單；失敗不影響加入（之後的操作會再同步）
        self.trust_sync_quiet(true, true);
        let devices = ks.load_trust().map_err(fail)?.devices.len();
        Ok(Joined {
            fingerprint: me.fingerprint(),
            device_id: me.device_id,
            inviter_fingerprint: signer.fingerprint(),
            inviter_device_id: signer.device_id,
            devices,
            anchors_written,
            git_path: exe.path().to_path_buf(),
            data_dir: self.dir.clone(),
        })
    }
}
