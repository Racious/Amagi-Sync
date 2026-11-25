---
title: Amagi Sync M0 POC r1 獨立審查
type: review
date: 2026-11-25
reviewer: Codex desktop（互動式獨立審查）
project: amagi-sync
round: r1
---

# Amagi Sync M0 POC r1 獨立審查

## 結論

**有 1 項高風險必要修正（R1）；修正前不宜將目前發布流程直接作為 M1 的基礎。** bundle 完整／增量還原、age 與 Ed25519 選型、storage 原子發布及競態重算的技術可行性已有可信的本機證據；本輪獨立重跑原版亦為 **64 檢查點、失敗 0、exit 0**。但新增反例顯示：已信任專案的 manifest 消失時，落後裝置會重新發布舊版本，遠端被改動後才回報 rollback。既有全綠沒有覆蓋這條路徑。

本結論限交辦七項與本機合成 POC。SourceTree Custom Actions 尚未完成，因此不能把「本輪核心 POC 可行」等同整份 PROJECT_PLAN 的 M0 全部完成。

## 審查版本與邊界

- Brief：`.amagi/reports/2026-11-25-m0-poc-r1-brief.md`（完整閱讀）。
- 受審目錄：`D:\projects\agent\Amagi Sync\amagi-sync`；確認無 `.git`，`git rev-parse --show-toplevel` 回覆非 Git repo。沒有 commit、base/head 或 diff，依完整新檔審查。
- 受審檔案：`poc/Cargo.toml`、`poc/Cargo.lock`、`poc/.gitignore`、`poc/src/{main,sync,crypto,gitx}.rs`、`poc/evidence/{latest-run.log,latest-summary.txt}`、`ARCHITECTURE.md`、`DECISIONS.md`、`TASKS.md`。
- 12 檔初始大小及修改時間全部符合 brief 的 2026-11-25 16:20 清單；審查後 SHA-256 再比對均未變更。定位主檔：`sync.rs` SHA-256 `1E0E7925376DF3AEA30D0F9D70A5E16F876BAC51C367B86F573E027AE82A2E0F`；`main.rs` `D06D672C15F9768F045B553242447062560EF63D5EFE1A0D475D3024CDF85BB2`。
- 另靜態閱讀 AGENTS、ACCEPTANCE、PROJECT_PLAN、CLAUDE 及 workflow-state 的完成宣稱；未審 UI、原 repo 的 target/work，未修改受審成果、未 apply、未填 resolution。
- D03 bare 鏡像視為已裁決。Vault 尚無本專案條目，報告仍放本機指定位置，Vault 相對路徑待確認；未修改或同步 Vault。

## 必要修正

### R1［高；已重現］已信任的 manifest 消失，被當作首次發布，遠端先退回舊版本才報錯

- **位置**：`poc/src/sync.rs:335`（manifest 不存在即 `Ok(None)`）、`:379–384`（storage／manifest 缺失都變成未發布）、`:592–603`（無 manifest 略過關係檢查，採首次發布）、`:657`（generation 重設 1）、`:767–769`（先 push，再 confirm）。
- **觸發條件**：專案已發布；B 曾驗證 generation 2，但其工作分支仍停在 generation 1（例如只做 Fetch／Status，尚未 Pull）。有 storage 寫入權的一方在新的 fast-forward storage commit 中刪除該專案 manifest。這與 S02 採用的「storage 寫入者可置換檔案」威脅邊界一致，無須取得裝置私鑰。
- **錯誤路徑**：B 再 Push 時，`read_manifest` 未進入 `last_trusted` 檢查便回傳 None；`plan_push` 不再判定 Behind，改建 full bundle 與 generation 1，正常 non-force push 成功。`confirm_publish` 才看到 `generation 1 < 可信 2` 並報錯。
- **影響**：已發布狀態被 B 的合法簽章重新指回舊版本；使用者看到錯誤時遠端已改變，其他裝置可能因此拒絕同步；沒有可信 checkpoint 的新裝置可讀到舊版本。舊 storage 歷史與物件仍在，並非不可復原地刪除歷史，但發布完整性與安全失敗語意已被破壞。
- **最小實證**：獨立副本新增 `probe_missing_trusted_manifest_republishes_stale_history`，先確認 B 為 `Behind(1)` 且可信 generation=2，僅移除 manifest、保留所有密文物件，建立以原 HEAD 為 parent 的 storage commit，再呼叫原版 `push`。結果：

