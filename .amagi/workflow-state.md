# workflow-state

## 目前狀態

- 2026-11-25 收工：UI 設計方向已核准；M0 可行性驗證 71 檢查點、失敗 0，Codex r1 的 R1 已修。專案 `3258846` 已推 `origin/main`（`https://github.com/Racious/Amagi-Sync.git`）；Vault 條目 `f976886` 已推。
- 歸檔：UI 工作線 → `.amagi/history/2026-11-25-ui-prototype-3258846.md`。
- 2026-11-26：軌跡歸檔 `4061dad` 已推；Codex r2 複審完成，R1 於 POC 範圍關閉，無新增必要修正（報告與評估在 `.amagi/reports/2026-11-25-m0-poc-r2-{review,resolution}.md`）。
- 未完成：`DECISIONS.md` 待老爺決策四項；SourceTree Custom Actions POC；M1 以後皆未開始。正式前端依企劃排在 M2。

## 工作線：M0 技術可行性驗證 POC（2026-11-25 起，進行中：R1 已修並經 r2 複審關閉；SourceTree Custom Actions POC 未做；程式已於 3258846 提交）

### 步驟清單

1. 閱讀 PROJECT_PLAN／AGENTS／ACCEPTANCE，檢查工具版本
2. 撰寫 `poc/` 隔離 POC（Rust；合成 repo + 本機 bare storage）
3. 執行並修正
4. 撰寫 `ARCHITECTURE.md`、`DECISIONS.md`、`TASKS.md`（含 G01／G02／G04／S01／S02／T01／T02 證據）
5. 回報

### 步驟結果

- 步驟 1：Git 2.45.1.windows.1、rustc／cargo 1.95.0；本機無 age CLI，改用 `age` crate 0.12.1；cargo-audit 未安裝。
- 步驟 2：新增 `poc/Cargo.toml`、`poc/.gitignore`、`poc/src/{main,gitx,crypto,sync}.rs`（約 2,660 行）。Git 一律以 argv 呼叫；storage 本機端為 bare 鏡像 + plumbing。
- 步驟 3：`cargo run --manifest-path poc/Cargo.toml` 共跑四次，皆 64 檢查點、失敗 0、exit 0；`cargo fmt`、`cargo clippy` 無警告。執行中修正兩處：增量 bundle 的 prerequisites 檢查改為「皆在已發布歷史內」（設計階段發現 merge 後會有多個前置）、log 中二進位輸出改記為 `<binary N bytes>`。
- 步驟 4：新增三份文件；數字以最終執行（`poc/work/run-1795591849-9460`）為準。其餘驗收項皆標 NOT RUN 並附原因。
- 未做：交叉審查（4.5）、after-task-review（`.amagi/after-task-review.md` 不存在）、commit（目錄非 git repo，且任務明令不得 commit）、SourceTree Custom Actions POC、真實 GitHub 測試。
- 2026-11-25 老爺裁決：storage 本機端採用 bare 鏡像（已記入 `DECISIONS.md` D03）。
- 待老爺：`DECISIONS.md`「待老爺決策」其餘四項（checkpoint 策略、新裝置取得舊歷史、Git 版本下限、GitHub 測試 repo）。

### 步驟結果（續：審查 r1 的 R1 修正，2026-11-25；老爺裁決「A：POC 內修正」）

- 步驟 6（先寫負向案例）：`poc/src/main.rs` 新增 `storage_copy`、`drop_path_commit` 與 R1 情境（manifest 被刪但保留密文物件、storage 分支消失；各測「記憶體可信狀態」與「模擬重啟僅剩 amagi ref」）。在未修正的 `sync.rs` 上執行：71 檢查點、失敗 4（四個負向案例皆失敗，storage HEAD 被推進），exit 1。
- 步驟 7（修正）：`poc/src/sync.rs` 新增常數 `TRUSTED_STATE_MISSING`、函式 `ensure_never_trusted`；`read_manifest` 與 `fetch_project` 在遠端缺少發布時先檢查是否曾信任。未實作持久化。
- 步驟 8（驗證）：`cargo fmt -- --check` 通過、`cargo clippy` 0 警告、`cargo run --manifest-path poc/Cargo.toml` 為 71 檢查點、失敗 0、exit 0（`poc/work/run-1795596891-10704`）。log 確認受害鏡像無 push／hash-object／commit-tree。G01、T02 未退化。`poc/evidence/` 已更新。
- 步驟 9（文件）：`TASKS.md` 更新檢查點數、證據數值改為最新執行、新增 R1 段、信任狀態持久化列為 M1 必做；`DECISIONS.md` 新增 D11、改寫 D07 措辭。
- 未做：`.amagi/reports/` 下三份審查檔未動（resolution 由主導方更新）；未 commit；是否 r2 複審待主導方與老爺決定。修正後版本只跑過一次。（已由下一條更新）
- 步驟 10（穩定性重跑，老爺要求）：`run-1795597616-25160` 為 71 檢查點、失敗 0、exit 0，摘要存 `poc/evidence/rerun-2-summary.txt`。過程中發現 `latest-*` 已被主導工作階段的驗證重跑（`run-1795597116-40540`，71／0）覆寫，故保留該組 `latest-*` 不動，並把 `TASKS.md` 的隨機值改為與現存證據一致。修正後累計三次皆 71／0。
- 步驟 11（證據檔帶 run 編號，老爺指示）：`poc/src/main.rs` 的 `main()` 改為寫入 `poc/evidence/<run 編號>-run.log` 與 `-summary.txt`，另寫指標檔 `LATEST.txt`。既有 `latest-*` 改名為 `run-1795597116-40540-*`，`rerun-2-summary.txt` 改名為 `run-1795597616-25160-summary.txt`。`cargo fmt`、`cargo clippy` 0 警告；重跑 `run-1795597869-31740` 為 71／0、exit 0。修正後累計四次皆 71／0。`TASKS.md` 檔名引用已更新。未 commit。

### 步驟結果（續：r2 複審，2026-11-26）

- 步驟 12（送審）：更新 r2 交辦單的版本資訊（受審 commit `3258846`、HEAD `4061dad`），核對四個受審檔大小與交辦單相符後交 Codex。
- 步驟 13（讀報告與評估）：Codex 結論為 R1 可於 POC 範圍關閉、無新增必要修正。審查方實跑：修正後 71／0；r1 版 `sync.rs` 配新測試為 71 檢查點、失敗 4（恰為四個負向檢查點）。主導方核對：受審檔對 `3258846` 無差異、`sync.rs` 呼叫位置相符、已讀審查方 `legacy-rebuilt-output.txt`；未重跑審查方的兩組執行。評估寫入 `-r2-resolution.md`：七項皆採納或註記，無異議、無需裁決的取捨。
- 步驟 14（文件）：`TASKS.md` M1 第 4 項下新增一條動態測試（push 重試途中信任狀態消失）。本輪無程式修正，未重跑 build／test。
- 未做：after-task-review（`.amagi/after-task-review.md` 不存在）；commit 待老爺確認。
