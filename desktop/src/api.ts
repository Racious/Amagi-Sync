// 與 Rust 端指令（desktop/src-tauri/src/lib.rs）及服務層 DTO（crates/app-service/src/dto.rs）對應的型別。
import { invoke } from "@tauri-apps/api/core";

export type ErrorKind = "busy" | "not_recipient" | "storage_not_private" | "invalid_input" | "failed";

export interface CmdError {
  kind: ErrorKind;
  message: string;
}

export interface AppInfo {
  initialized: boolean;
  data_dir: string;
  device_id: string | null;
  fingerprint: string | null;
  storage_url: string | null;
}

export interface Project {
  project_id: string;
  repo: string;
  branches: string[];
  tags: string[];
}

export type Relation =
  | { kind: "equal" }
  | { kind: "ahead"; local_ahead: number }
  | { kind: "behind"; remote_ahead: number }
  | { kind: "diverged"; local_ahead: number; remote_ahead: number }
  | { kind: "unrelated" };

export interface RefStatus {
  name: string;
  local: string | null;
  published: string | null;
  relation: Relation | null;
  conflict: boolean;
}

export interface Status {
  fetched: { published: string | null; generation: number | null };
  local: string | null;
  dirty: boolean;
  on_branch: boolean;
  unsupported: string[];
  relation: Relation | null;
  refs: RefStatus[];
  rotation: { extra: string[]; missing: string[] } | null;
}

export type StatusView =
  | { kind: "fresh"; status: Status; confirmed_at: number | null }
  | { kind: "stale"; status: Status; confirmed_at: number; reason: string };

export type PushResult =
  | { kind: "published"; generation: number; checkpoint: boolean; attempts: number }
  | { kind: "nothing_to_push" }
  | { kind: "refused_dirty" }
  | { kind: "refused_behind"; remote_ahead: number }
  | { kind: "refused_diverged"; local_ahead: number; remote_ahead: number }
  | { kind: "refused_unrelated" }
  | { kind: "refused_unborn" }
  | { kind: "gave_up"; rejections: string[] }
  | { kind: "refused_tag_conflict" }
  | { kind: "refused_tag_unpublishable" }
  | { kind: "refused_checkpoint_blocked"; refs: string[] };

export type PullResult =
  | { kind: "nothing_published" }
  | { kind: "initialized"; target: string }
  | { kind: "up_to_date" }
  | { kind: "fast_forwarded"; from: string; to: string }
  | { kind: "local_ahead"; local_ahead: number }
  | { kind: "refused_diverged"; local_ahead: number; remote_ahead: number }
  | { kind: "refused_unrelated" }
  | { kind: "refused_dirty" }
  | { kind: "refused_not_on_branch" }
  | { kind: "refused_checked_out_elsewhere" }
  | { kind: "refs_updated"; refs: string[] }
  | { kind: "partially_refused"; refs: string[] };

/** 單一 ref 的 Push 判定（dto.rs `RefPushResultDto`）。 */
export type RefPushResult =
  | { kind: "published"; from: string | null; to: string }
  | { kind: "up_to_date" }
  | { kind: "not_present" }
  | { kind: "missing_local" }
  | { kind: "behind"; remote_ahead: number }
  | { kind: "diverged"; local_ahead: number; remote_ahead: number }
  | { kind: "unrelated" }
  | { kind: "tag_conflict"; local: string; published: string }
  | { kind: "tag_not_in_published_history" }
  | { kind: "checkpoint_blocked"; refs: string[] };

/** 單一 ref 的 Pull 結果（dto.rs `RefPullResultDto`）。 */
export type RefPullResult =
  | { kind: "created"; target: string }
  | { kind: "up_to_date" }
  | { kind: "fast_forwarded"; from: string; to: string }
  | { kind: "local_ahead"; local_ahead: number }
  | { kind: "diverged"; local_ahead: number; remote_ahead: number }
  | { kind: "unrelated" }
  | { kind: "refused_dirty" }
  | { kind: "checked_out_elsewhere" }
  | { kind: "advanced_worktree_stale"; from: string; to: string }
  | { kind: "tag_conflict"; local: string; published: string };

/** 彙總結果只代表主要分支；是否全部完成須看 `refs` 逐項。 */
export interface PushReport {
  outcome: PushResult;
  refs: { name: string; result: RefPushResult }[];
  /** 這次 Push 開始前另外發布了本機的信任清單檔（與 Push 的結果無關）；沒有時不帶此欄 */
  trust_published?: boolean;
}

export interface PullReport {
  outcome: PullResult;
  refs: { name: string; result: RefPullResult }[];
}

// ───────────── D21：第一次設定、邀請、可取回專案、通知 ─────────────

export interface InitDone {
  git_path: string;
  git_version: string;
}

export interface Joined {
  device_id: string;
  fingerprint: string;
  inviter_device_id: string;
  inviter_fingerprint: string;
  devices: number;
  anchors_written: number;
  git_path: string;
  data_dir: string;
}

export type BatchStatus = "succeeded" | "partial" | "unchanged" | "refused" | "failed" | "skipped";

export type BatchOutcome =
  | { kind: "push"; report: PushReport }
  | { kind: "pull"; report: PullReport }
  | { kind: "fetch" }
  | { kind: "no_rotation_needed" }
  | { kind: "error"; message: string };

export interface BatchItem {
  repo: string;
  project_id: string | null;
  status: BatchStatus;
  outcome: BatchOutcome;
}

/** 逐專案結果（dto.rs `BatchResultDto`）；`all_ok` 只在沒有部分完成、被拒或失敗時為真。 */
export interface BatchResult {
  all_ok: boolean;
  items: BatchItem[];
  /** 這次操作開始前另外發布了本機的信任清單檔（與各專案的結果無關）；沒有時不帶此欄 */
  trust_published?: boolean;
}

