---
type: review-brief
project: amagi-sync
topic: path-normalize
date: 2026-12-15
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：路徑正規化修正與改發 0.2.1

## 目前狀態

- 最新輪次：r1
- 狀態：已送審，等待審查報告
- 當前持有人：Codex（審查方）
- 裁定結果：—
- 受審指紋：見 r1「Repo／版本／比較範圍」的檔案指紋表

<!-- ROUNDS -->

## r1

### 目的與驗收

- 背景：2026-12-14 推送 `v0.2.0` 後，CI（`.github/workflows/release.yml`，run 49242882701）在「引擎與命令列測試」失敗，6 個整合測試目標報「此路徑尚未登記為專案」，未建立 Release。
- 天城診斷（本機已重現）：GitHub Windows 機器的暫存目錄是 8.3 短檔名（`C:\Users\RUNNER~1\...`）。原 `normalize` 只在路徑**存在**時取 canonical；`restore` 對尚不存在的目標以短檔名登記，資料夾建好後的查詢則 canonical 成長檔名，journal 以字串精確比對而對不上。本機把 TMP/TEMP 設成短檔名，`invite::d21_invite_then_join_end_to_end_both_directions` 在同一行（invite.rs:328:36）以同一訊息失敗。
- 使用者 2026-12-15 裁示：照天城建議修程式（不只改 CI 暫存路徑），改發 0.2.1（不重寫已推送的 `v0.2.0` 標籤），並送 Codex 審查。
- 驗收：
  1. 同一個資料夾在建立前後、以短檔名或不同大小寫寫成，`normalize` 結果一致；登記後以任一寫法都查得到專案。
  2. 既有行為不退步：已存在路徑的結果與原本相同（canonical、去 `\\?\` 前綴）；相對路徑仍以目前目錄為基準。
  3. 版號 13 處與兩份 Cargo.lock 本地套件一致為 0.2.1；`scripts/check-versions.mjs v0.2.1` 通過；`scripts/extract-changelog.mjs 0.2.1` 能取出完整發布說明。
  4. 文件如實：CHANGELOG 說明 0.2.0 未發布、0.2.1 含原 0.2.0 全部內容；不宣稱不存在的功能。

### Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`fdb0d28e0ad5b48b7fdea7532b2cb509523cfc58`（＝`origin/main`＝遠端 `v0.2.0`）。
- Head：**未提交的工作目錄**（無 staged、無未追蹤；12 檔 unstaged）。比較語意：`git diff fdb0d28`。
- 範圍取得時間：2026-12-15 09:06。接手時若指紋不同，請在報告註明實際所見。
- `.amagi/workflow-state.md` 是工作軌跡，不是交付物，送審後天城仍會追加，**不列入指紋核對**；本交辦單（`.amagi/reports/2026-12-15-path-normalize-brief.md`）為新檔，亦不算交付差異。

| 檔案 | `git hash-object` 前 12 碼 |
|---|---|
| `CHANGELOG.md` | 483d928d52a4 |
| `Cargo.lock` | 4c7bc42e9ee4 |
| `Cargo.toml` | c6c4f63a795d |
| `DECISIONS.md` | 904652a9a81c |
| `crates/app-service/src/lib.rs` | 2a6ea8f1e297 |
| `crates/app-service/tests/service.rs` | 428ab692525d |
| `desktop/package-lock.json` | 21a0c5100958 |
| `desktop/package.json` | 6ef62926a38d |
| `desktop/src-tauri/Cargo.lock` | d26704cbc95d |
| `desktop/src-tauri/Cargo.toml` | ae7674acb979 |
| `desktop/src-tauri/tauri.conf.json` | e7c8a90eabe0 |

### 必要背景

- **硬性限制**：這台是公司電腦，只用合成資料；不推送、不改 git 設定、不動索引；不讀更新簽章私鑰（`~/.tauri/amagi-sync-updater.key`）。
- **已裁決事項**：修程式而非只改 CI 暫存路徑；改發 0.2.1、保留遠端 `v0.2.0`（無 Release）；CHANGELOG 把原 `[0.2.0]` 節改為 `[0.2.1]`（0.2.0 從未發布，讓 0.2.1 的 Release 說明完整、從 0.1.0 直接升級者也看得到升級須知）。
- **可討論的設計**：`normalize` 的具體做法（見下）；測試以「大小寫不同」代替 8.3 短檔名（後者取決於磁碟是否產生短名）。
- **已知且接受的限制**（已寫入 CHANGELOG 已知限制）：0.1.0 期間以其他寫法登記的舊紀錄，升級後仍查不到；程式沒有「移除專案」功能，目前無程式內修復。

### 完成宣稱與證據

- 計畫與逐步結果：`.amagi/workflow-state.md` 工作線「自動更新與 CI 發布」末段「修正 CI 失敗：路徑正規化」步驟 1–5。
- **步驟 1 同類掃描**：產品程式中以路徑登記／查詢專案的入口全部經 `normalize`（`crates/app-service/src/lib.rs` 的 project_add、allowlist_edit、engine_run_in、restore、batch_targets、trust_origin、history；`crates/app-service/src/available.rs:76` project_attach）；journal 以字串精確比對（`crates/journal/src/lib.rs:844`）；桌面 `desktop/src-tauri/src/core.rs:139` 只檢查絕對路徑後交服務層；`crates/sync-core/src/repo.rs:369` 自行雙邊 canonicalize 比對，不受影響。結論：單一修正點。
- **步驟 2 修正**：`crates/app-service/src/lib.rs:459` 起 `normalize`——改用 `std::path::absolute`（Windows 上以 GetFullPathNameW 解掉 `.`／`..`，不碰檔案系統；MSRV 1.89 可用），由下往上找最深一層存在的上層取 `canonicalize`，再依序接回其餘元件；連根都不存在時維持絕對化結果；最後同原本去 `\\?\` 前綴。
- **步驟 3 測試**（`crates/app-service/tests/service.rs:589` 起）：
  - `normalize_is_the_same_before_and_after_the_folder_exists`：上層大小寫不同＋中間 `..`＋目標不存在；建立前後結果一致、等於實際路徑、無 `..`、無 `\\?\`。
  - `restore_to_a_path_spelled_differently_is_found_afterwards`：以不同寫法的上層 restore 到不存在的資料夾，之後用該寫法與實際路徑呼叫 `status`、`history` 皆成功。
  - 證明測得到缺陷：`git stash` 回舊版 `normalize` 時兩項皆 FAILED；新版 2／0。
- **步驟 4 版號與文件**：13 處 0.2.0→0.2.1；兩份 Cargo.lock 以 `cargo update --workspace` 只更新本地套件（diff 共 16 行 `version`）；CHANGELOG、DECISIONS D22「已知限制」。
- **步驟 5 驗證（2026-12-14，實跑）**：
  - `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通過。
  - `cargo test --workspace --no-fail-fast`（一般 TEMP）：292／1；失敗為 `invite::d21_attach_names_one_time_refs_it_could_not_clean_up`（invite.rs:797「推送已被遠端接受，但讀回確認失敗：無法列出 storage tree」），與 `TASKS.md:389`、`:524` 記載的既有偶發問題同型；單獨重跑 3 次皆 1／0。
  - `cargo test --workspace --no-fail-fast`（TMP/TEMP 設為短檔名，模擬 CI）：293／0。
  - 原失敗測試在短檔名下：1／0。
  - 桌面 `desktop/src-tauri`：fmt、`clippy --all-targets -D warnings` 通過，`cargo test` 15／0。
  - 前端 `npm test` 23／0、`npm run build` 通過；`node --test scripts/*.test.mjs` 6／0；`check-versions.mjs v0.2.1` 13 處一致。
