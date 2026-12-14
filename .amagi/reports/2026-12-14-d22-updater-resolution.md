---
type: review-resolution
project: amagi-sync
topic: d22-updater
date: 2026-12-14
lead: Claude（天城）
reviewer: Codex
---

# D22 自動更新與 CI 發布：審查評估與修正結果

## 目前狀態

- 最新輪次：r2
- 狀態：r2 兩項已修正（使用者同意續行、不送 r3）；待 commit 預覽
- 當前持有人：Claude（主導方）
- 裁定結果：r1 的 R1–R4 經複審成立；r2 兩項（皆低）採納並已修正，該修正未經複審
- 受審指紋：brief r2 的指紋表，其中 5 檔於 r2 修正後變更（見 r2「修正內容」）

<!-- ROUNDS -->

## r1

### 進場核對

- 報告：`.amagi/reports/2026-12-14-d22-updater-review.md` r1，對應 brief r1；審查方記錄的進場與測試後指紋皆符合 13:45 表。
- review 基準：自唯一 ROUNDS 標記行首起，N=55 個 LF 結尾行，SHA-256 `042e99a501d71d62a52d7a44d99422390ae7199a49450527900a3c9c12cb950f`。
- 審查方聲明的限制：R1–R4 為靜態路徑判讀，未動態重現；未重跑 Rust、前端建置、e2e、簽署。

### 逐項評估

| 項 | 審查方 | 主導方判定 | 嚴重度 | 查證 | 處置 |
|---|---|---|---|---|---|
| R1 未初始化時跳過共用鎖 | 中 | 採納 | 中 | 讀檔屬實：`update.rs` `hold_lock` 以 `is_initialized()` 為假即不取鎖；`crates/app-service/src/lib.rs:614–616` 的 `init` 在 `config.json` 出現前已 `create_dir_all` 並取鎖。「沒有資料可保護」的前提不成立 | 標準修法：比照 `init` 建立資料目錄後一律取鎖；`DECISIONS.md` D22「尚未初始化時不取鎖」一句同步改寫；補雙 handle 測試 |
| R2 網路停滯可長期占住同步鎖 | 中 | 採納 | 中 | 讀檔屬實：`update_install` 先取鎖才 `find()` 與下載，皆無時限。套件 2.14.1 `updater.rs:330` 有 `UpdaterBuilder::timeout`、`:800` 有 `Update.timeout`，可分別設定 | 做法有設計選擇，**待使用者裁決**（見下） |
| R3 提示版本與安裝目標可能不同 | 中 | 採納，嚴重度改判 | 低 | 讀檔屬實：`UpdatePanel.vue` 的 `install()` 沿用畫面上的 `info`，`update_install` 重查後直接安裝查到的版本。改判理由：兩個版本皆為通過同一把金鑰簽章的正式發布，不構成安全或資料風險；影響限於使用者未看到實際安裝版本的說明，且須在檢查與按下之間恰有新發布 | 修與不修有取捨，**待使用者裁決**（見下） |
| R4 發布版號核對不完整 | 中 | 採納 | 中 | 讀檔屬實：`release.yml` 只比對 `tauri.conf.json` 與 `desktop/package.json`；根 `Cargo.toml:9`（workspace 版號）與 `desktop/src-tauri/Cargo.toml:4` 未核對 | 標準修法：CI 加入兩份 `Cargo.toml` 的版號比對 |
| R5 說明與實際操作不一致 | 低 | 採納 | 低 | 三處皆屬實：`ARCHITECTURE.md:97` 鎖順序與程式相反；`CHANGELOG.md:25`「隨時可查」但狀態列僅初始化後顯示；`DECISIONS.md` 寫簽章只在 Actions 進行，12/14 有本機驗證簽署 | 文件對齊實作；鎖順序隨 R2 的定案一併改 |

### 待使用者裁決

