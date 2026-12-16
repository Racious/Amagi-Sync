# workflow-state

## 目前狀態

- 2026-11-25 收工：UI 設計方向已核准；M0 可行性驗證 71 檢查點、失敗 0，Codex r1 的 R1 已修。專案 `3258846` 已推 `origin/main`（`https://github.com/Racious/Amagi-Sync.git`）；Vault 條目 `f976886` 已推。
- 歸檔：UI 工作線 → `.amagi/history/2026-11-25-ui-prototype-3258846.md`。
- 2026-11-26：軌跡歸檔 `4061dad` 已推；Codex r2 複審完成，R1 於 POC 範圍關閉，無新增必要修正（報告與評估在 `.amagi/reports/2026-11-25-m0-poc-r2-{review,resolution}.md`）。
- 2026-11-26：M1 步驟 1–7 完成並經兩段 Codex 審查結案，`aec08e4`、`a66c405` 已推。
- 2026-11-27：M1 步驟 8（測試補齊）完成，總審 r1、r2 結案（老爺確認不送 r3），`cargo test --workspace` 116／0；已以 `365e83b` 提交並推送。
- 未完成（11/27 時點，後續見下列 12/07）：SourceTree Custom Actions（步驟 10）。
- 2026-12-07 收工：M2 A 段 `956a6b5`、B 段最小桌面視窗 `55542ca` 皆已推 `origin/main`；公司電腦已正式初始化（跨機實測第 1 步）。另建合成假專案 `D:\projects\agent\Amagi Sync\demo\amagi-demo-project` 供老爺試按（未登記、未上傳）。
  - 未完成：老爺開的視窗右上角只有「重新整理」、缺「＋ 加入專案」（天城另開實例未能重現，待老爺回報畫面文字）；跨機實測第 2–4 步；視窗關閉策略與 D20 待老爺確認；引擎偶發測試失敗根因；待決 #7／#8。
- 2026-12-08：查明視窗缺按鈕為 MSIX 虛擬化 AppData（資料目錄已移到真實位置，程式未改）；視窗首次真實 Push；跨機實測第 1–5 步走通（另一台 `restore` 與公司本機 `9145757` 一致），第 6 步反方向未做。老爺回饋配對流程太繁瑣，評估改用邀請碼。
- 2026-12-09 收工：D21 邀請碼加入新裝置＋信任名單自動同步＋專案探索施工完成（步驟 1–10）；Codex r1、r2 照建議全修，r3 報告四項（G1–G4）已評估、待老爺裁決。workspace 273／0、桌面後端 11、前端 17、e2e 102。全部變更未提交，`main`＝`origin/main`＝`1c39c9d`。Vault 交接活頁已同步更新。
  - 未完成：r3 裁決與修正、是否送 r4、after-task-review、Commit／Push 預覽；實機跨機驗收（含反方向）；真實 GitHub 上驗證邀請流程；待決 #7／#8、D20、視窗關閉策略；偶發測試失敗根因。
- 2026-12-10：D21 交叉審查 r3–r5 依老爺裁決全修（老爺裁決不送 r6），after-task-review 完成；以 `6bfd35b feat(d21): 新增邀請碼加入新裝置、信任名單自動同步與專案探索` 提交並推送，`origin/main`：`1c39c9d → 6bfd35b`。workspace 291／0、桌面後端 12、前端 17、e2e 102、突變 r3–r5 共 29 項全抓到。
  - Vault 交接活頁 `025b76a` 已推送（12/10 狀態）；12/10 工作日誌（Amagi Sync Markdown 版）已寫入 `D:\projects\日誌\2026\12\`，待 DailyReport 流程併入當日 HTML。
  - 未完成：真實 GitHub Private 保管庫＋兩台實體電腦的跨機驗收（含反方向）；D21 工作線是否歸檔、跨機驗收是否另立工作線待老爺裁決；待決 #7／#8、D20、視窗關閉策略；偶發測試失敗根因。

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

## 工作線：M1 CLI 同步引擎（2026-11-26 起，進行中：步驟 1–8 完成並經三段 Codex 審查結案；步驟 9 待老爺提供 GitHub 測試 repo、步驟 10 待 SourceTree 實機）

### 範圍

- 依 `PROJECT_PLAN.md` §9：CLI 端到端完整及增量同步、首次 clone、ref 安全、加密 manifest、原子發布、錯誤／中斷恢復。
- 不含：桌面 UI、installer、多專案批次 UI（M2）；兩台 Windows 實機與安全測試總驗（M3）；Remote Helper（P2）。
- `poc/` 保留為參考，不刪不改；正式程式另建 cargo workspace。
- 測試一律用合成 repo、測試金鑰、本機 bare remote；真實 GitHub 只在老爺提供的專用測試 repo 上進行。

### 步驟清單

1. 建 workspace 與 `git-adapter`：固定可信 Git 路徑與最低版本檢查、argv 執行、專案 repo 與 storage 鏡像分開的環境政策、log 遮罩（r1 觀察）。
2. `crypto`：age 加解密（流式）、manifest v1 schema、Ed25519 簽章、digest；manifest 加入 checkpoint 欄位（依決策 #2、#3）。
3. `storage-git`：`StorageProvider` trait、bare 鏡像、原子發布、路徑 allowlist、90 MiB 預檢；隔離 ref 更新改為「一次性 ref → ancestry 驗證 → 帶 old OID 的 `update-ref`」（r1 觀察，風險 17）。
4. `journal`（SQLite）：專案註冊、**信任狀態持久化**（R1 後續）、操作紀錄與 `operation_id`、同機互斥鎖。
5. `sync-core`：preflight（dirty／unborn／shallow／LFS／submodule／merge·rebase 進行中／object format）、status／fetch／pull／push、manifest 鏈逐代驗證（S04）、重新計畫、回應遺失查詢（T04）、中斷恢復（T03）。
6. 裝置金鑰：identity 以 Windows DPAPI 保護落地；CLI 匯出公鑰與指紋、匯入對方公鑰（配對）、離線復原金鑰。
7. `cli`：`init`、`device`、`project add`、`status`、`fetch`、`pull`、`push`、`history`；JSON 輸出、標準化 exit code、無互動時安全失敗。
8. 測試：POC 71 檢查點改寫為 `cargo test` 整合測試，補 G03、G05–G11、S03、S04、S06–S08、S10、T03–T06、T08。
9. 真實 GitHub：在老爺核准的專用 Private 測試 repo 上重跑 T01／T02、S09 私有狀態檢查。**需老爺提供 repo**。
10. SourceTree Custom Actions（U02，原 M0 項）：設定呼叫 CLI，**需老爺在 SourceTree 上操作驗證**。

### 交叉審查節點

- 步驟 1–4 完成後 Codex 審一次（基礎層）；步驟 5–7 完成後審一次（同步核心與 CLI）；步驟 8 完成後總審。

### 步驟結果

- 步驟 0（2026-11-26，老爺核可計畫並採用待決三項建議）：`DECISIONS.md` 新增 D12（checkpoint）、D13（新裝置取得舊歷史）、D14（Git 下限 2.45.0），待決表更新為僅剩 #5 GitHub 測試 repo。
- 步驟 1（workspace 與 `git-adapter`）：
  - 新增 repo 根 `Cargo.toml`（workspace，`exclude = ["poc"]`，`unsafe_code = "forbid"`）、`.gitignore`（`/target/`）、`Cargo.lock`。
  - 新增 `crates/git-adapter`（套件名 `amagi-git-adapter`）：`lib.rs`（`GitExe` 絕對路徑＋版本下限、`Git` 執行器、`ConfigPolicy::{Inherit,Isolated}`、清除 `GIT_*` 環境變數僅留 SSH／askpass、強制 `GIT_NO_REPLACE_OBJECTS`／`GIT_NO_LAZY_FETCH`／`GIT_TERMINAL_PROMPT=0`、stdin 另開執行緒寫入、Windows 不開主控台視窗、log 事件只記 stdout 長度）、`redact.rs`（URL 帳密與授權標頭遮罩）、`refs.rs`（嚴格分支名稱與 SHA-1 驗證）、`version.rs`。
  - 測試：單元 12、整合 8（含 8 MiB stdin／stdout 不卡死、帳密遮罩、stdout 不入 log、shell 特殊字元檔名、`GIT_DIR`／`GIT_CONFIG_COUNT` 注入無效）。
  - 驗證：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` 20 通過、0 失敗。本機 git version 2.45.1.windows.1。
  - 突變檢查（暫改程式、測完還原）：拿掉 `GIT_*` 清除 → 環境隔離測試失敗；log 不遮罩 argv → 遮罩測試失敗。還原後重跑全綠。
  - 未做：Inherit 模式只以程式審閱確認，未以測試驗證會讀到使用者設定（避免依賴老爺的 global config）。
- 步驟 2（`crypto`，套件名 `amagi-crypto`）：
  - 新增 `crates/crypto`：`stream.rs`（age 流式加解密，同時算明文與密文兩側 SHA-256／長度；解密設明文上限 `TooLarge`；失敗時呼叫端須丟棄輸出）、`keys.rs`（`DeviceSecret` 產生／序列化為 `Zeroizing` 字串／解析，`DevicePublic` 公鑰驗證含弱金鑰拒絕，指紋為 SHA-256 前 128 位元、8 組 4 碼）、`manifest.rs`（v1 schema、`deny_unknown_fields`、結構驗證、`seal`／`open`、`check_successor`）。
  - manifest v1 相對 POC 的變更：`objects[0]` 必為完整 checkpoint、其後皆為增量（D12）；物件加 `ciphertext_len` 與 `recipients`（device_id）；`created_at` 改為 Unix 秒整數；簽章欄位改名 `signature`；device_id／project_id／operation_id 一律 UUID；結構驗證要求物件鏈最終 refs 等於 `target_refs`、第 1 代無前代 digest、第 2 代起必有。
  - 測試：整合 13 項（流式往返、多收件者、竄改／截斷／尾端多餘資料、明文上限、金鑰序列化、格式錯誤金鑰、指紋涵蓋三欄位、簽章／冒名／payload 與簽章者不符、未知欄位、21 個結構驗證反例、前代鏈接四種斷裂）。
  - 驗證：`cargo fmt --all -- --check` 通過、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告、`cargo test --workspace` 33 通過、0 失敗。
  - 突變檢查：拿掉「payload.device_id 須等於簽章者」→ 對應測試失敗。拿掉解密後的尾端多餘資料檢查 → 測試**仍通過**，因 age 本身已拒絕尾端資料；天城的檢查屬冗餘防線，無法以測試證明其必要，保留。
  - 首次執行有 1 項失敗，為測試本身的錯：用來測「SHA 大寫」的值全為數字，大寫後不變。改用含字母的 SHA 並補一個物件 SHA 大寫案例後通過。
  - 未做：與官方 age CLI 互通測試（需下載 age，待老爺同意）；`cargo audit`（未安裝）；`ed25519-dalek` 3.x 升級評估。
- 步驟 3（`storage-git`，套件名 `amagi-storage-git`）：
  - 新增 `crates/storage-git`：`path.rs`（`StoragePath` allowlist：只有 `projects/<小寫 UUID>/manifest.age` 與 `projects/<小寫 UUID>/objects/<32 hex>.age`）、`lib.rs`（`StorageProvider` trait 與 `GitStorage`）。
  - `fetch_head`：`ls-remote` → 抓到一次性 `refs/amagi/incoming/*` → 顯式 `merge-base --is-ancestor` 驗證只前進（否則 `Rewound`）→ 整棵 tree 須皆為 allowlist 路徑的 `100644 blob`（否則 `UnexpectedEntry`）→ 帶 old OID 的 `update-ref` 前進追蹤 ref `refs/remotes/storage/main` → 刪除一次性 ref。不再依賴 fetch 不加 `+` 的隱含行為（風險 17）。
  - `publish`：大小預檢（單檔 90 MiB、單次 512 MiB，可調）→ 暫時 index＋`hash-object --stdin`（不落地暫存檔）→ `commit-tree --no-gpg-sign`，固定作者 `amagi-sync <sync@amagi.invalid>` 與通用訊息 → 整棵 tree 再驗 allowlist → `push --porcelain`（non-force）。被拒回傳 `Rejected`；其他失敗（網路等）回傳錯誤，由上層以 `contains` 查證（T04）。
  - 鏡像上的 Git 呼叫一律加 `core.hooksPath=<空目錄>`、`core.fsmonitor=false`、`commit.gpgSign=false`，避免使用者 global 設定在鏡像上執行 hook 或簽章。鏡像不寫任何 remote 設定。
  - 另提供 `last_verified_head`、`contains`（head 不在本機即報錯）、`versions_of`（供步驟 5 逐代驗證 manifest 鏈）。
  - 測試：單元 2、整合 9（首次發布與讀回、外層 commit 只有通用身份、舊 base 被拒而新 base 成功且保留他專案檔案、兩執行緒同時發布恰一方成功、遠端回滾與改寫成無關歷史皆拒絕且追蹤 ref 不動、README／可執行檔／symlink／非 allowlist 檔名四種異常項目皆拒絕、大小超限不建 commit 不 push、遠端不存在回報錯誤而非拒絕、`versions_of` 與 `contains`、非法輸入與非 bare 鏡像）。
  - 驗證：`cargo fmt --all -- --check` 通過、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告、`cargo test --workspace` 44 通過、0 失敗。
  - 突變檢查：拿掉 ancestry 驗證 → 回滾測試失敗；拿掉 tree allowlist 檢查 → 異常項目測試失敗。還原後全綠。
  - 修正過程：首次 1 項失敗，為測試順序錯誤（A 尚未取得新 head 就呼叫 `contains`）；同時讓 `contains` 在 head 不在本機時明確報錯，不再回傳 Git 原始錯誤。clippy 1 處 `useless format!` 已改。
  - 未做：真實 GitHub 的拒絕訊息格式與認證（步驟 9）；storage 內容檢視的診斷功能（D03 附帶要求，排入步驟 7 CLI）。
- 步驟 4（`journal`，套件名 `amagi-journal`）：
  - 新增 `crates/journal`：`lib.rs`（SQLite，bundled；`foreign_keys=ON`、`journal_mode=WAL`、`synchronous=FULL`；`user_version` 遷移，遇到較新版本拒絕開啟）、`lock.rs`（`SyncLock`：std 檔案鎖，行程結束由系統釋放）。workspace `rust-version` 升為 1.89（`File::try_lock` 需要）。
  - 資料表（皆 `STRICT`）：`storages`（URL 不得含帳密或以 `-` 開頭、`last_verified_head` 以 CAS 更新）、`projects`＋`project_branches`（路徑須絕對、分支走 git-adapter 嚴格驗證）、`trust_state`（**R1 持久化**：只前進；較小 generation → `Rollback`，同 generation 不同 digest → `Fork`；不隨專案設定串聯刪除）、`operations`（started → publishing（記 base、planned commit、generation）→ succeeded／failed／unknown；`unfinished_ops` 供啟動查證；detail 再遮罩一次）。
  - 不存任何金鑰、token、原始碼。
  - 測試：整合 9 項（建表與重開、拒絕較新 schema、URL 帳密拒絕且不留半筆、storage head CAS、專案註冊驗證與交易回滾、信任狀態只前進且重開資料庫後仍在、回滾／分叉被拒且欄位不變、操作生命週期與「崩潰」後重開可列出未完成操作、detail 遮罩、互斥鎖獨占與釋放）。
  - 驗證：`cargo fmt --all -- --check` 通過、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告、`cargo test --workspace` 53 通過、0 失敗。
  - 突變檢查：拿掉回滾檢查、拿掉分叉檢查，信任狀態測試皆失敗；還原後全綠。
  - 未做：互斥鎖只測同行程兩個 handle，未測兩個獨立行程；SQLite 檔案的 ACL 未設定（排入步驟 6 與金鑰保存一併處理資料目錄權限）。
- 步驟 1–4 完成，依計畫進行基礎層 Codex 審查。
- 基礎層審查 r1（2026-11-26）：Codex 報告 `.amagi/reports/2026-11-26-m1-base-r1-review.md` 指出兩項高風險必要修正（R1 發布 API 無法在 push 前取得 planned commit；R2 URL query token 明文入庫且未遮罩）。天城全數採納，另列 O1–O5 一併修、A1–A11 列為步驟 5／6 驗收條件；老爺裁決「依建議修正」。
  - 修正：`storage-git` 發布拆為 `prepare`／`publish_prepared`；`git-adapter` 新增 `validate_remote_url` 並遮 query／fragment、每行 500 字元上限；`journal` 與 `GitStorage::open` 改用 URL 驗證；`fetch_head` 拒絕 merge；`read` 有大小上限；crypto 分支規則補兩條；D14 標題更正。
  - 驗證：fmt 通過、clippy 0 警告、`cargo test --workspace` 63 通過、0 失敗。突變檢查與修正過程細節見 `-r1-resolution.md`。
  - 未做：r2 複審（待老爺決定）；commit。
- 基礎層審查 r2（2026-11-26）：Codex 結論 R1 可關閉、O1–O5 達成；R2 另有中風險缺口 R2-a（scp／無 scheme 形式的 query／fragment 未遮罩，token 可進 journal detail，已重現）。天城採納並逕修（中風險、標準修法）：`redact.rs` 改為逐 token 遮罩，涵蓋 scp 與本機路徑；補 1 單元＋1 整合測試；fmt 通過、clippy 0 警告、`cargo test --workspace` 65 通過、0 失敗；突變檢查兩測試皆失敗、還原後全綠。評估見 `-r2-resolution.md`。基礎層審查結案，未送 r3。
- 未做：commit（待老爺確認）。
- 步驟 5（`sync-core`，套件名 `amagi-sync-core`，2026-11-26）：
  - 基礎層小調整：crypto `VerifiedManifest` 欄位私有化、新增 `check_follows`（A6）；`StorageProvider` 新增 `cleanup`（清一次性 ref，A8）。
  - 新增 `crates/sync-core`：`repo.rs`（專案 repo 操作：只寫 amagi／safety／incoming ref；每次呼叫停用 fsmonitor、自動 gc，預設以空 hooks 目錄停用使用者 hook（A1）；狀態判定含交叉檢查；前置檢查涵蓋非 repo 根目錄、shallow、非 SHA-1、partial clone、merge／cherry-pick／revert／rebase／am／bisect 進行中、submodule、LFS、dirty；bundle v2 標頭解析）、`lib.rs`（`Engine`）。
  - Fetch：storage head 與 journal 記錄比對（只前進、消失即拒、鏡像重建後仍能偵測回滾）→ 解密驗簽 manifest、分支須與專案選定分支一致 → 自持久化信任點以 `versions_of`＋`check_follows` 逐代驗證（S04）→ 物件逐一驗密文 digest、解密到隔離暫存、驗明文、比對 bundle 標頭 refs 與 prerequisites（A5）、`bundle verify`、以 fsck 抓到一次性 ref 後確認 commit → CAS 前進 amagi ref → `record_trust`。
  - Push：前置檢查 → dirty 需明確允許（G05）→ 只允許 ahead 或首次 → 可信裝置集合與上一物件收件者不同時強制 checkpoint（D12）→ bundle（大小上限）→ 加密、簽章 → `prepare` → journal `mark_publishing` → `publish_prepared`；被拒重新計畫至多 3 次；結果未知記 `unknown` 並回報。
  - Pull：Fetch 後僅在選定分支、乾淨、behind 時寫 `refs/amagi/safety/<branch>` 再 `merge --ff-only`；其餘只更新隔離 ref。
  - `recover`：清一次性 ref、暫存檔，依 planned commit 查證未定案操作（T03、T04）。`restore_new`：在隔離目錄重建、`fsck --full --strict` 後才搬到專案路徑；目標非空即拒絕（G01、D13）。
  - M1 範圍限制：每專案一個分支（多分支 M2）；新裝置首次信任為 TOFU（D13 的可信 checkpoint 指紋未實作）。
  - 測試：雙裝置整合 17 項（G01、G02、G04、G05、G09／G10、S02、S04 回滾／分叉／斷鏈、S04 鏡像重建後回滾、R1 重開且無 amagi ref、R1 storage 層級、T01、T02、T04、D12、非選定分支、A1、還原拒絕非空目錄）。
  - 驗證：`cargo fmt --all -- --check` 通過、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告、`cargo test --workspace` 82 通過、0 失敗。
  - 突變檢查 15 項：13 項被抓到。2 項未被抓到且原因已查明：①「storage 分支消失」的 journal head 檢查——既有測試中專案層的信任檢查也會擋下；已補 `r1_storage_branch_missing_blocks_first_push_of_another_project`（專案從未信任、只有 storage 曾驗證），重跑後抓到。②「同代不同 digest」的引擎層分叉檢查——拿掉後 journal 的 `record_trust` 仍以 `Fork` 拒絕，屬雙層防線，journal 層已有獨立測試，保留兩層。
  - 首輪 15 項中 3 項失敗，皆為測試夾具錯誤：bare repo 不能用 `update-index --force-remove`（改用 `--index-info`）；測試環境無提交者身份使 merge 衝突未發生（補 `try_g_id` 並先斷言 `MERGE_HEAD` 存在）；S02 把遠端退回舊 commit 被正確判為回滾（改以新 commit 還原物件）。引擎程式未因此修改。
  - 未測：G08 missing prerequisite（正常流程中 checkpoint 先套用，無法以公開 API 製造）；bundle 標頭與 manifest 不符（需偽造合法簽章的 bundle，未構造）；G03、G06 rename／刪檔、G07 多分支、G11、S07 crash、T03 真實中斷、T05 大檔、T08。
  - 老爺裁決（2026-11-26）：Pull 快轉不執行使用者 Git hook，維持預設，記入 `DECISIONS.md` D15。
- 步驟 6（裝置金鑰，2026-11-26）：
  - 新增 `crates/keystore`（套件名 `amagi-keystore`）：`dpapi.rs`（Windows DPAPI 使用者範圍、固定 entropy、`CRYPTPROTECT_UI_FORBIDDEN`；解密後把 API 緩衝區清零再 `LocalFree`；本專案**唯一**含 `unsafe` 的模組，每個區塊附 SAFETY 說明；此 crate 不沿用 workspace 的 `forbid`，改為全 crate `deny`、僅此模組 `allow`，另開 `clippy::undocumented_unsafe_blocks = deny`）、`lib.rs`（`KeyStore`：`device.dpapi` 與 `trust.dpapi` 皆 DPAPI 加密——可信清單只含公鑰仍加密，防止被改寫成把攻擊者加入收件者；暫存檔＋rename 寫入；初始化不覆蓋既有金鑰；配對須輸入對方指紋，比對忽略大小寫／空白／連字號；撤銷不能撤自己；離線復原金鑰只回傳祕密一次、不寫入本機，公鑰列入 `recovery`）。
  - `sync-core`：`TrustSet::with_recovery`——復原金鑰列入加密收件者與物件 `recipients`，但不是簽章者；以復原金鑰建立的 Engine 可 Fetch／Pull／還原，Push 一律拒絕；同一把金鑰不得同時是裝置與復原金鑰。
  - 測試：keystore 整合 5 項（初始化與不覆蓋、檔案不含任何明文祕密或公鑰識別、竄改任一檔即拒絕、配對指紋、撤銷與復原金鑰）；sync-core 新增 S01（撤銷後新資料無法解開、工作區不變）、S06（僅有復原金鑰的新機器可還原、不能發布、陌生裝置連 Engine 都建不起來）。
  - 驗證：fmt 通過、clippy 0 警告、`cargo test --workspace` 89 通過、0 失敗。突變檢查 4 項（指紋核對、不能撤銷自己、復原金鑰不能發布、復原金鑰不是簽章者）皆被抓到。
  - 範圍說明：未使用 Windows 認證管理員（避免測試寫入老爺的系統認證庫，且 DPAPI 檔案可由測試隔離）；資料目錄 ACL 未另設，依賴 `%LOCALAPPDATA%` 預設權限，步驟 7 CLI 須把資料目錄放在該處並於文件載明；`to_bytes()` 等暫存副本未能保證清零（A9）。
- 步驟 7（命令列介面，2026-11-26）：
  - 新增 `crates/cli`（套件名 `amagi-sync-cli`，執行檔 `amagi-sync`）：`init`、`device show|export|add|list|revoke|recovery-key`、`storage add|info`、`project add|list`、`status`、`fetch`、`pull`、`push [--allow-dirty]`、`restore`、`history`、`recover`。
  - 行為：不互動、不提示，需要確認的動作以旗標表達（`--allow-dirty`、`--show-secret`、配對須 `--fingerprint`）；`--json` 時 stdout 只有一個 JSON 物件；exit code 0 成功、1 已安全拒絕、2 參數錯誤（clap）、3 錯誤、4 另一操作持有鎖。所有變更狀態的指令在 `SyncLock` 下執行。資料目錄預設 `%LOCALAPPDATA%\AmagiSync`，可由 `--data-dir`／`AMAGI_SYNC_HOME` 指定。`init` 固定 Git 絕對路徑並顯示路徑與版本請使用者確認（A2）；已初始化不覆蓋。設定檔 `config.json` 只含 Git 路徑與 storage id。M1 每台裝置一個保管庫。不寫 log 檔（A3 以「不落地」處理）。
  - **實測發現並修正**：老爺的全域 Git 設定 `safe.bareRepository=explicit` 使保管庫鏡像（以 cwd 探索 bare repo）被 Git 拒絕；Isolated 測試環境無此設定，故前面各層測試未發現。`storage-git` 改為每次呼叫帶 `--git-dir=<鏡像>`；`open` 對非 Git 目錄一律回 `NotBare`。補回歸測試 `works_under_safe_bare_repository_explicit`（以含該設定的 Isolated 設定檔執行），突變拿掉 `--git-dir` 時失敗。
  - 測試：CLI 端到端 4 項（真的執行 `amagi-sync` 執行檔，兩台裝置各自資料目錄、以 Inherit 設定讀老爺的全域 Git 設定）：初始化、設定保管庫、互相配對、Push、`restore` 到中文含空格路徑、反向 Push／Pull、history／storage info／device list；分歧與 dirty 回 1、未登記路徑回 3、缺參數回 2、持有鎖回 4；重複 init 拒絕、URL token 拒絕且不落地、不含於輸出；配對指紋錯誤拒絕、復原金鑰須 `--show-secret` 且祕密不寫入資料目錄、其他指令輸出不含祕密。
  - 驗證：fmt 通過、clippy 0 警告、`cargo test --workspace` 94 通過、0 失敗；`cargo build --release -p amagi-sync-cli` 成功（`target/release/amagi-sync.exe` 約 4 MB）。
  - 未做：SourceTree Custom Actions 實測（步驟 10，需老爺操作）；CLI 以復原金鑰還原的流程（引擎已支援，CLI 尚無對應指令）；log 檔。
- 同步核心審查 r1（2026-11-26）：Codex 報告 `.amagi/reports/2026-11-26-m1-core-r1-review.md` 指出三項必要修正（R1 高：撤銷曾簽署最新版本的裝置後無法同步；R2 中：版本相同時不因裝置集合改變而發布 checkpoint；R3 中：推送成功後讀回失敗被記為 Failed）。天城全數採納；R1 呈老爺裁決，老爺選方案 A（記入 D16）。
  - 修正：keystore 撤銷改移入 `revoked`；sync-core `TrustSet::full`、已撤銷簽章只認 journal 信任點；Equal 且收件者改變時發布 checkpoint；`confirm_published` 以「遠端含我方 commit」確認、失敗記 Unknown；recover 遠端消失不定案。CLI 載入並顯示 `revoked`。
  - 驗證：fmt 通過、clippy 0 警告、`cargo test --workspace` 100 通過、0 失敗；新增 6 項回歸測試（含審查方三個反例），突變 5 項皆被抓到。細節見 `-r1-resolution.md`。
  - 未做：r2 複審（建議送審，待老爺決定）；commit。
