---
type: review-resolution
project: amagi-sync
topic: d21-invite
round: r1
date: 2026-12-09
lead: Claude（天城）
reviewer: Codex
status: 已裁決並修正（老爺 2026-12-09「照建議全修」）；待 r2 複審
---

# D21 r1 審查：主導方評估與處置

報告：`.amagi/reports/2026-12-09-d21-invite-r1-review.md`。交辦單：同前綴 `-brief.md`。
核對：報告所述 base、範圍與本機一致；報告落檔後受審程式未被審查方修改（`git status` 檔案數不變）。

## 總評

- 七項發現天城逐項對照程式查證，**核心事實全部屬實**，沒有誤報。正常流程（邀請、加入、取回、雙向同步、三台收斂）審查方獨立重跑通過；問題集中在例外路徑（中斷、競爭、撤銷時序）與一項完成度落差。
- 天城的兩處陳述不實，在此更正：
  - 交辦單與文件寫「`join` 寫入本機前先完成全部驗證」。實際上信任清單合併（`plan_trust_import`）與錨點檢查（`check_anchors`）在金鑰、保管庫登記、設定檔寫入**之後**才執行。
  - 企劃列有視窗「接上既有資料夾」與七項突變檢查；實作未做「接上」，也未在 `TASKS.md`「偏離企劃」列出；突變只跑了其中兩項加九項自選。屬天城疏漏。

## 逐項評估

### R1〔高〕領取、取消與到期沒有共同的狀態判定 —— 採納

- 查證（`crates/app-service/src/invite.rs`、`trust_sync.rs` 的 `tidy_invites`）
  - `join` 在刪邀請包失敗（離線、推送衝突、Private 未確認）時仍回成功並附 `pending`。屬實。
  - 兩個資料目錄同時讀到同一個邀請包，可各自完成本機加入，成為兩台相同金鑰與裝置 ID 的電腦。屬實。
  - 新電腦加入後若 7 天內都沒有成功刪掉邀請包（例如收尾失敗後只做 Pull），邀請端的逾期掃描會撤銷這台**已合法加入**的裝置（`expired && in_vault` → `revoke_if_trusted`）。屬實，且是一般使用就可能碰到的情境。
  - `invite_cancel` 先在本機撤銷、後看遠端：新電腦其實已加入但邀請端尚未同步時，按「取消」會撤銷已加入的裝置。屬實。
  - 「已使用」只憑「邀請包不在且裝置仍可信」判定，沒有領取證據。屬實。
  - `invite_confirm` 前中斷後重跑，會再輪替、重封包、再發布。屬實（結果仍一致，但多做一輪）。
- 建議修法（「先領取、後啟用」）
  - 新電腦必須在保管庫完成**領取**才算加入成功：以讀到邀請包的那個 head 為條件，在同一個 commit 內刪除邀請包並發布自己簽署的信任清單檔。
  - 領取未完成（離線等）時回報「尚未完成加入」，本機只留受保護的加入紀錄，一般入口不視為已初始化；之後可續做，不需再解一次邀請包。
  - 競爭時只有一方的領取 commit 會成功；另一方重新取得 head 後發現已被領取，清除本機這次寫入的狀態並回報。以本機記下的「自己發布的那一份信任清單檔」辨認結果未知的情況。
  - 邀請端：「已使用」改以「該裝置簽署的信任清單檔已出現在保管庫」為證據；取消前先同步，已被領取者改回報「已被使用，若要移除請撤銷該裝置」；逾期只在沒有領取證據時才撤銷；發布前先看遠端是否已有同一邀請包。
- 修不掉的部分（設計本質）：持有邀請碼的人都解得開邀請包。軟體能保證只有一方被啟用，不能保證另一方不知道金鑰。見「方案一」。
- 處置：**待老爺裁決後施工**（高風險；改動 `join`、邀請生命週期與視窗的未完成狀態）。

### R2〔高〕加入寫入失敗後留下半初始化，原邀請無法續做 —— 採納

