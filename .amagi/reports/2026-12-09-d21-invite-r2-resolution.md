---
type: review-resolution
project: amagi-sync
topic: d21-invite
round: r2
date: 2026-12-09
lead: Claude（天城）
reviewer: Codex
status: 已裁決（老爺 2026-12-09「照建議全修」）；F1–F6 已修正並驗證（F2(c) 依裁決不修）；待 r3 複審
---

# D21 r2 複審：主導方評估與處置

報告：`.amagi/reports/2026-12-09-d21-invite-r2-review.md`。交辦單：同前綴 `-brief.md`。
核對：報告所述 base（`1c39c9d`）、分支與檔案數與本機一致；報告落檔後受審程式未被審查方修改（`git status` 除新增報告檔外不變）。

## 總評

- 審查方結論「建議暫緩結案」。R4、R5 已解決；R1、R2、R3、R6、R7 部分解決，另列 F1–F6。
- 天城逐項對照程式查證：**六項的事實陳述全部屬實，沒有誤報**。其中 F3 是天城上一輪修 R3 時新引入的缺口，F1 的離線取消是天城上一輪自選、且列在交辦單「可討論的設計選擇」第 6 項的做法。
- 審查方聲明 F1–F6 為依程式與斷言判讀，未逐項動態重現；天城的查證同樣是讀程式，尚未寫出重現測試。
- 嚴重度天城有兩項看法不同（F2、F4 評為中），但都同意要修。

## 逐項評估

### F1〔審查方：高｜天城：高〕取消、逾期仍可撤銷已成功加入的電腦 —— 採納

- 查證（`crates/app-service/src/invite.rs` `invite_cancel`、`trust_sync.rs` `tidy_invites`、`claim_invite`）
  - `invite_cancel` 以 `if let Ok(r) = trust_sync_locked(..)` 判斷：連不上保管庫時同步回「未執行」（仍是 `Ok`）、同步出錯時直接略過，兩者都會往下在本機撤銷。新電腦若已加入而邀請端還沒同步到，就會被撤銷。屬實。`tests/invite.rs` 的離線取消斷言正是要求這個行為，與驗收第 2 項衝突。
  - 連線正常時，「確認未被使用」與「本機撤銷」之間仍有空窗；撤銷寫入本機後無法收回。屬實。
  - 到期：`tidy_invites` 先 `revoke_if_trusted`，之後才嘗試在保管庫刪邀請包。新電腦若在期限邊界領取成功、邀請端的刪除被拒，本機撤銷已落地。屬實（窗口為秒級或兩台時鐘差）。
  - 「已領取」以 journal 對該裝置清單檔的**最後一筆**紀錄判定；該檔之後被新版本覆寫且新版本未被採用時，會被當成未領取。屬實，條件較窄。
  - `claim_invite` 的重試迴圈沿用進入 `join` 時的時間。屬實。
- 建議修法
  - 取消與到期都改為「**先在保管庫刪掉邀請包成功，才在本機撤銷**」。刪除以當下的保管庫狀態為條件：新電腦若搶先領取，刪除會被拒，重新判定後回報「已被使用」。邀請包已不在保管庫且沒有領取證據者，不可能再被領取，維持直接作廢。
  - 離線或同步出錯時，取消改為「已登記，連上保管庫後生效」（邀請紀錄加一個待取消記號）。
  - 「已領取」改為直接驗證保管庫裡那份清單檔：解得開、簽章有效、簽署者就是替該邀請產生的裝置，即為領取證據，不再依賴 journal 的最後一筆紀錄。
  - 領取的每次重試重新取時間。
- 取捨：離線取消不再立刻生效。天城評估影響很小——離線時的本機撤銷本來就傳不到其他電腦；發布類操作前一定先同步，取消會先生效；若要不論是否已加入都立刻封鎖，另有「撤銷裝置」可用。
- 處置：**待老爺裁決**（高；會反轉上一輪的離線取消行為）。

### F2〔審查方：高｜天城：中〕結果不明可能丟掉唯一續做紀錄；啟用後暫存可能留存 —— 採納，其中一項建議延後

- (a) 領取送出後結果不明（回應遺失，或寫回「已領取」前中斷）時，本機紀錄仍是「未領取」。此時改走第一台電腦設定、或改輸入另一組邀請碼／位址，會把紀錄丟掉；保管庫卻已把這台算成已加入、邀請包也已刪。屬實。後果是多出一台沒有人持有金鑰的可信裝置，需重新邀請並撤銷它；不涉及內容外洩。需要「結果不明」與「接著改走別的流程」兩個條件同時成立，故天城評為中。
  - 修法：送出領取前先把「已送出」寫入加入紀錄；之後任何會丟棄紀錄的入口先向保管庫核對，確認未領取才丟，無法確認就保留並說明。
