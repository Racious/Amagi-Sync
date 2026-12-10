---
type: review-resolution
project: amagi-sync
topic: d21-invite
round: r5
date: 2026-12-10
lead: Claude（天城）
status: 已裁決（老爺 2026-12-10「四項全修」），四項已修正並驗證
---

# r5 審查處置：D21 邀請碼加入新裝置＋信任名單自動同步＋專案探索

報告：`.amagi/reports/2026-12-10-d21-invite-r5-review.md`（Codex）。結論「建議暫緩整體結案」：H1 已解決；H2、H3、G3、G4 部分解決；新列 I1–I4。未見 r1–r4 已關閉項目退步。

天城逐項對照原始碼查證，四項事實全部屬實，無誤報。I1、I2 是本輪交付的缺口；I3、I4 是既有引擎行為（D20 與 M0 起就存在），本輪只是讓它們在「接上」路徑上浮現。

## 逐項評估

| 項目 | 判定 | 嚴重度 | 查證 | 建議修法 |
|---|---|---|---|---|
| I1 桌面丟掉補查說明 | 採納 | 中 | `desktop/src-tauri/src/core.rs` `attach` 只回 `ProjectDto`（ID、路徑、分支、標籤），`status_note` 在這裡被丟掉；`AvailablePanel.vue` 一律顯示 `attachMessage` 的一般成功文字。步驟 17-2 寫「視窗靠刷新」——刷新若成功，補查失敗的說明就看不到了，與交辦單「CLI 與視窗照實顯示」不符。 | `attach` 改回傳 `{ project, status_note }`；`attachMessage` 有說明時改為「已接上，但尚未取得保管庫最新狀態（原因）」。補桌面後端與前端文字測試。 |
| I2 取消的措辭與判定過度推論 | 採納 | 中 | 1）`pending && revoked` 時 CLI／視窗說「邀請尚未從保管庫移除」，但 `still_listed` 只代表本機紀錄還在：可能是新電腦已領取並刪包，或刪包、撤銷後移除紀錄失敗。2）已撤銷時若另發布了信任清單，那份清單其實含撤銷，附註卻說「還不含這筆取消」。3）`invites_used` 分支（`invite.rs` 約 317 行）沒查撤銷，已撤銷仍叫使用者去撤銷。4）先手動撤銷、新電腦已領取、同步在整理完邀請後才出錯時，`invites_used` 隨錯誤遺失，會被說成「已取消」。 | 1）改說「取消收尾尚未確認」，不斷言邀請包仍在。2）附註只說「另已發布本機的信任清單」，已撤銷時不加「還不含」。3）已領取分支也查撤銷，已撤銷時不再指示撤銷。4）結案種類改查 journal 的信任事件（`InviteUsed` 與否），不依賴這次同步的回傳。補服務層與兩端測試。 |
| I3 首次來源寫入中斷後不會補回 | 採納（既有） | 低–中 | `sync-core` fetch 依序寫信任點、已發布快取、首次來源，三筆各自提交。中間失敗時信任點已存在，下次 `first_trust` 為假，首次來源永遠是空的。H2 的說明「下次連線查詢狀態時會補上」在這情況不成立。同一問題也影響取回與一般首次查詢，不限接上。需磁碟或資料庫鎖定錯誤才會發生。 | 首次來源與信任點在同一筆 journal 交易寫入（`record_trust` 增加首次來源參數）；已發布快取維持另寫（只供顯示、下次會重建）。補「首次寫入中途失敗、恢復後來源正確」的測試。改動在共用引擎與 journal。 |
| I4 一次性參照刪除失敗不回報 | 採納（既有） | 低 | `apply_object` 寫入隨機 `refs/amagi/incoming/*`，清理時忽略 `delete_ref` 結果且不帶預期值；這些不在 `RefWrite` 內。接錯的資料夾沒有正式登記，啟動恢復不會清它。殘留只是指向已取回物件的參照，不影響工作區與分支；需刪除失敗（鎖定、I/O）才發生。 | 清理改帶預期值；刪不掉的加入 `RefWrite` 清單（原本不存在、新值＝寫入值），交給既有的 `undo_ref_writes` 再試並列名。不需整個命名空間快照。 |

