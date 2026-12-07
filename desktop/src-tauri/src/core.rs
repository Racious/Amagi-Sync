//! 視窗指令的實際邏輯：只呼叫共用服務層 [`Service`]，回傳可序列化的 DTO。
//!
//! 與 Tauri 無關，可直接以合成資料測試；文字呈現由前端負責。

use std::path::{Path, PathBuf};

use amagi_app_service::dto::{ProjectDto, PullReportDto, PushReportDto, StatusViewDto};
use amagi_app_service::{Service, ServiceError};
use serde::Serialize;

/// 錯誤種類；前端依此決定呈現方式，不比對訊息字串。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// 另一個操作（視窗或 CLI）正在進行
    Busy,
    /// 保管庫內容尚未加密給本機
    NotRecipient,
    /// 保管庫未確認為 Private，已停止發布
    StorageNotPrivate,
    /// 輸入不合法（例如路徑不是絕對路徑）
    InvalidInput,
    /// 其餘錯誤
    Failed,
}

/// 指令錯誤。`message` 已經過下層遮罩，可直接顯示。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CmdError {
    pub kind: ErrorKind,
    pub message: String,
}

impl From<ServiceError> for CmdError {
    fn from(e: ServiceError) -> Self {
        let kind = match &e {
            ServiceError::Busy => ErrorKind::Busy,
            ServiceError::NotRecipient => ErrorKind::NotRecipient,
            ServiceError::StorageNotPrivate(_) => ErrorKind::StorageNotPrivate,
            ServiceError::Failed(_) => ErrorKind::Failed,
        };
        CmdError {
            kind,
            message: e.to_string(),
        }
    }
}

pub type CmdResult<T> = Result<T, CmdError>;

fn invalid(message: &str) -> CmdError {
    CmdError {
        kind: ErrorKind::InvalidInput,
        message: message.to_string(),
    }
}

/// 前端傳來的專案路徑：必須是絕對路徑，其餘檢查交給服務層。
fn repo_path(repo: &str) -> CmdResult<PathBuf> {
    let p = PathBuf::from(repo.trim());
    if p.as_os_str().is_empty() {
        return Err(invalid("請輸入專案資料夾的路徑"));
    }
    if !p.is_absolute() {
        return Err(invalid("專案路徑須為絕對路徑"));
    }
    Ok(p)
}

/// 本機身分與保管庫（唯讀；不連網）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    pub initialized: bool,
    pub data_dir: String,
    pub device_id: Option<String>,
    pub fingerprint: Option<String>,
    /// 尚未設定保管庫時為 null
    pub storage_url: Option<String>,
}

pub fn app_info(svc: &Service) -> CmdResult<AppInfo> {
    let data_dir = svc.data_dir().display().to_string();
    if !svc.is_initialized() {
        return Ok(AppInfo {
            initialized: false,
            data_dir,
            device_id: None,
            fingerprint: None,
            storage_url: None,
        });
    }
    let device = svc.device_public()?;
    Ok(AppInfo {
        initialized: true,
        data_dir,
        fingerprint: Some(device.fingerprint()),
        device_id: Some(device.device_id),
        // 未設定保管庫不是錯誤，只是尚未完成設定
        storage_url: svc.storage_info().ok().map(|s| s.url),
    })
}

pub fn list_projects(svc: &Service) -> CmdResult<Vec<ProjectDto>> {
    Ok(svc.projects()?.into_iter().map(Into::into).collect())
}

/// 連網確認狀態；連不上保管庫且有快取時回 `stale`（未確認）。不改工作區。
pub fn project_status(svc: &Service, repo: &str) -> CmdResult<StatusViewDto> {
    Ok(svc.status_view(&repo_path(repo)?)?.into())
}

/// 登記本機既有 repo（產生新的專案 ID）。
pub fn project_add(svc: &Service, repo: &str, branch: &str) -> CmdResult<ProjectDto> {
    let branch = branch.trim();
    if branch.is_empty() {
        return Err(invalid("請輸入要同步的分支"));
    }
    let path: &Path = &repo_path(repo)?;
    // 服務層只記錄路徑，不檢查內容；在此擋下打錯的路徑，避免清單出現無法同步的項目。
    // `.git` 可能是目錄（一般 repo）或檔案（worktree／submodule）。
    if !path.join(".git").exists() {
        return Err(invalid(
            "找不到 Git 專案：請確認路徑正確，且該資料夾已是 Git repository",
        ));
    }
    let added = svc.project_add(path, branch, None)?;
    Ok(ProjectDto {
        project_id: added.project_id,
        repo: added.repo.display().to_string(),
        branches: added.branches,
        tags: added.tags,
    })
}

/// 發布本機已提交的新版本。`allow_dirty` 須由使用者明確確認後才為真。
pub fn push(svc: &Service, repo: &str, allow_dirty: bool) -> CmdResult<PushReportDto> {
    Ok(svc.push_report(&repo_path(repo)?, allow_dirty)?.into())
}

/// 條件成立時 fast-forward 本機分支；不合併、不覆寫。
pub fn pull(svc: &Service, repo: &str) -> CmdResult<PullReportDto> {
    Ok(svc.pull_report(&repo_path(repo)?)?.into())
}
