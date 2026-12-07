// 狀態與結果的文字呈現。只依型別化欄位判斷，不解析訊息字串。
//
// 多分支／tag 專案：彙總欄位（`status.relation`、`report.outcome`）只代表主要分支，
// 整體是否完成一律逐 ref 判斷——只有全部 ref 都相等才顯示「已同步」，
// 有任何 ref 被略過或被拒就不顯示為成功。
import type {
  CmdError,
  PullReport,
  PullResult,
  PushReport,
  PushResult,
  RefPullResult,
  RefPushResult,
  RefStatus,
  Status,
  StatusView,
} from "./api.ts";

export type Tone = "ok" | "up" | "down" | "div" | "fail" | "mute";

export interface StateLabel {
  tone: Tone;
  icon: string;
  text: string;
  /** 建議的下一步；沒有時兩個按鈕皆為一般樣式 */
  suggest: "push" | "pull" | null;
}

/** `refs/heads/dev` → `dev`；`refs/tags/v1` → `tag v1`。 */
export function refName(full: string): string {
  if (full.startsWith("refs/heads/")) return full.slice("refs/heads/".length);
  if (full.startsWith("refs/tags/")) return `tag ${full.slice("refs/tags/".length)}`;
  return full;
}

/** 單一 ref 的狀態。 */
export function refState(r: RefStatus): StateLabel {
  if (r.conflict) {
    return { tone: "div", icon: "⑂", text: "與保管庫的 tag 不同", suggest: null };
  }
  if (r.local === null) {
    return r.published === null
      ? { tone: "mute", icon: "–", text: "尚未建立", suggest: null }
      : { tone: "down", icon: "↓", text: "待下載（本機尚無）", suggest: "pull" };
  }
  if (r.published === null) {
    return { tone: "up", icon: "↑", text: "尚未發布", suggest: "push" };
  }
  const rel = r.relation;
  if (rel === null) {
    // tag 沒有先後關係：只分相同與不同
    return r.local === r.published
      ? { tone: "ok", icon: "✓", text: "已同步", suggest: null }
      : { tone: "div", icon: "⑂", text: "與保管庫不同", suggest: null };
  }
  switch (rel.kind) {
    case "equal":
      return { tone: "ok", icon: "✓", text: "已同步", suggest: null };
    case "ahead":
      return { tone: "up", icon: "↑", text: `待上傳 ${rel.local_ahead}`, suggest: "push" };
    case "behind":
      return { tone: "down", icon: "↓", text: `待下載 ${rel.remote_ahead}`, suggest: "pull" };
    case "diverged":
      return {
        tone: "div",
        icon: "⑂",
        text: `版本分歧（本機多 ${rel.local_ahead}、保管庫多 ${rel.remote_ahead}）`,
        suggest: null,
      };
    case "unrelated":
      return { tone: "div", icon: "⑂", text: "無共同歷史", suggest: null };
  }
}

/** 整個專案的狀態：彙總 allowlist 內所有 ref。 */
export function stateOf(s: Status): StateLabel {
  if (s.unsupported.length > 0) {
    return { tone: "mute", icon: "⊘", text: "無法同步", suggest: null };
  }
  if (s.refs.length === 0) {
    // 沒有逐 ref 資料就無從確認，不得顯示為已同步
    return { tone: "mute", icon: "–", text: "尚無法比較", suggest: null };
  }
  const states = s.refs.map(refState);
  if (states.length === 1) return states[0];

  const pending = states.filter((x) => x.tone !== "ok");
  if (pending.length === 0) {
    return { tone: "ok", icon: "✓", text: "已同步", suggest: null };
  }
  const count = `${pending.length}／${states.length} 個`;
  if (pending.every((x) => x.tone === "up")) {
    return { tone: "up", icon: "↑", text: `待上傳（${count}）`, suggest: "push" };
  }
  if (pending.every((x) => x.tone === "down")) {
    return { tone: "down", icon: "↓", text: `待下載（${count}）`, suggest: "pull" };
  }
  return { tone: "div", icon: "⑂", text: `各分支狀態不同（${count}未同步）`, suggest: null };
}

/** 多 ref 專案的逐項狀態（單一 ref 時不另列）。 */
export function refLines(s: Status): string[] {
  if (s.refs.length <= 1) return [];
  return s.refs.map((r) => `${refName(r.name)}：${refState(r).text}`);
}

export function formatTime(secs: number): string {
  return new Intl.DateTimeFormat("zh-TW", { dateStyle: "short", timeStyle: "short" }).format(
    new Date(secs * 1000),
  );
}

