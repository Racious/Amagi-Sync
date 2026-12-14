// 狀態與結果文字的測試（`npm test`；Node 內建測試執行器直接跑 TypeScript）。
// 重點：多分支專案不得把部分完成顯示成成功或已同步（交叉審查 r1 的 R1）。
import assert from "node:assert/strict";
import { test } from "node:test";

import type {
  AvailableProject,
  BatchResult,
  PullReport,
  PushReport,
  RefPushResult,
  RefStatus,
  Relation,
  Status,
  StatusView,
} from "./api.ts";
import { toCmdError } from "./api.ts";
import {
  attachMessage,
  availableLabel,
  availableNotes,
  cancelledMessage,
  defaultBranch,
  errorMessage,
  inviteRotationLines,
  joinedMessage,
  noticeText,
  notesOf,
  parentDir,
  pullMessage,
  pushMessage,
  pushView,
  refLines,
  restoreMessage,
  rotateOutcome,
  stateOf,
  afterUpdateCheck,
  afterUpdateCheckError,
  afterUpdateInstallError,
  afterUpdateInstallReturned,
  suggestDest,
  TRUST_PUBLISHED_NOTE,
  updateNoteLines,
  updateProgressText,
  updateTitle,
  withTrustNote,
} from "./text.ts";

const A = "a".repeat(40);
const B = "b".repeat(40);

function branch(name: string, relation: Relation | null, local: string | null = A, published: string | null = A): RefStatus {
  return { name: `refs/heads/${name}`, local, published, relation, conflict: false };
}

function status(refs: RefStatus[], over: Partial<Status> = {}): Status {
  return {
    fetched: { published: refs[0]?.published ?? null, generation: 1 },
    local: refs[0]?.local ?? null,
    dirty: false,
    on_branch: true,
    unsupported: [],
    // 彙總欄位只代表主要分支
    relation: refs[0]?.relation ?? null,
    refs,
    rotation: null,
    ...over,
  };
}

const EQUAL: Relation = { kind: "equal" };

test("單分支：各種關係的狀態與建議動作", () => {
  assert.deepEqual(
    [
      stateOf(status([branch("main", EQUAL)])),
      stateOf(status([branch("main", { kind: "ahead", local_ahead: 2 }, B)])),
      stateOf(status([branch("main", { kind: "behind", remote_ahead: 3 }, A, B)])),
      stateOf(status([branch("main", { kind: "diverged", local_ahead: 1, remote_ahead: 2 }, A, B)])),
      stateOf(status([branch("main", { kind: "unrelated" }, A, B)])),
      stateOf(status([branch("main", null, A, null)])),
      stateOf(status([branch("main", null, null, B)])),
      stateOf(status([branch("main", null, null, null)])),
    ].map((s) => [s.tone, s.text, s.suggest]),
    [
      ["ok", "已同步", null],
      ["up", "待上傳 2", "push"],
      ["down", "待下載 3", "pull"],
      ["div", "版本分歧（本機多 1、保管庫多 2）", null],
      ["div", "無共同歷史", null],
      ["up", "尚未發布", "push"],
      ["down", "待下載（本機尚無）", "pull"],
      ["mute", "尚未建立", null],
    ],
  );
});

test("R1：主要分支相等、其他分支未同步時，不得顯示已同步", () => {
  const others: [string, RefStatus][] = [
    ["ahead", branch("dev", { kind: "ahead", local_ahead: 1 }, B)],
    ["behind", branch("dev", { kind: "behind", remote_ahead: 1 }, A, B)],
    ["diverged", branch("dev", { kind: "diverged", local_ahead: 1, remote_ahead: 1 }, A, B)],
    ["unpublished", branch("dev", null, A, null)],
  ];
  for (const [label, dev] of others) {
    const s = status([branch("main", EQUAL), dev]);
    assert.equal(s.relation?.kind, "equal", "前提：彙總欄位為相等");
    const state = stateOf(s);
    assert.notEqual(state.tone, "ok", label);
    assert.ok(!state.text.includes("已同步"), `${label}：${state.text}`);
    assert.equal(refLines(s).length, 2, label);
    assert.ok(refLines(s)[1].startsWith("dev："), label);
  }
  assert.equal(stateOf(status([branch("main", EQUAL), others[0][1]])).suggest, "push");
  assert.equal(stateOf(status([branch("main", EQUAL), others[1][1]])).suggest, "pull");
  // 一個待上傳、一個待下載：不建議單一動作
  const mixed = stateOf(status([branch("main", { kind: "ahead", local_ahead: 1 }, B), others[1][1]]));
  assert.deepEqual([mixed.tone, mixed.suggest], ["div", null]);
});

