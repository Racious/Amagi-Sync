---
title: Amagi Sync M1 總審 r1：步驟 8 測試與驗收宣稱
type: review
date: 2026-11-27
reviewer: Codex desktop（互動式獨立審查）
project: amagi-sync
round: r1
---

# Amagi Sync M1 總審 r1

## 結論

**有兩項中風險必要修正：G11 首次發布的快照沒有被比對，以及新驗收表部分 PASS 超出實際測試範圍。** 前者已有隔離突變反證：刻意向合成公司 origin 推送新 ref，原測試仍通過。這是測試漏報，**不是發現原產品實作會向公司 remote 推送**。

原版新增測試獨立執行 **11 通過、0 失敗**，fmt 通過。G08、T08 的精確錯誤斷言經選擇性突變驗證有效。本輪沒有確認新的產品資料完整性缺陷；T06 的改測試方向可接受，但只能證明「需要缺失物件時拒絕」，不能擴稱 storage 完整性檢查。T08 在 M1 直接回錯、不提供 stale 快取的界線合理。

處理下列測試／文件問題後，才能把本輪驗收證據視為與宣稱一致；本報告不代表步驟 9、10 或 release gate 完成。

## 審查版本與範圍

- 完整閱讀 brief：`.amagi/reports/2026-11-27-m1-final-r1-brief.md`。
- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，`main`，HEAD `a66c40566ef15bdcbf05c629e0c0e5e9c5a85343`。
- 比較：該 HEAD 至未提交工作目錄，含未追蹤 `coverage.rs`。開始及結束均核對以下大小／SHA-256 前綴：

| 檔案 | 大小 | SHA-256 前綴 |
|---|---:|---|
| crates/sync-core/tests/coverage.rs | 28183 | d970b175e215 |
| crates/sync-core/tests/common/mod.rs | 13399 | 66d9b6d264e8 |
| TASKS.md | 26697 | 7eac393f9e8f |

- 逐行閱讀 coverage 及新增 helpers；閱讀 TASKS 新增對照表、ACCEPTANCE、PROJECT_PLAN、步驟 8 軌跡，沿疑點查必要產品路徑及已存在的測試。產品 `crates/*/src/` 對 HEAD 無差異；未重審步驟 1–7 已結案實作，也未改 poc。
- 審查方僅在受審 repo 新增本報告；未修改成果、workflow 或 resolution，未 commit／push。所有執行、突變與對照均在 `D:\projects\agent\Amagi Sync\.review-m1-final-r1`，測試用本機合成 repo／bare remote、執行時測試金鑰，不連 GitHub、不操作公司資料。

## 必要修正

### R1［中；已反證］G11 的第一份快照被覆蓋，首次發布可寫公司 remote 而測試仍綠

- **位置**：`crates/sync-core/tests/coverage.rs:131–153,177–178`；宣稱見 `TASKS.md:296`。
- **觸發與錯誤路徑**：131 行取得第一份 `before`，只用來確認 origin／upstream 初始 ref。139 行首次 Push、142 行 Status 後沒有做前後比對；153 行同名 `before` 重新取樣，178 行只比這個新基準。首次 Push／Status 造成的 config、tracking refs 或遠端 refs 改動會被吸收到新基準，從此不再被檢查。
- **獨立證據**：在隔離副本的 `plan` 首次發布路徑加入故意違規的測試突變：若合成專案有 origin，執行 `git push origin refs/heads/main:refs/heads/review-leak`。僅執行本 G03／G11 fixture。log 確認合成公司 origin 已存在新 ref，原測試卻 **1 通過、exit 0**：

```text
REVIEW_MUTANT_COMPANY_REMOTE_WRITE=7f1ac1d149a036f2ce067cdfffdac3f774bb3ef3 refs/heads/review-leak
test g03_g11_company_remotes_ignored_and_untouched ... ok
```

