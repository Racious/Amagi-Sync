---
type: review-resolution
project: amagi-sync
topic: d21-invite
round: r3
date: 2026-12-09
lead: Claude（天城）
reviewer: Codex
status: 已裁決（老爺 2026-12-10「照建議全修」），四項已修正並驗證；待 r4 複審
---

# D21 r3 複審：主導方評估與處置

報告：`.amagi/reports/2026-12-09-d21-invite-r3-review.md`。交辦單：同前綴 `-brief.md`。
核對：報告所述 base（`1c39c9d`）、分支與本機一致；報告落檔後受審程式未被審查方修改（`git status` 除新增報告檔外不變）。

## 總評

- 審查方結論「建議暫緩結案」。F1、F3 可關閉；F2、F4、F5、F6 部分解決，另列 G1–G3（高）、G4（中）。
- 天城逐項對照程式查證：**四項的事實陳述全部屬實，沒有誤報**。四項都落在本輪（r2 修正）新寫的程式裡。
- 審查方聲明 G1、G2 為靜態時序推論、未實機重現；G3 以合成倉庫實測了「既有 ref 會被選中」。天城的查證同樣是讀程式。
- 第四批突變中未被抓到的那一項：審查方同意是等價突變，並補上天城漏掉的一步論證（兩張對照表每輪由同一份資料建立，所以只查 ID 時另一道檢查仍會做完整比較）。記為「24 被抓、1 條件等價」。
- 嚴重度天城只有 G1 看法不同（評為中），四項都同意要修。

## 逐項評估

### G1〔審查方：高｜天城：中〕結果不明時，一次讀取無法排除「稍後才完成」的領取 —— 採納，修法有取捨

- 查證（`crates/app-service/src/invite.rs` `claim_state`、`drop_unfinished_join`、`claim_invite`）
  - `claim_state` 讀一次保管庫：這台裝置的清單檔不存在即回「未領取」，加入紀錄隨即作廢。屬實。
  - `claim_invite` 在「邀請已過期」時回 `Lost` 並作廢，同樣只看當下那一次讀取。屬實。
  - 會出問題的順序：領取的發布已送出 → 本機程式中斷 → 保管庫**稍後**才完成那次更新 → 使用者在這之前重試或改走第一台設定，讀到的還是舊版本 → 紀錄被丟。結果是保管庫把這台算成已加入、邀請已消耗，本機卻沒有金鑰。
- 嚴重度：需要「程式在送出後的瞬間中斷」且「保管庫在使用者下一次操作之後才完成」，窗口以秒計；後果是多出一台沒有人持有金鑰的可信裝置，要撤銷它並重新邀請，不涉及內容外洩。天城評為中。
- 可以確定不會成立的情況：領取的發布以「當時的保管庫版本」為條件。保管庫版本只要已經變了、而這台的清單檔仍不在，那次發布就不可能再成功。
- 建議修法
  - 送出領取前，把「當時的保管庫版本」與「送出時間」一併記入加入紀錄。
  - 之後任何要丟棄紀錄的地方（改走第一台設定、換邀請碼、邀請已過期）共用同一個判定：
    - 保管庫版本已經變了、且這台的清單檔不在 → 確定沒有領取，可以丟。
    - 保管庫版本沒變 → 距離送出**未滿 10 分鐘**就保留並回報「結果尚未確認，請稍後再試」；超過 10 分鐘視為那次發布已不可能完成，可以丟。
- 取捨：審查方另提「存多筆待決紀錄」讓其他初始化不被擋住，天城認為過重，不建議。10 分鐘是天城定的保守值（一次 Git 推送不會在中斷後隔這麼久才完成）；沒有這個上限的話，保管庫長期沒有其他更新時紀錄會永遠卡住。
- 處置：**待老爺裁決**（審查方評高；等待上限是取捨）。

### G2〔審查方：高｜天城：高〕取消收尾的第二次發布沒有重新合併；邀請內的輪替沒有共用把關 —— 採納

- 查證（`crates/app-service/src/trust_sync.rs` `trust_sync_locked`、`invite.rs` `invite`）
  - 取消或到期的收尾會撤銷裝置，接著重新取得保管庫版本、發布本機的信任清單檔。這第二次只列出檔案來準備自己的更新，**沒有匯入其他裝置的清單**。兩次發布之間若有另一台電腦發布了撤銷，第二次發布會正常成功、不回報「遠端同時更新」，發布前的把關因此放行，接著的 Push 用的是沒看過那筆撤銷的名單。屬實。這正是 F4 要防的事，只是換了一條路徑。
  - `invite` 建立邀請前的同步只擋「連不上」與「非 Private」，沒有處理「遠端同時更新」，隨後就輪替全部專案。屬實。
