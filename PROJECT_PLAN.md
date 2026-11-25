# Amagi Sync — 開發企劃 v1.0

## 1. 目標與範圍
Windows 11 優先、單一使用者多裝置、多 Git 專案。保留 SourceTree 與原生 Git；公司/家中電腦不需同時在線。使用者自行建立專用 GitHub Private repository，僅存放本機加密之 Git Bundle 與 manifest。不自架服務、不自動推送公司 origin、不修改現有 remote/upstream。僅同步有明確外部儲存與裝置授權的專案；加密不等於外傳授權。第一版只同步已 Commit 版本，未提交內容清楚警告、不暗中 commit/stash；工作區快照、LFS、submodule 內容、Remote Helper 為後續功能。個人測試 repo 優先，禁止使用真實公司資料做測試。

## 2. 使用流程
首次：建立專用 private storage repo → 設定 Git 認證 → 產生裝置 age identity → 安全交換公鑰並核對指紋 → 建立專案 UUID/路徑對應 → 選定允許同步的本機 branches → 初次完整同步 → 另一裝置配對並選擇既有 repo 或空目錄 clone。既有 repo 必須驗證共同歷史及專案 UUID，不能僅憑名稱或路徑認定。
日常：SourceTree commit（可選 push 本機 Gitea）→ Amagi Push → 確認 GitHub 遠端已發布 → 關機；家中 Fetch/Pull → SourceTree 開發與 commit → Push；隔天反向 Pull。公司 origin 完全獨立。已推 GitHub/Gitea 的 commit 仍可同步，判斷基準僅為 Amagi 已發布 refs，不是 origin 或 upstream。

## 3. 技術架構
Tauri 2 + Vue 3 + TypeScript + Vite + Pinia + Rust + SQLite。Git CLI（固定可信 executable path，argv 不經 shell），age 成熟 Rust library 或固定版本 CLI，Windows DPAPI/系統 credential store 保存 identity（不可明文放 SQLite）。GitHub storage 先採獨立本機 clone + Git 原生 push/fetch，使用 Git Credential Manager 或 SSH；不必實作 GitHub API，選配只讀 API 驗證 private 狀態。私有狀態須可驗證，無法驗證時阻止上傳。StorageProvider trait 與 domain service 分離；未來 Drive/S3 可替換，但須有等價原子發布及版本比較語意。SQLite 只作快取、路徑、操作 journal；遠端 manifest 為共享狀態，不能用 SQLite 取代遠端版本檢查。

模組：app-ui、sync-core、git-adapter、crypto、storage-git、policy、journal、cli；Tauri commands 型別化、最小權限、無任意 shell/遠端網頁。UI 及 CLI 共用同一核心與互斥鎖。

## 4. 儲存協定（v1）
專用 storage repo，不與程式碼 repo 混用。外層 Git author、時間、大小、流量、opaque IDs 仍可見。外層 commit message 僅通用文字；不得寫專案名稱、branch、原始 SHA 或明文敏感資訊。
```
projects/<random-project-uuid>/manifest.age
projects/<random-project-uuid>/objects/<random-id>.age
```
manifest 加密內容：schema_version、project_id、generation、previous_manifest_digest、object IDs、ciphertext SHA-256、明文 bundle digest、length、bundle prerequisites、target refs、base/checkpoint、device_id、operation_id、created_at、簽章資料、保留策略。同步事件獨立加密物件或 manifest 引用；避免無限擴張單一 manifest。所有路徑嚴格驗證，禁止 traversal、symlink/reparse point。不可執行下載內容。

每次 Push 讀取 storage 最新 head，建立本機 transaction；密文物件與 manifest 一起以外層 Git commit 原子發布；正常 non-force push，若 remote 已更新則拒絕，重新 fetch 並重新計畫，不盲目 merge manifest。即使不同專案並發亦需重算 storage HEAD。成功後再驗證遠端 commit/manifest 已可讀，才顯示已同步。未知結果以 operation_id 查詢，不重複發布。禁止 force push、禁止自動 rewrite storage 歷史。外層 storage 工作目錄只可含密文及固定公開格式說明；上傳前 allowlist 檢查。

## 5. Git 同步演算法
- 掃描選定 repo、當前分支、HEAD、object format、refs、dirty 狀態；拒絕 unborn、shallow/partial clone、進行中的 merge/rebase 等未支援狀態，顯示原因。v1 支援一般完整 SHA-1 repo；其他格式明確拒絕。Git LFS / submodule 若存在，提示不包含外部物件，第一版預設阻止並要求另行處理。
- Fetch storage 最新 manifest，驗證格式、簽章、物件 digest 與 project ID。把遠端版本 fetch 到隔離 namespace `refs/remotes/amagi/<branch>`（不得指向目前 checkout branch）；需要時使用隔離 bare staging repo。不可自動採用遠端 Git config/hooks。
- 用 `git merge-base --is-ancestor` 與 `git rev-list --left-right --count` 判定 equal/ahead/behind/diverged/unrelated；dirty 狀態獨立呈現。僅允許 ahead 的 Push；首次 branch 發布用完整 bundle；behind/diverged 拒絕 Push。禁止 force、刪除 refs、重寫已發布分支（v1）。不以日期判斷新舊。
- 完整 bundle：以明確 allowlist refs 建立，避免 `--all` 掃入不必要分支/stash；增量 bundle 以已發布且可重建的 base SHA 為排除範圍；例如 `git bundle create update.bundle BASE..refs/heads/develop`（BASE 為實際 SHA）。多分支逐支驗證，tag 僅明確選取；首版可先單分支端到端，再擴展多分支。bundle 保留完整可達歷史，不只是最新檔案；首次上傳前揭露歷史敏感資料風險、掃描新增可達物件，不能宣稱掃描可保證無秘密。
- Pull 先驗證完整 checkpoint/依賴鏈、逐個 `git bundle verify`、fetch 到隔離 refs；缺少 prerequisites 則補齊，無法補齊停止。對既有 repo 僅在選定分支、clean worktree、fast-forward 條件成立時 `git merge --ff-only`；同版本 no-op；分歧僅 fetch 並提供 SourceTree 手動 Merge/Rebase 指引，不自動覆蓋。復原前建立本機安全 ref；不使用 reset --hard、clean -fd 或直接覆蓋目錄。非當前分支第一版只更新 remote-tracking refs，不暗中 checkout。
- 新裝置由完整 checkpoint 加所有必要增量重建；在隔離目錄驗證後才建立使用者選定工作區，禁止覆蓋現有目錄。驗證 commit SHA、tree、refs 與 git fsck；原始 remote URL 由使用者設定，不同步 credentials 或 config。
- 兩層 Git 分離：storage commit SHA 不等於專案 commit SHA；專案 history 永不因加密而改寫。已提交但未同步的版本與未提交檔案分開顯示。Push All/Pull All 僅核准的專案、逐專案結果，無全域成功假象。

