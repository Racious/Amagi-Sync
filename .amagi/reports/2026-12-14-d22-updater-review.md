---
title: D22 自動更新與 CI 發布獨立審查
type: review
project: amagi-sync
topic: d22-updater
date: 2026-12-14
reviewer: Codex Desktop 互動審查
---

# D22 自動更新與 CI 發布獨立審查

## 目前狀態

- 最新輪次：r2
- 狀態：複審完成，R5 漏掃已示警，待老爺裁決續行
- 當前持有人：Claude（主導方）
- 結論：R1–R4 成立，R5 尚有矛盾，另需勘誤掃描紀錄。基準見 r2 末尾

<!-- ROUNDS -->

## r1

### 進場核對

交辦單 `.amagi/reports/2026-12-14-d22-updater-brief.md` r1。main HEAD = f5f09bc42e49be770c4d685e5593791a3c94a1bb，對照未提交工作目錄。git --no-optional-locks status --short --untracked-files=all、git diff --cached --stat、git diff f5f09bc 分檔及新增檔直讀。無 staged，18 M、5 ?? 的 git hash-object 前 12 碼進場及測試後均符合 13:45 表。另有軌跡與 brief，不算交付差異。測試後另見本報告。未改受審成果、索引、Git 設定或遠端，未讀私鑰。

### 核心結論

驗收 4 有可達的跨行程互斥缺口，驗收 2、5 有邊界待修。建議先處理以下項目再判斷發布。均屬本輪實作或文件，嚴重度供主導方評估。

### 必要修正

1. **R1 中｜未初始化時跳過共用鎖**（僅見此處）。`desktop/src-tauri/src/update.rs:63–85` 以設定檔不存在推定沒有操作。其實 `crates/app-service/src/lib.rs:554–555,614–616` 的 init、`src/invite.rs:412–459` 的 join 在 config.json 出現前已取鎖，join 還會建立鏡像與加入紀錄。此時另一視窗仍能從 App.vue:344 的背景提示安裝。反方向，未初始化時開始下載，另一行程可完成初始化、開始同步，安裝前不再查鎖。App.vue:72 的 busy 只管本視窗。不能由此推論已發生資料損壞。建議比照 init 建立資料目錄並一律取鎖，或未初始化只提示、明示何時可安裝。同步修正 DECISIONS.md:274。以空目錄兩個 handle 測先後兩方向、Busy、失敗後可重取。
2. **R2 中｜網路停滯可長期占住同步鎖**（範圍內已查，共 2 處，查詢與下載）。`update.rs:30–43,82–101` 先取鎖再查詢及下載。實查本機 tauri-plugin-updater 2.14.1 的 updater.rs:234,591–592,735,849–850 與 reqwest 0.13.5 async_impl/client.rs:300–315。預設無總時限，Update 另有獨立 timeout。若連線保留但不再傳資料，await 不返回，安裝中的 busy 與鎖都不能釋放，背景檢查也可一直占用 checking、禁止手動重查。正常 Err 或無新版返回會 drop，並非返回後漏鎖。分別限制查詢與下載等待，避免中斷已交接的安裝程式。用合成停滯回應驗證靜默、手動錯誤、busy 復原及重新取鎖。
3. **R3 中｜提示版本與安裝目標可能不同**（範圍內已查，共 2 處，首次安裝、再試）。`desktop/src/UpdatePanel.vue:36–47,74–94` 顯示 A 的版號與說明，錯誤後仍存 A。`update.rs:85–91` 重查若已換成 B 便直接下載 B。仍有按鈕操作，但使用者沒看過 B 的說明，進度標題仍是 A。保留 Rust 選版，後端記住該視窗上次提示的版本，重查不同就更新提示並等再次確認。測 A→B、A→無新版、失敗後重試換版。
4. **R4 中｜發布版號核對不完整**（範圍內已查，共 4 處主版號）。`.github/workflows/release.yml:39–45` 僅比對 tauri.conf.json 與 desktop/package.json。根 Cargo.toml:9 與 desktop/src-tauri/Cargo.toml:4 目前也都是 0.2.0，日後僅漏升 Rust 版號仍能通過此關。以 cargo metadata --no-deps 分別讀兩份 manifest 的本地套件版號，對預期同版的套件逐一比較，測各漏升一次。若允許獨立版號，應明訂範圍。
5. **R5 低｜說明與實際操作不一致**（範圍內已查，共 3 處）。ARCHITECTURE.md:97 寫先重查再取鎖，與 R2 相反。CHANGELOG.md:25 宣稱隨時可查，App.vue:523–538 須已初始化且取得版號，初始頁關閉提示後無手動入口。DECISIONS.md:275 寫僅 Actions 簽章，軌跡 12/14 有正式金鑰本機試簽。對齊鎖順序，將版本及檢查入口移出初始化條件或限定說明，區分正式發布與本機驗證。

