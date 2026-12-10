//! 可序列化的結果型別，供桌面程式（Tauri commands）使用。
//!
//! 核心 crate（sync-core、journal）不依賴 serde；此處以 `From` 轉換，欄位名稱固定為 snake_case，
//! 列舉以 `kind` 標記。除 [`InviteCreatedDto`]（邀請碼只回傳一次）外，所有型別皆不含祕密。

use std::collections::BTreeMap;

use amagi_journal::{OpKind, OpState, Operation, ProjectRow, StorageRow};
use amagi_sync_core::{
    AcceptedRevoked, Fetched, PullOutcome, PullReport, PushOutcome, PushReport, Recovered, RefPull,
    RefPullResult, RefPush, RefPushResult, RefStatus, Relation, RevokedInspection, Rotation,
    StatusReport, VersionInfo,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceRole {
    Device,
    Recovery,
    Revoked,
}

impl DeviceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceRole::Device => "device",
            DeviceRole::Recovery => "recovery",
            DeviceRole::Revoked => "revoked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceEntry {
    pub device_id: String,
    pub fingerprint: String,
    pub role: DeviceRole,
    pub this_device: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StorageDto {
    pub storage_id: String,
    pub url: String,
    pub mirror_path: String,
    pub last_verified_head: Option<String>,
}

impl From<StorageRow> for StorageDto {
    fn from(r: StorageRow) -> Self {
        StorageDto {
            storage_id: r.storage_id,
            url: r.url,
            mirror_path: r.mirror_path,
            last_verified_head: r.last_verified_head,
        }
    }
}

/// 保管庫可見性（S09）。只有 `local`、`private` 允許發布。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StorageVisibilityDto {
    Local,
    Private,
    Public,
    Unconfirmed { reason: String },
}