- 同步核心審查 r2（2026-11-26）：Codex 結論 R1、R2 可關閉；R3 另有中風險殘留——「記為 Unknown」本身寫入失敗時被外層改記 Failed（合成 trigger 重現）。天城採納並逕修：新增 `mark_unknown`，不論寫入是否成功都回傳 `PublishUnknown`，操作停在 publishing 可查證；補 1 項測試（dev 相依 rusqlite 注入 trigger）。fmt 通過、clippy 0 警告、`cargo test --workspace` 101 通過、0 失敗；突變被抓到。步驟 5–7 審查結案，未送 r3。評估見 `.amagi/reports/2026-11-26-m1-core-r2-resolution.md`。
- 提交：基礎層 `aec08e4`、同步核心＋金鑰＋CLI `a66c405`，皆已推 `origin/main`（2026-11-27 核對 `git status` 與 `origin/main` 同步）。
- 步驟 8 子計畫（2026-11-27 開工）：在 `crates/sync-core/tests/` 補整合測試——
  - G03＋G11：專案 repo 帶 origin／upstream 遠端，Amagi 只依自身 refs 判定；`.git/config`、origin／upstream refs、origin bare repo 前後一致。
  - G06：刪檔、rename、binary、unicode、空格與 shell 特殊字元檔名，tree 一致且無注入副作用。
  - G07：多分支登記被拒、tag 不外流、Pull 不切換分支。
  - G08：合法簽章但 prerequisite 不存在的 manifest → `MissingPrerequisite`，工作區與信任點不變。
  - T06：storage 物件被刪 → 報錯、本機保留。
  - S05：storage 全歷史掃描無明文、專案路徑、私鑰。
  - S07：殘留暫存檔／一次性 ref 由 `recover` 清除；明文暫存只在 `tmp_dir`。
  - S10：未登記專案不得同步。
  - T03：上傳中斷（遠端不可達）→ 結果未知、遠端舊版可用、`recover` 定案為未發布、重推成功。
  - T05：bundle 超過上限 → 預檢停止、遠端不變、暫存無殘留。
  - T08：離線時 status／fetch 報錯、不推進信任點與隔離 ref。
- 步驟 8（測試補齊，2026-11-27）：
  - 新增 `crates/sync-core/tests/coverage.rs`（11 項）；`tests/common/mod.rs` 新增 `run_cfg`（調整 EngineConfig）、`engine_new_err`。產品程式碼未修改。
  - 首輪 11 項中 2 項失敗，皆為測試本身的錯：T05 把 `history()`（新到舊）當成舊到新；T06 誤以為已擁有全部 commit 的 A 也會因物件缺失報錯（實際略過、回 `NothingToPush`，屬正確行為，改為斷言此點並記為觀察）。
  - 驗證：`cargo fmt --all -- --check` 通過、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告、`cargo test --workspace` 112 通過、0 失敗（原 101＋11）。
  - 突變檢查 5 項（暫改 `sync-core/src/lib.rs`、以 `git checkout` 還原）：拿掉 prerequisite 檢查（G08）、拿掉 bundle 上限（T05）、recover 一律判定已落地（T03）、清暫存不看前綴（S07）皆被抓到；「離線讀取失敗當作無分支」（T08）首次**未被抓到**——第二道防線（曾驗證的分支消失）仍會報錯，但錯誤類別變成「信任狀態缺失」。已收緊 T08 為須回報 `SyncError::Storage`，重跑後抓到。
  - `TASKS.md` 新增 M1 驗收對照表：PASS 19 項（G09、G10 合列一行）、部分 8 項（G07、S03、S04、S07、S08、S10、T05、T08）、NOT RUN：S09、T07、U01–U06。
  - 觀察：T06 已擁有全部 commit 的裝置不會察覺 storage 物件缺失（待 M2 診斷功能評估）。
  - 未測：真實行程崩潰、磁碟不足、引擎層 traversal 攻擊、新裝置可信 checkpoint 指紋。
- M1 總審 r1（2026-11-27）：交辦單 `.amagi/reports/2026-11-27-m1-final-r1-brief.md`；Codex 報告兩項中風險必要修正（R1：G11 首次發布快照被覆蓋，突變存活；R2：G05／G09／G10／T03 驗收表超出實際測試範圍），未發現新產品缺陷。天城全數採納並逕修（中風險、標準修法、無取捨）：
  - R1：G11 改兩階段快照比對；重演審查方突變被抓到。
  - R2：新增 `g05_staged_*`、`g09_partial_*`、`g10_rebase_*`；T03 改名並降為「部分」；T05 措辭更正。
  - **F1（補 G09 案例時發現的產品缺陷）**：Git 2.45.1 的 partial clone 只寫 `remote.origin.promisor`，`repo.rs` 原本只查 `extensions.partialClone`，真實 partial clone 未被拒絕。新增 `is_partial_clone`（兩種設定＋`.promisor` pack 後備）；三層各有測試，突變皆被抓到。
  - 驗證：fmt 通過、clippy 0 警告、`cargo test --workspace` 115 通過、0 失敗；突變 6 項皆被抓到（細節見 `-r1-resolution.md`）。
  - 驗收統計：PASS 18、部分 9、NOT RUN：S09、T07、U01–U06。
  - 老爺裁示送 r2。
- M1 總審 r2（2026-11-27）：Codex 結論 r1 R1、G10、T03、T05 關閉；兩項中風險必要修正——R2-1 F1 的 pack 後備未檢查 alternates（`clone --shared` 借用 partial 物件庫可越過 preflight，已重現）；R2-2 G05 只比 status 字串、不能證明 index 內容保留（改寫 staged 內容的突變存活）。天城採納並逕修：
  - R2-1：`repo.rs` 新增 `object_dirs`（以 `count-objects -v` 由 Git 列出 alternates）與 `unquote_c_style`（無法解析即報錯）；G09 新增借用 partial 的 shared clone 拒絕案例，以及借用完整 repo 不誤擋的對照。
  - R2-2：G05 三個時點改比 `ls-files --stage`＋工作檔位元組；`cat-file` 改指 `<c3>:staged.txt`。
  - 驗證：`cargo test --workspace` 116 通過、0 失敗；fmt 通過、clippy 0 警告（單元測試模組移到檔尾後重驗）；兩項突變皆被抓到。評估見 `.amagi/reports/2026-11-27-m1-final-r2-resolution.md`。
  - 天城判斷不需 r3；老爺確認結案（2026-11-27）。
- after-task-review（步驟 8＋總審 r1／r2；`.amagi/after-task-review.md` 不存在，依全域工作流要點回顧）：
  - 範圍：步驟 8 計畫列的 G03、G05–G11、S03、S04、S06–S08、S10、T03–T06、T08 皆有對應測試或於驗收表標「部分」並寫明缺口；未把部分覆蓋記為 PASS（r1 R2 曾糾正此點）。
  - 證據：fmt／clippy／`cargo test --workspace` 116／0 為實跑；突變共 13 項皆被抓到（步驟 8 五項、r1 六項、r2 兩項），突變輸出未存檔。
  - 產品變更：僅 `repo.rs` 的 partial clone 偵測（F1＋R2-1），r1 交辦單「產品碼未改」的陳述已在 r1 resolution 更正。
  - 教訓：只斷言「有錯」的測試擋不住錯誤類別漂移（T08）；fixture 若同時具備多層特徵，會掩蓋單層失效（G09 promisor），需拆出只具單一特徵的案例。
  - 未結案：步驟 9（真實 GitHub）、步驟 10（SourceTree）；T06 storage 損壞偵測待 M2 評估。工作線保留，不歸檔。
  - 未做：commit／push（待老爺確認）。

## 工作線：M2 桌面 UI（2026-11-27 起，進行中：A 段步驟 1–5 完成並經交叉審查 r1 修正，已 commit `956a6b5` 並推送；B 段最小桌面視窗完成並經交叉審查 r1 修正，已 commit `55542ca` 並推送；老爺試按時視窗缺「＋ 加入專案」待查；跨機實測第 1 步完成、第 2–4 步待老爺在另一台電腦操作；D18、D19 已核可；D20 與視窗關閉策略待老爺確認）

### 緣由與順序調整

- 老爺 2026-11-27 同意：M1 步驟 9（真實 GitHub）、10（SourceTree）待老爺有空時穿插，先開始 M2。這偏離 AGENTS.md「先核心／CLI 再 UI」，核可後記入 `DECISIONS.md` D17。
- 依據：`PROJECT_PLAN.md` §8、§9 M2；`docs/UI_DESIGN.md`（已核准原型）；`ACCEPTANCE.md` G07、T07、T08、U04–U06。

### 現況盤點（2026-11-27）

- 引擎一個專案只能一個分支（`Engine::new` 明確拒絕多分支）；manifest 的 `target_refs` 已是 map，多分支不需改 schema。
- 設定、journal、keystore 與 Engine 的組裝寫在 `crates/cli/src/app.rs`；UI 若要共用核心與互斥鎖，需先抽出共用層。
- D12／D13（新增、撤銷裝置時強制 checkpoint）已核可但**未實作**；保管庫 Private 驗證（S09）**未實作**。
- 沒有「以快取顯示並標記 stale」的離線狀態（T08 部分）；沒有批次（T07）、容量估算、storage 完整性檢查（T06 觀察）。
- 工具：Node 24.22.2、npm 11.19.1；Tauri CLI 未安裝。

### 步驟清單

A 段：引擎補強（純 Rust，不碰 UI，全部可用 cargo test 驗）
1. 抽出 `app-service` crate：設定／journal／keystore／Engine 組裝、互斥鎖、型別化 DTO（serde）；CLI 改為薄殼。驗收：既有 116 項不退化、CLI 行為不變。
2. 多分支 allowlist 與選定 tag（G07）：每分支獨立狀態與 Push／Pull，一次發布可含多分支；tag 僅明確選取。
3. 批次與離線快取（T07、T08）：Push All／Pull All 先出計畫（執行／略過＋原因）再逐專案執行；journal 存最後確認狀態與時間，離線時顯示快取並標記 stale。
4. 裝置生命週期（D12、D13、D16 後續）：新增／撤銷裝置強制完整 checkpoint、配對請求與核准、`RevokedSigner` 的明確復原指令。
5. 保管庫 Private 驗證（S09）、容量估算（§7）、storage 完整性檢查（T06）。Private 驗證的實機部分與 M1 步驟 9 合併。

B 段：桌面程式（Tauri 2＋Vue 3＋TypeScript＋Vite＋Pinia）
6. 專案骨架：`app/`（前端）與 `app/src-tauri`（納入 workspace，只呼叫 `app-service`）；型別化 commands、最小 capabilities、CSP、不啟用 shell 外掛；vue-i18n；設計 token 取自原型；前端 typecheck／lint／test／build 流程。
7. 主畫面：三欄版面、專案清單（篩選、搜尋、偏移計）、專案詳細（分支、提交差異）、單專案 Fetch／Pull／Push、進度事件、提示列。
8. 日常流程：批次計畫與逐專案結果、同步紀錄（U04）、分歧引導、新增專案精靈（含不支援原因）。
9. 安全與儲存頁：裝置與配對、保管庫連線與 Private、金鑰與復原、容量、設定（Git 路徑、SourceTree 自訂動作、診斷匯出）。
10. 首次啟動精靈（建立保管庫／加入既有保管庫）與新機還原（U05）。
11. 安裝程式：Tauri 打包；安裝、更新、解除安裝不破壞 repo、金鑰與資料（U06 本機部分）。

### 交叉審查節點

- 步驟 1–5 完成後（引擎補強）；步驟 6–8 完成後（骨架與日常流程）；步驟 9–11 完成後（M2 總審）。

### 老爺核可（2026-11-27，全部依天城建議；記入 `DECISIONS.md` D17）

- 本計畫整體與順序（A 段先、B 段後）。
- Private 驗證做法（步驟 5）：未登入呼叫 GitHub API 查 repo，回 200 且為 public 即阻擋；回 404 時，再以老爺現有 Git 認證 `ls-remote` 成功，即判定「存在且非公開」。不需要額外的 GitHub token；任何一步無法確認就禁止上傳。
- 安裝程式格式：NSIS（使用者層級安裝、免系統管理員）。
- 套件下載：安裝 `tauri-cli`（cargo）與前端 npm 依賴。
- `UI_DESIGN.md` §9 四項用語，維持原型現況。

### 步驟結果

- 步驟 1（抽出 `app-service`，2026-11-27）：
  - 新增 `crates/app-service`（`amagi-app-service`）：
    - `src/lib.rs`：`Service` 集中資料目錄、`config.json`、journal、keystore、`GitStorage` 與 `Engine` 的組裝與互斥鎖；所有寫入動作皆先取 `SyncLock`。錯誤型別 `ServiceError`：`Busy`／`Failed(String)`。
    - `src/dto.rs`：供桌面程式用的可序列化型別（`StatusDto`、`FetchDto`、`PushResult`、`PullResult`、`RelationDto`、`OperationDto`、`DeviceEntry` 等），列舉以 `kind` 標記、snake_case；核心 crate 不加 serde。
    - 含祕密的 `RecoveryKey` 刻意不實作 `Serialize`。
  - `crates/cli`：`app.rs` 只剩參數解析、文字／JSON 呈現與 exit code，動作全部改呼叫 `Service`；`Cargo.toml` 依賴改為 app-service＋sync-core（測試另加 git-adapter、journal 為 dev-dependencies）。
  - workspace `Cargo.toml` 加入 `crates/app-service`。
  - 行為對照：舊新 `app.rs` 的使用者可見字串與 JSON 欄位逐一比對，差異僅變數名稱。唯一差別：`device add` 改為先讀檔再取鎖（舊版先取鎖），所以檔案不存在**且**同時有其他操作時，回報變成「讀檔錯誤」而非「忙碌」。不影響安全，接受。
  - 驗證：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **120 通過、0 失敗**（原 116 項全過，其中 CLI 端到端 4 項；另加 app-service 單元測試 4 項：相對路徑拒絕、未初始化訊息、鎖被持有時回 `Busy`、DTO 序列化格式）。
  - 未做：本步驟不新增功能；桌面程式尚未使用 DTO（步驟 6 才接上）。

### 步驟 2 實作計畫（2026-11-30 擬定；老爺指示由 Opus 5.5 子代理開發，天城驗收）

#### 現況（2026-11-30 讀碼確認）

- `sync-core/src/lib.rs`：`Engine` 持有單一 `branch`；`Engine::new` 遇多分支回 `Unsupported`；`open_manifest_at` 要求 `target_refs` 的鍵恰為該分支；`plan` 每次只打一個 ref 的 bundle；`apply_object` 只取一個 tip；Pull 不在選定分支上時回 `RefusedNotOnBranch`（只更新隔離 ref）。
- `crypto/src/manifest.rs`：`target_refs`、`ObjectEntry.refs` 已是 map，但 `is_branch_ref` 只收 `refs/heads/*`，tag 會被結構驗證拒絕。
- `journal`：`project_branches` 表已可存多筆；沒有 tag 表，沒有登記後增刪分支的 API；`user_version` 為 1。
- `sync-core/src/repo.rs`：`Preflight` 的 `on_branch`、`local` 綁單一分支；LFS／submodule 只掃該分支 tip。
- `app-service`、`cli`：`project_add`、`restore` 皆只收一個分支。

#### 設計決定（記入 `DECISIONS.md` D18；天城擬定，待老爺確認）

1. allowlist 為專案層級：分支（至少一個）＋ tag（可為空）。只有 allowlist 內的本機 ref 會被發布。
2. manifest 的 ref 集合必須 ⊆ 本機 allowlist；出現 allowlist 以外的 ref 時 Fetch 以明確錯誤停止（列出缺哪些 ref），不寫任何 ref、不動工作區。使用者把該 ref 加入 allowlist 後即可繼續。
3. 已發布的 ref 不得從後續 manifest 消失；已發布的 tag 不得改指向。兩者在 Fetch 一律拒絕。
4. Push 逐 ref 獨立判定：可發布者（新 ref、ahead）一次發布成同一代；behind／diverged／unrelated／tag 衝突者略過並逐項回報，其已發布 tip 維持不變。
5. tag 只在其指向的 commit 位於「本次發布後的已發布分支歷史」內時才可發布，否則該 tag 回報原因、不發布。tag 一經發布不可移動；本機同名 tag 不同值視為衝突，不發布也不覆寫。
6. ref 的 tip 已在已發布歷史內時（例如新 tag、新分支指向舊 commit），`git bundle` 會略過該 ref；改以「排除該 commit 的 parents」另打一個小 bundle 攜帶。該 commit 為 root（無 parent）時，整次發布退回完整 checkpoint。
7. 完整 checkpoint 必須帶齊所有已發布 ref，且 bundle 內 ref 名稱取自本機 ref；因此任何已發布 ref 在本機不是 equal／ahead（tag 為相同值）時，checkpoint 不可進行，回報被哪些 ref 擋住。
8. Pull 逐 ref 獨立處理，不切換分支：
   - 目前 checkout 的分支：維持 `merge --ff-only`（須乾淨）。
   - 其他分支：behind 時先寫安全 ref，再以帶舊值的 `update-ref` 快轉；本機不存在時直接建立。該分支被其他 worktree checkout 時拒絕。
   - tag：本機沒有就建立；同值略過；不同值回報衝突、不覆寫。
   - 此項改變 M1 行為（原本不在選定分支上一律 `RefusedNotOnBranch`）。
9. 新機還原（`restore_new`）：以 manifest 的 ref 集合作為該機 allowlist 寫入 journal；checkout 的分支由呼叫端指定且必須在集合內。
10. allowlist 名稱不得只有大小寫不同（Windows 檔案系統不分大小寫）。
11. `SCHEMA_VERSION`（manifest）維持 1：尚無對外發布版本，不做相容層。journal `user_version` 升 2（新增 tag 表），v1 資料原樣保留。

#### 子步驟（依序；每步完成後回報改動檔案與測試輸出）

- 2a 測試先行：新增 `crates/sync-core/tests/multi.rs` 與 crypto／journal／cli 對應測試，先寫到「因功能未實作而失敗」。案例至少涵蓋：
  1. 兩分支首次發布、新機還原：兩分支 SHA 一致；未列入 allowlist 的分支與 tag，其 commit／tag 物件不在對端、也不在 manifest。
  2. 逐分支獨立：main behind、dev ahead → dev 發布、main 回報 behind，manifest 內 main 的 tip 不變。
  3. 兩分支皆 ahead → 一次發布、同一代。
  4. 新分支指向已發布 commit（指標型 bundle）；root commit 情形退回 checkpoint。
  5. Pull 非 checkout 分支：快轉且寫安全 ref，HEAD、工作檔、index（`ls-files --stage`）不變。
  6. Pull 建立本機不存在的分支與 tag，不切換分支。
  7. Pull 部分受阻：checkout 分支 dirty 被拒，其餘 ref 照常更新；diverged 分支不動；被其他 worktree checkout 的分支拒絕。
  8. 選定的 lightweight 與 annotated tag 發布後，對端 tag 物件 SHA 相同；未選 tag 不外流。
  9. tag 指向已發布的舊 commit 可發布；指向未發布歷史的 tag 回報原因、不發布。
  10. tag 不可變：本機移動已發布 tag → 回報衝突、不發布；偽造 manifest 移動 tag → Fetch 拒絕且無任何 ref 變動；對端有同名不同值 tag → 不覆寫。
  11. manifest 含 allowlist 以外的 ref → 明確錯誤、無變動；加入 allowlist 後恢復正常。
  12. 偽造 manifest 讓已發布 ref 消失 → 拒絕。
  13. 收件者改變觸發 checkpoint：完整 bundle 含全部 ref；有分支 behind 時 checkpoint 被擋並指出 ref。
  14. 競態：A 推 main、B 同時推 dev（`set_before_publish`）→ 重新計畫後兩者皆在，`target_refs` 不遺失任一方。
  15. crypto：接受 `refs/tags/*`、拒絕其他命名空間（`refs/notes`、`refs/remotes` 等）、同一物件鏈內 tag 改值拒絕。
  16. journal：v1→v2 升級保留資料；tag 表；大小寫重複拒絕；增刪 allowlist。
  17. cli／app-service：多分支與 tag 登記；單分支專案的既有輸出欄位不變，另加逐 ref 明細。