```text
PROBE_MANIFEST_DELETE
push_error=Some("manifest rollback: generation 1 < 可信 2")
storage_advanced=true generation=1
target_is_stale=true target_is_latest=false
```

- **修正方向**：將「從未發布」與「先前已信任但現在缺少共享狀態」分成不同結果；後者在計畫／發布前安全拒絕，適用 manifest 缺失與 storage branch 缺失。即使行程重啟，也需以持久化可信狀態、既有 Amagi ref／專案註冊資訊判斷，不讓 None 自動授權重新初始化。真正重新初始化須走明確復原流程。
- **驗收方向**：加入 manifest 刪除及 storage branch 消失的負向案例；確認 Push／Pull／Status 清楚報錯、storage HEAD 不因我方操作前進、可信 generation/digest 不變、工作區不變。保留正常首次發布與 T02 新專案首次並行發布的正向案例，避免把它們一起封死。
- **完成度影響**：S02 的原有 7 種竄改及對照組確實通過，但不能據此涵蓋所有 manifest 破壞情境；S04／T06 原本已列 NOT RUN，此處也不是要求把它們全部完成，而是修正既有 `push` 在狀態缺失時主動發布錯誤資料的分支。

## 七項驗收與斷言稽核

| 項目 | 本輪判讀 | 依據與界線 |
|---|---|---|
| G01 | 本機案例可信 | `main.rs:344–417,1283–1317` 比對 commit、tree、選定 refs、worktree hash、fsck；另檢查未選 WIP commit 不存在。全鏈重建使用 B 的既有 identity，沒有證明後加入的新 identity 可讀舊資料。 |
| G02 | 本機案例可信 | `main.rs:419–539,1388–1427` 三輪雙向增量，pack 物件數對照 Git 的 `BASE..SHA` 計數，且小於全歷史；比對歷史及無額外 merge。物件數比較不是完整的逐物件集合證明，但配合還原與 Git bundle 建立方式，足以支持這批 fixtures。 |
| G04 | 本機案例可信 | equal/ahead/behind/diverged/unrelated 皆實際構造；unrelated 真的經過 Status、Push、Pull，驗證 RefusedUnrelated 與工作區不變（`:1244–1281`）。隔離 ref 可以前進，不等同完全沒有 repo 寫入。 |
| S01 | 手動更新 trust 後的加密行為可信 | `main.rs:541–637` 正確／錯誤金鑰直接解密 manifest 與 bundle；撤銷後直接拿新密文給 C 解，確實失敗，B 仍成功。撤銷是測試程式同步替換 A/B/U 的 recipients/signers，未實作撤銷傳播、持久化或配對流程。 |
| S02 | 既有案例可信；覆蓋有 R1 缺口 | `main.rs:735–808` 七種竄改要求指定錯誤文字、完整 Snap 相等、暫存為空、惡意 commit 未匯入；B 確實缺少該次 bundle，不能靠本機已有資料繞過檢查。其後有未竄改對照組。 |
| T01 | 有效的決定性交錯；沒有同分支雙執行緒實測 | `main.rs:1113–1158` A 完成舊 HEAD 計畫後，hook 讓 B 發布，A 原計畫被拒；重入 `plan_push`、重新 fetch 後以 Diverged 停止。這是 stale-plan 競態的有效重現，文件已如實註明非牆鐘同時，不能擴稱為同分支真實併發壓測。 |
| T02 | 決定性交錯及雙執行緒案例均可信 | `main.rs:917–1075` 除 hook 案例外，兩方先依相同未變的 storage HEAD 各自計畫，再經 Barrier 同時 `try_publish`，恰一方成功；敗方呼叫 `push` 重新 fetch／計畫。兩專案 generation、storage commit 數及無 merge 都有檢查。 |

- 沒有發現直接將固定 `true` 當上述 PASS 的斷言。成功訊息中部分文字只是顯示資訊，判定仍來自結果值與 Git 查詢；不能因顯示「true」就推定造假。
- T01/T02 的重算由 `sync.rs:749–785` 回到 `plan_push`；storage 新 commit 用最新 head 作 parent、`read-tree` 保留別的專案，而非 Git merge 或 JSON manifest 合併。
- 對既有案例的可信判讀來自靜態追查加原版實跑；沒有對每一斷言逐個進行 mutation testing，不宣稱測試已能捕捉所有可能缺陷。

