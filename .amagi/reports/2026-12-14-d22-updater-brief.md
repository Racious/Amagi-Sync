---
type: review-brief
project: amagi-sync
topic: d22-updater
date: 2026-12-14
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：D22 自動更新與 CI 發布

## 目前狀態

- 最新輪次：r2
- 狀態：r1 修正完成，已送複審，等待審查報告
- 當前持有人：Codex（審查方）
- 裁定結果：r1 五項必要修正全數採納並已修正
- 受審指紋：見 r2「Repo／版本／比較範圍」的檔案指紋表

<!-- ROUNDS -->

## r1

### 目的與驗收

- 目的：使用者 2026-12-11 裁示「順便做自動更新」，並裁決原始碼倉改為公開、更新器併入尚未發布的 0.2.0。D21 之後新舊版不能混用，所有電腦須一起升級，因此需要自動更新。
- 驗收（依 `DECISIONS.md` D22，第 265 行起；步驟清單在 `.amagi/workflow-state.md`「工作線：自動更新與 CI 發布」）：
  1. 已安裝的程式能從 `https://github.com/Racious/Amagi-Sync/releases/latest/download/latest.json` 得知新版；更新檔須通過內建公鑰的簽章驗證才安裝。
  2. 不自動安裝：啟動時背景檢查一次，有新版只提示，使用者按下才下載安裝。背景檢查失敗不打擾；手動檢查失敗要說明原因，不可說成「已是最新」。
  3. 更新器只在 Rust 端使用；視窗權限維持只有 `core:default`，網頁端不能指定下載來源、版本或網址。
  4. 與同步互斥：安裝前取得與 CLI 共用的互斥鎖並持有到行程結束；同步進行中不安裝。
  5. 推送 `v*` 標籤觸發 CI：核對版號、取出該版 CHANGELOG 說明、確認簽章金鑰已設定、測試全過，才建置、簽署並建立 Release。
  6. 既有安全不變量不退步（`AGENTS.md`、`ACCEPTANCE.md`）：Tauri 最小權限；祕密不落地於版控、輸出與日誌；保管庫只含密文。

### Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`f5f09bc42e49be770c4d685e5593791a3c94a1bb`（本機 HEAD，領先 `origin/main` `757a493` 一個提交、未推送；內容為 0.2.0 版號與安裝程式打包設定，不在本次受審範圍，僅供對照）。
- Head：**未提交的工作目錄**（無 staged；含 unstaged 與未追蹤檔）。
- 範圍取得時間：2026-12-14 13:45。接手時若指紋不同，請在報告註明實際所見。
- 檢視方式：`git --no-optional-locks status --short --untracked-files=all`、`git diff f5f09bc`；未追蹤檔直接讀檔。
- 受審檔案與指紋（`git hash-object` 前 12 碼）：

| 狀態 | 檔案 | 指紋 |
|---|---|---|
| M | `.gitignore` | `a9b1cf735531` |
| M | `ARCHITECTURE.md` | `aea69edef61a` |
| M | `CHANGELOG.md` | `ae62f1e1607f` |
| M | `DECISIONS.md` | `fc902892288d` |
| M | `TASKS.md` | `57e969a1e70f` |
| M | `desktop/e2e/drive.mjs` | `b3a95056993a` |
| M | `desktop/src-tauri/Cargo.lock` | `2a23191ec1b6` |
| M | `desktop/src-tauri/Cargo.toml` | `ca922205867f` |
| M | `desktop/src-tauri/capabilities/default.json` | `7360fc2adcfe` |
| M | `desktop/src-tauri/src/core.rs` | `60b19ae2e6c9` |
| M | `desktop/src-tauri/src/lib.rs` | `53395552af1e` |
| M | `desktop/src-tauri/tauri.conf.json` | `57e2804afe72` |
| M | `desktop/src-tauri/tests/core.rs` | `a43415664b2f` |
| M | `desktop/src/App.vue` | `536abc540ea9` |
| M | `desktop/src/api.ts` | `03bf7533cd5a` |
| M | `desktop/src/style.css` | `eca2c687a35c` |
| M | `desktop/src/text.test.ts` | `ff1c253ea37d` |
| M | `desktop/src/text.ts` | `723d2165153d` |
| ?? | `.github/workflows/release.yml` | `0f98bde9438d` |
| ?? | `desktop/src-tauri/src/update.rs` | `95d2afe7a21e` |
| ?? | `desktop/src/UpdatePanel.vue` | `e4c748efcc07` |
| ?? | `scripts/extract-changelog.mjs` | `5ebefb631072` |
| ?? | `scripts/extract-changelog.test.mjs` | `29658eb83a84` |

