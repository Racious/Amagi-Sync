---
title: Amagi Sync 0.2.1 路徑正規化獨立審查
type: review
date: 2026-12-15
reviewer: Codex 互動式
---

# 目前狀態

r1 已交主導方 Claude 評估。R1 待處理、B1 待釐清，尚未裁定。指紋與基準見 r1。

<!-- ROUNDS -->

## r1

### 版本與範圍

- amagi-sync main，HEAD、本機 origin/main 與 v0.2.0 解參照均為 fdb0d28e0ad5b48b7fdea7532b2cb509523cfc58。git diff fdb0d28 比對未提交工作目錄。未查遠端。
- 交辦單 `.amagi/reports/2026-12-15-path-normalize-brief.md` r1 表列 11 檔指紋進出場均相符。另有軌跡 dc38a0d4ff9c，排除。無 staged。實查未追蹤含 brief 與本報告（進場先建檔首），無其他未追蹤交付檔。驗證前後 index SHA-256 均為 0A35FBF817005D5BB299B5C33470C12ABDBFB06BFED3EBB0211622BBFDDEC9D5。

### 結論

本機磁碟的原始短名案例已有修正證據。建議先處理 R1，再由主導方釐清 B1 的驗收範圍。版號與發布說明擷取符合要求，未見計畫外交付變更。

### 必要修正

**R1〔中〕新建 UNC 目標會提前在登記階段失敗**。同類範圍內已查共 8 處服務入口，共用 1 處前綴處理。

- `crates/app-service/src/lib.rs:470–486,1118–1137`。當分享上的父資料夾存在、可 canonicalize 成 `\\?\UNC\server\share\parent`，而 new 尚不存在，舊版保留原始絕對 UNC 目標。新版對父層取 canonical 再接 new，統一去掉前四字元，得到 `UNC\server\share\parent\new`。Windows Rust 合成 PathBuf 實測 is_absolute() 為 false。未連線實測分享。
- 桌面 core.rs:139 僅在轉換前檢查，CLI app.rs:367 直接進服務。首次取回不論有無錨點都進 journal/src/lib.rs:693,708–711，因非絕對路徑遭拒，尚未進入引擎。已存在 UNC 原有同錯，這次擴及尚未建立的目標。舊版可過登記，後續查詢仍有既有問題。此路徑有防護，沒有證據顯示會寫進目前目錄。
- 保留最深已存在上層的策略，依 Windows Prefix 分類，把 VerbatimUNC 還原為雙反斜線開頭的 UNC，只對 VerbatimDisk 去一般前綴，其他特殊前綴避免降成相對路徑。成本集中在單一轉換與測試，須避免改變一般磁碟與長路徑語意。補合成分享根、子目錄、接回末段、磁碟根與絕對性斷言，另在獲准的測試分享驗 restore 與查詢。

### B1 需裁定的驗收邊界

- `lib.rs:473–479` 原樣保留尚不存在的末段。Windows 實體測試中，建立前分別傳 NEWREPO、NewRepo，結果不同。以 NewRepo 建立後再查，兩者相同，但 NEWREPO 的前後值不同。故「任意寫法在建立前也相同」未達成。新測試 service.rs:599 起僅變動既有父層。
- 正常 restore 使用登記拼法作為目標（sync-core/src/lib.rs:2252,2325），沒有重現其自行變更末段大小寫。若驗收指這條流程，建議明訂建立時沿用輸入末段，補建後以不同末段大小寫查詢，並收斂 CHANGELOG.md:37 與函式註解。若要求任意拼法預先相等，須另定比較鍵與保留實際檔名的契約，直接全轉小寫會改變既有 canonical 結果且有區分大小寫目錄碰撞風險。未將此列為已重現的 restore 失敗。

### 完成度與驗證

- 已核對 lib.rs:901,922,1014,1118,1163,1552,1572 與 available.rs:76。正式與暫存登記、五個 project_by_path 呼叫均沿用正規化結果，journal:844–846 精確比對。sync-core/repo.rs:369 雙邊取 canonical。未見漏列的同類入口或另一條新建前登記流程。
- 隔離 TEMP，以 rustc --edition 2021 probe.rs（1.95.0）編譯原函式，僅以 io::Result 與同型錯誤映射取代服務錯誤包裝。執行 probe.exe 加入合成父目錄的真實 8.3 ShortPath，退出 0。短名、父層大寫含 skip\.. 與尾分隔符、同磁碟 C: 相對、一般相對共四組皆前後一致，建後與既有 canonical 去前綴相符，根為 C:\。第五組見 B1。UNC 僅模擬 canonical 回值及後續拼接。exists() 若因權限失敗會繼續上溯，可能保留未解析拼法，未實測 ACL、跨磁碟相對及不存在的磁碟。
- 大小寫測試涵蓋相同的父層解析機制，另有 restore 後兩種寫法的 status、history 斷言。可在磁碟提供不同短名時加條件式 8.3 回歸，無短名時保留固定大小寫案例。無須以短名可用性作所有環境的先決條件。
- TEMP 副本離線執行 node scripts/check-versions.mjs v0.2.1（13 處一致，退出 0）、node scripts/extract-changelog.mjs 0.2.1（53 行，退出 0）。逐項核對兩份 Cargo.lock 各 8 個本地套件，只有版號改為 0.2.1。原節內容保留，未發布原因、升級、首版更新器及 D22 一致。舊登記未遷移，未見移除專案入口。
- 軌跡 1384–1395 有步驟摘要、舊版反測與補跑紀錄。一般 TEMP 292/1，單跑三次成功，短名 293/0 為主導方紀錄。TASKS.md:389,524 支持有同型失敗，未證實同根因。軌跡未逐項保留完整命令、退出碼、短名環境與前後指紋，無法獨立證實歷次執行及其他寫入。未重跑完整 workspace、桌面、前端、實機、CI 或查遠端 Release。隔離探測未執行完整服務。外部程序與短暫寫入不在快照證據內。

### 接手

請主導方逐項評估 R1、B1，將裁決、同類掃描、修正與驗證證據及下一步寫入 `.amagi/reports/2026-12-15-path-normalize-resolution.md`。驗收範圍取捨請呈老爺裁決。

### 交辦單基準

`.amagi/reports/2026-12-15-path-normalize-brief.md` 自標記行起 N=78，原始位元組 SHA-256 `3abe684d7363b5b43d7244fe365dede3672804c4c432ab3f8bfbc68afece1895`。