test("多分支全部相等才是已同步；tag 相同視為同步、不同或衝突不是", () => {
  const tag = (local: string, published: string, conflict = false): RefStatus => ({
    name: "refs/tags/v1",
    local,
    published,
    relation: null,
    conflict,
  });
  assert.equal(stateOf(status([branch("main", EQUAL), branch("dev", EQUAL), tag(A, A)])).text, "已同步");
  assert.notEqual(stateOf(status([branch("main", EQUAL), tag(A, B)])).tone, "ok");
  assert.notEqual(stateOf(status([branch("main", EQUAL), tag(A, B, true)])).tone, "ok");
  assert.ok(refLines(status([branch("main", EQUAL), tag(A, A)]))[1].startsWith("tag v1："));
});

test("沒有逐 ref 資料或不支援時，不顯示已同步", () => {
  assert.notEqual(stateOf(status([], { relation: EQUAL })).tone, "ok");
  const unsupported = stateOf(status([branch("main", EQUAL)], { unsupported: ["shallow"] }));
  assert.deepEqual([unsupported.tone, unsupported.text], ["mute", "無法同步"]);
});

test("R1：Push 已發布但其他 ref 被擋時是部分完成，不是成功", () => {
  // 審查方的反例：main 發布成功、dev 落後被略過
  const report: PushReport = {
    outcome: { kind: "published", generation: 2, checkpoint: false, attempts: 1 },
    refs: [
      { name: "refs/heads/main", result: { kind: "published", from: A, to: B } },
      { name: "refs/heads/dev", result: { kind: "behind", remote_ahead: 1 } },
    ],
  };
  const m = pushMessage(report);
  assert.equal(m.tone, "refused");
  assert.ok(m.text.startsWith("部分完成"), m.text);
  assert.ok(m.text.includes("dev 未發布"), m.text);
  assert.deepEqual(m.details, ["main：已發布", "dev：落後 1 個 commit，未發布（請先 Pull）"]);

  const blockers: RefPushResult[] = [
    { kind: "diverged", local_ahead: 1, remote_ahead: 1 },
    { kind: "unrelated" },
    { kind: "tag_conflict", local: A, published: B },
    { kind: "tag_not_in_published_history" },
    { kind: "checkpoint_blocked", refs: ["refs/heads/main"] },
  ];
  for (const result of blockers) {
    const blocked = pushMessage({ ...report, refs: [report.refs[0], { name: "refs/heads/dev", result }] });
    assert.equal(blocked.tone, "refused", result.kind);
  }
});

test("Push：全部成功、單分支、未被擋的略過仍是成功", () => {
  const published = { kind: "published", generation: 1, checkpoint: true, attempts: 1 } as const;
  const single = pushMessage({
    outcome: published,
    refs: [{ name: "refs/heads/main", result: { kind: "published", from: null, to: A } }],
  });
  assert.deepEqual([single.tone, single.details], ["ok", []]);
  assert.ok(single.text.includes("已發布第 1 代（完整版本）"));

  const multi = pushMessage({
    outcome: published,
    refs: [
      { name: "refs/heads/main", result: { kind: "published", from: A, to: B } },
      { name: "refs/heads/dev", result: { kind: "up_to_date" } },
      { name: "refs/heads/old", result: { kind: "not_present" } },
    ],
  });
  assert.equal(multi.tone, "ok");
  assert.equal(multi.details.length, 3);

  assert.equal(pushMessage({ outcome: { kind: "refused_dirty" }, refs: [] }).tone, "refused");
  assert.equal(pushMessage({ outcome: { kind: "refused_behind", remote_ahead: 1 }, refs: [] }).tone, "refused");
});

