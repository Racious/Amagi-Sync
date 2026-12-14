// 發布前核對：所有版號來源都必須與標籤相同，任何一處漏升版號就停止發布。
// 用法（repo 根目錄）：node scripts/check-versions.mjs v0.2.0
// 來源：兩份 Cargo manifest 的本地套件（cargo metadata）、tauri.conf.json、package.json、package-lock.json。
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

/** 回傳版號與 `expected` 不同的來源；`entries` 為 `{ source, version }` 陣列。 */
export function mismatches(expected, entries) {
  return entries.filter((e) => e.version !== expected);
}

/** 一份 Cargo manifest 所屬 workspace 的本地套件版號（不含外部相依）。 */
function cargoPackages(manifest) {
  const out = execFileSync(
    "cargo",
    ["metadata", "--no-deps", "--format-version", "1", "--manifest-path", manifest],
    { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
  );
  return JSON.parse(out).packages.map((p) => ({ source: `${manifest}（${p.name}）`, version: p.version }));
}

function jsonVersion(file, pick = (j) => j.version) {
  return { source: file, version: pick(JSON.parse(readFileSync(file, "utf8"))) };
}

/** 本專案全部的版號來源。 */
export function collect() {
  return [
    ...cargoPackages("Cargo.toml"),
    ...cargoPackages("desktop/src-tauri/Cargo.toml"),
    jsonVersion("desktop/src-tauri/tauri.conf.json"),
    jsonVersion("desktop/package.json"),
    jsonVersion("desktop/package-lock.json"),
    { ...jsonVersion("desktop/package-lock.json", (j) => j.packages?.[""]?.version), source: "desktop/package-lock.json（根套件）" },
  ];
}

const isMain = process.argv[1] && import.meta.url.endsWith(process.argv[1].replace(/\\/g, "/").split("/").pop());
if (isMain) {
  const version = (process.argv[2] ?? "").replace(/^v/, "");
  if (!/^\d+\.\d+\.\d+$/.test(version)) {
    console.error("請指定版本，例如 v0.2.0");
    process.exit(2);
  }
  const entries = collect();
  const bad = mismatches(version, entries);
  if (bad.length > 0) {
    console.error(`下列版號與標籤 ${version} 不一致，停止發布：`);
    for (const b of bad) console.error(`  ${b.source}：${b.version ?? "（讀不到版號）"}`);
    process.exit(1);
  }
  console.log(`版號一致：${version}（共核對 ${entries.length} 處）`);
}
