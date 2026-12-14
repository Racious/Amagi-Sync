//! Amagi Sync 桌面視窗（最小版）：第一次設定（初始化或以邀請碼加入）、邀請新電腦、
//! 專案清單、狀態、Push、Pull、取回保管庫內的專案、重新加密、信任名單變動通知。
//!
//! - 只透過 [`amagi_app_service::Service`] 操作，與 CLI 共用資料目錄與互斥鎖。
//! - 指令皆為型別化參數與回傳；不提供任意 shell、檔案系統或網路能力。
//! - 自動更新（D22）只在 Rust 端使用更新器（見 [`update`]），不對網頁端開放更新器權限。
//! - 會連網或操作 Git 的指令放到阻塞執行緒，避免凍結視窗。

pub mod core;
mod update;

use std::path::PathBuf;

use amagi_app_service::dto::{
    BatchResultDto, InviteCreatedDto, ProjectDto, PullReportDto, PushReportDto, StatusViewDto,
    TrustNoticeDto,
};
use amagi_app_service::{AvailableProjects, InviteCancelled, InviteInfo, Joined, Service};

use crate::core::{AppInfo, CmdError, CmdResult, ErrorKind, InitDone, Restored};

/// 與 CLI 相同：`AMAGI_SYNC_HOME` 有值時使用該資料目錄，否則為 `%LOCALAPPDATA%\AmagiSync`。
pub(crate) fn service() -> CmdResult<Service> {
    let dir = std::env::var_os("AMAGI_SYNC_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    Ok(Service::new(dir)?)
}

/// 在阻塞執行緒執行一個指令；執行緒異常結束時回一般錯誤。
async fn blocking<T, F>(f: F) -> CmdResult<T>
where
    T: Send + 'static,
    F: FnOnce(&Service) -> CmdResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || f(&service()?))
        .await
        .unwrap_or_else(|_| {
            Err(CmdError {
                kind: ErrorKind::Failed,
                message: "內部錯誤：操作未完成，請重新整理確認目前狀態".into(),
            })
        })
}

#[tauri::command]
async fn app_info() -> CmdResult<AppInfo> {
    blocking(core::app_info).await
}

#[tauri::command]
async fn list_projects() -> CmdResult<Vec<ProjectDto>> {
    blocking(core::list_projects).await
}

#[tauri::command]
async fn project_status(repo: String) -> CmdResult<StatusViewDto> {
    blocking(move |s| core::project_status(s, &repo)).await
}

#[tauri::command]
async fn project_add(repo: String, branch: String) -> CmdResult<ProjectDto> {
    blocking(move |s| core::project_add(s, &repo, &branch)).await
}

#[tauri::command]
async fn push(repo: String, allow_dirty: bool) -> CmdResult<PushReportDto> {
    blocking(move |s| core::push(s, &repo, allow_dirty)).await
}

#[tauri::command]
async fn pull(repo: String) -> CmdResult<PullReportDto> {
    blocking(move |s| core::pull(s, &repo)).await
}

#[tauri::command]
async fn init() -> CmdResult<InitDone> {
    blocking(core::init).await
}

#[tauri::command]
async fn storage_add(url: String) -> CmdResult<()> {
    blocking(move |s| core::storage_add(s, &url)).await
}

#[tauri::command]
async fn join(storage_url: String, code: String) -> CmdResult<Joined> {
    blocking(move |s| core::join(s, &storage_url, &code)).await
}

#[tauri::command]
async fn invite_create(allow_dirty: bool) -> CmdResult<InviteCreatedDto> {
    blocking(move |s| core::invite_create(s, allow_dirty)).await
}

#[tauri::command]
async fn invites() -> CmdResult<Vec<InviteInfo>> {
    blocking(core::invites).await
}

#[tauri::command]
async fn invite_cancel(id: String) -> CmdResult<InviteCancelled> {
    blocking(move |s| core::invite_cancel(s, &id)).await
}

#[tauri::command]
async fn available_projects() -> CmdResult<AvailableProjects> {
    blocking(core::available_projects).await
}

#[tauri::command]
async fn restore(project_id: String, repo: String, branch: String) -> CmdResult<Restored> {
    blocking(move |s| core::restore(s, &project_id, &repo, &branch)).await
}

#[tauri::command]
async fn attach(project_id: String, repo: String, branch: String) -> CmdResult<core::Attached> {
    blocking(move |s| core::attach(s, &project_id, &repo, &branch)).await
}

#[tauri::command]
async fn rotate(repo: String, allow_dirty: bool) -> CmdResult<BatchResultDto> {
    blocking(move |s| core::rotate(s, &repo, allow_dirty)).await
}

#[tauri::command]
async fn trust_notices() -> CmdResult<Vec<TrustNoticeDto>> {
    blocking(core::trust_notices).await
}

#[tauri::command]
async fn trust_notices_ack(up_to_event_id: i64) -> CmdResult<usize> {
    blocking(move |s| core::trust_notices_ack(s, up_to_event_id)).await
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Offered::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_projects,
            project_status,
            project_add,
            push,
            pull,
            init,
            storage_add,
            join,
            invite_create,
            invites,
            invite_cancel,
            available_projects,
            restore,
            attach,
            rotate,
            trust_notices,
            trust_notices_ack,
            update::app_version,
            update::update_check,
            update::update_install
        ])
        .run(tauri::generate_context!())
        .expect("Amagi Sync 視窗啟動失敗");
}
