---
title: Amagi Sync M2 B 段最小桌面視窗 r1 獨立審查
type: review
date: 2026-12-07
reviewer: Codex desktop（互動式獨立審查）
project: amagi-sync
round: r1
---

# 結論

**有 2 項中度問題須先修正，才符合「不製造成功假象」的驗收。** 最小視窗功能已有實作，沒有發現必須重做 UI 架構的理由；但目前會漏報多分支的未完成項目，且整體重新整理失敗時仍保留舊的「已同步」狀態。未發現本次新增的資料破壞或任意 shell 路徑。

本報告只審不改；未修改受審程式、設定、軌跡或既有成果，未 commit／push，未對真實遠端寫入，未修改 Git config。

## 實際版本與範圍

- 交辦：`.amagi/reports/2026-12-07-m2-desktop-min-r1-brief.md`，已完整閱讀。
- 分支 `main`；實查 HEAD 與本機 `origin/main` 均為 `956a6b51bffafeb03fcc219687f147d35944c0bf`；未 fetch 遠端。
- 比較：該 base 對目前工作目錄；無 staged。受審為 `.gitignore`、`Cargo.toml`、`ARCHITECTURE.md`、`TASKS.md` 的修改，加交辦所列 `desktop/` 22 個新檔，共 26 檔。
- `.amagi/workflow-state.md` 的修改與 brief 本身只作背景／證據；不納入產品 diff。其餘排除項依 brief；`crates/` 僅唯讀追查既有契約與防護。
- 依據：`PROJECT_PLAN.md`、`ACCEPTANCE.md`、`docs/UI_DESIGN.md`，並以交辦已收斂的最小視窗範圍判定；不要求補齊完整原型。
- 關鍵檔 SHA-256：

| 檔案 | SHA-256 |
|---|---|
| `desktop/src/App.vue` | `f11b84700103183d5a9412dd31e4b3782da7ac39cc92937915d830ae3e6b1003` |
| `desktop/src/api.ts` | `4c1947515f9786726982e7e4b904d206ad2f47b228469b8913a7908004c26e9f` |
| `desktop/src/text.ts` | `c00194a057668ab27e93f7220924af6477d07519f579c357947e51cf7e33a32e` |
| `desktop/src-tauri/src/lib.rs` | `cc2f20b443d3b3ae0ee77a2df3eba42f1f893766367b8bf6ee6e4e294796e8d0` |

# 必要修正

## R1［中］專案狀態與 Push 訊息忽略逐 ref 差異，部分完成會被呈現為成功／已同步

- **位置**：`desktop/src/text.ts:14`、`:29`、`:85`；`desktop/src/App.vue:104`；`desktop/src/api.ts:83`。
- **觸發**：由 CLI 登記多分支／tag 的專案，在視窗操作。只要目前主要分支已相等、其他分支仍領先／落後／分歧／尚未發布，`stateOf()` 除 tag conflict 外不看逐 ref 差異，仍回傳綠色勾號「已同步」。此外，核心允許可發布分支成功、其他分支被略過；此時 `outcome = published` 不代表全部 refs 成功。
- **錯誤路徑**：Rust 的 `PushReportDto` 有 `outcome` **及 `refs`**（`crates/app-service/src/dto.rs:274`）；TS `PushReport` 只有 `outcome`，`App.vue` 又僅傳 `report.outcome` 給 `pushMessage()`。結果只顯示「已發布第 N 代，並已確認保管庫可讀」，未提示被略過的 ref。重新查狀態後，主要分支相等又會被標成整個專案「已同步」。兩個呈現缺口同屬漏用逐 ref 契約，合併提報。
- **影響**：使用者可能誤認專案所有選定分支都已傳妥，回家後才發現缺少提交；落後或分歧分支也沒有必要的處理提示。核心沒有錯誤覆寫，問題在桌面端把局部結果當成整體結果。
- **獨立證據**：
  1. 在 repo 外建立合成專案及本機 bare 保管庫，以 CLI 登記 `main`、`dev` 並發布；將 `dev` 退回一個 commit，`main` 新增一個 commit，再 Push。
  2. 實際核心結果為 `Published { generation: 2, checkpoint: false, attempts: 1 }`，同時 `refs/heads/dev = behind(1)`、`refs/heads/main = published`。後續 status 為主要 `relation = Equal`，逐 ref 的 dev 仍為 `Behind(1)`。全程沒有真實遠端。
  3. 直接執行當前 `App.vue` script 與 `text.ts` 的轉譯結果，以符合 DTO 的合成輸入驗證：部分發布仍得到 `tone: ok`；主分支相等、次分支分別為 ahead／behind／diverged／未發布的 4 種情境，全部顯示「已同步」。這是函式實測，未冒稱原生視窗端到端測試。
  4. 既有核心測試 `crates/sync-core/tests/multi.rs:242` 明確規定 behind 可被略過、ahead 仍發布；服務層 `batch_status()`（`crates/app-service/src/lib.rs:222`）也會把含受阻 ref 的 Published 判為 Partial。不是假設核心會產生不合法組合。
