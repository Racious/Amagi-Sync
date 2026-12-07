// 實機驗證：以 WebView2 遠端除錯埠驅動真實的 Amagi Sync 視窗（UI → Tauri 指令 → 服務層 → 引擎）。
//
// 全程合成資料：暫存目錄內的合成 repo、本機 bare 保管庫與獨立資料目錄；不連網、不碰正式資料目錄。
// 前置：`cargo build --release -p amagi-sync-cli`（repo 根目錄）與 `npx tauri build --no-bundle`（desktop/）。
// 用法（在 desktop/）：node e2e/drive.mjs [port]
// 截圖與資料留在印出的暫存目錄；全部通過時 exit 0。
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, renameSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const port = process.argv[2] ?? "9333";
const cli = path.join(here, "..", "..", "target", "release", "amagi-sync.exe");
const app = path.join(here, "..", "src-tauri", "target", "release", "amagi-sync-desktop.exe");
const root = mkdtempSync(path.join(os.tmpdir(), "amagi-e2e-"));
const home = path.join(root, "home");
const repo = path.join(root, "demo-project");
const multi = path.join(root, "multi-project");
const vault = path.join(root, "vault.git");
const results = [];
console.log(`暫存目錄：${root}`);

function git(dir, ...args) {
  return execFileSync("git", ["-c", "core.autocrlf=false", "-c", "commit.gpgsign=false", ...args], {
    cwd: dir,
    encoding: "utf8",
    env: {
      ...process.env,
      GIT_AUTHOR_NAME: "t",
      GIT_AUTHOR_EMAIL: "t@amagi.invalid",
      GIT_COMMITTER_NAME: "t",
      GIT_COMMITTER_EMAIL: "t@amagi.invalid",
    },
  }).trim();
}
function vaultHead() {
  try {
    return git(root, `--git-dir=${vault}`, "rev-parse", "--verify", "-q", "refs/heads/main");
  } catch {
    return null;
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function commit(dir, file, content, message) {
  writeFileSync(path.join(dir, file), content);
  git(dir, "add", ".");
  git(dir, "commit", "-q", "-m", message);
}
function amagi(...args) {
  return execFileSync(cli, ["--data-dir", home, ...args], { encoding: "utf8" });
}

// 合成環境
git(root, "init", "--bare", "-q", "-b", "main", "vault.git");
mkdirSync(path.join(root, "not-a-repo"));
for (const dir of [repo, multi]) {
  mkdirSync(dir);
  git(dir, "init", "-q", "-b", "main");
  commit(dir, "a.txt", "one\n", "synthetic");
}
// 多分支專案：dev 比 main 多兩個 commit
git(multi, "checkout", "-q", "-b", "dev");
commit(multi, "d1.txt", "d1\n", "dev 1");
commit(multi, "d2.txt", "d2\n", "dev 2");
git(multi, "checkout", "-q", "main");
amagi("init");
amagi("storage", "add", "--url", vault.split(path.sep).join("/"));

const child = spawn(app, [], {
  env: {
    ...process.env,
    AMAGI_SYNC_HOME: home,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
  },
  stdio: "ignore",
});

async function target() {
  for (let i = 0; i < 50; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const page = list.find((t) => t.type === "page");
      if (page) return page;
    } catch {
      /* 視窗尚未就緒 */
    }
    await sleep(200);
  }
  throw new Error("找不到視窗的除錯目標");
}

const page = await target();
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((res, rej) => {
  ws.onopen = res;
  ws.onerror = rej;
});
let seq = 0;
const pending = new Map();
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) {
    pending.get(msg.id)(msg);
    pending.delete(msg.id);
  }
};
function send(method, params = {}) {
  const id = ++seq;
  return new Promise((res) => {
    pending.set(id, res);
    ws.send(JSON.stringify({ id, method, params }));
  });
}
async function evaluate(expression) {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (r.result?.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails));
  return r.result.result.value;
}
const q = (sel) => `document.querySelector(${JSON.stringify(sel)})`;
const text = (sel) => evaluate(`${q(sel)}?.innerText ?? null`);
const exists = (sel) => evaluate(`${q(sel)} !== null`);
const click = (sel) => evaluate(`(() => { const e = ${q(sel)}; if (!e) throw new Error("no " + ${JSON.stringify(sel)}); e.click(); return true; })()`);
const fill = (sel, value) =>
  evaluate(`(() => { const e = ${q(sel)}; e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
/** 等到沒有操作在進行（所有按鈕可按、沒有「檢查中」）。 */
async function idle() {
  for (let i = 0; i < 150; i++) {
    await sleep(200);
    // 畫面尚未掛載、或本機資訊尚未載入完成，都視為忙碌
    const busy = await evaluate(
      `${q('[data-testid="refresh"]')} === null || ${q('[data-testid="refresh"]')}.disabled === true || (${q('[data-testid="statusbar"]')} === null && ${q('[data-testid="not-initialized"]')} === null && ${q('[data-testid="fatal"]')} === null) || [...document.querySelectorAll('[data-testid="state"]')].some((e) => e.innerText.includes("檢查中"))`,
    );
    if (!busy) return;
  }
  throw new Error("操作逾時未結束");
}
function check(name, ok, detail) {
  results.push({ name, ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail === undefined ? "" : `  →  ${JSON.stringify(detail)}`}`);
}
async function shot(name) {
  const r = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(path.join(root, name), Buffer.from(r.result.data, "base64"));
}