- (b) `activate_join` 先寫設定檔、後清加入暫存：中途中斷後一般入口視為已初始化，暫存（含這台的金鑰，受 DPAPI 保護）會一直留著；清除失敗還會把已啟用回報成失敗。作廢時先清紀錄才刪鏡像；第一次存加入紀錄失敗時沒有清鏡像。皆屬實。
  - 修法：設定檔寫成即視為加入成功，清暫存失敗不再回錯；之後的操作發現「已初始化且殘留同一裝置的加入暫存」即自動清除。存加入紀錄失敗時補清鏡像。
- (c) 發邀請端在「邀請包已發布、本機尚未確認」之間中斷，重跑會再輪替、重封包、再發布。屬實；r1 resolution 的 R1 建議修法曾寫「發布前先看遠端是否已有同一邀請包」，天城未實作。結果仍正確，代價是多一輪重新加密。
  - 建議：**本輪不修，文件明列為已知限制**。
- 處置：**待老爺裁決**（審查方評高；(c) 屬「修或接受」的取捨）。

### F3〔審查方：高｜天城：高〕同批撤銷的資格判定與正式合併不一致 —— 採納

- 查證（`trust_sync.rs` `apply_revocations_first` 對 `process_file`、`crates/keystore/src/lib.rs` `plan_trust_merge`）
  - 預處理只比對**裝置 ID**；正式合併比對完整的裝置身分（ID＋公鑰），且清單內任何裝置的公鑰與本機紀錄不符即整份不採用。
  - 裝置 ID 是隨機 UUID，不綁定金鑰（`crates/crypto/src/keys.rs`）。因此一份「冒用某台可信裝置的 ID、以另一把金鑰簽署」的清單檔，正式合併會略過，預處理卻會採信它所列的撤銷並立刻寫入本機，而撤銷只增不減。
  - 做得到這件事的人需要：保管庫的寫入權，加上知道某台可信裝置的 ID 與本機的加密公鑰——一台已被撤銷、但 GitHub 權限還沒收回的舊裝置符合。後果是其他電腦把正常裝置全部撤銷、同步癱瘓，需要重新邀請；不會讓內容外洩。
  - 這是天城上一輪修 R3 時引入的缺口。
- 修法：預處理與正式合併共用同一套判定（完整身分、公鑰一致性、清單須包含本機且未把本機列為撤銷）。標準修法，無實質取捨。
- 審查方另指出「預處理累積的撤銷不會因簽署者稍後在同一批被撤銷而收回」：這是已裁決的「互相撤銷兩者皆撤銷」規則的延伸（從寬認定撤銷，失敗方向是多撤銷、可重新邀請）。天城建議**維持**，在文件寫明規則。
- `devices_introduced_by` 只記錄「本機是從哪台的清單第一次得知」；經其他裝置轉述或加入時由邀請包帶入的成員沒有原始引入者。屬實。修法：CLI 與文件註明此限制，空清單不代表從未引入其他裝置。
- 處置：**待老爺裁決**（高）。

### F4〔審查方：高｜天城：中〕同步未取得有效結果仍能進入專案發布 —— 採納

- 查證（`lib.rs` `trust_sync_before_publish`、`trust_sync.rs` `trust_sync_locked`）
  - 連不上保管庫時同步回「未執行」，發布前的把關只擋錯誤與「非 Private」，因此放行；若連線隨即恢復，Push 會在沒有取得最新撤銷的情況下發布。屬實。
  - 同步時發現保管庫剛被別人更新（本機清單檔發布被拒）只記為延後，沒有重新同步；那次更新可能正好帶著撤銷。屬實。
  - 「同步出錯即中止」有程式、沒有測試。屬實（交辦單已自陳）。
- 嚴重度：需要「同步當下斷線、幾秒內恢復」或「別台剛好同時發布撤銷」，後果是多發布一代給剛被撤銷的裝置。天城評為中。
- 修法：發布前同步連不上 → 直接回報連不上（發布本來也會失敗）；遇到遠端同時更新 → 重新同步，數次仍未完成則請使用者重試。讀取類操作維持現行的降級。補「同步出錯即中止、且不發布」的測試。
- 處置：**待老爺裁決**（審查方評高）。