impl From<crate::StorageVisibility> for StorageVisibilityDto {
    fn from(v: crate::StorageVisibility) -> Self {
        match v {
            crate::StorageVisibility::Local => StorageVisibilityDto::Local,
            crate::StorageVisibility::Private => StorageVisibilityDto::Private,
            crate::StorageVisibility::Public => StorageVisibilityDto::Public,
            crate::StorageVisibility::Unconfirmed(reason) => {
                StorageVisibilityDto::Unconfirmed { reason }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectDto {
    pub project_id: String,
    pub repo: String,
    pub branches: Vec<String>,
    pub tags: Vec<String>,
}

impl From<ProjectRow> for ProjectDto {
    fn from(p: ProjectRow) -> Self {
        ProjectDto {
            project_id: p.project_id,
            repo: p.repo_path,
            branches: p.branches,
            tags: p.tags,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RelationDto {
    Equal,
    Ahead { local_ahead: u64 },
    Behind { remote_ahead: u64 },
    Diverged { local_ahead: u64, remote_ahead: u64 },
    Unrelated,
}

impl From<Relation> for RelationDto {
    fn from(r: Relation) -> Self {
        match r {
            Relation::Equal => RelationDto::Equal,
            Relation::Ahead(a) => RelationDto::Ahead { local_ahead: a },
            Relation::Behind(b) => RelationDto::Behind { remote_ahead: b },
            Relation::Diverged(a, b) => RelationDto::Diverged {
                local_ahead: a,
                remote_ahead: b,
            },
            Relation::Unrelated => RelationDto::Unrelated,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FetchDto {
    pub storage_head: Option<String>,
    pub published: Option<String>,
    pub generation: Option<u64>,
    pub applied: usize,
    /// 已發布的全部 ref（完整名稱 → SHA）
    pub refs: BTreeMap<String, String>,
}

impl From<Fetched> for FetchDto {
    fn from(f: Fetched) -> Self {
        FetchDto {
            storage_head: f.storage_head,
            published: f.published,
            generation: f.generation,
            applied: f.applied,
            refs: f.refs,
        }
    }
}

/// allowlist 內單一 ref 的狀態。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefStatusDto {
    pub name: String,
    pub local: Option<String>,
    pub published: Option<String>,
    pub relation: Option<RelationDto>,
    pub conflict: bool,
}

impl From<RefStatus> for RefStatusDto {
    fn from(r: RefStatus) -> Self {
        RefStatusDto {
            name: r.name,
            local: r.local,
            published: r.published,
            relation: r.relation.map(Into::into),
            conflict: r.conflict,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusDto {
    pub fetched: FetchDto,
    pub local: Option<String>,
    pub dirty: bool,
    pub on_branch: bool,
    pub unsupported: Vec<String>,
    pub relation: Option<RelationDto>,
    /// 逐 ref 狀態（分支在前、tag 在後）
    pub refs: Vec<RefStatusDto>,
    /// 待輪替（D20）；不需輪替、尚未發布或離線快取時為 null
    pub rotation: Option<RotationDto>,
}

/// 待輪替的差異（D20）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RotationDto {
    /// 最新物件仍加密給、但本機可信清單已沒有的裝置
    pub extra: Vec<String>,
    /// 本機可信清單有、但最新物件尚未加密給的裝置
    pub missing: Vec<String>,
}

impl From<Rotation> for RotationDto {
    fn from(r: Rotation) -> Self {
        RotationDto {
            extra: r.extra,
            missing: r.missing,
        }
    }
}

impl From<StatusReport> for StatusDto {
    fn from(s: StatusReport) -> Self {
        StatusDto {
            fetched: s.fetched.into(),
            local: s.preflight.local,
            dirty: s.preflight.dirty,
            on_branch: s.preflight.on_branch,
            unsupported: s.preflight.unsupported,
            relation: s.relation.map(Into::into),
            refs: s.refs.into_iter().map(Into::into).collect(),
            rotation: s.rotation.map(Into::into),
        }
    }
}

/// 單一 ref 的 Push 判定。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RefPushResultDto {
    Published { from: Option<String>, to: String },
    UpToDate,
    NotPresent,
    MissingLocal,
    Behind { remote_ahead: u64 },
    Diverged { local_ahead: u64, remote_ahead: u64 },
    Unrelated,
    TagConflict { local: String, published: String },
    TagNotInPublishedHistory,
    CheckpointBlocked { refs: Vec<String> },
}

impl From<RefPushResult> for RefPushResultDto {
    fn from(r: RefPushResult) -> Self {
        match r {
            RefPushResult::Published { from, to } => RefPushResultDto::Published { from, to },
            RefPushResult::UpToDate => RefPushResultDto::UpToDate,
            RefPushResult::NotPresent => RefPushResultDto::NotPresent,
            RefPushResult::MissingLocal => RefPushResultDto::MissingLocal,
            RefPushResult::Behind(b) => RefPushResultDto::Behind { remote_ahead: b },
            RefPushResult::Diverged(a, b) => RefPushResultDto::Diverged {
                local_ahead: a,
                remote_ahead: b,
            },
            RefPushResult::Unrelated => RefPushResultDto::Unrelated,
            RefPushResult::TagConflict { local, published } => {
                RefPushResultDto::TagConflict { local, published }
            }
            RefPushResult::TagNotInPublishedHistory => RefPushResultDto::TagNotInPublishedHistory,
            RefPushResult::CheckpointBlocked(refs) => RefPushResultDto::CheckpointBlocked { refs },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefPushDto {
    pub name: String,
    pub result: RefPushResultDto,
}

impl From<RefPush> for RefPushDto {
    fn from(r: RefPush) -> Self {
        RefPushDto {
            name: r.name,
            result: r.result.into(),
        }
    }
}

/// Push 彙總結果＋逐 ref 明細。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PushReportDto {
    pub outcome: PushResult,
    pub refs: Vec<RefPushDto>,
    /// 這次 Push 開始前另外發布了本機的信任清單檔（獨立的發布，與 Push 結果無關；r1 審查 R7）。
    /// 由介面層依 [`crate::Service::take_trust_published`] 填入；為假時不輸出。
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub trust_published: bool,
}

impl From<PushReport> for PushReportDto {
    fn from(r: PushReport) -> Self {
        PushReportDto {
            outcome: r.outcome.into(),
            refs: r.refs.into_iter().map(Into::into).collect(),
            trust_published: false,
        }
    }
}

/// 單一 ref 的 Pull 結果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RefPullResultDto {
    Created {
        target: String,
    },
    UpToDate,
    FastForwarded {
        from: String,
        to: String,
    },
    LocalAhead {
        local_ahead: u64,
    },
    Diverged {
        local_ahead: u64,
        remote_ahead: u64,
    },
    Unrelated,
    RefusedDirty,
    CheckedOutElsewhere,
    /// 分支已前進，但同步期間被 checkout，該工作區未同步（需要使用者處理）
    AdvancedWorktreeStale {
        from: String,
        to: String,
    },
    TagConflict {
        local: String,
        published: String,
    },
}

impl From<RefPullResult> for RefPullResultDto {
    fn from(r: RefPullResult) -> Self {
        match r {
            RefPullResult::Created(t) => RefPullResultDto::Created { target: t },
            RefPullResult::UpToDate => RefPullResultDto::UpToDate,
            RefPullResult::FastForwarded { from, to } => {
                RefPullResultDto::FastForwarded { from, to }
            }
            RefPullResult::LocalAhead(a) => RefPullResultDto::LocalAhead { local_ahead: a },
            RefPullResult::Diverged(a, b) => RefPullResultDto::Diverged {
                local_ahead: a,
                remote_ahead: b,
            },
            RefPullResult::Unrelated => RefPullResultDto::Unrelated,
            RefPullResult::RefusedDirty => RefPullResultDto::RefusedDirty,
            RefPullResult::CheckedOutElsewhere => RefPullResultDto::CheckedOutElsewhere,
            RefPullResult::AdvancedWorktreeStale { from, to } => {
                RefPullResultDto::AdvancedWorktreeStale { from, to }
            }
            RefPullResult::TagConflict { local, published } => {
                RefPullResultDto::TagConflict { local, published }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefPullDto {
    pub name: String,
    pub result: RefPullResultDto,
}

impl From<RefPull> for RefPullDto {
    fn from(r: RefPull) -> Self {
        RefPullDto {
            name: r.name,
            result: r.result.into(),
        }
    }
}

/// Pull 彙總結果＋逐 ref 明細。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PullReportDto {
    pub outcome: PullResult,
    pub refs: Vec<RefPullDto>,
}

impl From<PullReport> for PullReportDto {
    fn from(r: PullReport) -> Self {
        PullReportDto {
            outcome: r.outcome.into(),
            refs: r.refs.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PushResult {
    Published {
        generation: u64,
        checkpoint: bool,
        attempts: u32,
    },
    NothingToPush,
    RefusedDirty,
    RefusedBehind {
        remote_ahead: u64,
    },
    RefusedDiverged {
        local_ahead: u64,
        remote_ahead: u64,
    },
    RefusedUnrelated,
    RefusedUnborn,
    GaveUp {
        rejections: Vec<String>,
    },
    RefusedTagConflict,
    RefusedTagUnpublishable,
    RefusedCheckpointBlocked {
        refs: Vec<String>,
    },
}

impl From<PushOutcome> for PushResult {
    fn from(o: PushOutcome) -> Self {
        match o {
            PushOutcome::Published {
                generation,
                checkpoint,
                attempts,
            } => PushResult::Published {
                generation,
                checkpoint,
                attempts,
            },
            PushOutcome::NothingToPush => PushResult::NothingToPush,
            PushOutcome::RefusedDirty => PushResult::RefusedDirty,
            PushOutcome::RefusedBehind(b) => PushResult::RefusedBehind { remote_ahead: b },
            PushOutcome::RefusedDiverged(a, b) => PushResult::RefusedDiverged {
                local_ahead: a,
                remote_ahead: b,
            },
            PushOutcome::RefusedUnrelated => PushResult::RefusedUnrelated,
            PushOutcome::RefusedUnborn => PushResult::RefusedUnborn,
            PushOutcome::GaveUp { rejections } => PushResult::GaveUp { rejections },
            PushOutcome::RefusedTagConflict => PushResult::RefusedTagConflict,
            PushOutcome::RefusedTagUnpublishable => PushResult::RefusedTagUnpublishable,
            PushOutcome::RefusedCheckpointBlocked(refs) => {
                PushResult::RefusedCheckpointBlocked { refs }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PullResult {
    NothingPublished,
    Initialized { target: String },
    UpToDate,
    FastForwarded { from: String, to: String },
    LocalAhead { local_ahead: u64 },
    RefusedDiverged { local_ahead: u64, remote_ahead: u64 },
    RefusedUnrelated,
    RefusedDirty,
    RefusedNotOnBranch,
    RefusedCheckedOutElsewhere,
    RefsUpdated { refs: Vec<String> },
    PartiallyRefused { refs: Vec<String> },
}

impl From<PullOutcome> for PullResult {
    fn from(o: PullOutcome) -> Self {
        match o {
            PullOutcome::NothingPublished => PullResult::NothingPublished,
            PullOutcome::Initialized(t) => PullResult::Initialized { target: t },
            PullOutcome::UpToDate => PullResult::UpToDate,
            PullOutcome::FastForwarded { from, to } => PullResult::FastForwarded { from, to },
            PullOutcome::LocalAhead(a) => PullResult::LocalAhead { local_ahead: a },
            PullOutcome::RefusedDiverged(a, b) => PullResult::RefusedDiverged {
                local_ahead: a,
                remote_ahead: b,
            },
            PullOutcome::RefusedUnrelated => PullResult::RefusedUnrelated,
            PullOutcome::RefusedDirty => PullResult::RefusedDirty,
            PullOutcome::RefusedNotOnBranch => PullResult::RefusedNotOnBranch,
            PullOutcome::RefusedCheckedOutElsewhere => PullResult::RefusedCheckedOutElsewhere,
            PullOutcome::RefsUpdated(refs) => PullResult::RefsUpdated { refs },
            PullOutcome::PartiallyRefused(refs) => PullResult::PartiallyRefused { refs },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpKindDto {
    Push,
    Pull,
    Fetch,
    AcceptRevoked,
}

impl From<OpKind> for OpKindDto {
    fn from(k: OpKind) -> Self {
        match k {
            OpKind::Push => OpKindDto::Push,
            OpKind::Pull => OpKindDto::Pull,
            OpKind::Fetch => OpKindDto::Fetch,
            OpKind::AcceptRevoked => OpKindDto::AcceptRevoked,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpStateDto {
    Started,
    Publishing,
    Succeeded,
    Failed,
    Unknown,
}

impl From<OpState> for OpStateDto {
    fn from(s: OpState) -> Self {
        match s {
            OpState::Started => OpStateDto::Started,
            OpState::Publishing => OpStateDto::Publishing,
            OpState::Succeeded => OpStateDto::Succeeded,
            OpState::Failed => OpStateDto::Failed,
            OpState::Unknown => OpStateDto::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OperationDto {
    pub operation_id: String,
    pub kind: OpKindDto,
    pub state: OpStateDto,
    pub base_head: Option<String>,
    pub planned_commit: Option<String>,
    pub generation: Option<u64>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    pub detail: Option<String>,
}

impl From<Operation> for OperationDto {
    fn from(o: Operation) -> Self {
        OperationDto {
            operation_id: o.operation_id,
            kind: o.kind.into(),
            state: o.state.into(),
            base_head: o.base_head,
            planned_commit: o.planned_commit,
            generation: o.generation,
            started_at: o.started_at,
            finished_at: o.finished_at,
            detail: o.detail,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecoveredDto {
    pub operation_id: String,
    pub state: OpStateDto,
}

impl From<Recovered> for RecoveredDto {
    fn from(r: Recovered) -> Self {
        RecoveredDto {
            operation_id: r.operation_id,
            state: r.state.into(),
        }
    }
}

// ───────────── 離線狀態與批次（D19） ─────────────

/// 供顯示的狀態：`fresh` 為剛連網確認；`stale` 為連不上保管庫時的最後確認狀態（未確認）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StatusViewDto {
    Fresh {
        status: StatusDto,
        /// 本次確認寫入的時間（Unix 秒）；此專案尚未發布時為 null
        confirmed_at: Option<i64>,
    },
    Stale {
        status: StatusDto,
        /// 最後確認時間（Unix 秒）
        confirmed_at: i64,
        /// 連不上保管庫的原因（已遮罩）
        reason: String,
    },
}

impl From<crate::StatusView> for StatusViewDto {
    fn from(v: crate::StatusView) -> Self {
        match v {
            crate::StatusView::Fresh {
                report,
                confirmed_at,
            } => StatusViewDto::Fresh {
                status: report.into(),
                confirmed_at,
            },
            crate::StatusView::Stale {
                report,
                confirmed_at,
                reason,
            } => StatusViewDto::Stale {
                status: report.into(),
                confirmed_at,
                reason,
            },
        }
    }
}

/// 批次動作種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchKind {
    Push,
    Pull,
    Fetch,
}

/// 批次中單一專案的結果分類。`all_ok` 只在沒有 `partial`／`refused`／`failed` 時為真。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchStatus {
    /// 有發布或更新，且沒有被略過或被拒的 ref
    Succeeded,
    /// 有發布或更新，但部分 ref 被略過或被拒
    Partial,
    /// 無變化（已是最新）
    Unchanged,
    /// 安全拒絕（落後、分歧、工作區不乾淨等），未變更
    Refused,
    /// 錯誤（含連不上保管庫、路徑未登記或不存在）
    Failed,
    /// 此專案尚未發布，無可取得的內容
    Skipped,
}

/// 批次進度事件：每個專案開始與結束各一次（供桌面程式顯示進度）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchEvent {
    Started {
        index: usize,
        total: usize,
        repo: String,
    },
    Finished {
        index: usize,
        total: usize,
        repo: String,
        status: BatchStatus,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanActionDto {
    Run,
    Skip { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchPlanItemDto {
    pub repo: String,
    pub project_id: Option<String>,
    pub action: PlanActionDto,
}

/// 批次計畫（只是預告；執行時各動作自行重新檢查）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchPlanDto {
    pub kind: BatchKind,
    pub items: Vec<BatchPlanItemDto>,
}

impl From<crate::BatchPlan> for BatchPlanDto {
    fn from(p: crate::BatchPlan) -> Self {
        BatchPlanDto {
            kind: p.kind,
            items: p
                .items
                .into_iter()
                .map(|i| BatchPlanItemDto {
                    repo: i.repo.display().to_string(),
                    project_id: i.project_id,
                    action: match i.action {
                        crate::PlanAction::Run => PlanActionDto::Run,
                        crate::PlanAction::Skip(reason) => PlanActionDto::Skip { reason },
                    },
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BatchOutcomeDto {
    Push {
        report: PushReportDto,
    },
    Pull {
        report: PullReportDto,
    },
    Fetch {
        fetch: FetchDto,
    },
    /// 輪替：不需輪替（或尚未發布），未執行 Push
    NoRotationNeeded,
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchItemDto {
    pub repo: String,
    pub project_id: Option<String>,
    pub status: BatchStatus,
    pub outcome: BatchOutcomeDto,
}

/// 各分類的專案數。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BatchCountsDto {
    pub succeeded: usize,
    pub partial: usize,
    pub unchanged: usize,
    pub refused: usize,
    pub failed: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchResultDto {
    pub kind: BatchKind,
    pub all_ok: bool,
    pub counts: BatchCountsDto,
    pub items: Vec<BatchItemDto>,
    /// 這次操作開始前另外發布了本機的信任清單檔（獨立的發布，與各專案的結果無關）；為假時不輸出
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub trust_published: bool,
}

impl From<crate::BatchResult> for BatchResultDto {
    fn from(r: crate::BatchResult) -> Self {
        let mut counts = BatchCountsDto::default();
        for i in &r.items {
            *match i.status {
                BatchStatus::Succeeded => &mut counts.succeeded,
                BatchStatus::Partial => &mut counts.partial,
                BatchStatus::Unchanged => &mut counts.unchanged,
                BatchStatus::Refused => &mut counts.refused,
                BatchStatus::Failed => &mut counts.failed,
                BatchStatus::Skipped => &mut counts.skipped,
            } += 1;
        }
        BatchResultDto {
            kind: r.kind,
            all_ok: r.all_ok,
            counts,
            items: r
                .items
                .into_iter()
                .map(|i| BatchItemDto {
                    repo: i.repo.display().to_string(),
                    project_id: i.project_id,
                    status: i.status,
                    outcome: match i.outcome {
                        crate::BatchOutcome::Push(r) => BatchOutcomeDto::Push { report: r.into() },
                        crate::BatchOutcome::Pull(r) => BatchOutcomeDto::Pull { report: r.into() },
                        crate::BatchOutcome::Fetch(f) => BatchOutcomeDto::Fetch { fetch: f.into() },
                        crate::BatchOutcome::NoRotationNeeded => BatchOutcomeDto::NoRotationNeeded,
                        crate::BatchOutcome::Error(message) => BatchOutcomeDto::Error { message },
                    },
                })
                .collect(),
            trust_published: r.trust_published,
        }
    }
}

// ───────────── 裝置生命週期（D20） ─────────────

/// 單一專案的輪替預告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RotationStateDto {
    Needed {
        extra: Vec<String>,
        missing: Vec<String>,
    },
    NotNeeded,
    Unpublished,
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RotationItemDto {
    pub repo: String,
    pub project_id: Option<String>,
    pub state: RotationStateDto,
    /// 輪替時會一併發布的本機領先（或尚未發布）的 ref
    pub publishes_local: Vec<String>,
    /// 會擋住完整 checkpoint 的已發布 ref
    pub blocked: Vec<String>,
}

impl From<crate::RotationItem> for RotationItemDto {
    fn from(i: crate::RotationItem) -> Self {
        RotationItemDto {
            repo: i.repo.display().to_string(),
            project_id: i.project_id,
            state: match i.state {
                crate::RotationState::Needed(r) => RotationStateDto::Needed {
                    extra: r.extra,
                    missing: r.missing,
                },
                crate::RotationState::NotNeeded => RotationStateDto::NotNeeded,
                crate::RotationState::Unpublished => RotationStateDto::Unpublished,
                crate::RotationState::Error(message) => RotationStateDto::Error { message },
            },
            publishes_local: i.publishes_local,
            blocked: i.blocked,
        }
    }
}

/// 信任清單檔匯出摘要（不含檔案內容）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrustExportDto {
    pub storage_url: Option<String>,
    pub projects: usize,
    pub skipped_projects: Vec<String>,
}

impl From<&crate::TrustExport> for TrustExportDto {
    fn from(e: &crate::TrustExport) -> Self {
        TrustExportDto {
            storage_url: e.storage_url.clone(),
            projects: e.projects,
            skipped_projects: e.skipped_projects.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrustImportedDto {
    pub signer_device_id: String,
    pub signer_fingerprint: String,
    pub devices: usize,
    pub recovery: usize,
    pub revoked: usize,
    pub kept_revoked: Vec<String>,
    pub added: Vec<String>,
    pub newly_revoked: Vec<String>,
    pub anchors_written: usize,
    pub storage_url_set: Option<String>,
}

impl From<crate::TrustImported> for TrustImportedDto {
    fn from(t: crate::TrustImported) -> Self {
        TrustImportedDto {
            signer_device_id: t.signer_device_id,
            signer_fingerprint: t.signer_fingerprint,
            devices: t.devices,
            recovery: t.recovery,
            revoked: t.revoked,
            kept_revoked: t.kept_revoked,
            added: t.added,
            newly_revoked: t.newly_revoked,
            anchors_written: t.anchors_written,
            storage_url_set: t.storage_url_set,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionInfoDto {
    pub generation: u64,
    pub digest: String,
    pub signer: String,
    pub signer_revoked: bool,
    pub accepted: bool,
    pub storage_commit: String,
}

impl From<VersionInfo> for VersionInfoDto {
    fn from(v: VersionInfo) -> Self {
        VersionInfoDto {
            generation: v.generation,
            digest: v.digest,
            signer: v.signer,
            signer_revoked: v.signer_revoked,
            accepted: v.accepted,
            storage_commit: v.storage_commit,
        }
    }
}

/// 已撤銷簽署者版本的檢視（只讀）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RevokedInspectionDto {
    pub trusted_generation: u64,
    pub trusted_digest: String,
    pub versions: Vec<VersionInfoDto>,
    pub latest_refs: BTreeMap<String, String>,
    pub revoked_count: usize,
}

impl From<RevokedInspection> for RevokedInspectionDto {
    fn from(r: RevokedInspection) -> Self {
        RevokedInspectionDto {
            trusted_generation: r.trusted_generation,
            trusted_digest: r.trusted_digest,
            versions: r.versions.into_iter().map(Into::into).collect(),
            latest_refs: r.latest_refs,
            revoked_count: r.revoked_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AcceptedRevokedDto {
    pub operation_id: String,
    pub generation: u64,
    pub digest: String,
    pub versions: usize,
}

impl From<AcceptedRevoked> for AcceptedRevokedDto {
    fn from(a: AcceptedRevoked) -> Self {
        AcceptedRevokedDto {
            operation_id: a.operation_id,
            generation: a.generation,
            digest: a.digest,
            versions: a.versions,
        }
    }
}

/// 邀請建立結果（D21）。**本模組唯一含祕密的型別**：`code` 是邀請碼，只在建立當下回傳給呼叫端顯示一次，
/// 本機不再保存；刻意不實作 `Debug`／`Clone`。
#[derive(Serialize)]
pub struct InviteCreatedDto {
    pub code: String,
    pub invite_id: String,
    pub device_id: String,
    pub fingerprint: String,
    /// Unix 秒
    pub expires_at: u64,
    pub storage_url: String,
    pub rotation: BatchResultDto,
}

impl From<crate::InviteCreated> for InviteCreatedDto {
    fn from(i: crate::InviteCreated) -> Self {
        InviteCreatedDto {
            code: i.code.to_string(),
            invite_id: i.invite_id,
            device_id: i.device_id,
            fingerprint: i.fingerprint,
            expires_at: i.expires_at,
            storage_url: i.storage_url,
            rotation: i.rotation.into(),
        }
    }
}

/// 信任名單變動通知（D21）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrustNoticeDto {
    pub event_id: i64,
    /// Unix 秒
    pub at: i64,
    /// `device_added`／`recovery_added`／`device_revoked`／`self_revoked`／
    /// `invite_used`／`invite_expired`／`invite_cancelled`
    pub kind: String,
    pub device_id: String,
    /// 消息來源裝置；本機自己的動作為 `null`
    pub source_device_id: Option<String>,
}

impl From<amagi_journal::TrustEvent> for TrustNoticeDto {
    fn from(e: amagi_journal::TrustEvent) -> Self {
        TrustNoticeDto {
            event_id: e.event_id,
            at: e.at,
            kind: e.kind.as_str().to_string(),
            device_id: e.device_id,
            source_device_id: e.source_device_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn t07_t08_batch_and_status_view_serialize_with_kind_tag() {
        let v = serde_json::to_value(BatchEvent::Finished {
            index: 1,
            total: 3,
            repo: "r".into(),
            status: BatchStatus::Partial,
        })
        .unwrap();
        assert_eq!(
            v,
            json!({"kind": "finished", "index": 1, "total": 3, "repo": "r", "status": "partial"})
        );
        let v = serde_json::to_value(BatchOutcomeDto::Error {
            message: "m".into(),
        })
        .unwrap();
        assert_eq!(v, json!({"kind": "error", "message": "m"}));
        let v = serde_json::to_value(PlanActionDto::Skip { reason: "x".into() }).unwrap();
        assert_eq!(v, json!({"kind": "skip", "reason": "x"}));
        assert_eq!(
            serde_json::to_value(BatchKind::Fetch).unwrap(),
            json!("fetch")
        );
    }

    #[test]
    fn d20_rotation_dtos_serialize_with_kind_tag() {
        let v = serde_json::to_value(RotationStateDto::Needed {
            extra: vec!["x".into()],
            missing: vec![],
        })
        .unwrap();
        assert_eq!(v, json!({"kind": "needed", "extra": ["x"], "missing": []}));
        let v = serde_json::to_value(BatchOutcomeDto::NoRotationNeeded).unwrap();
        assert_eq!(v, json!({"kind": "no_rotation_needed"}));
        let v = serde_json::to_value(OpKindDto::from(OpKind::AcceptRevoked)).unwrap();
        assert_eq!(v, json!("accept_revoked"));
    }

    #[test]
    fn s09_visibility_dto_serializes_with_kind_tag() {
        let v = serde_json::to_value(StorageVisibilityDto::from(
            crate::StorageVisibility::Unconfirmed("r".into()),
        ))
        .unwrap();
        assert_eq!(v, json!({"kind": "unconfirmed", "reason": "r"}));
        let v = serde_json::to_value(StorageVisibilityDto::from(crate::StorageVisibility::Local))
            .unwrap();
        assert_eq!(v, json!({"kind": "local"}));
    }

    #[test]
    fn outcomes_serialize_with_kind_tag() {
        let v = serde_json::to_value(PushResult::from(PushOutcome::RefusedDiverged(2, 3))).unwrap();
        assert_eq!(
            v,
            json!({"kind": "refused_diverged", "local_ahead": 2, "remote_ahead": 3})
        );
        let v = serde_json::to_value(PullResult::from(PullOutcome::FastForwarded {
            from: "a".into(),
            to: "b".into(),
        }))
        .unwrap();
        assert_eq!(v, json!({"kind": "fast_forwarded", "from": "a", "to": "b"}));
        let v = serde_json::to_value(RelationDto::from(Relation::Behind(4))).unwrap();
        assert_eq!(v, json!({"kind": "behind", "remote_ahead": 4}));
        let v = serde_json::to_value(OpStateDto::from(OpState::Unknown)).unwrap();
        assert_eq!(v, json!("unknown"));
    }

    #[test]
    fn g07_per_ref_results_serialize_with_kind_tag() {
        let v = serde_json::to_value(PushReportDto::from(PushReport {
            outcome: PushOutcome::RefusedCheckpointBlocked(vec!["refs/heads/dev".into()]),
            refs: vec![
                RefPush {
                    name: "refs/heads/dev".into(),
                    result: RefPushResult::Behind(2),
                },
                RefPush {
                    name: "refs/tags/v1".into(),
                    result: RefPushResult::TagConflict {
                        local: "a".into(),
                        published: "b".into(),
                    },
                },
            ],
        }))
        .unwrap();
        assert_eq!(
            v,
            json!({
                "outcome": {"kind": "refused_checkpoint_blocked", "refs": ["refs/heads/dev"]},
                "refs": [
                    {"name": "refs/heads/dev", "result": {"kind": "behind", "remote_ahead": 2}},
                    {"name": "refs/tags/v1", "result": {"kind": "tag_conflict", "local": "a", "published": "b"}}
                ]
            })
        );
        let v = serde_json::to_value(PullReportDto::from(PullReport {
            outcome: PullOutcome::RefsUpdated(vec!["refs/heads/dev".into()]),
            refs: vec![RefPull {
                name: "refs/heads/dev".into(),
                result: RefPullResult::CheckedOutElsewhere,
            }],
        }))
        .unwrap();
        assert_eq!(
            v,
            json!({
                "outcome": {"kind": "refs_updated", "refs": ["refs/heads/dev"]},
                "refs": [{"name": "refs/heads/dev", "result": {"kind": "checked_out_elsewhere"}}]
            })
        );
    }
}
