//! 視窗指令的實際邏輯：只呼叫共用服務層 [`Service`]，回傳可序列化的 DTO。
//!
//! 與 Tauri 無關，可直接以合成資料測試；文字呈現由前端負責。

use std::path::{Path, PathBuf};

use amagi_app_service::dto::{
    BatchResultDto, InviteCreatedDto, ProjectDto, PullReportDto, PullResult, PushReportDto,
    StatusViewDto, TrustNoticeDto,
};
use amagi_app_service::{
    AvailableProjects, InviteCancelled, InviteInfo, Joined, Service, ServiceError,
};
use amagi_journal::SyncLock;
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

/// 可安裝的新版（D22 自動更新）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateInfo {
    /// 新版版號
    pub version: String,
    /// 目前執行中的版號
    pub current: String,
    /// 發布說明；發布端未提供時為 null
    pub notes: Option<String>,
}

/// 更新相關的錯誤：`what` 說明本機確知的結果，`detail` 為更新器回報的原因。
/// 更新器的錯誤可能帶下載網址（公開的 Release 位址，不含憑證），只取第一行並限制長度。
pub fn update_failed(what: &str, detail: &str) -> CmdError {
    let line = detail.lines().next().unwrap_or("").trim();
    let short: String = line.chars().take(200).collect();
    CmdError {
        kind: ErrorKind::Failed,
        message: if short.is_empty() {
            what.to_string()
        } else {
            format!("{what}（{short}）")
        },
    }
}

/// 安裝更新前取得與 CLI 共用的互斥鎖。
///
/// 不論是否已初始化都取鎖：第一台設定與邀請碼加入在設定檔出現之前就已取鎖並開始寫入，
/// 不能以「尚未初始化」推定沒有進行中的操作。比照 `Service::init` 先建立資料目錄。
pub fn lock_for_update(svc: &Service) -> CmdResult<SyncLock> {
    std::fs::create_dir_all(svc.data_dir())
        .map_err(|e| update_failed("無法開始更新", &e.to_string()))?;
    match svc.lock() {
        Ok(lock) => Ok(lock),
        Err(ServiceError::Busy) => Err(CmdError {
            kind: ErrorKind::Busy,
            message: "另一個操作（視窗或命令列）正在進行，請等它完成後再更新".into(),
        }),
        Err(e) => Err(e.into()),
    }
}

/// 按下安裝後重新查詢的結果該如何處理。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallDecision {
    /// 與畫面提示的版本相同：安裝
    Proceed,
    /// 查到的版本與提示的不同（或從未提示過）：不安裝，改提示查到的版本
    Changed,
    /// 已無可安裝的新版：不安裝
    Gone,
}

/// `offered` 為最近一次提示給使用者的版號，`found` 為這次重查到的版號。
/// 只有兩者相同才安裝，使用者看到的版號與說明就是實際安裝的版本。
pub fn install_decision(offered: Option<&str>, found: Option<&str>) -> InstallDecision {
    match (offered, found) {
        (_, None) => InstallDecision::Gone,
        (Some(a), Some(b)) if a == b => InstallDecision::Proceed,
        _ => InstallDecision::Changed,
    }
}

/// `update_install` 未安裝就返回時的原因（安裝成功時程式會結束，不會回傳）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InstallOutcome {
    /// 更新來源已換成另一個版本：請使用者看過新的提示後再確認
    Changed { info: UpdateInfo },
    /// 更新來源已沒有比目前更新的版本
    Gone,
}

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
    let result = svc.push_report(&repo_path(repo)?, allow_dirty);
    // Push 被拒或出錯時，先前待發布的信任清單檔也可能已發布；如實帶給畫面（r1 審查 R7、r2 審查 F6）
    let trust_published = svc.take_trust_published();
    match result {
        Ok(r) => {
            let mut report: PushReportDto = r.into();
            report.trust_published = trust_published;
            Ok(report)
        }
        Err(e) => Err(with_trust_note(e.into(), trust_published)),
    }
}

/// 出錯前已另外發布了本機的信任清單檔：接在錯誤訊息後面交代。
fn with_trust_note(mut e: CmdError, trust_published: bool) -> CmdError {
    if trust_published {
        e.message.push_str(TRUST_PUBLISHED_NOTE);
    }
    e
}

/// 見 [`with_trust_note`]。
pub const TRUST_PUBLISHED_NOTE: &str =
    "（另已發布這台電腦的信任清單，讓其他電腦得知可信清單；與這次操作的結果無關）";

/// 條件成立時 fast-forward 本機分支；不合併、不覆寫。
pub fn pull(svc: &Service, repo: &str) -> CmdResult<PullReportDto> {
    Ok(svc.pull_report(&repo_path(repo)?)?.into())
}

// ───────────── 第一次設定：初始化、保管庫、以邀請碼加入（D21） ─────────────

/// 去掉前後空白；空字串以 `message` 回報為輸入錯誤。
fn required<'a>(value: &'a str, message: &str) -> CmdResult<&'a str> {
    let v = value.trim();
    if v.is_empty() {
        return Err(invalid(message));
    }
    Ok(v)
}

/// 初始化結果：顯示實際採用的 Git，讓使用者確認。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InitDone {
    pub git_path: String,
    pub git_version: String,
}

/// 第一台電腦：產生裝置金鑰、建立資料庫。Git 從 PATH 尋找。不覆蓋既有設定與金鑰。
pub fn init(svc: &Service) -> CmdResult<InitDone> {
    let i = svc.init(None)?;
    Ok(InitDone {
        git_path: i.git_path.display().to_string(),
        git_version: i.git_version,
    })
}

