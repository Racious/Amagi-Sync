---
type: review-resolution
project: amagi-sync
topic: m1-base
round: r1
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 基礎層 r1 評估與裁決

## 核對

- 報告：`.amagi/reports/2026-11-26-m1-base-r1-review.md`。所審為 HEAD `a0b534a` 至工作目錄，25 檔雜湊與交辦單相符。
- 主導方核對（2026-11-26）：
  - `storage-git/src/lib.rs`、`journal/src/lib.rs`、`git-adapter/src/redact.rs` 雜湊與交辦單一致，審查期間未被改動。
  - R1：`StorageProvider::publish`（`crates/storage-git/src/lib.rs:78–82`）只有 `base` 與檔案兩個參數，commit 在函式內組出並立即 push，確認無法在 push 前取得 planned commit。
  - R2：讀過審查方 `D:\projects\agent\Amagi Sync\.review-m1-base-r1\probes.txt`，輸出為 `QUERY_TOKEN persisted=true argv_leaks=true stderr_leaks=true`；`redact.rs` 只處理 userinfo 與授權標頭，程式碼上確認不處理 query。
  - crypto 的 `is_branch_ref`（`crates/crypto/src/manifest.rs:89`）未排除 `HEAD` 與 `refs/` 開頭的短名；`DECISIONS.md:105` D14 標題仍寫「未實作」。
- 主導方未重跑審查方的副本測試。

## 逐項評估

### 必要修正

| # | 項目 | 評估 | 嚴重度 | 理由與修法 |
|---|---|---|---|---|
| R1 | 發布 API 在 push 前不提供 planned commit，無法與 journal 的「發布前持久化」接合 | **採納** | 高 | 不修則步驟 5 無法正確實作 T03／T04：push 後才記錄會留下「遠端已寫、本機無紀錄」的崩潰窗口。採 Codex 建議的兩階段：`prepare(base, files) -> PreparedPublish`（組 commit、驗 tree，不碰遠端）與 `publish_prepared(&PreparedPublish)`（只 push）。不採回呼方案：回呼會讓 storage 依賴上層的失敗語意，較難測。補「journal 記 publishing → push → 模擬回應遺失 → 以 planned commit 查證、不重複發布」整合測試。 |
| R2 | URL query 的 token 會明文寫入資料庫，且遮罩不處理 | **採納** | 高 | 違反「SQLite／log 不存 token」硬性限制。兩層修法：①輸入驗證——storage URL 一律拒絕 query 與 fragment（認證交 GCM／SSH，正常 GitHub URL 不需要 query），在 `journal::add_storage` 與 `GitStorage::open` 兩處都擋，錯誤訊息不含原值；②遮罩——`redact_arg`／`redact_text` 把 URL 的整段 query 與 fragment 換成 `***`。補事件、`GitError`、`finish_op` detail 的測試。 |

### 表內觀察：本輪一併修正（標準修法、無實質取捨）

| # | 項目 | 評估 | 嚴重度 | 修法 |
|---|---|---|---|---|
| O1 | `versions_of` 用 `--first-parent`，storage 若出現 merge 會漏版本 | 採納 | 中 | 我方發布永遠是單一 parent。`fetch_head` 改為拒絕任何 merge commit（新 head 相對舊 head 的範圍內；首次則全歷史），storage 歷史保持線性。不做完整 DAG 重建。 |
| O2 | `read` 無讀取端大小上限，惡意遠端可塞超大 blob | 採納 | 中 | `read` 先以 `cat-file -s` 取大小，超過單檔上限即拒絕，不讀入記憶體。 |
| O3 | crypto 的 `is_branch_ref` 與 git-adapter 規則不一致（未排除 `HEAD`、`refs/` 開頭） | 採納 | 低 | 補上兩條排除，並在兩邊各加對照測試。 |
| O4 | `redact_text` 單一超長行無硬上限 | 採納 | 低 | 每行另設字元上限。 |
| O5 | `DECISIONS.md` D14 標題仍寫「未實作」 | 採納 | 低 | 改為「已實作（git-adapter）」。 |

### 表內觀察：列為步驟 5／6 的驗收條件（本輪不改）

| # | 項目 | 評估 | 歸屬 |
|---|---|---|---|
| A1 | 專案 repo 在 Inherit 模式下仍會執行 hooks、fsmonitor | 採納 | 步驟 5：唯讀與驗證類命令停用 hooks／fsmonitor；`merge --ff-only` 是否執行使用者 hook 需另定，屆時呈老爺 |
| A2 | `GitExe::discover` 信任 PATH 中第一個 git.exe | 採納 | 步驟 7：首次設定時顯示路徑與版本給使用者確認後保存，之後只用 `GitExe::at` |
| A3 | log 事件的 cwd、argv、stderr 可能含專案路徑或名稱 | 採納 | 步驟 5：寫入 log 前改用 opaque ID 與命令類別 |
| A4 | `decrypt_stream` 失敗前可能已輸出部分明文 | 採納（設計如此，文件已註明） | 步驟 5：只寫入隔離暫存，驗證全部通過後才交給 Git |
| A5 | manifest 結構驗證不證明 prerequisites 可達、bundle 實際 refs、recipients 與授權集合相符 | 採納 | 步驟 5：同步核心以 Git 與信任政策逐項驗證 |
| A6 | `VerifiedManifest` 欄位公開，可自行構造 | 採納 | 步驟 5：評估改為私有欄位＋唯讀存取；不影響現階段正確性 |
| A7 | `record_trust` 允許跳代、`set_storage_head` 不驗 ancestry | 採納（設計如此） | 步驟 5：呼叫前須以 `check_successor` 走完整鏈、持有 `SyncLock` |
| A8 | `fetch_head` 崩潰後一次性 ref 可能殘留 | 採納 | 步驟 5：啟動清理 |
| A9 | `signing.to_bytes()` 產生未清零暫存副本 | 採納為已知限制 | 步驟 6：金鑰保存時減少副本，不宣稱可完全清零 |
| A10 | storage 測試用明文 bytes 發布，不能當 S05 證據 | 採納 | 步驟 8：S05 以真實密文流程驗收 |
| A11 | 互斥鎖未測跨行程與崩潰釋放 | 採納 | 步驟 8 |

