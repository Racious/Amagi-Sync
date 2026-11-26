---
title: Amagi Sync M1 同步核心 r2 獨立複審
type: review
date: 2026-11-26
reviewer: Codex desktop（互動式獨立審查）
project: amagi-sync
round: r2
---

# Amagi Sync M1 同步核心 r2 獨立複審

## 結論

**R1、R2 在本輪範圍可關閉；R3 部分修復，仍有一項中風險必要修正。** 一般發布後讀回失敗已正確保留 Unknown，合法後繼發布亦可確認；但「記錄 Unknown 本身失敗」仍會逃回通用錯誤分支，被寫成 Failed，失去 recover 查證資格。

原有 sync-core／keystore 測試獨立執行 **30 通過、0 失敗**。另補 8 項隔離驗證，**7 通過、1 失敗**；唯一失敗為下列 R3 殘留缺口。未發現本輪其他必要修正，不重開 r1 已裁決的範圍限制。

## 版本與範圍

- 完整閱讀交辦單：`.amagi/reports/2026-11-26-m1-core-r2-brief.md`，及 r1 brief、review、resolution；核對 D16、必要上下游契約與專案約束。
- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`；分支 `main`；HEAD `aec08e4ce9ac90c99a423524274065098a8a9858`；受審成果未提交，含未追蹤檔。
- 開始與結束核對：交辦指定 **21／21** 檔案大小與 SHA-256 前 12 碼均相符，無快照漂移。
- 相對 r1 隔離副本，crates 中僅 CLI app、keystore lib／tests、sync-core lib／tests 五檔有差異，另審 DECISIONS.md 的 D16。r1 副本中的審查方 probe 不當成產品刪除。未重新全面審查未變更的 crypto、storage、journal 或 poc。
- 受審 repo 僅新增本報告；未修改受審成果、workflow、resolution，未 apply 修正、commit／push、更新 Vault 或操作外部資料。
- 本輪自建隔離副本：`D:\projects\agent\Amagi Sync\.review-m1-core-r2-independent`。未使用既有 `.review-m1-core-r2` 的輸出作本輪執行證據。

## 必要修正

### R3 殘留［中；錯誤注入已重現］Unknown 寫入失敗後仍會被終結為 Failed

- **位置**：`crates/sync-core/src/lib.rs:688–695`（尤其 690–691 的 `finish_op(...Unknown...)?`）；外層 `:640–650`（647 的通用錯誤分類）。同型的 publish 結果未知分支在 `:704–711`，可一併處理。
- **觸發條件**：`publish_prepared` 已成功；`confirm_published` 失敗；接著持久化 Unknown 的 journal 寫入出錯，而外層後續寫入可以成功。
- **錯誤路徑**：內層 `?` 提前回傳 `SyncError::Journal`，沒有機會構造 `PublishUnknown`；外層只豁免 `PublishUnknown`，因此把這次已產生遠端副作用的操作分類成 Failed。`Journal::finish_op` 允許 Publishing → Failed，且 `unfinished_ops` 排除 Failed，沒有其他防護挽回查證資格。
- **證據**：隔離測試 `review_r3_unknown_journal_write_failure_keeps_recovery_eligibility` 使用真實 GitStorage 發布合成內容；provider 僅在成功發布後使讀回失敗，並在該合成 SQLite 加一個 trigger，精確令 Unknown 更新報錯，允許後續更新。產品原始碼未改。實際輸出：

```text
R3_JOURNAL_FAULT result=Err(Journal(...synthetic Unknown journal write failure...)) remote_delta=1 journal=Failed pending=0
R3_JOURNAL_FAULT reopened_recover_count=0
assertion failed: A published operation must stay recoverable even when persisting Unknown fails
left: 0
right: 1
```

- **影響**：仍違反 R3「推送成功後確認失敗不得記 Failed、重開可查證」。遠端已多一個 commit，但本機歷史顯示 Failed，recover 不再處理。未觀察到資料損壞或重複發布。
- **證據界線**：這是針對可達錯誤分支的確定性故障注入，trigger 只存在於合成測試資料庫；不是聲稱正式 schema 有該 trigger，也未以實際磁碟故障／SQLite 暫時鎖定重現。本 finding 是錯誤處理契約缺口，非正常環境必然發生的故障。
- **修正方向**：發布結果不確定／已成功的事實，不應依賴「Unknown 是否成功落盤」才傳到外層。此時即使 Unknown 寫入失敗，也須保留已持久化的 Publishing 與 planned commit，並避免外層補寫 Failed；錯誤回報可同時攜帶確認錯誤及 journal 錯誤。無須重發。保留真正計畫失敗／確定被拒的 Failed 分類。
- **驗收**：加入上述 journal 寫入錯誤反例；斷言操作仍在 unfinished_ops，移除故障後重開 recover 能認出既有 planned commit，遠端 commit 數不增加。一般 Unknown 與真正 Failed 的回歸須維持。

## R1–R3 關閉判定與完成度稽核

| 項目 | 判定 | 證據與界線 |
|---|---|---|
| R1／D16 | **可關閉** | `open_manifest_at:390–412` 在驗簽後，以本專案 journal 的 digest 作唯一撤銷放行錨；Fetch、verify_chain 中間代、plan 與 recipients_changed 均經同一入口。未記信任點不會放行，project_id／選定分支仍另驗。原三項回歸通過；補驗「最新由仍可信裝置簽署，但中間代由已撤銷者簽署且未接受」會拒絕；重建 journal 後同一撤銷簽章會拒絕；把已接受密文重放到另一專案也會拒絕。沒有擴採方案 B／C。 |
| R1 keystore／CLI | **符合本輪變更** | `revoked` 經 serde(default) 相容舊 JSON；裝置撤銷後保存公鑰，contains 也涵蓋 revoked，因此同 device_id 不能重新配對；復原金鑰撤銷直接移除。原 Windows keystore 5 項及補充 2 項通過。CLI 載入 full trust set、list 顯示 revoked 僅靜態核對，未重跑 CLI 端到端。 |
| R2 | **可關閉** | Equal 先比對末物件排序後 recipients 與當前裝置＋復原集合；與 plan 的 checkpoint 比較基準一致。非空物件及首個 Full 由 manifest validation 約束。集合改變走一般完整 bundle／generation + 1／previous digest 路徑；Behind、Diverged、Unrelated 分支保留。原無新 commit 配對、撤銷輪替測試通過；補驗新增復原收件者無新 commit 也可 checkpoint／還原，且 Behind 即使集合不同仍拒絕、遠端不變。集合不變 Equal 仍 no-op。 |
| R3 一般確認與 recover | **已修復主要反例，但整項尚未關閉** | 原讀回故障回歸通過：Unknown、planned commit 保留、重開 recover 成功、不重發。補驗 A 推送後 B 立即合法接續同專案發布，A 的確認仍成功；確認使用精確 prepared commit 的 ancestry，並非只比較 generation／專案 tip。補驗 recover 無 planned commit、以及確定未落地 commit 都 Failed；原遠端分支消失測試通過，保留查證資格。Unknown 寫入錯誤仍有上列缺口。 |

- D16 的行為宣稱與程式、原測試及補充驗證相符。verify_chain 仍採既定 TOFU 邊界；本輪未將其擴稱為新裝置可驗完整歷史撤銷政策。
- r1 resolution 對 R2、一般 R3 的敘述有對應證據；「任何確認失敗記 Unknown」需限縮或完成上述修正後才能全稱。
- 遠端分支消失的 recover 分支回傳 Unknown，但未改寫既有 journal state；若先前為 Publishing，持久化仍是 Publishing。它仍列於 unfinished_ops，可再次查證；本輪不將這個可恢復的狀態差異另列必修。
- 新增六項產品回歸使用執行時測試金鑰、tempdir、本機 bare storage，錯誤由 wrapper 注入；未見 GitHub／公司 remote 存取。主導方的「workspace 100 項、fmt／Clippy、五項突變皆捕捉」仍按原交辦視為主導方陳述；本輪沒有重演五項突變或獨立重跑完整 workspace。

## 實際執行與驗證限制

- 讀取：UTF-8 讀取 skill、交辦與相關規範；執行 `git status --short`、`git branch --show-current`、`git rev-parse HEAD`，以 `Get-FileHash -Algorithm SHA256`／檔案大小核對快照；`git diff --no-index` 比較 r1 隔離副本與本輪受審檔案，並以全 crates 檔案雜湊找出差異。Vault 僅作本機背景閱讀，未同步遠端；現況以本輪 repo／brief 為準。
- 在隔離副本先保留產品原始碼與原測試不變，執行：
  - `cargo test --offline --locked -p amagi-sync-core -p amagi-keystore`。
  - 第一次 sandbox TEMP 路徑含 `#`，sync-core 25 項在 setup 的 URL 驗證失敗；改用副本內 TEMP 又因路徑含空白而在同處失敗。keystore 5 項通過。保留 `tests-original.txt`、`tests-original-local-temp.txt`，不把這兩次當成功。
  - 經工具核准在標準 Windows 暫存環境執行同一指令：**sync-core 25／0、keystore 5／0，exit 0**，輸出 `tests-original-elevated.txt`。