- 修法（標準做法，無實質取捨）
  - 收尾後若需要再發布，改為**從頭再跑一次完整同步**（取得版本 → 匯入 → 整理 → 發布），不再走只發布不匯入的捷徑；仍未收斂就回報「遠端同時更新」，交給把關重試。
  - `invite` 改用與 Push 相同的把關（`trust_sync_before_publish`）。
  - 補測試：在兩次發布之間插入另一台的名單變更，確認之後的專案操作看到新名單或中止；邀請遇持續更新時不輪替。
- 處置：**待老爺裁決**（高）。

### G3〔審查方：高｜天城：高〕接錯資料夾會清掉既有的 ref，登記也可能殘留 —— 採納，修法有取捨

- 查證（`crates/app-service/src/available.rs` `project_attach`、`detach_unverified`）
  - 驗證不過時，回復程式把該資料夾 `refs/remotes/amagi/` 與 `refs/amagi/` 底下的 ref **全部**刪除，沒有分辨哪些是這次驗證才寫的。那個資料夾若原本就有 Amagi 的 ref（曾在另一個資料目錄登記過、或與另一個工作樹共用 ref），其中 `refs/amagi/safety/*` 是 Pull 前留的復原點，會一併消失。屬實。這是天城本輪新寫的回復程式造成的。
  - 登記、驗證、回復各自取一次鎖。登記後程式中斷，或回復時鎖被別的操作占住，登記就會留下；畫面仍說「未登記」，之後接正確的資料夾會被「已登記」擋住，而本程式沒有移除登記的功能。屬實。
- 建議修法：**先驗證、通過才登記**（審查方的首選）
  - 整個接上流程只取一次鎖。
  - 驗證時用一份臨時的登記資料（放在資料目錄的暫存區，用完即刪），正式的登記資料在驗證通過前完全不動，因此不會有殘留的登記。
  - 驗證前記下該資料夾現有的 Amagi ref 與其指向；驗證不過時只刪「這次新增的」、把「被改動的」還原成原值，原本就有的不動。
  - 本輪新增的 `Journal::remove_project` 隨之用不到，一併移除（連同它的測試）。
- 取捨：另一種做法是維持「先登記、再驗證」，改加一個「待驗證」記號供下次啟動時回復。天城認為狀態較多、較容易出錯，不建議。建議的做法在驗證途中被強制中止時，可能在那個資料夾留下這次新增的隔離 ref（不影響工作區與分支，也不會留下登記）。
- 補測試：資料夾原本就有復原點與隔離 ref 時驗證不過，兩者原樣保留；驗證不過後正確的資料夾可以接上；正式登記資料在驗證不過時完全沒有變化。
- 處置：**待老爺裁決**（高；做法有取捨）。

### G4〔中〕取消部分成功、發布後出錯時，訊息仍會漏報或說反 —— 採納

- 查證（`trust_sync.rs` `finish` 之後的第二次發布、`invite.rs` `invite_cancel`、`crates/cli/src/app.rs` `invite_cancel`、`desktop/src/text.ts` `cancelledMessage`）
  - 收尾已撤銷裝置並結案之後，第二次發布若出錯，`invite_cancel` 會回報「待完成」，CLI 與視窗把它說成「尚未撤銷、邀請碼仍可能被使用」——實際上已撤銷、邀請包也已刪除。屬實（說反）。
  - 第二次發布只是延後時，`invite_cancel` 因紀錄已消失而回報完成，沒有交代「其他電腦還不知道這筆撤銷」。屬實（漏報）。
  - 「另外發布了信任清單檔」的記號是在寫入本機紀錄**之後**才設起；寫入失敗時，即使保管庫已收到也不會交代。屬實。
  - 取消邀請本身若另外發布了信任清單檔，CLI 與視窗的回傳沒有帶出。屬實。
- 修法（標準做法）
  - 取消的結果改為分開表示三件事：邀請包是否已從保管庫刪除、裝置是否已在本機撤銷、撤銷是否已發布給其他電腦。CLI 與視窗據此組訊息；判斷不出來的階段用中性的說法並提示手動同步。
  - 保管庫確認收到就先設記號，再寫本機紀錄。
  - 補測試：第二次發布延後、第二次發布出錯兩種情況的 CLI 與視窗訊息。
- 處置：中，屬可逕修；因與 G2 改同一段程式，併同 G1–G3 裁決後一起施工。

## 審查方的其他意見

- F1、F3 可關閉；r1、r2 既有測試的修改未見掩蓋回歸。
- 驗證限制：分支鎖、改寫加入紀錄、純函式測試不能代替真正的並行與「中斷後延遲完成」；視窗「待確認且同時發布了信任清單」的畫面沒有實機步驟。天城同意，已列在 `TASKS.md`「未涵蓋」；G1、G2 修正時會補上能在兩個動作之間插入變更的合成測試。
- 審查方未獨立重跑 workspace 測試、實機腳本與突變檢查，只實跑了前端 17 項。