## 加密、Git 與文件一致性

- **簽章範圍**：`crypto.rs:76–119` 簽 domain 前綴＋收到的 `payload_json` 原始位元組，驗 `verify_strict` 後才解析 payload；payload 包含 generation、previous digest、project ID、物件 digest、refs 等。裝置 ID 與 pin 公鑰／payload ID 都有檢查。D02 的精確位元組協定可行，無須為形式改成接收端重新 canonicalize。
- **已簽不等於已驗鏈**：`previous_manifest_digest` 有簽入，但 `read_manifest` 只比對較低 generation／同 generation 不同 digest，未驗證更高 generation 是否接續最後可信 digest；last_trusted 只有記憶體狀態。ARCHITECTURE §4、TASKS 風險 5 已揭露此缺口，S04 仍為 NOT RUN，不能視為完整抗回滾／分叉。
- **Git 呼叫**：皆經 `Command::new(...).args(args)`，沒有 shell 拼接；bundle fetch 使用 `refs/remotes/amagi/<branch>`，Pull 經目前分支、dirty 與 ff-only 檢查，另建 safety ref。既有 log 全部 2,189 道指令已用程式解析統計，沒有外部 URL 指標、reset --hard、clean -fd、force push 或 stash；靜態呼叫路徑亦未發現此類操作。
- **路徑／refs**：POC 實際輸入均由程式產生 UUID、隨機 hex、固定 main 及隔離路徑。storage tree 有路徑 allowlist，manifest 有 ID／SHA／ref allowlist 檢查；但 `Project`、裝置名稱、repo/tmp/storage URL 並無完整邊界驗證，也未處理 reparse point／symlink。這不構成目前固定 fixtures 的可達輸入攻擊證據，卻不滿足正式 M1「所有路徑與 refs 驗證」；TASKS 將 S08 列未實作是正確的。
- **storage**：發布資料由 age 加密後交給 `build_commit`；外層訊息固定 `amagi-sync: publish`，作者為通用合成身份。既有 S05* 掃過 32 blobs／路徑及已知標記，可信但不等於完整秘密掃描，也沒有驗證 logs 的產品級遮罩。`gitx.rs` 會記 argv/stdout/stderr；用於真實 repo 前須另作遮罩與政策檢查。
- **明文暫存**：bundle 在每個裝置 tmp 下，位於 run 目錄、storage bare 之外；一般成功與可回傳錯誤路徑有刪檔。寫檔部分失敗、刪檔失敗、panic／crash 沒有完整保證，`remove_file` 錯誤被忽略；ACL、非同步目錄、啟動清理均未驗證。TASKS 已明列，D07「無論成敗都刪除」應解讀為一般流程嘗試清理，正式版不可沿用此絕對保證。
- **bare 設計界線**：同意已裁決 D03 的無 checkout／失敗不需 reset 收益；bare 本身並不禁止寫入明文 blob，密文保證仍來自上游加密與發布檢查，不能靠 bare 結構取代。

## 值得比較的方案與 M1 接續