### 六項驗收與證據

- **1** 端點符合 brief，內建值與指定 .pub 去尾空白相同。createUpdaterArtifacts、NSIS currentUser、passive 已配置。plugin updater.rs:902,933–941 先驗證下載內容再 install_inner。公鑰一致不代表產物驗簽通過。實際下載、驗簽、重啟及 U06 未證實。
- **2** 背景僅 check，安裝由按鈕啟動。text.ts 三態與錯誤分流有測試。非空 AMAGI_SYNC_NO_UPDATE_CHECK（含 0）會在查詢前返回停用原因，安裝重查同樣適用。drive.mjs:110,208 起只測停用，背景無提示斷言即使完全未發起查詢也可能通過。見 R2、R3、R5。
- **3** capabilities 僅說明變更，main 仍只有 core:default。三指令只取 AppHandle，無版本或 URL 參數。前端可呼叫安裝，點擊由 Vue 控制。保留 Rust 方案，沒有新增 process plugin 的需要。
- **4** 已初始化時 _lock 跨 await，Windows 正常交接後 plugin updater.rs:1037–1050 結束原行程，OS 釋放檔案鎖，不延伸至外部安裝器結束。新增 Rust 測試只驗錯誤字串，未直接測鎖。見 R1、R2。
- **5** v* 觸發、說明擷取、金鑰非空檢查、workspace／腳本／前端／桌面測試與建置發布順序已配置。非空不證明金鑰配對。CI、action 實際產物、latest.json 及發布可用性未證實。見 R4。
- **6** 未見同步儲存格式改動。以 Node 比較 Cargo.lock 前後套件名與版本，新增 31 組皆可從 updater 在鎖檔依賴圖追到，含跨平台項，非 Windows 實際編入數。journal 供 SyncLock、serde_json 改為正式相依。新增設定為公鑰、公開 URL 與 secret 引用。core.rs:68–80 只截第一行 200 字，測試不能證明所有錯誤均已去敏。本輪限既定控制與證據核對，未做漏洞探索、輸出注入測試、秘密搜尋、全歷史或公開前資訊稽核，無法據此證明全面不退步。

### 值得比較的方案

- 單 job 簡單，但 release.yml:20–27 的 contents: write 涵蓋整個 job。簽章變數明列於確認及建置兩步。可拆唯讀測試與受控發布、以 SHA 固定 action，增加快取及版本維護成本。TAG 經 env 引用，說明用固定 RELEASE_BODY_EOF 多行界定，建議使用每次唯一且確認不與正文重合的界定字串。直接公開省一步，草稿待確認安裝檔、簽章及 latest.json 齊備再公開可避免讀到尚未齊備的發布，增加發布步驟及失敗清理。
- 預設 features 包括 rustls-tls、system-proxy、zip。若確認只發原生 NSIS，可評估停用 zip 後重建驗證，代價是失去舊壓縮包相容性。現階段保留代理支援。

### 驗證與限制

隔離目錄 %TEMP%/d22-49d8cdec-aa13-47af-9521-9047b8bc3e36，Node v24.22.2，使用測試與相依副本、專案發布說明。無真實同步或遠端操作。

| 指令 | 關鍵輸出 | 退出碼 |
|---|---|---|
| node --test text.test.ts | 22 通過，0 失敗 | 0 |
| node --test extract-changelog.test.mjs | 2 通過，0 失敗 | 0 |
| node extract-changelog.mjs v0.2.0 | 45 行，較 12/11 多本次新增 5 行 | 0 |
| node extract-changelog.mjs v9.9.9 | 缺版停止 | 1，符合預期 |

未重跑 Rust、clippy、前端建置、e2e、簽署與實際升級。R1–R4 依靜態路徑判讀，未動態重現。未確認 12/11 e2e 中斷原因。未追蹤其他程序、瞬時寫入及 repo 外淨變化。步驟 1 金鑰裁決與步驟 2 省略 process 已有說明，其餘差異可對應步驟 2–6，未見另案變更。主導方已揭露紀錄自查不全、無送審前掃描表可核對。

### 接手

請主導方逐項評估採納、部分採納或異議，修正前依 D18 查同類，將理由、嚴重度、掃描表、修正與重驗證據及下一步寫入 `.amagi/reports/2026-12-14-d22-updater-resolution.md`。有異議或實質取捨先呈老爺裁決。