- **未測**：實際 CI 執行（推送 `v0.2.1` 後才會跑）；UNC 路徑（`\\server\share`）下的行為（見審查重點 3）；實機視窗腳本 `desktop/e2e/drive.mjs` 未重跑。

### 審查重點

1. **`normalize` 的正確性與邊界**：Windows 磁碟機根、`C:foo` 這類磁碟機相對路徑、結尾分隔符、`exists()` 因權限回 false 時的走向、與舊行為在「路徑已存在」時是否完全相同。
2. **同類完整性**：是否還有以路徑字串登記或比對專案、卻未經 `normalize` 的地方（含 CLI 與桌面端），或有其他「先記錄、後建立」的路徑同樣會不一致。
3. **既有缺陷是否被放大**：`canonicalize` 對 UNC 會給 `\\?\UNC\server\share`，去掉 `\\?\` 後變成 `UNC\server\share`。此行為修正前即存在；請判斷本次改動是否讓它影響更多情境（例如原本不存在、現在上層存在的 UNC 目標）。
4. **測試是否足以防退步**：以大小寫代替 8.3 是否涵蓋同一機制；是否需要真正的短檔名測試。
5. **版號與文件**：13 處＋鎖定檔是否完整一致；CHANGELOG 0.2.1 節擷取後是否自洽（無殘留「0.2.0 是第一個…」等矛盾）、已知限制描述是否屬實。
6. **完成度稽核**：上列宣稱是否有證據不足者；diff 是否有計畫未涵蓋的變更（未證實不等於未實作）。
- 原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本及風險。純偏好與低收益細節省略，不以發現數為目標。

### 報告與接手

- 報告：`.amagi/reports/2026-12-15-path-normalize-review.md`（本機絕對路徑 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-15-path-normalize-review.md`）；`type: review`；本輪以 `## r1` 撰寫，檔首「目前狀態」＋`<!-- ROUNDS -->`。
- 評估與修正：`.amagi/reports/2026-12-15-path-normalize-resolution.md`（主導方寫）。
- 本專案審查三檔放 repo `.amagi/reports/`（不放 vault）。