- `.amagi/workflow-state.md` 亦有未提交變更，屬工作軌跡，供查證用，不列為受審成果（主導方會持續追加）。
- 不在範圍：`crates/`（本次未改）、`poc/`、`docs/`、`pairing/`（本機排除）、`.amagi/history`、`desktop/node_modules`、`desktop/dist`、各 `target/`。
- repo 之外的 `C:\Users\User\.tauri\amagi-sync-updater.key` 是簽章私鑰：**請勿讀取其內容**；同目錄的 `.pub` 可讀。

### 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入、不得推送或打 tag；不改 git 設定；審查方只審不改受審成果；不讀取簽章私鑰。這台是公司電腦。
- 已裁決（使用者）：
  - 做自動更新並併入 0.2.0；原始碼倉改公開、不另設發布倉（12/11）。保管庫倉維持 Private。
  - 不自動安裝，由使用者按下才安裝（D22）。
  - 簽章金鑰由主導方代產、**無密碼**，存於 repo 之外（12/14；原定為使用者自產並設密碼）。金鑰存放方式不必重審，但若認為無密碼使某項實作或流程產生額外風險，可以提出。
- 可討論的設計選擇（主導方實作時自行決定，請對等評估）：
  - 不照 Amagi Core 由前端呼叫 updater plugin，改為只在 Rust 端使用、前端走三個指令（`app_version`、`update_check`、`update_install`）；因此未加入 process plugin。
  - `update_install` 自行重新查詢一次，不接受前端傳入的版本或網址。
  - 尚未初始化時安裝更新不取互斥鎖。
  - 互斥鎖取得後持有到行程結束；安裝失敗時鎖的釋放時機請一併檢視。
  - 環境變數 `AMAGI_SYNC_NO_UPDATE_CHECK`（非空即不連更新來源）是為實機腳本而設，正式環境同樣有效。
  - CI 在同一個 job 內先測試再以 `tauri-apps/tauri-action@v0` 建置發布；第三方 action 以版本標籤而非 commit SHA 釘選；`releaseDraft: false` 直接公開發布。
  - Windows 更新採 `passive` 安裝模式。

### 完成宣稱與證據

計畫與逐步紀錄：`.amagi/workflow-state.md`「工作線：自動更新與 CI 發布」的「步驟清單」與「步驟結果」（含末段「步驟 1、6 收尾（2026-12-14）」）。以下皆為主導方陳述；標「實跑」者有當時的指令輸出，仍請自行重跑查證。

| 驗收 | 實作位置 | 證據 | 狀態 |
|---|---|---|---|
| 1 更新來源與簽章驗證 | `desktop/src-tauri/tauri.conf.json`（`plugins.updater`、`createUpdaterArtifacts`）、`update.rs` | 12/14 實跑：以正式金鑰 `npx tauri build` exit 0，產出安裝檔與 `.sig`；`.sig` 的金鑰識別碼與 `.pub` 相符（`5fe847917079c47b`） | 建置與簽署已證實；**實際下載、驗證、安裝未證實** |
| 2 不自動安裝與提示 | `desktop/src/UpdatePanel.vue`、`App.vue`、`text.ts`（`UpdateState`、`afterUpdateCheck` 等） | 12/14 實跑：`npm test` 22／0（其中 5 項為本次新增）；實機腳本含「背景檢查更新失敗不打擾使用者」「手動檢查更新失敗會說明原因」等 4 項 | 失敗路徑已證實；**有新版時的提示與安裝流程未以真實更新來源驗證** |
| 3 最小權限 | `capabilities/default.json`、`lib.rs`（註冊 plugin 與指令）、`update.rs` | 讀檔：capabilities 只改說明文字 | 主導方陳述，請查證 |
| 4 與同步互斥 | `update.rs` `hold_lock`、`update_install` | `desktop/src-tauri/tests/core.rs` 新增 1 項；12/14 實跑 `cargo test` 13／0 | **`update_install` 持鎖行為無直接測試** |
| 5 CI 發布 | `.github/workflows/release.yml`、`scripts/extract-changelog.mjs` | 12/11 實跑：`node --test scripts/extract-changelog.test.mjs` 2／0；對 `v0.2.0` 取出 40 行、對不存在的版本結束碼 1 | 腳本已證實；**工作流程本身從未執行** |
| 6 不變量 | 全部 | 12/14 實跑：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通過；實機腳本 `node e2e/drive.mjs` 106／0、exit 0 | 見未測項 |

未測項：