test("Pull：彙總看似成功但有 ref 被拒時是部分完成", () => {
  const report: PullReport = {
    outcome: { kind: "fast_forwarded", from: A, to: B },
    refs: [
      { name: "refs/heads/main", result: { kind: "fast_forwarded", from: A, to: B } },
      { name: "refs/heads/dev", result: { kind: "diverged", local_ahead: 1, remote_ahead: 1 } },
    ],
  };
  const m = pullMessage(report);
  assert.equal(m.tone, "refused");
  assert.ok(m.text.startsWith("部分完成"), m.text);
  assert.equal(m.details.length, 2);

  const stale = pullMessage({
    outcome: { kind: "refs_updated", refs: ["refs/heads/dev"] },
    refs: [
      { name: "refs/heads/main", result: { kind: "up_to_date" } },
      { name: "refs/heads/dev", result: { kind: "advanced_worktree_stale", from: A, to: B } },
    ],
  });
  assert.equal(stale.tone, "refused");

  const ok = pullMessage({
    outcome: { kind: "fast_forwarded", from: A, to: B },
    refs: [{ name: "refs/heads/main", result: { kind: "fast_forwarded", from: A, to: B } }],
  });
  assert.deepEqual([ok.tone, ok.details], ["ok", []]);
  assert.equal(pullMessage({ outcome: { kind: "partially_refused", refs: ["refs/heads/dev"] }, refs: [] }).tone, "refused");
});

test("離線快取顯示未確認；未提交變更與待輪替有說明", () => {
  const s = status([branch("main", EQUAL)], { dirty: true, rotation: { extra: ["x"], missing: [] } });
  const stale: StatusView = { kind: "stale", status: s, confirmed_at: 1_800_000_000, reason: "offline" };
  const notes = notesOf(stale);
  assert.ok(notes[0].startsWith("未確認"), notes[0]);
  assert.ok(notes.some((n) => n.includes("未提交")));
  assert.ok(notes.some((n) => n.includes("重新加密")));
  assert.ok(!notes.some((n) => n.includes("命令列")), "視窗內可完成的事不應要求改用命令列");
  assert.deepEqual(notesOf({ kind: "fresh", status: status([branch("main", EQUAL)]), confirmed_at: 1 }), []);
});

test("錯誤：未知種類與非預期形狀一律歸為一般錯誤，仍有文字", () => {
  for (const raw of [{ kind: "unknown", message: "x" }, "boom", null, { kind: "busy" }, { kind: "busy", message: 1 }]) {
    const e = toCmdError(raw);
    assert.equal(e.kind, "failed", JSON.stringify(raw));
    const m = errorMessage(e);
    assert.equal(m.tone, "error");
    assert.ok(m.text.length > 0);
  }
  assert.deepEqual(toCmdError({ kind: "busy", message: "忙碌" }), { kind: "busy", message: "忙碌" });
  assert.equal(errorMessage(toCmdError({ kind: "storage_not_private", message: "m" })).tone, "refused");
});

// ───────────── D21 ─────────────

const DEV = "11111111-2222-3333-4444-555555555555";
const SRC = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

function avail(over: Partial<AvailableProject> = {}): AvailableProject {
  return {
    project_id: "0123456789abcdef0123456789abcdef",
    name: "demo",
    generation: 2,
    branches: ["main"],
    tags: [],
    signer_device_id: DEV,
    published_at: 1,
    registered_at: null,
    ...over,
  };
}

function rotation(status: BatchResult["items"][0]["status"], outcome: BatchResult["items"][0]["outcome"]): BatchResult {
  return {
    all_ok: status === "succeeded" || status === "unchanged",
    items: [{ repo: "D:\\w\\demo", project_id: "p", status, outcome }],
  };
}

const PUBLISHED: PushReport = {
  outcome: { kind: "published", generation: 3, checkpoint: true, attempts: 1 },
  refs: [{ name: "refs/heads/main", result: { kind: "published", from: A, to: A } }],
};