- 查證
  - 設定檔寫入失敗後，金鑰與 `storages` 列已存在；重試時因沒有設定檔而另配 storage ID，撞上 `UNIQUE(storages.url)`。屬實（`invite.rs` 取 `storage_id` 的分支未比照 `storage_add_locked` 沿用同位址的既有列）。
  - `init_device_from_secret` 先寫金鑰、後寫初始信任檔；後者失敗則下次因金鑰已存在而跳過。屬實。
  - 信任合併與錨點檢查在寫入之後。屬實（見總評的更正）。
  - 包內簽署的 `storage_url` 未與目的保管庫核對（D20 手動匯入有核對）。屬實。
- 修法：全部驗證（含信任合併、錨點、保管庫位址核對）移到任何寫入之前；沿用同位址的既有 `storages` 列；各寫入階段可重複執行；「已初始化」的判定與 R1 的加入紀錄合併處理。標準修法，無實質取捨。
- 處置：**待老爺裁決後施工**（高嚴重度，依工作流先呈報；與 R1 同一段程式，一併改）。

### R3〔高〕撤銷與發布未以同一份已確認信任狀態為前提 —— 部分採納

- (a) 同一次同步內，被撤銷裝置的清單檔若排在撤銷通知之前，它新增的成員會被採信並保留。**採納**。修法：先彙整所有可信簽署者的撤銷並套用，再處理新增；反覆到不再變化。
- (b) 被撤銷裝置**先前**已引入的成員不會隨之移除。**屬 D21 已載明的遞移信任限制**。天城建議不做自動連帶撤銷（A 邀請 B、B 邀請 C，日後 B 的舊電腦淘汰撤銷時，C 不應被一併踢出），改為撤銷時通知列出「這台裝置曾引入哪些裝置」，由老爺決定是否一併撤銷。來源已記在 `trust_events.source_device_id`。
- (c) 信任同步失敗後仍繼續發布。**部分採納**：信任同步回錯誤時阻擋發布類操作（原設計是「同步失敗不讓操作失敗」；對發布類操作，天城同意應從嚴）。信任同步與引擎各自 fetch 之間的秒級空窗列為已知限制——要消除須把信任同步併入引擎的發布重試迴圈，改動大，天城評估不值得在本輪做。此子項天城評為中。
- (d) 復原金鑰撤銷沒有留記號，其他裝置的舊清單會把它加回來。**採納，屬實**；D20 手動匯入時影響有限，D21 自動同步後會在老爺不知情下恢復。修法：撤銷復原金鑰時比照裝置移入 `revoked`。
- (e) 「只剩本機一台」的快徑會略過仍需更新的已發布清單檔。**採納**，低。
- 處置：**待老爺裁決後施工**；(b) 請老爺知悉並確認不做連帶撤銷。

### R4〔高〕發布可能忽略較新的 Private 判定 —— 採納（天城評為中）

- 查證：`invite` 在入口檢查一次，中間輪替全部專案可能耗時數分鐘，最後的邀請包發布與重試不再檢查。Push／輪替在入口檢查後，信任發布若再查到「不是 Private／無法確認」只記為延後，後面的專案發布照常進行。屬實。
- 嚴重度：Push 的空窗為秒級，邀請為分鐘級；保管庫在操作途中由 Private 改為 Public 的機率低，故天城評為中。修法便宜：邀請包發布前與每次重試前重查；信任發布判定為非 Private 時中止整個發布類操作。
- 處置：**待老爺裁決後施工**（標準修法）。

### R5〔中〕CLI 把長效裝置憑證留在命令列參數 —— 採納，已修

- 已修：`device join` 移除 `--code`，邀請碼一律從標準輸入讀取一行（互動時在 stderr 提示），讀入後以 `Zeroizing` 清除；帶 `--code` 為用法錯誤。`device invite` 的文字改稱「邀請流程有效期限」，並加註「邀請碼即使用過或過期仍須視同該裝置的金鑰」。
- 改了哪些檔：`crates/cli/src/app.rs`、`crates/cli/Cargo.toml`（加 `zeroize`，已在 lockfile）、`crates/cli/tests/cli.rs`（測試改由標準輸入送碼；新增「帶 `--code` 被拒且不留設定」「空輸入視為格式錯誤」「輸出不含邀請碼」）、`TASKS.md`、`ARCHITECTURE.md`。
- 證據：`cargo clippy -p amagi-sync-cli --all-targets -- -D warnings` 通過；`cargo test -p amagi-sync-cli` 1＋13 通過。
- 未採部分：互動輸入不遮蔽（workspace 禁用 `unsafe`，遮蔽需另加套件；輸入只留在終端機畫面，不進 shell 歷史與行程清單）。視窗的邀請碼輸入框維持明碼——25 個字遮蔽後難以核對，加入成功即清空。請老爺知悉。

