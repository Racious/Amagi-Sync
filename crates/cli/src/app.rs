//! 指令定義與文字／JSON 呈現。實際動作一律交給 [`amagi_app_service::Service`]
//! （與桌面程式共用同一核心與互斥鎖）；本模組只負責參數解析、輸出格式與 exit code。

use std::path::PathBuf;

use amagi_app_service::dto::{
    AcceptedRevokedDto, BatchPlanDto, BatchResultDto, InviteCreatedDto, RefPullDto, RefPushDto,
    RevokedInspectionDto, RotationDto, RotationItemDto, StorageVisibilityDto, TrustExportDto,
    TrustImportedDto, TrustNoticeDto,
};
use amagi_app_service::{
    AllowlistEdit, BatchKind, BatchOutcome, BatchResult, BatchStatus, PlanAction, RotationState,
    Service, ServiceError, StatusView, StorageVisibility, TrustEventKind,
};
use amagi_sync_core::{
    PullOutcome, PullReport, PushOutcome, PushReport, RefPullResult, RefPushResult, StatusReport,
};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::{json, Value};

pub const EXIT_OK: u8 = 0;
pub const EXIT_REFUSED: u8 = 1;
pub const EXIT_ERROR: u8 = 3;
pub const EXIT_BUSY: u8 = 4;

