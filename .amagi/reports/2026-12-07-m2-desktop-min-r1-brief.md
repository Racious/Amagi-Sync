---
type: review-brief
project: amagi-sync
topic: m2-desktop-min
round: r1
date: 2026-12-07
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：M2 B 段最小桌面視窗 r1

## 目的與驗收

- 目的：使用者的主要用途是「公司 Push、回家 Pull 接續工作」，並裁示「先不用太複雜，最基本需求先能達到就好」。本段提供一個最小的桌面視窗：專案清單、各專案狀態、重新整理、Push、Pull、以路徑加入既有專案；本機指紋與保管庫只讀顯示。其餘操作（init、配對、restore、輪替、批次）仍用 CLI。
- 驗收依據：`PROJECT_PLAN.md` §技術選擇與模組（Tauri commands 型別化、最小權限、無任意 shell／遠端網頁；UI 與 CLI 共用同一核心與互斥鎖）；`docs/UI_DESIGN.md` §1、§3（顏色只屬於狀態、不製造成功假象、不替使用者做危險決定）；`AGENTS.md`。

## Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`956a6b51bffafeb03fcc219687f147d35944c0bf`（＝`origin/main`）。Head：**未提交的工作目錄**（無 staged；含 unstaged 與未追蹤檔）。
- 範圍取得時間：2026-12-07 15:10。
- 已追蹤的修改：`.gitignore`、`Cargo.toml`（`exclude` 加 `desktop/src-tauri`）、`ARCHITECTURE.md`、`TASKS.md`。
- 未追蹤（屬受審範圍，共 22 檔）：
  - `desktop/{package.json,package-lock.json,vite.config.ts,tsconfig.json,index.html}`
  - `desktop/src/{main.ts,App.vue,api.ts,text.ts,style.css,vite-env.d.ts}`
  - `desktop/src-tauri/{Cargo.toml,Cargo.lock,build.rs,tauri.conf.json}`、`capabilities/default.json`、`icons/{icon.ico,icon.png}`
  - `desktop/src-tauri/src/{main,lib,core}.rs`、`desktop/src-tauri/tests/core.rs`
- 檢視方式：`git status --short --untracked-files=all`、`git diff 956a6b5`，未追蹤檔直接讀檔。若接手時範圍已變，請在報告註明實際所見。
- 不在範圍：`crates/`（本次未改引擎與服務層）、`poc/`、`docs/`、`pairing/`（本機排除）、`.amagi/`、`desktop/node_modules`、`desktop/dist`、各 `target/`。

## 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入；不得以示意成功替代實測；不改 git config；審查方只審不改。
- 已裁決（使用者）：範圍收斂為最小視窗；同意安裝 Tauri CLI 與前端 npm 依賴（`DECISIONS.md` D17「套件」）。
- 可討論的設計選擇（主導方自行決定，未經使用者逐項裁決）：
  - `desktop/src-tauri` 不納入主 workspace（Tauri 編譯需先有前端產物；代價是另一份 `Cargo.lock` 與 target，且不繼承 `[workspace.lints]`，改在該套件重複宣告）。
  - Tauri CLI 用 npm 開發依賴，不裝 cargo 版。
  - 不引入 Pinia、vue-i18n、任何 Tauri plugin（偏離 PROJECT_PLAN 的 Pinia）。
  - 結果文字在前端依型別化欄位產生（`desktop/src/text.ts`），與 CLI `crates/cli/src/app.rs` 的文字各自維護。
  - 視窗端在 `core::project_add` 檢查「資料夾內須有 `.git`」；服務層與 CLI 不檢查（既有行為，未改）。
  - 同一時間只執行一個操作（前端 `busy` 旗標）；狀態逐專案依序查詢。

## 完成宣稱與證據

- 計畫與軌跡：`.amagi/workflow-state.md`「B 段最小桌面視窗：企劃與步驟」及「步驟結果（續七）」；`TASKS.md`「M2 B 段：最小桌面視窗」。
- 實作位置：指令邏輯 `desktop/src-tauri/src/core.rs`；Tauri 註冊 `src/lib.rs`；權限 `capabilities/default.json`、`tauri.conf.json`（CSP）；畫面 `desktop/src/App.vue`；型別 `api.ts`；文字 `text.ts`。
- 主導方實跑的證據：
  - `cd desktop && npm run build`（`vue-tsc --noEmit`＋`vite build`）exit 0。
  - `cd desktop/src-tauri && cargo test`：6 通過、0 失敗；`cargo clippy --all-targets -- -D warnings` 通過；`cargo fmt` 已套用。
  - `npx tauri build --no-bundle` 成功產出 release 執行檔。
  - 實機：以 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port` 啟動 release 視窗，Node 腳本經 CDP 實際點擊，合成專案＋本機 bare 保管庫，29 項檢查全過（項目見 `TASKS.md` 該節）。腳本在主導方暫存目錄，未納入 repo。
  - 主 workspace：`cargo fmt --all -- --check` exit 0；clippy `-D warnings` exit 0；`cargo test --workspace` 共跑 4 次：2 次 203 通過、0 失敗；2 次各失敗 1 項（見下方已知問題）。
- 未測／未涵蓋（詳見 `TASKS.md` 該節「未涵蓋」）：真實 GitHub 經視窗操作；離線「未確認」、分歧、待輪替、tag 衝突的畫面只有型別對應、未實機觸發；第二台裝置；前端無自動化測試；未打包安裝程式。
- 已知問題：主 workspace 全套測試偶發失敗（本次未改引擎）；本輪留下一則訊息 `PublishUnknown`「讀回確認失敗：ls-tree 失敗」，根因未明。

## 審查重點

- 重要缺陷與需求完成度；同時檢查「宣稱完成卻缺證據」與「diff 中計畫未涵蓋的變更」。未證實不等於未實作。
- 請特別看：
  1. **不製造成功假象**：`App.vue`／`text.ts` 是否有任何路徑會把被拒、失敗或未知結果顯示成成功；取得狀態失敗時是否殘留舊狀態；`toCmdError` 對非預期錯誤形狀的處理。
  2. **dirty 確認**：`allow_dirty = true` 是否只可能在使用者按下確認後送出；確認列出現後若狀態已變（例如期間另有 commit）是否仍安全。
  3. **Tauri 安全面**：capabilities、CSP、`withGlobalTauri`、指令參數（前端可傳任意字串路徑給 `push`／`pull`／`project_status`／`project_add`）是否有超出預期的能力；`repo_path` 的檢查是否足夠（服務層另有 `normalize` 與「須為已登記專案」）。
  4. **與 CLI 共用鎖**：`blocking`／`service()` 每次指令新建 `Service` 是否正確；阻塞執行緒 panic 時的回報；視窗關閉時若 Push 進行中會如何（未處理，請評估風險）。
  5. **前後端型別一致**：`api.ts` 的手寫型別與 `crates/app-service/src/dto.rs` 是否逐欄一致（含 `serde` 的 tag／rename）；`text.ts` 的 switch 是否涵蓋所有變體。
  6. **workspace 排除**的取捨是否合理，有無更好的做法。
- 原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節省略，不以發現數為目標。

## 報告與接手

- 報告（`type: review`）：`.amagi/reports/2026-12-07-m2-desktop-min-r1-review.md`
  - 本機絕對路徑：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-07-m2-desktop-min-r1-review.md`
- 回報內容：核心結論、必要修正（位置／影響／證據／方向）、值得比較的方案、驗證限制（有才列）。
- 接手：主導方讀報告後逐項評估，裁決與修正證據寫入 `.amagi/reports/2026-12-07-m2-desktop-min-r1-resolution.md`。
