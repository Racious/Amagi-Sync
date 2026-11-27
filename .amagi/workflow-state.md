# workflow-state

## 目前狀態

- 2026-11-25 收工：UI 設計方向已核准；M0 可行性驗證 71 檢查點、失敗 0，Codex r1 的 R1 已修。專案 `3258846` 已推 `origin/main`（`https://github.com/Racious/Amagi-Sync.git`）；Vault 條目 `f976886` 已推。
- 歸檔：UI 工作線 → `.amagi/history/2026-11-25-ui-prototype-3258846.md`。
- 2026-11-26：軌跡歸檔 `4061dad` 已推；Codex r2 複審完成，R1 於 POC 範圍關閉，無新增必要修正（報告與評估在 `.amagi/reports/2026-11-25-m0-poc-r2-{review,resolution}.md`）。
- 2026-11-26：M1 步驟 1–7 完成並經兩段 Codex 審查結案，`aec08e4`、`a66c405` 已推。
- 2026-11-27：M1 步驟 8（測試補齊）完成，總審 r1、r2 結案（老爺確認不送 r3），`cargo test --workspace` 116／0；commit 待老爺確認。
- 未完成：`DECISIONS.md` 待決僅剩 #5（GitHub 測試 repo，步驟 9 需要）；SourceTree Custom Actions（步驟 10）。正式前端依企劃排在 M2。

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
