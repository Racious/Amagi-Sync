---
type: review-brief
project: amagi-sync
topic: d21-invite
round: r2
date: 2026-12-09
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：D21 邀請碼加入新裝置＋信任名單自動同步＋專案探索 r2（複審）

本輪只審 r1 之後的差異。前輪：`.amagi/reports/2026-12-09-d21-invite-r1-{brief,review,resolution}.md`。

## 目的與驗收

- 目的：確認 r1 的七項發現（R1–R4 高、R5–R7 中）已依使用者裁決修正，且修正沒有引入新的缺陷。
- 使用者裁決（2026-12-09，原話「照建議全修」，所指為主導方在 r1 resolution 提出的建議）：
  1. R1–R4 全修；加入改為「先在保管庫完成領取，才算加入成功」，未完成時明確顯示「尚未完成」並可續做。
  2. 邀請包內含長效金鑰的設計**維持**；文件明寫邀請碼用過後仍須保密、外流就撤銷該裝置；換發金鑰列為後續。
  3. 撤銷**不連帶**：撤銷 B 不自動移除 B 先前引入的裝置，改為撤銷時列出「B 曾引入哪些裝置」。
  4. R6：補做視窗「接上既有資料夾」與 CLI 依名稱取回；其他電腦獨有專案的錨點不實作，改文件明訂。
  5. 升級方式：所有電腦一起更新後再啟用。
  6. R7：保留「信任清單檔可獨立發布」，補測試並在輸出交代。
- 驗收：
  1. 同一組邀請碼至多啟用一台電腦；領取未完成的電腦維持未初始化並可用同一組邀請碼接續；任何中斷點重跑都能收斂（完成或乾淨作廢），不留半初始化。
  2. 邀請端不會因取消或到期而撤銷一台已合法加入的電腦；邀請包消失卻沒有領取證據時不會把它當成已使用。
  3. 同一批信任清單的處理結果與檔案順序無關；被撤銷的復原金鑰不會被舊清單加回。
  4. 發布類操作在信任同步出錯、或途中確認保管庫非 Private 時不發布。
  5. r1 的既有不變量不退步（保管庫只含密文；讀取類操作不發布、不檢查可見性；祕密不落地）。

## Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`1c39c9de68a932675e83351979ead859c6734f23`（＝`origin/main`）。Head：**未提交的工作目錄**（無 staged）。r1 與 r2 都沒有 commit，無法以 commit 區分兩輪；本輪差異請以下列檔案清單與 r1 報告的行號敘述對照。
- 範圍取得時間：2026-12-09 15:37。接手時若範圍已變，請在報告註明實際所見。
- 檢視方式：`git status --short --untracked-files=all`、`git diff 1c39c9d`；未追蹤檔直接讀檔。
- **本輪（r1 之後）改動的檔案**：
  - 新增：`crates/keystore/src/join.rs`（加入暫存紀錄）。
  - 整檔重寫：`crates/app-service/src/invite.rs`。
  - 大幅修改：`crates/app-service/src/trust_sync.rs`（`open_file`、`apply_revocations_first`、`tidy_invites`、`own_trust_update`、`publish_trust_changes`、`trust_sync_locked`、`devices_introduced_by`）。
  - 修改：`crates/keystore/src/lib.rs`（`plan_trust_merge`、`adopt_device`、`add_revocations`、`revoke_device`）、`crates/app-service/src/lib.rs`（`trust_sync_before_publish`、`visibility_of`、`take_trust_published`、`init`、push／rotate／batch 的接線）、`crates/app-service/src/available.rs`（`project_attach`）、`crates/app-service/src/dto.rs`（`PushReportDto.trust_published`）、`crates/cli/src/app.rs`、`crates/cli/Cargo.toml`。
  - 測試：`crates/app-service/tests/{invite.rs,trust_sync.rs,visibility.rs}`、`crates/cli/tests/cli.rs`、`desktop/src-tauri/tests/core.rs`、`desktop/src/text.test.ts`、`desktop/e2e/drive.mjs`。
  - 桌面：`desktop/src-tauri/src/{core.rs,lib.rs}`、`desktop/src/{api.ts,text.ts,AvailablePanel.vue,InvitePanel.vue,SetupPanel.vue}`。
  - 文件：`DECISIONS.md`（D21「r1 審查後的裁決」、待決表第 11–12 列）、`ARCHITECTURE.md`（D21 一節）、`TASKS.md`（「D21 交叉審查 r1 修正」一節）、`.amagi/workflow-state.md`。
