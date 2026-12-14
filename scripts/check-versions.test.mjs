// `node --test scripts/`：發布前版號核對的測試。
import assert from "node:assert/strict";
import { test } from "node:test";

import { collect, mismatches } from "./check-versions.mjs";

const SOURCES = ["Cargo.toml（engine）", "desktop/src-tauri/Cargo.toml（desktop）", "tauri.conf.json", "package.json", "package-lock.json"];
const all = (v) => SOURCES.map((source) => ({ source, version: v }));

test("全部相同才算一致", () => {
  assert.deepEqual(mismatches("0.2.1", all("0.2.1")), []);
});

test("任何一處漏升版號都會被指出，且只指出那一處", () => {
  for (const missed of SOURCES) {
    const entries = all("0.2.1").map((e) => (e.source === missed ? { ...e, version: "0.2.0" } : e));
    assert.deepEqual(mismatches("0.2.1", entries), [{ source: missed, version: "0.2.0" }]);
  }
});

test("讀不到版號（undefined）視為不一致，不當成通過", () => {
  const bad = mismatches("0.2.1", [{ source: "package-lock.json", version: undefined }]);
  assert.equal(bad.length, 1);
});

test("實際專案：兩份 Cargo manifest 與三個 JSON 都有被收集，且目前彼此一致", () => {
  const entries = collect();
  const has = (s) => entries.some((e) => e.source.includes(s));
  assert.ok(has("Cargo.toml（amagi-sync-cli）"), JSON.stringify(entries));
  assert.ok(has("desktop/src-tauri/Cargo.toml（amagi-sync-desktop）"));
  assert.ok(has("tauri.conf.json") && has("desktop/package.json") && has("package-lock.json（根套件）"));
  assert.deepEqual(mismatches(entries[0].version, entries), []);
});
