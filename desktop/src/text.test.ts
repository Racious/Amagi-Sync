// 狀態與結果文字的測試（`npm test`；Node 內建測試執行器直接跑 TypeScript）。
// 重點：多分支專案不得把部分完成顯示成成功或已同步（交叉審查 r1 的 R1）。
import assert from "node:assert/strict";
import { test } from "node:test";

import type {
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
  errorMessage,
  notesOf,
  pullMessage,
  pushMessage,
  refLines,
  stateOf,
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
  assert.ok(notes.some((n) => n.includes("輪替")));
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