## 對報告其他意見

- 「交辦單稱首次改 `sync-core` 須縮限為首次引入 `RefWrite`」：接受。r1 已在同檔加入 `folder_name`、`project_name`，交辦單措辭不精確，下輪交辦更正。
- 同名參照多寫、引擎紀錄累積、測試掛鉤為 `pub`：審查方判定現階段無須改，天城同意。

## 待老爺裁決

- I1、I2 是明確的交付缺口，修法標準、沒有取捨，天城建議直接修。
- I3、I4 是既有引擎行為，審查方要求「修或接受限制」由老爺決定：
  - **一起修**（天城建議）：兩者改動都小（I3 一個 journal 交易、I4 一個清理迴圈），能讓 H2 的承諾與 G3 的保證完整成立；代價是再動一次共用引擎，需跑完整驗證。
  - **列已知限制**：本輪只修 I1、I2，並把 H2 的說明改成不承諾一定會補上、G3 的宣稱縮限為「不含一次性參照清理失敗」。

## 裁決與修正結果

老爺 2026-12-10 裁決「四項全修」。軌跡：`.amagi/workflow-state.md` 步驟 19（19-1～19-5）。

| 項目 | 結果 | 修正位置 | 證據 |
|---|---|---|---|
| I1 | 已修正 | `desktop/src-tauri/src/{core.rs,lib.rs}`（`Attached { project, status_note }`）、`desktop/src/{api.ts,AvailablePanel.vue,text.ts}`（`attachMessage(repo, statusNote)`） | 桌面 `d21_attach_passes_the_follow_up_status_note_to_the_window`（驗證後斷線、說明帶到回傳、之後重新查詢成功）；`text.test.ts` 有說明時為 refused 且含原因；突變 U1、U2 抓到 |
| I2 | 已修正 | `crates/app-service/src/invite.rs`（`is_revoked`、`used(revoked)`、`closed_as_used` 查 journal 結案事件）、`crates/cli/src/app.rs`、`desktop/src/text.ts`；測試用掛鉤 `Service::with_tidy_fault`（`lib.rs`、`trust_sync.rs`） | `tests/invite.rs` 新增 3 項（領取＋手動撤銷、整理後出錯判為已使用、結案後出錯仍判為已取消）；CLI、前端措辭斷言；突變 U3–U7 抓到 |
| I3 | 已修正 | `crates/journal/src/lib.rs`（`record_trust_first`／`write_trust` 同一交易）、`crates/sync-core/src/lib.rs`（首次信任改呼叫它） | `journal` `d21_first_trust_origin_is_written_together_with_the_trust_point`；既有 D20 來源測試仍過；突變 U8、U9 抓到 |
| I4 | 已修正 | `crates/sync-core/src/repo.rs`（`delete_ref_cas`）、`crates/sync-core/src/lib.rs`（`apply_object` 刪不掉者記入 `RefWrite`） | `tests/invite.rs` `d21_attach_names_one_time_refs_it_could_not_clean_up`（佔住 `packed-refs.lock`）；突變 U10 抓到 |

- 全套：主 workspace fmt、clippy 通過，`cargo test --workspace --no-fail-fast` 291 項全過；桌面後端 12、前端 17、`vue-tsc` 通過；release CLI、Tauri 建置成功；實機 e2e 102 項全過；突變第七批 10/10 抓到。
- 未涵蓋：I3 引擎層「信任點寫入後、快取寫入失敗」無法以測試製造（以 journal 同交易測試與程式碼審閱涵蓋）；`AvailablePanel.vue` 傳遞說明的那一行無單元測試（型別檢查與實機涵蓋一般路徑）；`with_tidy_fault` 為新增的 `pub` 測試掛鉤，比照 `with_attach_probe`。
- 已知限制（已列入 `DECISIONS.md`）：認出邀請已被領取時，移除本機紀錄與寫入「已被使用」事件之間失敗，取消仍可能說成已取消。
- 下一步：由老爺決定送 r6 複審（只限 r5 之後差異）或進入 after-task-review 與提交。