- CI 工作流程（本機無 Actions 執行環境；推送標籤後才會第一次執行）。`tauri-action` 的輸入參數沿用 Amagi Core 的寫法，另加 `projectPath: desktop`，未實跑。
- 實際升級流程、`update_install` 的下載與安裝路徑（需要兩個已發布版本）。
- 主 workspace `cargo test --workspace` 於 12/11 為 291／0，12/14 未重跑（`crates/` 未改）；主 workspace clippy 本工作線未重跑。
- 實機腳本 12/11 第一次執行在「第一次 Push」後中斷（結束碼 13），原因未查明；其後兩次執行皆一次通過。
- 送審前自驗：需求對照如上表；功能驗證如上。**紀錄自查未完整執行**——實作於 12/11 的工作階段完成，12/14 接續的工作階段只逐行讀過 `update.rs`、`release.yml`、`tauri.conf.json` 的公鑰變更與 `DECISIONS.md` D22，其餘差異未重新逐行核對。本工作線未做過同類掃描。

### 審查重點

- 重要缺陷與需求完成度。同時檢查宣稱完成卻缺證據之處，以及 diff 中無計畫涵蓋的變更；未證實不等於未實作。
- 安全面優先：
  - 更新通道是新的信任根。網頁端是否有任何途徑影響下載來源、版本或安裝行為；指令是否如宣稱不接受前端輸入。
  - `Cargo.lock` 新增約 388 行相依：新增的 crate 與功能旗標是否超出更新器所需。
  - CI：`permissions` 範圍、secrets 是否可能出現在日誌或被不可信的步驟取得、標籤名稱與 CHANGELOG 內容寫入 `GITHUB_OUTPUT` 的方式是否可被注入、第三方 action 的釘選方式。
  - 倉庫即將公開：受審檔案與 `.github/` 是否含不該公開的資訊。
- 正確性：
  - `update_install` 的鎖：取得、持有、安裝失敗後的釋放，以及與視窗內單一操作互斥的關係。
  - 更新檢查三種結果（有新版／已是最新／失敗）在前端的狀態轉換；背景與手動檢查的差異是否如 D22。
  - `AMAGI_SYNC_NO_UPDATE_CHECK` 的判斷與錯誤訊息。
  - CI 版號核對是否涵蓋所有版號來源（例如 `Cargo.toml`）；CHANGELOG 擷取腳本的邊界。
- 文件與實作是否一致：`DECISIONS.md` D22、`ARCHITECTURE.md`「自動更新與發布」、`CHANGELOG.md` 0.2.0、`TASKS.md` D22。
- 原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節省略，不以發現數為目標。

### 報告與接手

