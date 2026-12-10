---
type: review-brief
project: amagi-sync
topic: d21-invite
round: r5
date: 2026-12-10
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：D21 邀請碼加入新裝置＋信任名單自動同步＋專案探索 r5（複審）

本輪只審 r4 之後的差異。前幾輪：`.amagi/reports/2026-12-09-d21-invite-r{1,2,3}-{brief,review,resolution}.md`、`.amagi/reports/2026-12-10-d21-invite-r4-{brief,review,resolution}.md`。r4 的發現與主導方評估見 `-r4-review.md`、`-r4-resolution.md`。

## 目的與驗收

- 目的：確認 r4 的三項發現（H1–H3）已依使用者裁決修正，且修正沒有引入新的缺陷；並確認 r4 報告中標為「部分解決」的 G3、G4 已因 H1、H3 的修正而完整解決。
- 使用者裁決（2026-12-10，原話「照建議全修」，所指為主導方在 r4 resolution 各項的「建議修法」）：
  1. H1：採審查方的方案——引擎在驗證期間逐筆記錄自己寫入的隔離參照（名稱、新值、原值）；驗證不過或正式登記寫入失敗時，只依這份紀錄由後往前以帶舊值的 `update-ref` 還原，不再以前後快照比對整個 `refs/amagi/*`；別人在這段時間寫入或改動的參照一律不碰；還原不了的參照列名回報、不中止。
  2. H2：驗證副本照舊用完即丟；正式登記成功後，在正式資料上再查一次狀態，把信任點、已發布快取、首次來源等寫回正式 journal。這一步盡力而為：失敗不撤銷登記，原因放在回傳的 `status_note`，CLI 與視窗照實顯示。
  3. H3：取消結果新增 `revoked`（本機是否已撤銷替這份邀請產生的裝置），每輪同步後依本機現況判定；「尚未完成但已撤銷」改說「已登記取消，尚未完成；裝置已在本機撤銷」，不再說成「尚未撤銷」；同步出錯時改說「無法確認是否已發布」，不再斷言「尚未通知」。
  4. r4 resolution 提到的 G2 邊界（建立邀請在把關之後、發布之前有他機發布撤銷）列為已知限制，不在本輪修正（`DECISIONS.md` D21「r4 審查後的裁決」）。
- 驗收：
  1. 接錯資料夾時，驗證期間別人寫入或改動的 Amagi 參照（含復原點、隔離參照）保持原狀；驗證自己新增的參照被移除、改動的參照回到原值；正式登記寫入失敗時同樣還原。
  2. 接上成功後，即使離線，狀態畫面仍能顯示驗證時取得的保管庫狀態（信任點、已發布版本、首次來源）；補查失敗不影響登記，且有說明。
  3. 先在本機 `device revoke` 再 `invite-cancel`、且保管庫連不上時，CLI 與視窗說「已登記取消、已在本機撤銷、尚未完成」，不出現「尚未撤銷」或叫使用者再撤銷一次。
  4. r1–r4 已解決的項目不退步。

## Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`1c39c9de68a932675e83351979ead859c6734f23`（＝`origin/main`）。Head：**未提交的工作目錄**（無 staged）。五輪都沒有 commit，無法以 commit 區分本輪差異；請以下列檔案、函式名對照 r4 報告的敘述。
- 檢視方式：`git status --short --untracked-files=all`、`git diff 1c39c9d`；未追蹤檔直接讀檔。範圍取得時間：2026-12-10 13:54；接手時若範圍已變，請在報告註明。
- **本輪（r4 之後）改動的位置**：
  - `crates/sync-core/src/lib.rs`：新增 `pub struct RefWrite { name, new, old }`（約 451 行）；`Engine` 新增欄位 `isolated_writes`（約 445 行）與 `isolated_ref_writes()`（約 623 行）；fetch 寫入隔離參照的迴圈在每次 `update_ref_cas` 成功後記錄一筆（約 990 行）。**這是本工作線第一次改到 `sync-core`。**
  - `crates/app-service/src/available.rs`：`project_attach`（約 70 行起）改為「驗證 → 測試掛鉤 → 正式登記 → 失敗時 `undo_ref_writes` → 成功後補查狀態填 `status_note`」；`verify_attach`（約 147 行）改回傳 `(Res<()>, Vec<RefWrite>)`；新增 `undo_ref_writes`（約 283 行）；移除 `amagi_refs`、`restore_amagi_refs`。
  - `crates/app-service/src/lib.rs`：`ProjectAdded` 新增 `status_note`（約 149 行；`project_add_refs` 填 `None`）；新增 `pub type AttachProbe`、`Service::with_attach_probe`、`take_attach_probe`（約 452–515 行；測試用掛鉤，在驗證與正式登記之間呼叫）。
  - `crates/app-service/src/invite.rs`：`InviteCancelled` 新增 `revoked`（約 122 行）；`invite_cancel`（約 294 行起）每輪先算 `revoked` 再判定；同步出錯時的 `unannounced` 文字改為「無法確認是否已發布」。
  - `crates/cli/src/app.rs`：`invite_cancel` 新增「尚未完成但已撤銷」分支、`unannounced` 文字改寫；`project add` 輸出附 `status_note`（文字末行與 JSON 欄位）。
  - `desktop/src/api.ts`（`InviteCancelled.revoked`）、`desktop/src/text.ts`（`cancelledMessage` 新分支與措辭）。
  - 測試：`crates/app-service/tests/invite.rs` 新增 5 項（`d21_attach_undo_leaves_refs_written_by_others_meanwhile`、`d21_attach_undoes_its_refs_when_registration_cannot_be_written`、`d21_attach_keeps_the_checked_state_for_offline_display`、`d21_attach_still_registers_when_the_follow_up_status_fails`、`d21_cancel_reports_a_device_revoked_beforehand_as_revoked`，約 1602–1740 行）與夾具 `git_in`、`T::ref_of`、`T::joined_c_with_clone`、`registered_at`；r3 的 G4 測試加 `assert!(r.revoked)`。`crates/cli/tests/cli.rs` `d21_cancel_text_says_separately_whether_other_computers_were_told`（約 1498 行）改措辭斷言並新增「離線先 device revoke 再 invite-cancel」段。`desktop/src/text.test.ts` 取消訊息（約 381 行起，新增 `revokedFirst`）。
  - 文件：`DECISIONS.md`（D21「r4 審查後的裁決」，約 246 行，含已知限制）、`ARCHITECTURE.md`（D21 一節，標題改「交叉審查 r1–r4 已修正」）、`TASKS.md`（「D21 交叉審查 r4 修正」，約 534 行）、`.amagi/workflow-state.md`（步驟 16、17）、`-r4-resolution.md`。
- 不在範圍：`poc/`、`docs/`、`pairing/`、`.amagi/history`、`desktop/node_modules`、`desktop/dist`、各 `target/`；前四輪已審且本輪未動的部分。

## 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入；不得以示意成功替代實測；不改 git config；保管庫只可含密文、位址不得含帳密；審查方只審不改。
- 已裁決（使用者，不必再議）：上列 H1–H3 與 G2 邊界列為已知限制，以及 r1–r3 的各項（見前幾輪交辦單與 resolution）。若文件說明不足以讓使用者理解後果，仍請指出。
- 可討論的設計選擇（主導方本輪施工時自行決定，請對等評估）：
  1. H1 的紀錄放在引擎（`sync-core`）而非服務層：只有引擎知道它在 CAS 前看到的原值。紀錄只涵蓋 fetch 寫入的隔離參照；還原以 `update-ref -d <name> <new>`（原本不存在）或 `update-ref <name> <old> <new>`（原本存在）進行，舊值不符即失敗、列名回報，不強制覆寫。
  2. H2 的補查放在正式登記之後、同一把鎖內，失敗只附說明不回錯；替代做法是把副本的狀態列複製回正式 journal，主導方判斷那會讓兩份資料的一致性變成新的維護點，故不採。
  3. 測試掛鉤 `with_attach_probe` 是 `pub`，正式程式不會設定；用來在驗證與正式登記之間模擬「別人同時寫參照」「正式資料唯讀」。
  4. H3 的 `revoked` 以本機信任清單的 `revoked` 是否含該裝置判定，每輪重算，回傳最後一輪的值。
- 測試手法：「別人同時寫參照」以掛鉤在驗證後寫入／改動參照模擬；「正式登記失敗」以掛鉤把 `amagi.db` 設唯讀模擬；離線以改名保管庫目錄模擬；「只接受第一次推送」以保管庫（本機 bare repo）的 `pre-receive` hook 製造。

## 完成宣稱與證據

