# Amagi Sync — 驗收與測試清單

所有案例使用合成 repo、測試金鑰、隔離 storage。實際 Windows / GitHub / SourceTree 結果不得由模擬測試替代。每項記錄 PASS/FAIL/NOT RUN 與證據。

| ID | 驗收案例 | 預期 |
|---|---|---|
| G01 | 初次完整 bundle，新裝置 clone | SHA、tree、選定 refs 一致，fsck 通過 |
| G02 | A→B→A 多輪增量 | 歷史完整、無多餘 merge commit、只傳必要物件 |
| G03 | 已 push Gitea/GitHub 未 push origin | Amagi 仍依自身 refs 判定並同步 |
| G04 | ahead/behind/equal/diverged/unrelated | 狀態正確；分歧及無共同歷史不覆蓋 |
| G05 | dirty/staged/untracked | 明確警告；Pull 阻止；Push 若允許只同步 committed 且需明確確認 |
| G06 | 刪檔、rename、binary、unicode、空格路徑 | tree 一致；無命令注入 |
| G07 | 多分支、選定 tag | 僅 allowlist refs；不自動切分支 |
| G08 | missing prerequisite | 補齊或安全失敗，不改工作區 |
| G09 | LFS/submodule/shallow/partial/unborn | 明確拒絕或顯示未支援，不假稱完整 |
| G10 | merge/rebase 進行中 | 停止，原狀態保留 |
| G11 | origin/upstream/config | 前後一致，不對公司 remote 寫入 |
| S01 | 正確/錯誤/撤銷金鑰 | 正確可解密；錯誤安全失敗；撤銷裝置無法解新資料 |
| S02 | 密文、manifest、簽章竄改 | 拒絕，工作區不變 |
| S03 | 偽造發件人/未核准公鑰 | 拒絕 |
| S04 | 遠端回滾/manifest 分叉 | 已配對裝置偵測拒絕；新裝置要求可信 checkpoint |
| S05 | storage Git 全歷史掃描 | 不含明文原始碼、原始專案名稱、token、私鑰 |
| S06 | 金鑰備份與復原 | 新裝置成功；無金鑰不能解密 |
| S07 | 暫存清理與 crash recovery | 明文不進同步目錄，重啟清理殘留；不宣稱安全抹除 |
| S08 | 路徑 traversal/symlink/異常 refs | 拒絕，不越界寫入 |
| S09 | public repo / 無法確認 private | 禁止發布 |
| S10 | 未授權專案 | 禁止同步，不提供繞過企業控制功能 |
| T01 | 兩裝置同時 Push 同一分支 | 一方成功，另一方重新檢查並安全拒絕分歧 |
| T02 | 不同專案並行 Push | 不丟失 manifest，重算 storage HEAD |
| T03 | 網路斷線/上傳中斷 | 舊版本可用、沒有半發布 |
| T04 | Push 已成功但回應遺失 | operation ID 查明，避免重複發布 |
| T05 | 90 MiB 保守上限及磁碟不足 | 預檢停止，無半成品發布 |
| T06 | storage 依賴缺失/物件被刪 | 報錯，保留本機 |
| T07 | 多專案批次部分失敗 | 各專案結果明確，不顯示全數成功 |
| T08 | 離線/快取過期 | 標記 stale，不判定遠端最新 |
| U01 | SourceTree 檢視 log/diff/commit | 與原生 Git 一致 |
| U02 | SourceTree Custom Actions | Windows 實機驗證 repo 路徑及錯誤回傳 |
| U03 | 兩台 Windows 電腦不同路徑 | 正常往返；來源關機後可接續 |
| U04 | UI 同步歷史與錯誤 | 操作、時間、裝置、SHA、狀態正確；不洩露 secrets |
| U05 | 新機/既有 repo 還原 | 新機可重建；既有目錄不可被覆蓋 |
| U06 | 安裝、更新、解除安裝 | 不破壞 Git repo、金鑰及資料；明確提示備份 |

Release gate：M0 POC、核心安全與資料完整性測試、Windows 實機、GitHub private 測試與 SourceTree 實測均通過；未執行項目必須列出。Remote Helper 與 Workspace Snapshot 不屬於 v1 release gate，但不得對外聲稱已支援。