- 審查報告（審查方寫，`type: review`，本輪以 `## r1` 追加）：repo 相對路徑 `.amagi/reports/2026-12-14-d22-updater-review.md`；本機絕對路徑 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-14-d22-updater-review.md`。
- 評估與修正結果（主導方寫）：`.amagi/reports/2026-12-14-d22-updater-resolution.md`。
- 本專案的審查三檔依交接活頁慣例放在 repo 內 `.amagi/reports/`，不放 vault。本案採一角色一檔、輪次追加的新格式；同目錄既有的 `…-rN-…` 舊檔不遷移。
- 每項必要修正請註明查找程度（僅見此處／範圍內已查共 N 處／未查同類）。
- 主導方讀報告後逐項評估，裁決與修正證據寫入 resolution，並附下一步。

## r2

### 本輪差異

- 前輪報告：`.amagi/reports/2026-12-14-d22-updater-review.md` r1（R1–R4 中、R5 低）。
- 主導方評估、使用者裁決、同類掃描表、修正內容與重驗證據：`.amagi/reports/2026-12-14-d22-updater-resolution.md` r1（「同類掃描表」一節請先核對）。
- 使用者裁決「照建議全修」：R1–R5 全修；比較方案只採「界定字串每次唯一」。草稿發布、job 拆分與 SHA 釘選不做，已記入 `DECISIONS.md` D22 的已知限制；停用 `zip` 不採納。
- 行為變更摘要：
  - R1：安裝更新一律取共用鎖（`core::lock_for_update`，未初始化時先建立資料目錄）。
  - R2：查詢改在取鎖之前並設 30 秒時限；下載設 10 分鐘時限（整個下載）。
  - R3：後端記住最近一次提示的版號，重查不同或已無新版時不安裝，`update_install` 回傳 `InstallOutcome` 由畫面更新提示。
  - R4：`scripts/check-versions.mjs` 核對兩份 Cargo manifest 的本地套件與三個 JSON；CI 的 Setup Rust 移到核對之前。
  - R5：四份文件對齊。

### Repo／版本／比較範圍

- Base 不變：`f5f09bc42e49be770c4d685e5593791a3c94a1bb`。Head：未提交的工作目錄（無 staged）。
- 範圍取得時間：2026-12-14 14:03。共 25 檔（r1 的 23 檔加 2 個新增腳本）：

| 狀態 | 檔案 | 指紋 | 與 r1 相比 |
|---|---|---|---|
| M | `.gitignore` | `a9b1cf735531` | 未變 |
| M | `ARCHITECTURE.md` | `231c1cef0840` | 已改 |
| M | `CHANGELOG.md` | `efd2eaccb108` | 已改 |
| M | `DECISIONS.md` | `d6975084d799` | 已改 |
| M | `TASKS.md` | `b497eaa0b9dd` | 已改 |
| M | `desktop/e2e/drive.mjs` | `b3a95056993a` | 未變 |
| M | `desktop/src-tauri/Cargo.lock` | `2a23191ec1b6` | 未變 |
| M | `desktop/src-tauri/Cargo.toml` | `ca922205867f` | 未變 |
| M | `desktop/src-tauri/capabilities/default.json` | `7360fc2adcfe` | 未變 |
| M | `desktop/src-tauri/src/core.rs` | `7d3600094e3e` | 已改 |
| M | `desktop/src-tauri/src/lib.rs` | `6e0a87b3104c` | 已改 |
| M | `desktop/src-tauri/tauri.conf.json` | `57e2804afe72` | 未變 |
| M | `desktop/src-tauri/tests/core.rs` | `925b7d93f060` | 已改 |
| M | `desktop/src/App.vue` | `536abc540ea9` | 未變 |
| M | `desktop/src/api.ts` | `c2f16dca0b3c` | 已改 |
| M | `desktop/src/style.css` | `eca2c687a35c` | 未變 |
| M | `desktop/src/text.test.ts` | `a26d6ff1421a` | 已改 |
| M | `desktop/src/text.ts` | `f66056d74af4` | 已改 |
| ?? | `.github/workflows/release.yml` | `f447146dabc2` | 已改 |
| ?? | `desktop/src-tauri/src/update.rs` | `b44a4a8a99f8` | 已改 |
| ?? | `desktop/src/UpdatePanel.vue` | `cac5c24d37f3` | 已改 |
| ?? | `scripts/check-versions.mjs` | `b9939df0b82d` | 新增 |
| ?? | `scripts/check-versions.test.mjs` | `d7554075ae35` | 新增 |
| ?? | `scripts/extract-changelog.mjs` | `5ebefb631072` | 未變 |
| ?? | `scripts/extract-changelog.test.mjs` | `29658eb83a84` | 未變 |

- 主導方陳述：r1 以來未變的 11 檔未再觸碰。

### 完成宣稱與證據

- 重驗指令與結果見 resolution r1「重驗證據」（皆實跑）：前端 23／0、桌面後端 15／0、腳本測試 6／0、fmt 與 clippy 通過、正式金鑰簽署建置 exit 0、實機腳本 106／0。
- 未測項：R2 的時限未以停滯回應驗證；R3 的 `Offered` 狀態存取與 `update_install` 整體流程無測試（決策函式與序列化有測試）；有新版時的畫面流程無真實更新來源可驗；CI 工作流程（含新步驟順序、界定字串）未執行；主 workspace 測試未重跑。
- 送審前自驗：需求對照與功能驗證如上。紀錄自查方面，本輪新增與改寫的程式（`update.rs` 全檔、`core.rs` 新增段、兩個腳本、測試、`release.yml` 改動段、文件改動句）由主導方撰寫時逐行確認；**未以 `git diff` 重新逐行核對全部差異**。

### 審查重點

- 先核對 resolution 的同類掃描表（修正前命中逐筆對照處置、重跑搜尋），再看修正本身。
- R1–R5 的修正是否成立、是否引入新問題；特別是：
  - `lock_for_update` 在未初始化時建立資料目錄與 `amagi.lock` 的副作用，是否影響之後的第一台設定或邀請碼加入。
  - 查詢完成到取鎖之間、取鎖到下載之間的時序；10 分鐘的整體下載時限對慢速連線是否合理。
  - `Offered` 與 `update_check`／`update_install` 的互動（含背景檢查、手動檢查、失敗後重試、關閉提示後再按）。前端在 `changed`、`gone` 兩種回傳後的狀態。
  - `check-versions.mjs` 在 CI（windows-latest、bash）執行 `cargo metadata` 的前提；未納入 `Cargo.lock` 的取捨。
- 審查方上輪列為未做的項目（輸出注入測試、祕密搜尋等）是否仍有需要提出者。
- 其餘同 r1：重要缺陷與需求完成度；原案與替代案對等；不以發現數為目標。

### 報告與接手

- review 檔沿用同一份，本輪以 `## r2` 追加：`.amagi/reports/2026-12-14-d22-updater-review.md`（絕對路徑 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-14-d22-updater-review.md`）。
- 請依 collab-protocol 核對 brief 前綴（上輪基準 N=114，SHA-256 `df3f59a6…8600c3`），並自本輪起記下 resolution 的基準。
- 主導方於 resolution 追加 `## r2`。