- **反證結果**：雖然視窗的加入表單只接受一個分支，但清單載入所有 CLI 已登記專案，並直接顯示 `project.branches`；不存在「桌面只允許單分支專案」的防護或已確認需求。不能以表單單分支排除此路徑。
- **修正方向**：補齊 Push／Pull report 的逐 ref 型別，結果呈現接收完整 report，明示成功、略過／受阻的 ref 與下一步。專案狀態也須彙總整個 allowlist，或直接列出各 ref；只有所有相關 ref 確認相等時才顯示整體「已同步」。不必導入完整原型或偏移計。
- **驗收**：至少覆蓋「主分支 equal、次分支 ahead／behind／diverged／未發布」與「Published ＋其他 ref 受阻」；同時保留單分支、全部成功與 stale 顯示的回歸案例。

## R2［中］整體重新整理前置查詢失敗，舊狀態仍以 fresh 呈現

- **位置**：`desktop/src/App.vue:60`–`:88`，以及 `:179` 起仍渲染既有專案清單的條件。
- **觸發**：畫面曾成功載入，之後 `app_info` 或 `list_projects` 失敗，例如裝置公開資料讀取錯誤、資料庫不可讀；失敗發生在重建 rows 與逐列查狀態之前。
- **錯誤路徑**：`loadAll()` catch 只寫入 `fatal`；舊 `info`、`rows[].view` 仍保留，`view.kind` 仍為 `fresh`。`exclusive()` 結束後 busy 恢復 false，清單繼續顯示舊的「已同步」，沒有未確認標記。全域錯誤橫幅未使舊狀態失效。
- **影響**：使用者按重新整理後查詢失敗，仍看見貌似本次確認過的狀態，違反本次明定的「取得狀態失敗不殘留舊狀態」。
- **獨立證據**：執行當前 App script，先讓完整載入成功，再分別注入 `appInfo()`、`listProjects()` rejection。兩次均觀察到 `fatal` 有錯誤，但列仍為 `fresh`、「已同步」、busy=false。對照組直接讓 `projectStatus()` 失敗，`refreshRow()` 會正確把 view 清為 null，說明缺口只在整體載入前置路徑。
- **修正方向**：整體載入開始或失敗時，使既有列的狀態失效；可保留專案名稱，但清除 view／確認列，顯示未能取得狀態。若選擇保留快取，須明確標成未確認並保留確認時間，不能沿用 fresh。補入上述兩條失敗路徑的測試。

# 其他審查重點與完成度