/** 邀請建立結果；`code` 只在此出現一次。 */
export interface InviteCreated {
  code: string;
  invite_id: string;
  device_id: string;
  fingerprint: string;
  expires_at: number;
  storage_url: string;
  rotation: BatchResult;
}

export interface InviteInfo {
  invite_id: string;
  device_id: string;
  fingerprint: string;
  created_at: number;
  expires_at: number;
  published: boolean;
  /** 已按過取消、尚未在保管庫完成（完成前該裝置尚未撤銷）；沒有時不帶此欄 */
  cancel_requested?: boolean;
}

export interface InviteCancelled {
  device_id: string;
  /** 非 null：取消只登記了，尚未完成（原因）；替邀請產生的裝置此時尚未撤銷 */
  pending: string | null;
  /** 非 null：已取消並在本機撤銷，但還無法確認其他電腦已得知（原因）；之後同步時會再核對並通知 */
  unannounced: string | null;
  /** 替邀請產生的裝置是否已在這台電腦撤銷（取消未完成時也可能已另行撤銷） */
  revoked: boolean;
  /** 途中另外發布了這台電腦的信任清單 */
  trust_published: boolean;
}

export interface AvailableProject {
  project_id: string;
  /** 發布端的資料夾名；只供顯示 */
  name: string | null;
  generation: number;
  branches: string[];
  tags: string[];
  signer_device_id: string;
  published_at: number;
  /** 已登記在本機時為本機路徑 */
  registered_at: string | null;
}

export interface AvailableProjects {
  projects: AvailableProject[];
  not_for_this_device: number;
  unverified: number;
}

export interface Restored {
  project: Project;
  result: PullResult;
}

/** 接上既有資料夾的結果；`status_note` 為接上後補查狀態失敗的說明（r5 審查 I1） */
export interface Attached {
  project: Project;
  status_note: string | null;
}

export interface TrustNotice {
  event_id: number;
  at: number;
  /** device_added／recovery_added／device_revoked／self_revoked／invite_used／invite_expired／invite_cancelled */
  kind: string;
  device_id: string;
  source_device_id: string | null;
}

/** 可安裝的新版（D22 自動更新） */
export interface UpdateInfo {
  version: string;
  current: string;
  /** 發布說明；發布端未提供時為 null */
  notes: string | null;
}

/** `update_install` 未安裝就返回的原因：更新來源已換成另一個版本，或已無新版 */
export type UpdateInstallOutcome = { kind: "changed"; info: UpdateInfo } | { kind: "gone" };

/** 下載進度事件（`update-progress`）的內容；`total` 未知時為 null */
export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export const UPDATE_PROGRESS_EVENT = "update-progress";

const ERROR_KINDS: readonly ErrorKind[] = [
  "busy",
  "not_recipient",
  "storage_not_private",
  "invalid_input",
  "failed",
];

function isErrorKind(k: unknown): k is ErrorKind {
  return typeof k === "string" && (ERROR_KINDS as readonly string[]).includes(k);
}

/** 把 invoke 拋出的值整理成 CmdError（非預期形狀時歸為一般錯誤）。 */
export function toCmdError(e: unknown): CmdError {
  if (typeof e === "object" && e !== null && "kind" in e && "message" in e) {
    const { kind, message } = e as { kind: unknown; message: unknown };
    if (typeof message === "string") {
      // 不認得的種類一律當作一般錯誤，不讓它落到沒有對應文字的分支
      return { kind: isErrorKind(kind) ? kind : "failed", message };
    }
  }
  return { kind: "failed", message: typeof e === "string" ? e : "發生未預期的錯誤" };
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listProjects: () => invoke<Project[]>("list_projects"),
  projectStatus: (repo: string) => invoke<StatusView>("project_status", { repo }),
  projectAdd: (repo: string, branch: string) => invoke<Project>("project_add", { repo, branch }),
  push: (repo: string, allowDirty: boolean) => invoke<PushReport>("push", { repo, allowDirty }),
  pull: (repo: string) => invoke<PullReport>("pull", { repo }),
  init: () => invoke<InitDone>("init"),
  storageAdd: (url: string) => invoke<null>("storage_add", { url }),
  join: (storageUrl: string, code: string) => invoke<Joined>("join", { storageUrl, code }),
  inviteCreate: (allowDirty: boolean) => invoke<InviteCreated>("invite_create", { allowDirty }),
  invites: () => invoke<InviteInfo[]>("invites"),
  inviteCancel: (id: string) => invoke<InviteCancelled>("invite_cancel", { id }),
  availableProjects: () => invoke<AvailableProjects>("available_projects"),
  restore: (projectId: string, repo: string, branch: string) =>
    invoke<Restored>("restore", { projectId, repo, branch }),
  attach: (projectId: string, repo: string, branch: string) =>
    invoke<Attached>("attach", { projectId, repo, branch }),
  rotate: (repo: string, allowDirty: boolean) => invoke<BatchResult>("rotate", { repo, allowDirty }),
  trustNotices: () => invoke<TrustNotice[]>("trust_notices"),
  trustNoticesAck: (upToEventId: number) => invoke<number>("trust_notices_ack", { upToEventId }),
  appVersion: () => invoke<string>("app_version"),
  updateCheck: () => invoke<UpdateInfo | null>("update_check"),
  /** 成功時程式會被安裝程式結束或自行重新啟動，不會回傳；有回傳代表沒有安裝 */
  updateInstall: () => invoke<UpdateInstallOutcome>("update_install"),
};