- 不在範圍：`poc/`、`docs/`、`pairing/`、`.amagi/history`、`desktop/node_modules`、`desktop/dist`、各 `target/`。

## 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入；不得以示意成功替代實測；不改 git config；保管庫只可含密文、位址不得含帳密；審查方只審不改。
- 已裁決（使用者，不必再議）：上列六項。其中「邀請包內含長效金鑰」「撤銷不連帶」「所有電腦同時更新」是使用者在知悉風險後的選擇；若審查方認為其中任何一項的**文件說明不足以讓使用者理解風險**，仍請指出。
- 可討論的設計選擇（主導方本輪自行決定，尚未經使用者逐項確認，請對等評估）：
  1. 「已被領取」的證據＝保管庫裡出現 `trust/<替邀請產生的裝置>.age`，且邀請端的 journal 記錄該 blob 已驗證採用（`TrustFileOutcome::Imported`）。新電腦在領取 commit 內發布的那份清單由它自己的金鑰簽署。
  2. 新電腦以「保管庫的 `trust/<自己>.age` 位元組是否等於本機加入紀錄裡的那一份」分辨「自己已領取成功」與「被另一台領走」。那份位元組在檢查階段產生後固定不變。
  3. 領取前取得的金鑰存在 `join.dpapi`（DPAPI）；`config.json` 是「已初始化」的唯一判定，最後才寫。
  4. 撤銷先於新增以固定點計算：可信簽署者＝本機仍可信的裝置＋它們的清單所列的裝置；互相撤銷時兩者皆撤銷。
  5. 發布類操作前的信任同步：出錯即中止；離線與「遠端同時更新而延後」不擋。
  6. 連不上保管庫時取消邀請：無法先確認是否已被使用，仍在本機撤銷。
  7. 加入時的保管庫位址與邀請包內簽署的位址採字串完全相同比對。
  8. 接上既有資料夾：以保管庫最新一代所列的全部分支與 tag 登記（`project_attach`）；不檢查本機 clone 與已發布歷史是否相關（交給既有的狀態與 Pull 規則）。
  9. 「Push 前是否另外發布了信任清單檔」以 `Service` 內的旗標（`take_trust_published`）傳給介面，而非改動引擎的回傳型別。

## 完成宣稱與證據

- 計畫與軌跡：`.amagi/workflow-state.md`「工作線：邀請碼加入新裝置＋信任名單自動同步」的「步驟 11（續）」各筆（做了什麼、改了哪些檔、驗證結果、過程中的失敗）。逐項處置與證據：`.amagi/reports/2026-12-09-d21-invite-r1-resolution.md`「裁決與修正結果」。
- r1 各項的修正位置：
  - R1／R2：`crates/app-service/src/invite.rs`（`join`、`stage_join`、`claim_invite`、`activate_join`、`join_storage`、`discard_join`、`invite_cancel`）；`crates/keystore/src/join.rs`；`crates/keystore/src/lib.rs`（`plan_trust_merge`、`adopt_device`）；`crates/app-service/src/trust_sync.rs`（`tidy_invites`）；`crates/app-service/src/lib.rs`（`init`）。
  - R3：`trust_sync.rs`（`apply_revocations_first`、`own_trust_update`、`trust_sync_locked` 的 `alone` 判定、`devices_introduced_by`）；`keystore/src/lib.rs`（`add_revocations`、`revoke_device`）；`app-service/src/lib.rs`（`trust_sync_before_publish`）。
  - R4：`app-service/src/lib.rs`（`trust_sync_before_publish`、`visibility_of`）；`invite.rs`（`publish_invite`、`claim_invite`）；`trust_sync.rs`（`publish_trust_changes` 的 `NotPrivate`）。
  - R5：`crates/cli/src/app.rs`（`read_invite_code`、`DeviceCmd::Join`）。
  - R6：`app-service/src/available.rs`（`project_attach`）；`desktop/src-tauri/src/core.rs`（`attach`）；`desktop/src/AvailablePanel.vue`；`cli/src/app.rs`（`resolve_project`、`restore --name`、`project add --name`）。
  - R7：`app-service/src/lib.rs`（`take_trust_published`）；`cli/src/app.rs`（`Cmd::Push`）；`desktop/src/text.ts`（`pushMessage`）；`desktop/src/InvitePanel.vue`。