- 異議：無。
- 需老爺裁決：R1、R2 為高風險，依工作流先呈老爺裁決後才動手。

## 裁決

- 老爺 2026-11-26：「依建議修正」——R1、R2、O1–O5 依上表修法處理；A1–A11 列為後續步驟驗收條件。

## 修正與證據（2026-11-26）

| # | 修改 | 測試 |
|---|---|---|
| R1 | `storage-git`：`StorageProvider::publish` 拆為 `prepare(base, files) -> PreparedPublish`（只在本機組 commit，不碰遠端）與 `publish_prepared(&PreparedPublish)`（只 push）。`PreparedPublish` 欄位私有，只能由 `prepare` 產生；推送前再確認 commit 仍在本鏡像、parent 等於準備時的 base，否則 `StalePrepared`。 | `prepare_has_no_remote_side_effect_and_prepared_is_bound_to_its_mirror`（準備後遠端不動、他鏡像不得代推、重推同一份不產生第二個發布）；`journal_recovery_with_planned_commit`（真實 storage＋journal：先記 publishing 再推、回應「遺失」與推送前崩潰兩情境，重開後以 planned commit 查證，分別定案 succeeded／failed，遠端只有一個發布） |
| R2 | `git-adapter`：新增 `validate_remote_url`（拒絕空值、`-` 開頭、空白／控制字元、`?`、`#`、http(s) 的任何 userinfo、ssh 的密碼；ssh 僅使用者名稱允許）；錯誤訊息不含原值。`redact_arg`／`redact_text` 另遮 URL 的 query 與 fragment。`journal::add_storage` 與 `GitStorage::open` 都改用此驗證。 | 單元：`masks_query_and_fragment`、`remote_url_validation`；整合：`query_token_is_redacted_in_error_and_event`（GitError 與 log 事件）、`storage_registration_rejects_credentials_in_url`（含 query／fragment，錯誤訊息不含原值、不留資料列）、`op_detail_query_token_is_redacted`、`url_with_secret_parts_is_refused_at_open`（被拒時不建立鏡像） |
| O1 | `fetch_head` 在 ancestry 驗證後檢查新範圍（首次為全歷史）不得有 merge commit，否則 `NonLinearHistory`，追蹤 ref 不動。 | `merge_commits_in_storage_history_are_refused` |
| O2 | `read` 先以 `cat-file -s` 取大小，超過單檔上限回 `TooLarge`，不讀入記憶體。 | `read_refuses_oversized_blob` |
| O3 | crypto `is_branch_ref` 補排除短名 `HEAD` 與 `refs/` 開頭。 | `structural_validation_table` 新增兩個反例 |
| O4 | `redact_text` 每行上限 500 字元。 | `caps_single_long_line` |
| O5 | `DECISIONS.md` D14 標題改為「已實作（`git-adapter` 的 `GitExe`）」。 | — |

- 驗證（主導方實跑）：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **63 通過、0 失敗**（修正前 53）。
- 突變檢查（腳本暫改、跑測試、必定還原，還原後確認無殘留並重跑全綠）：
  - 拿掉 query 遮罩、拿掉註冊時 URL 驗證、拿掉 merge 拒絕、拿掉讀取大小上限、拿掉 crypto 的 `HEAD` 排除 → 對應測試皆失敗。
  - `publish_prepared` 的兩道防呆（commit 在本鏡像、parent 等於 base）**單獨拿掉任一道**，測試仍通過：兩道互相涵蓋，且 `PreparedPublish` 無法從外部構造，parent 不符的情況目前無法以公開 API 製造。**兩道同時拿掉**時測試失敗。保留兩道作防呆。
- 修正過程中的錯誤：
  - 第一版 `validate_remote_url` 把 `ssh://git@github.com/…` 也判為帶帳密，測試抓到後改為 ssh 只允許使用者名稱。
  - 天城用 shell heredoc 產生程式時，跳脫字元被吃掉兩處（`'\n'`、`'\''`），編譯即失敗，已手動修正；之後改為先寫成 Python 檔再執行。
- 受審範圍外的變更：無。`poc/` 未動。

## 下一步

- 建議送 r2 複審，只看本輪修正（R1、R2 為高風險，且 R1 改動了公開介面）。
- 複審通過後出 commit 預覽，再進入 M1 步驟 5 同步核心；A1–A11 列為步驟 5／6 的驗收條件。