| 項目 | 判定與證據界線 |
|---|---|
| 最小視窗功能 | 清單、狀態、重新整理、Push、Pull、以絕對路徑加入專案均有實作；init／配對／restore／輪替留 CLI 符合收斂範圍。R1、R2 阻擋狀態正確性驗收，不等於整個桌面未實作。 |
| `allow_dirty` | 一般按鈕送 false，只有確認按鈕（`App.vue:266`）送 true；函式驗證確定首次拒絕不會自行重送。取消不呼叫 API。確認授權的是「只同步已提交內容」，不是固定 commit；其後服務重新取得鎖、核心重新 preflight／fetch／判斷，不使用舊狀態直接發布。沒有發現正常 UI 路徑繞過確認。 |
| 型別逐欄 | 已宣告的 AppInfo／Project／Relation／RefStatus／StatusView／Rotation、11 種 PushResult、12 種 PullResult 與 5 種 ErrorKind 的 tag／欄位名稱相符；text 的 switch 涵蓋這些現有變體。但並非完整鏡像：Status.fetched 省略 `storage_head`、`applied`、`refs`，PushReport／PullReport 省略 `refs` 及其結果型別。前者是未使用欄位的子集，後者造成 R1。 |
| 非預期錯誤形狀 | 字串與無 kind/message 的錯誤會轉 failed；但有這兩個屬性便直接斷言型別。注入 `{kind:'unknown', message:'x'}` 時 errorMessage 回 undefined。當前 Rust 固定輸出 5 種已處理 ErrorKind，未建立此畸形物件在目前正常 IPC 的可達來源，因此不另列必要缺陷；勿宣稱已有完整 runtime schema 驗證。 |
| Tauri 安全 | 六個指令皆是明確參數／DTO；無 shell、FS、HTTP plugin，無 v-html／遠端頁面來源；CSP 限制 script、connect、form。絕對路徑本身不等於任意檔案能力：Push／Pull／status 經服務 normalize 與已登記專案查找，Push 仍經 Private 檢查。project_add 的任意絕對路徑登記是所需功能，`.git` 存在檢查不是完整 repo 驗證，後續引擎仍會拒絕不支援內容。 |
| capabilities 的界線 | `core:default` 是一組核心權限，不能解讀為只允許六個自訂指令；Tauri 自訂 invoke_handler commands 預設可被應用視窗呼叫，capability 也沒有替這些命令限制 repo 路徑。因此本案安全邊界仍在本機受信任前端與 Rust 服務檢查。目前單一主視窗、沒有遠端 capability，未發現可達的額外危險操作。[官方 capabilities](https://v2.tauri.app/security/capabilities/)、[core 權限](https://v2.tauri.app/reference/acl/core-permissions/)。 |
| CLI 共用鎖 | 新建 Service 不會換鎖：相同 AMAGI_SYNC_HOME／預設目錄對應同一 `amagi.lock`，Service 在整段操作持有 OS 檔案鎖；不是只靠前端 busy。不同資料目錄本來是不同實例，不在同一鎖範圍。既有新增測試涵蓋鎖持有時 push/pull 回 Busy；本輪未重跑原生 UI 與 CLI 競爭。 |
| panic／結果未知 | blocking 的 JoinError 轉 failed 並要求重新整理，沒有轉成功。核心 PublishUnknown 以失敗型訊息承載其未知原因，也不會落入 Published 文案。這不等於證實所有中斷恢復情境。 |
| 計畫覆蓋 | 四個 tracked diff 與 22 個新檔對應 B 段步驟，未見未交代的程式變更。TASKS 回填先前引擎驗證摘要有 B5 文件更新涵蓋與舊 resolution 指針；本輪不替該歷史驗證重新背書。 |
| 完成宣稱 | 主導方列出的 build、6 個 Rust 測試、clippy 與 release CDP 29 項是其驗證紀錄。本輪讀到 6 個測試原碼，但 `json_shapes_match_frontend_types` 只斷言少數單分支欄位，不能支持「逐欄完整一致」。29 項腳本／逐項原始輸出未隨交辦保存，無法獨立重跑或核驗全部斷言。 |

# 值得比較的方案

1. **逐 ref 語意放前端或共用服務層**：原案繼續由 text.ts 產生繁體中文文字可行；補完整 DTO、逐 ref 判定與少量 fixture 測試，改動較小。替代案是在 app-service 提供不含 UI 文案的「完整／部分／拒絕」分類，UI 與 CLI 共用，可減少與既有 batch_status 的語意漂移；成本是共用契約與 CLI 回歸範圍擴大。這輪可先採前者，避免為修呈現問題擴張引擎改動；文字共用並非必要。
2. **保留獨立 desktop 套件或納入 workspace**：現案讓引擎／CLI 的常用建置不必先產前端，符合最小交付；另一套 Cargo.lock、target、lint 的維護成本已明示，沒有因此必須改架構。納入 workspace 配合 default-members 可共用 lock／lint，但 `--workspace` 測試仍受桌面建置前提影響。建議本輪保留現案，交付檢查須明列兩套命令，不能以主 workspace 全綠涵蓋桌面。
3. **視窗關閉中的 Push**：`src-tauri/src/lib.rs` 無 close／exit 協調；前端 busy 只限制頁內按鈕。沿用現案的收益是簡單，但關閉可能留下尚未確認的發布，後續須用 CLI recover 查證；核心有 publishing／planned_commit 與 recover，不應直接推論會損毀資料。替代案在後端追蹤進行中操作，關閉請求先阻止／延後並說明「等待完成」，避免誤把關閉當成取消。成本是生命週期協調，長時間網路等待須另有清楚處理方式；需在發布前、發布後確認前分別做關閉驗證。本輪未實測此邊界，不把替代案列為已證實的資料安全必修。[Tauri ExitRequested API](https://docs.rs/tauri/2.13.0/tauri/enum.RunEvent.html)。

# 獨立驗證與限制

- **已執行**：26 檔範圍與指紋記錄、tracked diff 核對、DTO／服務／核心呼叫鏈追查；repo 外以 TypeScript 轉譯實際 App script／text.ts，執行 10 組探針（含失敗重現及對照組）。Vue reactivity 使用現有相依套件，掛載 hook／IPC 改為合成 stub；不是原生畫面驗收。
- **合成 Git 實測**：使用現有 `target/debug/amagi-sync.exe`，明確指定隔離 data-dir、合成 repo 與本機 bare 保管庫；所有提交者資訊只用程序環境值，不寫 Git config。第一次 sandbox 的本機 Git 傳輸失敗，未算成功；在新隔離目錄獲准重跑後，取得上列 Published＋Behind 與 Equal＋Behind 結果。
- **既有 binary 限制**：CLI SHA-256 為 `e1b09687c334643c196d0f8c3e0c36f3db8a708d748d006379c83a3cfa640f66`，本輪沒有從乾淨副本重建它。故將其作為輔助實測，核心契約另以本次讀取的原碼與既有測試原碼交叉確認；不把 CLI 輸出冒稱 Tauri DTO／原生視窗直接輸出。
- **未執行**：本輪未重跑 npm 完整 build、Rust 6 項／workspace 203 項、clippy、CDP 29 項；未測安裝包、視窗關閉／panic 故障注入、真實 GitHub、第二裝置及完整原生異常畫面。這些限制不影響 R1／R2 的函式與資料流證據，但不支持完整桌面驗收通過。
- **既有偶發失敗**：主導方已揭露全套四次中兩次失敗，只有其中一次具體定位到讀回 ls-tree／PublishUnknown。不能把「負載導致」當成已證實根因，也不因本次未改 crates 就斷言與交付完全無關；留給主導方追蹤，未增列為本次引入的缺陷。
- 審查探針、輸出與指紋均留在 repo 外的審查暫存目錄；本報告已內含重現條件及關鍵結果，不以暫存檔存在作為跨機接手前提。

# 接手

主導方請逐項評估 R1、R2（採納／部分採納／異議、理由及嚴重度），修正後記錄多分支與兩種整體載入失敗的驗證證據；另外裁定視窗關閉策略與驗證安排。裁決、修正證據及下一步寫入：

`.amagi/reports/2026-12-07-m2-desktop-min-r1-resolution.md`

本報告不代替主導方裁決，也不宣稱修正已完成。
