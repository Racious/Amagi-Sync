---
type: review-brief
project: amagi-sync
topic: m1-final
round: r2
date: 2026-11-27
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 總審複審交辦單（r2）

請獨立審查以下變更，適用 Codex／Claude；**只審不改受審成果**，允許寫入指定報告檔。

## 目的與驗收

- 複審 r1 的修正，並審查補案例時發現的產品缺陷 F1 的修正。只審本輪差異，不重審 r1 已同意的項目（T06／T08 判定、11 項原測試的其他部分）。
- 判準：
  1. r1 的 R1、R2 是否已依報告方向關閉。
  2. F1 修正（`is_partial_clone`）是否正確、完整，會不會誤判一般 repo 為 partial clone（誤擋正常同步）。
  3. 新增測試是否真的證明其宣稱。
  4. `TASKS.md` M1 對照表修訂後是否如實。

## 前輪文件

- r1 交辦單：`.amagi/reports/2026-11-27-m1-final-r1-brief.md`
- r1 報告：`.amagi/reports/2026-11-27-m1-final-r1-review.md`
- r1 評估與修正（**本輪主要依據**）：`.amagi/reports/2026-11-27-m1-final-r1-resolution.md`

## Repo／版本／比較範圍

- 位置：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`，HEAD `a66c405`（未變）。
- 受審內容仍未提交：`a66c405` 至目前工作目錄。r1 受審版本的雜湊見 r1 交辦單；本輪差異 ＝ 目前版本相對 r1 受審版本。審查方若保留 r1 隔離副本（`D:\projects\agent\Amagi Sync\.review-m1-final-r1`），可直接以其中的 `coverage.original.rs` 比對。
- 受審檔案（取得時間 2026-11-27 11:58；SHA-256 前 12 碼）。接手時若不同請先回報：

| 檔案 | 本輪變更 | 大小 | SHA-256 |
|---|---|---|---|
| `crates/sync-core/src/repo.rs` | **產品變更**：新增 `is_partial_clone`（約 218 行起），`preflight` 改呼叫之 | 13519 | `43281c3914cd` |
| `crates/sync-core/tests/coverage.rs` | G11 兩階段比對（85 行起）；T03 改名（639 行）；新增 `g05_staged_*`（814）、`g09_partial_*`（852）、`g10_rebase_*`（926） | 34812 | `5b777dcd6ebf` |
| `crates/sync-core/tests/common/mod.rs` | 無（與 r1 相同） | 13399 | `66d9b6d264e8` |
| `TASKS.md` | M1 對照表 G05、G09／G10、G11、T03、T05 列與總數 | 27466 | `f494ed59aa31` |

- `repo.rs` 變更可用 `git diff a66c405 -- crates/sync-core/src/repo.rs` 檢視（該檔 r1 時與 HEAD 無差異）。
- `.amagi/` 軌跡與審查檔不在受審範圍。

## 必要背景

- 硬性限制同 r1（合成資料、不連 GitHub、不用破壞性 Git 指令、argv、不得假造結果）。
- 已裁決：D03、D11–D16。
- F1 的發現經過與根因：見 resolution「F1」段。要點：Git 2.45.1 的 `--filter` clone 只寫 `remote.origin.promisor = true`／`partialclonefilter`，不寫 `extensions.partialClone`；原程式只查後者，真實 partial clone 的 Push 回 `Ok`。
- 可討論的設計選擇：
  - `is_partial_clone` 三層：`extensions.partialClone` 存在 → 任一 `remote.*.promisor` 以 `--type=bool` 解析為 true → `objects/pack/` 下任一 `.promisor` 檔。只要有 promisor 設定（即使目前沒有缺物件）就拒絕。
  - G09 fixture 以 `--no-checkout` clone：git-adapter 強制 `GIT_NO_LAZY_FETCH`，checkout 無法延遲抓 blob。
  - r1 R1 附帶建議（以 Git adapter 事件紀錄檢查無 ref 變化的 push）暫不採納，理由見 resolution。
  - T03 降為「部分」、不引入網路故障注入。

## 完成宣稱與證據

- 主導方實跑（2026-11-27，Windows 11、rustc／cargo 1.95.0、Git 2.45.1.windows.1）：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **115 通過、0 失敗**。
- 主導方陳述、未留輸出檔：突變 6 項皆被抓到（表見 resolution「驗證」）。其中「拿掉 `remote.*.promisor` 判定」首次未被抓到（真實 partial clone 也有 `.promisor` pack），補「只設設定、無 pack」案例後抓到。F1 修正前的原產品碼跑新版 G09 失敗（push 回 `Ok`）。
- 另有一次手動探測（暫存目錄、已刪除）：partial clone 的 `.git/config` 無 `extensions` 段、`git config --get extensions.partialClone` exit 1、`objects/pack/` 有 `.promisor` 檔。
- 驗收統計更新為 PASS 18、部分 9、NOT RUN：S09、T07、U01–U06。
- **未測**：cherry-pick／revert／bisect 進行中（只有程式路徑）；傳輸途中斷線；`.promisor` 判定在 worktree（`git worktree add`）或 `objects/info/alternates` 情境下的行為。

## 審查重點

1. **F1 正確性與誤判風險**：
   - `--get-regexp ^remote\..*\.promisor$` 搭配 `--type=bool` 的輸出解析（`ends_with(" true")`）是否可靠：大小寫、值為 `yes`／`1`、remote 名稱含空白或點、多個 remote、設定在 global／system 層（Inherit 模式下會讀到使用者全域設定）。
   - `rev-parse --git-path objects/pack` 在 linked worktree、`GIT_OBJECT_DIRECTORY`（git-adapter 已清除 `GIT_*`）、alternates 下是否指向正確位置；是否可能因使用者的其他 repo 或全域設定誤判一般 repo 為 partial（誤擋）。
   - `extensions.partialClone` 原判定保留，順序與短路是否有問題。
2. **R1 關閉**：G11 兩階段比對是否涵蓋首次發布與 Status；以 r1 的突變（首次發布時 push origin）是否能被抓到。
3. **R2 關閉**：
   - G05 staged：是否真的驗證「只發布已提交內容」（以 manifest `target_refs` 核對）與 index 保留。
   - G09：三種情形是否各自獨立證明一層判定。
   - G10：`rebase --merge`／`--apply` 是否真的進入對應狀態（fixture 斷言 `.git/rebase-*` 存在），Push／Pull 前後狀態是否保留。
   - T03、T05：改名與對照表措辭是否如實。
4. **完成度稽核**：對照表修訂後的 PASS／部分是否與測試相符；有無新的過度宣稱。

同時檢查宣稱完成卻缺證據、diff 無計畫涵蓋的變更；未證實不等於未實作。原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本及風險。純偏好與低收益細節省略，不以發現數為目標。

## 報告

- 路徑（本機絕對）：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-27-m1-final-r2-review.md`
- frontmatter：`type: review`
- Vault 相對路徑：無（本專案審查檔放在 repo `.amagi/reports/`）。

回報內容：核心結論、必要修正（位置／影響／證據／方向）、值得比較的方案及驗證限制（有才列）；請註明實際執行的指令與僅靜態閱讀的部分。

## 接手

主導方讀報告後逐項評估，裁決與修正證據寫入 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-27-m1-final-r2-resolution.md`，附下一步。
