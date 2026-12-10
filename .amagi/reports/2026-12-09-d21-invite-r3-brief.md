---
type: review-brief
project: amagi-sync
topic: d21-invite
round: r3
date: 2026-12-09
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：D21 邀請碼加入新裝置＋信任名單自動同步＋專案探索 r3（複審）

本輪只審 r2 之後的差異。前兩輪：`.amagi/reports/2026-12-09-d21-invite-r1-{brief,review,resolution}.md`、`-r2-{brief,review,resolution}.md`。

## 目的與驗收

- 目的：確認 r2 的六項發現（F1–F4 高、F5–F6 中）已依使用者裁決修正，且修正沒有引入新的缺陷。本輪再次改動了取消／到期、加入紀錄、信任合併預處理與發布前把關的核心流程。
- 使用者裁決（2026-12-09，原話「照建議全修」，所指為主導方在 r2 resolution 各項的「建議修法」）：
  1. F1：取消與到期改為「先在保管庫刪掉邀請包成功，才在本機撤銷」；離線取消改為「已登記，連上後生效」；領取證據改為直接驗證保管庫的清單檔；領取每次重試重取時間。
  2. F2：送出領取前記「已送出」；丟棄加入紀錄前先向保管庫核對，無法確認就保留；啟用後殘留暫存自動清；存加入紀錄失敗補清鏡像。**(c) 發邀請端中斷後重跑多輪替一次：本輪不修，文件列為已知限制。**
  3. F3：撤銷預處理改用與正式合併相同的身分判定；「同批曾被採信的撤銷不收回」**維持**並寫入文件；CLI 註明「曾引入的裝置」可能不完整。
  4. F4：發布前同步連不上 → 直接回報連不上；遠端同時更新 → 重新同步數次，仍不行請重試；補「同步出錯即中止」測試。
  5. F5：接上前確認是 Git 專案且與保管庫版本有共同歷史（下載並解密一次、不動工作區；不過就不登記）；CLI `--name` 併用 `--tag` 或多個 `--branch` 明確報錯。
  6. F6：「另外發布了信任清單檔」放進所有操作結果（被拒、待確認、批次、輪替、出錯）；修正不實訊息；補視窗分支測試。
- 驗收：
  1. 邀請端不會因取消或到期而撤銷一台已合法加入的電腦——包括離線取消、取消與領取競爭、到期邊界三種情況。取消完成後邀請碼無法使用，且撤銷會傳到其他裝置。
  2. 新電腦在任何中斷點（含「領取已送出、結果不明」）都不會丟掉唯一的續做紀錄；啟用完成後不留加入暫存。
  3. 冒用可信裝置 ID、或與已知金鑰矛盾、或把本機列為撤銷／未包含本機的清單，不會讓本機撤銷任何裝置。
  4. Push、批次 Push、輪替在信任同步連不上、出錯、或保管庫持續更新而無法確認時不發布專案內容。
  5. 接錯資料夾（無共同歷史、無所選分支、非 Git）不會留下登記或隔離 ref；之後仍可接上正確的資料夾。
  6. 只要信任清單檔另外發布了，CLI 與視窗在成功、被拒、待確認、出錯時都會交代；離線取消不說成已取消或已撤銷。
  7. r1、r2 已解決的項目不退步。

## Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`1c39c9de68a932675e83351979ead859c6734f23`（＝`origin/main`）。Head：**未提交的工作目錄**（無 staged）。三輪都沒有 commit，無法以 commit 區分；本輪差異請以下列檔案清單、函式名與 r2 報告的敘述對照。
- 範圍取得時間：見本檔落檔時間。接手時若範圍已變，請在報告註明實際所見。
- 檢視方式：`git status --short --untracked-files=all`、`git diff 1c39c9d`；未追蹤檔直接讀檔。
- **本輪（r2 之後）改動的檔案與位置**：
  - `crates/app-service/src/trust_sync.rs`：`apply_revocations_first`（以完整身分計算）、新增 `acceptable`、新增 `invite_claimed`、`tidy_invites`（兩段式）、新增 `finish`、`trust_sync_locked`（殘留加入暫存清除、收尾撤銷後再發布一次）、`Published` 新增 `Raced`／`Offline`、`TrustSyncReport` 新增 `remote_moved`／`lost_connection`、`note_unpublished`、`devices_introduced_by` 的文件。
  - `crates/app-service/src/invite.rs`：`invite_cancel`（改寫）、`join`、新增 `drop_unfinished_join`／`claim_state`／`ClaimState`、`claim_invite`（`attempted`、每次取時間）、`activate_join`（清暫存失敗不回錯）、`discard_join`（先刪鏡像）、`InviteInfo.cancel_requested`。
  - `crates/app-service/src/lib.rs`：`trust_sync_before_publish`（改寫）、新增 `begin_publishing`、`push`／`push_report`／`batch_run`／`rotate` 的接線、`BatchResult.trust_published`、`init`（改用 `drop_unfinished_join`）。
  - `crates/app-service/src/available.rs`：`project_attach`（驗證）、新增 `verify_attached`／`detach_unverified`。
  - `crates/app-service/src/dto.rs`：`BatchResultDto.trust_published`。
  - `crates/keystore/src/invites.rs`：`cancel_requested`、`invite_request_cancel`、`invite_begin` 的沿用條件。`crates/keystore/src/join.rs`：`attempted`。
  - `crates/journal/src/lib.rs`：新增 `remove_project`。
  - `crates/cli/src/app.rs`：`run`（發布類指令統一交代信任清單檔）、`invite_cancel`、`invites`、`DeviceCmd::Revoke`、`ProjectCmd::Add`（`--name` 的選項檢查）。
  - 桌面：`desktop/src-tauri/src/core.rs`（`push`、`rotate`、`with_trust_note`）；`desktop/src/text.ts`（`pushView`、`withTrustNote`、`rotateOutcome`、`cancelledMessage`）、`App.vue`（`push`／`rotate` 與 `trustNoted`）、`InvitePanel.vue`（取消中）、`api.ts`。
  - 測試：`crates/app-service/tests/{invite.rs,trust_sync.rs}`、`crates/journal/tests/journal.rs`、`crates/cli/tests/cli.rs`、`desktop/src-tauri/tests/core.rs`、`desktop/src/text.test.ts`、`desktop/e2e/drive.mjs`。
  - 文件：`DECISIONS.md`（D21「r2 審查後的裁決」）、`ARCHITECTURE.md`（D21 一節）、`TASKS.md`（「D21 交叉審查 r2 修正」一節）、`.amagi/workflow-state.md`（步驟 13）。
- 不在範圍：`poc/`、`docs/`、`pairing/`、`.amagi/history`、`desktop/node_modules`、`desktop/dist`、各 `target/`；r1、r2 已審且本輪未動的部分。

## 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入；不得以示意成功替代實測；不改 git config；保管庫只可含密文、位址不得含帳密；審查方只審不改。
- 已裁決（使用者，不必再議）：上列六項；以及 r1 的六項（見 r2 交辦單）。其中「F2(c) 不修」「同批曾被採信的撤銷不收回」是使用者在知悉取捨後的選擇；若文件說明不足以讓使用者理解後果，仍請指出。
- 可討論的設計選擇（主導方本輪施工時自行決定，請對等評估）：
  1. 取消的實作方式：在邀請紀錄上記 `cancel_requested`，由信任同步把「刪除邀請包」排進發布；發布成功後才撤銷，並再發布一次本機的信任清單檔（兩次發布）。取消完成前邀請碼仍可被使用；新電腦搶先則取消作罷。
  2. 邀請包已不在保管庫、且沒有領取證據時，仍直接撤銷並結案（沿用 r1 裁決）。
  3. 領取證據＝`trust/<裝置>.age` 解得開且簽署者與邀請紀錄的裝置公鑰完全相同；不再看 journal。
  4. 結果不明的加入：保管庫的 `trust/<自己>.age` 位元組等於本機準備發布的那一份＝已領取；存在但不同、或不存在＝未領取（作廢）；讀不到＝保留。
  5. 已啟用後殘留的加入暫存，由 `trust_sync_locked` 開頭順手清除（條件：暫存的裝置就是本機）。
  6. 發布前把關的重試次數沿用 `PUBLISH_ATTEMPTS`（3）；連不上保管庫時 Push 直接失敗（原本會在引擎階段失敗）。
  7. 接上的驗證做法：先登記、再呼叫既有的 `status`（會下載並解密到隔離 ref），不過則以 `Journal::remove_project` 回復並刪除 `refs/remotes/amagi/*`、`refs/amagi/*`；回復是盡力而為、不回錯。
  8. 「另外發布了信任清單檔」仍以 `Service` 內的旗標傳遞（發布類操作取鎖後歸零、同步發布成功時設起），批次與輪替另放進 `BatchResult`；CLI 在 `run` 結尾統一附加，桌面後端出錯時接在錯誤訊息後面。
  9. 視窗在「等待確認未提交變更」期間，以一則訊息說明信任清單已發布，並以 `Row.trustNoted` 把說明帶到確認後的結果。

## 完成宣稱與證據

