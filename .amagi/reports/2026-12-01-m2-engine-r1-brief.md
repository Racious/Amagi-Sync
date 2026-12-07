---
type: review-brief
project: amagi-sync
topic: m2-engine
round: r1
date: 2026-12-01
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：M2 A 段引擎補強（步驟 1–5）r1

## 目的與驗收

- 目的：桌面 UI 之前的引擎補強。使用者的主要用途是「公司 Push、回家 Pull 接續工作」；本段須在不破壞既有同步正確性與加密保證的前提下，補上共用服務層、多分支／tag、批次與離線、裝置生命週期、保管庫 Private 驗證。
- 驗收依據：`ACCEPTANCE.md` G07、T07、T08、S01、S03、S04、S09；`PROJECT_PLAN.md` §4–§6；`DECISIONS.md` D17–D20。

## Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`365e83bec6311eb24ef111cb4cff32cdfd16623d`（＝`origin/main`）。Head：**未提交的工作目錄**（無 staged；含 unstaged 與未追蹤檔）。
- 範圍取得時間：2026-12-01 15:18。`git diff --shortstat`：23 檔、+5593／−732（不含未追蹤）。
- 未追蹤（屬受審範圍）：`crates/app-service/`（整個 crate）、`crates/crypto/src/trust.rs`、`crates/sync-core/tests/{cache,lifecycle,multi}.rs`。
- 檢視方式：`git status --short`、`git diff 365e83b`，未追蹤檔直接讀檔。若接手時範圍已變，請在報告註明實際所見。
- 不在範圍：`poc/`、`docs/`、`.amagi/`（軌跡與報告）。

## 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入；storage 只可含密文；不得以示意成功替代實測；不改 git config。
- 已裁決（使用者核可）：D17（M2 順序與 Private 驗證做法）、D18（多分支與 tag）、D19（批次與離線快取）；2026-12-01 裁示「先求最基本可用」，故步驟 5 只做 Private 驗證，容量估算與 storage 完整性檢查延後。
- 可討論：D20（裝置生命週期，主導方擬定並已實作，**使用者尚未確認**）的全部設計；待決 #7（已發布 ref 能否自 allowlist 移除）、#8（Pull 中途失敗的回報）。
- 開發方式：步驟 2–5 由子代理實作、主導方獨立重跑驗證。主導方對程式碼只做過重點閱讀，非逐行審閱。

## 完成宣稱與證據

- 計畫與逐步結果：`.amagi/workflow-state.md`「工作線：M2 桌面 UI」一節（各步「實作計畫」「步驟結果」）。狀態表：`TASKS.md`；架構：`ARCHITECTURE.md`。
- 實作位置：
  - 步驟 1 共用服務層：`crates/app-service/src/{lib,dto}.rs`；`crates/cli/src/app.rs` 改為薄殼。
  - 步驟 2 多分支／tag（D18）：`crates/sync-core/src/{lib,repo}.rs`、`crates/crypto/src/manifest.rs`、`crates/journal/src/lib.rs`（schema v2）；測試 `crates/sync-core/tests/multi.rs`。
  - 步驟 3 批次／離線（D19）：journal v3 `published_cache`、`storage-git` `Unreachable`、`Service::{status_view,batch_plan,batch_run}`；測試 `sync-core/tests/cache.rs`、`app-service/tests/service.rs`。
  - 步驟 4 裝置生命週期（D20）：`crates/crypto/src/trust.rs`、`crates/keystore/src/lib.rs`（`plan_trust_import`／`apply_trust`）、journal v4（錨點、已接受例外）、`sync-core`（`verify_from_anchor`、`walk_chain`、`inspect_revoked`、`accept_revoked`、`revoked_walk`）、`Service::{rotate,trust_export,trust_import,…}`；測試 `sync-core/tests/lifecycle.rs`、`app-service/tests/lifecycle.rs`。
  - 步驟 5 Private 驗證（S09）：`crates/app-service/src/visibility.rs`、`storage-git` `check_remote_access`；測試 `app-service/tests/visibility.rs`。新依賴 `ureq 2`（rustls）。
- 實跑證據（主導方 2026-12-01 親自執行）：
  - `cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0。
  - `cargo test --workspace`：195 通過、0 失敗（base 為 116）。
  - 步驟 4 突變檢查 10 項（主導方執行）全部被測試抓到。
  - 真實 GitHub Private repo 實測（合成專案、單機兩組資料目錄模擬兩裝置）：Push／restore／Pull 來回三代，兩端 HEAD 相同；另行 clone 保管庫確認只有 `.age` 檔、全歷史搜尋明文標記 0 筆。
- 作者陳述、主導方未重跑：步驟 2、3、5 的突變檢查（子代理回報皆被抓到）。
- 未測／未做：真正的第二台電腦；release build；proxy 環境；大型 repo；匯入信任清單的寫入中途失敗；容量估算；storage 完整性檢查。

## 審查重點

1. 同步正確性與資料安全：多分支逐 ref Push／Pull、checkpoint 與增量鏈、tag 規則，有無會遺失 commit、誤動工作區或寫錯 ref 的路徑。
2. 信任與加密：信任清單檔（簽章範圍、指紋規則、整份取代）、錨點驗證、已撤銷簽署者的接受範圍、收件者集合與輪替。
3. 主導方已知疑慮，請獨立判斷嚴重度：
   - 已信任簽署者的**舊**信任清單檔重放，會把本機之後加入的裝置移出可信清單（整份取代、不比較建立時間）。
   - `trust_import` 三項寫入（錨點、保管庫 URL、可信清單）非原子。
   - `verify_from_anchor` 以錯誤訊息前綴字串辨識錨點不符。
   - `Service::with_engine` 為公開 API，可繞過 Private 檢查；檢查與發布間有時間差。
   - **間歇測試失敗、根因未明**：全套並行執行時偶發 1 項失敗、重跑通過（見過的：`t07_batch_pull_*` 前置 `restore` 失敗；`s09_public_blocks_*` 前置 Push 回「發布結果未知：待發布 commit 與準備時不符或已不在鏡像中」）。請判斷是測試並行造成，或產品在鏡像／暫存檔存取上有真實競態。
4. 需求完成度稽核：宣稱完成卻缺證據者；diff 中無計畫涵蓋的變更；`TASKS.md` 的 PASS／部分 標示是否與測試相符。未證實不等於未實作。
5. journal schema v1→v4 升級是否保留資料、失敗時是否安全。

原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節省略，不以發現數為目標。

## 報告與接手

- 審查報告（type: review）：`.amagi/reports/2026-12-01-m2-engine-r1-review.md`（絕對路徑 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-01-m2-engine-r1-review.md`）。
- 主導方評估（type: review-resolution）：`.amagi/reports/2026-12-01-m2-engine-r1-resolution.md`。
- 本專案慣例：審查三檔放 repo `.amagi/reports/`（vault 內無本專案 reports 目錄）。
- 審查方只審不改受審成果、不 commit、不 push；可執行唯讀指令與 `cargo test`（請勿對真實遠端寫入）。