- **反證控制**：只在隔離測試的第一次 Status 後補 `assert_eq!(remotes_snapshot(&w), before)`，同一突變被抓到（exit 101）；還原產品原碼並確認重新編譯，加強斷言的對照組通過（exit 0）。證據：`mutant-g11.txt`、`mutant-g11-strengthened.txt`、`control-g11-strengthened-rebuilt.txt`。
- **影響**：G11 最重要的「首次發布也不寫公司 remote」目前沒有有效回歸防護，不能據此宣稱所有本測試中的 Push／Status 前後均不變。沒有證據顯示原產品已存在這個故意注入的錯誤。
- **方向**：在測試自己刻意 push origin／更新第二份基準之前，先比對第一份快照；不同階段用不同名稱，避免掩蓋未驗收階段。保留後半段快照比對。修正後應能讓此突變失敗、原實作通過。
- **快照界線**：for-each-ref 已看 logical refs，無須為 loose／packed refs 另造重複測試；但 refs 不變不等於從未呼叫遠端，也不觀測遠端 object DB 的孤兒物件。若需防「無 ref 變化的意外 push」，可利用 Git adapter 的事件紀錄檢查實際命令／目標。這是值得補強的選項，非要求將整個 `.git` 鎖成位元組不變：Fetch／Pull／recover 本就會合法改動物件庫、安全 ref、amagi ref 等內容。hooks 的執行保護沿用既有 A1 測試，不由本快照證明。

### R2［中；靜態證據明確］驗收表把尚未涵蓋的子情境合併標成 PASS

- **位置**：`TASKS.md:291,295,309`，對照 `ACCEPTANCE.md` 的 G05、G09、G10、T03。
- **影響**：新表是 M1 完成度入口；目前讀者可能把以下未測分支當成已有動態驗收證據。這是完成宣稱缺口，**不是判定產品未實作或必然有錯**，亦不要求重開已結案實作。

| 項目 | 實際引用證據 | 尚不能宣稱已驗收的部分 |
|---|---|---|
| G05 | `sync.rs:251–283` 測 untracked Push 拒絕／allow_dirty、unstaged Pull 拒絕；CLI 拒絕測試同樣放未追蹤檔 | 沒有「已 stage、尚未 commit」的 index 狀態案例。其他 helper 的 add 後立即 commit 不等於 staged 保留測試。現行 dirty 判斷靜態上涵蓋非空 status，但 staged 的保存／只同步已提交內容未有直接測試證據。 |
| G09 | `sync.rs:287–377` 測 LFS、gitlink、shallow、unborn | 沒有 partial clone 情境；產品 `repo.rs:240–246` 另有 partialClone 判斷，沒有由 shallow 測試代驗該分支。 |
| G10 | 同一函式在 `sync.rs:323–340` 製造真實 merge 衝突並檢查 MERGE_HEAD | 沒有 rebase-merge／rebase-apply 情境；產品另有這些狀態的拒絕路徑，不能用 merge 已測取代。 |
| T03 | `coverage.rs:639–664` 在 before_publish hook 中改名 remote，讓第一次 transport 接觸就失敗 | 遠端從未開始接收該次上傳，不能證明「傳輸途中斷線／已收到部分資料」的原子發布。它有效驗證的是發布前不可達、Unknown、恢復後 Failed、再次推送成功。 |

- **方向**：補上述針對性案例，或將相關 ID 改標「部分」並列明未測子情境；可先誠實修正文案，不必為本輪引入大型網路模擬器。T03 的函式／段落名稱宜明確標示「發布前遠端不可達」，把傳輸中斷的故障注入與觀測點列為後續驗證。完成數統計也需同步修正。
- **最小驗收**：表內每個 PASS 的範圍有對應案例或明確可檢查的證據；沒有案例的分支不要以 sibling case 的 PASS 代替。此判讀只針對新增對照表，不否定步驟 1–7 已審過的程式。

## 新增 11 項測試逐項判讀

以下行號均為受審原版 `crates/sync-core/tests/coverage.rs`。