- 軌跡：`.amagi/workflow-state.md`「工作線：邀請碼加入新裝置＋信任名單自動同步」的「步驟 13」。逐項處置與證據：`.amagi/reports/2026-12-09-d21-invite-r2-resolution.md`「裁決與修正結果」。測試清單與未涵蓋：`TASKS.md`「D21 交叉審查 r2 修正」。
- 主導方實跑的證據（2026-12-09，本機；皆為合成資料）：
  - 主 workspace：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace`：273 通過、0 失敗。
  - 桌面後端：`cargo fmt -- --check`、`cargo clippy --all-targets -- -D warnings` exit 0；`cargo test` 11 通過。前端：`npm test` 17 通過；`vue-tsc --noEmit` exit 0；`npx tauri build --no-bundle` 成功。
  - 實機 `desktop/e2e/drive.mjs`：102 項全過（release 視窗＋release CLI）。實機建置之後只再改過 `trust_sync.rs` 的一段註解與一項測試，未重新建置。
  - 突變檢查第四批 25 項：24 項被對應測試抓到；1 項（撤銷預處理只比對簽署者的裝置 ID）未被抓到，主導方判定為等價突變——`TrustBundlePayload::validate` 要求簽署者列在 devices 內，冒名清單必先被「與已知金鑰矛盾」擋下。**請審查方獨立判斷這個等價性是否成立。** 第三批（r1 的 17 項）重跑：13 項原位置被抓到，4 項因改寫而重新定位後被抓到。
- **主導方自認未證實或較弱之處（請優先檢查）**：
  - 取消的兩段式流程：`tidy_invites` → 發布 → `finish` → 再發布之間任一步中斷後，下一次同步是否都能收斂（特別是「邀請包已刪、撤銷尚未寫入」與「撤銷已寫入、第二次發布未完成」）。
  - 讀取類同步（不發布）遇到 `cancel_requested` 或逾期且邀請包仍在保管庫時的行為：`remove`／`after` 被填入但不發布，是否會留下不一致。
  - `trust_sync_before_publish` 的三種中止是否可能誤擋正常使用（例如只有本機一台、尚未設定保管庫、同步「未執行」的各種原因）；`offline()` 的判定是否涵蓋不足或過寬。
  - `drop_unfinished_join` 的 `NotClaimed` 分支：保管庫裡已有同 ID、不同位元組的清單檔時直接作廢，是否有誤判已領取為未領取的可能。
  - `verify_attached`／`detach_unverified`：驗證失敗時刪除 `refs/amagi/*` 是否可能刪到該資料夾原本就有、屬於另一個已登記專案的 ref；`status` 在驗證途中寫入的其他本機狀態是否都被 `remove_project` 清掉。
  - 取消與領取的競爭只以「鎖住保管庫分支」模擬刪除被拒，不是兩個行程同時寫入；結果不明的加入以改寫加入紀錄模擬。
  - `App.vue` 的互動只靠純函式的單元測試與實機腳本；實機腳本沒有製造「待確認且同時發布了信任清單」的畫面。
- **既有測試的修改（請檢查是否掩蓋回歸）**：
  - `crates/app-service/tests/invite.rs` `d21_invite_cancel_revokes_the_device_and_removes_the_invite`：離線取消段落由「本機立即撤銷」改為「只登記、裝置仍可信，連上後同步才撤銷」（F1 的行為反轉）。
  - `crates/cli/tests/cli.rs`：撤銷沒有引入紀錄的裝置時，斷言由「文字不含『曾引入』」改為「不含『逐一執行』且含『紀錄可能不完整』」；`Cmd::Push` 的 `trust_published` 改由 `run` 結尾統一填入（成功時仍固定輸出此欄位）。
  - `desktop/src/text.test.ts`：`rotateOutcome` 的回傳多了 `trustNoted`；取消未完成的訊息斷言由「含『已撤銷』」改為「含『已登記取消』『尚未撤銷』且不含『已取消邀請』『已撤銷』」。

## 審查重點

- 重要缺陷與需求完成度。請同時檢查「宣稱完成卻缺證據」與「diff 內沒有計畫涵蓋的變更」；未證實不等於未實作。
- r2 各項是否真的修掉，而不是把問題移到另一條路徑；本輪的修正是否讓 r1 已解決的項目退步。
- 原案與替代案對等：有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節請省略，不以發現數為目標。

## 報告

- 路徑：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-09-d21-invite-r3-review.md`（專案慣例：審查三檔放 repo 內 `.amagi/reports/`）。
- frontmatter：`type: review`、`project: amagi-sync`、`topic: d21-invite`、`round: r3`。
- 內容：核心結論；r2 各項的複審結果（已解決／部分解決／未解決，附位置與證據）；新發現的必要修正（位置／影響／證據／方向）；值得比較的方案與驗證限制（有才列）。

## 接手

主導方讀報告後逐項評估（採納／異議＋理由＋嚴重度），裁決與修正證據寫入 `.amagi/reports/2026-12-09-d21-invite-r3-resolution.md`；高風險、有異議或有真實取捨者先呈使用者裁決。