const row = '[data-testid="row-demo-project"]';
const inRow = (id) => `${row} [data-testid="${id}"]`;
const mrow = '[data-testid="row-multi-project"]';
const inMulti = (id) => `${mrow} [data-testid="${id}"]`;
const hasClass = (sel, cls) => evaluate(`${q(sel)}.classList.contains(${JSON.stringify(cls)})`);

try {

// 1. 啟動畫面
await idle();
check("視窗標題列顯示程式名稱", (await text("h1")) === "Amagi Sync");
const bar = await text('[data-testid="statusbar"]');
check("狀態列顯示本機保管庫路徑", bar?.includes("vault.git"), bar);
check("狀態列顯示指紋", /[0-9A-F]{4}(-[0-9A-F]{4}){7}/.test(bar ?? ""));
check("尚無專案時顯示空白提示", await exists('[data-testid="no-projects"]'));
check("頁面沒有載入任何外部來源", (await evaluate(`performance.getEntriesByType("resource").every((r) => new URL(r.name).hostname.endsWith("localhost"))`)) === true);

// 2. 加入專案：錯誤輸入
await click('[data-testid="add-toggle"]');
await fill('[data-testid="add-repo"]', "relative\\path");
await click('[data-testid="add-submit"]');
await idle();
check("相對路徑被拒並顯示原因", (await text('[data-testid="add-error"]'))?.includes("絕對路徑"), await text('[data-testid="add-error"]'));
await fill('[data-testid="add-repo"]', path.join(root, "not-a-repo"));
await click('[data-testid="add-submit"]');
await idle();
check("非 Git 資料夾被拒", (await text('[data-testid="add-error"]'))?.includes("找不到 Git 專案"), await text('[data-testid="add-error"]'));
check("被拒後清單仍為空", !(await exists(row)));

// 3. 加入合成專案
await fill('[data-testid="add-repo"]', repo);
await click('[data-testid="add-submit"]');
await idle();
check("專案出現在清單", await exists(row));
check("狀態為尚未發布", (await text(inRow("state")))?.includes("尚未發布"), await text(inRow("state")));
check("建議動作為 Push", await evaluate(`${q(inRow("push"))}.classList.contains("primary")`));
check("加入專案不會發布", vaultHead() === null);
await shot("1-added.png");

// 4. 第一次 Push
await click(inRow("push"));
await idle();
check("Push 結果訊息", (await text(inRow("message")))?.includes("已發布第 1 代"), await text(inRow("message")));
check("狀態變為已同步", (await text(inRow("state")))?.includes("已同步"), await text(inRow("state")));
const head1 = vaultHead();
check("保管庫確實收到發布", head1 !== null, head1);

// 5. 新 commit → 重新整理 → 待上傳
writeFileSync(path.join(repo, "b.txt"), "two\n");
git(repo, "add", ".");
git(repo, "commit", "-q", "-m", "synthetic 2");
const local2 = git(repo, "rev-parse", "HEAD");
await click('[data-testid="refresh"]');
await idle();
check("新 commit 後顯示待上傳 1", (await text(inRow("state")))?.includes("待上傳 1"), await text(inRow("state")));

// 6. 有未提交變更時 Push：先確認
writeFileSync(path.join(repo, "a.txt"), "uncommitted\n");
await click(inRow("push"));
await idle();
check("出現未提交變更的確認列", await exists(inRow("confirm-dirty")));
check("確認前保管庫未改變", vaultHead() === head1);
check("補充說明提到未提交的變更", (await text(inRow("notes")))?.includes("未提交"), await text(inRow("notes")));
await shot("2-confirm-dirty.png");
await click(inRow("confirm-dirty-yes"));
await idle();
check("確認後發布第 2 代", (await text(inRow("message")))?.includes("已發布第 2 代"), await text(inRow("message")));
const head2 = vaultHead();
check("保管庫前進", head2 !== null && head2 !== head1);
check("未提交的內容仍在工作區", git(repo, "status", "--porcelain").includes("a.txt"));

// 7. 模擬本機落後：把合成專案退回上一個 commit → 待下載 → Pull
git(repo, "reset", "-q", "--hard", "HEAD~1");
await click('[data-testid="refresh"]');
await idle();
check("本機落後時顯示待下載 1", (await text(inRow("state")))?.includes("待下載 1"), await text(inRow("state")));
check("建議動作為 Pull", await evaluate(`${q(inRow("pull"))}.classList.contains("primary")`));
await click(inRow("push"));
await idle();
check("落後時 Push 被擋並說明", (await text(inRow("message")))?.includes("請先 Pull"), await text(inRow("message")));
check("被擋時保管庫未改變", vaultHead() === head2);
await click(inRow("pull"));
await idle();
check("Pull 結果訊息", (await text(inRow("message")))?.includes("已更新"), await text(inRow("message")));
check("本機回到已發布的 commit", git(repo, "rev-parse", "HEAD") === local2);
check("Pull 後狀態為已同步", (await text(inRow("state")))?.includes("已同步"), await text(inRow("state")));
await shot("3-final.png");

// 8. 多分支專案（由 CLI 登記）：逐分支呈現，部分完成不得顯示為成功（交叉審查 r1 的 R1）
amagi("project", "add", "--repo", multi, "--branch", "main", "--branch", "dev");
await click('[data-testid="refresh"]');
await idle();
check("CLI 登記的多分支專案出現在清單", await exists(mrow));
check("兩個分支皆未發布時顯示待上傳 2／2", (await text(inMulti("state")))?.includes("待上傳（2／2"), await text(inMulti("state")));
check("逐分支列出狀態", (await text(inMulti("refs")))?.includes("dev：尚未發布"), await text(inMulti("refs")));
await click(inMulti("push"));
await idle();
check("多分支全部發布為成功並附逐分支結果", (await hasClass(inMulti("message"), "ok")) && (await text(inMulti("message-details")))?.includes("dev："), await text(inMulti("message")));
check("全部分支相等才顯示已同步", (await text(inMulti("state")))?.includes("已同步"), await text(inMulti("state")));
// main 新增 commit、dev 退回一個 commit（落後保管庫）
commit(multi, "m2.txt", "m2\n", "main 2");
const devPublished = git(multi, "rev-parse", "dev");
git(multi, "branch", "-f", "dev", "dev~1");
await click('[data-testid="refresh"]');
await idle();
check("一個待上傳、一個待下載時不建議單一動作", (await text(inMulti("state")))?.includes("各分支狀態不同"), await text(inMulti("state")));
const headBefore = vaultHead();
await click(inMulti("push"));
await idle();
const partial = await text(inMulti("message"));
check("main 已發布、dev 被擋：訊息為部分完成", partial?.includes("部分完成") && partial.includes("dev 未發布"), partial);
check("部分完成不以成功樣式呈現", (await hasClass(inMulti("message"), "refused")) && !(await hasClass(inMulti("message"), "ok")));
check("main 確實已發布", vaultHead() !== headBefore);
const after = await text(inMulti("state"));
check("主要分支已相等但 dev 落後：不顯示已同步", !after?.includes("已同步") && after?.includes("待下載"), after);
check("逐分支顯示 dev 待下載 1", (await text(inMulti("refs")))?.includes("dev：待下載 1"), await text(inMulti("refs")));
await shot("4-multi-partial.png");
await click(inMulti("pull"));
await idle();
check("Pull 後 dev 回到已發布的 commit", git(multi, "rev-parse", "dev") === devPublished);
check("Pull 後整個專案為已同步", (await text(inMulti("state")))?.includes("已同步"), await text(inMulti("state")));

// 9. 重新整理失敗時不得殘留舊狀態（交叉審查 r1 的 R2）：暫時把資料庫換成無效檔案
const db = path.join(home, "amagi.db");
renameSync(db, `${db}.bak`);
writeFileSync(db, "not a database");
await click('[data-testid="refresh"]');
await idle();
check("重新整理失敗時顯示錯誤橫幅", await exists('[data-testid="fatal"]'), await text('[data-testid="fatal"]'));
const states = await evaluate(`[...document.querySelectorAll('[data-testid="state"]')].map((e) => e.innerText)`);
check("失敗後既有各列不再顯示已同步", states.length === 2 && states.every((s) => s.includes("無法取得狀態")), states);
check("各列說明狀態未能確認", (await text(inRow("status-error")))?.includes("未能確認"), await text(inRow("status-error")));
await shot("5-refresh-failed.png");
copyFileSync(`${db}.bak`, db);
await click('[data-testid="refresh"]');
await idle();
check("資料庫恢復後重新整理回到已同步", !(await exists('[data-testid="fatal"]')) && (await text(inRow("state")))?.includes("已同步"), await text(inRow("state")));

} finally {
  child.kill();
}

const failed = results.filter((r) => !r.ok);
console.log(`\n共 ${results.length} 項，失敗 ${failed.length} 項`);
for (const f of failed) console.log(`  FAIL ${f.name}`);
ws.close();
process.exit(failed.length === 0 ? 0 : 1);