1. **R2 的做法**。主導方建議：先查詢（不持鎖、30 秒時限）→ 取鎖 → 下載（10 分鐘時限）並安裝。查詢階段不再占鎖；下載仍持鎖，維持 D22「下載與安裝期間不得開始同步」。背景檢查同樣套用 30 秒時限。替代案：下載完成後才取鎖再安裝，鎖持有時間最短，但取鎖失敗時已下載的檔案作廢、須重新下載，且偏離 D22。
2. **R3 修或接受風險**。主導方建議修：後端記住上次提示的版本，`update_install` 重查到不同版本時不安裝、回報並更新提示，等使用者再按一次。指令仍不接受前端參數。成本為一個受管理的狀態、前端一個分支、三項測試。不修則記為已知限制。
3. **審查方提出的比較方案**（非必要修正）：
   - `GITHUB_OUTPUT` 的多行界定字串改為每次唯一：成本極低，主導方建議採納。
   - 發布先建草稿、確認產物齊備再公開：可避免 Release 已公開但 `latest.json` 尚未上傳的空窗；空窗期間已安裝的程式只會背景檢查失敗、不提示。主導方建議暫不採納（多一個手動步驟），列為已知限制。
   - 拆分測試與發布兩個 job、第三方 action 以 commit SHA 釘選：降低供應鏈風險，增加維護成本。主導方建議本版不做，與 Amagi Core 現行做法一致，另列待辦。
   - 停用 updater 的 `zip` 功能旗標：收益低，不採納。

### 同類掃描

尚未執行。修正前依 collab-protocol 對 R1、R2、R4 各做一次，掃描表追加於本輪。

### 下一步

使用者裁決後：同類掃描 → 修正 R1–R5 → 重跑桌面測試、簽署建置與實機腳本 → 於 brief 追加 `## r2` 送複審。

### 使用者裁決（2026-12-14）

使用者回覆「照建議全修」：R1–R5 全修；R2 採「先查詢（不持鎖、30 秒）→ 取鎖 → 下載（10 分鐘）並安裝」；R3 採後端記住已提示版號；比較方案只採「界定字串每次唯一」，其餘三項不做（草稿發布與 job 拆分、SHA 釘選記為已知限制與待辦）。

### 同類掃描表

搜尋時點：修正前為 brief r1 指紋（13:45）；修正後重跑於 14:03。

