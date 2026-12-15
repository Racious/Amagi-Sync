// 實機驗證：以 WebView2 遠端除錯埠驅動真實的 Amagi Sync 視窗（UI → Tauri 指令 → 服務層 → 引擎）。
//
// 全程合成資料：暫存目錄內的合成 repo、本機 bare 保管庫與獨立資料目錄；不連網、不碰正式資料目錄。
// 前置：`cargo build --release -p amagi-sync-cli`（repo 根目錄）與 `npx tauri build --no-bundle`（desktop/）。
// 用法（在 desktop/）：node e2e/drive.mjs [port]
// 截圖與資料留在印出的暫存目錄；全部通過時 exit 0。
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const basePort = Number(process.argv[2] ?? "9333");
const cli = path.join(here, "..", "..", "target", "release", "amagi-sync.exe");
const app = path.join(here, "..", "src-tauri", "target", "release", "amagi-sync-desktop.exe");
const root = mkdtempSync(path.join(os.tmpdir(), "amagi-e2e-"));
const home = path.join(root, "home");
// D21：第二台（以邀請碼加入）與第三台（在視窗完成第一台設定）的資料目錄；都不預先建立
const homeC = path.join(root, "home-c");
const homeF = path.join(root, "home-f");
const workC = path.join(root, "c-work");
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

async function target(port) {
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

let child = null;
let ws = null;
let launches = 0;
let seq = 0;
const pending = new Map();

/** 以指定的資料目錄開啟視窗（先關掉前一個）；每次用不同的除錯埠。相當於換一台電腦操作。 */
async function launch(dataDir) {
  if (ws) ws.close();
  if (child) {
    child.kill();
    await sleep(500);
  }
  pending.clear();
  const port = basePort + launches++;
  child = spawn(app, [], {
    env: {
      ...process.env,
      AMAGI_SYNC_HOME: dataDir,
      // 全程不連網：不向 GitHub 查詢新版（D22）
      AMAGI_SYNC_NO_UPDATE_CHECK: "1",
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
      // 每個資料目錄用自己的 WebView2 設定檔，避免前一個視窗的程序仍佔用除錯埠
      WEBVIEW2_USER_DATA_FOLDER: path.join(root, `webview-${launches}`),
    },
    stdio: "ignore",
  });
  const page = await target(port);
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => {
    ws.onopen = res;
    ws.onerror = rej;
  });
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
    }
  };
}

await launch(home);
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
/** 截圖只是輔助證據：視窗被遮住或未重繪時截圖指令不會回應，逾時即略過，不影響驗證。 */
let shotsEnabled = true;
async function shot(name) {
  if (!shotsEnabled) return;
  await send("Page.bringToFront");
  const r = await Promise.race([send("Page.captureScreenshot", { format: "png" }), sleep(5000).then(() => null)]);
  if (r === null || !r.result?.data) {
    shotsEnabled = false;
    console.log(`SKIP  截圖 ${name}（視窗未重繪；之後的截圖一併略過）`);
    return;
  }
  writeFileSync(path.join(root, name), Buffer.from(r.result.data, "base64"));
}

const row = '[data-testid="row-demo-project"]';
const inRow = (id) => `${row} [data-testid="${id}"]`;
const mrow = '[data-testid="row-multi-project"]';
const inMulti = (id) => `${mrow} [data-testid="${id}"]`;
const hasClass = (sel, cls) => evaluate(`${q(sel)}.classList.contains(${JSON.stringify(cls)})`);
const value = (sel) => evaluate(`${q(sel)}?.value ?? null`);
const bodyText = () => evaluate(`document.body.innerText`);
const testid = (id) => `[data-testid="${id}"]`;
/** 保管庫目前 head 內的檔案路徑。 */
function vaultFiles() {
  return git(root, `--git-dir=${vault}`, "ls-tree", "-r", "--name-only", "refs/heads/main").split("\n");
}
const inviteFiles = () => vaultFiles().filter((f) => f.startsWith("invites/"));
const CODE = /^[0-9A-Z]{5}(-[0-9A-Z]{5}){4}$/;