### R6〔中〕探索的「接上既有專案」與錨點範圍有缺口 —— 採納

- 視窗「接上既有資料夾」：企劃有、實作沒有，且「＋ 加入專案」會另配新的專案 ID，等於同一個專案變成兩條同步紀錄。屬實，天城疏漏。這正是老爺 12/08 遇到的情境（「可是我本來就已經 clone 下來了耶」），天城建議本輪補做：沿用同一專案 ID 登記既有資料夾，保留原工作區，由既有的 Pull 規則處理歷史差異。
- CLI 仍要抄專案 ID：屬實。建議補 `restore --name <名稱>`（名稱唯一時可用）。小改動。
- 其他電腦獨有專案沒有錨點（走首次信任，仍須由可信裝置簽署）：屬實。天城建議不實作，改在文件明訂「錨點只涵蓋發邀請的電腦已有信任點的專案」——由邀請端代為建立錨點，強度與新電腦自己首次信任相當，收益有限。
- 處置：**待老爺裁決範圍**。

### R7〔中〕兩處舊測試的前置同步遮住了副作用 —— 採納

- 查證：`batch_run(Push)`、`push`、`rotate` 在判斷是否被拒之前就可能先發布信任清單檔；全批被拒或等待未提交變更確認時，保管庫仍會多一個 commit。原測試加上前置同步後不再驗到這件事。屬實。
- 建議：保留「信任清單檔可獨立發布」（撤銷越早傳播越好），但結果要交代「已更新信任名單」；補兩條測試（有待發布信任時的被拒與成功），原斷言不動。視窗「產生邀請碼」的說明補上「會立即發布本機領先的 commit」。
- 處置：**待老爺裁決後施工**（與 R3、R4 的行為定案相關）。

## 值得比較的方案

- 方案一、邀請包內含長效金鑰（原案）對 新電腦自己產生長效金鑰
  - 原案的弱點：保管庫的 Git 歷史永遠留有邀請包密文；日後「邀請碼」與「保管庫讀取權」同時外流，即可還原該裝置的金鑰。
  - 替代案可把風險限制在啟用前，但需要暫時身分、身分轉移、其他裝置再加密一輪，且可能要「回原電腦」一次，抵觸老爺要的「一次完成」。
  - 天城建議：本輪維持原案並完成 R1；文件明寫「邀請碼用過後仍須保密，外流就撤銷該裝置重新邀請」。換發金鑰列為後續項目。**請老爺裁決**。
- 方案二、所有電腦同時更新 對 分階段啟用
  - 舊版讀不了新格式（`trust/`、`invites/` 路徑與 manifest 的 `project_name` 是兩個各自獨立的障礙）。
  - 天城建議：老爺目前裝置少，採「全部先更新再啟用」，寫入部署步驟。**請老爺裁決**。
- 方案三、密碼學與祕密邊界：審查方認為 120 位元＋age scrypt 無須更動，未發現祕密落地。邀請包的 2 MiB 上限前移到讀取前：採納，低，隨其他修正一併處理。

## 驗證缺口

- 突變檢查：企劃所列「不刪邀請檔、信任檔不驗簽、接受不可信簽署者、輪替前匯出錨點、匯入後不發布」第一批未涵蓋。採納，已補跑（新腳本每項先驗基準），結果見下節。
- 審查方未重跑全套、真實視窗與突變；真實 GitHub、兩台實體電腦、發布競態、新舊版混用仍未證實。

## 補跑的突變檢查（2026-12-09，腳本先驗基準再突變）

| 突變 | 結果 |
|------|------|
| N1 新裝置加入後不刪邀請檔 | 被測試抓到 |
| N2 信任清單檔不驗簽章 | 被測試抓到 |
| N3 接受不可信簽署者的信任清單檔 | 被測試抓到 |
| N4 輪替前就匯出錨點 | 被測試抓到 |
| N5 匯入後不發布自己的信任清單檔 | 被測試抓到 |

五項的基準（未突變時對應測試通過）皆由腳本先行確認；突變後原始檔已還原。