/** 狀態下方的補充說明（未確認、不支援原因、未提交變更、待輪替）。 */
export function notesOf(v: StatusView): string[] {
  const s = v.status;
  const notes: string[] = [];
  if (v.kind === "stale") {
    notes.push(`未確認：連不上保管庫，以下為 ${formatTime(v.confirmed_at)} 最後確認的狀態`);
  }
  if (s.unsupported.length > 0) {
    notes.push(`不支援：${s.unsupported.join("；")}`);
  }
  if (!s.on_branch && s.local !== null) {
    notes.push("目前不在同步的分支上");
  }
  if (s.dirty) {
    notes.push("有未提交的變更（只會同步已提交的內容）");
  }
  if (s.rotation !== null) {
    notes.push("裝置清單有變動，需要輪替：請在命令列執行 amagi-sync device rotate");
  }
  return notes;
}

export interface Message {
  tone: "ok" | "refused" | "error";
  text: string;
  /** 多 ref 時的逐項結果 */
  details: string[];
}

function plain(tone: Message["tone"], text: string): Message {
  return { tone, text, details: [] };
}

function pushOutcomeText(o: PushResult): { tone: Message["tone"]; text: string } {
  switch (o.kind) {
    case "published":
      return {
        tone: "ok",
        text: `已發布第 ${o.generation} 代${o.checkpoint ? "（完整版本）" : ""}，並已確認保管庫可讀`,
      };
    case "nothing_to_push":
      return { tone: "ok", text: "已是最新，無需發布" };
    case "refused_dirty":
      return { tone: "refused", text: "工作區有未提交的變更，尚未發布" };
    case "refused_behind":
      return { tone: "refused", text: `本機落後保管庫 ${o.remote_ahead} 個 commit，請先 Pull；未發布` };
    case "refused_diverged":
      return {
        tone: "refused",
        text: `版本分歧（本機多 ${o.local_ahead}、保管庫多 ${o.remote_ahead}）；未發布。請以 SourceTree 合併 refs/remotes/amagi 後再 Push`,
      };
    case "refused_unrelated":
      return { tone: "refused", text: "本機與保管庫的版本沒有共同歷史；未發布" };
    case "refused_unborn":
      return { tone: "refused", text: "同步的分支還沒有任何 commit；未發布" };
    case "gave_up":
      return { tone: "refused", text: "保管庫持續被其他裝置搶先發布，已停止重試；未發布，請稍後再試" };
    case "refused_tag_conflict":
      return { tone: "refused", text: "本機 tag 與已發布的同名 tag 不同（已發布的 tag 不可移動）；未發布" };
    case "refused_tag_unpublishable":
      return { tone: "refused", text: "tag 指向的 commit 不在已發布分支的歷史內；未發布" };
    case "refused_checkpoint_blocked":
      return {
        tone: "refused",
        text: `需要發布完整版本，但下列分支在本機不是最新：${o.refs.map(refName).join("、")}；未發布，請先 Pull`,
      };
  }
}

/** 單一 ref 的 Push 結果；`blocked` 與服務層 `push_ref_blocked` 的判定一致。 */
export function pushRefText(r: RefPushResult): { blocked: boolean; text: string } {
  switch (r.kind) {
    case "published":
      return { blocked: false, text: r.from === null ? "已發布（新）" : "已發布" };
    case "up_to_date":
      return { blocked: false, text: "已是最新" };
    case "not_present":
      return { blocked: false, text: "本機沒有，略過" };
    case "missing_local":
      return { blocked: false, text: "保管庫已有但本機沒有，可 Pull 建立" };
    case "behind":
      return { blocked: true, text: `落後 ${r.remote_ahead} 個 commit，未發布（請先 Pull）` };
    case "diverged":
      return {
        blocked: true,
        text: `版本分歧（本機多 ${r.local_ahead}、保管庫多 ${r.remote_ahead}），未發布`,
      };
    case "unrelated":
      return { blocked: true, text: "與保管庫的版本沒有共同歷史，未發布" };
    case "tag_conflict":
      return { blocked: true, text: "與已發布的同名 tag 不同，未發布" };
    case "tag_not_in_published_history":
      return { blocked: true, text: "指向的 commit 不在已發布分支的歷史內，未發布" };
    case "checkpoint_blocked":
      return { blocked: true, text: `需要完整版本，被 ${r.refs.map(refName).join("、")} 擋住，未發布` };
  }
}

export function pushMessage(report: PushReport): Message {
  const base = pushOutcomeText(report.outcome);
  const items = report.refs.map((r) => ({ name: refName(r.name), ...pushRefText(r.result) }));
  const details = items.length > 1 ? items.map((i) => `${i.name}：${i.text}`) : [];
  const blocked = items.filter((i) => i.blocked);
  // 主要分支已發布，但其他 ref 被略過或被拒：只算部分完成，不顯示為成功
  if (report.outcome.kind === "published" && blocked.length > 0) {
    return {
      tone: "refused",
      text: `部分完成：${base.text}；但 ${blocked.map((i) => i.name).join("、")} 未發布`,
      details,
    };
  }
  return { ...base, details };
}

