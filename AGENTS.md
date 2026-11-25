# Amagi Sync Agent Instructions

先完整閱讀 PROJECT_PLAN.md、ACCEPTANCE.md。本文件適用 Codex、Claude 與其他開發 Agent。使用繁體中文記錄設計決策、測試結果與交付說明；程式識別字英文。

## 執行順序
1. 檢查既有 repo、工具版本、工作區狀態；不覆蓋現有修改。若為空 repo，先建立最小 POC 與 ARCHITECTURE.md、DECISIONS.md、TASKS.md，列出假設及未解風險。
2. 先做 M0：用合成 Git repo 驗證 bundle、age、增量還原及 storage non-fast-forward 競態；不能用真實公司 repo 或自動對外 push。需要真實 GitHub 測試時由使用者提供明確核准的測試 repo。
3. 先產出 standalone HTML UI 草版供審核，不將 UI mock 當實際功能。核心 POC 可平行進行；正式 UI 風格待確認。
4. 依 M1–M3 逐步實作，先核心/CLI 再 UI。每階段執行 ACCEPTANCE.md 對應測試，記錄實際指令、結果、未測項目。不可假造測試成功。
5. 每階段交付摘要、修改檔案、風險、下一步。未經指示不得 commit、push、release 或修改使用者 Git remote；允許在隔離測試 repo 進行測試 commit。

## 強制約束
- 保留原生 Git；不以檔案覆蓋代替 merge；不執行 reset --hard、clean -fd、force push、破壞性歷史清理或自動 stash。
- 只同步明確選定及授權的 repo/refs。未提交工作區不得默默丟棄或宣稱已同步。預設不支援 LFS、submodule、shallow/partial clone，必須明確提示。
- storage repo 僅可含密文及固定 allowlist 公開說明；金鑰、token、原始碼、專案名稱不得進入明文 storage/log。不得繞過公司安全規範或 DLP。
- 採用成熟加密與簽章 library；不能發明加密算法。簽章、回滾、依賴、並行寫入與失敗復原必須測試。
- Rust process argv，不經 shell 拼接；所有路徑與 refs 驗證；Tauri 最小權限。禁止任意命令橋接。
- 前端不得放金鑰或 token，SQLite 不保存明文 secret。使用系統 credential store，避免敏感錯誤輸出。
- 架構擴充性：核心不依賴 UI，StorageProvider 具有原子發布語意；測試可用本機 bare remote 代替 GitHub。
- 不在未驗證前宣稱 SourceTree 原生 remote helper 相容、無損同步或 production-ready。

## 品質要求
Rust fmt/clippy/test；前端 typecheck/lint/test/build；整合測試與 Windows 實機測試分開。以 Git commit SHA、tree SHA、refs、worktree/index 狀態與遠端發布狀態作驗收依據。不得只測 happy path。測試 fixtures 不含真實敏感資料。遇到架構矛盾先更新 DECISIONS.md，說明取捨，必要時請使用者決策。
