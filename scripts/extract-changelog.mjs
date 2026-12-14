// 從 CHANGELOG.md 取出指定版本一節，寫成 release-body.md（供 GitHub Release 說明使用）。
// 用法：node scripts/extract-changelog.mjs v0.2.0 [輸出檔]
// 找不到該版本時以非 0 結束：不讓沒有說明的版本發布出去。
import { readFileSync, writeFileSync } from "node:fs";

/** 取出 `## [版號]` 到下一個 `## [` 之間的內容（不含標題行）；找不到回 null。 */
export function extractSection(changelog, version) {
  const lines = changelog.split(/\r?\n/);
  const start = lines.findIndex((l) => l.startsWith(`## [${version}]`));
  if (start < 0) return null;
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((l) => l.startsWith("## ["));
  const body = (end < 0 ? rest : rest.slice(0, end)).join("\n").trim();
  return body.length > 0 ? body : null;
}

const isMain = process.argv[1] && import.meta.url.endsWith(process.argv[1].replace(/\\/g, "/").split("/").pop());
if (isMain) {
  const version = (process.argv[2] ?? "").replace(/^v/, "");
  if (!/^\d+\.\d+\.\d+$/.test(version)) {
    console.error("請指定版本，例如 v0.2.0");
    process.exit(2);
  }
  const body = extractSection(readFileSync("CHANGELOG.md", "utf8"), version);
  if (body === null) {
    console.error(`CHANGELOG.md 沒有 [${version}] 一節，停止發布`);
    process.exit(1);
  }
  const out = process.argv[3] ?? "release-body.md";
  writeFileSync(out, `${body}\n`, "utf8");
  console.log(`已寫出 ${out}（${body.split("\n").length} 行）`);
}
