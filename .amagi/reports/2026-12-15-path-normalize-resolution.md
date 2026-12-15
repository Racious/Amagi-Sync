---
type: review-resolution
project: amagi-sync
topic: path-normalize
date: 2026-12-15
lead: Claude（天城）
reviewer: Codex
---

# 路徑正規化修正與改發 0.2.1：審查評估與修正結果

## 目前狀態

- 最新輪次：r1
- 狀態：R1 已修正；B1 老爺裁決甲案並已落實；完整重驗通過（偶發 1 項同型既有問題，重跑皆過）；待 commit 預覽
- 當前持有人：Claude（主導方）
- 裁定結果：R1 採納；B1 甲案（老爺 2026-12-15「採甲案」）；兩者修正未經複審
- 受審指紋：brief r1 指紋表；`crates/app-service/src/lib.rs`、`crates/app-service/tests/service.rs`、`CHANGELOG.md` 於本輪修正後變更

<!-- ROUNDS -->

## r1

### 基準核對

- brief：自標記行起 N=78，SHA-256 `3abe684d7363b5b43d7244fe365dede3672804c4c432ab3f8bfbc68afece1895`，與 review 所記相符。
- review：自標記行起 N=41，SHA-256 `8726ef1850cfe8dd572ad249d53de4beadbf024e3870f9e504b64f3c8402d85f`（本輪讀到的版本）。

### 逐項評估