1. **Git ref 更新採顯式驗證後提交**：原案在本機 Git 2.45.1 的兩個反例中，確實拒絕 remote-tracking ref 的 non-fast-forward。本輪原先懷疑可覆寫的兩項 probe 均被反證，未列成缺陷。但目前 [Git 官方 fetch 文件](https://git-scm.com/docs/git-fetch#Documentation/git-fetch.txt-ltrefspecgt) 對 `refs/{heads,tags}/*` 以外的規則描述允許無 `+` 更新，與此環境實測有落差。M1 可將候選抓到一次性隔離 ref，對舊可信 head／ref 做顯式 ancestry 與協定驗證，再以帶 old OID 的 `update-ref` 更新正式追蹤 ref。收益是驗證順序與 Git 版本行為不再隱含相依；成本是暫存 ref 清理及多一層交易處理，需測並行更新。保留原案亦應鎖定支援版本並建立負向測試，不宜將「無 `+` 一律等於只能 ff」當跨版本保證。
2. **D08 checkpoint 提案合理，但需連同信任錨一起設計**：新增裝置時發完整 checkpoint，可解決舊物件 recipients 不含新裝置與重放成本；代價是大 bundle／storage 歷史成長。原有長鏈可保留作 POC；M1 定案時須確保 checkpoint 不會變成繞過 generation／前代 digest 驗證的重新初始化入口（R1）。撤銷不能追回舊密文的界線應保留。
3. **age library 保留可行**：目前沒有證據顯示改 CLI 能修正本輪問題。library 可保留型別化錯誤與行程內處理；成本是相依維護與自行安排流式／資源限制。依 D01 在 M1 做參考 CLI 互通及 dependency audit 即有明確收益。

其他不宜直接搬入 M1 的 POC 做法：PATH 取 Git、全量記憶體 buffer、未限制解密大小、信任狀態與金鑰只在記憶體、無 ACL/crash recovery、無同機互斥／operation journal、固定可信 fixtures 代替 policy。這些多已列 TASKS 未完項，未當成本輪另增的必要修正。

## 實際執行與驗證限制

- **隔離位置**：`D:\projects\agent\Amagi Sync\.review-m0-r1`，在受審 repo 外。只複製 Cargo.toml／lock 與四份 Rust 原檔；未複製原 repo 的 target/work。新增 probe 僅存在此副本。所有 Git 測試只碰本機合成 repo 與測試金鑰，未連 GitHub、未修改既有 remote、未 commit/push 使用者 repo。
- **工具版本實跑**：`cargo --version`／`rustc --version` 為 1.95.0，`git --version` 為 2.45.1.windows.1。
- **原版格式**：`cargo fmt --manifest-path <副本>/poc/Cargo.toml -- --check`，exit 0（在首次 TEMP 副本執行，來源同一組原檔）。
- **原版 Clippy**：`cargo clippy --offline --locked --manifest-path poc/Cargo.toml -- -D warnings`，exit 0。當時尚未加入 probe；輸出 `clippy.txt`。
- **原版情境**：`cargo run --offline --locked --quiet --manifest-path poc/Cargo.toml`，exit 0，64／0、Git 呼叫 2,179 次；`baseline.txt` 與副本 `poc/evidence/` 保留輸出。Git 次數與原證據 2,189 不同，兩者驗收數與結果相同；競態贏家與需要補入的物件會影響指令數，不據此聲稱所有輸出逐位元一致。
- **R1 probe**：`cargo test --offline --locked --manifest-path poc/Cargo.toml probe_missing_trusted_manifest -- --nocapture`，exit 0，1 個 probe 通過；此 probe 斷言的是「錯誤確實發生」，不代表產品行為正確。證據：副本 `deletion-probe.txt`、`poc/src/review_tests.rs`、`poc/review-work/manifest-deletion-*/probe.log`。最後成功版本只刪 manifest；之前曾用空 tree 重現同根因，另一次縮小 fixture 因測試側 `update-index` 需要 worktree 中止，後已修正副本 fixture。
- **被反證的疑點**：`cargo test ... -- --nocapture` 曾執行兩項 probe，測試預期「接受 non-ff」而失敗 2／2；實際為 Git 安全拒絕。輸出保留在 `probes.txt`。它們不是受審 POC 測試失敗，也未據此開缺陷。
- **環境失敗**：首次 Windows sandbox TEMP 路徑建置遇 LNK1104，改至上述短路徑副本；sandbox 內本機 Git transport 另遭拒，後在同副本以核准的提升執行重跑成功。這些不列程式缺陷。probe 建置曾有 incremental hard-link fallback 環境警告，不混入原版 Clippy 結果。
- **僅靜態閱讀／解析**：規格與三份成果文件、Rust 實作、Cargo 設定與 lock、既有 evidence、workflow-state；lock 共 169 packages。未執行 cargo-audit、age CLI 互通、GitHub、SourceTree、兩台 Windows 或其餘完整驗收。沒有驗證作者「四次一致」的歷次輸出。
- 報告以目前本機資料為準；Vault 僅讀索引／規範，未 pull／核對遠端，未以它作本案實作證據。

## 接手

請主導方逐項評估 R1（採納／部分採納／異議、理由、嚴重度），因屬高風險項目先呈老爺裁決；修正及回歸證據寫入 `.amagi/reports/2026-11-25-m0-poc-r1-resolution.md`。方案比較與既有未完項另作 M1 設計輸入，不等同已裁決必修。審查方未修改受審成果，未替主導方填寫裁決或宣稱修復。