## 裁決與修正結果（2026-12-09）

老爺裁決：「照建議全修」——即上文各項的建議修法全部施作；方案一維持原案（邀請包內含長效金鑰，文件明寫風險）；R3(b) 不做連帶撤銷、改為通知；R6 補做「接上既有資料夾」與依名稱取回，錨點範圍改文件明訂；方案二採所有電腦同時更新；R7 保留信任清單檔可獨立發布。以下「處置：待老爺裁決後施工」各項皆已施工。

| 項目 | 處置 | 修正位置 | 證據（測試名稱） |
|------|------|----------|------------------|
| R1 領取／取消／到期的共同判定 | 已修 | `app-service/src/invite.rs`（`join` 三段、`claim_invite`、`invite_cancel`）、`trust_sync.rs`（`tidy_invites`）、`keystore/src/join.rs` | `d21_join_that_cannot_claim_stays_uninitialized_and_resumes`、`d21_two_computers_with_the_same_code_only_one_joins`、`d21_cancel_after_the_invite_was_used_is_refused`、`d21_expiry_spares_a_claimed_invite_and_a_missing_package_voids_it` |
| R2 半初始化與續做 | 已修 | `invite.rs`（`stage_join` 全部驗證在寫入前、`join_storage` 沿用既有登記、`activate_join` 設定檔最後寫）、`keystore/src/lib.rs`（`plan_trust_merge`、`adopt_device`）、`app-service/src/lib.rs`（`init`） | `d21_join_interrupted_after_claim_resumes_without_the_invite`、`d21_join_refuses_an_invite_made_for_another_vault`、`d21_first_computer_setup_discards_an_unclaimed_join`、`s09_join_does_not_claim_the_invite_until_the_vault_is_private`（沿用既有登記） |
| R3(a) 同批撤銷時序 | 已修 | `trust_sync.rs`（`apply_revocations_first`）、`keystore`（`add_revocations`） | `d21_revocations_in_a_batch_apply_before_additions_in_any_order`、`d21_two_devices_revoking_each_other_are_both_revoked` |
| R3(b) 連帶撤銷 | 依裁決不做；改為通知 | `trust_sync.rs`（`devices_introduced_by`）、`cli/src/app.rs`（`device revoke`） | `d21_attach_existing_clone_by_name_push_note_and_revoke_lists_introduced` |
| R3(c) 同步失敗仍發布 | 已修（出錯即中止）；秒級空窗列為已知限制 | `app-service/src/lib.rs`（`trust_sync_before_publish`） | 非 Private 的分支有測試（見 R4）；「出錯」分支**無測試**，僅程式審閱 |
| R3(d) 復原金鑰撤銷記號 | 已修 | `keystore/src/lib.rs`（`revoke_device`） | `d21_revoked_recovery_key_is_not_restored_by_a_stale_list` |
| R3(e) 只剩本機的快徑 | 已修 | `trust_sync.rs`（`META_PUBLISHED`、`own_trust_update`） | `d21_last_remaining_device_still_publishes_its_revocations` |
| R4 較新的 Private 判定 | 已修 | `app-service/src/lib.rs`（`trust_sync_before_publish`、`visibility_of`）、`invite.rs`（`publish_invite`、`claim_invite`） | `s09_push_stops_when_the_vault_stops_being_private_during_the_trust_sync`、`s09_invite_is_not_published_when_the_vault_stops_being_private`、`s09_join_does_not_claim_the_invite_until_the_vault_is_private` |
| R5 命令列參數 | 已修（裁決前） | `cli/src/app.rs` | 見上文 R5 |
| R6 接上既有專案與錨點範圍 | 已修；錨點範圍文件明訂 | `app-service/src/available.rs`（`project_attach`）、`desktop/src-tauri/src/core.rs`（`attach`）、`desktop/src/AvailablePanel.vue`、`cli/src/app.rs`（`restore --name`、`project add --name`）、`DECISIONS.md` D21 | `d21_attach_an_existing_clone_and_push_reports_trust_list`（桌面後端）、CLI `d21_attach_existing_clone_by_name…`、`d21_invite_join_available_restore_sync_and_notices`、實機 e2e |
| R7 舊測試遮住副作用 | 已修（補測試＋輸出交代） | `app-service/src/lib.rs`（`take_trust_published`）、`cli/src/app.rs`（`Cmd::Push`）、`desktop/src/text.ts`、`InvitePanel.vue` | `d21_refused_push_still_publishes_the_pending_trust_list_and_nothing_else`、`d21_successful_push_publishes_the_pending_trust_list_as_its_own_commit`、CLI `d21_push_says_when_it_also_published_the_trust_list` |
| 方案三 2 MiB 上限前移 | **未做** | — | `StorageProvider::read` 沒有大小參數；本輪不改儲存層介面，列為已知限制 |