test("通知：每一種都有文字，並標出消息來源；不認得的種類不留白", () => {
  const kinds = ["device_added", "recovery_added", "device_revoked", "self_revoked", "invite_used", "invite_expired", "invite_cancelled", "something_new"];
  for (const kind of kinds) {
    const t = noticeText({ event_id: 1, at: 1, kind, device_id: DEV, source_device_id: SRC });
    assert.ok(t.length > 0, kind);
    assert.ok(!t.includes(DEV), `不應顯示完整 ID：${kind}`);
  }
  const added = noticeText({ event_id: 1, at: 1, kind: "device_added", device_id: DEV, source_device_id: SRC });
  assert.ok(added.includes("11111111…") && added.includes("aaaaaaaa…") && added.includes("重新加密"), added);
  const own = noticeText({ event_id: 1, at: 1, kind: "invite_used", device_id: DEV, source_device_id: null });
  assert.ok(!own.includes("消息來自"), own);
});

test("重新加密：未提交變更要先確認；被擋或失敗不顯示為完成", () => {
  const dirty = rotateOutcome(rotation("refused", { kind: "push", report: { outcome: { kind: "refused_dirty" }, refs: [] } }));
  assert.deepEqual(dirty, { confirmDirty: true, message: null, trustNoted: false });

  const done = rotateOutcome(rotation("succeeded", { kind: "push", report: PUBLISHED }));
  assert.equal(done.confirmDirty, false);
  assert.equal(done.message?.tone, "ok");
  assert.ok(done.message?.text.startsWith("已重新加密"), done.message?.text);

  const behind = rotateOutcome(rotation("refused", { kind: "push", report: { outcome: { kind: "refused_behind", remote_ahead: 1 }, refs: [] } }));
  assert.equal(behind.message?.tone, "refused");
  assert.ok(!behind.message?.text.includes("已重新加密"));

  const partial = rotateOutcome(
    rotation("partial", {
      kind: "push",
      report: { ...PUBLISHED, refs: [...PUBLISHED.refs, { name: "refs/heads/dev", result: { kind: "behind", remote_ahead: 1 } }] },
    }),
  );
  assert.equal(partial.message?.tone, "refused");

  assert.equal(rotateOutcome(rotation("failed", { kind: "error", message: "boom" })).message?.tone, "error");
  assert.equal(rotateOutcome(rotation("unchanged", { kind: "no_rotation_needed" })).message?.text, "不需要重新加密");
  assert.equal(rotateOutcome({ all_ok: true, items: [] }).message?.tone, "error");
  assert.equal(rotateOutcome(rotation("succeeded", { kind: "fetch" })).message?.tone, "error");
});

test("邀請：逐專案列出重新加密結果，未完成者標示出來", () => {
  const lines = inviteRotationLines({
    all_ok: false,
    items: [
      { repo: "D:\\w\\alpha", project_id: "a", status: "succeeded", outcome: { kind: "push", report: PUBLISHED } },
      { repo: "D:\\w\\beta", project_id: "b", status: "unchanged", outcome: { kind: "no_rotation_needed" } },
      { repo: "D:\\w\\gamma", project_id: "c", status: "refused", outcome: { kind: "push", report: { outcome: { kind: "refused_behind", remote_ahead: 2 }, refs: [] } } },
      { repo: "D:\\w\\delta", project_id: "d", status: "failed", outcome: { kind: "error", message: "連不上" } },
    ],
  });
  assert.deepEqual(lines.map((l) => l.ok), [true, true, false, false]);
  assert.ok(lines[0].text.startsWith("alpha：已重新加密"));
  assert.ok(lines[2].text.includes("gamma") && lines[2].text.includes("請先 Pull"), lines[2].text);
  assert.ok(lines[3].text.includes("連不上"));
});

test("取回：只有建立了分支才算已取回", () => {
  const ok = restoreMessage("main", "D:\\w\\demo", { kind: "initialized", target: A });
  assert.deepEqual([ok.tone, ok.text], ["ok", "已取回專案：main 位於 D:\\w\\demo"]);
  const none = restoreMessage("main", "D:\\w\\demo", { kind: "nothing_published" });
  assert.equal(none.tone, "refused");
  assert.ok(none.text.includes("沒有取回內容"), none.text);
});