## 裁決與修正結果

老爺 2026-12-10 裁決「照建議全修」：四項依上方各項的「建議修法」施工，G1 採 10 分鐘上限、G3 採「先驗證、通過才登記」，並依建議送 r4。軌跡：`.amagi/workflow-state.md` 步驟 15。設計裁決：`DECISIONS.md` D21「r3 審查後的裁決」。測試與未涵蓋：`TASKS.md`「D21 交叉審查 r3 修正」。

| 項目 | 處置 | 修正位置 | 證據 |
|------|------|----------|------|
| G1 | 已修 | `keystore/src/join.rs`（`attempt_head`、`attempted_at`）；`app-service/src/invite.rs`（`CLAIM_SETTLE_SECS`、`claim_may_land`、`claim_unsettled`、`claim_invite`、`claim_state`） | `tests/invite.rs`：`d21_unsettled_claim_is_honoured_even_after_the_invite_expired`、`d21_expired_claim_is_dropped_once_it_can_no_longer_land`、`d21_claim_sent_before_the_vault_moved_can_be_dropped_at_once`、改寫的 `d21_first_computer_setup_discards_an_unclaimed_join`；突變 R5–R8 皆抓到 |
| G2 | 已修 | `app-service/src/trust_sync.rs`（`Round`、`SYNC_ROUNDS`、`trust_sync_round`，移除只發布不匯入的捷徑）；`lib.rs`（`trust_sync_gate`）；`invite.rs`（`invite` 改用把關） | `d21_cancel_republish_first_imports_what_others_published_meanwhile`（保管庫 post-receive hook 在第一次推送後注入他機撤銷）、`d21_invite_does_not_rotate_when_the_trust_list_cannot_be_confirmed`；突變 R1–R3 皆抓到 |
| G3 | 已修 | `app-service/src/available.rs`（`project_attach` 單次取鎖、`verify_attach` 在暫存副本上驗證、`amagi_refs`／`restore_amagi_refs`）；`journal/src/lib.rs`（`copy_to` 取代 `remove_project`）；`lib.rs`（`engine_run_in`） | `d21_attach_check_never_touches_the_registry_and_keeps_existing_amagi_refs`（新增的隔離參照被移除、原有復原點與隔離參照保留、登記不變、副本已刪、之後接對成功）；`journal` `d21_copy_to_makes_an_independent_snapshot`；突變 R9–R11 皆抓到（R9 補測試後） |
| G4 | 已修 | `invite.rs`（`InviteCancelled.unannounced`／`trust_published`、`invite_cancel` 依本機現況判定）；`trust_sync.rs`（先設記號再寫 journal）；`cli/src/app.rs`；`desktop/src/{api.ts,text.ts}` | `d21_cancel_says_when_the_revocation_has_not_reached_other_computers`（pre-receive hook 只接受第一次推送）；CLI `d21_cancel_text_says_separately_whether_other_computers_were_told`；`text.test.ts` 取消三種訊息；突變 R4 服務層與 CLI 皆抓到 |

- 驗證（2026-12-10，本機，合成資料）：主 workspace fmt、clippy `-D warnings` 通過，`cargo test --workspace --no-fail-fast` 281 項中 280 通過、1 項為既有偶發（重跑通過）；桌面後端 fmt、clippy 通過、11 項通過；前端 17 項、`vue-tsc` 通過；release CLI 與 Tauri 建置成功；實機 `e2e/drive.mjs` 102 項全過；突變第五批 11 項全被抓到。
- 過程中的失敗：舊測試 `d21_first_computer_setup_discards_an_unclaimed_join` 因 G1 行為改變而失敗，已依新行為改寫；突變 R9 第一次未被抓到，屬測試情境不足（預放的隔離參照讓引擎直接報錯、沒有寫入），補情境後抓到；未改產品程式遷就測試。
- 既有偶發（非本輪引入）：平行測試時 git 子行程偶發失敗，本輪 4 次、失敗測試不固定，單獨重跑皆過；本輪未改 `sync-core`／`storage-git`，另列追查。
- 仍未涵蓋：延遲生效的領取以補檔模擬、10 分鐘以改寫時間模擬；兩次發布之間的他機撤銷以 hook 注入模擬；驗證途中被強制中止可能留下新增的隔離參照（不影響工作區、不留登記）；真實 GitHub 與兩台實體電腦的跨機驗收。

## 下一步

- 送 r4 複審（只限本輪差異）：`.amagi/reports/2026-12-10-d21-invite-r4-brief.md`。
- r4 評估後：after-task-review → Commit 預覽 → Push 預覽（皆待老爺確認）→ 實機跨機驗收。