| 錯誤類型 | 搜尋方式、實查範圍與時點 | 修正前命中（位置｜命中內容｜處置） | 修正後重跑 |
|---|---|---|---|
| R1：以「尚未初始化」推定沒有進行中的操作而略過保護 | `grep -rn "is_initialized" desktop/src-tauri/src crates/*/src`；範圍為桌面後端全部原始碼與引擎各 crate。前端另讀 `App.vue`、`UpdatePanel.vue` 中以 `info.initialized` 判斷之處（僅用於顯示與入口，不涉及鎖）。 | 共 3 筆（桌面與 CLI）：① `update.rs:65`｜`hold_lock` 未初始化即不取鎖｜**已修**（改為 `core::lock_for_update`，一律取鎖）。② `core.rs:114`｜`app_info` 未初始化時回空白資訊｜**不適用**（唯讀、不涉及鎖；`f5f09bc` 已存在）。③ `crates/cli/src/app.rs:406`｜`notice_hint` 未初始化時不查通知｜**不適用**（唯讀；既有程式碼）。`crates/keystore`、`crates/app-service/src/invite.rs:441` 的命中是初始化流程本身的判斷，皆在已取鎖之後，不屬本類型。 | 桌面後端殘留 1 筆：`core.rs:163`（即 ②，行號因新增程式而位移）。 |
| R2：等待沒有時限的網路要求（持鎖中，或使畫面停在等待狀態） | `grep -n "timeout\|\.check()\|download_and_install\|updater()" desktop/src-tauri/src/*.rs`，並讀 `tauri-plugin-updater` 2.14.1 `updater.rs:330,591,735,800,849` 確認時限來源；範圍為桌面後端全部原始碼。引擎經 Git 子行程的網路操作未查時限。 | 共 3 筆：① `update.rs` `update_install` 持鎖中呼叫 `find()`（查詢）｜**已修**（查詢移到取鎖之前並設 30 秒）。② `update.rs` `download_and_install` 持鎖且無時限｜**已修**（`update.timeout` 設 10 分鐘）。③ `update.rs` `update_check` 的查詢無時限，背景檢查可使畫面長留「檢查中」｜**已修**（與 ① 共用 `find()` 的 30 秒時限）。引擎的 Push／Pull 持鎖期間執行 Git 網路操作｜**既有程式碼**（`crates/` 本次未改，屬 M1 既定設計；只列出）。 | 更新器的查詢 1 處、下載 1 處皆帶時限；無未設時限的更新器要求。 |
| R4：發布前的版號核對未涵蓋全部版號來源 | `git grep -n '0\.2\.0'`（排除文件、軌跡與測試資料），範圍為全部追蹤檔。 | 版號來源共 6 處：`Cargo.toml:9`（workspace，8 個套件沿用）｜原未核對｜**已修**。`desktop/src-tauri/Cargo.toml:4`｜原未核對｜**已修**。`desktop/package-lock.json:3`、`:9`｜原未核對｜**已修**。`desktop/src-tauri/tauri.conf.json:4`、`desktop/package.json:4`｜原已核對｜改由同一支腳本核對。兩份 `Cargo.lock` 內本地套件的版號（共 25 筆）｜**未納入**：由 manifest 衍生；CI 的 `cargo test` 未加 `--locked`，鎖檔過期不會擋下發布。`poc/Cargo.lock`｜**不適用**（不在 workspace、不發布）。 | `node scripts/check-versions.mjs v0.2.0` 核對 13 處、exit 0；`v0.2.1` 列出 13 處不一致、exit 1。 |

R3（單一流程的版本核對）與 R5（三處文件敘述）未另做同類掃描：R3 的安裝入口全庫只有 `update_install` 一處（上表 R2 的搜尋可見）；R5 為文件勘正，僅就審查方指出的三處與本輪行為變更涉及的段落修改，其餘文件敘述未逐句核對。

### 修正內容

- **R1**：`core.rs` 新增 `lock_for_update`（先 `create_dir_all` 資料目錄再取鎖，Busy 轉為明確訊息）；`update.rs` 移除 `hold_lock`。測試 `update_lock_is_taken_even_before_init_and_excludes_init_both_ways`：空目錄兩個 handle，驗證未初始化可取鎖、持鎖時另一 handle Busy 且 `init` 被擋下不留設定檔、釋放後可重取、另一操作持鎖時更新 Busy、初始化後同樣互斥。
- **R2**：`update.rs` `find()` 改用 `updater_builder().timeout(30s)`；`update_install` 順序改為查詢 → 核對版本 → 取鎖 → `update.timeout = 10 分鐘` → 下載安裝。**無測試**：需要可控制的更新來源；時限的實際行為未以合成停滯回應驗證。
- **R3**：`update.rs` 新增受管理狀態 `Offered`（`update_check` 記下提示的版號）；`core.rs` 新增 `install_decision` 與 `InstallOutcome`；`update_install` 回傳型別改為 `InstallOutcome`（版本不同回 `changed` 並更新已提示版號、已無新版回 `gone`，皆不安裝）。前端 `api.ts`、`text.ts`（`afterUpdateInstallReturned`、`UPDATE_CHANGED_NOTE`、`available` 狀態加 `changed`）、`UpdatePanel.vue`（顯示變動說明）。測試：後端 `update_installs_only_the_version_that_was_offered`（A→A、A→B、未提示、A→無新版、換版後再確認、序列化）；前端 1 項。**`Offered` 的存取與指令整體流程無測試**（需 Tauri 執行環境）。
- **R4**：新增 `scripts/check-versions.mjs` 與測試 4 項（含逐一漏升）；`release.yml` 改呼叫腳本，並把 Setup Rust 移到核對步驟之前。
- **界定字串**：`release.yml` 以隨機 UUID 產生，並確認不與說明內容重合。
- **R5**：`ARCHITECTURE.md`（流程順序、狀態列條件、核對腳本）、`CHANGELOG.md`（檢查入口的條件、版本變動時的行為）、`DECISIONS.md` D22（鎖、時限、版本核對、版號核對、正式發布與本機驗證簽署的區分、兩項已知限制）、`TASKS.md`。

