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