### F5〔中〕接上可誤登記；CLI 依名稱接上會忽略部分選項 —— 採納

- 查證：`project_attach` 只核對專案 ID 與主要分支是否存在於保管庫；桌面入口有檢查 `.git`，CLI `project add --name` 沒有。本專案沒有「移除登記」功能，接錯資料夾後該專案就被占用。`PROJECT_PLAN.md` 明訂既有 repo 必須驗證共同歷史。CLI `--name` 併用多個 `--branch` 或 `--tag` 時只取第一個分支、其餘靜默忽略。皆屬實。
- 修法
  - 檢查移到服務層共用入口：必須是 Git 專案，且與保管庫裡的版本有共同歷史才登記。
  - 共同歷史的確認方式（取捨）：要確實驗證，必須把保管庫內容下載並解密到隔離區（等同 Pull 的前半段，不動工作區），接上會多花一次下載的時間。天城建議採這個做法，驗證不過即不登記。
  - CLI `--name` 併用 `--tag` 或多個 `--branch` 時明確報錯；說明文字寫明「以名稱接上時依保管庫已發布的分支與 tag 登記」。以 ID 登記的離線用法維持不變，文件說明差異。
- 處置：**待老爺裁決**（中，但確認方式有取捨）。

### F6〔中〕信任清單已發布，部分介面沒有交代 —— 採納

- 查證：視窗遇「工作區有未提交變更」直接進確認畫面，不顯示已另外發布信任清單檔；CLI 與桌面後端只在成功時附帶此資訊，出錯時遺失；批次與輪替的結果型別沒有這個欄位；同步已發布後才在本機收尾出錯時，錯誤訊息仍寫「未做任何變更」。皆屬實。
- 修法：把「本次另外發布了信任清單檔」放進各操作的結果（含被拒、待確認、批次、輪替與出錯），不再靠跨呼叫的旗標；修正不實的錯誤訊息；補視窗確認／取消與出錯路徑的測試。標準修法。
- 處置：中，可逕修；因與 F4 改同一段程式，併同 F1–F4 裁決後一起施工。

## 既有測試與完成度（審查方的其他意見）

- 「兩台以同一組邀請碼」的測試是先阻擋再輪流接續，不是同時競爭：屬實。真正的同時競爭需兩個行程，天城評估以「遠端同時前進後第二次領取」的測試涵蓋判定邏輯即可，並在文件註明。
- 離線取消的舊斷言須隨 F1 調整；另補「結果不明」「第二次重試成功」「啟用後清理」與視窗分支的測試：採納。

## 裁決與修正結果（2026-12-09）

老爺裁決：「照建議全修」——採上列各項的建議修法；F2(c) 不修、列為已知限制；F3 的撤銷從寬規則維持並寫入文件；F5 採「下載並解密一次、不動工作區」的確認方式。

