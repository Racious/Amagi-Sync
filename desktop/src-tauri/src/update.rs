//! 自動更新（D22）：向 GitHub Release 查詢新版、下載、驗證簽章後安裝。
//!
//! - 只在 Rust 端使用更新器，前端透過下列型別化指令操作；capabilities 不開放更新器或
//!   行程相關權限，網頁端無法自行指定下載來源。
//! - 更新檔須以 `tauri.conf.json` 內建公鑰驗證簽章通過才會安裝（由更新器負責）。
//! - 安裝流程：重新查詢（不持鎖、有時限）→ 核對與畫面提示的版本相同 → 取得與 CLI 共用的
//!   互斥鎖 → 下載（有時限）並安裝。鎖持有到行程結束或失敗返回：同步進行中不安裝，
//!   下載與安裝期間也不會有其他視窗或 CLI 開始同步。不論是否已初始化都取鎖。

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::core::{
    install_decision, lock_for_update, update_failed, CmdResult, InstallDecision, InstallOutcome,
    UpdateInfo,
};

/// 下載進度事件名稱；內容為 [`UpdateProgress`]。
pub const PROGRESS_EVENT: &str = "update-progress";

/// 下載進度。`total` 為伺服器回報的總長度，未回報時為 null。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

/// 設為非空值時不連更新來源（離線環境、自動化測試）；手動檢查會說明已停用。
pub const DISABLE_ENV: &str = "AMAGI_SYNC_NO_UPDATE_CHECK";

/// 查詢新版的時限：連線停滯時不讓畫面一直停在「檢查中」。
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);

/// 下載更新檔的時限（整個下載）：連線停滯時不長期占住同步鎖。
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);

/// 最近一次向使用者提示的新版版號；安裝時重查到的版本必須與它相同。
#[derive(Default)]
pub struct Offered(Mutex<Option<String>>);

fn offered(app: &AppHandle) -> Option<String> {
    let state = app.state::<Offered>();
    let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    guard.clone()
}

fn set_offered(app: &AppHandle, version: Option<String>) {
    let state = app.state::<Offered>();
    *state.0.lock().unwrap_or_else(|e| e.into_inner()) = version;
}

fn info_of(u: &Update) -> UpdateInfo {
    UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone(),
    }
}

async fn find(app: &AppHandle) -> CmdResult<Option<Update>> {
    if std::env::var_os(DISABLE_ENV).is_some_and(|v| !v.is_empty()) {
        return Err(update_failed(
            "已停用更新檢查",
            "環境變數 AMAGI_SYNC_NO_UPDATE_CHECK 已設定",
        ));
    }
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(|e| update_failed("無法啟動更新檢查", &e.to_string()))?;
    updater
        .check()
        .await
        .map_err(|e| update_failed("無法檢查更新", &e.to_string()))
}

/// 目前執行中的版本。
#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

/// 查詢是否有新版；沒有時回 null。只連更新來源，不動本機資料、不取同步鎖。
/// 查到的版號會記為「已提示的版本」，供安裝時核對。
#[tauri::command]
pub async fn update_check(app: AppHandle) -> CmdResult<Option<UpdateInfo>> {
    let info = find(&app).await?.as_ref().map(info_of);
    set_offered(&app, info.as_ref().map(|i| i.version.clone()));
    Ok(info)
}

/// 下載並安裝新版。重新查詢一次（不信任前端傳來的版本或網址）。
///
/// - 重查到的版本與畫面提示的相同才安裝；成功時 Windows 會由安裝程式接手並結束本程式，
///   其餘平台自行重新啟動，因此成功時不會回傳。
/// - 版本已不同（提示之後又有新發布）或已無新版時**不安裝**，回傳 [`InstallOutcome`]
///   讓畫面更新提示，由使用者再確認一次。
#[tauri::command]
pub async fn update_install(app: AppHandle) -> CmdResult<InstallOutcome> {
    let found = find(&app).await?;
    let decision = install_decision(
        offered(&app).as_deref(),
        found.as_ref().map(|u| u.version.as_str()),
    );
    let mut update = match (decision, found) {
        (InstallDecision::Proceed, Some(u)) => u,
        (InstallDecision::Changed, Some(u)) => {
            let info = info_of(&u);
            set_offered(&app, Some(info.version.clone()));
            return Ok(InstallOutcome::Changed { info });
        }
        _ => {
            set_offered(&app, None);
            return Ok(InstallOutcome::Gone);
        }
    };
    // 查詢完成後才取鎖；失敗返回時 `_lock` 隨之釋放
    let _lock = tauri::async_runtime::spawn_blocking(|| lock_for_update(&crate::service()?))
        .await
        .unwrap_or_else(|_| Err(update_failed("無法開始更新", "內部錯誤")))?;
    update.timeout = Some(DOWNLOAD_TIMEOUT);
    let mut downloaded: u64 = 0;
    let progress = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                downloaded = downloaded.saturating_add(chunk as u64);
                // 進度只供顯示，送不出去不影響安裝
                let _ = progress.emit(PROGRESS_EVENT, UpdateProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|e| update_failed("更新未完成，目前版本未變動", &e.to_string()))?;
    app.restart()
}