### 重驗證據（2026-12-14，皆實跑）

| 指令（工作目錄） | 關鍵輸出 | 退出碼 |
|---|---|---|
| `npm test`（`desktop/`） | 23 通過、0 失敗（原 22） | 0 |
| `npm run build`（`desktop/`） | `vue-tsc` 無輸出、vite built | 0 |
| `cargo fmt --check`（`desktop/src-tauri/`） | 無輸出 | 0 |
| `cargo clippy --all-targets -- -D warnings`（同上） | Finished，無警告 | 0 |
| `cargo test`（同上） | 15 通過、0 失敗（原 13） | 0 |
| `node --test scripts/extract-changelog.test.mjs scripts/check-versions.test.mjs`（repo 根） | 6 通過、0 失敗 | 0 |
| `node scripts/check-versions.mjs v0.2.0`／`v0.2.1`（repo 根） | 一致（13 處）／列出 13 處不一致 | 0／1，符合預期 |
| `npx tauri build`（`desktop/`，正式金鑰以檔案路徑帶入） | 1 bundle、1 updater signature；安裝檔 4,788,645 bytes | 0 |
| `node e2e/drive.mjs`（`desktop/`） | 共 106 項，失敗 0 項 | 0 |

未驗證：主 workspace `cargo test --workspace`（`crates/` 未改，未重跑）；CI 工作流程（含新的步驟順序與界定字串）；查詢與下載時限的實際行為；有新版時的提示、版本變動與安裝流程（無真實更新來源）；實際升級。

### 下一步

於 brief 追加 `## r2` 送複審。修正後指紋見 brief r2。

## r2

### 進場核對

- 報告：review r2（檔首狀態「複審完成，R5 漏掃已示警，待老爺裁決續行」）。review 前綴 N=55 的 SHA-256 仍為 `042e99a5…cb950f`，與 r1 所記相同。
- review 本輪基準：N=117，SHA-256 `0e5863d3834b8ac42dd43a2a801d889cfc4dfb0c405edbbefd0358255986d2ac`。
- 審查方記錄：25 檔指紋進場與結束皆符合 brief r2；brief 前綴與 resolution 基準核對相符。
- 評估時交付檔 25 檔未變動；**收到漏掃示警後未做任何修正**。

### 漏掃示警的處置

依 collab-protocol，主導方已停止一般修正、放行與再派，呈使用者裁決是否續行。

- 查證：`CHANGELOG.md:52`（0.2.0「已知限制」）仍寫「尚無自動更新：新版本需手動下載安裝程式覆蓋安裝」，與同節第 23–27 行的自動更新說明相反。`git show HEAD:CHANGELOG.md` 第 46 行已有此句（`f5f09bc` 打包 0.2.0 時所寫，當時屬實）。此句會經 `extract-changelog.mjs` 原樣進入 Release 說明。屬實。
- 漏因：
  1. D22 實作時（12/11）在 0.2.0 節新增自動更新說明，沒有回頭檢查同一節內既有的相反敘述。
  2. r1 修正 R5 時，主導方把它當成「三句文件勘正」，在 resolution r1 寫明不另做同類掃描，理由只是「屬文件勘正」。這不是「該錯誤不可能出現在別處」的理由，不符合可略過的條件；R5 的類型其實是「文件敘述與實作不符」，最低範圍應為本次變更的全部文件。
  3. 因此沒有以「自動更新／手動安裝」等關鍵詞搜尋交付文件，這一句就沒被找到。