| 項目 | 處置 | 修正位置 | 證據 |
|------|------|----------|------|
| F1 | 已修 | `trust_sync.rs` `tidy_invites`／`finish`／`invite_claimed`；`invite.rs` `invite_cancel`／`claim_invite`；`keystore/src/invites.rs` `invite_request_cancel` | `tests/invite.rs`：`d21_offline_cancel_does_not_revoke_a_computer_that_already_joined`、`d21_cancel_revokes_only_after_the_invite_is_removed_from_the_vault`、`d21_expiry_revokes_only_after_the_invite_is_removed_from_the_vault`、`d21_claim_evidence_is_the_signed_file_itself_not_the_last_journal_entry`；既有離線取消測試依新行為改寫 |
| F2 (a)(b) | 已修 | `invite.rs` `drop_unfinished_join`／`claim_state`／`claim_invite`／`activate_join`／`discard_join`；`keystore/src/join.rs` `attempted`；`trust_sync.rs` `trust_sync_locked` 開頭的殘留清除 | `tests/invite.rs`：`d21_join_with_an_unconfirmed_claim_is_kept_until_the_vault_answers`、`d21_leftover_join_record_after_activation_is_swept_and_does_not_fail_the_join`、`d21_join_that_cannot_save_its_record_leaves_nothing_behind` |
| F2 (c) | 不修（裁決） | — | `DECISIONS.md` D21「r2 審查後的裁決」、`TASKS.md` 已知限制 |
| F3 | 已修；撤銷從寬維持 | `trust_sync.rs` `apply_revocations_first`／`acceptable`；`cli/src/app.rs` `DeviceCmd::Revoke` | `tests/trust_sync.rs`：`d21_a_list_signed_with_another_key_under_a_trusted_id_revokes_nobody`、`d21_a_list_contradicting_a_known_key_revokes_nobody`、`d21_a_list_that_revokes_or_omits_this_device_revokes_nobody_else`；CLI 測試檢查「紀錄可能不完整」 |
| F4 | 已修 | `lib.rs` `trust_sync_before_publish`；`trust_sync.rs` `Published::{Raced,Offline}`、`remote_moved`／`lost_connection` | `tests/trust_sync.rs`：`d21_push_does_not_publish_when_the_trust_sync_cannot_reach_the_vault`、`d21_push_does_not_publish_when_the_trust_sync_fails`、`d21_push_resyncs_when_the_vault_moves_and_stops_if_it_keeps_moving` |
| F5 | 已修 | `available.rs` `project_attach`／`verify_attached`／`detach_unverified`；`journal/src/lib.rs` `remove_project`；`cli/src/app.rs` `ProjectCmd::Add` | journal `d21_remove_project_clears_its_local_state_but_keeps_anchors`；CLI `d21_attach_by_name_verifies_shared_history_and_rejects_unused_options`；桌面後端 `d21_attach_an_existing_clone_and_push_reports_trust_list`（擴充）；實機「接上毫無關係的 Git 專案」 |
| F6 | 已修 | `lib.rs` `begin_publishing`、`BatchResult.trust_published`；`dto.rs`；`cli/src/app.rs` `run`／`invite_cancel`／`invites`；`desktop/src-tauri/src/core.rs` `push`／`rotate`；`desktop/src/{text.ts,App.vue,InvitePanel.vue,api.ts}` | 服務層 `d21_batch_and_rotate_results_say_when_the_trust_list_was_published`；CLI `d21_failed_and_batch_commands_also_say_when_the_trust_list_was_published`、取消測試的離線段落；桌面後端 `d21_errors_after_the_trust_list_was_published_say_so`；前端「信任清單另外發布了…」「加入與取消邀請…」 |

### 驗證（2026-12-09，本機；合成資料）

- 主 workspace：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通過；`cargo test --workspace` 273 通過、0 失敗。
- 桌面後端：fmt／clippy 通過；`cargo test` 11 通過。前端：`npm test` 17 通過；`vue-tsc --noEmit` 通過；release CLI 與 `npx tauri build --no-bundle` 建置成功。
- 實機 `desktop/e2e/drive.mjs`：102 項全過。實機建置之後只再改過 `trust_sync.rs` 的一段註解與一項測試，未重新建置。
- 突變檢查第四批 25 項：24 項被對應測試抓到；1 項未被抓到（撤銷預處理只比對簽署者的裝置 ID），查明為等價突變：`TrustBundlePayload::validate` 要求簽署者列在 devices 內，冒名清單必先被「與已知金鑰矛盾」擋下（該項突變有被抓到）。簽署者的直接比對保留作為第二道防線。第三批（r1 的 17 項）重跑：13 項原位置被抓到，4 項因改寫而重新定位後被抓到。

### 與原建議的出入（如實記錄）

- F3 的建議寫「預處理與正式合併**共用**同一套判定」。實作沒有抽出共用函式，而是在預處理內以相同條件重新計算（`acceptable`＋呼叫端的本機過濾）；正式合併仍在 `KeyStore::plan_trust_merge`。兩處條件一致、有測試分別涵蓋，但日後修改一處時須記得同步另一處。
- F6 的建議寫「不再靠跨呼叫的旗標」。實作仍保留 `Service` 內的旗標（發布類操作取鎖後歸零、發布成功時設起），批次與輪替另把結果放進 `BatchResult`；單一 Push 的結果型別來自引擎，未改動，由介面層在結果與錯誤上附加。
- F5 的回復（`detach_unverified`）是盡力而為、不回錯：回復本身失敗時，使用者看到的仍是「驗證不過」的原因。

### 未涵蓋與已知限制

見 `TASKS.md`「D21 交叉審查 r2 修正」的「未涵蓋」「已知限制」。

## 下一步

- r3 複審（只限本輪差異）：交辦單 `.amagi/reports/2026-12-09-d21-invite-r3-brief.md`，報告 `-r3-review.md`。
- 報告回來後逐項評估 → after-task-review → Commit 預覽（待老爺確認）。