#[derive(Parser)]
#[command(
    name = "amagi-sync",
    version,
    about = "Amagi Sync：以加密 Git Bundle 在自己的裝置間同步已提交的版本"
)]
pub struct Cli {
    /// 以單一 JSON 物件輸出
    #[arg(long, global = true)]
    pub json: bool,
    /// 資料目錄（預設 %LOCALAPPDATA%\AmagiSync）
    #[arg(long, global = true, env = "AMAGI_SYNC_HOME")]
    pub data_dir: Option<PathBuf>,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// 初始化本機：產生裝置金鑰、建立資料庫、固定 Git 執行檔路徑
    Init {
        /// Git 執行檔絕對路徑；省略時從 PATH 尋找並顯示結果
        #[arg(long)]
        git: Option<PathBuf>,
    },
    /// 裝置金鑰與配對
    Device {
        #[command(subcommand)]
        cmd: DeviceCmd,
    },
    /// 保管庫（GitHub Private repository）設定
    Storage {
        #[command(subcommand)]
        cmd: StorageCmd,
    },
    /// 專案登記
    Project {
        #[command(subcommand)]
        cmd: ProjectCmd,
    },
    /// 取得保管庫最新版本並顯示本機分支與已發布版本的關係（不改工作區）
    Status {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 只取得並驗證已發布版本到隔離 ref（不改工作區）
    Fetch {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 在條件成立時 fast-forward 本機分支
    Pull {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 發布本機已提交的新版本
    Push {
        #[arg(long)]
        repo: PathBuf,
        /// 工作區有未提交變更時，確認只同步已提交內容
        #[arg(long)]
        allow_dirty: bool,
    },
    /// 新裝置：登記專案並由保管庫還原到不存在或空的目錄（以 --name 或 --project-id 指定專案）
    Restore {
        #[arg(long, required_unless_present = "name", conflicts_with = "name")]
        project_id: Option<String>,
        /// 專案名稱（amagi-sync project available 所列）；不必抄專案 ID
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        repo: PathBuf,
        #[arg(long, default_value = "main")]
        branch: String,
    },
    /// 顯示專案的本機操作紀錄
    History {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 啟動恢復：清理殘留並查證中斷的操作
    Recover {
        #[arg(long)]
        repo: PathBuf,
    },
    /// 批次：逐專案依序 Push／Pull／Fetch（單一專案失敗不中止其餘）；--plan 只出計畫
    Batch {
        kind: BatchKindArg,
        /// 只列出計畫（將執行／略過＋原因），不發布、不改分支與工作區
        #[arg(long)]
        plan: bool,
        /// 工作區有未提交變更時，確認只同步已提交內容（Push）
        #[arg(long)]
        allow_dirty: bool,
        /// 指定專案（可重複）；省略即全部已登記專案
        #[arg(long)]
        repo: Vec<PathBuf>,
    },
    /// 已撤銷裝置簽署的版本：檢視（不改任何狀態）或明確接受到某個 digest 為止
    Revoked {
        #[command(subcommand)]
        cmd: RevokedCmd,
    },
}

#[derive(Subcommand)]
pub enum RevokedCmd {
    /// 列出信任點之後各版本的簽署裝置、generation、digest 與最新版本的 ref（不改任何狀態）
    Inspect { repo: PathBuf },
    /// 接受已撤銷裝置簽署的版本，只到指定的完整 manifest digest 為止（留操作紀錄；不自動 Pull）
    Accept {
        repo: PathBuf,
        #[arg(long)]
        digest: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum BatchKindArg {
    Push,
    Pull,
    Fetch,
}

impl From<BatchKindArg> for BatchKind {
    fn from(k: BatchKindArg) -> Self {
        match k {
            BatchKindArg::Push => BatchKind::Push,
            BatchKindArg::Pull => BatchKind::Pull,
            BatchKindArg::Fetch => BatchKind::Fetch,
        }
    }
}

#[derive(Subcommand)]
pub enum DeviceCmd {
    /// 顯示本機裝置資訊與指紋
    Show,
    /// 輸出本機公開資訊（JSON），交給另一台裝置配對
    Export,
    /// 加入對方裝置；須輸入在對方裝置上看到的指紋
    Add {
        /// `device export` 產生的檔案
        file: PathBuf,
        #[arg(long)]
        fingerprint: String,
    },
    /// 列出可信裝置與復原金鑰
    List,
    /// 撤銷裝置：之後的發布不再加密給它
    Revoke { device_id: String },
    /// 產生離線復原金鑰；祕密只顯示這一次，不寫入本機
    RecoveryKey {
        /// 確認要在畫面上顯示祕密
        #[arg(long)]
        show_secret: bool,
    },
    /// 輪替：對待輪替的專案發布完整 checkpoint（本機領先的 commit 會一併發布）；--plan 只出計畫
    Rotate {
        #[arg(long)]
        plan: bool,
        /// 工作區有未提交變更時，確認只同步已提交內容
        #[arg(long)]
        allow_dirty: bool,
        /// 指定專案（可重複）；省略即全部已登記專案
        #[arg(long)]
        repo: Vec<PathBuf>,
    },
    /// 匯出以本機金鑰簽署的信任清單檔（可信清單、保管庫 URL、各專案信任錨點；不含祕密）
    TrustExport {
        #[arg(long)]
        out: PathBuf,
    },
    /// 匯入信任清單檔；簽署裝置不在本機可信清單時須以 --fingerprint 核對其指紋
    TrustImport {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        fingerprint: Option<String>,
    },
    /// 邀請新電腦：輪替全部專案並產生邀請碼（只顯示這一次；有效 7 天、只能使用一次）
    Invite {
        /// 工作區有未提交變更時，確認只同步已提交內容
        #[arg(long)]
        allow_dirty: bool,
    },
    /// 列出本機發出、尚未結束的邀請
    Invites,
    /// 取消邀請：撤銷替它產生的裝置並刪除保管庫內的邀請包
    InviteCancel {
        /// 邀請識別碼或替該邀請產生的裝置 ID（見 device invites）
        id: String,
    },
    /// 以邀請碼加入（全新的資料目錄；一次完成初始化、保管庫設定與配對）。
    /// 邀請碼從標準輸入讀取一行（互動時會提示輸入），不接受命令列參數
    Join {
        /// 保管庫位址（邀請端顯示的那一個）
        #[arg(long)]
        url: String,
        /// Git 執行檔絕對路徑；省略時從 PATH 尋找並顯示結果
        #[arg(long)]
        git: Option<PathBuf>,
    },
    /// 立即同步信任名單（取得其他裝置的清單、發布本機的清單、整理邀請）
    Sync,
    /// 顯示尚未查看的信任名單變動；--ack 一併標示為已查看
    Notices {
        #[arg(long)]
        ack: bool,
    },
}

#[derive(Subcommand)]
pub enum StorageCmd {
    /// 設定保管庫遠端 URL（不得含帳密或參數；認證交給 Git Credential Manager 或 SSH）
    Add {
        #[arg(long)]
        url: String,
    },
    /// 顯示保管庫設定與最後驗證的 head（不連網）
    Info,
    /// 檢查保管庫是否為 GitHub Private repository（連網；未確認為 Private 時 exit 1，Push 類指令會被拒絕）
    Check,
}

#[derive(Subcommand)]
pub enum ProjectCmd {
    /// 登記本機既有 repo。另一台電腦已發布過同一專案、這台也已有 clone 時，
    /// 以 --name 接上保管庫裡的同一專案（連網；會先確認兩者有共同歷史，並依保管庫已發布的分支與 tag 登記）。
    /// --project-id 則只沿用專案 ID、照 --branch／--tag 登記，不連網也不驗證
    Add {
        #[arg(long)]
        repo: PathBuf,
        /// 要同步的分支（可重複指定；至少一個）
        #[arg(long, default_value = "main")]
        branch: Vec<String>,
        /// 要同步的 tag（可重複指定；只發布明確選取的 tag）
        #[arg(long)]
        tag: Vec<String>,
        #[arg(long, conflicts_with = "name")]
        project_id: Option<String>,
        /// 保管庫裡既有專案的名稱（amagi-sync project available 所列）
        #[arg(long)]
        name: Option<String>,
    },
    /// 列出已登記專案
    List,
    /// 列出保管庫內可取回的專案（連網；不必事先知道專案 ID）
    Available,
    /// 增刪已登記專案的分支與 tag allowlist
    Allow {
        #[arg(long)]
        repo: PathBuf,
        #[arg(long)]
        add_branch: Vec<String>,
        #[arg(long)]
        remove_branch: Vec<String>,
        #[arg(long)]
        add_tag: Vec<String>,
        #[arg(long)]
        remove_tag: Vec<String>,
    },
}

pub struct Out {
    pub code: u8,
    pub json: Value,
    pub text: String,
}

impl Out {
    fn ok(json: Value, text: impl Into<String>) -> Out {
        Out {
            code: EXIT_OK,
            json,
            text: text.into(),
        }
    }
}

type Res<T> = Result<T, ServiceError>;

pub fn run(cli: Cli) -> Out {
    let svc = match Service::new(cli.data_dir) {
        Ok(s) => s,
        Err(e) => return service_error(e),
    };
    let viewing_notices = matches!(
        cli.cmd,
        Cmd::Device {
            cmd: DeviceCmd::Notices { .. }
        }
    );
    // 會先同步信任名單、再發布專案內容的指令
    let publishing = matches!(
        cli.cmd,
        Cmd::Push { .. }
            | Cmd::Batch { .. }
            | Cmd::Device {
                cmd: DeviceCmd::Rotate { .. }
            }
    );
    let r = match cli.cmd {
        Cmd::Init { git } => init(&svc, git),
        Cmd::Device { cmd } => device(&svc, cmd),
        Cmd::Storage { cmd } => storage(&svc, cmd),
        Cmd::Project { cmd } => project(&svc, cmd),
        Cmd::Status { repo } => svc.status_view(&repo).map(|v| match v {
            StatusView::Fresh { report, .. } => status_out(report),
            StatusView::Stale {
                report,
                confirmed_at,
                reason,
            } => stale_status_out(report, confirmed_at, &reason),
        }),
        Cmd::Fetch { repo } => svc.fetch(&repo).map(|f| {
            Out::ok(
                json!({"published": f.published, "generation": f.generation, "applied": f.applied,
                       "refs": f.refs}),
                format!(
                    "已取得：{}（套用 {} 個物件）",
                    f.published.as_deref().unwrap_or("尚未發布"),
                    f.applied
                ),
            )
        }),
        Cmd::Pull { repo } => svc.pull_report(&repo).map(pull_report_out),
        Cmd::Push { repo, allow_dirty } => svc
            .push_report(&repo, allow_dirty)
            .map(push_report_out)
            .map(|mut out| {
                // 欄位固定輸出；實際值由下方的 trust_published 統一填入
                out.json["trust_published"] = Value::Bool(false);
                out
            }),
        Cmd::Restore {
            project_id,
            name,
            repo,
            branch,
        } => resolve_project(&svc, project_id, name).and_then(|id| {
            svc.restore(&id, &repo, &branch)
                .map(|o| restore_out(o, &repo, &branch))
        }),
        Cmd::History { repo } => history(&svc, &repo),
        Cmd::Recover { repo } => svc.recover(&repo).map(|r| {
            let items: Vec<Value> = r
                .iter()
                .map(|x| json!({"operation_id": x.operation_id, "state": format!("{:?}", x.state)}))
                .collect();
            Out::ok(
                json!({"resolved": items}),
                format!("已查證 {} 筆中斷的操作", r.len()),
            )
        }),
        Cmd::Batch {
            kind,
            plan,
            allow_dirty,
            repo,
        } => batch(&svc, kind.into(), plan, allow_dirty, &repo),
        Cmd::Revoked { cmd } => revoked(&svc, cmd),
    };
    let mut out = r.unwrap_or_else(service_error);
    // 發布類指令開始前可能另外發布了本機的信任清單檔。那是獨立的發布：即使接下來被拒、待確認或出錯，
    // 它也已經寫入保管庫，一律如實交代（r1 審查 R7、r2 審查 F6）
    if publishing && svc.take_trust_published() {
        if let Some(o) = out.json.as_object_mut() {
            o.insert("trust_published".to_string(), Value::Bool(true));
        }
        out.text.push_str(TRUST_PUBLISHED_NOTE);
    }
    if !viewing_notices && out.code < EXIT_ERROR {
        out.text.push_str(&notice_hint(&svc));
    }
    out
}

/// 有尚未查看的信任名單變動時，在文字輸出最後加一行提示（JSON 輸出不變）。
fn notice_hint(svc: &Service) -> String {
    if !svc.is_initialized() {
        return String::new();
    }
    match svc.trust_notices() {
        Ok(n) if !n.is_empty() => format!(
            "\n提示：有 {} 則信任名單變動尚未查看，請執行 amagi-sync device notices",
            n.len()
        ),
        _ => String::new(),
    }
}

/// 連網確認的狀態（M1 起的輸出格式，不變）。
fn status_out(s: StatusReport) -> Out {
    let rel = s.relation.map(|r| format!("{r:?}"));
    let refs: Vec<Value> = s
                .refs
                .iter()
                .map(|r| {
                    json!({"name": r.name, "local": r.local, "published": r.published,
                           "relation": r.relation.map(|x| format!("{x:?}")), "conflict": r.conflict})
                })
                .collect();
    let detail = if s.refs.len() > 1 {
        let lines: Vec<String> = s
            .refs
            .iter()
            .map(|r| {
                let state = match (&r.relation, r.conflict) {
                    (_, true) => "tag 與已發布值不同".to_string(),
                    (Some(x), _) => format!("{x:?}"),
                    (None, _) if r.published.is_none() => "尚未發布".into(),
                    (None, _) => "本機沒有".into(),
                };
                format!("  {}：{state}", r.name)
            })
            .collect();
        format!("\n各 ref：\n{}", lines.join("\n"))
    } else {
        String::new()
    };
    Out::ok(
        json!({
            "published": s.fetched.published,
            "generation": s.fetched.generation,
            "local": s.preflight.local,
            "relation": rel,
            "dirty": s.preflight.dirty,
            "on_branch": s.preflight.on_branch,
            "unsupported": s.preflight.unsupported,
            "refs": refs,
            "rotation": s.rotation.clone().map(|r| serde_json::to_value(RotationDto::from(r)).unwrap_or(Value::Null)),
        }),
        format!(
            "已發布：{}（第 {} 代）\n本機：{}\n關係：{}\n未提交變更：{}{}{detail}{}",
            s.fetched.published.as_deref().unwrap_or("尚未發布"),
            s.fetched
                .generation
                .map(|g| g.to_string())
                .unwrap_or_else(|| "—".into()),
            s.preflight.local.as_deref().unwrap_or("分支尚未建立"),
            rel.as_deref().unwrap_or("—"),
            if s.preflight.dirty { "有" } else { "無" },
            if s.preflight.unsupported.is_empty() {
                String::new()
            } else {
                format!("\n不支援：{}", s.preflight.unsupported.join("；"))
            },
            s.rotation
                .as_ref()
                .map(|r| format!(
                    "\n待輪替：{}；請執行 amagi-sync device rotate",
                    rotation_text(&r.extra, &r.missing)
                ))
                .unwrap_or_default()
        ),
    )
}

/// 待輪替差異的文字（D20）。
fn rotation_text(extra: &[String], missing: &[String]) -> String {
    let mut parts = vec![];
    if !extra.is_empty() {
        parts.push(format!("仍加密給已不在可信清單的裝置 {}", extra.join("、")));
    }
    if !missing.is_empty() {
        parts.push(format!("尚未加密給 {}", missing.join("、")));
    }
    parts.join("；")
}

/// 離線且有快取（D19）：印出最後確認的狀態並標記「未確認」；exit code 與現行離線錯誤相同。
fn stale_status_out(s: StatusReport, confirmed_at: i64, reason: &str) -> Out {
    let base = status_out(s);
    let when = fmt_utc(confirmed_at);
    let mut json = base.json;
    json["stale"] = Value::Bool(true);
    json["confirmed_at"] = json!(confirmed_at);
    json["error"] = json!(reason);
    Out {
        code: EXIT_ERROR,
        json,
        text: format!(
            "未確認（最後確認於 {when}）：連不上保管庫，以下為最後確認的已發布狀態，不代表遠端目前狀態\n原因：{reason}\n{}",
            base.text
        ),
    }
}

/// Unix 秒 → `YYYY-MM-DD HH:MM:SS UTC`（不引入時間套件）。
fn fmt_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant 的 civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

// ───────────── 批次（D19） ─────────────

fn batch_status_text(s: BatchStatus) -> &'static str {
    match s {
        BatchStatus::Succeeded => "成功",
        BatchStatus::Partial => "部分完成",
        BatchStatus::Unchanged => "無變化",
        BatchStatus::Refused => "被拒",
        BatchStatus::Failed => "失敗",
        BatchStatus::Skipped => "略過",
    }
}

/// `--plan`：exit 0。執行：有 failed 用錯誤碼；否則有 refused／partial 用 `EXIT_REFUSED`；否則 0。
fn batch(
    svc: &Service,
    kind: BatchKind,
    plan: bool,
    allow_dirty: bool,
    repos: &[PathBuf],
) -> Res<Out> {
    if plan {
        let p = svc.batch_plan(kind, repos, allow_dirty)?;
        let lines: Vec<String> = p
            .items
            .iter()
            .map(|i| match &i.action {
                PlanAction::Run => format!("  將執行：{}", i.repo.display()),
                PlanAction::Skip(r) => format!("  略過：{}（{r}）", i.repo.display()),
            })
            .collect();
        let run = p
            .items
            .iter()
            .filter(|i| i.action == PlanAction::Run)
            .count();
        let text = format!(
            "批次計畫（僅預告，實際結果以執行為準）：將執行 {run} 個、略過 {} 個\n{}",
            p.items.len() - run,
            lines.join("\n")
        );
        let json = serde_json::to_value(BatchPlanDto::from(p))
            .map_err(|e| ServiceError::Failed(e.to_string()))?;
        return Ok(Out::ok(json!({ "plan": json }), text));
    }
    let r = svc.batch_run(kind, repos, allow_dirty, &mut |_| {})?;
    batch_result_out(r)
}

/// 批次（含輪替）執行結果的文字、JSON 與 exit code。
fn batch_result_out(r: BatchResult) -> Res<Out> {
    let code = if r.items.iter().any(|i| i.status == BatchStatus::Failed) {
        EXIT_ERROR
    } else if r
        .items
        .iter()
        .any(|i| matches!(i.status, BatchStatus::Refused | BatchStatus::Partial))
    {
        EXIT_REFUSED
    } else {
        EXIT_OK
    };
    let lines: Vec<String> = r
        .items
        .iter()
        .map(|i| {
            let detail = match &i.outcome {
                BatchOutcome::Push(p) => push_out(p.outcome.clone()).text,
                BatchOutcome::Pull(p) => pull_out(p.outcome.clone()).text,
                BatchOutcome::Fetch(f) => format!(
                    "已取得：{}（套用 {} 個物件）",
                    f.published.as_deref().unwrap_or("尚未發布"),
                    f.applied
                ),
                BatchOutcome::NoRotationNeeded => "不需輪替".to_string(),
                BatchOutcome::Error(m) => format!("錯誤：{m}"),
            };
            format!(
                "  [{}] {}：{detail}",
                batch_status_text(i.status),
                i.repo.display()
            )
        })
        .collect();
    let summary = if r.all_ok {
        "全部完成".to_string()
    } else {
        "未全部完成（有部分完成、被拒或失敗的專案）".to_string()
    };
    let text = format!("批次結果：{summary}\n{}", lines.join("\n"));
    let json = serde_json::to_value(BatchResultDto::from(r))
        .map_err(|e| ServiceError::Failed(e.to_string()))?;
    Ok(Out { code, json, text })
}

fn service_error(e: ServiceError) -> Out {
    match e {
        ServiceError::Busy => {
            let m = e.to_string();
            Out {
                code: EXIT_BUSY,
                json: json!({"error": m}),
                text: m,
            }
        }
        ServiceError::Failed(m) => Out {
            code: EXIT_ERROR,
            json: json!({"error": m}),
            text: format!("錯誤：{m}"),
        },
        ServiceError::NotRecipient => {
            let m = e.to_string();
            Out {
                code: EXIT_ERROR,
                json: json!({"error": m, "not_recipient": true}),
                text: format!("錯誤：{m}"),
            }
        }
        // S09：安全拒絕（未發布、未改任何狀態），與其他拒絕相同用 EXIT_REFUSED
        ServiceError::StorageNotPrivate(_) => {
            let m = e.to_string();
            Out {
                code: EXIT_REFUSED,
                json: json!({"error": m, "storage_not_private": true}),
                text: format!(
                    "{m}
{STORAGE_FIX_HINT}"
                ),
            }
        }
    }
}

/// 發布類指令另外發布了本機信任清單檔時，接在文字輸出後面的說明。
const TRUST_PUBLISHED_NOTE: &str =
    "\n另已發布本機的信任清單檔（讓其他裝置得知本機的可信清單；與本次 Push 的結果無關）";

/// 保管庫未確認為 Private 時的處理方式。
const STORAGE_FIX_HINT: &str = "處理方式：確認保管庫是 GitHub Private repository、本機可連上 api.github.com，且 Git 認證可存取該 repository；之後以 amagi-sync storage check 確認為 private 再重試";

fn push_out(o: PushOutcome) -> Out {
    let (code, text) = match &o {
        PushOutcome::Published {
            generation,
            checkpoint,
            ..
        } => (
            EXIT_OK,
            format!(
                "已發布第 {generation} 代{}，並已確認遠端可讀",
                if *checkpoint { "（完整 checkpoint）" } else { "" }
            ),
        ),
        PushOutcome::NothingToPush => (EXIT_OK, "已是最新，無需發布".into()),
        PushOutcome::RefusedDirty => (
            EXIT_REFUSED,
            "工作區有未提交變更。只會同步已提交內容；確認後請加 --allow-dirty".into(),
        ),
        PushOutcome::RefusedBehind(n) => (EXIT_REFUSED, format!("本機落後已發布版本 {n} 個 commit，請先 Pull")),
        PushOutcome::RefusedDiverged(a, b) => (
            EXIT_REFUSED,
            format!("版本分歧（本機多 {a}、遠端多 {b}）。請以 SourceTree 合併 refs/remotes/amagi 後再 Push"),
        ),
        PushOutcome::RefusedUnrelated => (EXIT_REFUSED, "本機與已發布版本沒有共同歷史，拒絕發布".into()),
        PushOutcome::RefusedUnborn => (EXIT_REFUSED, "選定分支尚未有任何 commit".into()),
        PushOutcome::GaveUp { .. } => (EXIT_REFUSED, "保管庫持續被其他發布搶先，已停止重試；請稍後再試".into()),
        PushOutcome::RefusedTagConflict => (
            EXIT_REFUSED,
            "本機 tag 與已發布的同名 tag 不同；已發布的 tag 不可移動，未發布".into(),
        ),
        PushOutcome::RefusedTagUnpublishable => (
            EXIT_REFUSED,
            "tag 指向的 commit 不在已發布分支的歷史內，未發布；請先發布含該 commit 的分支".into(),
        ),
        PushOutcome::RefusedCheckpointBlocked(refs) => (
            EXIT_REFUSED,
            format!("需要發布完整 checkpoint，但下列 ref 在本機不是最新或領先：{}；請先 Pull", refs.join("、")),
        ),
    };
    Out {
        code,
        json: json!({"outcome": format!("{o:?}")}),
        text,
    }
}

/// 取回（restore）：JSON 與 Pull 相同；成功時的文字改以「取回到哪裡」表達。
/// `--project-id` 直接採用；`--name` 則從保管庫內可取回的專案中找出唯一同名者（連網）。
fn resolve_project(svc: &Service, project_id: Option<String>, name: Option<String>) -> Res<String> {
    if let Some(id) = project_id {
        return Ok(id);
    }
    let name = name.unwrap_or_default();
    let name = name.trim();
    let hits: Vec<String> = svc
        .available_projects()?
        .projects
        .into_iter()
        .filter(|p| p.name.as_deref() == Some(name))
        .map(|p| p.project_id)
        .collect();
    match hits.as_slice() {
        [id] => Ok(id.clone()),
        [] => Err(ServiceError::Failed(format!(
            "保管庫裡沒有名稱為「{name}」且這台電腦可取回的專案；請以 amagi-sync project available 查看清單"
        ))),
        many => Err(ServiceError::Failed(format!(
            "有 {} 個專案都叫「{name}」，請改用 --project-id 指定其中一個：{}",
            many.len(),
            many.join("、")
        ))),
    }
}

fn restore_out(o: PullOutcome, repo: &std::path::Path, branch: &str) -> Out {
    let text = match &o {
        PullOutcome::Initialized(t) => Some(format!(
            "已取回專案：{branch} 位於 {}（commit {t}）",
            repo.display()
        )),
        _ => None,
    };
    let mut out = pull_out(o);
    if let Some(t) = text {
        out.text = t;
    }
    out
}

fn pull_out(o: PullOutcome) -> Out {
    let (code, text) = match &o {
        PullOutcome::NothingPublished => (EXIT_OK, "此專案尚未發布".into()),
        PullOutcome::Initialized(t) => (EXIT_OK, format!("已建立分支於 {t}")),
        PullOutcome::UpToDate => (EXIT_OK, "已是最新".into()),
        PullOutcome::FastForwarded { from, to } => (EXIT_OK, format!("已 fast-forward：{from} → {to}")),
        PullOutcome::LocalAhead(n) => (EXIT_OK, format!("本機領先 {n} 個 commit，可 Push")),
        PullOutcome::RefusedDiverged(a, b) => (
            EXIT_REFUSED,
            format!("版本分歧（本機多 {a}、遠端多 {b}）。已更新 refs/remotes/amagi，請以 SourceTree 手動合併"),
        ),
        PullOutcome::RefusedUnrelated => (EXIT_REFUSED, "本機與已發布版本沒有共同歷史，未變更工作區".into()),
        PullOutcome::RefusedDirty => (EXIT_REFUSED, "工作區有未提交變更，未變更工作區；已更新 refs/remotes/amagi".into()),
        PullOutcome::RefusedNotOnBranch => (
            EXIT_REFUSED,
            "目前不在選定分支，未變更工作區；已更新 refs/remotes/amagi".into(),
        ),
        PullOutcome::RefusedCheckedOutElsewhere => (
            EXIT_REFUSED,
            "分支被其他 worktree checkout，未更新；已更新 refs/remotes/amagi".into(),
        ),
        PullOutcome::RefsUpdated(refs) => (EXIT_OK, format!("已更新：{}", refs.join("、"))),
        PullOutcome::PartiallyRefused(refs) => (
            EXIT_REFUSED,
            format!("部分 ref 未更新或需要處理：{}；其餘已處理", refs.join("、")),
        ),
    };
    Out {
        code,
        json: json!({"outcome": format!("{o:?}")}),
        text,
    }
}

/// 單分支時文字與 JSON 的 `outcome` 皆與 M1 相同；另加 `refs` 逐 ref 明細（多 ref 時文字也逐項列出）。
fn push_report_out(r: PushReport) -> Out {
    let mut out = push_out(r.outcome);
    if r.refs.len() > 1 {
        let lines: Vec<String> = r
            .refs
            .iter()
            .map(|x| format!("  {}：{}", x.name, push_ref_text(&x.result)))
            .collect();
        out.text = format!("{}\n{}", out.text, lines.join("\n"));
    }
    out.json["refs"] = Value::Array(
        r.refs
            .into_iter()
            .map(|x| serde_json::to_value(RefPushDto::from(x)).unwrap_or(Value::Null))
            .collect(),
    );
    out
}

fn pull_report_out(r: PullReport) -> Out {
    let mut out = pull_out(r.outcome);
    if r.refs.len() > 1 {
        let lines: Vec<String> = r
            .refs
            .iter()
            .map(|x| format!("  {}：{}", x.name, pull_ref_text(&x.result)))
            .collect();
        out.text = format!("{}\n{}", out.text, lines.join("\n"));
    }
    out.json["refs"] = Value::Array(
        r.refs
            .into_iter()
            .map(|x| serde_json::to_value(RefPullDto::from(x)).unwrap_or(Value::Null))
            .collect(),
    );
    out
}

fn push_ref_text(r: &RefPushResult) -> String {
    match r {
        RefPushResult::Published { from: Some(f), to } => format!("已發布 {f} → {to}"),
        RefPushResult::Published { from: None, to } => format!("已發布 {to}（新）"),
        RefPushResult::UpToDate => "已是最新".into(),
        RefPushResult::NotPresent => "本機沒有，略過".into(),
        RefPushResult::MissingLocal => "已發布但本機沒有，可 Pull 建立".into(),
        RefPushResult::Behind(n) => format!("落後 {n} 個 commit，略過（請先 Pull）"),
        RefPushResult::Diverged(a, b) => format!("分歧（本機多 {a}、遠端多 {b}），略過"),
        RefPushResult::Unrelated => "與已發布版本沒有共同歷史，略過".into(),
        RefPushResult::TagConflict { local, published } => {
            format!("tag 與已發布值不同（本機 {local}、已發布 {published}），不發布")
        }
        RefPushResult::TagNotInPublishedHistory => {
            "tag 指向的 commit 不在已發布分支歷史內，不發布".into()
        }
        RefPushResult::CheckpointBlocked(v) => {
            format!("需要完整 checkpoint，被 {} 擋住", v.join("、"))
        }
    }
}

fn pull_ref_text(r: &RefPullResult) -> String {
    match r {
        RefPullResult::Created(t) => format!("已建立於 {t}"),
        RefPullResult::UpToDate => "已是最新".into(),
        RefPullResult::FastForwarded { from, to } => format!("已 fast-forward：{from} → {to}"),
        RefPullResult::LocalAhead(n) => format!("本機領先 {n} 個 commit"),
        RefPullResult::Diverged(a, b) => format!("分歧（本機多 {a}、遠端多 {b}），未變更"),
        RefPullResult::Unrelated => "沒有共同歷史，未變更".into(),
        RefPullResult::RefusedDirty => "工作區有未提交變更，未變更".into(),
        RefPullResult::CheckedOutElsewhere => {
            "被 checkout（其他 worktree，或同步期間本工作區切到此分支），未變更".into()
        }
        RefPullResult::AdvancedWorktreeStale { from, to } => format!(
            "分支已前進（{from} → {to}），但同步期間它被 checkout，該工作區未同步：請確認該工作區沒有未提交變更後，在其中執行 git reset --hard 或重新 checkout 該分支"
        ),
        RefPullResult::TagConflict { local, published } => {
            format!("本機 tag 與已發布值不同（本機 {local}、已發布 {published}），不覆寫")
        }
    }
}

// ───────────── init／device／storage／project ─────────────

fn init(svc: &Service, git: Option<PathBuf>) -> Res<Out> {
    let i = svc.init(git)?;
    Ok(Out::ok(
        json!({
            "device_id": i.device_id,
            "fingerprint": i.fingerprint,
            "git_path": i.git_path,
            "git_version": i.git_version,
            "data_dir": i.data_dir,
        }),
        format!(
            "已初始化。\n裝置 ID：{}\n指紋：{}\nGit：{}（{}）— 請確認這是您信任的 Git\n資料目錄：{}",
            i.device_id,
            i.fingerprint,
            i.git_path.display(),
            i.git_version,
            i.data_dir.display()
        ),
    ))
}

fn device(svc: &Service, cmd: DeviceCmd) -> Res<Out> {
    match cmd {
        DeviceCmd::Show => {
            let p = svc.device_public()?;
            Ok(Out::ok(
                json!({"device_id": p.device_id, "fingerprint": p.fingerprint()}),
                format!("裝置 ID：{}\n指紋：{}", p.device_id, p.fingerprint()),
            ))
        }
        DeviceCmd::Export => {
            let p = svc.device_public()?;
            let v = serde_json::to_value(&p).map_err(|e| ServiceError::Failed(e.to_string()))?;
            Ok(Out::ok(v.clone(), v.to_string()))
        }
        DeviceCmd::Add { file, fingerprint } => {
            let bytes = std::fs::read(&file).map_err(|e| ServiceError::Failed(e.to_string()))?;
            let id = svc.device_add(&bytes, &fingerprint)?;
            Ok(Out::ok(
                json!({"added": id}),
                format!("已加入可信裝置 {id}。下次 Push 會發布新的完整 checkpoint\n提示：請執行 amagi-sync device rotate 輪替所有專案"),
            ))
        }
        DeviceCmd::List => {
            let items: Vec<Value> = svc
                .device_list()?
                .iter()
                .map(|d| {
                    json!({"device_id": d.device_id, "fingerprint": d.fingerprint,
                           "role": d.role.as_str(), "this_device": d.this_device})
                })
                .collect();
            let text = items
                .iter()
                .map(|v| {
                    format!(
                        "{} {} {}{}",
                        v["role"].as_str().unwrap_or(""),
                        v["device_id"].as_str().unwrap_or(""),
                        v["fingerprint"].as_str().unwrap_or(""),
                        if v["this_device"] == true {
                            "（本機）"
                        } else {
                            ""
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Out::ok(json!({"devices": items}), text))
        }
        DeviceCmd::Revoke { device_id } => {
            svc.device_revoke(&device_id)?;
            // 撤銷不連帶：這台裝置引入的其他裝置仍然可信，列出來由使用者決定
            let introduced = svc.devices_introduced_by(&device_id)?;
            let mut text = "已撤銷。之後的發布不再加密給該裝置；撤銷前已取得的舊資料無法追回\n提示：請執行 amagi-sync device rotate 輪替所有專案（未輪替前狀態會持續顯示待輪替）".to_string();
            // 這份紀錄只記「本機第一次是從哪一台的清單得知」：經其他裝置轉述、或加入時一併帶入者不在其中，
            // 所以沒有列出不代表它從未引入其他裝置（r2 審查 F3）
            if introduced.is_empty() {
                text.push_str(
                    "\n本機沒有這台裝置引入其他裝置的紀錄（此紀錄可能不完整）；請以 amagi-sync device list 檢視目前全部可信裝置",
                );
            } else {
                text.push_str(&format!(
                    "\n注意：這台裝置曾引入下列裝置，它們不會隨之撤銷；若不再信任，請逐一執行 amagi-sync device revoke：\n  {}\n（此清單可能不完整；請以 amagi-sync device list 檢視目前全部可信裝置）",
                    introduced.join("\n  ")
                ));
            }
            Ok(Out::ok(
                json!({"revoked": device_id, "introduced": introduced, "introduced_complete": false}),
                text,
            ))
        }
        DeviceCmd::RecoveryKey { show_secret } => {
            if !show_secret {
                return Err(ServiceError::Failed(
                    "復原金鑰的祕密只會顯示一次；確認要顯示請加 --show-secret".into(),
                ));
            }
            let k = svc.create_recovery_key()?;
            Ok(Out::ok(
                json!({"recovery_id": k.recovery_id, "fingerprint": k.fingerprint, "secret": k.secret.as_str()}),
                format!(
                    "請離線保存下列祕密（不會再次顯示，也未寫入本機）：\n{}\n復原金鑰 ID：{}",
                    k.secret.as_str(),
                    k.recovery_id
                ),
            ))
        }
        DeviceCmd::Rotate {
            plan,
            allow_dirty,
            repo,
        } => rotate(svc, plan, allow_dirty, &repo),
        DeviceCmd::Invite { allow_dirty } => invite(svc, allow_dirty),
        DeviceCmd::Invites => invites(svc),
        DeviceCmd::InviteCancel { id } => invite_cancel(svc, &id),
        DeviceCmd::Join { url, git } => join(svc, &url, git),
        DeviceCmd::Sync => trust_sync(svc),
        DeviceCmd::Notices { ack } => notices(svc, ack),
        DeviceCmd::TrustExport { out } => trust_export(svc, &out),
        DeviceCmd::TrustImport { file, fingerprint } => {
            let bytes = std::fs::read(&file).map_err(|e| ServiceError::Failed(e.to_string()))?;
            let t = svc.trust_import(&bytes, fingerprint.as_deref())?;
            let mut text = format!(
                "已匯入信任清單（簽署裝置 {}，指紋 {}）\n可信裝置 {} 個、復原金鑰 {} 個、已撤銷 {} 個；寫入錨點 {} 個",
                t.signer_device_id, t.signer_fingerprint, t.devices, t.recovery, t.revoked, t.anchors_written
            );
            if !t.added.is_empty() {
                text.push_str(&format!("\n新加入：{}", t.added.join("、")));
            }
            if !t.newly_revoked.is_empty() {
                text.push_str(&format!(
                    "\n清單列為已撤銷，本機改為撤銷：{}",
                    t.newly_revoked.join("、")
                ));
            }
            if !t.kept_revoked.is_empty() {
                text.push_str(&format!(
                    "\n下列裝置在本機已撤銷，維持撤銷：{}",
                    t.kept_revoked.join("、")
                ));
            }
            text.push_str(
                "\n（匯入只會新增成員與撤銷；清單未列出的本機成員不會被移除，移除須明確撤銷）",
            );
            if let Some(u) = &t.storage_url_set {
                text.push_str(&format!("\n已設定保管庫：{u}"));
            }
            let json = serde_json::to_value(TrustImportedDto::from(t))
                .map_err(|e| ServiceError::Failed(e.to_string()))?;
            Ok(Out::ok(json, text))
        }
    }
}

// ───────────── 裝置生命週期（D20） ─────────────

/// `--plan`：exit 0。執行：同批次（有 failed 用錯誤碼；有 refused／partial 用 `EXIT_REFUSED`；否則 0）。
fn rotate(svc: &Service, plan: bool, allow_dirty: bool, repos: &[PathBuf]) -> Res<Out> {
    if !plan {
        let r = svc.rotate(repos, allow_dirty, &mut |_| {})?;
        return batch_result_out(r);
    }
    let items = svc.rotation_overview(repos)?;
    let needed = items
        .iter()
        .filter(|i| matches!(i.state, RotationState::Needed(_)))
        .count();
    let lines: Vec<String> = items
        .iter()
        .map(|i| {
            let repo = i.repo.display();
            match &i.state {
                RotationState::Needed(r) => {
                    let mut line = format!(
                        "  待輪替：{repo}（{}）",
                        rotation_text(&r.extra, &r.missing)
                    );
                    if !i.publishes_local.is_empty() {
                        line.push_str(&format!(
                            "；將一併發布本機領先的 {}",
                            i.publishes_local.join("、")
                        ));
                    }
                    if !i.blocked.is_empty() {
                        line.push_str(&format!(
                            "；受阻：{} 在本機不是最新或領先，無法在本機輪替（請先 Pull）",
                            i.blocked.join("、")
                        ));
                    }
                    line
                }
                RotationState::NotNeeded => format!("  不需輪替：{repo}"),
                RotationState::Unpublished => format!("  尚未發布：{repo}"),
                RotationState::Error(m) => format!("  無法取得狀態：{repo}（{m}）"),
            }
        })
        .collect();
    let text = format!(
        "輪替計畫（僅預告，實際結果以執行為準）：待輪替 {needed} 個\n{}",
        lines.join("\n")
    );
    let items: Vec<Value> = items
        .into_iter()
        .map(|i| serde_json::to_value(RotationItemDto::from(i)).unwrap_or(Value::Null))
        .collect();
    Ok(Out::ok(json!({ "rotation_plan": items }), text))
}

/// 匯出信任清單檔；目標檔已存在即拒絕（不覆蓋）。
fn trust_export(svc: &Service, out: &std::path::Path) -> Res<Out> {
    if out.exists() {
        return Err(ServiceError::Failed(format!(
            "目標檔已存在，不覆蓋：{}",
            out.display()
        )));
    }
    let e = svc.trust_export()?;
    std::fs::write(out, &e.bytes).map_err(|err| ServiceError::Failed(err.to_string()))?;
    let mut text = format!(
        "已匯出信任清單檔：{}（{} 個專案錨點；只含公開資訊，不含任何祕密）\n注意：匯出不連網，無法得知是否有專案待輪替；建議先執行 amagi-sync device rotate 再匯出",
        out.display(),
        e.projects
    );
    if !e.skipped_projects.is_empty() {
        text.push_str(&format!(
            "\n下列專案本機尚無信任點，未列入錨點：{}",
            e.skipped_projects.join("、")
        ));
    }
    let mut json = serde_json::to_value(TrustExportDto::from(&e))
        .map_err(|err| ServiceError::Failed(err.to_string()))?;
    json["out"] = json!(out.display().to_string());
    Ok(Out::ok(json, text))
}

// ───────────── 邀請碼、信任名單同步、可取回專案（D21） ─────────────

fn to_json<T: serde::Serialize>(v: &T) -> Res<Value> {
    serde_json::to_value(v).map_err(|e| ServiceError::Failed(e.to_string()))
}

fn secs_i64(secs: u64) -> i64 {
    i64::try_from(secs).unwrap_or(i64::MAX)
}

/// 邀請建立成功即 exit 0；個別專案未能輪替時在文字與 JSON（`rotation.all_ok`）中說明。
fn invite(svc: &Service, allow_dirty: bool) -> Res<Out> {
    let i = svc.invite(allow_dirty, &mut |_| {})?;
    let mut text = format!(
        "已建立邀請。請在新電腦輸入下列兩項（邀請碼只顯示這一次；它等同新電腦的金鑰，請勿外流）：\n保管庫位址：{}\n邀請碼：{}\n邀請流程有效期限：{}；只能使用一次\n新電腦執行：amagi-sync device join --url <保管庫位址>（執行後再輸入邀請碼；請勿把邀請碼寫在命令列）\n注意：邀請碼即使用過或過期，仍須視同該裝置的金鑰保管；外流時請撤銷該裝置\n新裝置 ID：{}\n新裝置指紋：{}",
        i.storage_url,
        i.code.as_str(),
        fmt_utc(secs_i64(i.expires_at)),
        i.device_id,
        i.fingerprint
    );
    if i.rotation.items.is_empty() {
        text.push_str("\n本機沒有已登記的專案，無需輪替");
    } else {
        let lines: Vec<String> = i
            .rotation
            .items
            .iter()
            .map(|it| format!("  [{}] {}", batch_status_text(it.status), it.repo.display()))
            .collect();
        text.push_str(&format!(
            "\n專案輪替（讓新電腦解得開）：\n{}",
            lines.join("\n")
        ));
        if !i.rotation.all_ok {
            text.push_str(
                "\n注意：未完成輪替的專案，新電腦暫時無法取回；排除原因後請執行 amagi-sync device rotate",
            );
        }
    }
    Ok(Out::ok(to_json(&InviteCreatedDto::from(i))?, text))
}

fn invites(svc: &Service) -> Res<Out> {
    let list = svc.invites()?;
    let text = if list.is_empty() {
        "沒有進行中的邀請".to_string()
    } else {
        list.iter()
            .map(|i| {
                format!(
                    "{} {} 到期 {}{}",
                    i.device_id,
                    i.fingerprint,
                    fmt_utc(secs_i64(i.expires_at)),
                    if i.cancel_requested {
                        "（取消中：尚未在保管庫完成，之後的 Push 或 amagi-sync device sync 會自動完成）"
                    } else if i.published {
                        ""
                    } else {
                        "（尚未發布完成：請再執行一次 amagi-sync device invite）"
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Out::ok(json!({ "invites": to_json(&list)? }), text))
}

fn invite_cancel(svc: &Service, id: &str) -> Res<Out> {
    let c = svc.invite_cancel(id)?;
    // 分開交代做到哪裡：邀請包刪除與本機撤銷是同一步（刪除確定後才撤銷），撤銷是否已通知其他電腦另計（r3 審查 G4）
    let rotate = "提示：請執行 amagi-sync device rotate 輪替所有專案";
    let mut text = match (&c.pending, &c.unannounced) {
        (None, None) => format!(
            "已取消邀請，並撤銷替它產生的裝置 {}；其他電腦下次同步時會得知\n{rotate}",
            c.device_id
        ),
        (None, Some(why)) => format!(
            "已取消邀請，並在本機撤銷替它產生的裝置 {}；但還無法確認其他電腦已得知這筆撤銷（{why}），之後的 Push 或 amagi-sync device sync 會再核對並通知\n{rotate}",
            c.device_id
        ),
        // 收尾尚未確認，但裝置已另行撤銷（手動撤銷等；r4 審查 H3）：不可說成尚未撤銷。本機紀錄還在
        // 不代表邀請包還在保管庫（可能已被領取或已刪除），不斷言（r5 審查 I2）
        (Some(reason), _) if c.revoked => format!(
            "已登記取消，但取消收尾尚未確認（{reason}）；替它產生的裝置 {} 已在本機撤銷，之後的 Push 或 amagi-sync device sync 會自動完成\n{rotate}",
            c.device_id
        ),
        // 邀請包確定從保管庫刪除後才撤銷：新電腦若已搶先加入，取消不該變成撤銷一台正在使用的裝置
        (Some(reason), _) => format!(
            "已登記取消，但尚未完成（{reason}）；之後的 Push 或 amagi-sync device sync 會自動完成。\n完成前，替它產生的裝置 {id} 尚未撤銷；若要不論是否已加入都立即封鎖，請執行 amagi-sync device revoke {id}",
            id = c.device_id
        ),
    };
    if c.pending.is_some() && c.trust_published {
        // 裝置已撤銷時，那份清單是否含撤銷看先後，不斷言（r5 審查 I2）
        text.push_str(if c.revoked {
            "\n另已發布本機的信任清單檔"
        } else {
            "\n另已發布本機的信任清單檔（還不含這筆取消）"
        });
    }
    Ok(Out::ok(to_json(&c)?, text))
}

/// 邀請碼等同新裝置的金鑰（r1 審查 R5）：不經命令列參數——那會留在 shell 歷史、行程清單與端點稽核紀錄，
/// 一律從標準輸入讀取一行（不分大小寫，可含空白與連字號）。互動時在 stderr 提示；輸入內容不寫入任何輸出。
fn read_invite_code() -> Res<zeroize::Zeroizing<String>> {
    use std::io::{BufRead, IsTerminal, Write};
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprint!("請輸入邀請碼：");
        let _ = std::io::stderr().flush();
    }
    let mut line = zeroize::Zeroizing::new(String::new());
    stdin
        .lock()
        .read_line(&mut line)
        .map_err(|e| ServiceError::Failed(format!("讀取邀請碼失敗：{e}")))?;
    Ok(line)
}

fn join(svc: &Service, url: &str, git: Option<PathBuf>) -> Res<Out> {
    let code = read_invite_code()?;
    let j = svc.join(url, code.trim(), git)?;
    let text = format!(
        "已加入。\n裝置 ID：{}\n指紋：{}\n邀請來自：{}（指紋 {}）\n可信裝置 {} 台（含本機）；專案信任錨點 {} 個\nGit：{} — 請確認這是您信任的 Git\n資料目錄：{}\n接下來：amagi-sync project available 查看可取回的專案",
        j.device_id,
        j.fingerprint,
        j.inviter_device_id,
        j.inviter_fingerprint,
        j.devices,
        j.anchors_written,
        j.git_path.display(),
        j.data_dir.display()
    );
    Ok(Out::ok(to_json(&j)?, text))
}

/// 連不上保管庫時用錯誤碼；其餘未執行的原因（單機、未設定保管庫）與成功皆 exit 0。
fn trust_sync(svc: &Service) -> Res<Out> {
    let r = svc.trust_sync()?;
    let json = to_json(&r)?;
    if !r.ran {
        let reason = r.not_run_reason.clone().unwrap_or_default();
        return Ok(Out {
            code: if r.offline() { EXIT_ERROR } else { EXIT_OK },
            json,
            text: format!("未同步信任名單：{reason}"),
        });
    }
    let mut lines = vec![];
    let mut list = |label: &str, ids: &[String]| {
        if !ids.is_empty() {
            lines.push(format!("{label}：{}", ids.join("、")));
        }
    };
    list("新增可信裝置", &r.added);
    list("新增復原金鑰", &r.recovery_added);
    list("撤銷", &r.revoked);
    list("邀請已被使用，新裝置已加入", &r.invites_used);
    list("邀請逾期作廢，已撤銷", &r.invites_expired);
    list("邀請已取消並清理", &r.invites_cancelled);
    for i in &r.ignored {
        lines.push(format!("略過 {} 的清單：{}", i.device_id, i.reason));
    }
    if r.published {
        lines.push("已發布本機的信任清單檔".to_string());
    }
    if let Some(reason) = &r.publish_deferred {
        lines.push(format!("本機的信任清單檔尚未發布：{reason}"));
    }
    if r.trust_changed() {
        lines
            .push("提示：可信清單已改變，請執行 amagi-sync device rotate 輪替所有專案".to_string());
    }
    let text = if lines.is_empty() {
        "信任名單已是最新".to_string()
    } else {
        format!("已同步信任名單\n{}", lines.join("\n"))
    };
    Ok(Out::ok(json, text))
}

fn notice_text(kind: TrustEventKind) -> &'static str {
    match kind {
        TrustEventKind::DeviceAdded => "新增可信裝置",
        TrustEventKind::RecoveryAdded => "新增復原金鑰",
        TrustEventKind::DeviceRevoked => "裝置已被撤銷",
        TrustEventKind::SelfRevoked => "本機被其他裝置列為已撤銷",
        TrustEventKind::InviteUsed => "邀請已被使用，新裝置已加入",
        TrustEventKind::InviteExpired => "邀請逾期作廢，已撤銷替它產生的裝置",
        TrustEventKind::InviteCancelled => "邀請已取消",
    }
}

fn notices(svc: &Service, ack: bool) -> Res<Out> {
    let events = svc.trust_notices()?;
    let mut text = if events.is_empty() {
        "沒有尚未查看的信任名單變動".to_string()
    } else {
        events
            .iter()
            .map(|e| {
                format!(
                    "{} {}：{}{}",
                    fmt_utc(e.at),
                    notice_text(e.kind),
                    e.device_id,
                    e.source_device_id
                        .as_ref()
                        .map(|s| format!("（來自裝置 {s} 的清單）"))
                        .unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    if events.iter().any(|e| {
        matches!(
            e.kind,
            TrustEventKind::DeviceAdded | TrustEventKind::RecoveryAdded
        )
    }) {
        text.push_str(
            "\n提示：新成員要能取回本機發布的專案，請執行 amagi-sync device rotate（或下次 Push 時自動處理）；若不認得該裝置，請以 amagi-sync device revoke 撤銷",
        );
    }
    let acknowledged = match (ack, events.last()) {
        (true, Some(last)) => svc.trust_notices_ack(last.event_id)?,
        _ => 0,
    };
    if acknowledged > 0 {
        text.push_str(&format!("\n已標示為已查看：{acknowledged} 則"));
    } else if !events.is_empty() {
        text.push_str("\n（加上 --ack 可標示為已查看）");
    }
    let items: Vec<TrustNoticeDto> = events.into_iter().map(TrustNoticeDto::from).collect();
    Ok(Out::ok(
        json!({ "notices": to_json(&items)?, "acknowledged": acknowledged }),
        text,
    ))
}

fn available(svc: &Service) -> Res<Out> {
    let a = svc.available_projects()?;
    let mut lines: Vec<String> = a
        .projects
        .iter()
        .map(|p| {
            let tags = if p.tags.is_empty() {
                String::new()
            } else {
                format!(" tag[{}]", p.tags.join(","))
            };
            format!(
                "{} {} 第 {} 代 [{}]{tags} {}",
                p.name.as_deref().unwrap_or("（未命名）"),
                p.project_id,
                p.generation,
                p.branches.join(","),
                match &p.registered_at {
                    Some(path) => format!("已在本機：{}", path.display()),
                    None => "可取回".to_string(),
                }
            )
        })
        .collect();
    if lines.is_empty() {
        lines.push("保管庫內沒有本機可取回的專案".to_string());
    }
    if a.not_for_this_device > 0 {
        lines.push(format!(
            "另有 {} 個專案尚未加密給本機：請在已有該專案的電腦上執行 amagi-sync device rotate（或 Push）",
            a.not_for_this_device
        ));
    }
    if a.unverified > 0 {
        lines.push(format!(
            "另有 {} 個專案未通過驗證（簽署裝置不在可信清單，或內容無效），未列出",
            a.unverified
        ));
    }
    if a.projects.iter().any(|p| p.registered_at.is_none()) {
        lines.push(
            "取回到新資料夾：amagi-sync restore --name <專案名稱> --repo <新資料夾> --branch <分支>
這台已有 clone：amagi-sync project add --name <專案名稱> --repo <既有資料夾>，再執行 pull"
                .to_string(),
        );
    }
    Ok(Out::ok(to_json(&a)?, lines.join("\n")))
}

fn revoked(svc: &Service, cmd: RevokedCmd) -> Res<Out> {
    match cmd {
        RevokedCmd::Inspect { repo } => {
            let r = svc.revoked_inspect(&repo)?;
            let lines: Vec<String> = r
                .versions
                .iter()
                .map(|v| {
                    format!(
                        "  第 {} 代 {} 簽署裝置 {}{}{}",
                        v.generation,
                        v.digest,
                        v.signer,
                        if v.signer_revoked {
                            "（已撤銷）"
                        } else {
                            ""
                        },
                        if v.accepted { "（已接受）" } else { "" }
                    )
                })
                .collect();
            let refs: Vec<String> = r
                .latest_refs
                .iter()
                .map(|(k, v)| format!("  {k} → {v}"))
                .collect();
            let text = format!(
                "信任點：第 {} 代 {}\n其後 {} 個版本，其中 {} 個由已撤銷裝置簽署：\n{}\n最新版本的 ref：\n{}\n（未改變任何狀態；確認後可執行 amagi-sync revoked accept <repo> --digest <完整 digest>）",
                r.trusted_generation,
                r.trusted_digest,
                r.versions.len(),
                r.revoked_count,
                lines.join("\n"),
                refs.join("\n")
            );
            let json = serde_json::to_value(RevokedInspectionDto::from(r))
                .map_err(|e| ServiceError::Failed(e.to_string()))?;
            Ok(Out::ok(json, text))
        }
        RevokedCmd::Accept { repo, digest } => {
            let a = svc.revoked_accept(&repo, &digest)?;
            let text = format!(
                "已接受至第 {} 代（digest {}；共 {} 代），已記入操作紀錄。其後由已撤銷裝置簽署的版本仍會被拒絕；請照常執行 fetch／pull",
                a.generation, a.digest, a.versions
            );
            let json = serde_json::to_value(AcceptedRevokedDto::from(a))
                .map_err(|e| ServiceError::Failed(e.to_string()))?;
            Ok(Out::ok(json, text))
        }
    }
}

fn storage(svc: &Service, cmd: StorageCmd) -> Res<Out> {
    match cmd {
        StorageCmd::Add { url } => {
            let id = svc.storage_add(&url)?;
            Ok(Out::ok(
                json!({"storage_id": id, "url": url}),
                format!("已設定保管庫：{url}"),
            ))
        }
        StorageCmd::Info => {
            let row = svc.storage_info()?;
            Ok(Out::ok(
                json!({"storage_id": row.storage_id, "url": row.url, "mirror": row.mirror_path,
                       "last_verified_head": row.last_verified_head}),
                format!(
                    "保管庫：{}\n本機鏡像：{}\n最後驗證的 head：{}",
                    row.url,
                    row.mirror_path,
                    row.last_verified_head.as_deref().unwrap_or("—")
                ),
            ))
        }
        StorageCmd::Check => {
            let row = svc.storage_info()?;
            let v = svc.storage_visibility()?;
            let allowed = v.allows_publish();
            let shown = match &v {
                StorageVisibility::Local => "本機路徑（不適用 Private 驗證，允許發布）".to_string(),
                StorageVisibility::Private => "Private（允許發布）".to_string(),
                StorageVisibility::Public => {
                    format!("公開（禁止發布）：{}", v.block_reason().unwrap_or_default())
                }
                StorageVisibility::Unconfirmed(r) => format!("無法確認（禁止發布）：{r}"),
            };
            let mut text = format!(
                "保管庫：{}
可見性：{shown}",
                row.url
            );
            if !allowed {
                text.push_str(&format!(
                    "
{STORAGE_FIX_HINT}"
                ));
            }
            let vis = serde_json::to_value(StorageVisibilityDto::from(v))
                .map_err(|e| ServiceError::Failed(e.to_string()))?;
            Ok(Out {
                code: if allowed { EXIT_OK } else { EXIT_REFUSED },
                json: json!({"url": row.url, "visibility": vis, "publish_allowed": allowed}),
                text,
            })
        }
    }
}

fn project(svc: &Service, cmd: ProjectCmd) -> Res<Out> {
    match cmd {
        ProjectCmd::Add {
            repo,
            branch,
            tag,
            project_id,
            name,
        } => {
            let attached = project_id.is_some() || name.is_some();
            let p = match name {
                // 以名稱接上：分支與 tag 一律依保管庫已發布的登記，--branch 只用來指定主要分支。
                // 帶了用不上的選項就明講，不靜默忽略（r2 審查 F5）
                Some(n) => {
                    if !tag.is_empty() || branch.len() > 1 {
                        return Err(ServiceError::Failed(
                            "以 --name 接上時，分支與 tag 依保管庫已發布的內容登記：--branch 只能指定一個（主要分支），且不可帶 --tag。之後要增刪請用 amagi-sync project allow".to_string(),
                        ));
                    }
                    let id = resolve_project(svc, None, Some(n))?;
                    let main = branch.first().map(String::as_str).unwrap_or("main");
                    svc.project_attach(&id, &repo, main)?
                }
                None => svc.project_add_refs(&repo, &branch, &tag, project_id)?,
            };
            let id = &p.project_id;
            let next = if attached {
                "已接上保管庫裡的同一專案；請執行 amagi-sync pull 與保管庫對齊".to_string()
            } else {
                format!("另一台電腦可用 amagi-sync project available 找到它；已有 clone 時以 project add --name 接上（或 --project-id {id}）")
            };
            let tags = if p.tags.is_empty() {
                String::new()
            } else {
                format!("\ntag：{}", p.tags.join(","))
            };
            // 接上後補查保管庫狀態失敗：登記已完成，交代下次連線時補上（r4 審查 H2）
            let note = p
                .status_note
                .as_ref()
                .map(|n| format!("\n{n}"))
                .unwrap_or_default();
            let mut j = json!({"project_id": id, "repo": p.repo, "branch": p.branch,
                       "branches": p.branches, "tags": p.tags});
            if let Some(n) = &p.status_note {
                j["status_note"] = json!(n);
            }
            Ok(Out::ok(
                j,
                format!(
                    "已登記專案 {id}\n路徑：{}\n分支：{}{tags}\n{next}{note}",
                    p.repo.display(),
                    p.branches.join(",")
                ),
            ))
        }
        ProjectCmd::Available => available(svc),
        ProjectCmd::List => {
            let ps = svc.projects()?;
            let items: Vec<Value> = ps
                .iter()
                .map(|p| {
                    json!({"project_id": p.project_id, "repo": p.repo_path,
                           "branches": p.branches, "tags": p.tags})
                })
                .collect();
            let text = ps
                .iter()
                .map(|p| {
                    let tags = if p.tags.is_empty() {
                        String::new()
                    } else {
                        format!(" tag[{}]", p.tags.join(","))
                    };
                    format!(
                        "{} {} [{}]{tags}",
                        p.project_id,
                        p.repo_path,
                        p.branches.join(",")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Out::ok(json!({"projects": items}), text))
        }
        ProjectCmd::Allow {
            repo,
            add_branch,
            remove_branch,
            add_tag,
            remove_tag,
        } => {
            let p = svc.allowlist_edit(
                &repo,
                &AllowlistEdit {
                    add_branches: add_branch,
                    remove_branches: remove_branch,
                    add_tags: add_tag,
                    remove_tags: remove_tag,
                },
            )?;
            Ok(Out::ok(
                json!({"project_id": p.project_id, "branches": p.branches, "tags": p.tags}),
                format!(
                    "已更新 allowlist\n分支：{}\ntag：{}\n注意：移除已發布的 ref 後，取得新版本時會因含 allowlist 以外的 ref 而停止",
                    p.branches.join(","),
                    if p.tags.is_empty() {
                        "（無）".to_string()
                    } else {
                        p.tags.join(",")
                    }
                ),
            ))
        }
    }
}

fn history(svc: &Service, repo: &std::path::Path) -> Res<Out> {
    let ops = svc.history(repo)?;
    let items: Vec<Value> = ops
        .iter()
        .map(|o| {
            json!({"operation_id": o.operation_id, "kind": format!("{:?}", o.kind),
                   "state": format!("{:?}", o.state), "generation": o.generation,
                   "started_at": o.started_at, "finished_at": o.finished_at, "detail": o.detail})
        })
        .collect();
    let text = ops
        .iter()
        .map(|o| {
            format!(
                "{} {:?} {:?}{}",
                o.started_at,
                o.kind,
                o.state,
                o.detail
                    .as_deref()
                    .map(|d| format!(" — {d}"))
                    .unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Out::ok(json!({"history": items}), text))
}

#[cfg(test)]
mod tests {
    use super::fmt_utc;

    #[test]
    fn t08_confirmed_at_is_formatted_as_utc() {
        assert_eq!(fmt_utc(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(fmt_utc(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(fmt_utc(1_700_000_000), "2023-11-14 22:13:20 UTC");
    }
}
