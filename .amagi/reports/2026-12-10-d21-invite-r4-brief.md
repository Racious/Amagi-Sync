---
type: review-brief
project: amagi-sync
topic: d21-invite
round: r4
date: 2026-12-10
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：D21 邀請碼加入新裝置＋信任名單自動同步＋專案探索 r4（複審）

本輪只審 r3 之後的差異。前三輪：`.amagi/reports/2026-12-09-d21-invite-r{1,2,3}-{brief,review,resolution}.md`。r3 的發現與主導方評估見 `-r3-review.md`、`-r3-resolution.md`。

## 目的與驗收

- 目的：確認 r3 的四項發現（G1–G4）已依使用者裁決修正，且修正沒有引入新的缺陷。本輪改動了新電腦領取結果的判定、信任同步的主迴圈、建立邀請前的把關、接上既有資料夾的驗證方式與取消的結果回報。
- 使用者裁決（2026-12-10，原話「照建議全修」，所指為主導方在 r3 resolution 各項的「建議修法」）：
  1. G1：送出領取時記下保管庫版本與時間；保管庫仍是那個版本、且送出未滿 10 分鐘時，視為那次領取可能還會生效，所有放棄路徑（改走第一台設定、換邀請碼、逾期、邀請包不見）都回「尚未確定」並保留紀錄。
  2. G2：取消／到期收尾撤銷後，重走完整同步（取得 head → 匯入 → 整理邀請 → 發布），不再只發布本機清單；建立邀請改用與 Push 相同的發布前把關。
  3. G3：接上既有資料夾改為「先驗證、通過才登記」；驗證在正式登記資料的暫存副本上進行；不過時只還原驗證期間的參照變動，原有參照保留。
  4. G4：取消結果分「完成且已通知」「已在本機撤銷、尚未通知其他電腦」「尚未完成」三種；同步出錯也依本機實際狀態判定；`trust_published` 記號先設後寫 journal。
- 驗收：
  1. 新電腦的領取在「送出後斷線、稍後才在保管庫生效」時，不會因改走第一台設定、換邀請碼或邀請逾期而丟掉紀錄；確定不可能生效（保管庫已前進或超過上限）後才作廢。
  2. 取消收尾發布出去的信任清單，已包含兩次發布之間其他裝置發布的撤銷；建立邀請在信任同步無法確認時不建立、不輪替。
  3. 接錯資料夾不改動正式登記、不刪該資料夾原有的 Amagi 參照（含復原點），也不留下驗證新增的參照；之後仍可接上正確的資料夾。
  4. 取消已撤銷但撤銷未發布時，CLI 與視窗不說成「其他電腦會得知」，也不說成「尚未撤銷」。
  5. r1、r2、r3 已解決的項目不退步。

## Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`1c39c9de68a932675e83351979ead859c6734f23`（＝`origin/main`）。Head：**未提交的工作目錄**（無 staged）。四輪都沒有 commit，無法以 commit 區分本輪差異；請以下列檔案、函式名對照 r3 報告的敘述。
- 檢視方式：`git status --short --untracked-files=all`、`git diff 1c39c9d`；未追蹤檔直接讀檔。範圍取得時間見本檔落檔時間；接手時若範圍已變，請在報告註明。
- **本輪（r3 之後）改動的位置**：
  - `crates/app-service/src/trust_sync.rs`：新增 `Round`、`SYNC_ROUNDS`、`trust_sync_round`；`trust_sync_locked` 改為迴圈（移除「第二次取得 head 後只發布本機清單」的段落）；發布成功時先設 `trust_published` 記號再寫 `META_PUBLISHED`；`report.ignored` 去重。
  - `crates/app-service/src/lib.rs`：新增 `trust_sync_gate(stop, short)`（`trust_sync_before_publish` 改呼叫它）；`engine_run` 拆出 `engine_run_in(&mut Journal, …)`；匯出 `CLAIM_SETTLE_SECS`。
  - `crates/app-service/src/invite.rs`：`invite`（改用 `trust_sync_gate`）；`InviteCancelled` 新增 `unannounced`、`trust_published`；`invite_cancel` 重寫判定；新增 `CLAIM_SETTLE_SECS`、`claim_may_land`、`claim_unsettled`；`claim_invite`（每輪 `now`、`lost` 閉包、送出前記 `attempt_head`／`attempted_at`）；`claim_state`（清單檔不在時的判定）；`stage_join` 初始化新欄位。
  - `crates/keystore/src/join.rs`：`Stored`／`PendingJoin` 新增 `attempt_head`、`attempted_at`（`serde(default)`）。
  - `crates/app-service/src/available.rs`：`project_attach` 重寫（單次取鎖）；新增 `verify_attach`、`available_projects_locked`、`amagi_refs`、`restore_amagi_refs`；移除 `verify_attached`、`detach_unverified`。
  - `crates/journal/src/lib.rs`：移除 `remove_project`，新增 `copy_to`（`VACUUM INTO`）。
  - `crates/cli/src/app.rs`：`invite_cancel` 的三種文字。
  - `desktop/src/api.ts`（`InviteCancelled`）、`desktop/src/text.ts`（`cancelledMessage`）。
  - 測試：`crates/app-service/tests/invite.rs`（檔尾「r3 審查 G1–G4」一段新增 7 項與夾具 `remote_head`／`vault_hook`／`inject_after_next_push`／`accept_pushes`／`remove_vault_hooks`／`age_claim_attempt`；改寫 `d21_first_computer_setup_discards_an_unclaimed_join`）、`crates/journal/tests/journal.rs`（`d21_copy_to_makes_an_independent_snapshot` 取代 `remove_project` 的測試）、`crates/cli/tests/cli.rs`（新增 `d21_cancel_text_says_separately_whether_other_computers_were_told`）、`desktop/src/text.test.ts`（取消訊息）。
  - 文件：`DECISIONS.md`（D21「r3 審查後的裁決」、待決第 13 列）、`ARCHITECTURE.md`（D21 一節）、`TASKS.md`（「D21 交叉審查 r3 修正」）、`.amagi/workflow-state.md`（步驟 15）、`-r3-resolution.md`。
- 不在範圍：`poc/`、`docs/`、`pairing/`、`.amagi/history`、`desktop/node_modules`、`desktop/dist`、各 `target/`；前三輪已審且本輪未動的部分。

## 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入；不得以示意成功替代實測；不改 git config；保管庫只可含密文、位址不得含帳密；審查方只審不改。
- 已裁決（使用者，不必再議）：上列四項，以及 r1、r2 的各項（見 r2、r3 交辦單）。若文件說明不足以讓使用者理解後果，仍請指出。
- 可討論的設計選擇（主導方本輪施工時自行決定，請對等評估）：
  1. G1 的「可能還會生效」以「保管庫 head 等於送出時記下的 head」判定；head 一前進即視為那次以舊 head 為前提的推送不可能再成功。沒有記下版本與時間的舊紀錄比照 r2（直接依讀取結果判定）。
  2. G2 的重走以 `SYNC_ROUNDS`＝3 為上限；仍未收斂記為延後並標 `remote_moved`，交由下次同步。發布類操作前的把關因此可能回「保管庫持續有其他更新」。
  3. G3 的暫存副本放在資料目錄 `tmp/attach-<uuid>.db`，用完即刪（含 `-wal`、`-shm`）；參照快照只涵蓋 `refs/remotes/amagi/*`、`refs/amagi/*`；還原失敗時併同原因回報，不中止。
  4. G4 的 `invite_cancel` 每次同步後依本機現況判定：紀錄仍在＝未完成；紀錄已結案且本機已撤銷＝完成（是否已通知看這次同步有無延後或出錯）；已結案而本機未撤銷＝已被使用。
- 測試手法：G2、G4 以保管庫（本機 bare repo）的 `post-receive`／`pre-receive` hook 製造「兩次推送之間有他機變更」「只接受第一次推送」。保管庫推送時 Amagi 只停用本機鏡像的 hooks，遠端 hooks 照常執行。

## 完成宣稱與證據