try {

// 1. 啟動畫面
await idle();
check("視窗標題列顯示程式名稱", (await text("h1")) === "Amagi Sync");
const bar = await text('[data-testid="statusbar"]');
check("狀態列顯示本機保管庫路徑", bar?.includes("vault.git"), bar);
check("狀態列顯示指紋", /[0-9A-F]{4}(-[0-9A-F]{4}){7}/.test(bar ?? ""));
check("尚無專案時顯示空白提示", await exists('[data-testid="no-projects"]'));
check("頁面沒有載入任何外部來源", (await evaluate(`performance.getEntriesByType("resource").every((r) => new URL(r.name).hostname.endsWith("localhost"))`)) === true);

// 1b. 自動更新（D22）：本腳本以環境變數停用連線，只驗證畫面行為
check("狀態列顯示目前版本", /版本 \d+\.\d+\.\d+/.test((await text(testid("version"))) ?? ""), await text(testid("version")));
// 標題列版號：限定在 header 內且實際可見；主畫面記下的值供第一次設定畫面比對（同一執行檔）
const headerVersion = 'header.bar [data-testid="app-version"]';
const shownVersion = (await evaluate(`${q(headerVersion)}?.checkVisibility() ?? false`)) ? await text(headerVersion) : null;
check("標題列常駐顯示目前版本，且與狀態列一致", shownVersion !== null && shownVersion === `v${(await text(testid("version")))?.match(/\d+\.\d+\.\d+/)?.[0]}`, shownVersion);
check("背景檢查更新失敗不打擾使用者", !(await exists(testid("update"))) && !(await exists(testid("update-error"))));
await click(testid("update-check"));
for (let i = 0; i < 50 && !(await exists(testid("update-error"))); i++) await sleep(100);
check("手動檢查更新失敗會說明原因，不說成已是最新", (await text(testid("update-error")))?.includes("已停用更新檢查") && !(await exists(testid("update-none"))), await text(testid("update-error")));
await click(testid("update-dismiss"));
check("關閉更新訊息後恢復原狀", !(await exists(testid("update-error"))));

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

// ───────────── D21：邀請碼加入新電腦 ─────────────

// 10. A 的視窗：邀請新電腦
await click(testid("invite-toggle"));
check("出現邀請面板並說明會做什麼", (await text(testid("invite-panel")))?.includes("重新加密"), await text(testid("invite-panel")));
check("產生前保管庫沒有邀請包", inviteFiles().length === 0);
await click(testid("invite-create"));
await idle();
const code = await text(testid("invite-code"));
check("顯示邀請碼（5 組 5 字）", CODE.test(code ?? ""), code?.length);
check("顯示保管庫位址", (await text(testid("invite-url")))?.includes("vault.git"), await text(testid("invite-url")));
const rotated = await text(testid("invite-rotation"));
check("兩個專案都已重新加密", rotated?.includes("demo-project：已重新加密") && rotated.includes("multi-project：已重新加密"), rotated);
check("全部重新加密時沒有警告", !(await exists(testid("invite-rotation-warn"))));
check("保管庫出現一個邀請包", inviteFiles().length === 1, inviteFiles());
check("邀請後各專案仍為已同步、不需再重新加密", (await text(inRow("state")))?.includes("已同步") && !(await exists(inRow("rotation"))), await text(inRow("state")));
await shot("6-invite.png");
await click(testid("invite-done"));
check("按完成後面板關閉，畫面不再有邀請碼", !(await exists(testid("invite-panel"))) && !(await bodyText()).includes(code));
await click(testid("invite-toggle"));
await sleep(400);
check("重新開啟面板：列出未使用的邀請，但不顯示邀請碼", (await exists(testid("invite-list"))) && !(await bodyText()).includes(code), await text(testid("invite-list")));
await click(testid("invite-close"));
const headA = git(repo, "rev-parse", "HEAD");

// 11. 新電腦 C 的視窗：全新資料目錄，只輸入保管庫位址與邀請碼
await launch(homeC);
await idle();
check("新電腦顯示第一次設定畫面，預設為輸入邀請碼", (await exists(testid("not-initialized"))) && (await exists(testid("join-form"))));
check("第一次設定畫面的標題列也顯示同一版本", (await evaluate(`${q(headerVersion)}?.checkVisibility() ?? false`)) && (await text(headerVersion)) === shownVersion, await text(headerVersion));
await fill(testid("join-url"), vault.split(path.sep).join("/"));
await fill(testid("join-code"), "ABCDE");
await click(testid("join-submit"));
await idle();
check("邀請碼打錯：說明原因，仍停在設定畫面", (await text(testid("setup-error")))?.includes("邀請碼格式錯誤") && (await exists(testid("not-initialized"))), await text(testid("setup-error")));
// 保管庫暫時寫不進去（鎖住分支）：邀請讀得到、驗證通過，但無法領取 → 尚未完成加入（r1 審查 R1／R2）
const vaultLock = path.join(vault, "refs", "heads", "main.lock");
writeFileSync(vaultLock, "");
await fill(testid("join-code"), code.toLowerCase());
await click(testid("join-submit"));
await idle();
check("保管庫暫時無法寫入：說明尚未完成加入，仍停在設定畫面", (await text(testid("setup-error")))?.includes("尚未完成加入") && (await exists(testid("not-initialized"))), await text(testid("setup-error")));
check("尚未完成時邀請包仍在保管庫（未被領取）", inviteFiles().length === 1, inviteFiles());
check("邀請碼仍留在輸入框，可直接再按一次", (await value(testid("join-code")))?.length === 29, (await value(testid("join-code")))?.length);
await shot("7a-join-not-yet.png");
rmSync(vaultLock);
await click(testid("join-submit"));
await idle();
check("排除原因後以同一組邀請碼接續，完成加入", (await text(testid("flash")))?.includes("已加入"), await text(testid("flash")));
check("加入後顯示保管庫與指紋", (await text(testid("statusbar")))?.includes("vault.git") && /[0-9A-F]{4}(-[0-9A-F]{4}){7}/.test((await text(testid("statusbar"))) ?? ""));
check("邀請包用完即從保管庫刪除", inviteFiles().length === 0, inviteFiles());
check("不必輸入專案 ID 就列出可取回的專案", (await exists(testid("avail-demo-project"))) && (await exists(testid("avail-multi-project"))), await text(testid("available")));
check("沒有本機專案可參考時，取回位置留空待填", (await value(`${testid("avail-demo-project")} ${testid("avail-dest")}`)) === "");
await shot("7-joined.png");
// 取回位置填錯（相對路徑）
await fill(`${testid("avail-demo-project")} ${testid("avail-dest")}`, "relative");
await click(`${testid("avail-demo-project")} ${testid("avail-restore")}`);
await idle();
check("取回位置不是絕對路徑：被拒並說明", (await text(`${testid("avail-demo-project")} ${testid("avail-error")}`))?.includes("絕對路徑") && !(await exists(row)));
mkdirSync(workC);
const destDemo = path.join(workC, "demo-project");
await fill(`${testid("avail-demo-project")} ${testid("avail-dest")}`, destDemo);
await click(`${testid("avail-demo-project")} ${testid("avail-restore")}`);
await idle();
check("取回後專案出現在清單並說明位置", (await text(inRow("message")))?.includes("已取回專案：main 位於"), await text(inRow("message")));
check("取回的內容與原電腦相同", git(destDemo, "rev-parse", "HEAD") === headA);
check("取回後狀態為已同步", (await text(inRow("state")))?.includes("已同步"), await text(inRow("state")));
check("已取回的專案不再列在可取回區", !(await exists(testid("avail-demo-project"))) && (await exists(testid("avail-multi-project"))));
const destMulti = path.join(workC, "multi-project");
check("第二個專案的取回位置自動帶入同一個上層資料夾", (await value(`${testid("avail-multi-project")} ${testid("avail-dest")}`))?.endsWith(path.join("c-work", "multi-project")), await value(`${testid("avail-multi-project")} ${testid("avail-dest")}`));
check("多分支專案可選擇分支，預設 main", (await value(`${testid("avail-multi-project")} ${testid("avail-branch")}`)) === "main");
// 第二個專案：這台電腦早就 clone 過 → 接上既有資料夾（r1 審查 R6），不必取回到新資料夾
await fill(`${testid("avail-multi-project")} ${testid("avail-dest")}`, workC);
await click(`${testid("avail-multi-project")} ${testid("avail-attach")}`);
await idle();
check("接上的資料夾不是 Git 專案：被拒並說明，不登記", (await text(`${testid("avail-multi-project")} ${testid("avail-error")}`))?.includes("找不到 Git 專案") && !(await exists(mrow)), await text(`${testid("avail-multi-project")} ${testid("avail-error")}`));
// 接錯資料夾（r2 審查 F5）：一個毫無關係的 Git 專案。被擋下、不登記，也不在那個資料夾留下任何 ref
const wrongDir = path.join(workC, "unrelated");
mkdirSync(wrongDir);
git(wrongDir, "init", "-q", "-b", "main");
commit(wrongDir, "other.txt", "something else" + String.fromCharCode(10), "unrelated");
await fill(`${testid("avail-multi-project")} ${testid("avail-dest")}`, wrongDir);
await click(`${testid("avail-multi-project")} ${testid("avail-attach")}`);
await idle();
check("接上毫無關係的 Git 專案：被拒並說明，不登記", (await text(`${testid("avail-multi-project")} ${testid("avail-error")}`))?.includes("沒有共同歷史") && !(await exists(mrow)) && git(wrongDir, "for-each-ref", "refs/remotes/amagi", "refs/amagi") === "", await text(`${testid("avail-multi-project")} ${testid("avail-error")}`));
await shot("7a-attach-wrong-folder.png");
git(root, "clone", "-q", "-b", "main", multi, destMulti);
const cloneHead = git(destMulti, "rev-parse", "HEAD");
await fill(`${testid("avail-multi-project")} ${testid("avail-dest")}`, destMulti);
await click(`${testid("avail-multi-project")} ${testid("avail-attach")}`);
await idle();
check("接上既有資料夾後專案出現在清單並說明", (await text(inMulti("message")))?.includes("已接上既有資料夾"), await text(inMulti("message")));
check("接上不改動工作區，且讀得到狀態（既有 clone 還沒有 dev 分支：待下載）", git(destMulti, "rev-parse", "HEAD") === cloneHead && cloneHead === git(multi, "rev-parse", "main") && !(await text(inMulti("state")))?.includes("無法取得狀態") && (await text(inMulti("refs")))?.includes("dev"), `${await text(inMulti("state"))} / ${await text(inMulti("refs"))}`);
await shot("7b-attached.png");
await click(inMulti("pull"));
await idle();
check("接上後 Pull：補上 dev 分支並回到已同步", git(destMulti, "rev-parse", "dev") === git(multi, "rev-parse", "dev") && git(destMulti, "rev-parse", "HEAD") === cloneHead && (await text(inMulti("state")))?.includes("已同步"), `${await text(inMulti("state"))} / ${await text(inMulti("message"))}`);
check("全部取回後可取回區消失", !(await exists(testid("available"))));
// 反方向：新電腦提交並發布
commit(destDemo, "from-c.txt", "c\n", "from c");
const headC = git(destDemo, "rev-parse", "HEAD");
await click(testid("refresh"));
await idle();
check("新電腦的新 commit 顯示待上傳 1", (await text(inRow("state")))?.includes("待上傳 1"), await text(inRow("state")));
await click(inRow("push"));
await idle();
check("新電腦可以發布", (await text(inRow("message")))?.includes("已發布第"), await text(inRow("message")));
await shot("8-new-computer.png");

// 12. 回到 A 的視窗：取回新電腦發布的版本，並得知邀請已被使用
await launch(home);
await idle();
check("原電腦看到新電腦發布的版本（待下載 1）", (await text(inRow("state")))?.includes("待下載 1"), await text(inRow("state")));
await click(inRow("pull"));
await idle();
check("原電腦 Pull 到新電腦的 commit", git(repo, "rev-parse", "HEAD") === headC, await text(inRow("message")));
check("通知：邀請已被使用", (await text(testid("notices")))?.includes("邀請已被使用"), await text(testid("notices")));
await click(testid("notices-ack"));
await idle();
check("按「知道了」後通知消失", !(await exists(testid("notices"))));
await click(testid("invite-toggle"));
await sleep(400);
check("已使用的邀請不再列出", !(await exists(testid("invite-list"))));

// 13. 取消邀請 → 需要重新加密 → 視窗內完成
await click(testid("invite-create"));
await idle();
const code2 = await text(testid("invite-code"));
check("第二組邀請碼與第一組不同", CODE.test(code2 ?? "") && code2 !== code);
await click(testid("invite-done"));
await click(testid("invite-toggle"));
await sleep(400);
await click(testid("invite-cancel"));
await idle();
check("取消邀請：說明已撤銷", (await text(testid("invite-message")))?.includes("已取消邀請"), await text(testid("invite-message")));
check("取消後保管庫的邀請包已刪除", inviteFiles().length === 0, inviteFiles());
check("取消後不再列出該邀請", !(await exists(testid("invite-list"))));
await click(testid("invite-close"));
check("取消後專案提示需要重新加密", (await exists(inRow("rotation"))) && (await text(inRow("notes")))?.includes("重新加密"), await text(inRow("notes")));
// 有未提交變更時重新加密：先確認
writeFileSync(path.join(repo, "a.txt"), "uncommitted again\n");
const headBeforeRotate = vaultHead();
await click(inRow("rotate"));
await idle();
check("重新加密遇到未提交變更：先確認，尚未發布", (await text(inRow("confirm-dirty")))?.includes("重新加密只會同步") && vaultHead() === headBeforeRotate, await text(inRow("confirm-dirty")));
await click(inRow("confirm-dirty-yes"));
await idle();
check("確認後完成重新加密", (await text(inRow("message")))?.includes("已重新加密") && vaultHead() !== headBeforeRotate, await text(inRow("message")));
check("重新加密後提示消失", !(await exists(inRow("rotation"))));
await click(inMulti("rotate"));
await idle();
check("另一個專案也可重新加密", (await text(inMulti("message")))?.includes("已重新加密") && !(await exists(inMulti("rotation"))), await text(inMulti("message")));
check("通知：邀請已取消", (await text(testid("notices")))?.includes("邀請已取消"), await text(testid("notices")));
await shot("9-cancel-rotate.png");
git(repo, "checkout", "--", "a.txt");

// 14. 第三台 F：在視窗完成「第一台電腦」的設定（不靠命令列）
await launch(homeF);
await idle();
await click(testid("setup-first-tab"));
await click(testid("init-submit"));
await idle();
check("視窗內完成初始化並顯示採用的 Git", (await text(testid("flash")))?.includes("已完成初始化") && (await text(testid("flash")))?.includes("Git"), await text(testid("flash")));
check("初始化後請使用者在畫面輸入保管庫位址", await exists(testid("no-storage")));
await fill(testid("storage-url"), "https://user:secret@example.invalid/v.git");
await click(testid("storage-submit"));
await idle();
const storageError = await text(testid("storage-error"));
check("含帳密的保管庫位址被拒，訊息不含密碼", storageError !== null && !storageError.includes("secret"), storageError);
await fill(testid("storage-url"), vault.split(path.sep).join("/"));
await click(testid("storage-submit"));
await idle();
check("設定保管庫後狀態列顯示位址", (await text(testid("statusbar")))?.includes("vault.git"), await text(testid("statusbar")));
const notForMe = await text(testid("available-notes"));
check("未受邀的電腦看不到專案內容，只被告知有專案尚未加密給它", notForMe?.includes("2 個專案尚未加密給這台電腦") && !(await exists(testid("avail-demo-project"))), notForMe);
check("未受邀的電腦沒有邀請以外的捷徑：沒有可取回的專案", await exists(testid("no-projects")));
await shot("10-first-computer.png");

} finally {
  if (child) child.kill();
}

const failed = results.filter((r) => !r.ok);
console.log(`\n共 ${results.length} 項，失敗 ${failed.length} 項`);
for (const f of failed) console.log(`  FAIL ${f.name}`);
if (ws) ws.close();
process.exit(failed.length === 0 ? 0 : 1);