| 測試／位置 | 實際證明與判讀 |
|---|---|
| G03／G11，85–183 | G03 夾具確實讓 origin=c1、upstream=c2，先證首次同步 c2，再證只推 origin 的 c3 對 Amagi 仍 Ahead。G11 後半段的 config／tracking refs／遠端 refs 比對有作用；首次階段有 R1 缺口。 |
| G06，188–267 | 真正經 bundle 同步 rename、刪檔、二進位與多語特殊檔名；HEAD、tree、實體檔案位元組、clean status、fsck 的斷言充分支持這些往返結果。這些檔名是 bundle 內資料，並非 Engine 組 argv 的 repo／bundle 路徑；pwned 檔不存在不能獨立證明所有命令入口無注入，且列出的 cwd 未含所有 mirror／tmp。既有 `git-adapter/tests/run.rs:158–203` 直接把特殊字串送入 argv 並比對原樣輸出，才是另一層的相關證據。無須為了檔名往返案例重做產品。 |
| G07，272–343 | 確認多分支登記精確報 Unsupported；選 dev 而非 main，檢查只有 dev refs、無 tag refs，main-2 與 annotated tag object 不存在，祖先 main-1 存在；別分支 Pull 不切換且只更新 amagi ref。標「部分」與 M1 單分支限制一致。 |
| G08，348–403 | 正確簽署的 generation 3 接在 B 已信任的 generation 2；未同步分支的 z／z2 不在 B，保證不走 commit_exists 跳過路徑。精確要求 MissingPrerequisite 且 SHA=z；另驗 HEAD／status／tracked bytes、amagi ref、trust generation、暫存及 z2 缺席。物件 bytes 沒有真的上傳，故僅驗 manifest 前置 prerequisite guard，不能擴稱 bundle verify 的真實缺依賴補齊。移除 guard 的隔離突變改報物件缺失，被本測試抓到，不會因另一防線而綠燈。 |
| T06，408–443 | forge_storage 在新 storage commit 刪除最後一個密文物件，保留 manifest；落後 B 確實需要該物件，Pull 精確報物件缺失，工作區及 trust 不前進；補回原 bytes 後成功快轉。A 已有 commits 而回 NothingToPush、遠端 head 不變也被測到。見下方設計判定。 |
| S05，448–531 | 兩專案、三次發布；遍歷所有 refs 可達歷史的 tree/blob，去重後驗 age header、已知禁止字串、通用 author／committer／message，最後 fsck。涵蓋初始與增量及多專案資料；不是 dangling objects 掃描、完整 secret scanner 或對每個 age 檔做密碼學解密驗證。TASKS 已明示只比對已知標記；保留此限制，不能外推所有 token／所有私鑰編碼均已驗到。 |
| S07，536–609 | 手動放置帶本工具前綴的明文檔與兩處 incoming ref，recover 後清除，非本工具檔案保留，工作區／trust 不變。後續同步結束後檢查無同前綴殘留。這是殘留清理演練，不是進行中被 kill 的 crash；「明文只在 tmp_dir」另有 TempFile 建立位置的靜態支援，僅靠結束後無檔名不能證明所有中間寫入位置。標「部分」合理。 |
| S10，614–626 | 未登記 project 精確 NotRegistered；本裝置不在可信集合精確 Unsupported。只證明引擎的登記／裝置准入，非企業授權政策；標「部分」合理。 |
| T03，631–697 | hook 在 mark_publishing 後、publish_prepared 前改名本機 bare remote；已持久化 planned commit、精確 Unknown、暫存清除。恢復的是同一 remote，head／commit 數未變且 B 舊版可用，故此夾具中 recover 判 Failed 的依據成立，重推／B 快轉亦有斷言。不是傳輸中斷證據，見 R2。 |
| T05，715–750 | 真正建立 256 KiB 合成難壓縮資料，把引擎上限設 64 KiB，精確報含 T05 的 Unsupported；確認遠端 head／count 不變、暫存清除、操作 Failed 且無 planned commit、trust 不前進，預設上限下再推成功。合理測上限機制，沒有實際 89／90 MiB 邊界或磁碟不足。storage 既有測試亦以 with_limits(10,15) 縮尺；TASKS 的「90 MiB 預檢」應理解為配置值＋縮尺機制證據，不是實際 90 MiB 實跑。 |
| T08，755–801 | B 持有舊快取、A 已發新版，再令 remote 不可達；status／fetch／pull 都必須 Storage error，且工作區、amagi ref、trust、storage head 不變；恢復後才回 Behind(1)。本輪重演吞 fetch error 的突變，第二道防線回 TrustedStateMissing，測試確實失敗，避免誤通過。 |

### 共用夾具

- `common/mod.rs:170–192` 的 run_cfg 先建立獨立 cfg、調整後才借給 Engine，修改只作用於該次呼叫，不回寫 World 或後續預設值；使用同一合成 storage、journal、device、trust 與 Git，沒有繞過正常 constructor。
- `:195–211` 的 engine_new_err 只在 Engine::new 回 Err 時回傳，Ok 直接 panic；G07／S10 又比對錯誤類別與關鍵內容。helper 沒有替錯誤情境補造預期結果。
- 既有 run／run_with 未變，新增 helper 無對既有測試的行為替換。未發現 diff 無計畫涵蓋的變更。

## T06／T08 設計與整體完成度