## 6. 安全設計
- age recipient 公鑰加密給已核准裝置及離線復原金鑰；私鑰只在受保護本機/使用者離線備份。初次配對核對公鑰指紋。不要自行設計密碼演算法。age 加密不代表發件者身份驗證，manifest 用成熟 Ed25519 library 簽章並 pin 可信公鑰；簽章涵蓋 canonical payload、generation、previous digest 與物件 digest。配對/撤銷權限需可信裝置明確確認。外層 Git 認證與解密 identity 分離。撤銷只保護後續資料，舊密文若舊金鑰可讀不能追回。
- 遠端回滾：保存各裝置最後可信 generation/digest，拒絕舊 generation 或分叉；新裝置須由可信裝置提供 checkpoint 指紋，否則不得聲稱可偵測全部回滾。不能防止服務商刪除資料，須提供獨立核准的備份與復原。
- 明文 bundle 暫存於 ACL 限制且非同步目錄，盡量流式處理；正常/異常退出清理，啟動掃描殘留；SSD 不保證安全抹除，建議 BitLocker。不得在 log、UI 錯誤、外層 repo 存私鑰/token/程式碼。不得關閉或繞過 DLP、公司網路限制或企業政策。公司資料在私人裝置上仍是明文，需授權與設備防護。
- 讀取與驗證 bundle 時不執行遠端程式碼；限制檔案大小、磁碟容量、解密資源；拒絕異常格式。使用可信 Git/age 版本，dependency audit。安全測試前不可稱為 production-ready。

## 7. 容量與維護
GitHub 普通 Git 單檔硬上限通常 100 MiB；實作保守 90 MiB 預檢、單次 push 容量檢查（正式開發需核對當時官方限制）。v1 超限拒絕，後續可做加密後分塊與校驗或其他 storage provider。完整 bundle 首次/定期 checkpoint；日常增量，保留所有必要前置鏈。密文難以差異壓縮，刪除 working tree 檔案不會清除外層 Git 歷史。v1 只顯示容量估算與警示，不自動刪歷史；未來新 storage repo 世代輪替須先驗證完整復原、所有裝置確認切換及保留備份。不得依賴破壞性 GC 解決容量。

## 8. UI 與 CLI
UI 使用繁中，桌面清單、搜尋、多專案批次操作、每 branch ahead/behind、dirty、未支援狀態、上次遠端確認時間、來源裝置、容量、錯誤詳情。離線狀態標記 stale。專案設定：路徑、UUID、branch allowlist、授權、storage、配對。同步歷史：時間、裝置、操作、base/target SHA、大小、結果、operation ID；Pull 記錄在本機，跨裝置發布 Pull receipts 為選配，未上傳不可當共享事實。歷史瀏覽/復原優先用獨立分支/目錄。設定：storage 私有檢查、金鑰指紋、復原、診斷。先提供 HTML UI 草版審核，禁止把 mock 當成功實作。
CLI 建議 `amagi-sync status --repo PATH`, `push`, `pull`, `fetch`, `history`；JSON output、exit codes、錯誤標準化，無互動時安全失敗。SourceTree 先使用正常本機 Git + Custom Actions 呼叫 CLI，實測參數與路徑 quoting；Remote Helper P2 POC（`git-remote-amagi`），未驗證前不宣稱原生 Push/Pull 已支援。

## 9. 里程碑
M0：Git bundle 完整/增量、兩份 clone、私鑰配對、storage non-fast-forward 競態 POC，SourceTree Custom Actions POC；提交測試證據與架構決策。
M1：CLI 端到端完整及增量同步、首次 clone、ref 安全、加密 manifest、原子發布、錯誤/中斷恢復。
M2：桌面 UI、多專案、多分支 allowlist、批次、歷史、金鑰管理、容量警示、installer。
M3：安全測試、兩台 Windows 實機、復原、文件、release candidate；未達驗收不得發布。
P2：Remote Helper、Workspace Snapshot（隔離 ref 保留 staged/unstaged/untracked）、LFS/submodule、其他後端、Agent 交接。先評估再開發，不能自動同步秘密或登入 session。

## 10. 參考
- https://git-scm.com/docs/git-bundle
- https://git-scm.com/docs/gitremote-helpers
- https://github.com/FiloSottile/age
- https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-large-files-on-github
- https://docs.github.com/en/repositories/creating-and-managing-repositories/repository-limits
- https://v2.tauri.app/security/
以上架構尚未實作與驗證；版本、平台限制需在 M0 核實。優先確保資料完整性而非功能數量。