test("可取回專案：名稱、預設分支、補充說明與建議位置", () => {
  assert.equal(availableLabel(avail()), "demo");
  assert.equal(availableLabel(avail({ name: null })), "未命名專案 01234567…");
  assert.equal(defaultBranch(avail({ branches: ["dev", "main"] })), "main");
  assert.equal(defaultBranch(avail({ branches: ["dev", "rel"] })), "dev");
  assert.deepEqual(availableNotes({ projects: [], not_for_this_device: 0, unverified: 0 }), []);
  const notes = availableNotes({ projects: [], not_for_this_device: 2, unverified: 1 });
  assert.equal(notes.length, 2);
  assert.ok(notes[0].includes("2 個") && notes[0].includes("重新加密"), notes[0]);

  assert.equal(parentDir("D:\\w\\demo"), "D:\\w");
  assert.equal(parentDir("/home/u/demo"), "/home/u");
  assert.equal(parentDir("demo"), null);
  assert.equal(suggestDest(null, avail()), "");
  assert.equal(suggestDest("D:\\w", avail()), "D:\\w\\demo");
  assert.equal(suggestDest("/home/u", avail()), "/home/u/demo");
  // 名稱來自保管庫：含路徑字元或特殊名稱時不拿來組路徑
  for (const name of ["..", ".", "a\\b", "a/b", "C:", "x?", "tail.", "tail ", null]) {
    assert.equal(suggestDest("D:\\w", avail({ name })), "D:\\w\\project-01234567", String(name));
  }
});

test("加入與取消邀請：取消的收尾未完成時說明原因，不當成失敗也不隱瞞", () => {
  const j = { device_id: DEV, fingerprint: "f", inviter_device_id: SRC, inviter_fingerprint: "g", devices: 2, anchors_written: 1, git_path: "g", data_dir: "d" };
  assert.equal(joinedMessage(j).tone, "ok");
  assert.ok(joinedMessage(j).text.includes("2 台"));
  const done = { device_id: DEV, pending: null, unannounced: null, revoked: true, trust_published: false };
  assert.equal(cancelledMessage(done).tone, "ok");
  assert.ok(cancelledMessage(done).text.includes("並撤銷") && cancelledMessage(done).text.includes("其他電腦下次同步時會得知"));
  // 收尾未完成：只是登記了。此時裝置尚未撤銷，不可說成已取消或已撤銷
  const later = cancelledMessage({ ...done, pending: "連不上保管庫", revoked: false });
  assert.equal(later.tone, "refused");
  assert.ok(later.text.includes("已登記取消") && later.text.includes("連不上保管庫"), later.text);
  assert.ok(later.text.includes("尚未撤銷"), later.text);
  assert.ok(!later.text.includes("已取消邀請") && !later.text.includes("已撤銷"), later.text);
  assert.ok(!later.text.includes("信任清單"), later.text);
  // 未完成但途中另外發布了信任清單：要交代，且說明那份清單還不含這筆取消
  const laterPublished = cancelledMessage({ ...done, pending: "保管庫同時有其他更新", revoked: false, trust_published: true });
  assert.ok(laterPublished.text.includes("信任清單") && laterPublished.text.includes("還不含這筆取消"), laterPublished.text);
  // 已在這台電腦撤銷、但還沒通知其他電腦（r3 審查 G4）：不可說成其他電腦都已得知，也不可說成尚未撤銷
  const quiet = cancelledMessage({ ...done, unannounced: "連不上保管庫，下次同步時再發布" });
  assert.equal(quiet.tone, "ok");
  assert.ok(quiet.text.includes("在這台電腦撤銷") && quiet.text.includes("還無法確認其他電腦已得知"), quiet.text);
  assert.ok(!quiet.text.includes("其他電腦下次同步時會得知") && !quiet.text.includes("尚未撤銷"), quiet.text);
  // 同步出錯時可能其實已發布：不可斷言尚未通知（r4 審查 H3）
  assert.ok(!quiet.text.includes("還沒通知") && !quiet.text.includes("尚未通知"), quiet.text);
  // 未完成，但裝置已另行撤銷（手動撤銷等；r4 審查 H3）：不可說成尚未撤銷
  const revokedFirst = cancelledMessage({ ...done, pending: "連不上保管庫" });
  assert.equal(revokedFirst.tone, "refused");
  assert.ok(revokedFirst.text.includes("已在這台電腦撤銷") && revokedFirst.text.includes("連不上保管庫"), revokedFirst.text);
  assert.ok(!revokedFirst.text.includes("尚未撤銷") && !revokedFirst.text.includes("已取消邀請"), revokedFirst.text);
  // 本機紀錄還在不代表邀請包還在保管庫；已撤銷時另發布的清單是否含撤銷看先後：都不斷言（r5 審查 I2）
  assert.ok(!revokedFirst.text.includes("從保管庫移除"), revokedFirst.text);
  const revokedPublished = cancelledMessage({ ...done, pending: "保管庫同時有其他更新", trust_published: true });
  assert.ok(revokedPublished.text.includes("信任清單") && !revokedPublished.text.includes("還不含"), revokedPublished.text);
});