/// 設定保管庫位址（不連網；位址不得含帳密）。
pub fn storage_add(svc: &Service, url: &str) -> CmdResult<()> {
    svc.storage_add(required(url, "請輸入保管庫位址")?)?;
    Ok(())
}

/// 以保管庫位址＋邀請碼加入（全新的資料目錄）。失敗時不留下半初始化的狀態。
pub fn join(svc: &Service, storage_url: &str, code: &str) -> CmdResult<Joined> {
    let url = required(storage_url, "請輸入保管庫位址")?;
    let code = required(code, "請輸入邀請碼")?;
    Ok(svc.join(url, code, None)?)
}

// ───────────── 邀請新電腦（D21） ─────────────

/// 建立邀請並回傳邀請碼（只回傳這一次）。`allow_dirty` 須由使用者在畫面上確認
/// 「有未提交變更的專案只同步已提交內容」後才為真。
pub fn invite_create(svc: &Service, allow_dirty: bool) -> CmdResult<InviteCreatedDto> {
    Ok(svc.invite(allow_dirty, &mut |_| {})?.into())
}

/// 本機發出、尚未結束的邀請（不連網）。
pub fn invites(svc: &Service) -> CmdResult<Vec<InviteInfo>> {
    Ok(svc.invites()?)
}

pub fn invite_cancel(svc: &Service, id: &str) -> CmdResult<InviteCancelled> {
    Ok(svc.invite_cancel(required(id, "缺少邀請識別碼")?)?)
}

// ───────────── 可取回的專案（D21） ─────────────

/// 保管庫內本機解得開的專案（連網；不發布）。
pub fn available_projects(svc: &Service) -> CmdResult<AvailableProjects> {
    Ok(svc.available_projects()?)
}

/// 取回結果：已登記的專案與實際的結果（是否建立分支由 `result` 判斷，不以「沒有錯誤」代替）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Restored {
    pub project: ProjectDto,
    pub result: PullResult,
}

/// 把保管庫內的專案取回到不存在或空的資料夾，並登記在本機。
pub fn restore(svc: &Service, project_id: &str, repo: &str, branch: &str) -> CmdResult<Restored> {
    let project_id = required(project_id, "缺少專案 ID")?;
    let branch = required(branch, "請選擇要取回的分支")?;
    let path = repo_path(repo)?;
    let result = svc.restore(project_id, &path, branch)?;
    let project = svc
        .projects()?
        .into_iter()
        .find(|p| p.project_id == project_id)
        .ok_or_else(|| CmdError {
            kind: ErrorKind::Failed,
            message: "取回後找不到專案登記，請重新整理確認目前狀態".to_string(),
        })?;
    Ok(Restored {
        project: project.into(),
        result: result.into(),
    })
}

/// 接上結果：已登記的專案，以及接上後補查狀態失敗時的說明（r5 審查 I1）。
/// 畫面之後會再查一次狀態，那次可能成功；補查失敗的原因只有這裡帶得到，不可丟掉。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Attached {
    pub project: ProjectDto,
    pub status_note: Option<String>,
}

/// 把這台電腦上既有的 clone 接上保管庫裡的同一專案（沿用同一個專案 ID 與已發布的全部分支；不改工作區）。
/// 接上後由畫面顯示狀態，需要時再按 Pull 與保管庫對齊。
pub fn attach(svc: &Service, project_id: &str, repo: &str, branch: &str) -> CmdResult<Attached> {
    let project_id = required(project_id, "缺少專案 ID")?;
    let branch = required(branch, "請選擇要同步的分支")?;
    let path = repo_path(repo)?;
    if !path.join(".git").exists() {
        return Err(invalid(
            "找不到 Git 專案：「接上既有資料夾」要選已經 clone 好的資料夾；若這台還沒有這個專案，請改按「取回」",
        ));
    }
    let added = svc.project_attach(project_id, &path, branch)?;
    Ok(Attached {
        project: ProjectDto {
            project_id: added.project_id,
            repo: added.repo.display().to_string(),
            branches: added.branches,
            tags: added.tags,
        },
        status_note: added.status_note,
    })
}

/// 重新加密（輪替）單一專案：發布加密給目前可信清單的完整版本。`allow_dirty` 同 [`push`]。
pub fn rotate(svc: &Service, repo: &str, allow_dirty: bool) -> CmdResult<BatchResultDto> {
    let result = svc.rotate(&[repo_path(repo)?], allow_dirty, &mut |_| {});
    // 成功時「另外發布了信任清單」已在結果裡；出錯時接在錯誤訊息後面
    let trust_published = svc.take_trust_published();
    match result {
        Ok(r) => Ok(r.into()),
        Err(e) => Err(with_trust_note(e.into(), trust_published)),
    }
}

// ───────────── 信任名單變動通知（D21） ─────────────

/// 尚未查看的通知（舊到新；不連網）。
pub fn trust_notices(svc: &Service) -> CmdResult<Vec<TrustNoticeDto>> {
    Ok(svc.trust_notices()?.into_iter().map(Into::into).collect())
}

/// 把編號到 `up_to_event_id` 為止的通知標示為已查看；回傳筆數。
pub fn trust_notices_ack(svc: &Service, up_to_event_id: i64) -> CmdResult<usize> {
    Ok(svc.trust_notices_ack(up_to_event_id)?)
}
