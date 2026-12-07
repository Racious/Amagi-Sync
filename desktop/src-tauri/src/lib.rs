//! Amagi Sync 桌面視窗（最小版）：專案清單、狀態、Push、Pull。
//!
//! - 只透過 [`amagi_app_service::Service`] 操作，與 CLI 共用資料目錄與互斥鎖。
//! - 指令皆為型別化參數與回傳；不提供任意 shell、檔案系統或網路能力。
//! - 會連網或操作 Git 的指令放到阻塞執行緒，避免凍結視窗。

pub mod core;

use std::path::PathBuf;

use amagi_app_service::dto::{ProjectDto, PullReportDto, PushReportDto, StatusViewDto};
use amagi_app_service::Service;

use crate::core::{AppInfo, CmdError, CmdResult, ErrorKind};

/// 與 CLI 相同：`AMAGI_SYNC_HOME` 有值時使用該資料目錄，否則為 `%LOCALAPPDATA%\AmagiSync`。
fn service() -> CmdResult<Service> {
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

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_projects,
            project_status,
            project_add,
            push,
            pull
        ])
        .run(tauri::generate_context!())
        .expect("Amagi Sync 視窗啟動失敗");
}
