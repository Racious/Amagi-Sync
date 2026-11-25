# 開發啟動 Prompt

請依照本專案的 PROJECT_PLAN.md、AGENTS.md、CLAUDE.md、ACCEPTANCE.md 開發 Amagi Sync。先檢查 repo 現況，建立 TASKS.md、ARCHITECTURE.md、DECISIONS.md，依 M0 開始做隔離技術驗證：完整/增量 Git Bundle、age 加密、雙裝置還原、storage 並行 Push 防護。另提供 standalone HTML UI 草版供我確認。核心 POC 不必等待 UI 審核；正式 UI 待確認後實作。

第一版以已 Commit 版本同步為主，GitHub Private 只放密文，不需要自架服務；不改原始 Git remote，不推送公司 origin。未 Commit 工作區、Remote Helper 留待後續。所有測試使用合成資料與隔離 repo，不得擅自對外 push 或使用真實公司原始碼。請提供實際測試證據、已知限制與風險，依里程碑交付。未經核准不 commit 或發布受審專案成果。