### 驗證（修正後，2026-12-09，本機；皆為合成資料）

- 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通過；`cargo test --workspace` 257 通過、0 失敗。
- 桌面後端：fmt、clippy 通過；`cargo test` 10 通過。前端：`npm test` 16 通過；`npm run build` 通過。
- 實機 `desktop/e2e/drive.mjs`：101 項全過（release 視窗＋release CLI）。
- 突變檢查第三批 17 項（每項先驗基準）：結果見下表。

| 突變 | 結果 |
|------|------|
| P1 逾期時不看領取證據（已加入的新電腦被當成逾期撤銷） | 被測試抓到 |
| P2 取消邀請前不確認是否已被使用 | 被測試抓到 |
| P3 保管庫已有該裝置的信任清單檔就當成自己領取成功 | 被測試抓到 |
| P4 領取被拒仍當成已領取（未確認就啟用） | 被測試抓到 |
| P5 不核對邀請包所記的保管庫位址 | 被測試抓到 |
| P6 已領取未完成的加入可被第一台設定蓋掉 | 被測試抓到 |
| P7 匯入前不先套用撤銷（結果取決於檔案順序） | 被測試抓到 |
| P8 撤銷復原金鑰不留撤銷記號 | 被測試抓到 |
| P9 只剩本機就不再同步（已發布的清單不反映撤銷） | 被測試抓到 |
| P10 信任同步判定非 Private 時 Push 照常進行 | 被測試抓到 |
| P11 領取邀請前不確認保管庫為 Private | 被測試抓到 |
| P12 發布邀請包前不再確認 Private（只靠入口那一次） | 被測試抓到 |
| P13 不回報 Push 前另外發布了信任清單檔 | 被測試抓到 |
| P14 接上既有資料夾時沒有沿用保管庫裡的專案 ID | 被測試抓到 |
| P15 撤銷時不列出它曾引入的裝置 | 被測試抓到 |
| P16 依名稱取回時不比對名稱（取第一個） | 被測試抓到 |
| P17 接上既有資料夾只登記所選的那個分支 | 被測試抓到 |

### 施工過程中的失敗（如實記錄）

- **實機測試抓到一個產品問題**：多分支專案「接上既有資料夾」後狀態為「無法取得狀態」。第一版只登記所選分支，與保管庫已發布的分支不一致。單元測試只用單分支專案而漏掉。已改為依保管庫最新一代的全部分支與 tag 登記，並補多分支的後端測試與實機步驟。
- 新測試數項第一次失敗為測試本身的錯（裸庫不支援的 Git 指令、回傳型別斷言、識別碼格式、結束碼）；修的是測試，產品程式未為遷就測試而改。
- 兩項既有測試的預期隨行為改變而更新（已初始化的資料目錄再輸入邀請碼的訊息；配對後第一次 Push 的文字多一行說明）。
- `s09_public_blocks_every_publish_path` 曾出現一次「無法啟動 Git：存取被拒 (os error 5)」，重跑通過；屬既有的偶發環境問題，根因未查。

### 仍未解決或未證實

- 發布類操作前信任同步「出錯」而中止的路徑沒有測試。
- 領取結果不明後由保管庫現況判定、遠端同時前進後第二次領取成功：只有程式，沒有測試。
- 兩台都輸入過同一組邀請碼的電腦都知道那把金鑰（設計本質；軟體只保證一方被啟用）。
- 真實 GitHub Private 保管庫與兩台實體電腦的跨機驗收未做。

## 下一步

- 送 r2 複審：`.amagi/reports/2026-12-09-d21-invite-r2-brief.md`；報告回來後逐項評估寫入 `-r2-resolution.md`。
- 複審無阻擋項後：after-task-review → Commit 預覽（待老爺確認）→ 實機跨機驗收。