- 主導方實跑的證據（2026-12-09，本機；皆為合成資料）：
  - 主 workspace：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace`：257 通過、0 失敗。
  - 桌面後端：`cargo fmt -- --check`、`cargo clippy --all-targets -- -D warnings` exit 0；`cargo test` 10 通過。前端：`npm test` 16 通過；`npm run build` exit 0。
  - 實機 `desktop/e2e/drive.mjs`：101 項全過（release 視窗＋release CLI）。
  - 突變檢查第三批 17 項（腳本每項先驗基準）：17 項全數被對應測試抓到，突變後原始檔已還原。清單見 `TASKS.md`「D21 交叉審查 r1 修正」。
- **主導方自認未證實或較弱之處（請優先檢查）**：
  - 發布類操作前信任同步「出錯」而中止的路徑沒有測試（找不到可穩定觸發的合成情境）。
  - `claim_invite` 的「結果不明後以保管庫現況判定」與「遠端同時前進的重試」：前者只有程式；後者以鎖住分支 ref 模擬「被拒」，三次都被拒後回「尚未完成」，沒有「第二次成功」的測試。
  - `apply_revocations_first` 的固定點：是否存在讓未受信任者的清單被當成可信簽署者、或讓撤銷被規避的排列。
  - 加入紀錄（`join.dpapi`）在各中斷點的殘留：作廢路徑是否都清掉了金鑰與鏡像。
  - 實機測試曾抓到一個單元測試漏掉的問題（多分支專案接上後無法取得狀態，已修並補測試）——可能還有同類「只測了單分支／單專案」的盲點。
- **既有測試的修改（請檢查是否掩蓋回歸）**：
  - `crates/app-service/tests/invite.rs` `d21_invite_code_is_single_use_and_only_for_fresh_directories`：兩處錯誤訊息的斷言由「找不到這組邀請碼」「已有另一台裝置的金鑰」改為「已初始化」（已初始化的資料目錄現在在最前面就被拒）；另移除 `assert_eq!(j.pending, None)`（欄位已取消）。
  - `crates/cli/tests/cli.rs`：`g07_single_branch_output_unchanged_plus_per_ref_detail` 的 Push 文字由完全相等改為「第一行不變＋第二行為信任清單檔說明＋沒有第三行」；`d21_invite_join_available_restore_sync_and_notices` 改以 `restore --name` 取回，並移除 `j["pending"]` 斷言。
  - `desktop/src-tauri/tests/core.rs`：移除 `joined.pending` 斷言。`desktop/src/text.test.ts`：加入訊息的「收尾未完成」案例隨欄位取消而移除。

## 審查重點

- 重要缺陷與需求完成度。請同時檢查「宣稱完成卻缺證據」與「diff 內沒有計畫涵蓋的變更」；未證實不等於未實作。
- r1 各項是否真的修掉，而不是把問題移到另一條路徑；修正之間是否互相矛盾。
- 原案與替代案對等：有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節請省略，不以發現數為目標。

## 報告

- 路徑：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-09-d21-invite-r2-review.md`（專案慣例：審查三檔放 repo 內 `.amagi/reports/`）。
- frontmatter：`type: review`、`project: amagi-sync`、`topic: d21-invite`、`round: r2`。
- 內容：核心結論；r1 各項的複審結果（已解決／部分解決／未解決，附位置與證據）；新發現的必要修正（位置／影響／證據／方向）；值得比較的方案與驗證限制（有才列）。

## 接手

主導方讀報告後逐項評估（採納／異議＋理由＋嚴重度），裁決與修正證據寫入 `.amagi/reports/2026-12-09-d21-invite-r2-resolution.md`；高風險、有異議或有真實取捨者先呈使用者裁決。