- 2b `crypto`：ref 命名規則擴充與鏈內 tag 不可變檢查。
- 2c `journal`：schema v2、tag allowlist、增刪 API。
- 2d `sync-core`：Engine 改為 ref 集合；Fetch／apply／Status／Push／Pull／restore 依上列決定改寫；`Preflight` 改為 repo 層級加逐 ref 狀態。
- 2e `app-service`、`cli`：登記多分支與 tag、增刪 allowlist、逐 ref 結果的 DTO 與輸出。
- 2f 驗證：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`；突變檢查（拿掉 allowlist 過濾、tag 不可變檢查、allowlist 外 ref 檢查、其他 worktree 檢查、帶舊值的 `update-ref`），每項須被測試抓到，還原後全綠。
- 2g 文件：`TASKS.md` G07 列、`ARCHITECTURE.md` 相關段落、crate 檔頭註解。

#### 邊界

- 既有 120 項測試不得刪除；因決定 8 而必須改寫的（預期為 `pull_not_on_branch_only_updates_isolated_ref`、`g07_*` 的多分支登記被拒段落）逐項列出改了什麼、為什麼。其餘既有斷言只允許因型別調整而做機械式改寫，不得放寬。
- 單分支專案的行為與 CLI 輸出不變（決定 8 影響者除外）。
- 只用合成資料與本機 bare storage；不連網、不 commit、不 push、不改 git config、不動 `poc/` 與外層 `.review-*` 目錄。

### 步驟結果（續）

- 步驟 2（多分支 allowlist 與選定 tag，2026-11-30；Opus 5.5 子代理開發，天城驗收；D18 尚待老爺確認）：
  - 改動：
    - `crypto`：ref 只收 `refs/heads/*`、`refs/tags/*` 且至少一個分支；鏈內 tag 改值拒絕；新增 `check_refs_follow`（跨代 ref 不得消失、tag 不得改指向）。
    - `journal`：`user_version` 升 2、新增 `project_tags` 表；`add_project_refs`、`add_branch`／`remove_branch`、`add_tag`／`remove_tag`、`set_allowlist`、`validate_allowlist`；名稱不得只差大小寫。
    - `sync-core`：Engine 持有 ref 集合；Fetch 先驗 allowlist 與逐代 ref 規則，隔離 ref 全部檢查通過才寫入；Push 逐 ref 判定，含指標型 bundle 與退回 checkpoint；Pull 逐 ref、不切換分支；`restore_new_on(checkout)`；`Preflight` 掃 allowlist 全部 ref 並新增 `head`；新隔離命名空間 `refs/amagi/tags/<t>`。
    - `app-service`／`cli`：`project_add_refs`、`allowlist_edit`、`push_report`、`pull_report`；CLI `project add --branch … --tag …`、`project allow`；JSON 加 `refs`，文字輸出只在多 ref 時逐項列出。
    - 新增 `crates/sync-core/tests/multi.rs`（15 項）；crypto ＋1、journal ＋2、app-service ＋1、cli ＋2。
    - 文件：`TASKS.md` G07 列改為「PASS（M2 步驟 2，待交叉審查）」；`ARCHITECTURE.md` 新增多分支與 tag 一節。
  - 驗證（天城 2026-11-30 獨立重跑）：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace` **141 通過、0 失敗**（基準 120，新增 21）。`git log` 仍在 `365e83b`、無 stash，未 commit。
  - 突變檢查（子代理回報，天城未重做）：拿掉 allowlist 過濾、tag 不可變四層（Push 端、`check_refs_follow`、Fetch 隔離 ref、Pull 覆寫）、allowlist 外 ref 檢查、其他 worktree 檢查、`update-ref` 不帶舊值——皆被測試抓到，已還原。天城搜尋原始碼無殘留暫改。
  - 既有測試改寫三處（天城已逐行看過 diff）：
    - `coverage.rs` `g07_only_selected_branch_no_tags_no_branch_switch`：多分支登記由「被拒」改為「可建立引擎」；不在分支上的 Pull 由 `RefusedNotOnBranch` 改為 `FastForwarded`，並加驗安全 ref 與 HEAD 不變。
    - `sync.rs` `pull_not_on_branch_only_updates_isolated_ref`：同上；測試名稱已名不符實，未改名。
    - `journal.rs` `schema_is_created_once_and_reopens`：版本 1 → 2。
  - Git 2.45.1 實測（子代理）：
    - lightweight tag、新分支的 tip 已被排除範圍涵蓋時，Git 靜默略過該 ref；只剩這類 ref 時報空 bundle。
    - annotated tag 不會被略過，但標頭不列其 commit 的 prerequisite；因此 commit 已發布時一律走指標型 bundle。
    - 分支被其他 worktree checkout 時 `update-ref` 仍會成功，須以 `git worktree list --porcelain -z` 自行偵測，解析失敗即拒絕。
  - 偏離計畫（待老爺隨 D18 一併確認）：
    - 退回 checkpoint 的條件放寬為「root commit 或與已發布歷史無共同祖先」。
    - 退回 checkpoint 被決定 7 擋住、且非因收件者改變時：只略過該些 ref，其餘照常增量發布。
    - 指標型 bundle 一個 commit 一包，同一代可有多個物件。
    - 新機還原的 allowlist 取「已登記 ∪ manifest」，非單以 manifest 為準。
    - `target_refs` 至少要有一個分支。
    - `RefusedNotOnBranch` 變體保留但不再產生。
  - 已知限制與未測：
    - Pull 中途某 ref 的 `update-ref` 舊值不符時整體回錯，但先前的 ref 已更新（部分完成狀態）。
    - LFS／submodule 掃描涵蓋 allowlist 全部 ref，任一有問題即擋整次 Push。
    - allowlist 可移除已發布的 ref，移除後該機 Fetch 會停止（CLI 有提醒）；是否禁止待裁決。
    - 已刪目錄但未 prune 的 worktree 一律視為仍被 checkout。
    - 接收端不驗證 tag 是否在分支歷史內（只在發布端檢查）。
    - 無專屬測試：tag 指向非 commit、orphan 分支退回 checkpoint、「checkpoint 被擋只略過部分 ref」、多 ref 的 `GaveUp`、還原時 checkout 分支不在 manifest、status 多 ref 文字格式。
    - 真實 GitHub、SourceTree 未測。

### 老爺裁決（2026-11-30）

- 「採用，做步驟 3」：D18 十一項決定與子代理六處偏離照現況採用。
- 未裁決、維持現況：已發布 ref 能否從 allowlist 移除（待決 #7）；Pull 中途失敗的回報方式（待決 #8）；步驟 2 六條無專屬測試的路徑是否補測。

### 步驟 3 實作計畫（2026-11-30 擬定；沿用步驟 2 做法：Opus 5.5 子代理開發，天城驗收）

#### 現況（2026-11-30 讀碼確認）

- `Engine::status` 一律先 `fetch`；連不上保管庫時回 `SyncError::Storage`，沒有不連網的查詢。
- journal 沒有「最後確認的已發布狀態與時間」；`trust_state` 只有 generation、digest、storage head。
- `Service::with_engine` 每次呼叫各取一次鎖、只處理一個專案；沒有批次。
- `coverage.rs` `t08_offline_never_reports_remote_state`：離線時 status／fetch／pull 須回 `SyncError::Storage`，且不動任何狀態。

#### 設計決定（記入 `DECISIONS.md` D19；天城擬定，待老爺確認）

1. journal schema v3：新增「最後確認的已發布狀態」（每專案一筆：generation、storage head、確認時間；另存 ref → SHA）。只在 `Engine::fetch` 完整成功、`record_trust` 之後寫入；Push 發布成功後亦更新（Push 成功即已確認遠端）。v2 資料原樣保留。
2. 快取只供顯示。Push／Pull／Fetch／recover／restore 的任何判斷不得讀快取。
3. `Engine::status_cached()`：不碰 storage（不 fetch、不讀鏡像）；本機狀態即時計算，已發布值取自 journal 快取；沒有快取回 `None`。快取中的 SHA 在本機物件庫找不到時，該 ref 的 relation 為 `None`，不得報錯也不得當成 equal。
4. `Service::status_view(repo)`：先做連網 status；成功回 `Fresh { confirmed_at }`；失敗且屬「連不上保管庫」且有快取時回 `Stale { confirmed_at, reason }`；其餘錯誤照常回錯。既有 `Service::status` 與 `Engine::status` 行為不變。
5. 「連不上保管庫」的判定必須精確：只涵蓋遠端 fetch／ls-remote 指令失敗這一類；`StorageRewound`、`TrustedStateMissing`、`ManifestMismatch`、`RevokedSigner`、`Crypto`、`BundleMismatch` 等一律不退回快取。若 `StorageError` 現有變體無法區分，就在 storage 層補上可區分的方式（不得以比對錯誤訊息字串判定）。
6. 批次（`Service` 層）：
   - `batch_plan(kind, repos, allow_dirty)`：逐專案取狀態（連網），產出「將執行／略過＋原因」；取狀態失敗的專案列為略過並附原因，不中止計畫。
   - `batch_run(kind, repos, allow_dirty, on_event)`：只取一次鎖；逐專案依序執行實際的 `push_report`／`pull_report`／`fetch`；任一專案出錯或被拒，其餘照常執行；每個專案開始與結束各發一次事件（供桌面程式顯示進度）。
   - 逐專案結果分類：`succeeded`／`partial`（有發布或更新，但部分 ref 被略過或被拒）／`unchanged`／`refused`／`failed`／`skipped`；彙總另給 `all_ok`（僅在沒有 partial、refused、failed 時為真）。
   - 計畫只是預告；執行時不信任計畫，各動作自行重新檢查。
7. CLI：`batch <push|pull|fetch> [--plan] [--allow-dirty] [--repo <path>]...`（未指定 `--repo` 即全部已登記專案）；exit code：有 failed 用現行錯誤碼，否則有 refused／partial 用 `EXIT_REFUSED`，否則 0。`status` 離線且有快取時印出快取狀態並標「未確認（最後確認於 …）」，JSON 加 `stale`、`confirmed_at`，exit code 與現行離線錯誤相同。
8. DTO：`StatusViewDto`、`BatchPlanDto`、`BatchResultDto` 等，沿用 `kind` 標記與 snake_case。

#### 子步驟

- 3a 測試先行（先寫到因功能未實作而失敗）：
  1. journal：v2→v3 升級保留資料；快取讀寫；未確認過為 `None`。
  2. 引擎：Fetch 成功後快取＝manifest 的 ref 集合；Fetch 失敗（離線、偽造 manifest）不改快取；Push 成功後快取前進。
  3. 引擎 `status_cached`：離線時回快取值，本機新增 commit 後 relation 即時反映（Ahead），且全程不碰 storage（遠端目錄已搬走仍成功）；無快取回 `None`；快取 SHA 的物件不存在時 relation 為 `None`。
  4. T08：`status_view` 離線且有快取 → `Stale`，內容為離線前的已發布值，不是遠端之後的新版本；恢復連線後回 `Fresh` 並看到新版本；確認時間不因離線查詢而前進。
  5. T08 負向：離線且從未確認 → 錯誤；storage 被回滾／manifest 被竄改／信任狀態缺失時 `status_view` 必須回錯，不得回 `Stale`。
  6. T08 既有測試 `t08_offline_never_reports_remote_state` 原樣通過（Push／Pull／Fetch 離線仍失敗）。
  7. T07：四個專案（一個可發布、一個 dirty、一個分歧、一個 repo 目錄已不存在）批次 Push → 逐專案結果正確、`all_ok` 為假、可發布者確實已發布、其餘專案的已發布狀態不變。
  8. T07：批次 Pull，其中一個專案 dirty 被拒、其餘快轉；批次 Fetch 全數成功時 `all_ok` 為真。
  9. T07：計畫與執行之間狀態改變（計畫後另一裝置搶先發布）→ 執行結果以實際為準。
  10. T07：批次進行中鎖被持有 → 整批回 `Busy`、沒有任何專案被動到；批次只取一次鎖。
  11. T07：多分支專案部分 ref 被略過 → 該專案為 `partial`、`all_ok` 為假。
  12. CLI：`batch push --plan` 不改任何狀態；`batch push` 的 JSON 與 exit code；`status` 離線輸出含未確認標記且 exit code 不為 0。
- 3b `journal`：schema v3 與快取 API。
- 3c `storage-git`／`sync-core`：可區分的連線錯誤；Fetch／Push 寫快取；`status_cached`。
- 3d `app-service`：`status_view`、`batch_plan`、`batch_run`、DTO；把 `with_engine` 拆出不取鎖的內部版本供批次共用。
- 3e `cli`：`batch` 指令與 `status` 離線輸出。
- 3f 驗證：fmt、clippy（`-D warnings`）、`cargo test --workspace`；突變檢查（Fetch 失敗仍寫快取、`status_view` 對所有錯誤都退回快取、`status_cached` 把缺物件當 equal、批次遇錯即中止、`all_ok` 恆為真、Push 讀快取判定），每項須被測試抓到，還原後全綠。
- 3g 文件：`TASKS.md` T07、T08 列；`ARCHITECTURE.md`；crate 檔頭註解。

#### 邊界

- 既有 141 項測試不得刪除或放寬；預期只有 `journal.rs` 的 schema 版本斷言需由 2 改 3，其餘若需改動須逐項說明。
- 單專案指令的既有輸出與 exit code 不變（`status` 離線且有快取的情形除外，如決定 7）。
- 只用合成資料與本機 bare storage；不連網、不 commit、不 push、不改 git config、不動 `poc/` 與外層 `.review-*` 目錄。

### 步驟結果（續二）

- 步驟 3（批次與離線快取，2026-11-30；Opus 5.5 子代理開發，天城驗收；D19 尚待老爺確認）：
  - 改動：
    - `journal`：`user_version` 升 3；新增 `published_cache`、`published_cache_refs` 表；`PublishedCache`、`published_cache()`、`record_published()`（generation 不得倒退、只收 `refs/heads|tags/*`）。
    - `storage-git`：新增 `StorageError::Unreachable` 與 `is_unreachable()`；只有 `fetch_head` 內 `ls-remote`／`fetch` 指令的 `GitError::Failed` 歸此類，不比對字串。
    - `sync-core`：`fetch` 在 `record_trust` 之後寫快取（Push 成功後的讀回確認亦走 `fetch`）；新增 `CachedStatus`、`Engine::status_cached()`、`Engine::confirmed_at()`；`status` 改共用 `build_status`。
    - `app-service`：`with_engine` 拆出不取鎖的 `engine_run`；`status_view`（僅 `is_unreachable()` 且有快取時回 `Stale`）；`batch_plan`、`batch_run`（整批一次鎖、事件 callback、六類結果、`all_ok`）；對應 DTO。
    - `cli`：`batch <push|pull|fetch> [--plan] [--allow-dirty] [--repo]...`（exit：failed 3、refused／partial 1、鎖被持有 4、其餘 0）；`status` 離線且有快取時印「未確認」快取狀態，JSON 加 `stale`／`confirmed_at`／`error`，exit 3。
    - 新增 `crates/sync-core/tests/cache.rs`（4 項）、`crates/app-service/tests/service.rs`（7 項）；journal ＋2、storage ＋1、dto ＋1、cli ＋2。
    - 文件：`TASKS.md` T07、T08 列改為「PASS（Service／CLI 層，待交叉審查）」並寫明 UI 部分未涵蓋；`ARCHITECTURE.md` 新增「離線狀態與批次」一節。
  - 驗證（天城 2026-11-30 獨立重跑）：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace` **158 通過、0 失敗**（基準 141，新增 17）。`git log` 仍在 `365e83b`、無 stash、無 local user 設定，未 commit。
  - 天城檢視：`status_view` 的退回條件、`remote_failure` 分類、快取寫入位置、`batch_run` 的鎖與不中止邏輯皆與計畫相符；`coverage.rs`、`sync.rs`、`multi.rs`、`crypto.rs`、`repo.rs`、`manifest.rs` 與施工前備份逐檔比對相同。
  - 突變檢查（子代理回報，天城未重做）：Fetch 失敗仍寫快取、`status_view` 對所有錯誤退回快取、`status_cached` 把缺物件當 equal、批次遇錯即中止、`all_ok` 恆為真、Push 以快取代替 Fetch、storage 把所有 `fetch_head` 錯誤歸為連不上、批次不持續持鎖——8 項皆被抓到。只確認「有測試失敗」，未逐一核對失敗原因。
  - 既有測試改動三處（天城已核對）：
    - `journal.rs` `schema_is_created_once_and_reopens`、`g07_v1_database_upgrades_to_v2_keeping_data`：版本斷言 2 → 3。
    - `storage.rs` `transport_failure_is_an_error_not_a_rejection`：`fetch_head()` 斷言由 `Git(_)` 改為 `Unreachable(_)`（更具體，未放寬）；push 失敗仍斷言 `Git(_)`。
  - 偏離計畫（待老爺隨 D19 一併確認）：
    - 未嚴格測試先行（先寫產品碼再補測試），以突變檢查補償。
    - Push 後的快取更新不另寫碼，靠讀回確認的 `fetch`。
    - `batch_plan` 以連網 status 預告，會前進隔離 ref、信任點與快取（不發布、不動分支與工作區）。
    - `skipped` 只用於「尚未發布」；dirty 歸 refused；未登記或目錄不存在歸 failed。
    - 批次 Fetch 成功一律 succeeded，不分 unchanged。
  - 已知限制與未測：
    - 計畫預告不準的兩種情形：收件者改變需 checkpoint 時顯示「已是最新」但執行會發布；新 tag 不在已發布歷史內時顯示「將執行」。
    - 認證失敗、遠端路徑不存在、`fetch` 指令因其他原因失敗，皆歸「連不上」而顯示快取（僅影響顯示，不影響同步判斷）。
    - 從未發布的專案沒有快取，離線照舊報錯。
    - 批次：單一專案 panic 會中止整批；無取消；CLI 無即時進度。
    - `--repo` 指向已刪除目錄且大小寫或短路徑與登記值不同時，會判為未登記。
    - stale 時間只有 UTC。
    - 桌面 UI、真實 GitHub、SourceTree 未測。

### 老爺裁決（2026-11-30，第二則）

- 「採用，做步驟 4」：D19 與子代理五處偏離照現況採用。
- 仍未裁決、維持現況：待決 #7（已發布 ref 能否移除）、#8（Pull 中途失敗的回報）、步驟 2 六條無專屬測試的路徑是否補測。

### 步驟 4 實作計畫（2026-11-30 擬定；沿用前例：Opus 5.5 子代理開發，天城驗收）

#### 現況（2026-11-30 讀碼確認）

- D12 已部分存在：`sync-core` 的 Push 計畫比對「上一個物件的收件者」與本機可信清單，不同即強制完整 checkpoint（`recipients_changed`）。但只在下一次 Push 才發生，狀態上看不出哪些專案還沒輪替。
- `verify_chain`：本機沒有信任點時直接接受（TOFU），註解標明 D13 的可信 checkpoint 指紋未實作。
- `keystore`：`add_device`（須核對指紋）、`revoke_device`、`create_recovery_key`；可信清單各機各自維護，沒有傳遞機制——A 新增裝置 D 後，B 不知道 D，B 下次 Push 會以不含 D 的收件者重發 checkpoint。
- D16：已撤銷簽署者的未接受版本回 `RevokedSigner`，沒有復原指令。
- D12 第二點「manifest 只列最近一份 checkpoint 及其後的增量」是否已實作，需子代理讀碼確認並回報。

#### 設計決定（記入 `DECISIONS.md` D20；天城擬定，待老爺確認）

1. 待輪替：`StatusReport` 加 `rotation`（`None`＝不需要；否則列出 `extra`＝最新物件有、可信清單沒有的 device_id，與 `missing`＝反之）。離線快取路徑不提供此欄（無法確認）。
2. `Service::rotation_overview()`：逐專案回報是否待輪替（連網）；`device_add`／`device_revoke` 本身不連網、行為不變，CLI 於輸出加一行提示執行輪替。
3. `Service::rotate(repos, allow_dirty, on_event)`：先取各專案狀態，只對待輪替者執行 `push_report`，沿用步驟 3 的批次結果型別與 `all_ok`；非待輪替者列為 `unchanged`。本機領先的 commit 會一併發布（計畫輸出明示）；被 D18 決定 7 擋住者如實為 `refused`。
4. 信任清單檔（`TrustBundle`）：
   - 內容：格式版本、簽署裝置公開資訊、建立時間、完整可信清單（devices／recovery／revoked 的公開資訊）、保管庫 URL、各專案 `{project_id, branches, tags, generation, manifest_digest, storage_head}`（取自本機 journal 信任點；沒有信任點的專案不列）。
   - 簽章：對 canonical bytes 以裝置 Ed25519 金鑰簽；沿用 `crypto` 既有的簽章與 canonical 序列化做法，不自創格式。
   - 匯出不連網；若有專案待輪替無從得知（不連網），由 CLI 提示先輪替再匯出。
5. 匯入規則：
   - 驗簽失敗、格式不符、本機不在清單 devices 內、簽署者在本機已撤銷 → 整份拒絕，不做任何寫入。
   - 簽署者不在本機可信清單：必須提供簽署者指紋並比對通過（新裝置加入）。
   - 簽署者已在本機可信清單：可不提供指紋（既有裝置更新）。
   - 套用為整份取代，但：本機已撤銷者維持撤銷（不恢復）；清單把本機列為撤銷時拒絕。
   - 保管庫 URL：本機未設定時寫入（經 `validate_remote_url`）；已設定且不同時拒絕。
   - 錨點：寫入 journal 新表（schema v4，不以 `projects` 為外鍵，專案尚未登記也可保存）；同一專案已有錨點時只許前進（generation 較大），倒退拒絕。
6. 錨點檢查：`verify_chain` 在「沒有信任點」分支，若該專案有錨點——目前 manifest 的 generation 小於錨點 → 拒絕（回滾）；等於 → digest 必須相同；大於 → 自錨點的 storage head 起逐代驗證（沿用既有鏈驗證邏輯），錨點處 digest 不符或鏈不連續即拒絕。錨點的 storage head 不在目前 storage 歷史內亦拒絕。沒有錨點維持 TOFU，`Fetched`／`PullOutcome` 不改，另由 `Service` 提供可查詢「此專案首次信任是否經錨點」的方式（journal 記一欄即可）。
7. 還原：`Service::restore` 對有錨點且錨點帶 allowlist 的專案，以錨點的 branches／tags 登記（仍與 manifest 取聯集，D18 決定 9）。
8. 已撤銷簽署者：
   - `Engine::inspect_revoked()`：不寫任何狀態（不寫 ref、信任點、快取、操作紀錄）；回傳自信任點起各版本的 `{generation, digest, signer, 是否已撤銷}` 與最新版本的 `target_refs`。
   - `Engine::accept_revoked(digest)`：digest 必須是鏈上某一版本的完整 digest；寫入 journal「已接受例外」（project_id、generation、digest）並記一筆操作紀錄；之後 `open_manifest_at` 對已撤銷簽署者的版本，除信任點外另承認「generation ≤ 例外的 generation 且位於通往該 digest 的鏈上」者。例外之後由已撤銷裝置簽署的版本仍回 `RevokedSigner`。
   - 接受後不自動 Pull；使用者照常 Fetch／Pull。之後的 Push 因收件者不同會發布完整 checkpoint（既有行為）。
9. CLI：`device rotate [--plan] [--allow-dirty] [--repo]...`、`device trust-export --out <file>`、`device trust-import --file <file> [--fingerprint <fp>]`、`revoked inspect <repo>`、`revoked accept <repo> --digest <digest>`；`status` 文字與 JSON 加待輪替資訊（不待輪替時既有輸出不變，JSON 只多一個欄位）。
10. 新裝置尚未被輪替而無法解密時，`Service` 層把解密失敗（無相符金鑰）轉成明確訊息：「此專案尚未加密給本機；請在已配對的裝置上執行輪替」。判定以錯誤型別為準，不比對字串。

#### 子步驟

- 4a 測試（每類至少一項；可與實作並行，但最後須以突變檢查證明有效）：
  1. 新增裝置後 A 的 status 顯示待輪替（`missing` 含新裝置）；輪替後消失；新裝置可還原且兩端 SHA 一致；輪替前新裝置得到明確的「尚未加密給本機」訊息。
  2. 撤銷後 status 顯示 `extra` 含被撤銷裝置；輪替後被撤銷裝置解不開新 manifest 與新物件；未輪替的專案持續顯示待輪替。
  3. `rotate` 多專案：一個可輪替、一個本機落後而受阻、一個不需輪替 → 逐項結果正確、`all_ok` 為假。
  4. 信任清單檔：匯出→新裝置以正確指紋匯入成功；指紋錯誤、簽章被改一個位元、內容被改、本機不在清單、簽署者已被本機撤銷 → 皆拒絕且 keystore、journal、config 無任何變動。
  5. 既有裝置更新：A 新增 D 並匯出，B（已信任 A）不需指紋匯入後可信清單含 D；之後 B 的 Push 不會把 D 排除（收件者集合與 A 相同、不觸發多餘 checkpoint）。
  6. 單向規則：B 已撤銷 C，匯入一份仍列 C 為裝置的舊清單 → C 仍為撤銷；清單把本機列為撤銷 → 拒絕。
  7. 錨點：新裝置匯入後還原成功且標記為「經錨點」；保管庫被回滾到錨點之前 → 拒絕；錨點 generation 處換成另一份合法簽章但 digest 不同的 manifest → 拒絕；沒有錨點時維持 TOFU 且標記為未經錨點。
  8. 錨點只許前進；URL 與已設定者不同時拒絕。
  9. `inspect_revoked`：列出正確的 generation／signer；呼叫前後 ref、信任點、快取、操作紀錄完全相同。
  10. `accept_revoked`：接受至某版本後 Fetch 成功到該版本；已撤銷裝置在其後再發布的版本仍被拒；digest 不在鏈上或非完整 digest → 拒絕；接受動作留下操作紀錄。
  11. journal：v3→v4 升級保留資料；錨點與例外的讀寫。
  12. CLI：上列五個指令的端到端各一；`status` JSON 待輪替欄位；不待輪替時既有輸出不變。
- 4b `journal`：schema v4（錨點表、已接受例外表、首次信任是否經錨點）。
- 4c `crypto`／`keystore`：`TrustBundle` 的建立、簽章、驗證與套用。
- 4d `sync-core`：`rotation`、錨點檢查、`inspect_revoked`、`accept_revoked`。
- 4e `app-service`／`cli`：服務方法、DTO、指令、明確的解密失敗訊息。
- 4f 驗證：fmt、clippy（`-D warnings`）、`cargo test --workspace`；突變檢查（匯入不驗簽、不比對指紋、允許恢復已撤銷裝置、錨點檢查拿掉、錨點 digest 不比對、`accept_revoked` 不限 generation 上限、`inspect_revoked` 寫入信任點、輪替對不需輪替者也發布、待輪替判定恆為否），每項須被測試抓到並核對失敗原因與突變相符，還原後全綠。
- 4g 文件：`TASKS.md`（S03、S04、S01 相關列與 D12／D13／D16 狀態）、`ARCHITECTURE.md`、crate 檔頭註解；D12 第二點的實作現況如實寫明。

#### 邊界

- 既有 158 項測試不得刪除或放寬；預期只有 journal 的 schema 版本斷言需改，其餘改動逐項說明。
- 既有指令的輸出與 exit code 不變（`status` JSON 多一欄、待輪替時文字多一行除外）。
- 信任清單檔不得含任何私鑰或復原金鑰祕密；測試須斷言檔案內容不含本機私鑰材料。
- 只用合成資料與本機 bare storage；不連網、不 commit、不 push、不改 git config、不動 `poc/`、外層 `.review-*`、`.amagi/`、`DECISIONS.md`。

### 步驟結果（續三）

- 2026-12-01 **步驟 4 完成（D12、D13、D16 後續；D20 仍待老爺確認）**
  - 經過：Opus 5.5 子代理於 2026-11-30 寫完實作、測試與文件後被停止，未跑突變檢查、未交回報告。天城 2026-12-01 查核殘留狀態後接手驗收，未再改動產品碼。
  - 做了什麼（對照計畫設計決定 1–10，全部有對應實作）：
    - `journal`：schema v4（錨點表、已接受例外表、首次信任是否經錨點）；`anchor`／`check_anchors`／`record_anchors`／`record_first_trust`／`first_trust_via_anchor`／`accept_revoked`／`is_revoked_accepted`。
    - `crypto`：新增 `trust.rs`（`TrustBundlePayload`、`seal_trust_bundle`、`open_trust_bundle`；簽章範圍為網域前綴＋payload 原始位元組，拒絕未知欄位，上限 1 MiB）；`stream.rs` 區分 `NotARecipient`。
    - `keystore`：`sign_trust_bundle`、`plan_trust_import`（只計算不寫入）、`apply_trust`。
    - `sync-core`：`StatusReport.rotation`；`verify_chain` 無信任點時經錨點（`verify_from_anchor`、`walk_chain`）；`inspect_revoked`、`accept_revoked`、`revoked_walk`；`SyncError::AnchorRejected`。
    - `app-service`：`rotation_overview`、`rotate`、`trust_export`、`trust_import`、`trust_origin`、`revoked_inspect`、`revoked_accept`；`ServiceError::NotRecipient`；DTO。
    - `cli`：`device rotate`、`device trust-export`、`device trust-import`、`revoked inspect`、`revoked accept`；`status` 加待輪替資訊。
    - 文件：`TASKS.md`（S01／S03／S04 列、「M2 步驟 4」表）、`ARCHITECTURE.md`「裝置生命週期」；D12 第二點讀碼確認已實作並寫明依據。
  - 改了哪些檔：`crates/{journal,crypto,keystore,sync-core,app-service,cli}/src`；新增 `crates/crypto/src/trust.rs`、`crates/sync-core/tests/lifecycle.rs`（5 項）、`crates/app-service/tests/lifecycle.rs`（6 項）；既有測試檔追加 journal 3 項、keystore 2 項、crypto 2 項、cli 2 項；`TASKS.md`、`ARCHITECTURE.md`。
  - 既有測試改動（比對子代理步驟 4 前備份）：僅 `journal/tests/journal.rs` 的 schema 版本斷言 3→4（6 行）；其餘既有測試無刪改。
  - 驗證（天城 2026-12-01 獨立重跑）：
    - `cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0。
    - `cargo test --workspace`：179 通過、0 失敗（步驟 3 基準 158，新增 21）；突變檢查前後各跑一次，結果相同。CLI 測試另單獨重跑一次通過（子代理 11-30 17:47 的 `full1.txt` 曾記錄 CLI 測試失敗，其時檔案仍在修改中；現況無法重現）。
    - 突變檢查 10 項（子代理留下的腳本，天城執行；每項改後自動以原內容還原並比對）全部被抓到，失敗原因與突變相符：
      - m1 匯入不驗簽 → crypto `d20_trust_bundle_tamper_*`（未回 `BadSignature`）、app-service `d20_trust_import_*`（「簽章改一個位元」匯入成功）。
      - m2 不比對指紋 → keystore（未回 `FingerprintMismatch`）、app-service（「指紋錯誤」匯入成功）。
      - m3 恢復已撤銷裝置 → keystore（被撤銷者回到 devices）、app-service（device_id 重複）。
      - m4 拿掉錨點檢查 → sync-core `d20_anchor_is_enforced_on_first_trust`（回滾後仍 `Initialized`）。
      - m5 錨點同代不比 digest → 同上測試另一斷言。
      - m6 `accept_revoked` 不限上限 → `d20_accept_revoked_*`（接受 2 代，預期 1 代）。
      - m7 `inspect_revoked` 寫信任點 → `d20_inspect_revoked_*`（前後快照不同）。
      - m8 輪替不分需要與否 → `d20_rotate_*`（Succeeded，預期 Unchanged）。
      - m9 待輪替恆為否 → `d20_added_device_*`（`rotation` 為 None）。
      - m10 不區分未加密給本機 → `d20_service_new_device_*`（回一般失敗，預期 `NotRecipient`）。
  - 已知限制與待審重點（天城讀碼所見，交 Codex 審查時列為重點）：
    - 匯入為整份取代且不比較建立時間：已信任的簽署者的**舊**清單檔重放，會把本機之後才加入的裝置移出可信清單（不會恢復已撤銷者）。
    - 匯入的三項寫入（錨點、保管庫 URL、可信清單）非原子，中途失敗未以故障注入測試。
    - `verify_from_anchor` 以錯誤訊息前綴（「錨點的 manifest」）辨識錨點不符，屬字串比對。
    - 沒有匯入清單檔的新裝置仍為 TOFU（只標記、不阻擋）；已有信任點的裝置不再檢查較新的錨點。
    - 不提供「捨棄已撤銷裝置的版本」；信任清單檔由使用者自行搬移。
  - 未做：未 commit、未 push；D20 尚待老爺確認；交叉審查待步驟 5 完成後一併進行（M2 計畫約定）。

### 老爺裁決（2026-12-01）：先求最基本可用，不要做複雜

- 老爺原話：「不能直接做到完再來測嗎」「先不用太複雜 最基本需求先能達到就好」。
- 天城據此調整（天城的解讀，老爺可更正）：
  - 目標改為「最小可用桌面版」：開得起來的視窗、專案清單與狀態、單專案 Fetch／Pull／Push、全部 Push／Pull。
  - 步驟 5 只做保管庫 Private 驗證（S09，安全底線）；容量估算、storage 完整性檢查延後。
  - B 段先做步驟 6、7 的最小版；步驟 8–11（精靈、安全頁、紀錄頁、安裝程式）延後，期間以 CLI 補足（裝置配對、新增專案等）。
  - 中途不再逐步停下請示；天城連續施工，做到可試用再請老爺測。commit／push 仍須老爺確認。

### 步驟 5（縮減版）實作計畫：保管庫 Private 驗證（S09）

- 規則（D17 已核可的做法，取最簡）：
  1. 保管庫 URL 為本機路徑（測試用 bare repo）→ `Local`，不適用、放行。
  2. GitHub URL（`https://github.com/<o>/<r>[.git]`、`git@github.com:<o>/<r>[.git]`、`ssh://git@github.com/<o>/<r>[.git]`）→ 未登入 GET `https://api.github.com/repos/<o>/<r>`：
     - 200 且 `private == false` → `Public`，禁止發布。
     - 404 → 再以既有 Git 認證 `ls-remote` 成功 → `Private`，放行；失敗 → `Unconfirmed`，禁止發布。
     - 其他（逾時、限流、5xx、格式異常）→ `Unconfirmed`，禁止發布。
  3. 其他遠端主機 → `Unconfirmed`，禁止發布（v1 只支援 GitHub Private）。
- 位置：`app-service`。`Service::storage_visibility()` 回報結果；`push`／`push_report`／`batch_run(push)`／`rotate` 在發布前檢查一次（整批只查一次），不通過回 `ServiceError::StorageNotPrivate`（新變體），不呼叫引擎。Fetch／Pull／status 不檢查。
- 不做快取、不做 TTL、不需 GitHub token；請求不帶任何認證或使用者資訊。
- 可測性：HTTP 探測抽成 trait，`Service` 可注入假探測；測試不得連外網。
- CLI：`storage check` 顯示結果；Push 被擋時 exit 1 並說明原因。
- 測試：URL 解析表；Public／404＋ls-remote 成功／404＋ls-remote 失敗／逾時／非 GitHub 主機／本機路徑 各一；Push、batch、rotate 被擋時 storage head 不變；既有 179 項不退化。
- 突變：Public 也放行、Unconfirmed 也放行、rotate 不檢查——皆須被抓到。

### 老爺裁決（2026-12-01，續）：主要目的

- 老爺原話：「可以讓我像跟以往推上git 回家 公司都能繼續先前的工作為主要目的」。
- 天城據此定優先序（天城的解讀）：
  1. 步驟 5 縮減版（Private 驗證）——施工中（子代理）。
  2. 兩台電腦實機走通「公司 Push → 家裡 Pull → 家裡 Push → 公司 Pull」（即 M1 步驟 9，CLI 即可）；需老爺提供個人 GitHub Private repo 作保管庫（待決 #5）。
  3. 最小桌面視窗（專案清單、狀態、Push／Pull 按鈕）；其餘畫面延後。
- 多分支批次、裝置生命週期等已完成者保留，不再擴充。

### 保管庫測試 repo（2026-12-01，待決 #5 結案）

- 老爺提供個人 Private repo：`https://github.com/Racious/amagi-sync-store.git`。
- 天城唯讀確認（未寫入）：未登入 GitHub API 回 404、未登入網頁回 404、以本機 Git 認證 `ls-remote` exit 0 且無任何 ref（空 repo）→ 符合 D17「存在且非公開」。
- 尚未登記為保管庫、尚未寫入任何內容；首次寫入前須出示步驟並待老爺確認，且先用合成專案。

### 步驟結果（續四）

- 2026-12-01 **步驟 5（縮減版）完成：保管庫 Private 驗證（S09）**
  - 做了什麼：Opus 5.5 子代理實作，天城驗收。`app-service` 新增 `visibility.rs`（`StorageVisibility`、`classify_storage_url`、`VisibilityProbe`、`GitHubApiProbe`）、`Service::storage_visibility`／`with_probe`、`ServiceError::StorageNotPrivate`；`push`／`push_report`／`batch_run(push)`／`rotate` 取鎖後、呼叫引擎前檢查一次。`storage-git` 新增 `check_remote_access()`（ls-remote）。CLI 新增 `storage check`，Push 類被擋 exit 1。新依賴 `ureq 2`（rustls）。
  - 改了哪些檔：`Cargo.toml`、`Cargo.lock`、`crates/app-service/{Cargo.toml,src/lib.rs,src/dto.rs,src/visibility.rs,tests/visibility.rs}`、`crates/storage-git/src/lib.rs`、`crates/cli/{src/app.rs,tests/cli.rs}`、`TASKS.md`、`ARCHITECTURE.md`。
  - 驗證（天城獨立重跑）：fmt exit 0；clippy `-D warnings` exit 0；`cargo test --workspace` 195 通過、0 失敗（基準 179，新增 16）。
  - 突變（子代理執行並回報，天城未重跑）：Public 放行、Unconfirmed 放行、rotate 不檢查，三項皆被測試抓到。
  - 真實 GitHub 唯讀實測（天城，暫存資料目錄，未寫入遠端）：
    - `https://github.com/Racious/amagi-sync-store.git` → 「Private（允許發布）」exit 0；檢查後 `ls-remote` 仍為 0 個 ref。
    - 對照公開 repo `rust-lang/rust` → 「公開（禁止發布）」exit 1。
  - 子代理回報的偏離：ls-remote 放在 `storage-git`；API 回 200 且 private 為真或 3xx 一律 `Unconfirmed`；`storage check` 不允許時 exit 1；CLI 被擋測試用非 GitHub 主機（子程序無法注入假探測）。天城判斷皆合理。
  - 未解風險：
    - **間歇失敗**：子代理 5 次全套中 2 次各失敗 1 項（`t07_batch_pull_*` 前置 restore；`s09_public_blocks_*` 前置 Push 回「發布結果未知」），重跑通過，根因未查明，疑為並行負載下 Windows 檔案存取。天城本次 1 次全套未重現。昨日步驟 4 的 `full1.txt` CLI 失敗可能同源。須列為 Codex 審查重點並另行追查。
    - `Service::with_engine` 為公開 API，可繞過檢查；無快取，未登入 API 每小時 60 次限流；需 proxy 的環境會被擋；檢查與發布之間的時間差無法防範。
  - 未做：容量估算、storage 完整性檢查（依老爺裁決延後）；未 commit、未 push。

### 真實 GitHub 實機測試（2026-12-01；老爺核可「可以，開始測」；即 M1 步驟 9 的單機雙裝置部分）

- 環境：本機一台 Windows、兩個暫存資料目錄模擬裝置 A／B（各自金鑰、互相以指紋配對）；合成專案（3 個 commit）；保管庫 `https://github.com/Racious/amagi-sync-store.git`；CLI debug build（工作目錄未提交版本）。
- 結果（皆 exit 0）：
  - `storage check` → Private（允許發布）。
  - A Push → 「已發布第 1 代（完整 checkpoint），並已確認遠端可讀」。
  - B `restore` → HEAD `5cb89d3c…` 與 A 相同；3 個 commit 齊全；還原後的 repo 沒有任何 git remote。
  - B 提交＋Push（第 2 代）→ A status `Behind(1)` → A Pull fast-forward 到 `11595365…`，兩端 HEAD 相同、A 工作區乾淨。
  - A 提交＋Push（第 3 代）→ B Pull fast-forward 到 `317c0e47…`，兩端 HEAD 相同。
- 保管庫檢查（另行 clone 檢視）：3 個 commit（作者 `amagi-sync <sync@amagi.invalid>`、訊息 `amagi-sync: publish`）；檔案只有 `projects/<uuid>/manifest.age` 與 3 個 `objects/*.age`，檔頭皆為 `age-encryption.org/v1`；全歷史搜尋合成標記字串、檔名、commit 訊息、`refs/heads`、私鑰標記皆 0 筆。
- 觀察：A、B 工作區檔案逐位元組比對只差換行（A 為手寫 LF、B 由 Git 依 `core.autocrlf` 簽出為 CRLF）；commit 內容與 HEAD 完全相同，屬 Git 設定行為，非同步差異。
- 未涵蓋：真正的第二台電腦（不同機器、不同 Git 登入）；release build；公司網路／proxy；大型專案；斷線中途。
- 殘留：保管庫內留有此合成專案的密文（專案 `3a32593f-…`）；暫存目錄 `scratchpad/real-e2e` 含測試金鑰。

### 交叉審查 r1（2026-12-01）

- 交辦單／報告／評估：`.amagi/reports/2026-12-01-m2-engine-r1-{brief,review,resolution}.md`。
- Codex 結論：R1 高、R2–R4 中，皆有隔離合成反例；間歇失敗未能歸因。天城全數採納、無異議。
- 老爺裁決（2026-12-01）：「依建議修正」——R1 錨點納入從未發布判斷；R2 `storage_add` 冪等；R3 方案甲（CAS 前後重查 checkout 狀態）；R4 匯入改為新增合併＋撤銷聯集（D20 設計調整）；保留 Git 失敗診斷；更正 TASKS.md。

### 步驟結果（續五）：交叉審查 r1 修正

- 2026-12-07 **R1–R4 修正驗收完成**
  - 做了什麼：子代理 2026-12-01 施工後工作階段中斷、未交回報告；天城 2026-12-02 查核無殘留突變，2026-12-07 逐項讀碼並獨立驗證。修正位置、回歸測試與突變結果見 `.amagi/reports/2026-12-01-m2-engine-r1-resolution.md`「修正與驗證證據」。
  - 改了哪些檔：`crates/{sync-core,keystore,journal,storage-git,git-adapter,app-service,cli}` 的 src 與 tests；`TASKS.md`、`ARCHITECTURE.md`、`DECISIONS.md`。
  - 驗證：fmt exit 0；clippy `-D warnings` exit 0；`cargo test --workspace` 203 通過、0 失敗（新增 8 項 `m2r1_*`）；五處突變（R1、R2、R3 前、R3 後、R4）皆被對應回歸測試抓到，還原後全綠。
  - 既有測試改動：僅 `storage.rs` 一處斷言改為要求帶診斷（更嚴格）。

### after-task-review（2026-12-07，M2 A 段）

- 專案內沒有 `.amagi/after-task-review.md` 通用清單（全域工作流提及）；本次以下列自問代替，未自行建立該檔。
- 需求是否達成：A 段步驟 1–5 完成（步驟 5 依老爺裁決縮減）；主要目的「公司 Push、回家 Pull」已在真實 GitHub 以單機雙資料目錄走通。
- 證據是否客觀：fmt／clippy／test 皆天城親跑；步驟 4 與 r1 修正的突變由天城執行；步驟 2、3、5 的突變僅子代理陳述。
- 未解風險：間歇測試失敗根因未明；真正的第二台電腦未測；D20 整體設計未經老爺確認；待決 #7、#8。
- 流程檢討：
  - 子代理三度在工作階段結束時中斷（步驟 4、r1 修正），每次都得重新查核；長時間任務應拆小，並讓子代理邊做邊把進度寫到暫存檔。
  - 步驟 4 範圍由天城擴增而未先說明代價，導致老爺對進度的預期落空。
  - 未提交成果累積到約六千行才送審，審查與中斷風險都被放大；之後每步完成即送審提交。
- 歸檔：M2 工作線尚有 B 段未做，屬未結案，依規則保留於本檔，不搬移。

### 步驟結果（續六）：跨機實測第 1 步（公司電腦正式初始化）

- 2026-12-07 **公司電腦正式身分建立**（老爺指示「好，執行第 1 步」；本機為公司電腦）
  - 做了什麼：以 HEAD `956a6b5` 重建 release 執行檔；在預設資料目錄 `%LOCALAPPDATA%\AmagiSync`（原不存在）執行 `init`；`storage add` 指向 `amagi-sync-store`；`storage check` 回「Private（允許發布）」；`device export` 匯出裝置檔。
  - 結果：裝置 ID `56b0dc22-c47d-44ea-8a7f-9e702002b28d`；指紋 `1DED-C304-FB3C-3BF3-691C-0A19-1A19-A619`；各指令 exit 0。
  - 改了哪些檔：repo 內無追蹤檔變更。新增未追蹤且本機排除（`.git/info/exclude` 加 `/pairing/`）的 `pairing/company-device.json`（僅公鑰，無 BOM）與 `pairing/家中電腦步驟.md`。
  - 更正：保管庫現有三代密文只加密給暫存目錄的兩把模擬金鑰，家中電腦無法解開；須先由公司電腦加入家中裝置並重新 Push。
  - 未完項：第 2 步（家中：建置、init、加入公司裝置、匯出家中裝置檔）待老爺回家操作；第 3 步（公司：加入家中裝置、Push 合成專案）；第 4 步（家中：restore）。尚未在本機登記任何專案。
  - 步驟檔驗證：以暫存資料目錄模擬家中電腦，`device export | Out-File -Encoding ascii` 的檔案可被 `device add` 讀入（exit 0）；指紋錯一碼被拒（exit 3）。
  - 未涵蓋：家中電腦的 clone、建置與 Git 登入（真實第二台機器）尚未實測。

### B 段最小桌面視窗：企劃與步驟（2026-12-07，老爺指示「開始做視窗」）

- 範圍（依老爺「最基本需求先能達到就好」）：單一視窗——專案清單、各專案狀態、重新整理、Push、Pull、以路徑加入既有專案；本機身分與保管庫只讀顯示。
- 不做（延後）：首次啟動精靈、裝置配對、restore、批次、紀錄、分歧引導、偏移計、深色主題、多語系、系統匣。這些仍用 CLI。
- 技術決定：
  - `desktop/`（Vue 3＋TypeScript＋Vite）與 `desktop/src-tauri/`（Tauri 2），以 path 依賴 `amagi-app-service`，只呼叫 `Service` 與既有 DTO。
  - `desktop/src-tauri` **不納入主 workspace**（`exclude`）：Tauri 編譯需先有前端產物，納入會使 `cargo test --workspace` 與家中只建 CLI 的流程依賴 Node；代價是另一份 `Cargo.lock` 與 target。
  - Tauri CLI 用 npm 開發依賴 `@tauri-apps/cli`（DECISIONS.md「套件」條款已同意安裝 tauri-cli 與前端依賴），不裝 cargo 版。
  - 不引入 Pinia、vue-i18n、任何 Tauri plugin（單畫面不需要）；偏離 PROJECT_PLAN 的 Pinia，待畫面增加時再加。
  - 安全：無 shell／fs／http plugin、capabilities 只給 `core:default`、設 CSP、不載入遠端內容；指令型別化、阻塞工作放背景執行緒。
  - 資料目錄與 CLI 相同（預設 `%LOCALAPPDATA%\AmagiSync`，可用 `AMAGI_SYNC_HOME` 覆寫），與 CLI 共用同一把鎖。
- 步驟：
  - B1：Tauri 後端與指令（`app_info`、`list_projects`、`project_status`、`project_add`、`push`、`pull`），指令邏輯抽成可測函式並以合成資料測試。
  - B2：Vue 前端單畫面。
  - B3：建置並實機驗證（合成專案＋本機路徑保管庫；以 WebView2 遠端除錯埠驅動真實視窗，走 UI→指令→引擎）。
  - B4：fmt／clippy／test（主 workspace 與 desktop 各自）。
  - B5：文件更新、Codex 交叉審查、Commit 預覽。

### 步驟結果（續七）：B 段最小桌面視窗

- 2026-12-07 **B1 Tauri 後端與指令完成**
  - 做了什麼：新增 `desktop/src-tauri`（Tauri 2，排除於主 workspace）；`core.rs` 為指令邏輯（`app_info`、`list_projects`、`project_status`、`project_add`、`push`、`pull`），只呼叫 `Service` 並回傳既有 DTO；`lib.rs` 註冊 Tauri 指令並把工作放到阻塞執行緒；錯誤以 `ErrorKind`（busy／not_recipient／storage_not_private／invalid_input／failed）型別化。
  - 改了哪些檔：新增 `desktop/src-tauri/{Cargo.toml,build.rs,tauri.conf.json,capabilities/default.json,icons/*,src/{main,lib,core}.rs,tests/core.rs}`；修改根 `Cargo.toml`（exclude）、`.gitignore`。
  - 驗證：`cargo fmt`；`cargo clippy --all-targets -- -D warnings` 通過；`cargo test` 6 通過、0 失敗。
  - 過程中的失敗與修正：首次 6 項中 3 項失敗——(1) 測試直接下 Git 指令讀 bare 保管庫，被本機全域設定 `safe.bareRepository=explicit` 擋下（測試問題；改為隔離全域設定並以 `--git-dir` 明確指定）；(2) 測試假設服務層會拒絕非 Git 資料夾，實際不會。
  - 發現（既有行為，未改引擎）：`Service::project_add` 只記錄路徑，不檢查是否為 Git repo，CLI 亦同。視窗端在 `core::project_add` 加上「資料夾內須有 `.git`」的檢查；引擎層是否也該檢查，另列待辦。
- 2026-12-07 **B2 Vue 前端完成**
  - 做了什麼：`desktop/`（Vue 3＋TypeScript＋Vite）單一畫面——專案清單、狀態標籤、補充說明、Push／Pull、未提交變更的確認列、以路徑加入專案、未初始化與未設定保管庫的提示、底部顯示保管庫與本機指紋；同一時間只執行一個操作；文字只依型別化欄位產生。
  - 改了哪些檔：新增 `desktop/{package.json,package-lock.json,vite.config.ts,tsconfig.json,index.html,src/{main.ts,App.vue,api.ts,text.ts,style.css,vite-env.d.ts}}`。
  - 驗證：`npm install` 0 個已知弱點；`npm run build`（`vue-tsc --noEmit`＋`vite build`）exit 0。
- 2026-12-07 **B3 建置與實機驗證完成**
  - 做了什麼：`npx tauri build --no-bundle` 產出 `desktop/src-tauri/target/release/amagi-sync-desktop.exe`（約 14.6 MB）；以 `AMAGI_SYNC_HOME` 指向暫存資料目錄、`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port` 啟動真實視窗，Node 腳本經 CDP 實際點擊並另以 Git 指令核對保管庫與工作區。全程合成專案＋本機 bare 保管庫，未連網、未碰正式資料目錄。
  - 結果：第一輪 29 項全過。看截圖發現狀態列的指紋被截斷 → 修 `style.css`（指紋不縮、只截保管庫網址）並重建。
  - 重建後複驗：第一次在啟動階段失敗 3 項後中止——原因是驗證腳本的等待條件有競態（畫面未掛載即判定為閒置；當時背景有全套測試在跑、載入較慢），非視窗缺陷；修正等待條件後在全新環境重跑，29 項全過，截圖確認指紋完整顯示。
  - 未涵蓋：見 `TASKS.md`「M2 B 段：最小桌面視窗」的未涵蓋清單。
- 2026-12-07 **B4 主 workspace 驗證**
  - `cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0。
  - `cargo test --workspace`：第 1 次失敗 1 項（與 Tauri 建置同時進行，未保存輸出，項目不明）；第 2 次失敗 1 項（`d20_revoked_device_shows_extra_and_cannot_read_after_rotation`：Push 回 `PublishUnknown`「讀回確認失敗：ls-tree 失敗」）；第 3、4 次皆 203 通過、0 失敗。本次未改 `crates/` 任何程式，判定為既有偶發問題，不阻擋本次驗收，但在真實使用時可能表現為 Push 回報「結果未知」，應優先追查。
- 2026-12-07 **B5 文件與交辦**
  - 更新 `ARCHITECTURE.md` 模組表、`TASKS.md`（新增 B 段章節；補上 r1 修正段遺留的「驗證與突變檢查：〔待填〕」）。
  - 交辦單：`.amagi/reports/2026-12-07-m2-desktop-min-r1-brief.md`；待 Codex 審查，報告落點 `...-r1-review.md`。
  - 未完項：交叉審查、Commit 預覽；跨機實測第 2–4 步；`workflow-state.md` M2 工作線標題待更正（已 commit `956a6b5` 並推送）。

### 交叉審查 r1：B 段最小桌面視窗（2026-12-07）

- 等待：第一輪背景盯檔約 9.5 分鐘逾時後天城停下回報；老爺指示「希望之後能自己偵測，好的就繼續，不需要我提醒」。改為逾時即接力再等，第二輪偵測到報告（15:44 落檔）後直接接續。
- Codex 結論：R1（中）專案狀態與 Push 訊息忽略逐 ref 差異、R2（中）整體重新整理失敗時殘留舊狀態；未發現資料破壞或任意 shell 路徑。
- 天城評估：兩項皆採納（屬實、標準修法、無實質取捨），依工作流逕修；逐項評估見 `.amagi/reports/2026-12-07-m2-desktop-min-r1-resolution.md`。
- 待老爺裁決：視窗關閉時 Push 進行中的處理（維持現況並列限制／關閉時等待完成）。天城建議後者，排在家中實測之後。

### 步驟結果（續八）：交叉審查 r1 修正

- 2026-12-07 **R1、R2 修正完成**
  - 做了什麼：前端補齊逐 ref 型別；專案狀態改為彙總所有 ref；Push／Pull 訊息改收完整報告，有 ref 被擋時為「部分完成」並附逐項明細；重新整理開始即讓既有各列失效，失敗時各列顯示未能確認；未知錯誤種類歸為一般錯誤；實機腳本改為自足並納入 repo；新增前端測試。
  - 改了哪些檔：`desktop/src/{api.ts,text.ts,App.vue,style.css}`、新增 `desktop/src/text.test.ts`、`desktop/e2e/drive.mjs`；`desktop/{package.json,package-lock.json,tsconfig.json}`；`TASKS.md`。後端 `src-tauri` 未改。
  - 驗證：`npm test` 9 通過；`npm run build` exit 0；`src-tauri` `cargo fmt --check`、clippy `-D warnings`、`cargo test` 6 通過；重建 release 視窗後 `node e2e/drive.mjs` 46 項全過（含以真實引擎重現審查方的雙分支反例，與資料庫無效時的重新整理）。
  - 過程中的失敗：測試檔一處型別標註錯誤使 `vue-tsc` 失敗（測試本身通過），修正標註後 build 通過。
  - 未做：r2 複審；突變檢查；修正前的失敗未由天城另行重現（以審查方的函式實測為據）。

### after-task-review（2026-12-07，M2 B 段最小視窗）

- 專案內仍沒有 `.amagi/after-task-review.md`，以自問方式回顧，未建立該檔。
- 需求是否達成：最小視窗（清單、狀態、Push、Pull、加入專案）完成；init、配對、restore、輪替仍在 CLI，符合老爺收斂後的範圍。
- 證據是否客觀：前端 9 項、後端 6 項、實機 46 項皆天城親跑；主 workspace 203 項在本工作線內有 2 次全綠、2 次各失敗 1 項。
- 未解風險：引擎偶發失敗根因未明（真實使用時可能表現為 Push 回報「結果未知」）；視窗關閉策略未定；真實 GitHub、離線、分歧、待輪替的畫面未實機觸發；第二台電腦未測。
- 流程檢討：
  - 審查抓到的 R1 是天城只用單分支合成專案驗證所致；視窗會載入 CLI 登記的任何專案，驗證資料應涵蓋引擎支援的形態，而不是只涵蓋視窗自己能建立的形態。
  - 實機腳本一開始放在暫存目錄，審查方無法重跑；驗證腳本應一開始就放進 repo。
  - 等待審查報告時逾時一次就停下，讓老爺得回來提醒；已改為接力等待並記入記憶。
- 歸檔：M2 工作線尚有跨機實測與後續畫面，屬未結案，保留於本檔，不搬移。

### 步驟結果（續九）：提交、推送與老爺試按（2026-12-07）

- **提交與推送**（老爺「確認提交」「確認推送」）
  - `55542ca feat(desktop): 新增最小桌面視窗（專案清單、狀態、Push／Pull）`：32 檔（A27／M5），+10,225／−4；author あまぎ，無 Co-Authored-By。
  - `origin/main`：`956a6b5 → 55542ca`。
  - `pairing/家中電腦步驟.md` 的版本核對值已改為 `55542ca`（本機排除檔，不在 git 內，需以隨身碟等方式帶到另一台）。
- **試按用假專案**（老爺「準備一個假專案讓我試按，我這邊還有另台電腦」）
  - `D:\projects\agent\Amagi Sync\demo\amagi-demo-project`：合成內容（`README.md`、`hello.py`），commit `9145757`，分支 `main`，無 remote。
  - 尚未登記到正式資料目錄、尚未 Push 到保管庫。
- **未結：視窗缺「＋ 加入專案」**（進行中）
  - 老爺回報：開啟 `desktop\src-tauri\target\release\amagi-sync-desktop.exe` 後右上角只有「重新整理」。
  - 該按鈕只在 `app_info` 成功且 `initialized` 為真時顯示；只剩「重新整理」表示視窗停在載入中、讀取失敗（`fatal` 橫幅）或判定未初始化。
  - 天城查證：正式資料目錄已初始化、`device show` 正常；以獨立 `WEBVIEW2_USER_DATA_FOLDER` 另開實例讀同一資料目錄，按鈕、空清單提示、保管庫網址與指紋皆正常顯示——未能重現。
  - 待老爺：回報當時畫面中間與底部的文字（或截圖），並重開一次確認是否重現。若為偶發，需查首次啟動時 `app_info` 失敗或逾時的可能路徑；可考慮在載入失敗時也顯示錯誤與重試，而非只剩「重新整理」。
- **下一步**
  - 解決上項後，在視窗加入假專案並試按 Push。
  - 跨機實測第 2 步（另一台：clone、建置 CLI、init、加入公司裝置、匯出自身裝置檔）→ 第 3 步（公司：加入對方裝置、Push）→ 第 4 步（另一台：restore）。另一台若沒有 Rust／VS C++ 建置工具，改由公司電腦建好執行檔複製過去。

### 步驟結果（續十）：查明視窗缺「＋ 加入專案」（2026-12-08）

- 老爺截圖：視窗顯示「這台電腦尚未初始化」，資料目錄 `C:\Users\User\AppData\Local\AmagiSync`。
- 根因（已實證）：Claude 桌面版為 MSIX 封裝，天城的 Bash／PowerShell 工具在封裝環境內執行，寫入 `%LOCALAPPDATA%` 會被重新導向到 `C:\Users\User\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\AmagiSync`。12/07 的 `init`、`storage add` 全部落在該虛擬位置；老爺從一般終端機或檔案總管開的視窗看的是真實位置，該處沒有資料。
  - 證據：老爺終端機（封裝環境外）`Test-Path` 真實路徑 `config.json` → False、虛擬路徑 → True。
  - 12/07「另開實例未能重現」也因天城的實例同在封裝環境內，看到的是虛擬資料。
- 判定：非產品缺陷，是執行環境造成；程式未改。
- 待老爺核可：把虛擬位置的資料目錄複製到真實位置，以封裝環境外的 CLI 核對指紋 `1DED-C304-FB3C-3BF3-691C-0A19-1A19-A619` 與視窗顯示，確認後再處置虛擬副本。
- 2026-12-08 **複製到真實位置**（老爺「照方案複製」）
  - 老爺終端機（封裝環境外）`robocopy <虛擬位置> C:\Users\User\AppData\Local\AmagiSync /E /COPY:DAT /DCOPY:DAT`：目錄 15／檔案 23／154.6 k 全數複製，失敗 0。
  - 封裝環境外 `amagi-sync device show`：裝置 ID `56b0dc22-c47d-44ea-8a7f-9e702002b28d`、指紋 `1DED-C304-FB3C-3BF3-691C-0A19-1A19-A619`，與 12/07 相符（DPAPI 金鑰可解）。
  - 待：老爺重開視窗確認；之後將虛擬位置副本改名備份（不刪除）。
- 2026-12-08 **老爺重開視窗確認**：「＋ 加入專案」已出現（老爺回報「出現了」）。
- 2026-12-08 **虛擬副本改名備份**：老爺終端機 `Rename-Item` → `...\LocalCache\Local\AmagiSync.virtual-bak-20261208`；原名 `Test-Path` False、備份內 `config.json` True。未刪除。
- 結論：視窗缺按鈕一項結案（環境因素，程式未改）。往後操作正式資料目錄一律用老爺終端機（封裝環境外）執行。
- 下一步：在視窗加入假專案 `D:\projects\agent\Amagi Sync\demo\amagi-demo-project` 並試按 Push。
- 2026-12-08 **視窗加入假專案**：老爺截圖顯示 `amagi-demo-project`（main）已加入，狀態標籤「檢查中…」；底部保管庫 `amagi-sync-store`、指紋 `1DED-…-A619` 正確。
  - 天城查證：視窗程序（PID 37632）下已無 git 子程序（當時存在的 git 程序為 SourceTree 對公司 Gitea 的 fetch，與本工具無關）。
  - 封裝環境外 CLI `status --repo <假專案>`：已發布「尚未發布」、本機 `9145757…`、未提交變更「無」，數秒內完成、未被鎖擋住。
  - 待老爺：確認視窗狀態是否已更新；若仍停在「檢查中…」，則為視窗缺陷待查。
- 2026-12-08 **視窗首次真實 Push 成功**（公司電腦，老爺操作）
  - 視窗：狀態「已同步」，訊息「已發布第 1 代（完整版本），並已確認保管庫可讀」。
  - 封裝環境外 CLI `status`：已發布 `914575702a3c…`（第 1 代）＝本機，關係 Equal，無未提交變更。
  - 保管庫核對：遠端 `refs/heads/main` ＝ `f7d029f`（2026-12-08 13:41:16，`amagi-sync: publish`），與本機鏡像一致；本次新增 `projects/ffd0d2b0-…/{manifest.age, objects/ce19b59a….age}`；保管庫 6 個檔案皆以 `age-encryption.org/v1` 開頭，本專案密文內搜尋 `hello`／`amagi-demo`／`README` 皆 0 筆。
  - 保管庫另有 12/01 合成測試專案 `3a32593f-…`（已知，正式使用前應清除）。
  - 下一步：跨機實測第 2 步（另一台電腦依 `pairing/家中電腦步驟.md`）。
- 2026-12-08 **家中步驟文件更正**：`origin/main` 已是 `1c39c9d`（相對 `55542ca` 只改 `.amagi/workflow-state.md`），另一台 clone 會得到 `1c39c9d`；`pairing/家中電腦步驟.md` 版本核對值改為 `1c39c9d` 並註明程式與 `55542ca` 相同。（本機排除檔，不在 git 內）

### 跨機實測第 3–4 步：引導式實機驗證（2026-12-08 起，進行中）

- 老爺自另一台帶回 `C:\Users\User\Downloads\home-device.json`：device_id `60144f24-4b97-4443-8786-fa4c9f313684`，只含 age recipient 與 verify key（公鑰），ASCII 格式。另一台指紋待老爺另行提供（不得由檔案推算）。
- 基準（老爺終端機 c7）：可信裝置僅本機 `56b0dc22-…`（`1DED-…-A619`）；保管庫遠端 `main`＝`f7d029f`；假專案已發布第 1 代＝本機 `9145757`。
- 預期：`device add` 後假專案狀態為待輪替；Push 以相同 tip 發布第 2 代完整 checkpoint（`recipients_changed`），之後另一台可 restore。
- 2026-12-08 **步驟 1–2 通過**：老爺貼另一台 `device show`（使用者 `AwenRacious`，執行檔 `C:\Racious\projects\agents\Amagi-Sync\target\release\amagi-sync.exe`）：裝置 ID `60144f24-…` 與檔案一致，指紋 `7E04-5A47-CD4C-2B9C-45F9-D475-A9C2-1B90`。
  - 老爺終端機 c8 `device add … --fingerprint 7E04-…-1B90`：「已加入可信裝置 60144f24-…。下次 Push 會發布新的完整 checkpoint」＋輪替提示；`device list` 兩台（本機 `1DED-…`、另一台 `7E04-…`）。
- 2026-12-08 **步驟 3–4 通過**：老爺在視窗按 Push（回報「Push 好了」；依老爺意見省略重新整理與截圖）。
  - 老爺終端機 c9 `status`：已發布 `9145757…`（第 2 代）＝本機，Equal——未新增 commit 即發布第 2 代 checkpoint，符合 `recipients_changed` 設計。
  - 保管庫遠端 `main`＝`b1c2e9a`（17:37:02），與本機鏡像一致；變更 `M manifest.age`、`A objects/1a8b413f….age`，兩檔 age 標頭皆 2 個 X25519 收件者。
  - 老爺意見：配對來回太多、回家首次使用需等隔天。天城說明配對為每台一次性；建議家中電腦預先配對；另提「個人密語」模式供日後評估（未施工、未裁決）。
- 下一步：另一台 `restore --project-id ffd0d2b0-90d2-43e2-9525-42859e7c16ea`。
- 2026-12-08 **步驟 5 通過**：另一台 `restore --project-id ffd0d2b0-… --repo C:\Racious\projects\agents\amagi-demo-project` → 「已建立分支於 914575702a3c…」，與公司本機 `9145757` 一致。公司→另一台方向打通。
- 2026-12-08 **步驟 6（另一台→公司反方向）未做**：老爺表示指令逐步操作與除錯太耗時，卡住就得等隔天，裁示停止以指令驅動的測試。
  - 老爺回饋（產品層面，重要）：
    - 設定流程（init、配對、取回）全靠指令，步驟多、易卡住。
    - 家中首次使用需公司配合一次（每台裝置獨立金鑰的本質限制）。
    - restore 訊息「已建立分支於…」易誤會；視窗不能以 `--project-id` 登記既有 clone。
  - 待老爺裁決下一步方向（見本段後續）。

## 工作線：邀請碼加入新裝置＋信任名單自動同步（2026-12-09 起，進行中：步驟 1–10 完成，r1–r5 已修；老爺裁決不送 r6；已提交並推送 `6bfd35b`；跨機驗收未做）

### 背景與目標
- 老爺 12/08 回饋：配對需新舊兩台來回（交換裝置檔、核對指紋、舊裝置再 Push），全靠指令、卡住就要等隔天。
- 12/09 老爺裁示「做邀請碼」；問「每一台都能給邀請碼嗎」時查出三台以上的缺口，裁示「一起做，重新規劃」。
- 目標
  - 任一已加入的裝置在視窗按「邀請新電腦」得到一組邀請碼；新電腦在視窗輸入保管庫網址＋邀請碼即加入，當天可取回專案；不需回傳任何東西、不打指令。
  - 裝置增減（邀請、撤銷）自動傳到其他已加入的裝置，不需手動匯出／匯入信任清單。
  - 新電腦能在視窗看到保管庫裡自己解得開的專案（含名稱），逐一「取回」或「接上既有資料夾」。

### 現況分析
- 可重用
  - `DeviceSecret::generate／to_secret_string／from_secret_string`（crypto/keys.rs）。
  - `Service::rotate`（對待輪替專案發布完整 checkpoint）、`trust_export`（簽署信任清單＋錨點；須在輪替之後匯出）、`trust_import`、`restore`（依錨點 allowlist 登記）、`project_add_refs(..., project_id)`（既有 clone 接上同一專案）。
  - `KeyStore::plan_trust_import`：簽署者已在本機可信裝置時免指紋；合併規則為「新增合併＋撤銷聯集」，較舊的清單不會移除成員（M2 r1 R4）。
  - age 已帶 scrypt（Cargo.lock 有 `scrypt 0.11.0`），邀請碼加密不需新增相依套件。
- 缺口（皆已讀碼確認）
  - `KeyStore::init_device` 只能自行產生金鑰，缺「以給定祕密初始化」。
  - 保管庫路徑 allowlist（storage-git/path.rs）只允許 `projects/<uuid>/{manifest.age, objects/<32hex>.age}`；`prepare` 只能新增或覆寫、不能刪除；沒有列出路徑的介面。
  - `check_tree` 在 `fetch_head`（lib.rs:364）與 `prepare`（:496）都檢查整棵 tree：保管庫一旦出現新路徑，舊版程式連取得都會被擋。
  - 可信清單各機各存：`rotation_of`／`recipients_changed`（sync-core/lib.rs:1105、1473）以「最新物件收件者 ≠ 本機可信清單」判定，第三台不知情時 Push 會發布不含新裝置的 checkpoint，也不接受新裝置簽章。
  - `ManifestPayload` 沒有專案名稱；新電腦只能拿到 UUID。
  - 視窗只有清單、狀態、Push、Pull、加入既有專案。

### 設計

#### 一、信任名單自動同步
- **保管庫檔案**：每台裝置只寫自己的一份 `trust/<device_id>.age`
  - 內容＝該裝置簽署的信任清單（沿用 D20 TrustBundle；不帶專案錨點），再以 age 加密給其可信裝置與復原金鑰（保管庫只放密文）。
  - 各寫各的檔，不互相覆寫，沒有搶寫衝突。
- **匯入**（每次連網操作開始時，於服務層、建立引擎之前）
  - 取得保管庫 head，列出 `trust/*.age`；blob 與上次相同者略過（journal 記錄）。
  - 逐檔：解得開、檔名的 device_id 與簽署者相同、簽署者在本機可信裝置中 → 依既有合併規則匯入。反覆處理到沒有新變化為止（A 的清單帶入 B 後，B 的檔才被接受）。
  - 解不開、簽署者不可信或已撤銷、格式錯誤：略過並記錄，不讓當次操作失敗。
  - 有新增或撤銷時回報給呼叫端，視窗顯示通知。
- **發布**：匯入後，本機可信清單與自己那份檔案的內容不同（或尚無檔案）時，發布自己的檔。離線時延後到下次連網操作。
- **效果**：公司邀請筆電後，家裡下次同步自動認得筆電；家裡獨有的專案在下次 Push 自動輪替給筆電（既有 `recipients_changed` 行為）。

#### 二、邀請（既有裝置）`Service::invite`
1. 同步信任名單（上節）。
2. 產生新裝置金鑰，寫入本機 `pending-invite`（DPAPI 保護），加入本機可信清單。中途失敗時再按一次「邀請」會沿用同一把金鑰續做，不會留下多個孤兒裝置。
3. 輪替本機全部專案；逐專案回報結果（未提交變更、落後等被擋者如實列出，不中止）。
4. 匯出信任清單（含輪替後錨點）；與新裝置祕密、建立與到期時間組成邀請包，以邀請碼經 age scrypt 加密。
5. 單一 storage commit 發布 `invites/<invite-id>.age` 與自己的 `trust/<device_id>.age`。
6. 發布確認後刪除本機 `pending-invite` 的祕密（只留 invite-id、裝置 ID、到期時間供取消），回傳邀請碼（只顯示這一次）。
- **邀請碼**：Crockford base32；前段為 invite-id（定位檔案），後段 125 位元隨機祕密；分組顯示，輸入時忽略大小寫、空白、連字號並校正易混字元。
- **到期**：7 天，加入時檢查。
- **取消邀請**：撤銷該預先加入的裝置、刪除保管庫的邀請檔、更新自己的信任檔。

#### 三、加入（新電腦，尚未初始化）`Service::join(storage_url, code)`
1. 建資料目錄、偵測 Git、設定保管庫、取得 head，讀 `invites/<id>.age`，以邀請碼解密；檢查格式與到期。
2. 以包內祕密初始化金鑰（DPAPI）；匯入包內信任清單（簽署者指紋取自包內——邀請碼解得開即視為已驗證）與錨點。
3. 發布一筆 commit：刪除該邀請檔、寫入自己的 `trust/<device_id>.age`。
4. 回傳可取回的專案清單。
- 失敗可重試：邀請檔在第 3 步才刪除；第 2 步已完成時重試直接從第 3 步續做。

#### 四、專案探索與取回
- manifest 新增選填欄位 `project_name`（發布端 repo 資料夾名；舊 manifest 無此欄仍可讀）。
- `Service::available_projects()`：列出保管庫 `projects/*/manifest.age`，本機解得開且簽署者可信者 → {專案 ID、名稱、分支、代數、是否已登記}。
- 視窗逐專案：「取回到…」（`restore`）或「接上既有資料夾」（`project_add_refs` 帶同一 ID）。
- 邀請時已存在的專案有錨點；之後才出現的專案為首次信任（仍須由可信裝置簽署）。

#### 五、命令列與視窗
- CLI：`device invite`、`device invite-cancel`、`device join --url --code`、`project available`（測試與除錯用；視窗走同一服務層）。
- 視窗
  - 已初始化：標題列「邀請新電腦」→ 對話框顯示邀請碼（可複製）、到期時間、各專案輪替結果；未使用的邀請可「取消」。
  - 未初始化：「尚未初始化」畫面改為兩個入口——「這是第一台電腦（建立新的）」與「以邀請碼加入」（保管庫網址、邀請碼）。
  - 「可取回的專案」區塊：名稱、分支、取回／接上。
  - 信任名單有變動時顯示通知（新增或撤銷了哪台、由誰簽署）。
  - restore 訊息改為「已取回專案：main 位於 …（第 N 代）」。

### 取捨與風險（請老爺知悉）
- **自動信任**：任一已信任裝置加入的新裝置，其他裝置會自動接受，不再逐台人工核對指紋。任一台被入侵即可替攻擊者加裝置；緩解為視窗通知與可撤銷。前提是所有裝置都是老爺本人的。
- **撤銷不可逆且會傳播**：被入侵的裝置也能撤銷其他裝置（造成無法同步，需重新邀請）；不影響已取得資料的機密性。
- **新電腦金鑰在邀請端產生**：經邀請碼加密後傳遞，不是在新電腦上產生。
- **邀請包留在保管庫 Git 歷史**：邀請碼 125 位元不可暴力破解；邀請碼與 GitHub 存取權同時外洩才可取得該裝置金鑰。加入後請刪除抄下的邀請碼。
- **相容性**：保管庫出現 `trust/`、`invites/` 後，舊版程式（`1c39c9d` 以前）取得與發布都會被擋；所有裝置須更新到新版。
- **效能**：每次連網操作多一次信任同步；實測若明顯變慢，改為同一次操作重用已取得的 head。
- **保管庫內 12/01 合成測試專案**：應是以當時的測試金鑰加密（未驗證），現行裝置若解不開，探索時會略過；正式使用前仍應清除。

### 驗證計畫
- 單元
  - 邀請包：錯碼、竄改、過期、格式錯誤、版本不符皆拒；邀請碼正規化。
  - 路徑 allowlist：新增兩種路徑可過，既有拒絕清單全數仍拒；`prepare` 刪除、列出路徑。
  - 金鑰：以祕密初始化、已初始化時拒絕覆蓋；pending-invite 續做。
  - manifest：有無 `project_name` 皆可開；舊格式位元組的 digest 不變。
- 整合（本機 bare 保管庫、多個資料目錄模擬多台）
  - A 邀請 → B 加入 → B 取回與 A 一致 → B Push → A Pull（雙向）。
  - 三台：A 邀請 C 之後，B 不做任何手動動作即認得 C；B 之後 Push 的收件者含 C；C 能讀 B 的專案；C 發布的版本 B 接受。
  - 撤銷傳播：A 撤銷 C 後，B 下次同步不再加密給 C、不接受 C 的新版本。
  - 惡意與異常：非可信簽署者的信任檔、檔名與簽署者不符、舊清單重放、已撤銷裝置的信任檔、解不開的檔——皆略過且不影響操作。
  - 邀請碼重複使用被拒（檔已刪）；取消後的邀請碼無法加入；邀請中途失敗後續做不產生第二個裝置。
- 突變檢查：不驗到期、不刪邀請檔、信任檔不驗簽、不比對檔名與簽署者、接受不可信簽署者、輪替前匯出錨點、匯入後不發布自己的檔——每項須被測試抓到。
- 視窗：前端測試；`desktop/e2e/drive.mjs` 擴充「邀請」「以邀請碼加入」「取回／接上」「通知」四段。
- 全套：主 workspace fmt／clippy／test；desktop `npm test`、`npm run build`、src-tauri `cargo test`。
- 實機：公司電腦邀請 → 另一台以全新資料目錄加入並取回假專案 → 雙向 Push／Pull（補 12/08 未做的反方向）；操作正式資料目錄一律在封裝環境外執行。
- 交叉審查：Codex（設計與實作各一輪，或依規模合併）。

### 步驟（核可後逐步執行，每步留證據）
1. crypto：邀請包封裝／解封、邀請碼；manifest 選填 `project_name`。
2. keystore：以祕密初始化、pending-invite 保存。
3. storage-git：允許 `invites/`、`trust/` 路徑；`prepare` 支援刪除；列出路徑。
4. journal：schema v5（信任檔已處理紀錄、待發布旗標）。
5. app-service：信任名單同步（匯入＋發布），掛到所有連網操作之前。
6. app-service：`invite`、`invite_cancel`、`join`。
7. app-service＋sync-core：Push 寫入 `project_name`；`available_projects`。
8. CLI：四個子命令＋輸出。
9. 視窗後端指令與 DTO。
10. 視窗前端：邀請對話框、加入表單、可取回專案、通知；restore 訊息措辭。
11. 全套驗證、突變檢查；更新 ARCHITECTURE.md、TASKS.md、決策紀錄（D21）。
12. Codex 交叉審查 → 逐項評估 → 修正。
13. Commit 預覽 → 提交、推送（待老爺確認）。
14. 實機跨機驗收（另一台）。
- 預估：3 個工作天左右（原邀請碼單項 1.5–2 天，加上信任同步與專案探索）。

### 步驟結果

- 2026-12-09 老爺核可企劃 v2（「那動工吧」）；四項裁決依天城建議（邀請包放保管庫、7 天到期、視窗提供取消邀請、全部裝置更新新版），信任名單自動同步納入本次範圍。以 Fable 5.2 施工。
- 2026-12-09 **步驟 1 完成：crypto 邀請碼、邀請包、manifest 專案名稱**
  - 做了什麼
    - 新增 `crates/crypto/src/invite.rs`：`InviteCode`（120 位元隨機祕密，Crockford base32 24 字＋1 檢查字元，5 組 5 字；輸入忽略大小寫、空白、連字號並校正 O／I／L）、`invite_id()`（由邀請碼經 SHA-256 導出的 32 hex，作為保管庫檔名）、`seal_invite`／`open_invite`（age scrypt，工作因子固定 2^15、解密上限 2^18；到期由呼叫端給現在時間檢查；內含信任清單不在此驗簽）。
    - `ManifestPayload` 新增選填 `project_name`（無值時不序列化；非空、≤200 字元、不含控制字元）；`is_display_name` 對外匯出。
    - `CryptoError` 新增 `BadInviteCode`、`BadInvite`、`InviteExpired`。
    - 與企劃的差異：邀請碼由 125 位元改為 120 位元＋檢查字元（總長仍 25 字）；invite id 不另放進邀請碼，改由邀請碼導出，使用者只需輸入一組 25 字。
  - 改了哪些檔：新增 `crates/crypto/src/invite.rs`；修改 `crates/crypto/src/{lib.rs,manifest.rs}`、`crates/crypto/tests/crypto.rs`、`crates/sync-core/src/lib.rs`（建構 payload 處先填 `project_name: None`，步驟 7 才帶入名稱）。
  - 驗證：`cargo test -p amagi-crypto` 21 通過／0 失敗（原 16＋新增 5：名稱選填與驗證、邀請碼格式與正規化、輸入錯誤與形狀、來回與到期、錯碼／竄改／格式）；`cargo clippy -p amagi-crypto -p amagi-sync-core --all-targets -- -D warnings` exit 0。
  - 過程中的失敗：`Zeroizing<[u8;15]>::as_ref()` 型別推斷有歧義致編譯失敗，改為切片；一次以 shell heredoc 附加測試時引號解析失敗，改以檔案附加。另發現先前以 Python 改檔會把工作區 CRLF 寫成 LF（autocrlf=true，提交內容不受影響），之後改用保留換行風格的工具。
  - 備註：age 的 scrypt 收件者／身分建立時會自行量測工作因子（各約 1 秒），邀請與加入各多約 1–2 秒；測試全套因此多約 15 秒。
- 2026-12-09 **步驟 2 完成：keystore 以祕密初始化、邀請紀錄**
  - 做了什麼
    - `KeyStore::init_device_from_secret`：新裝置以邀請包內的金鑰初始化；已有金鑰或可信清單一律拒絕、不覆蓋。`init_device` 改為呼叫它。
    - 新增 `crates/keystore/src/invites.rs`（`invites.dpapi`，DPAPI 加密）：`invite_begin`（沿用尚未發布的紀錄，否則產生新裝置金鑰與邀請碼；確保新裝置在可信清單）、`invite_confirm`（清除祕密與邀請碼）、`invite_remove`、`invites`。
    - 同一時間最多一筆未發布紀錄；未發布紀錄的裝置若已被本機撤銷，`invite_begin` 會丟棄該筆改建新的。
    - 新增錯誤 `KeyStoreError::UnknownInvite`。
  - 改了哪些檔：新增 `crates/keystore/src/invites.rs`；修改 `crates/keystore/src/lib.rs`、`crates/keystore/tests/keystore.rs`。
  - 驗證：`cargo test -p amagi-keystore` 11 通過／0 失敗（原 7＋新增 4）；`cargo clippy -p amagi-keystore --all-targets -- -D warnings` exit 0。
  - 設計補充（企劃未寫明，服務層步驟 5–6 實作）：邀請被使用後由邀請端在同步時發現邀請檔已不在保管庫而移除紀錄；邀請過期且邀請檔仍在 → 邀請端自動作廢（撤銷該裝置＋刪邀請檔）。此項屬自動撤銷，收尾時呈老爺確認。
- 2026-12-09 **步驟 3 完成：storage-git 新路徑、列出、刪除**
  - 做了什麼
    - allowlist 新增 `trust/<裝置 uuid>.age`、`invites/<32 hex>.age`；`StoragePath::{trust, invite, manifest_project_id, trust_device_id, invite_id}`。
    - `GitStorage::list(head)`：列出所有檔案與 blob ID（依路徑排序；blob 可判斷內容是否已處理過）。
    - `GitStorage::prepare_changes(base, files, remove)`：同一 commit 內寫入並刪除；刪除不存在的路徑不算錯；結果與 base 相同回 `StorageError::NoChange`（不產生空 commit）；同一路徑同時寫入與刪除回 `ConflictingChange`。既有 `prepare` 改為呼叫它（行為多一項：內容完全相同時回 `NoChange`）。
  - 改了哪些檔：`crates/storage-git/src/{lib.rs,path.rs}`、`crates/storage-git/tests/storage.rs`。
  - 驗證：`cargo test -p amagi-storage-git` 單元 3＋整合 19 全數通過（原 2＋16，新增 1＋3）；`cargo clippy -p amagi-storage-git --all-targets -- -D warnings` exit 0。
  - 過程中的失敗：刪除原用 `update-index --force-remove`，在 bare 鏡像回「this operation must be run in a work tree」；改用 `update-index --index-info` 的 mode 0 移除項目後通過。clippy 指出測試一處 `&[x.clone()]` 改為 `slice::from_ref`。
  - 已知影響：保管庫檔名會出現裝置 ID（隨機 UUID，不含機器名）；舊版程式遇到新路徑會拒絕整個保管庫，所有裝置須更新（企劃已列）。
- 2026-12-09 **步驟 4 完成：journal schema v5**
  - 做了什麼：新增三張表（皆為新表，不動既有資料）——`trust_files`（各裝置信任清單檔上次處理的 blob 與結果）、`trust_events`（信任變動通知：裝置加入／復原金鑰加入／撤銷／本機被列為撤銷／邀請已使用／逾期／取消）、`meta`（雜項設定值，供同步節流與加入流程續做使用）。API：`trust_file`、`record_trust_file`、`add_trust_event`、`trust_events`、`acknowledge_trust_events`、`meta`／`set_meta`／`delete_meta`。
  - 改了哪些檔：`crates/journal/src/lib.rs`、`crates/journal/tests/journal.rs`（版本號斷言 4→5，新增 4 項測試）。
  - 驗證：`cargo test -p amagi-journal` 22 通過／0 失敗（原 18＋新增 4，含 v4→v5 升級保留資料）；`cargo clippy -p amagi-journal --all-targets -- -D warnings` exit 0。
- 2026-12-09 **步驟 5 完成：服務層信任名單自動同步**
  - 做了什麼
    - 新增 `crates/app-service/src/trust_sync.rs`：`Service::trust_sync`（手動、強制、可發布）、`trust_sync_locked(force, may_publish)`、`trust_sync_quiet`（操作前自動同步，失敗不影響操作，原因留在 journal `meta`）、`trust_notices`／`trust_notices_ack`、`trust_sync_last_error`。
    - 流程：取得 head → 列出 `trust/*.age` → 以 blob 判斷是否處理過 → 解密、驗簽、檢查檔名＝簽署者、簽署者在本機可信裝置 → 依既有合併規則匯入，反覆到不動點 → 整理邀請（已使用移除紀錄、逾期作廢）→ 本機清單與自己已發布檔不同則發布。
    - 接線：Push／批次 Push／輪替／撤銷裝置＝強制同步且可發布；Pull／還原／批次 Pull·Fetch＝強制同步、只匯入；status／Fetch／批次計畫／輪替預告＝30 秒節流、只匯入。
    - 只有本機一台、且沒有待整理邀請時完全不連網、不發布。
  - 與企劃的差異（實作時裁定，收尾呈老爺）
    - **讀取類操作不發布本機信任檔**：原企劃寫「每次連網操作」都可能發布；實測會讓 status／Fetch／Pull 也檢查保管庫可見性並寫入保管庫，違反既有 S09 測試「讀取類動作不檢查、不發布」。改為只在發布類操作、撤銷裝置與手動同步時發布。
    - **唯讀查詢節流 30 秒**：避免視窗載入 N 個專案時多 N 次連線。
    - **`device_revoke` 之後立即嘗試發布**（離線或非 Private 時延後）：讓撤銷盡快傳播。
    - **「簽署者尚未受信任」不記錄為已處理**：之後可能因別的檔案而變可信，每次重新判斷；其餘略過原因以 blob 記錄，不重複回報。
  - 改了哪些檔：新增 `crates/app-service/src/trust_sync.rs`、`crates/app-service/tests/trust_sync.rs`；修改 `crates/app-service/src/lib.rs`、`crates/app-service/tests/visibility.rs`（新增 1 項）、`crates/app-service/tests/service.rs`（1 項既有測試調整，見下）。
  - 驗證
    - 新增 `tests/trust_sync.rs` 6 項全數通過：三台只配對兩組仍收斂且第三台能驗證未配對裝置簽署的版本；撤銷傳播、已撤銷簽署者的檔案不採用；亂碼／不認識的簽署者／檔名與簽署者不符／密文被改皆略過且一般操作照常（含對照組：同內容放在正確檔名即被採用）；讀取類只匯入不發布、節流與強制同步；單機不同步不發布；離線略過後恢復。
    - `tests/visibility.rs` 10 項通過（新增「未確認為 Private 時不發布信任檔」，含 Private 對照）。
    - `tests/lifecycle.rs` 9 項、`tests/service.rs` 7 項通過；單元 12 項通過。`cargo clippy -p amagi-app-service --all-targets -- -D warnings` exit 0；`cargo fmt --all -- --check` 通過。
  - 過程中的失敗
    - 第一版讓讀取類操作也發布，`s09_fetch_pull_status_and_plan_are_not_checked` 失敗（探測被呼叫 5 次，預期 0）→ 依上述差異改設計後通過，該測試未修改。
    - `t07_batch_result_follows_reality_when_state_changes_after_plan` 失敗（commit 數 4≠3）：B 的批次 Push 先發布了 B 的信任清單檔（預期的新行為），專案 Push 仍被拒。**調整既有測試**：在量測 commit 數前先讓 B `trust_sync()`，斷言維持「被拒的 Push 不發布任何東西」。此為既有測試的修改，交叉審查時列為重點。
  - 已知限制（寫入 D21）：信任為遞移——可信裝置加入的裝置會被其他裝置自動信任；若某裝置遭入侵後、被撤銷前加入了攻擊者裝置，撤銷該裝置不會一併撤銷它加入的裝置。通知紀錄保留「消息來源裝置」可供稽核。
- 2026-12-09 **步驟 6 完成：服務層邀請、取消、加入**
  - 做了什麼
    - 新增 `crates/app-service/src/invite.rs`：`Service::invite`（檢查 Private → 同步 → 產生／沿用新裝置金鑰 → 輪替全部專案 → 匯出含錨點的信任清單 → 以邀請碼加密 → 與本機信任清單檔同一 commit 發布，遠端前進時重試 3 次 → 清除本機暫存的祕密與邀請碼）、`invite_cancel`（本機撤銷＋同步清理邀請包；離線時回報待完成原因）、`join`（先驗證再寫入；寫入前失敗不留半初始化目錄；寫入後可用同一邀請碼接續）、`invites`。
    - `trust_sync` 的邀請整理改為三種：已使用（移除紀錄＋通知）、逾期（撤銷＋刪邀請包＋通知）、已取消（刪邀請包＋通知）。`TrustSyncReport` 新增 `invites_cancelled`。
    - `lib.rs`：抽出 `rotate_locked`、`trust_export_locked` 供邀請流程在同一把鎖內使用（對外行為不變）。
  - 改了哪些檔：新增 `crates/app-service/src/invite.rs`、`crates/app-service/tests/invite.rs`；修改 `crates/app-service/src/{lib.rs,trust_sync.rs}`。
  - 驗證：新增 `tests/invite.rs` 7 項全數通過——
    - 邀請→加入→取回→**雙向**各來回一次（含邀請包為 age 密文且不含邀請碼／裝置 ID／金鑰字樣、用完即刪、經錨點信任、邀請端收到「已使用」通知）；
    - 三台：A 邀請 C，B 完全不參與，B 之後發布的專案 C 可取回、C 發布的版本 B 可驗證；
    - 加入失敗（邀請碼格式錯、位址含帳密、不存在的邀請碼、位址不對）皆不留下設定檔、金鑰或鏡像，之後以正確邀請碼可成功；
    - 邀請碼單次使用、已初始化的目錄不可套用（既有金鑰不被覆蓋、邀請不被消耗）；
    - 發布失敗後再邀請沿用同一把金鑰與同一邀請檔；
    - 取消（線上／離線後補做）；逾期（新電腦被拒、邀請端同步時自動作廢，含從未發布成功者）。
    - `cargo clippy -p amagi-app-service --all-targets -- -D warnings` exit 0。
  - 過程中的失敗：測試夾具多帶一個用不到的函式致編譯失敗，移除後通過。
  - 設計補充：邀請時個別專案輪替被拒或失敗不中止邀請（結果列出，新裝置暫時解不開該專案）；`join` 採信包內簽署者的依據是邀請碼本身（scrypt 加密具驗證性，只有持碼者能產生或解開）。
- 2026-12-09 **步驟 7 完成：專案名稱寫入＋可取回專案清單**
  - 做了什麼
    - `sync-core`：發布時在 manifest 帶 `project_name`——沿用上一代的名稱；上一代沒有名稱（首次發布或舊版程式發布）時取本機 repo 資料夾名（不符顯示名稱規則則不帶）。沿用上一代是為了避免各裝置資料夾名不同而每次發布互相改名。
    - 新增 `crates/app-service/src/available.rs`：`Service::available_projects()` 列出保管庫內本機解得開、且最新一代由可信裝置簽署的專案（名稱、代數、分支、tag、簽署裝置、發布時間、是否已登記在本機），另回報「尚未加密給本機」與「未通過驗證」的數量。只讀：先匯入信任清單（不發布）、不登記任何專案；完整驗證仍在取回／Pull 時進行。
  - 改了哪些檔：新增 `crates/app-service/src/available.rs`；修改 `crates/sync-core/src/lib.rs`、`crates/app-service/src/lib.rs`、`crates/app-service/tests/invite.rs`。
  - 驗證
    - `tests/invite.rs` 新增 2 項（共 9 項通過）：新裝置不必知道專案 ID 即可列出 A 的兩個專案與名稱；B 的專案在 B 輪替前計入「尚未加密給本機」、輪替後出現；取回到不同名稱資料夾再發布，名稱維持原名、顯示本機登記位置；被撤銷裝置簽署的最新版本不列出；空保管庫回空清單、未設定保管庫回錯誤。
    - `cargo test -p amagi-sync-core -p amagi-app-service` 全數通過（sync-core：1＋4＋14＋7＋17＋26；app-service：12＋9＋9＋7＋6＋10）。
    - `cargo clippy --workspace --all-targets -- -D warnings` 與 `cargo fmt --all -- --check` 通過。
- 2026-12-09 **步驟 8 完成：CLI 子命令**
  - 做了什麼
    - `device invite [--allow-dirty]`、`device invites`、`device invite-cancel <id>`、`device join --url --code [--git]`、`device sync`、`device notices [--ack]`、`project available`。
    - 文字模式下，有尚未查看的信任名單變動時，任何成功或被拒的指令最後加一行提示（JSON 輸出不變；`device notices` 本身不加）。
    - 服務層結果型別（`InviteInfo`、`InviteCancelled`、`Joined`、`AvailableProject(s)`、`TrustSyncReport`、`IgnoredTrustFile`）加上 `Serialize`；`dto.rs` 新增 `InviteCreatedDto`（唯一含祕密的 DTO：邀請碼只回傳一次，不實作 Debug／Clone）與 `TrustNoticeDto`；`TrustSyncReport::offline()`。
    - exit code：邀請建立成功即 0（個別專案未輪替在文字與 `rotation.all_ok` 說明）；`device sync` 連不上保管庫為 3，單機／未設定保管庫為 0。
  - 改了哪些檔：`crates/cli/src/app.rs`、`crates/cli/Cargo.toml`（加 `serde`，已在 lockfile）、`crates/cli/tests/cli.rs`、`crates/app-service/src/{dto.rs,invite.rs,available.rs,trust_sync.rs}`。
  - 驗證：`cargo test -p amagi-sync-cli` 單元 1＋端到端 13 全數通過（新增 2 項：邀請→加入→列出→取回→反方向→通知與標示已查看；文字輸出、取消、單機同步）。clippy `-D warnings`、`cargo fmt --all -- --check` 通過。
  - 過程中的失敗
    - bash heredoc 夾帶 Rust 引號再次失敗，改用 Write 落檔。
    - 既有測試 `d20_status_rotation_rotate_trust_export_import_and_restore` 的 commit 數 4≠3：`device rotate` 現在會先發布本機信任清單檔。屬步驟 5 引入的預期行為（當時未跑 CLI 測試而未發現）；比照 `t07` 在量測前先 `device sync`，兩項原斷言（計畫不發布、輪替只發布一次）不變。**既有測試的修改，交叉審查重點。**
  - 設計補充：`device invite` 不另設 `--show-code` 確認旗標（該指令唯一目的即產生邀請碼；與 `recovery-key --show-secret` 不同，呈老爺確認）；`join` 的邀請碼由命令列參數傳入，會留在 shell 歷史，但邀請碼單次使用、用後即刪。
- 2026-12-09 **步驟 9 完成：視窗後端指令與前端畫面**
  - 做了什麼
    - 後端（`desktop/src-tauri`）新增 11 個指令：`init`、`storage_add`、`join`、`invite_create`、`invites`、`invite_cancel`、`available_projects`、`restore`、`rotate`、`trust_notices`、`trust_notices_ack`；輸入空白一律回 `invalid_input`，其餘交給服務層。
    - 前端新增三個元件：`SetupPanel.vue`（未初始化畫面的兩個入口：「我有邀請碼」／「這是第一台電腦」）、`InvitePanel.vue`（產生邀請碼、複製、逐專案重新加密結果、列出與取消未使用的邀請）、`AvailablePanel.vue`（保管庫裡可取回的專案：選位置與分支後取回）。
    - 主畫面 `App.vue`：標題列加「邀請新電腦」；未設定保管庫時直接在畫面輸入位址（不再要求改用命令列）；信任名單變動通知區塊與「知道了」；專案列在待輪替時出現「重新加密」按鈕（未提交變更比照 Push 先確認）；取回成功訊息為「已取回專案：main 位於 …」。
    - `text.ts` 新增通知、邀請、重新加密、取回、可取回專案等文字函式；建議取回位置只在專案名稱是單純資料夾名時才採用（名稱來自保管庫，不直接拿來組路徑）。
    - CLI `restore` 成功訊息改為「已取回專案：<分支> 位於 <路徑>（commit …）」，JSON 不變。
  - 改了哪些檔：`desktop/src-tauri/src/{core.rs,lib.rs}`、`desktop/src-tauri/tests/core.rs`、`desktop/src/{App.vue,api.ts,text.ts,text.test.ts,style.css}`、新增 `desktop/src/{SetupPanel.vue,InvitePanel.vue,AvailablePanel.vue}`、`crates/cli/src/app.rs`、`crates/cli/tests/cli.rs`。
  - 驗證
    - `desktop/src-tauri`：`cargo test` 9 項通過（新增 3 項：視窗完成第一台設定；邀請→加入→列出→取回→通知；視窗重新加密與取消邀請）；`cargo clippy --all-targets -- -D warnings` 通過。
    - 前端：`npm test` 15 項通過（新增 6 項）；`npm run build`（`vue-tsc --noEmit`＋`vite build`）通過。
    - CLI：`cargo test -p amagi-sync-cli` 1＋13 通過。
    - **尚未以真實視窗驗證**（步驟 10 的 e2e 才會實際驅動視窗）。
  - 過程中的失敗
    - 改檔工具 `edlib.py` 的缺陷：同一檔案先 `sub` 再 `append` 時，`append` 重讀磁碟蓋掉 `sub` 的結果（`core.rs` 的 import 與測試輔助函式因而遺失，編譯錯誤才發現）。已修正工具（同檔多次修改以前一次結果為基礎）並補回。回查先前各步驟：同檔「先取代再附加」只發生在這一次。
    - heredoc 內的反斜線再次被壓掉（`'\'` 變 `'\'`），以 `chr(92)` 補正。
  - 與企劃的差異：取回訊息不含「第 N 代」——清單上的代數是列出當下的值，取回時可能已有更新的一代，寫進訊息可能不實；取回後該列的狀態會顯示實際情況。
- 2026-12-09 **步驟 10 完成：全套驗證、真實視窗 e2e、突變檢查、文件**
  - 做了什麼
    - 全套驗證（主 workspace、桌面後端、前端）與 release 建置（視窗＋CLI）。
    - `desktop/e2e/drive.mjs` 擴充第 10–14 節並以真實 release 視窗執行：A 產生邀請碼 → 全新資料目錄的 C 以位址＋邀請碼加入（先試錯碼）→ 列出並取回兩個專案 → C 反方向發布 → A Pull、看到通知並標示已讀 → 取消邀請、視窗內重新加密 → 第三台 F 在視窗完成第一台電腦設定。
    - 突變檢查 11 項（腳本在 scratchpad，不入 repo）：逐一改壞關鍵檢查、跑對應測試、還原。
    - 補一項測試 `d21_invite_whose_trust_list_omits_the_new_device_is_refused`（邀請包內的信任清單未列入新裝置時拒絕，且不留痕跡），讓 M9 有測試可抓。
    - 文件：`DECISIONS.md` 新增 D21 與「待老爺決策」第 11 列；`ARCHITECTURE.md` 新增「邀請碼、信任名單自動同步、專案探索」並更新信任模型與 `app-ui` 列；`TASKS.md` 新增 D21 段（使用方式、如何重跑、證據、未涵蓋、已知限制、偏離企劃）。
  - 改了哪些檔：`desktop/e2e/drive.mjs`、`crates/app-service/tests/invite.rs`、`DECISIONS.md`、`ARCHITECTURE.md`、`TASKS.md`。
  - 驗證（皆實跑）
    - 主 workspace：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace` 239 通過、0 失敗（exit 0）。
    - 桌面後端：`cargo fmt -- --check`、`cargo clippy --all-targets -- -D warnings` exit 0；`cargo test` 9 通過。前端 `npm test` 15 通過、`npm run build` 通過（步驟 9 之後前端原始碼未再變動）。
    - `npx tauri build --no-bundle`、`cargo build --release -p amagi-sync-cli` 成功。
    - 實機 e2e：95 項全過、0 失敗（原 46＋新增 49）；截圖 `6-invite.png`、`7-joined.png` 已目視，版面正常。
    - 突變檢查：11 項皆被對應測試抓到，還原後全綠。
  - 過程中的失敗
    - e2e 第一次執行卡在截圖（視窗未重繪時 `Page.captureScreenshot` 不回應），10 分鐘逾時；改為截圖前 `bringToFront`、5 秒未回應即略過之後的截圖。重跑時截圖正常，全數通過。
    - 補充測試第一版的夾具錯誤（保管庫是空的，偽造函式找不到 `refs/heads/main`），導致最終驗證第一輪 `TEST_EXIT=101`（9 通過 1 失敗）。修正為先讓 A 發布一個專案再偽造。
    - **突變檢查 M9 第一次的「被抓到」是假象**：當時對應測試本來就因上述夾具錯誤而失敗。修正測試、確認未突變時通過後重驗 M9，才成立。其餘 10 項所用的測試在突變前皆有通過紀錄；突變腳本本身不檢查基準，已在交辦單註明。
  - 新查明的限制：`ManifestPayload` 為 `deny_unknown_fields`，舊版程式讀不了帶 `project_name` 的 manifest，也不認得 `trust/`、`invites/` 路徑——**所有電腦須同時更新到新版**（已寫入 `TASKS.md` 未涵蓋與交辦單，待老爺知悉）。
  - 未涵蓋：見 `TASKS.md` D21 段「未涵蓋」（真實 GitHub、兩台實體電腦、發布競態重試、時間流逝的逾期、剪貼簿、新舊版混用）。
- 2026-12-09 **步驟 11 進行中：Codex 交叉審查 r1**
  - 交辦單：`.amagi/reports/2026-12-09-d21-invite-r1-brief.md`；待報告：`.amagi/reports/2026-12-09-d21-invite-r1-review.md`。
- 2026-12-09 **步驟 11：交叉審查 r1 報告已到（14:05），逐項查證與評估完成；高風險項目待老爺裁決**
  - 報告：`.amagi/reports/2026-12-09-d21-invite-r1-review.md`（R1–R4 高、R5–R7 中，另三項方案比較）。評估與處置：同前綴 `-resolution.md`。
  - 天城逐項對照程式查證：七項核心事實皆屬實，無誤報。審查方獨立重跑正常流程通過；問題在例外路徑與一項完成度落差。
  - 天城陳述不實之處（已在 resolution 更正）：「join 寫入前先完成全部驗證」不成立（信任合併與錨點檢查在寫入之後）；企劃的視窗「接上既有資料夾」未實作也未列為偏離；企劃的七項突變只跑了兩項。
  - 已逕修（中風險、標準修法）：R5——CLI `device join` 移除 `--code`，邀請碼改從標準輸入讀取並於讀入後清除。改檔：`crates/cli/src/app.rs`、`crates/cli/Cargo.toml`、`crates/cli/tests/cli.rs`、`TASKS.md`、`ARCHITECTURE.md`。驗證：CLI clippy `-D warnings` 通過、`cargo test -p amagi-sync-cli` 1＋13 通過。
  - 補跑突變檢查 5 項（企劃所列、第一批漏跑；新腳本先驗基準）：N1–N5 皆被測試抓到，原始檔已還原。
  - 待老爺裁決後才施工：R1（先領取後啟用）、R2（加入的原子性）、R3（撤銷優先、復原金鑰撤銷記號、信任同步失敗時阻擋發布；不做連帶撤銷）、R4（發布前重查 Private）、R6（補做接上既有資料夾與 CLI 依名稱取回）、R7（補測試與輸出說明）；方案一（維持邀請包內含長效金鑰）、方案二（所有電腦同時更新）。
  - 未重跑：R5 修改後尚未重跑整個 workspace 與視窗 e2e（只跑了 CLI 套件）；留待其餘修正完成後一併執行。
- **步驟 11（續）：老爺裁決「照建議全修」（2026-12-09）**
  - 裁決內容：R1–R4 全修（加入改為先在保管庫完成領取才算加入）；邀請包內含長效金鑰的設計維持，文件明寫邀請碼用後仍須保密；撤銷不連帶，改為通知；R6 補做視窗「接上既有資料夾」與 CLI 依名稱取回，錨點範圍改文件明訂；所有電腦同時更新寫入部署步驟；R7 保留信任清單檔可獨立發布，補測試與輸出說明；修正後送 r2 複審。
- **r1 修正之一：加入流程與服務層（R1／R2／R3／R4）**
  - 做了什麼：
    - keystore：新增加入暫存紀錄 `join.dpapi`（`PendingJoin`）；`plan_trust_merge`（純計算）、`adopt_device`（可重複執行）、`add_revocations`；撤銷復原金鑰改為留下撤銷記號。
    - 信任同步：匯入一批清單前先求出全部撤銷並一次套用（結果與檔案處理順序無關）；邀請「已被使用」改以「新裝置自己簽署、且本機已採用的信任清單檔存在」為證據；只剩本機但曾發布過清單者繼續同步；發布前未確認為 Private 時回報 `not_private`。
    - 加入：整檔重寫為三段——檢查（不寫入）→ 領取（以 head 為條件，同一 commit 刪邀請包並發布新裝置的清單檔）→ 啟用（設定檔最後寫）。領取未完成時資料目錄維持未初始化，以同一組邀請碼接續；輸掉競爭者清除暫存。核對邀請包所記的保管庫位址須與輸入相同。
    - 取消邀請：先同步確認未被領取；已被使用則拒絕並提示改用撤銷。
    - 發布類操作（Push、批次 Push、輪替）：信任同步出錯或保管庫未確認為 Private 即中止；邀請發布每次嘗試前重查 Private。
    - `init`：已領取未完成的加入不可改走第一台設定；未領取者作廢並清鏡像。
  - 改檔：`crates/keystore/src/{lib.rs,join.rs}`、`crates/app-service/src/{invite.rs,trust_sync.rs,lib.rs}`、`crates/cli/src/app.rs`（移除 `pending` 文字）。
  - 過程中的失敗：
    - 既有測試 `d21_invite_code_is_single_use…` 因訊息改變失敗（已加入的資料目錄現在一律回「已初始化」），已更新斷言。
    - 新測試三項第一次失敗皆為測試本身的錯：夾具用了裸庫不支援的 `update-index --force-remove`（改 `--index-info`）、`restore` 回傳型別斷言寫錯。
    - `s09_public_blocks_every_publish_path` 出現一次「無法啟動 Git：存取被拒 (os error 5)」，重跑通過；屬既有的偶發環境問題，非本次引入。
- **r1 修正之二：補測試**
  - `tests/invite.rs` 新增 7 項（共 17）：領取未完成維持未初始化並可續做；領取後啟用失敗可不靠邀請包續做；兩台用同一組碼只有一台加入；已使用的邀請不可取消；逾期時已領取者不撤銷、邀請包消失且無領取證據則作廢；為另一個保管庫位址建立的邀請被拒；改走第一台設定會作廢未領取的加入。
  - `tests/trust_sync.rs` 新增 6 項（共 12）：同批撤銷先於新增（被撤銷方排前、排後各跑一次）；互相撤銷兩者皆撤銷；撤銷的復原金鑰不被舊清單加回；只剩本機仍發布撤銷；被拒的 Push 仍發布待發布的信任清單檔且只動該檔；成功的 Push 先發布信任清單檔再發布專案。
  - `tests/visibility.rs` 新增 2 項（共 12）：信任同步途中判定非 Private 時 Push 中止且保管庫無任何寫入；加入時保管庫未確認為 Private 則不領取（同時涵蓋沿用既有保管庫登記）。
  - 結果：`cargo test -p amagi-app-service --test invite` 17 通過、`--test trust_sync` 12 通過、`--test visibility` 12 通過；app-service clippy `-D warnings` 通過。整個 workspace 尚未重跑（留待全套驗證）。
  - 未涵蓋：信任同步「出錯」（非離線、非 Private）時中止發布的路徑，無合成資料可穩定觸發，僅靠程式審閱。
- **r1 修正之三：撤銷通知、依名稱取回、接上既有資料夾、Push 的信任清單說明（R3(b)／R6／R7）**
  - 做了什麼：
    - 服務層：`devices_introduced_by`（撤銷不連帶，只列出該裝置曾引入、仍可信的裝置）；`take_trust_published`（Push 前是否另外發布了信任清單檔）；`project_attach`（既有 clone 接上保管庫裡的同一專案，依最新一代的全部分支與 tag 登記）。
    - CLI：`restore --name`、`project add --name`、`device revoke` 列出曾引入的裝置、`push` 交代信任清單檔。
    - 桌面：後端 `attach` 指令；可取回專案區塊的「接上既有資料夾」按鈕；Push 訊息的信任清單說明；`Joined` 移除 `pending`；設定畫面與邀請面板的說明文字。
  - 改檔：`crates/app-service/src/{lib.rs,trust_sync.rs,available.rs,dto.rs}`、`crates/cli/src/app.rs`、`crates/cli/tests/cli.rs`、`desktop/src-tauri/src/{core.rs,lib.rs}`、`desktop/src-tauri/tests/core.rs`、`desktop/src/{api.ts,text.ts,text.test.ts,AvailablePanel.vue,InvitePanel.vue,SetupPanel.vue}`、`desktop/e2e/drive.mjs`。
  - 驗證：CLI 1＋15 通過；桌面後端 10 通過；前端 16 通過、`vue-tsc` 通過。
  - 過程中的失敗：
    - CLI 新測試兩處預期寫錯（被拒的結束碼是 1 不是 2；`g07` 既有測試以完全相等比對 Push 文字，新增的說明行使其失敗，改為逐行比對）。
    - **實機 e2e 抓到產品問題**：多分支專案接上後「無法取得狀態」（只登記了所選分支）。改為 `project_attach` 依保管庫已發布的全部分支與 tag 登記；補桌面後端的多分支測試與實機步驟。第一次 e2e 100 項中失敗 1 項，修正後 101 項全過。
- **r1 修正之四：全套驗證與突變檢查**
  - 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通過；`cargo test --workspace` 257 通過、0 失敗。
  - 桌面：後端 fmt／clippy 通過、`cargo test` 10 通過；前端 `npm test` 16 通過、`npm run build` 通過；`npx tauri build --no-bundle` 與 release CLI 建置成功。
  - 實機 `e2e/drive.mjs`：101 項全過。
  - 突變檢查第三批 17 項（腳本每項先驗基準）：17 項全數被對應測試抓到，突變後原始檔已還原（還原後 cargo check 與格式檢查通過）。
  - 未做：方案三（邀請包大小上限前移到讀取前）——儲存層的讀取介面沒有大小參數，本輪不改，列為已知限制。
- **r1 修正之五：文件與交辦**
  - `DECISIONS.md` D21 新增「r1 審查後的裁決」、待決表第 11–12 列；`ARCHITECTURE.md` D21 一節改寫加入、取消、信任同步、CLI 與視窗；`TASKS.md` 新增「D21 交叉審查 r1 修正」一節（修正內容、證據、過程中的失敗、未涵蓋、已知限制）。
  - `.amagi/reports/2026-12-09-d21-invite-r1-resolution.md` 補上裁決與逐項處置表；產出 r2 複審交辦單 `-r2-brief.md`。
  - 待辦：r2 複審報告（`-r2-review.md`）→ 逐項評估 → after-task-review → Commit 預覽（待老爺確認）。
- **步驟 12：r2 複審報告與評估（2026-12-09）**
  - 做了什麼：r2 交辦單 15:37 送出，背景盯報告檔（第一輪逾時後自動接力），報告於第二輪落檔。審查方結論「建議暫緩結案」：R4、R5 已解決；R1、R2、R3、R6、R7 部分解決；另列 F1–F4（高）、F5–F6（中）。
  - 天城逐項對照程式查證：六項事實陳述皆屬實、無誤報。F3（預先套用撤銷只比對裝置 ID、未比對公鑰）是上一輪修 R3 時引入的缺口；F1 的離線取消是上一輪自選的做法。嚴重度天城對 F2、F4 評為中，其餘同審查方。
  - 改檔：新增 `.amagi/reports/2026-12-09-d21-invite-r2-resolution.md`（逐項評估，狀態：待老爺裁決）；受審程式本步未動。
  - 驗證：本步無程式變更；`git status` 除新增 r2 報告與 resolution 外不變。
  - 待老爺裁決：F1–F4 的修法、F2(c) 發邀請端重跑多輪替一次是否改列已知限制、F3 撤銷從寬規則維持、F5 共同歷史的確認方式。裁決後施工、重跑全套驗證與突變檢查，建議再送 r3 複審（只限本輪差異）。
- **步驟 13：r2 修正（2026-12-09，老爺裁決「照建議全修」）**
  - **13-1 F3 撤銷預處理的身分判定**
    - 做了什麼：`apply_revocations_first` 改以完整的裝置身分（ID＋公鑰）計算可信簽署者與已知身分；新增 `acceptable`（簽署者須與可信裝置完全相同、清單每一筆不得與已知金鑰矛盾）。把本機列為撤銷或未包含本機的清單維持不參與計算。
    - 改檔：`crates/app-service/src/trust_sync.rs`、`crates/app-service/tests/trust_sync.rs`。
    - 驗證：新增 3 項測試（冒名簽署、金鑰矛盾、撤銷或遺漏本機）通過。
  - **13-2 F1 取消與到期改為先刪邀請包、後撤銷**
    - 做了什麼：邀請紀錄新增 `cancel_requested`（`invite_request_cancel`）；`tidy_invites` 對逾期或已要求取消者只把刪除排入發布，發布成功後由 `finish` 撤銷、結案，並再發布一次本機的信任清單檔；`invite_claimed` 改為直接驗證保管庫裡由該裝置簽署的清單檔；`invite_cancel` 改寫為「登記 → 同步 → 回報已完成或待完成」；`claim_invite` 每次嘗試重取時間。
    - 改檔：`crates/keystore/src/invites.rs`、`crates/app-service/src/{trust_sync.rs,invite.rs}`、`crates/app-service/tests/invite.rs`。
    - 驗證：新增 4 項測試（離線取消不撤銷已加入者、刪除被拒時不撤銷與競爭、到期兩段式、領取證據）通過；既有離線取消測試依新行為改寫。
  - **13-3 F2 加入紀錄的核對與殘留清理**
    - 做了什麼：加入紀錄新增 `attempted`，送出領取前先寫入；新增 `drop_unfinished_join`／`claim_state`，丟棄前向保管庫核對（已領取保留、無法確認保留、確認未領取才作廢），`init` 與 `join` 共用；設定檔寫成後清暫存失敗不再回錯，殘留者由信任同步清除；加入紀錄寫不進去時清掉鏡像；`discard_join` 先刪鏡像再清紀錄。(c) 發邀請端重跑多輪替一次依裁決不修。
    - 改檔：`crates/keystore/src/join.rs`、`crates/app-service/src/{invite.rs,lib.rs,trust_sync.rs}`、`crates/app-service/tests/invite.rs`。
    - 驗證：新增 3 項測試（結果未確認的三種入口、啟用後殘留、紀錄寫不進去）通過。
  - **13-4 F4 發布前必須取得有效的同步結果**
    - 做了什麼：`trust_sync_before_publish` 改為迴圈：出錯、非 Private、連不上皆中止；遠端同時更新則重新同步，至多 3 次。`Published` 區分 `Raced`／`Offline`，報告新增 `remote_moved`／`lost_connection`。
    - 改檔：`crates/app-service/src/{lib.rs,trust_sync.rs}`、`crates/app-service/tests/trust_sync.rs`。
    - 驗證：新增 3 項測試（連不上、同步出錯含批次與輪替、持續更新）通過；r1 自陳「同步出錯即中止沒有測試」已補上（以損毀的邀請紀錄檔觸發）。
  - **13-5 F5 接上前驗證共同歷史**
    - 做了什麼：`project_attach` 先檢查是 Git 專案，登記後以 `status` 取得保管庫版本到隔離 ref 並驗證（主要分支須在本機、任何分支不得無共同祖先）；不過則以新增的 `Journal::remove_project` 回復登記並清掉隔離 ref。CLI `project add --name` 併用 `--tag` 或多個 `--branch` 報錯。
    - 改檔：`crates/app-service/src/available.rs`、`crates/journal/src/lib.rs`、`crates/cli/src/app.rs`、`crates/journal/tests/journal.rs`、`crates/cli/tests/cli.rs`、`desktop/src-tauri/tests/core.rs`、`desktop/e2e/drive.mjs`。
    - 驗證：journal 新增 1 項、CLI 新增 1 項、桌面後端擴充 1 項皆通過；實機新增 1 項通過。
  - **13-6 F6 信任清單已發布的交代**
    - 做了什麼：發布類操作取鎖後歸零記號、同步發布成功時設起；`BatchResult`／`BatchResultDto` 新增 `trust_published`；CLI 在 `run` 結尾對 Push、批次、輪替統一附加（含出錯）；桌面後端 `push`／`rotate` 出錯時接在錯誤訊息後；前端新增 `pushView`／`withTrustNote`，`rotateOutcome` 一併處理，`App.vue` 以 `trustNoted` 把說明帶過確認；取消邀請的訊息區分「已取消並撤銷」與「已登記、尚未完成」；邀請清單標示取消中；撤銷時註明「曾引入的裝置」紀錄可能不完整。
    - 改檔：`crates/app-service/src/{lib.rs,dto.rs,trust_sync.rs}`、`crates/cli/src/app.rs`、`desktop/src-tauri/src/core.rs`、`desktop/src/{api.ts,text.ts,App.vue,InvitePanel.vue,text.test.ts}`、`crates/cli/tests/cli.rs`、`desktop/src-tauri/tests/core.rs`、`crates/app-service/tests/trust_sync.rs`。
    - 驗證：服務層新增 1 項、CLI 新增 1 項並擴充 1 項、桌面後端新增 1 項、前端新增 1 項並改寫 1 項，皆通過。
  - **13-7 全套驗證、實機與突變檢查**
    - 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通過；`cargo test --workspace` 273 通過、0 失敗。
    - 桌面：後端 fmt／clippy 通過、`cargo test` 11 通過；前端 `npm test` 17 通過、`vue-tsc --noEmit` 通過；release CLI 與 `npx tauri build --no-bundle` 建置成功。
    - 實機 `e2e/drive.mjs`：102 項全過。實機建置之後只再改過 `trust_sync.rs` 的一段註解與一項測試，未重新建置。
    - 突變檢查第四批 25 項：24 項被抓到；1 項（撤銷預處理只比對簽署者的裝置 ID）未被抓到，查明為等價突變——清單格式檢查要求簽署者列在 devices 內，冒名清單必先被「與已知金鑰矛盾」擋下。第三批 17 項重跑：13 項原位置被抓到，4 項重新定位後被抓到。突變後原始檔皆已還原。
    - 過程中的失敗：
      - 既有離線取消測試如預期失敗一次（行為反轉），已依新行為改寫。
      - 測試本身的錯四處（桌面測試函式名寫錯、CLI 測試情境設定不對、重新加密對未登記資料夾的回傳型別判斷錯、一處 clippy）；實機腳本新增的一行有換行字元寫錯，第一次執行為語法錯誤，修正後 102 項全過。皆未改產品程式來遷就。
      - 為補齊 F3 判定曾多加一道「清單須包含本機」的檢查，隨後發現呼叫端早已過濾，已移除重複的檢查；另一項想單獨驗證簽署者金鑰的測試無法以合法格式的清單建構，已移除並改記為等價突變。
  - **13-8 文件與交辦**
    - `DECISIONS.md` D21 新增「r2 審查後的裁決」並在兩處 r1 條文註明已調整；`ARCHITECTURE.md` D21 一節依現況改寫取消、領取證據、發布前把關、接上驗證與介面；`TASKS.md` 新增「D21 交叉審查 r2 修正」一節。
    - `.amagi/reports/2026-12-09-d21-invite-r2-resolution.md` 補上裁決與逐項處置；產出 r3 複審交辦單 `-r3-brief.md`（只限本輪差異）。
    - 待辦：r3 複審報告（`-r3-review.md`）→ 逐項評估 → after-task-review → Commit 預覽（待老爺確認）。
- **步驟 14：r3 複審報告與評估（2026-12-09）**
  - 做了什麼：r3 交辦單送出後背景盯報告檔，報告於第一輪等待內落檔。審查方結論「建議暫緩結案」：F1、F3 可關閉；F2、F4、F5、F6 部分解決；另列 G1–G3（高）、G4（中）。第四批突變未被抓到的一項，審查方同意為等價突變（記為 24 被抓、1 條件等價）。
  - 天城逐項對照程式查證：四項事實陳述皆屬實、無誤報，且都落在 r2 修正新寫的程式裡。
    - G1：結果不明的加入只讀一次保管庫就判定「未領取」，擋不住「稍後才完成」的領取。天城評為中（審查方評高）。
    - G2：取消收尾的第二次發布沒有重新匯入其他裝置的清單；邀請內的輪替沒有共用發布前把關。
    - G3：接上驗證不過時的回復會刪掉該資料夾原有的 Amagi ref（含復原點）；登記、驗證、回復分三次取鎖，可能留下登記。
    - G4：取消部分成功或發布後出錯時，訊息會說反或漏報；發布記號設得太晚。
  - 改檔：新增 `.amagi/reports/2026-12-09-d21-invite-r3-resolution.md`（逐項評估，狀態：待老爺裁決）；受審程式本步未動。
  - 驗證：本步無程式變更；`git status` 除新增 r3 報告與 resolution 外不變。
  - 待老爺裁決：G1 的判定規則與等待上限、G2 的修法、G3 採「先驗證、通過才登記」、G4 併同施工；修正後是否再送 r4。
- **步驟 15：r3 修正（2026-12-10，老爺裁決「照建議全修」）**
  - 裁決內容：G1 依建議（送出領取時記下保管庫版本與時間；版本沒變時 10 分鐘內保留紀錄）；G2 收尾後重新走完整同步、建立邀請改用發布前把關；G3 改為「先驗證、通過才登記」，只還原本次變動的 ref；G4 取消結果分開表示刪包、撤銷、通知，記號先設後記帳。修完後依建議送 r4（只限本輪差異）。
  - 施工順序：G2 → G4（同一段程式）→ G1 → G3 → 全套驗證、實機、突變檢查 → 文件與 r4 交辦。
  - **15-1 G2 收尾重走完整同步、邀請共用把關**
    - 做了什麼：`trust_sync_locked` 拆出 `trust_sync_round`（取得 head → 匯入 → 整理邀請 → 發布）；收尾撤銷了裝置時回 `Round::Again`，從取得 head 重走一輪，最多 3 輪，仍未收斂則記為延後並標 `remote_moved`。原本「第二次取得 head 後只發布本機清單」的捷徑移除。每輪重複回報的略過檔案去重。`trust_sync_before_publish` 抽出 `trust_sync_gate(stop, short)`，`invite` 改用它（訊息「本次不建立邀請」），原本只擋離線與非 Private。
    - 改檔：`crates/app-service/src/{trust_sync.rs,lib.rs,invite.rs}`。
  - **15-2 G4 取消結果分項、記號先設後記帳**
    - 做了什麼：`InviteCancelled` 新增 `unannounced`（已撤銷、尚未通知其他電腦的原因）與 `trust_published`；`invite_cancel` 每次同步後依本機現況判定（紀錄仍在＝未完成；紀錄已結案且已撤銷＝完成，撤銷是否發布看這次同步有無延後；結案而未撤銷＝已被領取），同步出錯也照本機現況回報，不再一律說成「尚未撤銷」。發布成功時先設 `trust_published` 記號再寫 journal。CLI 與視窗的取消訊息分三種：完成且已通知、完成但尚未通知、尚未完成（後者另交代途中發布的信任清單還不含這筆取消）。
    - 改檔：`crates/app-service/src/{invite.rs,trust_sync.rs}`、`crates/cli/src/app.rs`、`desktop/src/{api.ts,text.ts,text.test.ts}`。
  - **15-3 G1 領取結果不明的判定**
    - 做了什麼：加入紀錄新增 `attempt_head`、`attempted_at`（serde 預設值相容舊紀錄），每次送出領取前寫入；新增 `CLAIM_SETTLE_SECS`（600 秒）、`claim_may_land`：保管庫仍是送出時的版本且未滿 10 分鐘才視為可能還會生效。`claim_state`（改走第一台設定、換邀請碼）與 `claim_invite` 的所有放棄路徑（含逾期、邀請包不見）共用此判定，可能生效時回「尚未確定」並保留紀錄。沒有記下版本與時間的舊紀錄比照先前做法。
    - 改檔：`crates/keystore/src/join.rs`、`crates/app-service/src/{invite.rs,lib.rs}`。
  - **15-4 G3 先驗證、通過才登記**
    - 做了什麼：`project_attach` 全程只取一次鎖（拆出 `available_projects_locked`）；驗證改在正式 journal 的暫存副本（`Journal::copy_to`，`VACUUM INTO`）上試登記並以 `engine_run_in` 取得狀態，副本用完即刪；驗證前記下該資料夾 `refs/amagi/*`、`refs/remotes/amagi/*` 的快照，不過時只刪新增、改回被改動、補回被刪除者，還原失敗併同原因回報；通過才寫入正式登記。r2 新增的 `Journal::remove_project` 與其測試移除，改為 `copy_to` 與其測試。
    - 改檔：`crates/app-service/src/{available.rs,lib.rs}`、`crates/journal/src/lib.rs`、`crates/journal/tests/journal.rs`。
  - **15-5 測試**
    - `tests/invite.rs` 新增 7 項（共 31）：延遲生效的領取在逾期後仍被接受；超過等待上限才因逾期作廢；保管庫已前進時可立即改用另一組邀請碼；取消收尾的再發布先匯入兩次發布之間出現的他機清單（以保管庫 post-receive hook 在第一次推送後注入）；邀請遇持續更新時不建立、不輪替；取消已撤銷但撤銷未通知其他電腦（以 pre-receive hook 只接受第一次推送）；接錯資料夾時正式登記不變、原有 Amagi 參照（含復原點）原樣保留、暫存副本已刪。既有 `d21_first_computer_setup_discards_an_unclaimed_join` 依 G1 新行為改寫（等待上限內不丟、過了才丟）。
    - `crates/journal/tests/journal.rs`：`d21_remove_project…` 換成 `d21_copy_to_makes_an_independent_snapshot`。CLI 新增 1 項（取消文字分「已通知」與「尚未通知」）。前端取消測試擴充三種訊息。
    - 結果：`cargo test -p amagi-app-service --test invite` 31 通過；CLI 新測試通過。過程中的失敗：第一次跑既有測試時 `d21_first_computer_setup_discards_an_unclaimed_join` 如預期失敗（行為改變），已改寫。
  - **15-6 全套驗證、突變檢查、實機**
    - 主 workspace：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace --no-fail-fast` 281 項（第一次執行在 `sync-core` 中途中斷，以 `-p amagi-sync-core --no-fail-fast` 補跑），280 通過、1 項失敗為既有偶發問題，重跑通過。
    - 桌面後端：`cargo fmt -- --check`、`cargo clippy --all-targets -- -D warnings` exit 0；`cargo test` 11 通過。前端：`npm test` 17 通過；`vue-tsc --noEmit` exit 0。release CLI 與 `npx tauri build --no-bundle` 建置成功；實機 `e2e/drive.mjs` 102 項全過。
    - 突變檢查第五批 11 項（`scratchpad/mutate6.py`），還原後全綠：全部被抓到。其中 R9「驗證不過不還原參照」第一次未被抓到——測試預放的隔離參照使引擎無法快轉、直接報錯而未寫入任何參照；補「只預放復原點」的情境後抓到（R9、R10 重跑皆抓到）。屬測試不足，未改產品程式。
    - 既有偶發：平行測試時 git 子行程偶發失敗，本輪 4 次（`trust_sync.rs` 兩項、`sync.rs` `t01` 兩次；三次為 Push 讀回 `ls-tree` 失敗、一次為測試夾具的 git 指令失敗），單獨重跑皆過。本輪未改 `sync-core`／`storage-git`，不處理，另列。
    - 文件：`DECISIONS.md`（D21「r3 審查後的裁決」、待決第 13 列定案）、`ARCHITECTURE.md`（D21 一節）、`TASKS.md`（「D21 交叉審查 r3 修正」）已更新。
  - **15-7 r4 交辦**：`.amagi/reports/2026-12-10-d21-invite-r4-brief.md`（只限 r3 之後的差異）。

- **步驟 16：r4 報告評估（2026-12-10）**
  - 報告：`.amagi/reports/2026-12-10-d21-invite-r4-review.md`。結論「建議暫緩結案」：G1、G2 已解決；G3、G4 部分解決；新列 H1（高：接上失敗的還原會倒退或刪除其他操作寫的參照，含復原點；正式登記失敗時留下參照）、H2（中：接上成功後丟失驗證取得的信任點、已發布快取、首次來源）、H3（中：取消時已撤銷卻說未撤銷；發布後記帳失敗卻說未通知）。
  - 天城查證：三項事實全部屬實、無誤報。評估與建議修法：`.amagi/reports/2026-12-10-d21-invite-r4-resolution.md`。
  - 狀態：老爺 2026-12-10 裁決「照建議全修」，見步驟 17。

- **步驟 17：r4 修正（2026-12-10，老爺裁決「照建議全修」）**
  - 裁決內容（依 r4 resolution 各項建議）：
    - H1：採審查方方案——引擎記下本次實際寫入的隔離參照（名稱、寫入值、寫入前的值），接上失敗（含正式登記寫入失敗）時只還原「目前仍等於寫入值」者，不符者保留並列名；移除前後快照比對。
    - H2：正式登記後在正式登記資料上再查一次狀態（盡力而為，失敗不撤銷登記，回報提示）。
    - H3：`InviteCancelled` 新增 `revoked`（本機是否已撤銷），每條路徑查本機狀態；`unannounced` 措辭改為「還無法確認其他電腦已得知」。
    - G2 邊界（建立邀請把關後、發布前的時間差）：本輪不修，列入已知限制。
  - 施工順序：H1 → H2 → H3 → 補測試 → 全套驗證、突變、實機 → 文件。
  - **17-1 H1 只還原自己寫的**
    - 做了什麼：`sync-core` 新增 `RefWrite`（名稱、寫入值、寫入前的值）與 `Engine::isolated_ref_writes()`，fetch 每次成功寫入隔離 ref 即記錄。`verify_attach` 改為回傳 `(結果, 寫入清單)`；`project_attach` 在驗證不過**或正式登記寫入失敗**時以 `undo_ref_writes` 由後往前、帶寫入值為舊值條件還原（寫入前不存在者刪除），已被他人改動者 Git 拒絕即保留並列名。`amagi_refs`／`restore_amagi_refs`（前後快照比對）移除。Service 新增測試用掛鉤 `with_attach_probe`（驗證完成、還原或正式登記之前呼叫一次）。
    - 改檔：`crates/sync-core/src/lib.rs`、`crates/app-service/src/{available.rs,lib.rs}`。
  - **17-2 H2 接上後補查狀態**
    - 做了什麼：正式登記後在正式登記資料上再跑一次引擎 `status`，補上信任點、已發布快取、首次信任來源；失敗不撤銷登記，`ProjectAdded.status_note` 帶說明（一般登記為 `None`），CLI 文字與 JSON `status_note` 顯示。視窗接上後本就會刷新狀態，不另顯示。
    - 改檔：`crates/app-service/src/{available.rs,lib.rs}`、`crates/cli/src/app.rs`。
  - **17-3 H3 取消結果帶本機撤銷狀態、措辭**
    - 做了什麼：`InviteCancelled` 新增 `revoked`，每輪同步後都查本機撤銷狀態；未完成但已撤銷時 CLI／視窗改說「已在本機撤銷，邀請尚未從保管庫移除，之後同步自動完成」，不再要求再撤銷一次。`unannounced` 措辭由「尚未通知其他電腦」改為「還無法確認其他電腦已得知」；同步出錯時原因註明「無法確認是否已發布」。
    - 改檔：`crates/app-service/src/invite.rs`、`crates/cli/src/app.rs`、`desktop/src/{api.ts,text.ts}`。
  - **17-4 測試**
    - `tests/invite.rs` 新增 5 項（共 36）：驗證期間他人留下的復原點不被刪、引擎寫的隔離 ref 被還原、同一隔離 ref 被他人再改寫時保留並說明；正式登記寫不進去（資料庫唯讀）時驗證寫入的隔離 ref 不留、恢復後接得上；接上後不先查狀態即有首次信任來源、斷線時顯示最後確認狀態；驗證後保管庫才斷線時仍完成登記並帶 `status_note`；離線先手動撤銷再取消時回 `revoked`、連上後完成。既有 G4 測試加斷言 `revoked`。
    - CLI `d21_cancel_text…` 改措辭斷言並新增「離線先撤銷再取消」段；前端取消測試改措辭並新增已撤銷的未完成情況。
    - 結果：`tests/invite.rs` 36 通過；CLI 該項通過；前端 17 通過。
  - **17-5 全套驗證、突變、實機**
    - 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace --no-fail-fast` 286 項全過（本次未出現既有偶發）。
    - 桌面後端：fmt、clippy `-D warnings` exit 0；`cargo test` 11 通過。前端 `npm test` 17 通過；`vue-tsc --noEmit` exit 0。release CLI 與 `npx tauri build --no-bundle` 成功；實機 `e2e/drive.mjs` 102 項全過。
    - 突變檢查第六批 8 項（`scratchpad/mutate7.py`），還原後全綠，全部被抓到：還原不帶舊值、正式登記失敗不還原、引擎不記錄寫入（兩項測試皆抓到）、接上後不再查狀態、補查失敗即整個失敗、未完成時不查本機撤銷（服務層、CLI、視窗各一）。第五批 R9、R10 所針對的 `restore_amagi_refs` 已移除，由 S1、S3 取代。
    - 文件：`DECISIONS.md`（D21「r4 審查後的裁決」）、`ARCHITECTURE.md`、`TASKS.md`（「D21 交叉審查 r4 修正」）、`-r4-resolution.md` 已更新。
  - **17-6 r5 交辦**（老爺 2026-12-10「送 r5 複審」）：`.amagi/reports/2026-12-10-d21-invite-r5-brief.md`（只限 r4 之後的差異）；報告待落 `-r5-review.md`。

- **步驟 18：r5 報告評估（2026-12-10）**
  - 報告：`.amagi/reports/2026-12-10-d21-invite-r5-review.md`。結論「建議暫緩整體結案」：H1 已解決；H2、H3、G3、G4 部分解決；新列 I1（中：桌面丟掉 `status_note`）、I2（中：取消把本機紀錄推論成保管庫狀態，附註與已領取分支措辭不符，同步出錯時已領取可能被說成已取消）、I3（低–中，既有：首次來源與信任點非同一交易，中斷後不再補回）、I4（低，既有：一次性 incoming 參照刪除失敗不回報）。
  - 天城查證：四項全部屬實、無誤報。評估與建議修法：`.amagi/reports/2026-12-10-d21-invite-r5-resolution.md`。
  - 狀態：老爺 2026-12-10 裁決「四項全修」，見步驟 19。

- **步驟 19：r5 修正（2026-12-10，老爺裁決「四項全修」）**
  - 裁決內容（依 r5 resolution 各項建議）：I1 桌面 attach 回傳帶 `status_note` 並顯示；I2 取消措辭不斷言保管庫狀態、附註不說「還不含」、已領取分支查撤銷、結案種類改查 journal 信任事件；I3 首次來源與信任點同一交易；I4 一次性參照清理帶預期值、刪不掉者交給 `undo_ref_writes` 再試並列名。
  - 施工順序：I1 → I2 → I3 → I4 → 測試 → 全套驗證、突變、實機 → 文件。
  - **19-1 I1 視窗顯示補查說明**
    - 做了什麼：桌面 `core::attach` 改回傳 `Attached { project, status_note }`，Tauri 指令與 `api.ts` 同步；`AvailablePanel` 把說明交給 `attachMessage(repo, statusNote)`，有說明時以 refused 語氣照實交代，不說成一般成功。
    - 改檔：`desktop/src-tauri/src/{core.rs,lib.rs}`、`desktop/src/{api.ts,AvailablePanel.vue,text.ts}`；測試 `desktop/src-tauri/tests/core.rs`（新增 `d21_attach_passes_the_follow_up_status_note_to_the_window`：驗證後保管庫斷線，說明帶到回傳，之後重新查詢成功也不影響）、`desktop/src/text.test.ts`。
    - 結果：桌面 `cargo test --test core d21_attach` 2 通過；`npm test` 17 通過；`vue-tsc` exit 0。
  - **19-2 I2 取消判定與措辭**
    - 做了什麼：`invite_cancel` 已被領取的分支也查本機撤銷，已撤銷時不再要求撤銷；紀錄已結案時以 journal 最後一筆邀請結案事件（`InviteUsed`／`InviteCancelled`／`InviteExpired`）判定是否被領取，不靠這次同步的回傳（出錯時會遺失）。CLI／視窗「收尾未確認但已撤銷」不再斷言邀請包仍在保管庫；另發布信任清單的附註在已撤銷時不加「還不含」。新增測試用掛鉤 `Service::with_tidy_fault`（每輪整理邀請後呼叫，回傳 `Some` 即讓同步出錯）。
    - 改檔：`crates/app-service/src/{invite.rs,lib.rs,trust_sync.rs}`、`crates/cli/src/app.rs`、`desktop/src/text.ts`；測試 `tests/invite.rs` 新增 3 項（領取＋手動撤銷後取消說已被使用且不要求撤銷；整理後同步出錯仍判為已被使用；真正取消而結案後出錯仍判為已取消並說無法確認）、CLI 與前端加措辭斷言。
    - 結果：`tests/invite.rs` `d21_cancel` 8 通過；前端 17 通過。
    - 已知殘餘：認出領取時先移除紀錄、後寫 `InviteUsed` 事件；兩步之間失敗則無事件可查，仍可能說成已取消（需磁碟或資料庫錯誤）。調換順序會在移除失敗時重複產生通知，本輪不動。
  - **19-3 I3 首次來源與信任點同一交易**
    - 做了什麼：journal 新增 `record_trust_first`（與 `record_trust` 共用 `write_trust`，同一交易內 `INSERT OR IGNORE first_trust`）；引擎首次信任改呼叫它，移除之後分開寫的 `record_first_trust` 呼叫。已發布快取維持另寫。
    - 改檔：`crates/journal/src/lib.rs`、`crates/sync-core/src/lib.rs`；測試 `crates/journal/tests/journal.rs` 新增 `d21_first_trust_origin_is_written_together_with_the_trust_point`。
    - 結果：journal 24 通過。未涵蓋：引擎層「信任點寫入後、快取寫入失敗」無法以測試製造；拆回兩次寫入的突變不會被測試抓到，只能以程式碼審閱確認。
  - **19-4 I4 一次性參照清理回報**
    - 做了什麼：`repo.rs` 新增 `delete_ref_cas`；`apply_object`（改為 `&mut self`）清除 `refs/amagi/incoming/*` 時以目前值為預期值，刪不掉者記入 `isolated_writes`（原本不存在），交給 `undo_ref_writes` 再試，仍失敗即併入錯誤列名。
    - 改檔：`crates/sync-core/src/{lib.rs,repo.rs}`；測試 `tests/invite.rs` 新增 `d21_attach_names_one_time_refs_it_could_not_clean_up`（預先佔住 `packed-refs.lock` 讓刪除失敗）。
    - 結果：`tests/invite.rs` `d21_attach` 6 通過。
  - **19-5 全套驗證、突變、實機**
    - 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace --no-fail-fast` 291 項全過（r4 為 286；本次未出現既有偶發）。桌面後端：fmt、clippy `-D warnings` exit 0；`cargo test` 12 通過。前端 `npm test` 17 通過；`vue-tsc --noEmit` exit 0。release CLI 與 `npx tauri build --no-bundle` 成功；實機 `e2e/drive.mjs` 102 項全過。突變檢查第七批 10 項（`scratchpad/mutate8.py`），還原後原始檔乾淨，全部被抓到：I1 桌面丟掉說明、視窗文字不看說明；I2 已領取分支不查撤銷、不查結案事件、任何結案事件都當成已領取、CLI 斷言邀請包仍在、視窗已撤銷仍說還不含；I3 引擎首次信任不記來源、journal 不在同一交易記來源；I4 刪不掉的一次性參照不記錄。第一次執行因主控台編碼輸出亂碼、無法判讀，以 UTF-8 重跑取得上述結果。
    - 文件：`DECISIONS.md`（D21「r5 審查後的裁決」，含已知限制）、`ARCHITECTURE.md`（標題改 r1–r5、invite_cancel 與 attach 說明）、`TASKS.md`（「D21 交叉審查 r5 修正」）、`-r5-resolution.md` 已更新。

### after-task-review（2026-12-10，D21 邀請碼工作線）

- 專案內仍沒有 `.amagi/after-task-review.md`，比照 M2 以自問方式回顧，未建立該檔。
- 需求是否達成：邀請碼加入新裝置、信任名單自動同步、專案探索（取回／接上既有資料夾）、邀請取消與逾期、視窗三個面板均完成；五輪交叉審查共 r1–r5 的發現全部依老爺裁決修正。老爺 2026-12-10 裁決不送 r6，直接提交。
- 證據是否客觀：最後一次全套（步驟 19-5）主 workspace 291／0、桌面後端 12、前端 17、vue-tsc、release 建置、實機 e2e 102／0、突變第七批 10／10，皆天城親跑；r3–r5 各輪另有突變批次（11、8、10 項）。
- 未解風險：
  - 真實 GitHub Private 保管庫與兩台實體電腦的跨機驗收（含反方向）未做——是本工作線最大的未驗證部分。
  - 已知限制三項（列於 `DECISIONS.md` D21）：建立邀請把關後、發布前的時間差；中斷後重跑多輪替一次；認出已被領取時移除紀錄與寫入事件之間失敗會說成已取消。
  - 平行測試時 git 子行程偶發失敗的根因仍未明（r4、r5 兩次全套未出現）。
  - 新增兩個 `pub` 測試掛鉤（`with_attach_probe`、`with_tidy_fault`），正式程式不設定。
- 流程檢討：
  - 五輪審查中，每一輪都在前一輪新寫的程式裡找到問題（尤其「部分失敗時怎麼說」與「還原會不會動到別人的東西」）。部分失敗的路徑應在第一次設計時就列出所有中途中斷點並逐一定義結果，而不是等審查逐點發現。
  - 突變檢查兩度抓到「測試不足」（r3 的 R9、r5 的輸出亂碼）：突變結果一律寫檔並以 UTF-8 讀取，未被抓到者先補測試再算數。
  - 措辭類修正（r3 G4、r4 H3、r5 I2）連續三輪：介面文字應以「本機確知的事」為準撰寫，不從本機狀態推論遠端狀態。
- 歸檔：本工作線提交後仍有跨機驗收未做，屬未結案；依規則保留於本檔，提交後只更新狀態，不搬移（是否改為歸檔、跨機驗收另立工作線，待老爺裁決）。

## 工作線：0.2.0 安裝版發布與跨機驗收（2026-12-10 起，進行中：步驟 1 施工中）

- 起因：老爺 2026-12-10「還是我們先打包一版可安裝的應用來側」「要有Release的訊息 之後再做自動更新」。跨機驗收計畫（A 公司、B 旁邊那台、C 在 A 上模擬的全新電腦、D 家裡那台）改以安裝版進行。

### 步驟清單

1. 版號 0.1.0 → 0.2.0（workspace、桌面 Cargo／tauri.conf／package.json）；開啟 NSIS 打包（只裝給目前使用者）
2. 新增 `CHANGELOG.md`，0.2.0 一節兼作 Release 說明
3. 建置安裝程式；驗證既有測試不受影響
4. Commit 預覽（版號、Tag `v0.2.0`）→ Push 預覽（含 tag）→ GitHub Release（方式待老爺決定：`gh` 未安裝）
5. A 安裝試跑（老爺操作），確認讀得到正式資料
6. 跨機驗收階段一～四（見 12/10 對話所呈計畫）
7. 自動更新：2026-12-11 老爺裁示「順便做自動更新」，改列下方「工作線：自動更新與 CI 發布」

### 步驟結果

- 步驟 1（2026-12-10）：版號 0.1.0 → 0.2.0：`Cargo.toml`（workspace）、`desktop/src-tauri/Cargo.toml`、`desktop/src-tauri/tauri.conf.json`、`desktop/package.json`、`desktop/package-lock.json`（根兩處）。`tauri.conf.json` 打包改 `active: true`、`targets: ["nsis"]`、`installMode: currentUser`、語言 TradChinese，補 publisher／category／shortDescription。程式碼中無寫死的版號。
- 步驟 2（2026-12-10）：新增 `CHANGELOG.md`（0.2.0 新增／變更／升級須知／安裝需求／已知限制；0.1.0 摘要）。0.2.0 一節兼作 Release 說明。
- 步驟 3（2026-12-10）：`npx tauri build` exit 0，產出 `desktop/src-tauri/target/release/bundle/nsis/Amagi Sync_0.2.0_x64-setup.exe`（4,177,382 bytes，3.98 MiB；SHA-256 `445f682f45500ddbc9d77d293c00512e5b399d9394051521d9db0b904d2a6848`）。NSIS 3.13 與 nsis-tauri-utils 0.6.1 由 tauri-cli 自 GitHub 下載並驗 hash。`cargo test --workspace --no-fail-fast` 291 passed／0 failed（兩個 Cargo.lock 只有自家 crate 版號變動）；前端 `npm test` 17/17；`vue-tsc` 0。未涵蓋：安裝程式實際安裝、啟動（步驟 5 由老爺在 A 操作）。

## 工作線：自動更新與 CI 發布（2026-12-11 起，進行中：`fdb0d28` 與 tag `v0.2.0` 已推送，CI 失敗未發布；路徑缺陷已修並升 0.2.1，未提交、驗證未完、未送審）

- 起因：老爺 2026-12-11「順便做自動更新 可參考COEE TRANSLATE」（天城解讀為參考 Amagi Core 與 Amagi Translator）。

### 現況分析（2026-12-11，皆已讀檔確認）

- Amagi Core（本機 `D:\projects\agent\Amagi-Core`）：`tauri-plugin-updater`＋`tauri-plugin-process`；`tauri.conf.json` 設 `plugins.updater`（pubkey、endpoint 指向同倉 `releases/latest/download/latest.json`、`installMode: passive`）與 `bundle.createUpdaterArtifacts`；`src/composables/useUpdater.ts` 啟動靜默檢查＋手動檢查＋下載進度＋重啟；`.github/workflows/release.yml` 於 tag `v*` 以 `tauri-action` 建置、簽章、建立 Release。
- Amagi Translator（本機無原始碼，依 vault 交接）：原始碼倉私有，另設公開發布倉 `Amagi-Translator-Releases`；原始碼倉 secrets 為 `TAURI_SIGNING_PRIVATE_KEY` 與 `RELEASES_TOKEN`（fine-grained，只限發布倉 Contents 讀寫）；簽章只在 GitHub Actions 進行。
- Amagi Sync 缺口
  - 原始碼倉 `Racious/Amagi-Sync` 為私有：Release 資產未登入無法下載，須比照 Translator 另設公開發布倉。
  - 無 `.github/`、無 CI；`desktop/src-tauri` 無 updater／process 相依；capabilities 只有 `core:default`（原設計刻意不含網路 plugin）。
  - `f5f09bc`（0.2.0）不含更新器，尚未推送、未打 tag、未在任何電腦安裝；0.2.0 若照此發布，之後無法自動升級。
  - 桌面 crate 不在主 workspace，CI 須在 `desktop/` 執行。

### 裁決（2026-12-11）

- 老爺「還是可以改成PUBLIC 直接可以更新布板」→ 天城掃描 155 個追蹤檔與全部歷史（無 token、私鑰、密碼、公司信箱、公司專案名、內網 IP；會公開者為保管庫倉名、裝置指紋與 ID、Windows 帳號名 `AwenRacious`、本機路徑、`.amagi/` 報告與軌跡）後呈報；老爺「改公開並開工」。
- 定案：原始碼倉 `Racious/Amagi-Sync` 改公開（由老爺在 GitHub 操作，須在推送 `v0.2.0` tag 前完成）；不另設發布倉、不需 `RELEASES_TOKEN`；更新器併入尚未發布的 0.2.0。
- 更新網址：`https://github.com/Racious/Amagi-Sync/releases/latest/download/latest.json`。

### 步驟清單

1. 簽章金鑰：老爺在自己的終端機產生（密碼自訂，天城不經手），公鑰寫入 `tauri.conf.json`
2. 後端：加入 updater／process plugin、capabilities 最小權限、`createUpdaterArtifacts`、endpoint
3. 前端：更新檢查模組＋橫幅（啟動靜默檢查、手動檢查、進度、同步進行中不安裝）＋單元測試
4. CI：`.github/workflows/release.yml`（tag `v*`：測試 → 建置簽章 → 發布到本倉 Release）＋ CHANGELOG 擷取腳本
5. 文件：`DECISIONS.md` 新增 D22、`ARCHITECTURE.md`、`CHANGELOG.md` 0.2.0 補自動更新、`TASKS.md`
6. 自我驗證：workspace 測試、桌面後端與前端測試、`vue-tsc`、本機 `tauri build`（以拋棄式測試金鑰驗證簽章產物）
7. 交叉審查（Codex）
8. after-task-review → Commit 預覽 → Push 預覽（含 tag `v0.2.0`）→ 核對 CI 產物與 `latest.json`
9. 實機驗證更新流程：以 0.2.0 安裝後發 0.2.1 測試升級（需兩個版本才驗得到）

### 需老爺操作

- 產生簽章金鑰並備份私鑰（repo 之外）；原始碼倉設定 secrets `TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`；倉庫改 Public

### 步驟結果

- 步驟 1（2026-12-11 記；2026-12-14 已完成，見本區末「步驟 1、6 收尾」）：`tauri.conf.json` 的 `plugins.updater.pubkey` 暫為佔位字串 `__UPDATER_PUBKEY__`；老爺在自己的終端機產生金鑰後，天城讀 `.pub` 填入。提交前必須換成正式公鑰。
- 步驟 2（2026-12-11）：後端加入更新器。
  - 設計調整：不照 Amagi Core 從前端呼叫 plugin，改為只在 Rust 端使用更新器、前端走三個型別化指令，capabilities 維持 `core:default`（符合 AGENTS.md「Tauri 最小權限」）；因此不需要 process plugin 與前端 plugin 套件。
  - 新增 `desktop/src-tauri/src/update.rs`（`app_version`、`update_check`、`update_install`；安裝前取 `amagi.lock` 並持有到行程結束；進度事件 `update-progress`）。
  - 修改：`Cargo.toml`（`tauri-plugin-updater`、`amagi-journal`；`serde_json` 由 dev 移到一般相依——`generate_context!` 在設定含 plugins 時需要）、`Cargo.lock`、`lib.rs`（註冊 plugin 與指令、`service()` 改 `pub(crate)`）、`core.rs`（`UpdateInfo`、`update_failed`）、`tauri.conf.json`（`plugins.updater`、`createUpdaterArtifacts`）、`capabilities/default.json`（只改說明文字）、`tests/core.rs`（新增 1 項）。
  - 結果：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通過；`cargo test` 13 passed／0 failed（原 12）。
- 步驟 3（2026-12-11）：前端更新面板。
  - 新增 `desktop/src/UpdatePanel.vue`；修改 `App.vue`（掛載面板、狀態列顯示版本與「檢查更新」）、`api.ts`（型別與三個指令）、`text.ts`（`UpdateState` 與 `afterUpdateCheck` 等 6 個函式）、`text.test.ts`（新增 5 項）、`style.css`。
  - 結果：`npm test` 22 passed／0 failed（原 17）；`vue-tsc --noEmit` 無輸出（通過）。
- 步驟 4（2026-12-11）：CI 發布。
  - 新增 `.github/workflows/release.yml`（`v*` 標籤：核對版號 → 取發布說明 → 確認金鑰 → 引擎測試 → 前端測試 → 桌面後端測試 → `tauri-action` 建置簽署發布）、`scripts/extract-changelog.mjs`、`scripts/extract-changelog.test.mjs`；`.gitignore` 加 `/release-body.md`。
  - 結果：`node --test scripts/extract-changelog.test.mjs` 2 passed；對 `v0.2.0` 取出 40 行、對不存在的 `v9.9.9` 結束碼 1。
  - 未驗證：工作流程本身（本機無 YAML 解析器與 Actions 執行環境，推送標籤後才會第一次執行）；`tauri-action` 的輸入參數沿用 Amagi Core 已在用的寫法，另加 `projectPath: desktop`（未實跑）。
- 步驟 5（2026-12-11）：文件。`DECISIONS.md` 新增 D22、`ARCHITECTURE.md` 新增「自動更新與發布」、`CHANGELOG.md` 0.2.0 補自動更新、`TASKS.md` 新增 D22 一節。
- 步驟 6（2026-12-11 執行；本段於 2026-12-14 補記——12/11 當時寫入本檔的指令以結束碼 107 中斷、未寫入；**部分完成：正式公鑰未填**）：自我驗證。
  - 補做：`update.rs` 新增環境變數 `AMAGI_SYNC_NO_UPDATE_CHECK`（非空時不連更新來源）；`e2e/drive.mjs` 啟動視窗時設定並新增 4 項更新檢查；`UpdatePanel.vue` 關閉鈕補 `data-testid`。
  - 主 workspace：`cargo fmt --check` 通過；`cargo test --workspace --no-fail-fast` 291 passed／0 failed。
  - 桌面後端：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通過；`cargo test` 13／0。前端 `npm test` 22／0、`vue-tsc --noEmit` 通過。
  - 建置：以暫存區的拋棄式測試金鑰（`--config` 覆寫公鑰）執行 `npx tauri build` exit 0，產出 `Amagi Sync_0.2.0_x64-setup.exe`（4,774,415 bytes）與 `.sig`（440 bytes）；此安裝檔只供驗證，不可發布。
  - 實機視窗腳本 `node e2e/drive.mjs`：第一次執行在「第一次 Push」後等待畫面時中斷（Node 回報 unsettled top-level await，結束碼 13，原因未查明）；立即重跑 106 項全過、失敗 0（原 102＋新增 4）。CLI 執行檔沿用 12/10 15:05 的 release 建置（其後 crates 只有版號變動）。
  - 未驗證：主 workspace clippy 本輪未重跑（crates 原始碼未改）；CI 工作流程；實際升級；`update_install` 的下載與安裝路徑；實機腳本第一次中斷的原因。
  - 待辦：填入正式公鑰後重跑桌面建置與實機腳本。
- 步驟 1、6 收尾（2026-12-14）：正式金鑰與重跑驗證。
  - 與步驟清單第 1 項的差異：老爺先在自己的終端機執行，`npx` 被 PowerShell 執行原則擋下；其後老爺裁示「天城直接幫我產吧」。天城以 `npx tauri signer generate --ci -w ~/.tauri/amagi-sync-updater.key` 產生**無密碼**金鑰（先前已向老爺說明代產只能無密碼）。私鑰在 `C:\Users\User\.tauri\`（repo 之外），天城未讀取其內容。
  - 改檔：`desktop/src-tauri/tauri.conf.json`（`pubkey` 換成正式公鑰，金鑰識別碼 `7BC479709147E85F`）、`DECISIONS.md`（D22 私鑰保管一句改為現況）、`.github/workflows/release.yml`（註解說明密碼 secret 可不設）。
  - 前端：`npm test` 22／0；`npm run build`（`vue-tsc`＋vite）通過。
  - 桌面後端：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通過；`cargo test` 13／0。
  - 建置：以正式金鑰（環境變數帶檔案路徑、密碼為空）執行 `npx tauri build` exit 0，產出 `Amagi Sync_0.2.0_x64-setup.exe`（4,776,565 bytes，SHA-256 `8d08d39a…bd1d1341`）與 `.sig`（440 bytes）；`.sig` 內的金鑰識別碼與 `.pub` 相符。此檔為本機驗證產物，正式安裝檔仍由 CI 產出。
  - 實機視窗腳本 `node e2e/drive.mjs`：一次執行即 106 項全過、失敗 0，結束碼 0（12/11 的首次中斷未重現）。
  - 未驗證：主 workspace 測試本輪未重跑（crates 未改）；CI 工作流程；實際升級；`update_install` 的下載與安裝路徑。
  - 待老爺：離線備份私鑰；設定 secret `TAURI_SIGNING_PRIVATE_KEY`（密碼 secret 不需設）；原始碼倉改 Public。
- 步驟 7（2026-12-14，**進行中：已送審，等待 Codex 報告**）：交叉審查 r1。
  - 交辦單 `.amagi/reports/2026-12-14-d22-updater-brief.md`（一角色一檔新格式；範圍為 `f5f09bc` 之後的未提交工作目錄，23 檔，指紋取於 13:45）。
  - 報告 `.amagi/reports/2026-12-14-d22-updater-review.md`（審查方寫）；評估 `.amagi/reports/2026-12-14-d22-updater-resolution.md`（待報告後建立）。
  - 送審前自驗的缺口已於交辦單明列：紀錄自查未完整執行、未做同類掃描。
  - r1 報告已到（2026-12-14）：R1–R4 中、R5 低，共 5 項必要修正，皆為靜態判讀。主導方逐項讀檔查證後全數採納，R3 改判為低；評估在 `.amagi/reports/2026-12-14-d22-updater-resolution.md`。**尚未修正**：R2 做法、R3 修或接受風險、三項比較方案待老爺裁決。
  - r1 修正（2026-12-14，老爺裁決「照建議全修」）：R1 一律取鎖（`core::lock_for_update`）、R2 查詢移到取鎖前並設 30 秒與下載 10 分鐘時限、R3 後端記住已提示版號（`install_decision`、`InstallOutcome`）、R4 `scripts/check-versions.mjs`、R5 四份文件對齊、CI 界定字串改隨機。同類掃描表與逐項證據在 resolution r1。
  - 重驗：前端 `npm test` 23／0、`npm run build` 通過；桌面後端 fmt、clippy 通過、`cargo test` 15／0；腳本測試 6／0；正式金鑰簽署建置 exit 0（4,788,645 bytes）；實機腳本 106／0。未驗證：時限的實際行為、有新版時的畫面流程、CI、主 workspace 測試未重跑。
  - r2 已送複審（brief 追加 `## r2`，25 檔，指紋取於 14:03）；等待 Codex 報告。
  - r2 報告已到（2026-12-14）：R1–R4 與界定字串修正成立；**R5 漏掃示警**（`CHANGELOG.md:52` 仍寫「尚無自動更新」，會進入 Release 說明）與掃描紀錄勘誤，皆低。主導方查證屬實、採納，已停止修正；漏因與擬處置記於 resolution r2。**待老爺裁決是否續行**。
  - r2 處置（2026-12-14，老爺「同意續行」，並同意不送 r3）：R5 正式同類掃描（4 筆已修：`CHANGELOG.md:52` 與三處過期的「待交叉審查」標題）、r1 掃描表勘誤（鎖檔筆數 25 更正為本地 16＋第三方 9、補述搜尋缺口）、CI 的 Setup Node 前移。重驗：發布說明擷取 46 行不再矛盾、腳本測試 6／0、版號核對 13 處一致。本輪未改程式碼，未重跑 Rust 與前端。**r2 的修正未經複審**。
- 步驟 8（2026-12-14，進行中）：after-task-review。
  - `.amagi/after-task-review.md` 仍不存在，比照前例以自問方式回顧，未建立該檔。
  - 需求是否達成：D22 六項驗收的程式與設定皆已實作；兩輪交叉審查的 7 項發現（r1 五項、r2 兩項）全部採納並修正。驗收 1、4、5 的執行面（實際下載驗簽安裝、同步競爭與停滯下載、CI 與 `latest.json`）尚無證據，須發布後驗證。
  - 證據是否客觀：r1 修正後的全套（前端 23／0、桌面後端 15／0、腳本 6／0、fmt、clippy、正式金鑰簽署建置、實機腳本 106／0）為天城 12/14 親跑；r2 只重跑腳本。主 workspace 291／0 為 12/11 的結果，其後 `crates/` 未改。
  - 未解風險：
    - 更新流程從未端到端執行；第一次真正的驗證是 0.2.0 發布後再發 0.2.1。CI 工作流程從未執行。
    - 簽章私鑰無密碼，存於公司電腦 `~/.tauri`，離線備份尚未確認。
    - 查詢 30 秒、下載 10 分鐘的時限未實測；`Offered` 狀態與 `update_install` 整體流程無自動化測試。
    - `Cargo.lock` 不在版號核對範圍，CI 的 `cargo test` 未加 `--locked`。
    - CI 單一 job、第三方 action 未以 SHA 釘選、Release 直接公開（已記入 D22 已知限制）。
    - 實機腳本 12/11 首次中斷的原因仍未查明（其後三次皆一次通過）。
  - 流程檢討：
    - 兩度在等待審查報告時過早觸發：只認輪次標題不足以判定報告完成，應同時看檔首狀態與內容是否穩定。
    - R5 漏掃出於把文件修正當成免掃：對外文件（尤其會進入發布說明者）新增敘述時，須回頭以關鍵詞檢查同一文件既有的相反敘述；「屬文件勘正」不是略過同類掃描的理由。
    - R1 的錯誤前提「未初始化就沒有資料可保護」沒有回頭對照 `init`／`join` 的實際取鎖時機；以狀態旗標推定「沒有進行中的操作」之前，應先查該旗標是在流程的哪一步才成立。
    - 12/11 的實作跨工作階段交接後，送審前的逐行自查沒有補做，只能在交辦單如實申報；之後跨日接續的實作應在送審前補完。
  - 歸檔：提交後本工作線仍有推送、打 tag、CI 核對與升級實測未做，屬未結案，保留於本檔。
  - 未經獨立審查的範圍（2026-12-14 老爺於 commit 預覽「確認提交」）：r2 的修正——`CHANGELOG.md` 一句、三處章節標題、`release.yml` 的 Setup Node 順序、resolution 的掃描表與勘誤。理由：僅文件文字與 CI 步驟順序，不含程式邏輯；老爺同意不送 r3。
  - 提交（2026-12-14）：`fdb0d28` `feat(d22): 新增自動更新與 CI 發布流程`，29 檔，作者 あまぎ。本機 `main` 領先 `origin/main` 2 個提交（`f5f09bc`、`fdb0d28`），未推送。
  - 未完項：老爺離線備份私鑰、設定 secret `TAURI_SIGNING_PRIVATE_KEY`、原始碼倉改 Public → Push 預覽（含 tag `v0.2.0`）→ 核對 CI 產物與 `latest.json` → 步驟 9 升級實測。

- 推送前準備（12/14，老爺自述完成，天城無法代為查證）：(1) 私鑰已離線備份，位置由老爺自行保管；(2) GitHub Secret `TAURI_SIGNING_PRIVATE_KEY` 已於網頁設定（本機無 gh，Secret 不可讀回，待首次 CI 驗證）。(3) 原始碼倉改 Public：待辦。

- 推送（12/14，老爺確認）：`main` `757a493..fdb0d28`，新 tag `v0.2.0` → `fdb0d28`；遠端核對一致。推送前查證原始碼倉匿名 200（已公開）、保管庫倉 404（仍私有）。
- CI 首次執行 run 49242882701：失敗（23m31s），停在「引擎與命令列測試」，後續建置發布全部跳過，未產生 Release。簽章金鑰檢查步驟通過（Secret 已設）。
  - 失敗目標 6 個：app-service `invite`/`lifecycle`/`service`/`trust_sync`/`visibility`、cli `cli`（老爺貼紀錄）。
  - 錯誤：「此路徑尚未登記為專案：C:\Users\runneradmin\...\proj-c」（invite.rs:328 等）。
  - 根因（天城診斷，已本機重現）：CI 暫存目錄為 8.3 短檔名（RUNNER~1）。`normalize()`（app-service/src/lib.rs:460）對**尚不存在**的路徑不取 canonical，`restore` 以短檔名登記；資料夾建好後再查詢時 canonical 成長檔名 → 對不上。本機將 TMP/TEMP 設為短檔名（LONGTE~1）跑 `d21_invite_then_join_end_to_end_both_directions`，同一行 invite.rs:328:36 以同一訊息失敗。
  - 屬產品缺陷，非僅 CI 環境問題：使用者以短檔名、或任何與 canonical 寫法不同的路徑還原專案，同樣會登記後查不到。
  - 對照：本機一般暫存路徑重跑 `cargo test --workspace --no-fail-fast` 291／0 exit 0（與 12/11 相同），確認失敗只在短檔名路徑下出現。

### 修正 CI 失敗：路徑正規化（12/14，老爺核可「照建議做」）
- 指派：天城自做（單一函式＋測試，改法明確），完成後交 Codex 審查（4.5）。
- 計畫：
  1. 同類掃描：產品程式中所有以路徑登記／查詢專案處（`normalize`、`project_by_path`、`repo_path`）。
  2. 修 `normalize`（app-service/src/lib.rs）：以 `std::path::absolute` 絕對化（Windows 上同時解掉 `.`／`..`），再取「最深一層已存在的上層」canonical 並接回其餘部分；不存在與存在時結果一致。
  3. 補測試：normalize 前後一致（大小寫不同、含 `..`）；端對端以不同寫法的路徑還原後可查詢。
  4. 版號 0.2.0 → 0.2.1（13 處＋Cargo.lock 本地套件），CHANGELOG 新增 0.2.1 並註明 0.2.0 未發布；DECISIONS 已知限制。
  5. 驗證：fmt、clippy、workspace 測試（一般與短檔名 TEMP 各一次）、桌面測試、前端、版號核對。
  6. 交 Codex 審查 → 評估 → Commit 預覽 → 推送 `v0.2.1`（各自待老爺確認）。
- 步驟結果：
  - 步驟 1 同類掃描：產品程式中專案路徑的入口全部經 `normalize`（lib.rs 888/909/1001/1105/1150/1539/1559、available.rs:76），journal 以字串精確比對（journal/lib.rs:844）；桌面 `core.rs:139` 只檢查絕對路徑後交服務層。→ 單一修正點即可涵蓋；另 `sync-core/repo.rs:369` 已自行 canonicalize 比對，不受影響。
  - 步驟 2 修 `normalize`（crates/app-service/src/lib.rs:459 起）：改用 `std::path::absolute`（MSRV 1.89 可用），往上找最深一層已存在者取 canonical 再接回其餘部分；根都不存在時維持絕對化結果。
  - 步驟 3 補測試（crates/app-service/tests/service.rs 檔尾）：`normalize_is_the_same_before_and_after_the_folder_exists`（大小寫不同＋`..`＋尚不存在）、`restore_to_a_path_spelled_differently_is_found_afterwards`（以不同寫法還原後兩種寫法都查得到）。新版 2／0；暫時 stash 回舊版 normalize 時兩項皆失敗（證明測得到缺陷）；短檔名 TMP/TEMP 下原失敗的 `d21_invite_then_join_end_to_end_both_directions` 1／0。
  - 步驟 4 版號與文件：13 處 0.2.0→0.2.1（`check-versions.mjs v0.2.1` 一致 exit 0）；兩份 Cargo.lock 以 `cargo update --workspace` 只更新本地套件 16 行。CHANGELOG：`[0.2.0]` 節改為 `[0.2.1] - 2026-12-14`（0.2.0 未發布，內容併入），加「修正」一節、升級須知與已知限制的版號改 0.2.1、新增已知限制（0.1.0 以其他寫法取回的舊紀錄無程式內修復）；`extract-changelog.mjs 0.2.1` 可擷取（53 行，產物已刪）。DECISIONS D22 已知限制加「0.2.0 未發布」原因與處置。曾誤寫「移除後重新接上」的補救說明，查證程式無移除專案功能後刪除。
  - 步驟 5 驗證（12/14 收工前，部分完成）：`cargo fmt --check` exit 0；`cargo clippy --workspace --all-targets -D warnings` exit 0；前端 `npm test` 23／0、`npm run build` 通過；發布腳本測試 6／0。
    - `cargo test --workspace`（一般 TEMP）：292／1，失敗 `invite::d21_attach_names_one_time_refs_it_could_not_clean_up`（invite.rs:797「推送已被遠端接受，但讀回確認失敗：無法列出 storage tree」），疑為已知偶發 git 子行程失敗，與本次修正無直接關聯——**未證實**；收工時已背景單獨重跑 3 次，結果未讀。
    - `cargo test --workspace`（短檔名 TEMP）：293／0 exit 0（模擬 CI 環境全數通過）。
    - 桌面後端 `cargo test`、實機腳本：未跑。
- **未完項（下次接續）**：重跑上列兩項引擎測試確認（含偶發失敗那項）→ 桌面後端測試 → 產 Codex 交辦單（4.5）→ 評估 → Commit 預覽（修正＋0.2.1＋軌跡）→ 推送 `main` 與 `v0.2.1`（各待老爺確認）→ 核對 CI 與 Release。全部變更**未提交**；遠端 `v0.2.0` 標籤保留（指向 fdb0d28，無 Release）。
    - 補：該失敗與 TASKS.md:389／524 記載的既有偶發問題同型（Push 已被接受、讀回 `ls-tree` 失敗 → PublishUnknown）；單獨重跑 3 次皆 1／0。
    - 桌面後端：`cargo fmt --check`、`cargo clippy --all-targets -D warnings` 通過，`cargo test` 15／0。步驟 5 驗證全部完成。
- 12/14 收工：老爺決定明天再繼續。**待老爺裁決**：本次修正送 Codex 審查（天城建議）或略過審查（須註明未經獨立審查）。
  - 步驟 6（12/15，老爺裁示「送 Codex 審查」）：brief `.amagi/reports/2026-12-15-path-normalize-brief.md` r1（指紋取於 09:06，基準 fdb0d28，軌跡檔不列入）；報告預定 `…-review.md`、評估 `…-resolution.md`。等待 Codex。
  - 步驟 7（12/15）：Codex r1 報告 R1〔中〕新建 UNC 目標登記失敗、B1 末段大小寫驗收邊界。R1 採納並逕修（`plain_path`，同類掃描僅 1 處），lib 13／0、路徑測試 2／0、fmt、clippy 通過；B1 天城建議甲案（明訂末段照輸入寫法、收斂用語、補測試），**待老爺裁決**。評估見 `.amagi/reports/2026-12-15-path-normalize-resolution.md` r1。
  - 步驟 8（12/15，甲案）：CHANGELOG 修正說明收斂（上層資料夾任何寫法一致、新資料夾照輸入寫法建立、補網路共用資料夾說明，並改為符合舊版實際行為）；`restore_to_a_path…` 加末段全大寫查詢。完整重驗：fmt、clippy 通過；workspace 一般 TEMP 294／0；短檔名 TEMP 293／1（`coverage::g10_rebase_in_progress_is_refused` 於測試夾具 `GitExe::discover` 得 `UnknownVersion`＝`git --version` 子行程失敗，屬既有偶發 git 子行程問題、與本次路徑修改無關；短檔名下單獨重跑 3 次皆 1／0）；桌面後端 fmt、clippy、15／0；`check-versions v0.2.1` 一致；腳本 6／0；`extract-changelog 0.2.1` 53 行。（首次重驗於 workspace 階段被中斷，已完整重跑。）
  - 裁決（12/15）：老爺「直接出預覽」——R1、B1 的修正**不送 r2 複審**，記為未經獨立複審（r1 已審原修正；R1 為標準修法＋7 例單元測試，B1 僅用語與測試）。CI 演練模式待老爺另行決定。

- 發布（12/15，老爺 `commit+push`）：提交 `e3c4547`（15 檔），推送 `main` `fdb0d28..e3c4547`、新 tag `v0.2.1`→`e3c4547`，遠端核對一致。
  - CI run 49459123501：**success**，13 個步驟全過（含首次在 GitHub 執行的「建置、簽署並發布」）。
  - Release `v0.2.1`（非草稿、非預覽版，2026-12-15T04:20:58Z）：`Amagi.Sync_0.2.1_x64-setup.exe` 4,770,030 bytes、`.sig` 440 bytes、`latest.json` 5,814 bytes；發布說明 53 行。
  - `releases/latest/download/latest.json` 匿名 HTTP 200，`version` 0.2.1，windows-x86_64 與 -nsis 皆指向 v0.2.1 安裝檔；簽章金鑰識別碼 `7BC479709147E85F` 與內建公鑰相符。
  - 未完項：A 安裝 0.2.1 試跑 → 發 0.2.2 做升級實測 → 跨機驗收。

- 0.2.2 升級驗證版（12/15，老爺「發 0.2.2 測升級」）：功能與 0.2.1 相同，僅升版號與 CHANGELOG。
  - 版號 0.2.1→0.2.2 共 13 處（含兩份 Cargo.lock 各 8 個本地套件，`cargo update --workspace`）；CHANGELOG 新增 `[0.2.2]` 節。
  - 驗證：`check-versions v0.2.2` 13 處一致、`extract-changelog 0.2.2` 3 行、workspace 與桌面 `cargo check` 通過；完整測試交 CI（無程式變更）。
  - 決定保留 `%LOCALAPPDATA%\AmagiSync` 既有測試資料（12/7–12/8 實機測試留下），升級後一併驗證資料仍在。
  - 未完項：提交推送 tag `v0.2.2` → CI → 0.2.1 實機升級（提示、下載、簽章、安裝、重開、資料保留）。
  - 發布（12/15，老爺 `commit+push`）：提交 `dba3298`，推送 `74f05c3..dba3298`、輕量 tag `v0.2.2`→`dba3298`（本機先誤建附註標籤，推送前改為與 v0.2.1 一致的輕量標籤）。CI run 49480884091 **success**（06:37–07:00Z）；Release v0.2.2 非草稿、非預覽版：安裝檔 4,770,664 bytes、`.sig` 440、`latest.json` 1,585；`latest/download/latest.json` 匿名 200、version 0.2.2、兩平台指向 v0.2.2，簽章金鑰識別碼 `7BC479709147E85F` 相符。待：老爺在 0.2.1 實機升級。
  - 升級實測（12/15 15:10）：老爺在 0.2.1 升級成功。核對：解除安裝登錄 `Amagi Sync` DisplayVersion 0.2.2、執行中 `amagi-sync-desktop.exe` 15:10:34 啟動、ProductVersion 0.2.2。
    - 資料保留**未驗到**：老爺先前已在終端機把 `%LOCALAPPDATA%\AmagiSync` 改名為 `AmagiSync.old`（資料完整在該處），0.2.2 開啟時建立新的空資料夾（僅 `amagi.lock`），故顯示「設定這台電腦」。非升級造成。待老爺關程式、刪空資料夾、改回原名後重開確認。

## 工作線：標題列常駐版號（0.2.3）

- 需求（12/15，老爺）：介面沒有地方顯示目前版本、查起來不方便 → 裁決「標題列常駐版號」（甲案）。
- 分析：版號原只在狀態列（`App.vue` footer，`v-if="info?.initialized"`），第一次設定畫面看不到。指派：小而明確，天城自做、4.5 交 Codex 審。
- 步驟：
  1. 實作：`App.vue` 標題旁加 `<span class="ver" data-testid="app-version">v{{ version }}</span>`（讀不到版本時不顯示；狀態列版號與「檢查更新」不動）；`style.css` 加 `.ver`（`--t2`、12px、等寬數字）；`e2e/drive.mjs` 加 2 項檢查（主畫面標題列與狀態列版號一致、第一次設定畫面也顯示）。
  2. 驗證：`npm run build` 通過、`npm test` 23／0；實機 e2e（`node e2e/drive.mjs`，合成資料）108／0，含新增「標題列常駐顯示目前版本，且與狀態列一致」→ "v0.2.2"、「第一次設定畫面的標題列也顯示目前版本」→ "v0.2.2"（首跑僅留尾 25 行，未重建再跑一次留完整輸出）。
  3. 4.5 交 Codex 審：brief `.amagi/reports/2026-12-15-header-version-brief.md`。
  4. Codex r1：無必要修正；採納 e2e 補強（限定 header、可見性、設定畫面與主畫面同值比對），重跑 e2e 108／0。評估見 `.amagi/reports/2026-12-15-header-version-resolution.md`。
  5. 升版 0.2.3（13 處，check-versions 一致）、CHANGELOG `[0.2.3]` 改善一節（extract 3 行）、workspace 與桌面 `cargo check` 通過。
- 發布（12/15，老爺 `commit+push`）：提交 `06f3555`，推送 `dba3298..06f3555`、輕量 tag `v0.2.3`。CI run 49489839788 **success**；Release v0.2.3 非草稿、非預覽版（08:08:49Z）：安裝檔 4,771,206 bytes、`.sig` 440、`latest.json` 1,519；latest.json 匿名 200、version 0.2.3、兩平台指向 v0.2.3，金鑰識別碼 `7BC479709147E85F` 相符。
- 收工（12/15）：老爺已在終端機刪除 15:10 新建的空 `AmagiSync`、把 `AmagiSync.old` 改回原名（天城核對：資料夾建立於 12/7，keys、mirrors、amagi.db、config.json 皆在）；但 15:10 開啟的 0.2.2 視窗仍在執行，需關閉重開才會讀到。老爺確認筆電已有 Git 與 GitHub 登入。日誌：`D:\projects\日誌\2026\12\2026-12-15 Amagi Sync 路徑修正與0.2.1正式發布、0.2.2升級實測 × 0.2.3標題列版號及跨機驗收準備.md`。
- 未完項（明日接續）：重開程式確認主畫面與專案清單 → 0.2.2→0.2.3 升級實測（標題列 v0.2.3、資料保留）→ 筆電跨機驗收（安裝 0.2.3、邀請碼加入、取回、雙向 Push/Pull）。

- 12/16 收工：本日未做開發，只核對收尾推送——vault 交接 `ee73314` 已由他視窗合併提交 `b4d103a` 帶上遠端；日誌公司內網 `origin` 待回公司網路補推。下一步不變：關閉重開 → 升 0.2.3 驗收 → 筆電跨機驗收。
