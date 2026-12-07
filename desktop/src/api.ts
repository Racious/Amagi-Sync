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
}

export interface PullReport {
  outcome: PullResult;
  refs: { name: string; result: RefPullResult }[];
}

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
};