test("信任清單另外發布了：待確認、確認後、被拒、失敗、批次結果都要交代", () => {
  const DIRTY: PushReport = { outcome: { kind: "refused_dirty" }, refs: [] };
  const noted = (m: { details: string[] } | null) => m !== null && m.details.includes(TRUST_PUBLISHED_NOTE);

  // Push 被未提交變更擋下：仍要告知信任清單已發布，並記下來
  const waiting = pushView({ ...DIRTY, trust_published: true }, false);
  assert.equal(waiting.confirmDirty, true);
  assert.equal(waiting.trustNoted, true);
  assert.ok(waiting.message?.text.includes("信任清單") && waiting.message.text.includes("尚未發布"), JSON.stringify(waiting));
  // 沒有發布信任清單時，待確認不顯示任何訊息
  assert.deepEqual(pushView(DIRTY, false), { confirmDirty: true, message: null, trustNoted: false });
  // 確認後的那一次不會再回報，但畫面要接著交代；只交代一次
  const confirmed = pushView(PUBLISHED, true);
  assert.equal(confirmed.message?.tone, "ok");
  assert.ok(noted(confirmed.message), JSON.stringify(confirmed));
  assert.equal(confirmed.trustNoted, false);
  assert.ok(!noted(pushView(PUBLISHED, false).message));
  // 被拒的結果同樣保留說明，且不重複
  const behind = pushView({ outcome: { kind: "refused_behind", remote_ahead: 1 }, refs: [], trust_published: true }, true);
  assert.equal(behind.message?.tone, "refused");
  assert.equal(behind.message?.details.filter((d) => d === TRUST_PUBLISHED_NOTE).length, 1);
  // 失敗訊息
  assert.ok(noted(withTrustNote(errorMessage({ kind: "failed", message: "boom" }), true)));
  assert.ok(!noted(withTrustNote(errorMessage({ kind: "failed", message: "boom" }), false)));

  // 重新加密：每一種結果
  const rot = (status: BatchResult["items"][0]["status"], outcome: BatchResult["items"][0]["outcome"]) => ({ ...rotation(status, outcome), trust_published: true });
  const rotDirty = rotateOutcome(rot("refused", { kind: "push", report: DIRTY }));
  assert.equal(rotDirty.confirmDirty, true);
  assert.equal(rotDirty.trustNoted, true);
  assert.ok(rotDirty.message?.text.includes("信任清單"));
  assert.ok(noted(rotateOutcome(rot("succeeded", { kind: "push", report: PUBLISHED })).message));
  assert.ok(noted(rotateOutcome(rot("refused", { kind: "push", report: { outcome: { kind: "refused_behind", remote_ahead: 1 }, refs: [] } })).message));
  assert.ok(noted(rotateOutcome(rot("failed", { kind: "error", message: "boom" })).message));
  assert.ok(noted(rotateOutcome(rot("unchanged", { kind: "no_rotation_needed" })).message));
  assert.ok(noted(rotateOutcome({ all_ok: true, items: [], trust_published: true }).message));
  // 確認後的重新加密
  assert.ok(noted(rotateOutcome(rotation("succeeded", { kind: "push", report: PUBLISHED }), true).message));
  assert.ok(!noted(rotateOutcome(rotation("succeeded", { kind: "push", report: PUBLISHED })).message));
});