- 本句不在 r1 審查方指出的三處之內，r1 審查亦未指出；但它在掃描當時已存在、落在最低範圍內，主導方認定為漏掃，無異議。

### 逐項評估

| 項 | 審查方 | 主導方判定 | 嚴重度 | 查證 | 擬處置（待使用者同意續行後執行） |
|---|---|---|---|---|---|
| 1 R5 殘留：`CHANGELOG.md:52` 與自動更新說明矛盾 | 低 | 採納 | 低 | 讀檔與 `git show` 屬實 | 改述為「0.2.0 是第一個帶自動更新的版本：從 0.1.0 升級或首次安裝仍需手動下載安裝程式；之後的版本才會自動提示」；重取 0.2.0 整節核對；對 R5 補做正式同類掃描 |
| 2 掃描紀錄勘誤 | 低 | 採納 | 低 | resolution r1 的 R1、R2 搜尋範圍確實只列桌面後端與 crates 原始碼；R4 的 `git grep` 不含未追蹤檔；「25 筆本地套件」為字串命中數的誤述 | 只改紀錄：於本檔追加 `## r2 勘誤`，更正筆數（待重跑確認審查方所述 16 本地、9 第三方）、補述搜尋缺口與修前證據的限制 |
| 比較方案：Setup Node.js 移到版號核對之前 | 非必要 | 建議採納 | — | `release.yml` 的核對步驟確實在 Setup Node 之前執行 `node` | 成本低，與已前移的 Setup Rust 一致；待使用者同意 |

審查方對 R1–R4 與界定字串的結論為「修正成立」，未提新的程式缺陷。其所列仍欠執行證據的項目（驗收 1、4、5：實際下載驗簽安裝、同步競爭與停滯下載、CI 與 `latest.json`）與主導方在 brief r2 申報的未測項一致，須等發布後或另備可控更新來源才能驗證。

### 下一步

待使用者裁決是否續行。同意後：R5 正式同類掃描 → 修 `CHANGELOG.md:52` → 追加 `## r2 勘誤` → 重跑擷取腳本與相關測試 →（修正僅涉文件與一行 CI 順序）由使用者決定送 r3 複審或以此輪結案。

### 使用者裁決（2026-12-14，r2）

使用者回覆「同意續行」：修正 r2 兩項、採納 Setup Node 前移；修正後不再送 r3 複審，於 commit 預覽註明本輪修正未經複審。

### 同類掃描表（R5，正式掃描）

| 錯誤類型 | 搜尋方式、實查範圍與時點 | 修正前命中（位置｜命中內容｜處置） | 修正後重跑 |
|---|---|---|---|
| R5：文件敘述與本次實作的行為或現況不符 | `grep -n "自動更新\|手動下載\|手動安裝\|手動重裝\|檢查更新\|更新器\|更新檔\|latest.json\|升級" ARCHITECTURE.md DECISIONS.md CHANGELOG.md TASKS.md README.md ACCEPTANCE.md AGENTS.md PROJECT_PLAN.md`（repo 無 `README.md`；`ACCEPTANCE.md`、`AGENTS.md`、`PROJECT_PLAN.md` 無命中），逐筆讀命中行；另以 `grep -rn "待交叉審查\|尚無自動更新"` 查四份交付文件。時點：brief r2 指紋（14:03）。未查：程式內註解與介面文字的逐句核對（`update.rs`、`core.rs` 新增段與 `UpdatePanel.vue` 於 r1 修正時由主導方改寫，未另掃）；`docs/`、`poc/`、`.amagi/history`。 | 共 4 筆屬本類型：① `CHANGELOG.md:52`｜「尚無自動更新：新版本需手動下載安裝程式覆蓋安裝」｜**已修**。② `ARCHITECTURE.md:95`｜標題「待交叉審查」｜**已修**（審查已進行）。③ `DECISIONS.md:265`｜標題「已實作，待交叉審查」｜**已修**。④ `TASKS.md:578`｜標題「待交叉審查」｜**已修**。其餘命中（`DECISIONS.md` D22 各條、`CHANGELOG.md:23–27,34–37`、`ARCHITECTURE.md:97–100`、`TASKS.md:580–590`）逐筆讀過，與現行實作相符｜**不適用**。`ARCHITECTURE.md:56`、`TASKS.md:293,305,313,314,317,333` 的「待交叉審查」為 M2 段落｜**既有程式碼**（非本任務引入，只列出）。 | `grep -rn "尚無自動更新"` 0 筆；「待交叉審查」殘留 7 筆，皆為上列 M2 既有段落。重取 0.2.0 發布說明 46 行，「自動更新」相關僅第 17 行（功能說明）與第 46 行（改述後的限制），不再矛盾。 |