function pullOutcomeText(o: PullResult): { tone: Message["tone"]; text: string } {
  switch (o.kind) {
    case "nothing_published":
      return { tone: "ok", text: "此專案尚未發布，沒有可下載的版本" };
    case "initialized":
      return { tone: "ok", text: `已建立分支於 ${o.target.slice(0, 7)}` };
    case "up_to_date":
      return { tone: "ok", text: "已是最新" };
    case "fast_forwarded":
      return { tone: "ok", text: `已更新：${o.from.slice(0, 7)} → ${o.to.slice(0, 7)}` };
    case "local_ahead":
      return { tone: "ok", text: `本機領先 ${o.local_ahead} 個 commit，可以 Push；工作區未變更` };
    case "refused_diverged":
      return {
        tone: "refused",
        text: `版本分歧（本機多 ${o.local_ahead}、保管庫多 ${o.remote_ahead}）；工作區未變更。已更新 refs/remotes/amagi，請以 SourceTree 手動合併`,
      };
    case "refused_unrelated":
      return { tone: "refused", text: "本機與保管庫的版本沒有共同歷史；工作區未變更" };
    case "refused_dirty":
      return { tone: "refused", text: "工作區有未提交的變更；工作區未變更。請先提交後再 Pull" };
    case "refused_not_on_branch":
      return { tone: "refused", text: "目前不在同步的分支上；工作區未變更" };
    case "refused_checked_out_elsewhere":
      return { tone: "refused", text: "分支正被其他 worktree 使用；未更新" };
    case "refs_updated":
      return { tone: "ok", text: `已更新：${o.refs.map(refName).join("、")}` };
    case "partially_refused":
      return {
        tone: "refused",
        text: `部分完成：${o.refs.map(refName).join("、")} 未更新或需要處理；其餘已處理`,
      };
  }
}

/** 單一 ref 的 Pull 結果；`blocked` 與服務層批次分類中「被拒」的判定一致。 */
export function pullRefText(r: RefPullResult): { blocked: boolean; text: string } {
  switch (r.kind) {
    case "created":
      return { blocked: false, text: `已建立於 ${r.target.slice(0, 7)}` };
    case "up_to_date":
      return { blocked: false, text: "已是最新" };
    case "fast_forwarded":
      return { blocked: false, text: `已更新：${r.from.slice(0, 7)} → ${r.to.slice(0, 7)}` };
    case "local_ahead":
      return { blocked: false, text: `本機領先 ${r.local_ahead} 個 commit，可以 Push` };
    case "diverged":
      return {
        blocked: true,
        text: `版本分歧（本機多 ${r.local_ahead}、保管庫多 ${r.remote_ahead}），未變更`,
      };
    case "unrelated":
      return { blocked: true, text: "沒有共同歷史，未變更" };
    case "refused_dirty":
      return { blocked: true, text: "工作區有未提交的變更，未變更" };
    case "checked_out_elsewhere":
      return { blocked: true, text: "正被 checkout（其他 worktree，或同步期間切到此分支），未變更" };
    case "advanced_worktree_stale":
      return {
        blocked: true,
        text: `分支已前進（${r.from.slice(0, 7)} → ${r.to.slice(0, 7)}），但同步期間它被 checkout，該工作區未同步：請確認沒有未提交的變更後，在該工作區重新 checkout 此分支`,
      };
    case "tag_conflict":
      return { blocked: true, text: "本機 tag 與已發布的不同，不覆寫" };
  }
}

export function pullMessage(report: PullReport): Message {
  const base = pullOutcomeText(report.outcome);
  const items = report.refs.map((r) => ({ name: refName(r.name), ...pullRefText(r.result) }));
  const details = items.length > 1 ? items.map((i) => `${i.name}：${i.text}`) : [];
  const blocked = items.filter((i) => i.blocked);
  // 彙總結果看似成功，但有 ref 被拒：不顯示為成功
  if (base.tone === "ok" && blocked.length > 0) {
    return {
      tone: "refused",
      text: `部分完成：${base.text}；但 ${blocked.map((i) => i.name).join("、")} 未更新或需要處理`,
      details,
    };
  }
  return { ...base, details };
}

export function errorMessage(e: CmdError): Message {
  switch (e.kind) {
    case "busy":
    case "invalid_input":
      return plain("refused", e.message);
    case "storage_not_private":
      return plain(
        "refused",
        `${e.message}。請確認保管庫是 GitHub Private repository，且本機可連上 api.github.com`,
      );
    case "not_recipient":
    case "failed":
      return plain("error", e.message);
  }
}

export function folderName(repo: string): string {
  const parts = repo.split(/[\\/]/).filter((p) => p.length > 0);
  return parts[parts.length - 1] ?? repo;
}