- **T06**：在既有 Fetch 契約下，A 已有目標 commit 時略過物件下載是可接受行為；這一點在前輪範圍界線已存在。本輪不因新測試發現該行為就要求全面下載。B 的必要物件缺失仍會安全拒絕，沒有以改測試掩蓋這條失敗路徑。T06 可保留「需要該物件的裝置」這個限定 PASS；不可把它說成所有裝置都能偵測 storage 損壞、或 NothingToPush 即遠端備份已完整驗證。M2 的明確完整性檢查可獨立於日常 Fetch：收益是診斷可還原性，代價是下載／掃描時間，適合作額外指令，不必迫使每次同步全掃。
- **T08**：M1 無離線 UI 快取，直接回錯比將舊快取當最新更保守；目前標「部分」、stale UI 留 M2 是如實的界線，不需本輪增加快取模式。
- **既有項目的新表稽核**：G01／G02／G04、S01／S02／S06、T01／T02／T04 可沿用已結案測試與前輪證據，未發現本輪需重開的理由；G03／G08 與限定範圍的 G06／S05／T06 本輪有對應證據。G11 見 R1；G05／G09／G10／T03 見 R2。
- 原標「部分」的 G07／S03／S04／S07／S08／S10／T05／T08，以及 NOT RUN 的 S09／T07／U01–U06，沒有被本輪結果推升成完整驗收。U05 的引擎隔離還原已有測試，不等於 UI／兩機驗收；保守保留 U 組 NOT RUN 可接受。
- A11 仍只驗同行程兩個 lock handle；新裝置可信 checkpoint 指紋、真實 crash、磁碟不足、引擎 traversal、GitHub／SourceTree 等均未補證，不將 112 項綠燈解讀成 M1 全部情境完成。

## 實際執行與證據限制

所有下列命令均在隔離副本執行。Git 測試經工具核准使用標準 Windows 暫存環境，避免 sandbox TEMP 的 `#` 被 remote URL 驗證拒絕；沒有修改真實 remote 或使用者 Git 身分設定。工具版本：cargo 1.95.0、Git 2.45.1.windows.1。

| 命令／情境 | 結果與輸出 |
|---|---|
| `cargo fmt --all -- --check`（原版副本） | exit 0；`fmt-original.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test coverage`（原版副本） | 11／0，exit 0，53.48 秒；`coverage-original.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test coverage g03_g11_company_remotes_ignored_and_untouched -- --exact --nocapture`（首次發布寫合成 origin 突變） | 原測試 1／0，exit 0，突變存活；`mutant-g11.txt` |
| 同上（突變＋第一次快照斷言） | 0／1，exit 101，預期捕捉；`mutant-g11-strengthened.txt` |
| 同上（原產品實作＋第一次快照斷言，確認重新編譯） | 1／0，exit 0；`control-g11-strengthened-rebuilt.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test coverage g08_missing_prerequisite_fails_safely -- --exact --nocapture`（移除 prerequisite guard） | 0／1，exit 101；改報 TrustedStateMissing，被精確斷言捕捉；`mutant-g08.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test coverage t08_offline_never_reports_remote_state -- --exact --nocapture`（fetch error 當 None） | 0／1，exit 101；改報 TrustedStateMissing，被精確斷言捕捉；`mutant-t08.txt` |

- **執行中的無效對照已排除**：第一次還原副本使用 Copy-Item 保留舊時間戳，Cargo 沒有重編 lib，`control-g11-strengthened.txt` 仍印出突變標記並失敗。核對副本／受審 lib 雜湊一致後，刷新副本時間戳，log 確認重新 Compiling，得到上表有效對照。前一次輸出保留，但不當成原產品失敗證據。
- 隔離目錄保留 `lib.original.rs`、三份 `lib.mutant-*.rs`、`coverage.original.rs`、`coverage.strengthened-g11.rs` 及上述 logs。結束時隔離工作來源已還原並與受審原版比對一致；突變未 apply 到受審 repo。
- 原始 diff、各斷言、fixtures、需求對照、產品相關控制流程為靜態審閱；動態範圍如上。未重跑全 workspace 112 項、Clippy、release build、全部五項主導方突變；其中 G08、T08 有本輪獨立重演證據，T05／T03／S07 的突變結果仍是主導方未留輸出的陳述。
- 未做真正中途斷網、行程 kill／掉電、磁碟不足、兩機、GitHub、SourceTree；未以本次合成結果宣稱 production-ready。

## 接手

請主導方逐項評估 R1、R2（採納／部分採納／異議、理由與嚴重度），將裁決、修正與驗證證據寫入 `.amagi/reports/2026-11-27-m1-final-r1-resolution.md`，附下一步。R1 建議補快照並用上述突變驗收；R2 可補案例或如實降為部分。天城未代填主導方裁決或修改受審測試。