### r1 同類掃描表勘誤

只改紀錄，r1 表內文字不回填。

- **R4 的筆數**：r1 表寫「兩份 `Cargo.lock` 內本地套件的版號（共 25 筆）」有誤。25 是 `version = "0.2.0"` 的字串命中總數（根 11、桌面 14）；重跑確認其中本地套件為根 8、桌面 8，共 16 筆，其餘 9 筆（根 3、桌面 6）是恰為 0.2.0 的第三方套件。「未納入核對」的結論不變。
- **R4 的搜尋缺口**：`git grep` 只涵蓋已追蹤檔，r1 當時的未追蹤檔（`.github/`、`scripts/`、`update.rs`、`UpdatePanel.vue`）不在其中。r2 補查：這些檔案內的 `0.2.0` 只出現在用法註解與測試資料，沒有版號來源。
- **R1、R2 的搜尋範圍**：r1 表所列範圍為桌面後端原始碼與 `crates/*/src`，未涵蓋本次變更的全部檔案（前端、腳本、CI、文件），低於最低範圍的要求。審查方 r2 已擴至 25 檔、crates 與兩鎖檔重跑，未發現新增命中；主導方未另行重跑全範圍，此處以審查方的結果為據。
- **修前證據的限制**：r1 表的「修正前命中」是修正當時的搜尋結果，r1 的工作目錄沒有留存快照，無法事後重現；可查證的是 brief r1 的指紋與 base `f5f09bc`。

### 修正內容（r2）

- `CHANGELOG.md`：已知限制一句改述為首次安裝與自 0.1.0 升級需手動、之後才會提示。
- `ARCHITECTURE.md`、`DECISIONS.md`、`TASKS.md`：D22 章節標題的審查狀態更新。
- `.github/workflows/release.yml`：Setup Node.js 移到版號核對之前（比較方案，使用者同意）。

修正後指紋：`CHANGELOG.md` `f02f5e52fe26`、`ARCHITECTURE.md` `3831f4937b18`、`DECISIONS.md` `fc253909591e`、`TASKS.md` `2548dac71b52`、`.github/workflows/release.yml` `19e6831465cb`；其餘 20 檔同 brief r2。

### 重驗證據（r2，皆實跑）

| 指令（repo 根） | 關鍵輸出 | 退出碼 |
|---|---|---|
| `node scripts/extract-changelog.mjs v0.2.0 <暫存檔>` | 46 行；第 46 行為改述後的限制 | 0 |
| `node --test scripts/*.test.mjs` | 6 通過、0 失敗 | 0 |
| `node scripts/check-versions.mjs v0.2.0` | 一致（13 處） | 0 |

本輪未改程式碼，未重跑 Rust、前端測試、建置與實機腳本（上次實跑為 r1 修正後）。CI 步驟順序的變更無法在本機驗證。**本輪修正未經審查方複審**（使用者裁決）。

### 下一步

after-task-review → commit 預覽（註明 r2 修正未經複審）。