- 軌跡：`.amagi/workflow-state.md`「工作線：邀請碼加入新裝置＋信任名單自動同步」步驟 15（15-1～15-6）。逐項處置：`-r3-resolution.md`「裁決與修正結果」。測試清單與未涵蓋：`TASKS.md`「D21 交叉審查 r3 修正」。
- 主導方實跑的證據（2026-12-10，本機；皆為合成資料）：
  - 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace --no-fail-fast` 281 項：280 通過、1 項為既有偶發（重跑通過）。第一次執行在 `sync-core` 中途被中斷，未執行的部分以 `-p amagi-sync-core --no-fail-fast` 補跑。
  - 桌面後端：fmt、clippy `-D warnings` exit 0；`cargo test` 11 通過。前端：`npm test` 17 通過；`vue-tsc --noEmit` exit 0；release CLI 與 `npx tauri build --no-bundle` 成功；實機 `e2e/drive.mjs` 102 項全過。
  - 突變檢查第五批 11 項（G1 四項、G2 三項、G3 三項、G4 一項），全部被對應測試抓到。R9「驗證不過不還原參照」第一次未被抓到，補測試情境後抓到（見下）。
- **主導方自認未證實或較弱之處（請優先檢查）**：
  - `claim_may_land` 的判定是否涵蓋所有「那次推送可能還在路上」的情況，例如：推送其實已生效、保管庫隨後又被他人推進（head 已不同，但自己的清單檔在新 head 中）——此時應走「已領取」而非「作廢」，請確認各呼叫點的順序如此。
  - `trust_sync_round` 迴圈：`Round::Again` 的觸發條件（`finish` 回真）在讀取類同步（不發布）時是否可能無謂地多跑；`report` 跨輪累加的欄位（`published`、`invites_*`、`ignored` 等）是否有重複或遺漏。
  - `invite_cancel` 在「第一輪刪除邀請包成功、撤銷已寫入，第二輪同步出錯」時回 `unannounced` 而非錯誤，是否可能掩蓋需要使用者處理的錯誤。
  - `verify_attach` 以 `copy_to` 建副本後，`engine_run_in` 寫入副本的狀態是否全數隨副本丟棄；引擎是否還會寫入 journal 以外的本機狀態（例如資料目錄內的快取檔）而未被還原。
  - `restore_amagi_refs` 以帶舊值的 `update-ref` 還原；驗證期間若使用者同時操作該資料夾，還原失敗的處理是否恰當。
- **既有測試的修改（請檢查是否掩蓋回歸）**：
  - `tests/invite.rs` `d21_first_computer_setup_discards_an_unclaimed_join`：由「斷線後立即可改走第一台設定」改為「等待上限內被拒並保留紀錄，把送出時間調到上限之外才作廢」（G1 的行為改變）。
  - `tests/invite.rs` `d21_attach_check_never_touches_the_registry_and_keeps_existing_amagi_refs`（本輪新測試）在突變 R9 未被抓到後補了一段情境：只預放復原點時，驗證新增的隔離參照要被移除。原有段落（預放隔離參照，引擎無法快轉而報錯）保留。
  - `journal` 的 `remove_project` 測試隨函式移除，改為 `copy_to` 的測試。
- **既有偶發（非本輪引入，請勿計為本輪缺陷，但若能看出根因歡迎指出）**：平行跑測試時 git 子行程偶發失敗；本輪 4 次、失敗測試不固定（Push 讀回 `ls-tree` 失敗三次、測試夾具 git 指令失敗一次），單獨重跑皆過；12/07 起即有同類紀錄。本輪未改 `sync-core`、`storage-git`。

## 審查重點

- 重要缺陷與需求完成度。請同時檢查「宣稱完成卻缺證據」與「diff 內沒有計畫涵蓋的變更」；未證實不等於未實作。
- G1–G4 是否真的修掉，而不是把問題移到另一條路徑；本輪的修正是否讓 r1–r3 已解決的項目退步。
- 原案與替代案對等：有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節請省略，不以發現數為目標。

## 報告

- 路徑：`.amagi/reports/2026-12-10-d21-invite-r4-review.md`（本機絕對路徑 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-10-d21-invite-r4-review.md`；專案慣例：審查三檔放 repo 內 `.amagi/reports/`）。
- frontmatter：`type: review`、`project: amagi-sync`、`topic: d21-invite`、`round: r4`。
- 內容：核心結論；G1–G4 的複審結果（已解決／部分解決／未解決，附位置與證據）；新發現的必要修正（位置／影響／證據／方向）；值得比較的方案與驗證限制（有才列）。

## 接手

主導方讀報告後逐項評估（採納／異議＋理由＋嚴重度），裁決與修正證據寫入 `.amagi/reports/2026-12-10-d21-invite-r4-resolution.md`；高風險、有異議或有真實取捨者先呈使用者裁決。