### Brief 基準

`.amagi/reports/2026-12-14-d22-updater-brief.md`，自唯一 ROUNDS 標記行首含該行起，原始位元組 N=114 個 LF 結尾行，SHA-256 `df3f59a6e5a12b999e9770ccc198f4e868a62541e29c4cd6780a63316d8600c3`，基準指令退出 0。


## r2

### 進場與漏掃示警

2026-12-14，main，HEAD／base f5f09bc42e49be770c4d685e5593791a3c94a1bb → 未提交工作目錄。無 staged，18 M＋7 未追蹤與 .amagi/reports/2026-12-14-d22-updater-brief.md r2 14:03 指紋全符，另有軌跡與三份角色檔。brief 前綴 N=114 與 r1 所記相同，review N=55 與 resolution 相同。

**R5 漏掃，已即時示警。** CHANGELOG.md:52 仍稱「尚無自動更新：新版本需手動下載安裝程式覆蓋安裝」，與同一 0.2.0 節第 23–27 行相反。git show HEAD:CHANGELOG.md 已有原句，r1 已改此檔並新增自動更新說明，屬修前最低範圍。resolution r1 明載 R5 未另掃，原三處均未列此句。依 D18 請主導方暫停一般修正、放行及再派，於 resolution 追加漏因，由老爺裁決是否續行。漏掃本身不消耗修正輪。


### 結論與必要修正

R1–R4 與唯一界定字串的修正成立，R5 原列三句均修正，整體仍有矛盾。未見新增的程式功能阻斷。驗收 1、4、5 仍欠執行證據，不能據此放行。

1. **低｜R5 殘留，影響對外發布說明**。CHANGELOG.md:52 的舊限制會被 scripts/extract-changelog.mjs 原樣帶到 release.yml:45–56 的說明，再交給 releaseBody。隔離擷取可見第 17 行新增自動更新、第 46 行又稱沒有。建議刪除舊限制或改述首次取得 0.2.0 需手動安裝，重取整節核對。範圍內已查 4 份交付文件，另搜全部 25 檔「尚無自動更新／不支援自動更新／手動下載安裝程式」，僅此處。原句早於本案，矛盾由本次新增說明形成，r1 審查亦未指出。
2. **低｜掃描紀錄勘誤**。resolution r1:68–72 的 R1、R2 限定部分原始碼，R4 的 git grep 不含未追蹤檔，均不足證明修前涵蓋全部交付檔。R5 涉及對外文件，不能以純紀錄勘誤略過。R4 所稱 25 筆本地套件是版號字串命中數，兩鎖檔分別為 8＋3、8＋6 筆本地＋第三方。請另段更正為 16 筆本地、9 筆第三方，補述搜尋缺口及漏因，保留修前證據限制。已查表內 3 列及 2 項免掃說明。此項只改紀錄。

### 同類掃描核對與修正判讀

先重跑 is_initialized、info.initialized、timeout、.check()、download_and_install、updater() 及 git grep 版號，擴至 25 檔、crates 與兩鎖檔，再追修正路徑。修前仰賴 brief、r1 報告及 base，沒有完整 r1 工作樹可重跑。

- R1 原①略鎖已移除，② core.rs:163 與③ CLI app.rs:406 只讀，keystore 與 invite 初始化判斷未代替取鎖。core.rs:87 起只建目錄並取 amagi.lock。app-service lib.rs:554–555,578–579,615–617 及 invite.rs:417–441 以 config、金鑰等判斷，已有目錄及鎖檔不代表初始化。journal/src/lock.rs 以非截斷開檔、try_lock 互斥。雙 handle 測試含釋放後 init，未直接跑邀請加入。
- R2 原①安裝重查與③背景／手動查詢共用 update.rs:64–79 的 30 秒，②下載於 :123–139 持鎖設 600 秒。plugin 2.14.1 updater.rs:591–592,735,849–850 顯示查詢時限不沿用，下載另設有效。查詢期間 CLI 可先取鎖，若仍持有，更新 Busy 返回且不下載。先完成則可取鎖。失敗返回釋鎖，Windows 交接至原行程退出，未涵蓋外部安裝器全程。依申報 4,788,645 bytes，600 秒平均約需 8 kB/s，另計連線耗時，極慢連線會失敗重試。既有 Git 等待不在本次修正內。
- R3 後端單一安裝入口，前端初次與重試共用 UpdatePanel.vue:38–50。單主窗下 checking／installing 防重入，App.vue:72–80 finally 清 busy。查詢成功寫入或清空 Offered，失敗保留舊值但檢查錯誤無重試安裝入口。安裝失敗保留舊提示再查，changed 改記並顯示 B、待再按，gone 清空並顯示最新。關閉只清 UI，再開須重新查詢。Offered 是行程共用的查詢結果，未證明實際看過提示；目前未見第二個獨立畫面並行操作。
- R4 原漏核根 workspace 8 套件、桌面 1 套件、package-lock 兩欄，原已核 tauri.conf 與 package 各一，合計 13。poc 不發布。兩 Cargo.lock 為衍生結果，未納入版號比對可接受。cargo test 未加 --locked，不能證明標籤內鎖檔同步。Setup Rust 在核對前，repo 根執行 metadata --no-deps 可取兩組套件。release.yml:44–47 尚依賴 runner 預裝 Node，指定 Node 24 於後續才生效。
- R5 原 ARCHITECTURE:97 順序、CHANGELOG:25 初始化條件、DECISIONS D22 正式與本機簽章區分均已對齊。另見必要修正 1。