- 之後只在隔離副本新增 probes：sync-core 的 `tests/review_r2.rs` 複用原測試 helpers，並在副本 dev-dependencies 加入已快取的 rusqlite，讓故障注入只作用於合成資料庫；副本 lockfile 相應更新，受審 Cargo 檔案未改。
  - `cargo test --offline -p amagi-sync-core --test review_r2 review_ -- --nocapture`：**5 通過、1 失敗，exit 101**；25 個複用的原測試被 filter 排除。輸出 `probes.txt`，唯一失敗為 R3 journal 寫入缺口。
  - `cargo test --offline --locked -p amagi-keystore --test review_r2`：**2 通過、0 失敗，exit 0**，輸出 `keystore-probes.txt`。舊檔相容測試驗 serde 解碼，不是舊版程式實際產出的 DPAPI 檔案升級演練；原 DPAPI 保存／載入測試另已通過。
- 產品差異、錯誤傳遞、簽章／digest 與 project_id 綁定、recipients 比較、CLI wiring 為靜態審閱；動態範圍以以上原測試及八項 probe 為限。未另外執行 fmt、Clippy、release build、全 workspace／CLI 測試、真實斷電／磁碟錯誤、GitHub、SourceTree、兩台 Windows 或五項突變。r1 已揭露未測項不變。
- 本輪結論不代表完整 M1／release gate 驗收。

## 接手

請主導方評估 R3 殘留項（採納／部分採納／異議、理由與嚴重度），將裁決與修正／驗證證據寫入 `.amagi/reports/2026-11-26-m1-core-r2-resolution.md`，附下一步。R1／R2 無須因本 finding 重做；R3 修正後聚焦複驗 journal 故障、一般 Unknown、合法後繼發布與真正 Failed 分類。天城未代填 resolution 或修改受審實作。
