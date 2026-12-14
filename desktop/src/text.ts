// 狀態與結果的文字呈現。只依型別化欄位判斷，不解析訊息字串。
//
// 多分支／tag 專案：彙總欄位（`status.relation`、`report.outcome`）只代表主要分支，
// 整體是否完成一律逐 ref 判斷——只有全部 ref 都相等才顯示「已同步」，
// 有任何 ref 被略過或被拒就不顯示為成功。
import type {
  AvailableProject,
  AvailableProjects,
  BatchResult,
  CmdError,
  InitDone,
  InviteCancelled,
  Joined,
  PullReport,
  PullResult,
  PushReport,
  PushResult,
  RefPullResult,
  RefPushResult,
  RefStatus,
  Status,
  StatusView,
  TrustNotice,
  UpdateInfo,
  UpdateInstallOutcome,
  UpdateProgress,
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
    notes.push("裝置清單有變動，需要重新加密（輪替）：請按此專案的「重新加密」");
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

/** 發布類操作開始前另外發布了本機的信任清單檔時的說明。那是獨立的發布：即使操作被拒、待確認或失敗，它也已寫入保管庫。 */
export const TRUST_PUBLISHED_NOTE =
  "另已發布這台電腦的信任清單（讓其他電腦得知可信清單；與這次操作的結果無關）";

/** 在訊息的明細補上「另外發布了信任清單」（已有就不重複）。 */
export function withTrustNote(m: Message, noted: boolean): Message {
  if (!noted || m.details.includes(TRUST_PUBLISHED_NOTE)) {
    return m;
  }
  return { ...m, details: [...m.details, TRUST_PUBLISHED_NOTE] };
}

/** 操作被未提交變更擋下、等待確認，但信任清單已先發布：專案內容尚未發布，這件事仍要讓使用者知道。 */
function trustOnlyMessage(): Message {
  return plain(
    "ok",
    "已發布這台電腦的信任清單（讓其他電腦得知可信清單）；專案內容尚未發布，請看上方的確認",
  );
}

export interface PushView {
  /** 因未提交變更被擋下，需使用者確認後重試 */
  confirmDirty: boolean;
  message: Message | null;
  /** 信任清單已發布、但結果還在等確認：確認後的結果要接著交代（那一次不會再回報） */
  trustNoted: boolean;
}

/**
 * Push 在畫面上的結果。`carried`：這是確認未提交變更後的重試，且前一次已發布信任清單。
 * 信任清單的發布不可因為「先要確認」而從畫面上消失（r2 審查 F6）。
 */
export function pushView(report: PushReport, carried: boolean): PushView {
  const noted = report.trust_published === true || carried;
  if (report.outcome.kind === "refused_dirty") {
    return { confirmDirty: true, message: noted ? trustOnlyMessage() : null, trustNoted: noted };
  }
  return {
    confirmDirty: false,
    message: withTrustNote(pushMessage(report), noted),
    trustNoted: false,
  };
}

export function pushMessage(report: PushReport): Message {
  const base = pushOutcomeText(report.outcome);
  const items = report.refs.map((r) => ({ name: refName(r.name), ...pushRefText(r.result) }));
  const details = items.length > 1 ? items.map((i) => `${i.name}：${i.text}`) : [];
  if (report.trust_published === true) {
    details.push(TRUST_PUBLISHED_NOTE);
  }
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

// ───────────── D21：第一次設定、邀請、可取回專案、通知 ─────────────

/** 裝置或專案 ID 的短寫（顯示用；完整 ID 以命令列查詢）。 */
export function shortId(id: string): string {
  return id.length > 8 ? `${id.slice(0, 8)}…` : id;
}

export function initMessage(done: InitDone): Message {
  return plain(
    "ok",
    `已完成初始化。使用的 Git：${done.git_path}（${done.git_version}）— 請確認這是您信任的 Git。接下來請設定保管庫位址`,
  );
}

export function joinedMessage(j: Joined): Message {
  return plain(
    "ok",
    `已加入：這台電腦現在信任 ${j.devices} 台裝置（含本機），邀請來自裝置 ${shortId(j.inviter_device_id)}`,
  );
}

/**
 * 接上既有資料夾：只是登記，內容是否一致要看接著顯示的狀態。接上後補查狀態失敗時要照實交代——
 * 之後畫面的重新查詢即使成功，也不可把這次的失敗原因蓋掉（r5 審查 I1）。
 */
export function attachMessage(repo: string, statusNote: string | null = null): Message {
  if (statusNote !== null) {
    return plain("refused", `已接上既有資料夾 ${repo}；${statusNote}。請看下方狀態，需要時按 Pull 與保管庫對齊`);
  }
  return plain("ok", `已接上既有資料夾 ${repo}；請看下方狀態，需要時按 Pull 與保管庫對齊`);
}

/**
 * 取消邀請。邀請包確定從保管庫刪除後才撤銷替它產生的裝置——新電腦若已搶先加入，取消不該變成
 * 撤銷一台正在使用的電腦。所以收尾未完成時只能說「已登記」，不可說成已取消或已撤銷（r2 審查 F1）。
 */
export function cancelledMessage(c: InviteCancelled): Message {
  const dev = shortId(c.device_id);
  if (c.pending !== null) {
    // 裝置已另行撤銷（手動撤銷等）時不可說成尚未撤銷（r4 審查 H3）。本機紀錄還在不代表邀請包還在保管庫，
    // 已撤銷時發布的清單是否含撤銷也看先後：兩者都不斷言（r5 審查 I2）
    if (c.revoked) {
      const published = c.trust_published ? "（另已發布這台電腦的信任清單）" : "";
      return plain(
        "refused",
        `已登記取消，但收尾還沒確認（${c.pending}）：裝置 ${dev} 已在這台電腦撤銷，之後同步時會自動完成${published}`,
      );
    }
    const extra = c.trust_published ? "（另已發布這台電腦的信任清單，但還不含這筆取消）" : "";
    return plain(
      "refused",
      `已登記取消，但還沒完成（${c.pending}）：之後同步時會自動完成。完成前邀請碼仍可能被使用，替它產生的裝置 ${dev} 也尚未撤銷${extra}`,
    );
  }
  // 撤銷已在這台電腦生效，但還無法確認其他電腦已得知（r3 審查 G4、r4 審查 H3）：不可說成都已得知，
  // 也不可斷言尚未通知（同步出錯時可能其實已發布）
  if (c.unannounced !== null) {
    return plain(
      "ok",
      `已取消邀請，並在這台電腦撤銷裝置 ${dev}；但還無法確認其他電腦已得知（${c.unannounced}），之後同步時會再核對並通知`,
    );
  }
  return plain("ok", `已取消邀請，並撤銷替它產生的裝置 ${dev}；其他電腦下次同步時會得知`);
}

/** 信任名單變動通知的文字；不認得的種類也要有文字。 */
export function noticeText(n: TrustNotice): string {
  const dev = shortId(n.device_id);
  const from = n.source_device_id === null ? "" : `（消息來自裝置 ${shortId(n.source_device_id)}）`;
  switch (n.kind) {
    case "device_added":
      return `新裝置 ${dev} 已加入可信清單${from}。專案顯示需要重新加密時，請按該專案的「重新加密」；不認得這台裝置請在命令列以 amagi-sync device revoke 撤銷`;
    case "recovery_added":
      return `新增了復原金鑰 ${dev}${from}`;
    case "device_revoked":
      return `裝置 ${dev} 已被撤銷${from}：之後發布的內容不再加密給它`;
    case "self_revoked":
      return `這台電腦已被其他裝置列為已撤銷${from}：之後發布的內容不再加密給這台電腦`;
    case "invite_used":
      return `邀請已被使用：新電腦 ${dev} 已加入`;
    case "invite_expired":
      return `邀請逾期未使用，已作廢並撤銷替它產生的裝置 ${dev}`;
    case "invite_cancelled":
      return `邀請已取消（裝置 ${dev}）`;
    default:
      return `信任名單有變動：${dev}${from}`;
  }
}

/** 邀請時逐專案的重新加密結果。 */
export function inviteRotationLines(result: BatchResult): { ok: boolean; text: string }[] {
  return result.items.map((i) => {
    const name = folderName(i.repo);
    if (i.status === "succeeded") {
      return { ok: true, text: `${name}：已重新加密，新電腦可以取回` };
    }
    if (i.status === "unchanged" || i.status === "skipped") {
      return { ok: true, text: `${name}：不需重新加密（尚未發布，或已包含新電腦）` };
    }
    const detail =
      i.outcome.kind === "push"
        ? pushMessage(i.outcome.report).text
        : i.outcome.kind === "error"
          ? i.outcome.message
          : "未取得結果";
    return { ok: false, text: `${name}：尚未重新加密——${detail}` };
  });
}

export type RotateOutcome = PushView;

/**
 * 單一專案「重新加密」的結果。只有確實發布了才顯示為完成。
 * `carried` 同 [`pushView`]：不論結果是完成、被拒、待確認或失敗，信任清單已發布就要交代。
 */
export function rotateOutcome(result: BatchResult, carried = false): RotateOutcome {
  const noted = result.trust_published === true || carried;
  const done = (m: Message): RotateOutcome => ({
    confirmDirty: false,
    message: withTrustNote(m, noted),
    trustNoted: false,
  });
  const item = result.items[0];
  if (item === undefined) {
    return done(plain("error", "沒有取得重新加密的結果，請重新整理確認目前狀態"));
  }
  const o = item.outcome;
  switch (o.kind) {
    case "no_rotation_needed":
      return done(plain("ok", "不需要重新加密"));
    case "error":
      return done(plain("error", o.message));
    case "push": {
      if (o.report.outcome.kind === "refused_dirty") {
        return { confirmDirty: true, message: noted ? trustOnlyMessage() : null, trustNoted: noted };
      }
      const m = pushMessage(o.report);
      if (m.tone === "ok" && item.status === "succeeded") {
        return done({ ...m, text: `已重新加密：${m.text}` });
      }
      return done(m);
    }
    default:
      return done(plain("error", "重新加密回傳了非預期的結果，請重新整理確認目前狀態"));
  }
}

/** 取回結果：只有確實建立了分支才顯示為已取回。 */
export function restoreMessage(branch: string, repo: string, result: PullResult): Message {
  if (result.kind === "initialized") {
    return plain("ok", `已取回專案：${branch} 位於 ${repo}`);
  }
  const base = pullOutcomeText(result);
  return plain(
    base.tone === "error" ? "error" : "refused",
    `專案已登記，但沒有取回內容：${base.text}`,
  );
}

export function availableLabel(p: AvailableProject): string {
  return p.name ?? `未命名專案 ${shortId(p.project_id)}`;
}

/** 預設取回的分支：有 main 用 main，否則第一個。 */
export function defaultBranch(p: AvailableProject): string {
  return p.branches.includes("main") ? "main" : (p.branches[0] ?? "main");
}

export function availableNotes(a: AvailableProjects): string[] {
  const notes: string[] = [];
  if (a.not_for_this_device > 0) {
    notes.push(
      `另有 ${a.not_for_this_device} 個專案尚未加密給這台電腦：請在已有該專案的電腦上按「重新加密」（或 Push 一次），再回到這裡按「重新整理」`,
    );
  }
  if (a.unverified > 0) {
    notes.push(`另有 ${a.unverified} 個專案未通過驗證（簽署的裝置不在可信清單，或內容無效），未列出`);
  }
  return notes;
}

/** `D:\a\b` → `D:\a`；沒有上層時為 null。 */
export function parentDir(repo: string): string | null {
  const i = Math.max(repo.lastIndexOf("\\"), repo.lastIndexOf("/"));
  return i > 0 ? repo.slice(0, i) : null;
}

/** 專案名稱來自保管庫，只在它是單純的資料夾名時才用來組成建議路徑。 */
function safeFolderName(name: string | null): string | null {
  if (name === null || name === "." || name === "..") return null;
  if (/[\\/:*?"<>|]/.test(name) || /[. ]$/.test(name)) return null;
  return name;
}

/** 建議的取回位置（使用者可改）：與本機既有專案放在同一個上層資料夾。沒有依據時留空。 */
export function suggestDest(base: string | null, p: AvailableProject): string {
  if (base === null) return "";
  const sep = base.includes("\\") ? "\\" : "/";
  return `${base}${sep}${safeFolderName(p.name) ?? `project-${p.project_id.slice(0, 8)}`}`;
}

// ───────────── D22：自動更新 ─────────────

/** 更新區塊的狀態；`silent` 的檢查失敗不顯示（啟動時的背景檢查不打擾使用者）。 */
export type UpdateState =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "up_to_date" }
  | { kind: "available"; info: UpdateInfo; changed?: true }
  | { kind: "installing"; info: UpdateInfo; progress: UpdateProgress | null }
  | { kind: "error"; message: string; info: UpdateInfo | null };

/** 檢查結束後的狀態：有新版一律顯示；沒有新版時，背景檢查不留痕跡。 */
export function afterUpdateCheck(info: UpdateInfo | null, silent: boolean): UpdateState {
  if (info !== null) return { kind: "available", info };
  return silent ? { kind: "idle" } : { kind: "up_to_date" };
}

/** 檢查失敗後的狀態：背景檢查失敗不顯示（離線是常態），手動檢查才說明原因。 */
export function afterUpdateCheckError(e: CmdError, silent: boolean): UpdateState {
  return silent ? { kind: "idle" } : { kind: "error", message: e.message, info: null };
}

/** 安裝失敗後保留新版資訊，讓使用者可以再試一次。 */
export function afterUpdateInstallError(e: CmdError, info: UpdateInfo): UpdateState {
  return { kind: "error", message: e.message, info };
}

/**
 * 按下安裝卻沒有安裝就返回：更新來源在提示之後又變了。
 * 換成另一個版本時改提示該版本，由使用者看過再按一次；已無新版時說已是最新。
 */
export function afterUpdateInstallReturned(outcome: UpdateInstallOutcome): UpdateState {
  return outcome.kind === "changed"
    ? { kind: "available", info: outcome.info, changed: true }
    : { kind: "up_to_date" };
}

export const UPDATE_CHANGED_NOTE = "更新來源已有另一個版本，尚未安裝；請確認下列版本後再按一次。";

export function updateTitle(info: UpdateInfo): string {
  return `有新版本 ${info.version}（目前 ${info.current}）`;
}

/** 下載進度文字；總長度未知或為 0 時只顯示已下載量。 */
export function updateProgressText(p: UpdateProgress | null): string {
  if (p === null) return "準備下載…";
  const mb = (n: number) => (n / 1048576).toFixed(1);
  if (p.total === null || p.total <= 0) return `已下載 ${mb(p.downloaded)} MB`;
  const pct = Math.min(100, Math.floor((p.downloaded / p.total) * 100));
  return `已下載 ${pct}%（${mb(p.downloaded)}／${mb(p.total)} MB）`;
}

/** 發布說明只取前幾行非空白內容（完整說明在 Release 頁）；去掉 Markdown 標題與粗體記號。 */
export function updateNoteLines(notes: string | null, max = 6): string[] {
  if (notes === null) return [];
  return notes
    .split(/\r?\n/)
    .map((l) => l.replace(/^#+\s*/, "").replace(/\*\*/g, "").trim())
    .filter((l) => l.length > 0)
    .slice(0, max);
}