### 六項驗收與完成度

1. 端點、公鑰設定及 plugin 驗簽後安裝路徑與 r1 相同。正式簽署建置是主導方紀錄，未證實實際下載、驗簽、重啟與 U06。
2. 背景只查、按下才裝，手動錯誤與最新分流。drive.mjs:110,208 起停用連線，106 項不能證實實際新版流程。
3. main 仍僅 core:default，三個指令未收來源、版本、URL。
4. 共用鎖的靜態證據見 R1、R2，未實跑同步競爭或停滯下載。
5. v* 至版本、說明、金鑰非空、測試、建置與發布順序有配置，發布說明見必要修正。未跑 Actions 或確認 latest.json。
6. 未見保管庫格式、前端授權或金鑰傳遞方式新增偏離。沒有執行秘密搜尋、輸出注入或全歷史稽核，無法證實全面不退步。已裁決的草稿、job、SHA 及 zip 不重開。

依指紋沿用 r1 未變檔的核對，複查修正與上下游，新增兩腳本對應 R4，未見無計畫涵蓋的交付變更。主導方未完整逐行重核 diff，審查不能補作其自驗。

### 比較方案

可把既有 Setup Node.js 24 移到 notes 前，避免首兩支腳本依賴 runner 預裝版。代價是錯版標籤也先完成 Node 及 npm 快取準備。以乾淨 runner 的正反版號測試核對即可，非必要修正。

### 隔離驗證與限制

Windows，Node 24.22.2，repo 外 %TEMP%/d22-r2-* 副本，Cargo 離線，無實際同步、簽署、tag 或遠端寫入。未讀私鑰。

| 副本根指令 | 關鍵輸出 | 退出碼 |
|---|---|---|
| node --test desktop/src/text.test.ts scripts/extract-changelog.test.mjs scripts/check-versions.test.mjs | 29 通過、0 失敗 | 0 |
| node scripts/check-versions.mjs v0.2.0 | 一致 13 處 | 0 |
| node scripts/check-versions.mjs v0.2.1 | 完整擷取 stderr 共標頭及 13 筆，首次截斷管線結果不採 | 1，符合預期 |
| node scripts/extract-changelog.mjs v0.2.0 | 46 行，矛盾同時出現 | 0 |
| bash --noprofile --norc -eo pipefail notes.sh | 沙箱完整 notes 第 44–56 行啟動失敗；提權後獨立暫存目錄只跑第 47–56 行，合成正文保留 RELEASE_BODY_EOF，首尾 UUID 相符 | -1073741502／0 |

未重跑 Rust、fmt、clippy、前端建置、實機腳本、主 workspace 或 CI。時限、Offered 與安裝指令整體流程仍欠動態驗證。前後 git --no-optional-locks status --short -uall 與 git hash-object 的 25 檔相符，另三份軌跡／交辦／裁決未變，僅 review 指紋改變。未追蹤暫存副本全部指紋、瞬時寫入及其他程序。

### 接手與基準

主導方於 .amagi/reports/2026-12-14-d22-updater-resolution.md 追加 r2，逐項評估、記漏因與下一步，待老爺裁決續行後再補掃、修正及記重驗證據。以下自唯一 ROUNDS 標記行首起按原始位元組計 LF，指令退出 0。

- .amagi/reports/2026-12-14-d22-updater-brief.md，N=186，SHA-256 06876ac01bdf2657f7d6094ecb2598b2a7b0484bb560bc4ead7c6ffcfffed1b6
- .amagi/reports/2026-12-14-d22-updater-resolution.md，N=82，SHA-256 e537485cef31da632fa0f8735f304e29fc230a29af57b184a002a0252d20e75b