| 項目 | 審查嚴重度 | 裁定 | 天城嚴重度 | 理由 |
|---|---|---|---|---|
| R1 新建 UNC 目標在登記階段失敗 | 中 | 採納 | 中 | 成立。舊版對「尚不存在」的 UNC 目標保留原樣可登記；新版取上層 canonical（`\\?\UNC\…`）後一律去 `\\?\`，得到非絕對的 `UNC\…`，journal 拒絕。是本次改動把既有的前綴缺陷擴及新建目標。修法明確（依前綴類型還原），無實質取捨，逕修。 |
| B1 尚不存在的末段大小寫 | （待釐清） | 部分採納：文件收斂＋補測試；契約待老爺裁決 | 低 | 審查方實測屬實：建立前 `NEWREPO` 與 `NewRepo` 結果不同。但實際流程中 restore 以登記的寫法建立資料夾（sync-core/src/lib.rs:2252），建好後任何寫法都會 canonical 回登記的寫法，與審查方「以 NewRepo 建立後再查兩者相同」一致；沒有使用者流程會在建立前以兩種末段寫法分別登記與查詢。缺口在於函式註解與驗收用語寫成「任何寫法都相同」而過度宣稱。 |

### B1 呈老爺裁決的選項

- **甲（天城建議）**：明訂契約為「已存在的上層不論寫法都一致；尚不存在的末段照輸入寫法，建立時沿用」。只收斂註解與 CHANGELOG 用語，補一項「restore 後以不同大小寫的末段查詢」測試；不改行為。
- **乙**：要求任意寫法在建立前也相等，須另設比較鍵（例如不分大小寫比對）並保留實際檔名；會動 journal 比對方式，且有區分大小寫目錄碰撞風險。收益僅涵蓋不存在的流程，不建議。

### 同類掃描（R1）

| 步驟 | 內容 |
|---|---|
| 1 定義 | 把 `\\?\` 長路徑前綴一律去掉、未依前綴類型處理，使結果可能不是絕對路徑 |
| 2 範圍 | `crates/`、`desktop/src`、`desktop/src-tauri/src` 的產品程式（不含測試） |
| 3 搜尋 | `grep` `\\?\` 字面與 `strip_prefix(r"` |
| 4 結果 | 只有 `crates/app-service/src/lib.rs` 原 `normalize` 一處（已改為 `plain_path`）；登記與查詢入口皆經 `normalize`（review 已核 8 處），無其他前綴處理 |

### 修正內容

- `crates/app-service/src/lib.rs`
  - 新增 `plain_path`：`\\?\C:\…`→`C:\…`；`\\?\UNC\server\share\…`→`\\server\share\…`；其他（如 `\\?\Volume{…}`）無一般寫法，維持原樣（仍為絕對路徑）；非 `\\?\` 開頭者不變。
  - `normalize` 改呼叫 `plain_path`；文件註解依 B1 甲案收斂為「已存在的上層不論寫法都一致、末段照輸入寫法」（若老爺選乙再改）。
  - 單元測試 `plain_path_keeps_paths_absolute`：磁碟、磁碟根、UNC 子目錄、UNC 分享根、Volume、已是一般寫法的磁碟與 UNC 共 7 例，Windows 上逐例斷言 `is_absolute()`。
- 未連線實測 UNC 分享（公司電腦、無獲准的測試分享）；以字串層級單元測試涵蓋轉換。

### 重驗（2026-12-15）

- `cargo test -p amagi-app-service --lib`：13／0（含新測試）。
- `cargo test -p amagi-app-service --test service -- normalize_is restore_to_a_path`：2／0。
- `cargo fmt --all --check`：通過（先以 `cargo fmt --all` 套用新測試的換行）。
- `cargo clippy --workspace --all-targets -- -D warnings`：通過。
- 尚未重跑：完整 workspace（一般與短檔名 TEMP）、桌面後端——待 B1 裁決後一併重跑。

### 下一步

1. 老爺裁決 B1（甲／乙）。
2. 依裁決補測試與用語，重跑完整驗證（workspace 兩種 TEMP、桌面後端）。
3. 是否送 r2 複審由老爺決定；其後 Commit 預覽。

### B1 裁決與修正（追加，2026-12-15）

- 老爺裁決：**甲案**——已存在的上層不論寫法都一致；尚不存在的末段照輸入寫法、建立時沿用；不改行為。
- 修正：
  - `CHANGELOG.md`「修正」一節改寫為「已存在的上層資料夾寫法不同」才是缺陷情境；說明新資料夾照輸入寫法建立、建好後任何大小寫都查得到；補網路共用資料夾登記失敗的修正說明（以「加入或取回位於網路共用資料夾的專案」描述，符合舊版對已存在 UNC 路徑即會失敗的實際行為）。
  - `crates/app-service/tests/service.rs` `restore_to_a_path_spelled_differently_is_found_afterwards`：查詢迴圈加入末段全大寫（`SPELLED-B`），1／0。
  - `normalize` 文件註解已於 R1 修正時一併依甲案收斂。

### 完整重驗（追加，2026-12-15）

- `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通過。
- `cargo test --workspace --no-fail-fast`（一般 TEMP）：294／0。
- 同上（TMP/TEMP 為短檔名，模擬 CI）：293／1。失敗為 `sync-core` `coverage::g10_rebase_in_progress_is_refused`，位於測試夾具 `tests/common/mod.rs:91` 的 `GitExe::discover().unwrap()` 得 `UnknownVersion`（`git --version` 子行程未成功或輸出無法解析），與 `TASKS.md:524` 記載的既有偶發 git 子行程問題同族；不經本次修改的程式碼。短檔名下單獨重跑 3 次皆 1／0。
- 桌面 `desktop/src-tauri`：fmt、clippy 通過，`cargo test` 15／0。
- `check-versions.mjs v0.2.1`：13 處一致；`node --test scripts/*.test.mjs` 6／0；`extract-changelog.mjs 0.2.1`：53 行（產物已刪）。
- 第一次重驗於 workspace 階段被中斷（原因未明，中斷前已完成的 5 組皆通過），本節為完整重跑結果。

### 下一步（更新）

1. 由老爺決定 R1、B1 的修正是否送 r2 複審。
2. 由老爺決定是否先加 CI 演練模式（不建立 Release 的手動觸發）再推 tag。
3. Commit 預覽（待老爺確認）→ 推送。