- 軌跡：`.amagi/workflow-state.md`「工作線：邀請碼加入新裝置＋信任名單自動同步」步驟 16（r4 評估）、17（17-1～17-5，r4 修正）。逐項處置：`-r4-resolution.md`「裁決與修正結果」。測試清單與未涵蓋：`TASKS.md`「D21 交叉審查 r4 修正」。
- 主導方實跑的證據（2026-12-10，本機；皆為合成資料）：
  - 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace --no-fail-fast` 286 項全過（本輪新增 5 項；這次沒有出現既有的 git 子行程偶發）。
  - 桌面後端：fmt、clippy `-D warnings` exit 0；`cargo test` 11 通過。前端：`npm test` 17 通過；`vue-tsc --noEmit` exit 0；release CLI 與 `npx tauri build --no-bundle` 成功；實機 `e2e/drive.mjs` 102 項全過。
  - 突變檢查第六批 8 項，全部被對應測試抓到，還原後原始檔乾淨：S1 還原不帶舊值、S2 正式登記失敗不還原、S3 引擎不記錄寫入（兩項測試皆抓到）、S4 接上後不再查狀態、S5 補查失敗即整體失敗、S6 服務層未完成時不查撤銷、S7 CLI 措辭、S8 視窗措辭。
- **主導方自認未證實或較弱之處（請優先檢查）**：
  - `RefWrite` 只記錄 fetch 寫入的隔離參照。請確認驗證期間（`engine_run_in` → `status()`）引擎沒有其他寫入本機 repo 參照的路徑（例如標籤的隔離參照 `refs/amagi/tags/*`、復原點 `refs/amagi/safety/*`、或其他 `update_ref` 呼叫）未被記錄，否則 H1 只修了一半。
  - `isolated_writes` 隨 `Engine` 存活累加。`verify_attach` 每次建立新引擎，但 `Engine` 在其他長時間存活的用途裡是否會無限增長、或被誤用於其他還原情境。
  - 同一參照在驗證中被寫兩次時，由後往前還原是否必然回到最初狀態；中途某筆還原失敗後，後續（較早）的還原是否仍應繼續或應停止。
  - H2 的補查在正式資料上呼叫 `status()`，它本身也會寫入隔離參照——這是預期行為（與一般查詢狀態一致），但請確認補查失敗時不會留下與「驗證時已還原」矛盾的狀態。
  - `with_attach_probe` 為 `pub` API；是否應改為 `#[cfg(test)]`／feature gate（整合測試在 crate 外，故目前無法直接 `cfg(test)`）。
  - H3：`invite_cancel` 在讀取信任清單失敗時 `revoked` 的取值，及 CLI／視窗在 `revoked` 為真但結果為「已完成」時是否仍正確。
  - 「發布成功後記帳失敗」只以措辭涵蓋，未以測試製造。
- **既有測試的修改（請檢查是否掩蓋回歸）**：
  - `tests/invite.rs` r3 的 G4 測試僅新增 `assert!(r.revoked)`，原斷言未刪。
  - `crates/cli/tests/cli.rs` `d21_cancel_text_says_separately_whether_other_computers_were_told`：「尚未通知」段的斷言改為新措辭（「還無法確認其他電腦已得知」）。
  - `desktop/src/text.test.ts`：測試資料物件補 `revoked` 欄位，`later` 類措辭斷言改寫。
- **既有偶發（非本輪引入，請勿計為本輪缺陷，但若能看出根因歡迎指出）**：平行跑測試時 git 子行程偶發失敗（Push 讀回 `ls-tree` 失敗、夾具 git 指令失敗），單獨重跑皆過；12/07 起即有同類紀錄，r4 這次全套未出現。

## 審查重點

- 重要缺陷與需求完成度。請同時檢查「宣稱完成卻缺證據」與「diff 內沒有計畫涵蓋的變更」；未證實不等於未實作。
- H1–H3 是否真的修掉，而不是把問題移到另一條路徑；G3、G4 是否因此完整解決；本輪的修正（尤其 `sync-core` 的改動）是否讓 r1–r4 已解決的項目或既有同步行為退步。
- 原案與替代案對等：有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節請省略，不以發現數為目標。

## 報告

- 路徑：`.amagi/reports/2026-12-10-d21-invite-r5-review.md`（本機絕對路徑 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-10-d21-invite-r5-review.md`；專案慣例：審查三檔放 repo 內 `.amagi/reports/`）。
- frontmatter：`type: review`、`project: amagi-sync`、`topic: d21-invite`、`round: r5`。
- 內容：核心結論；H1–H3 與 G3、G4 的複審結果（已解決／部分解決／未解決，附位置與證據）；新發現的必要修正（位置／影響／證據／方向）；值得比較的方案與驗證限制（有才列）。

## 接手

主導方讀報告後逐項評估（採納／異議＋理由＋嚴重度），裁決與修正證據寫入 `.amagi/reports/2026-12-10-d21-invite-r5-resolution.md`；高風險、有異議或有真實取捨者先呈使用者裁決。