test("Push 另外發布了信任清單時要交代，被拒的 Push 也一樣；接上既有資料夾不說成已同步", () => {
  const refused = pushMessage({ outcome: { kind: "refused_dirty" }, refs: [], trust_published: true });
  assert.equal(refused.tone, "refused");
  assert.ok(refused.details.some((d) => d.includes("信任清單")), JSON.stringify(refused));
  const plainPush = pushMessage({ outcome: { kind: "refused_dirty" }, refs: [] });
  assert.ok(!plainPush.details.some((d) => d.includes("信任清單")));
  const m = attachMessage("D:\\w\\demo");
  assert.ok(m.text.includes("D:\\w\\demo") && m.text.includes("Pull"), m.text);
  assert.ok(!m.text.includes("已同步"));
  assert.equal(m.tone, "ok");
  // 接上後補查狀態失敗：照實交代，不說成一般成功（r5 審查 I1）
  const noted = attachMessage("D:\\w\\demo", "已接上，但尚未取得保管庫的最新狀態（連不上保管庫）；下次連線查詢狀態時會補上");
  assert.equal(noted.tone, "refused");
  assert.ok(noted.text.includes("D:\\w\\demo") && noted.text.includes("連不上保管庫"), noted.text);
  assert.ok(!noted.text.includes("已同步"));
});

// ───────────── D22：自動更新 ─────────────

const NEW = { version: "0.2.1", current: "0.2.0", notes: null };

test("背景檢查：沒有新版或檢查失敗都不留痕跡；有新版一律顯示", () => {
  assert.deepEqual(afterUpdateCheck(null, true), { kind: "idle" });
  assert.deepEqual(afterUpdateCheckError({ kind: "failed", message: "連不上" }, true), { kind: "idle" });
  assert.deepEqual(afterUpdateCheck(NEW, true), { kind: "available", info: NEW });
});

test("手動檢查：沒有新版要說已是最新；失敗要說明原因，不說成已是最新", () => {
  assert.deepEqual(afterUpdateCheck(null, false), { kind: "up_to_date" });
  assert.deepEqual(afterUpdateCheck(NEW, false), { kind: "available", info: NEW });
  const failed = afterUpdateCheckError({ kind: "failed", message: "無法檢查更新（連不上）" }, false);
  assert.equal(failed.kind, "error");
  assert.ok(failed.kind === "error" && failed.message.includes("連不上") && failed.info === null);
});

test("安裝失敗保留新版資訊可再試；標題同時交代新舊版號", () => {
  const s = afterUpdateInstallError({ kind: "busy", message: "另一個操作正在進行" }, NEW);
  assert.ok(s.kind === "error" && s.info === NEW && s.message.includes("另一個操作"));
  const title = updateTitle(NEW);
  assert.ok(title.includes("0.2.1") && title.includes("0.2.0"), title);
});

test("下載進度：總長度未知或為 0 時不算百分比；超過總長度不顯示超過 100%", () => {
  assert.equal(updateProgressText(null), "準備下載…");
  assert.ok(!updateProgressText({ downloaded: 1048576, total: null }).includes("%"));
  assert.ok(!updateProgressText({ downloaded: 1048576, total: 0 }).includes("%"));
  assert.ok(updateProgressText({ downloaded: 1048576, total: 4194304 }).includes("25%"));
  assert.ok(updateProgressText({ downloaded: 9999999, total: 4194304 }).includes("100%"));
});

test("發布說明：去掉標題與粗體記號、略過空行、只取前幾行", () => {
  assert.deepEqual(updateNoteLines(null), []);
  assert.deepEqual(updateNoteLines("### 新增\r\n\r\n- **邀請碼**加入\n- 第二項"), ["新增", "- 邀請碼加入", "- 第二項"]);
  assert.equal(updateNoteLines("a\nb\nc\nd", 2).length, 2);
});

test("按下安裝後版本已變：不當成安裝中，改提示實際查到的版本並標明已變動；已無新版則說已是最新", () => {
  const NEWER = { version: "0.2.2", current: "0.2.0", notes: "- 另一版" };
  const s = afterUpdateInstallReturned({ kind: "changed", info: NEWER });
  assert.deepEqual(s, { kind: "available", info: NEWER, changed: true });
  assert.ok(updateTitle(NEWER).includes("0.2.2") && !updateTitle(NEWER).includes("0.2.1"));
  assert.deepEqual(afterUpdateInstallReturned({ kind: "gone" }), { kind: "up_to_date" });
  // 一般檢查得到的提示不帶「已變動」標記
  assert.ok(!("changed" in afterUpdateCheck(NEW, false)));
});
