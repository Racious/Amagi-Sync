# Amagi Sync — 架構（M0 驗證後版本）

> 狀態：M0 技術可行性驗證完成（2026-11-25）。本文件描述「POC 已實測可行」的資料流與模組邊界，
> 以及 M1 預計的 crate 切分。尚未實作的部分一律標註「未實作」。正式產品尚無任何程式碼。

## 1. 兩層 Git，嚴格分離

| 層 | 內容 | 誰操作 | Amagi 寫入範圍 |
|---|---|---|---|
| 專案 repo | 使用者的原始碼與歷史 | 使用者（SourceTree／原生 Git） | 僅 `refs/remotes/amagi/<branch>`、`refs/amagi/tags/<tag>`、`refs/amagi/safety/<branch>`；Pull 時在條件成立下更新 allowlist 內的本機分支與 tag（checkout 中的分支 `merge --ff-only`，其餘帶舊值 `update-ref`；M2，D18） |
| storage repo | `projects/<uuid>/manifest.age`、`projects/<uuid>/objects/<id>.age` | 只有 Amagi | 以 plumbing 建 commit，non-force push |

- 專案 commit SHA 永不因同步而改變；storage commit SHA 與專案 SHA 無關。
- 不讀寫專案 repo 的 `origin`／`upstream`／config／hooks。

## 2. 資料流（POC 已實測）

### Push
1. `ls-remote` + `fetch`（無 `+`）取得 storage 最新 head 到本機 bare 鏡像。
2. 解密 manifest → 驗 Ed25519 簽章（pin 住的裝置公鑰）→ 檢查 `project_id`、`schema_version`、generation 不倒退。
3. 把已發布版本帶進專案 repo 的隔離 ref，以 `merge-base` 與 `rev-list --left-right --count` 判定狀態。
4. 僅 **ahead**（或首次發布）繼續；equal → 無事可做；behind／diverged／unrelated → 拒絕。
5. 建 bundle：首次 `git bundle create <f> refs/heads/<branch>`；之後 `git bundle create <f> <已發布SHA>..refs/heads/<branch>`。
6. 解析 bundle 標頭，確認只含 allowlist ref、prerequisites 全在已發布歷史內。
7. age 加密 bundle → 新 manifest（generation+1、前一版 digest、物件 digest）→ 簽章 → age 加密。
8. 在鏡像內以暫時 index + `hash-object`／`update-index --cacheinfo`／`write-tree`／`commit-tree` 組出**一個** commit（物件 + manifest），並檢查 tree 內所有路徑符合 allowlist。
9. `git push <url> <commit>:refs/heads/main`（non-force）。被拒 → 回到步驟 1 重新計畫（上限 3 次），不合併 manifest。
10. 成功後再 fetch 讀回：確認我方 commit 在遠端歷史內、manifest 可讀，才視為已同步。

### Fetch／Pull
1. 同 Push 步驟 1–2。
2. 依 manifest 物件鏈逐一處理本機缺少的版本：比對密文 SHA-256 → age 解密 → 比對明文 SHA-256 與長度 → `git bundle verify` → `git fetch <bundle> refs/heads/<b>:refs/remotes/amagi/<b>`（無 `+`）。
3. Fetch 到此為止，不碰工作區。
4. Pull 另外要求：目前分支 = 選定分支、`status --porcelain` 為空、關係為 behind → 先寫安全 ref，再 `git merge --ff-only`。其餘狀態只回報。（M2 起改為逐 ref，見下節）

### 多分支 allowlist 與選定 tag（M2 已實作，D18）
- allowlist 為專案層級：分支至少一個、tag 可為空；名稱不得只有大小寫不同。只有 allowlist 內的本機 ref 會被發布（bundle 只列這些 ref，並核對 bundle 標頭）。
- manifest 的 `target_refs` 可含 `refs/heads/*` 與 `refs/tags/*`（至少一個分支）；annotated tag 記 tag 物件 SHA。
- **Fetch**：manifest 的 ref 集合須 ⊆ 本機 allowlist，否則停止並列出多出的 ref、不寫任何 ref。自信任點起逐代檢查：已發布 ref 不得消失、tag 不得改指向（`check_refs_follow`）；同一物件鏈內 tag 亦不得改值。隔離 ref：分支 `refs/remotes/amagi/<b>`（只能 fast-forward）、tag `refs/amagi/tags/<t>`（不可變）；全部檢查通過才寫入。
- **Push**：逐 ref 判定；新 ref 與 ahead 一次發布成同一代，behind／diverged／unrelated／tag 衝突略過並逐項回報，其已發布 tip 不變。tag 只在指向的 commit 位於「本次發布後的已發布分支歷史」內時可發布。
  - 一般增量：`git bundle create <f> ^<已發布 tip>… <ref>…`。
  - 指標型：ref 的 commit 已在已發布歷史內時（新分支或 tag 指向舊 commit），Git 會略過該 ref（實測：lightweight tag、新分支被略過；annotated tag 只帶 tag 物件且不列 prerequisite），因此每個 commit 另打 `^<parents> <ref>…` 的小 bundle；commit 為 root、或新 ref 與已發布歷史無共同祖先時，整次退回完整 checkpoint。
  - 完整 checkpoint（首次、收件者改變、上述退回）帶齊全部已發布 ref，名稱取自本機 ref；任何已發布 ref 在本機不是 equal／ahead（tag 為同值）即不進行，回報被哪些 ref 擋住。
- **Pull**：逐 ref、不切換分支。checkout 中的分支維持 `merge --ff-only`（須乾淨）；其他分支先寫安全 ref，再以帶舊值的 `update-ref` 快轉（本機沒有就建立）；被其他 worktree checkout 的分支（`worktree list --porcelain -z`）拒絕；tag 沒有就建立、同值略過、不同值回報衝突不覆寫。
  - checkout 狀態的時間差（M2 r1 審查 R3）：帶舊值的 `update-ref` 只保護 OID，不保護「是否被 checkout」。因此在 CAS **前一刻**重新讀取本工作區 HEAD 與全部 worktree，已被 checkout 即回 `CheckedOutElsewhere`、不更新 ref；CAS **之後**再查一次，此時才發現被切入（殘餘時間差，Amagi 的鎖管不到原生 Git／SourceTree）即回 `RefPullResult::AdvancedWorktreeStale`：分支已前進、該工作區未同步，彙總為 `PartiallyRefused`、操作紀錄為 failed、批次為 `partial`，CLI 提示確認無未提交變更後執行 `git reset --hard` 或重新 checkout。
- **新機還原**：manifest 的 ref 集合併入該機 allowlist，checkout 的分支由呼叫端指定且須在集合內。

### 離線狀態與批次（M2 步驟 3 已實作，D19）
- **最後確認狀態快取**（journal schema v3：`published_cache`＋`published_cache_refs`）：每專案一筆 generation、storage head、確認時間與 ref → SHA。只在 Fetch 完整驗證通過、記錄信任點之後寫入；Push 成功後的讀回確認也走同一路徑，所以發布成功即前進。Fetch 任何一步失敗都不寫。
- **快取只供顯示**：Push／Pull／Fetch／recover／restore 的判斷不讀快取，離線時照舊以連線錯誤失敗。
- **連不上保管庫的判定**：`storage-git` 把 `ls-remote`／`fetch` 指令本身的失敗歸為 `StorageError::Unreachable`（`is_unreachable()`），訊息與原 Git 錯誤相同；回滾、改寫、tree 不合規、push 結果未知等維持原分類。不比對錯誤字串。
- **`Engine::status_cached()`**：完全不碰 storage（含本機鏡像）；本機狀態即時計算，已發布值取自快取；無快取回 `None`；快取 SHA 不在本機物件庫時該 ref 關係為 `None`。
- **`Service::status_view()`**：先連網；成功為 `Fresh`；**只有** `SyncError::Storage(e)` 且 `e.is_unreachable()`、且有快取時為 `Stale`（附最後確認時間與原因）；其餘錯誤照常回錯。CLI `status` 離線且有快取時印出快取狀態並標「未確認（最後確認於 …）」，JSON 加 `stale`、`confirmed_at`、`error`，exit code 與離線錯誤相同（3）；連網結果的輸出不變。
- **批次**（`Service::batch_plan`／`batch_run`，CLI `batch <push|pull|fetch> [--plan] [--allow-dirty] [--repo …]`）：整批只取一次互斥鎖（被持有即整批 `Busy`、不動任何專案）；逐專案依序執行實際的 `push_report`／`pull_report`／`fetch`，單一專案失敗或被拒不中止其餘；每個專案開始與結束各發一次進度事件。計畫以連網 status 預告「將執行／略過＋原因」，只是預告，執行時各動作自行重新檢查。結果分類 `succeeded`／`partial`／`unchanged`／`refused`／`failed`／`skipped`，`all_ok` 僅在沒有 partial、refused、failed 時為真；CLI exit code：有 failed 為 3，否則有 refused／partial 為 1，否則 0。

### 裝置生命週期（M2 步驟 4 已實作，D20；待交叉審查）
- **待輪替**：`StatusReport.rotation`——最新 manifest 最後一個物件的收件者與本機可信清單（裝置＋復原金鑰）不同時為 `Some { extra, missing }`（與 Push 的 `recipients_changed` 同一依據）；尚未發布與離線快取為 `None`。CLI `status` JSON 多一個 `rotation` 欄位（不需輪替為 null），待輪替時文字多一行；`device add`／`device revoke` 的文字多一行提示輪替。
- **輪替**：`Service::rotation_overview()`（逐專案預告：待輪替／不需／尚未發布／錯誤，並列出會一併發布的本機領先 ref 與會擋住 checkpoint 的 ref）、`Service::rotate()`（整批一次鎖；先取連網狀態，只對待輪替者執行 `push_report`；不需者為 `unchanged`，結果沿用批次型別、`kind` 為 `push`）。CLI `device rotate [--plan] [--allow-dirty] [--repo …]`，exit code 同批次。
- **信任清單檔**（`crypto::TrustBundlePayload`）：格式版本、簽署裝置公開資訊、建立時間、完整可信清單（devices／recovery／revoked 公鑰）、保管庫 URL、各專案錨點 `{project_id, branches, tags, generation, manifest_digest, storage_head}`（取自簽署裝置的信任點）。簽章沿用 manifest 做法：網域前綴 `amagi-sync/trust-bundle/v1
` ＋ `payload_json` 原始位元組，Ed25519；信封帶簽署者公鑰，先驗簽再解析，拒絕未知欄位。**不含任何祕密**。
  - 匯入（`Service::trust_import`）先完成全部檢查才寫入：驗簽與格式 → 簽署者在本機已撤銷即拒絕 → 簽署者不在本機可信裝置時必須提供指紋且相符（已在其中可不提供，提供則須相符）→ 同一 device_id 的公鑰不得與本機記錄不同 → 清單把本機列為撤銷、或本機不在 devices 即拒絕 → 保管庫 URL 本機未設定時寫入（經 URL 規則）、不同即拒絕 → 錨點只許前進（journal 檢查）、與本機同代信任點 digest 不同即拒絕。寫入順序：錨點（單一交易）→ 保管庫設定 → 可信清單。三者分屬 SQLite、設定檔與 DPAPI 檔，不是跨儲存的原子交易；改以「同一份清單可重試」補足（M2 r1 審查 R2）：錨點同代同 digest 不重寫、保管庫設定冪等（config 尚未設定時沿用先前中斷留下的同 URL storage 列；已設定者不論 URL 皆照舊拒絕）、可信清單為合併。
  - 可信清單採**新增合併＋撤銷聯集**（M2 r1 審查 R4，取代原「整份取代」）：revoked ＝ 本機已撤銷 ∪ 清單所列撤銷；devices／recovery ＝（本機既有 ∪ 清單所列）扣除 revoked。清單缺席不等於移除，較舊但簽章有效的清單不會移除後來加入的成員；要移除須明確撤銷。清單把本機仍信任的裝置列為撤銷時，該裝置移入 revoked。匯入結果另回報 `added`（新加入）與 `newly_revoked`（因清單改為撤銷）。
- **新裝置信任錨點**（journal schema v4：`trust_anchors`、`trust_anchor_refs`，不以 `projects` 為外鍵）：`verify_chain` 在本機沒有信任點時，若有錨點——錨點的 storage head 須在目前保管庫歷史內；目前 generation 小於錨點即拒絕；等於須 digest 相同；大於則自錨點逐代驗證（錨點處 digest 不符、鏈不連續、或錨點之後的版本未加密給本機皆拒絕，錯誤為 `SyncError::AnchorRejected`）。沒有錨點維持 TOFU。有錨點而遠端 storage 分支或此專案的 manifest 不存在時，Fetch 在任何 prepare／publish 之前以 `AnchorRejected` 拒絕（錨點視為「曾發布」的證據，M2 r1 審查 R1），不得當成首次發布。首次信任來源記在 `first_trust`，`Service::trust_origin()` 可查。還原時有錨點者以錨點的 allowlist 登記（仍與 manifest 取聯集）。
  - 錨點必須在新裝置被輪替**之後**匯出：新裝置無法解密早於其加入的 manifest，無法自較舊的錨點逐代驗證，此時明確拒絕並提示重新匯出。
- **已撤銷簽署者的版本**：`Engine::inspect_revoked()` 自信任點起列出到目前 head 的鏈（逐代檢查鏈接與 ref 規則、不套用 D16 限制），不寫專案 ref、信任點、storage head 記錄、快取、操作紀錄（僅保管庫本機鏡像的追蹤 ref 會隨取得遠端而前進）。`Engine::accept_revoked(digest)` 只接受完整 digest、且須在信任點之後的鏈上、範圍內至少一代由已撤銷裝置簽署；逐一記錄信任點之後到該 digest 為止的每一代 digest（`revoked_acceptances`），並寫一筆 `accept_revoked` 操作紀錄（`operations` 表於 v4 重建以放寬 CHECK）。`open_manifest_raw` 對已撤銷簽署者只承認信任點或已記錄的 digest，其後的版本仍為 `RevokedSigner`。CLI `revoked inspect <repo>`、`revoked accept <repo> --digest <digest>`。
- **尚未加密給本機**：`crypto::decrypt_bytes_checked` 以 age 的 `NoMatchingKeys` 錯誤型別回 `CryptoError::NotARecipient`（manifest 解密使用；物件解密維持原行為）；`Service` 轉為 `ServiceError::NotRecipient`（「此專案尚未加密給本機；請在已配對的裝置上執行輪替」），CLI JSON 另加 `not_recipient: true`，exit 3。
- **D12 第二點現況**：manifest 只列最近一份 checkpoint 及其後的增量——已實作（`sync-core` 計畫發布時 checkpoint 以空清單起算、增量沿用前一代物件清單；`crypto` 的 `validate` 要求第一個物件為 Full、Full 只能在第一個）。
- **保管庫 Private 驗證（S09；M2 步驟 5 縮減版）**：`app-service` 的 `visibility` 模組判讀保管庫 URL（本機路徑／GitHub／其他），`Service::storage_visibility()` 回 `Local`／`Private`／`Public`／`Unconfirmed(原因)`。GitHub 以可注入的 `VisibilityProbe`（預設 `GitHubApiProbe`：`ureq`＋rustls，未登入 GET `https://api.github.com/repos/<owner>/<repo>`，逾時 10 秒、只帶 User-Agent `amagi-sync`、不跟隨轉址、不用 proxy 環境變數）查詢；404 時以 `GitStorage::check_remote_access()`（同一鏡像、同一 URL、沿用使用者 Git 認證的 `ls-remote`，經既有 Git 執行層與遮罩）確認。`push`／`push_report`／`batch_run(push)`／`rotate` 在取鎖後、呼叫引擎前檢查一次，非 `Local`／`Private` 即回 `ServiceError::StorageNotPrivate`；Fetch／Pull／status 不檢查。不快取、不需 GitHub token。CLI `storage check`；被擋 exit 1。

### 邀請碼、信任名單自動同步、專案探索（D21；2026-12-09 已實作，交叉審查 r1–r5 已修正）
- **保管庫路徑**（`storage-git` allowlist 新增兩類）：`trust/<裝置 UUID>.age`（各裝置的信任清單檔）、`invites/<32 hex>.age`（邀請包）。`GitStorage::list(head)` 列出 head 下合法路徑與 blob ID；`prepare_changes(base, files, remove)` 可在同一個 commit 內新增與刪除（刪除以 `update-index --index-info` 的 mode 0 表達，適用 bare 鏡像），tree 與 base 相同時回 `NoChange`。
- **邀請碼**（`crypto::invite`）：`InviteCode`（15 位元組隨機祕密＋檢查字元；不實作 Debug／Display）、`invite_id()`（網域前綴 SHA-256 取 32 hex，作為保管庫檔名）、`seal_invite`／`open_invite`（age scrypt，工作因子 2^15、解密上限 2^18；內容為版本、新裝置祕密金鑰、信任清單檔原始位元組、建立與到期時間；上限 2 MiB）。錯碼、竄改、非 scrypt 格式、過大一律為 `BadInvite`；到期為 `InviteExpired`。包內信任清單的簽章由服務層驗證。
- **邀請端的暫存**（`keystore::invites`，`invites.dpapi`）：`invite_begin` 產生新裝置金鑰與邀請碼並把裝置加入可信清單（已有未發布的紀錄則沿用；其裝置已被撤銷則丟棄改建）；`invite_confirm` 在發布成功後清除祕密與邀請碼，只留公開資訊與到期時間；`invite_remove`；`invite_request_cancel`（r2）在紀錄上登記「已要求取消」（`cancel_requested`），同步時據此刪除邀請包。加入端的暫存（`keystore::join`）另記 `attempted`（已送出過領取），以及 r3 起的 `attempt_head`、`attempted_at`（最近一次送出時的保管庫版本與時間）。
- **服務層**（`app-service::invite`）：
  - `invite`：取鎖 → 發布前把關 `trust_sync_gate`（r3 起與 Push 相同：同步出錯、未確認 Private、連不上、保管庫持續更新皆中止）→ `invite_begin` → 輪替全部專案（逐專案結果回報，不因個別失敗中止）→ 匯出含輪替後錨點的信任清單 → `seal_invite` → 邀請包與本機信任清單檔**同一個 commit** 發布（遠端同時前進時重試 3 次）→ `invite_confirm` → 回傳邀請碼。
  - `join`（r1 審查後重寫，分三段；每段可重複執行）：
    1. **檢查**（`stage_join`，不寫入設定）：解析邀請碼與位址 → 取得邀請包、解密、驗簽 → 確認清單列有新裝置、包內簽署的保管庫位址與輸入相同 → 以純函式 `KeyStore::plan_trust_merge` 算出加入後的可信清單 → 檢查錨點 → 以新裝置金鑰簽署自己的信任清單檔並加密（領取時要發布的位元組，之後固定不變）。全部通過才把結果存成加入紀錄（`keystore::join`，`join.dpapi`）；失敗則清掉這次建立的鏡像，不留痕跡。
    2. **領取**（`claim_invite`）：取得 head → 保管庫已有 `trust/<新裝置>.age`：位元組與本機那份相同＝先前已領取成功，不同＝被另一台電腦領走（這次加入作廢並清除暫存）→ 邀請包已不在或已過期＝作廢 → 確認保管庫為 Private → 以 head 為條件，在同一個 commit 內刪除邀請包並發布自己的信任清單檔；被拒則重新判斷（至多 3 次）。每次送出前先在加入紀錄記下 `attempted`（r2）與送出時的保管庫版本、時間（r3），是否逾期以每次嘗試當下的時間判斷。r3 起所有放棄路徑（清單檔不在、邀請包不見、逾期）先以 `claim_may_land` 判定：保管庫仍是送出時的版本、且送出未滿 `CLAIM_SETTLE_SECS`（600 秒）＝那次發布可能還會生效，回報「尚未確定」並保留紀錄。離線、未確認 Private、結果不明都回報「尚未完成加入」，加入紀錄保留、資料目錄維持未初始化。
    3. **啟用**（`activate_join`）：`adopt_device`（寫入金鑰與可信清單；已寫過相同金鑰則沿用）→ 保管庫登記（同一位址已有登記則沿用）→ 錨點 → **最後**才寫設定檔 → 清除加入紀錄（清除失敗不影響加入；殘留者由之後的信任同步清掉）→ 信任同步。設定檔寫成之前，所有一般入口都視為未初始化。
    - 已初始化的資料目錄拒絕套用邀請；已領取未完成的加入不可改走「第一台電腦」或換另一組邀請（那把金鑰已被其他裝置信任）。曾送出領取、結果未確認者（r2，`drop_unfinished_join`）先以 `claim_state` 向保管庫核對：保管庫裡這台裝置的信任清單檔與本機準備發布的位元組相同＝已領取（改記為已領取並拒絕丟棄）；確認沒有＝作廢（r3：清單檔不在但 `claim_may_land` 成立者視為無法確認）；無法確認＝保留並回錯。從未送出領取者直接作廢。
  - `invite_cancel`（r2 改寫，r3、r4 調整；結果另帶 `revoked`＝回傳當下本機是否已撤銷該裝置，`unannounced` 表示「還無法確認其他電腦已得知」）：先以 `invite_request_cancel` 登記取消，再執行信任同步。同步會把邀請包的刪除放進同一次發布；**發布成功（邀請包確定刪除）之後**才撤銷替它產生的裝置、結案，並重走一輪完整同步發布本機的信任清單檔。每次同步後依本機現況判定（同步出錯也一樣）：已被使用 → 拒絕取消並提示改用撤銷；紀錄仍在（連不上、未確認 Private、遠端持續更新）→ `pending`（原因），裝置此時**尚未撤銷**，之後的任何一次發布類同步自動完成；紀錄已結案且已撤銷 → 完成，撤銷尚未發布出去時另帶 `unannounced`（原因）。結果另帶 `trust_published`。r5 起：紀錄已結案時以 journal 最後一筆邀請結案事件（`InviteUsed`／`InviteCancelled`／`InviteExpired`）判定是否被領取；已被領取且本機已撤銷時不再提示撤銷；`pending` 只代表本機紀錄還在，介面不斷言邀請包仍在保管庫。測試用掛鉤 `Service::with_tidy_fault` 在每輪整理邀請後呼叫，可讓該次同步出錯。
  - `invite` 的發布（`publish_invite`）每次嘗試前重新確認保管庫為 Private；信任同步回報未確認 Private 時不建立邀請。
- **信任名單同步**（`app-service::trust_sync`）：`trust_sync_locked(force, may_publish)`，每輪由 `trust_sync_round` 執行「取得 head → 匯入 → 整理邀請 → 發布」；r3 起收尾撤銷了裝置時重走一輪（至多 `SYNC_ROUNDS`＝3 輪，仍未收斂即延後並標 `remote_moved`），發布成功時先設 `trust_published` 記號再寫 journal。讀取類接線為 `(false,false)`（狀態、計畫、輪替預告；30 秒節流）或 `(true,false)`（Pull、取回、可取回清單）；發布類為 `(true,true)`（Push、輪替、撤銷、邀請、手動同步），且在 Private 檢查之後。同步失敗不影響操作本身（`trust_sync_quiet` 記下最後一次錯誤）。已處理的檔案以 blob ID 記在 journal（`trust_files`），「簽署者尚未受信任」不記錄，待日後受信任時再處理。順帶整理邀請（`tidy_invites`）：已使用（移除紀錄＋通知）；逾期或已要求取消者，邀請包還在保管庫時只把刪除排入這次發布，發布成功後（`finish`）才撤銷裝置、結案並通知；邀請包已不在者直接撤銷結案。讀取類同步不發布，因此只會處理「已使用」與「邀請包已不在」。
  - **撤銷先於新增**（`apply_revocations_first`）：處理一批待匯入的檔案前，先在記憶體求固定點——「可信簽署者」＝本機仍可信的裝置＋它們的清單所列的裝置（扣掉已撤銷者），「撤銷」＝本機已撤銷者＋可信簽署者所列的撤銷；有新撤銷就重算——再以 `KeyStore::add_revocations` 一次套用。之後逐檔匯入時，已撤銷的簽署者一律略過。一份清單要被採計（`acceptable`，r2）須與正式合併的身分判定一致：簽署者的裝置 ID **與金鑰**都與可信裝置相符，且清單所列每一筆都不與已知金鑰（本機可信清單、復原金鑰、已撤銷、本機自己，以及已採計清單所列者）矛盾。同一批裡曾被採計的撤銷不因簽署者稍後被撤銷而收回。
  - **邀請是否已被使用**（`invite_claimed`，r2 改寫）：`trust/<替邀請產生的裝置>.age` 存在、本機解得開、且簽署者就是該裝置（裝置 ID 與金鑰皆符）。直接驗證保管庫裡的檔案，不看 journal 是否記錄為已採用。成立即移除邀請紀錄並通知（即使已過期或已要求取消也不撤銷）。
  - **發布類操作前**改用 `trust_sync_before_publish`（r2 收緊；r3 抽出共用的 `trust_sync_gate(stop, short)`，`invite` 亦用之）：必須取得有效的同步結果才放行。同步出錯 → 中止；`not_private` 有值 → `StorageNotPrivate`；連不上保管庫（含發布信任清單檔途中斷線）→ 中止並回報連不上；保管庫同時有其他更新（`remote_moved`）→ 重新同步，至多 3 次後中止。`push`／`push_report`／`batch_run`／`rotate` 取鎖後先歸零「另外發布了信任清單檔」的記號，同步途中發布成功即設起；介面以 `take_trust_published()` 讀取，批次與輪替的結果另帶 `BatchResult.trust_published`。
  - 只有本機一台裝置時不連網的捷徑，改為「且從未發布過信任清單檔」（journal `meta` 的 `trust_published`）。
  - `devices_introduced_by(device_id)`：由通知紀錄找出經該裝置的清單才被本機採用、目前仍可信的裝置；撤銷不連帶，僅供介面提醒。紀錄只記「第一次是從哪一台得知」，不保證完整（經其他裝置轉述、或加入時一併帶入者不在其中）。
- **journal schema v5**：`trust_files`（已處理的信任清單檔）、`trust_events`（信任變動通知：種類、受影響裝置、來源裝置、是否已讀）、`meta`（鍵值：最後同步時間與錯誤、是否曾發布信任清單檔）。`Journal::copy_to`（r3，取代 r2 的 `remove_project`）以 `VACUUM INTO` 產生一致的副本，供接上既有資料夾時在副本上試登記驗證。
- **專案名稱與探索**：`ManifestPayload.project_name`（選填；非空、≤200 字元、無控制字元；舊版資料沒有此欄位仍可讀）。`Service::available_projects()` 列出本機解得開、最新一代由可信裝置簽署且 `project_id` 與路徑相符的專案，另回報「尚未加密給本機」與「未通過驗證」的數量；不登記、不發布。
- **CLI**：`device invite`／`invites`／`invite-cancel`／`join --url`（邀請碼從標準輸入讀取，不接受命令列參數）／`sync`／`notices [--ack]`、`project available`；`restore` 成功訊息改為「已取回專案：<分支> 位於 <路徑>」。文字模式下有未讀通知時，指令輸出最後加一行提示。 r1 審查後：`restore --name <專案名稱>` 與 `project add --name <專案名稱>`（接上既有 clone）以名稱對應保管庫內唯一同名的專案；`device revoke` 列出該裝置曾引入、仍可信的裝置；`push` 另行交代是否發布了信任清單檔（JSON `trust_published`）。r2 審查後：`push`／`batch`／`device rotate` 不論成功、被拒或出錯都交代；`project add --name` 併用 `--tag` 或多個 `--branch` 報錯；`device invite-cancel` 區分「已取消並撤銷」與「已登記、尚未完成」，r3 起另分「已在本機撤銷、尚未通知其他電腦」；`device invites` 標示取消中；`device revoke` 註明「曾引入的裝置」紀錄可能不完整。
- **視窗**：未初始化畫面的兩個入口（輸入邀請碼／第一台電腦）、畫面內設定保管庫位址、「邀請新電腦」面板、可取回專案區塊、信任變動通知、專案列的「重新加密」。可取回專案區塊另有「接上既有資料夾」（這台已有 clone 時，`Service::project_attach` 沿用保管庫裡的專案 ID，並以最新一代所列的全部分支與 tag 登記，不動工作區；本機尚未有的分支顯示待下載，Pull 時建立。r3 起先驗證、通過才登記：全程一次取鎖；在正式 journal 的暫存副本 `tmp/attach-<uuid>.db` 上試登記，以 `engine_run_in` 取得保管庫的版本到隔離 ref，主要分支須存在於本機且沒有任何分支與已發布歷史無共同祖先；副本用完即刪。r4 起驗證回傳引擎實際寫入的隔離 ref（`sync-core` 的 `RefWrite`／`Engine::isolated_ref_writes`），驗證不過或正式登記寫不進去時以 `undo_ref_writes` 逐筆帶舊值還原，他人同時寫的 ref 不碰；通過後在正式 journal 上再查一次狀態（失敗不撤銷登記，原因放在 `ProjectAdded.status_note`，CLI 與視窗顯示；r5 起桌面指令回傳 `Attached { project, status_note }`）。r5 起匯入物件用的一次性 `refs/amagi/incoming/*` 帶預期值清除，刪不掉者也記入 `RefWrite`（原本不存在），由同一套還原再試並列名；首次信任來源與信任點以 journal `record_trust_first` 同一交易寫入。測試用掛鉤 `Service::with_attach_probe` 在驗證完成、還原或登記之前呼叫一次）。Push 與重新加密的結果在等待確認未提交變更的期間與確認之後，都保留「另外發布了信任清單」的說明（`text.ts` 的 `pushView`／`rotateOutcome`）；邀請清單標示「取消中」。對應指令 12 個（見 `desktop/src-tauri/src/core.rs`）。
- **祕密的落點**：邀請碼只出現在建立當下的回傳值（CLI 輸出、視窗面板的記憶體）；`InviteCreatedDto` 是 `dto` 模組唯一含祕密的型別，不實作 Debug／Clone。保管庫內的邀請包是密文，不含邀請碼、裝置 ID 或金鑰字樣（有測試）。 新電腦尚未啟用時，邀請包解出的新裝置金鑰只存在加入紀錄（`join.dpapi`，DPAPI 保護），啟用後或加入作廢時刪除。

### 自動更新與發布（D22；2026-12-11 實作，2026-12-14 交叉審查 r1–r2）

- **更新器**：`desktop/src-tauri/src/update.rs`，使用 `tauri-plugin-updater`（只在 Rust 端）。指令 `app_version`、`update_check`（回 `UpdateInfo` 或 null）、`update_install`（重新查詢，時限 30 秒、不持鎖 → 核對與最近一次提示的版號相同，不同則不安裝並回傳 `InstallOutcome` → 取共用互斥鎖，未初始化也取 → 下載，時限 10 分鐘，並驗證簽章 → 安裝）。取鎖與版本核對的邏輯在 `core.rs`（`lock_for_update`、`install_decision`），有測試。下載進度以事件 `update-progress` 送到視窗。
- **設定**：`tauri.conf.json` 的 `plugins.updater`（公鑰、更新來源、Windows `passive`）與 `bundle.createUpdaterArtifacts`。capabilities 不變（只有 `core:default`）。
- **視窗**：`UpdatePanel.vue` 啟動時背景檢查一次，有新版才顯示；狀態列（初始化完成後才有）顯示目前版本與「檢查更新」。狀態轉移與文字在 `text.ts`（`afterUpdateCheck` 等），有單元測試。
- **發布**：`.github/workflows/release.yml` 於 `v*` 標籤觸發；`scripts/check-versions.mjs` 核對所有版號來源與標籤一致；`scripts/extract-changelog.mjs` 取出該版 `CHANGELOG.md` 一節作為 Release 說明。產物為 NSIS 安裝程式、其簽章與 `latest.json`。

## 3. 並行與原子性

- 原子發布單位 = 一個 storage commit（密文物件與 manifest 同進同退）。
- 競態防護完全依賴 Git 的 ref compare-and-swap：non-force push 在遠端已前進時被拒。
- 失敗的發布只在本機鏡像留下無人引用的物件，不需要 reset／clean。
- 未實作：同一台裝置上 UI 與 CLI 的互斥鎖、operation journal、回應遺失後以 `operation_id` 查詢。

## 4. 信任模型

- 機密性：age X25519，recipients = 已核准裝置（未來加上離線復原金鑰）。
- 完整性與來源：manifest 由發布裝置的 Ed25519 金鑰簽章；接收端只信任 pin 住的公鑰。物件完整性由 manifest 內的 digest 傳遞。
- age 本身不驗證發件者，所以**不能只靠 age**——任何知道公鑰的人都能產生合法密文（POC 的偽造案例即為此情境）。
- （M0 時的未實作清單）裝置配對與指紋核對、DPAPI 金鑰保存、manifest 鏈逐代驗證已於 M1 實作；撤銷的傳播（信任清單檔，須人工匯出／匯入，非自動）與新裝置的可信 checkpoint（信任錨點）已於 M2 步驟 4 實作（D20）。
- D21 起，可信清單與撤銷經保管庫內各裝置簽署的信任清單檔自動傳播；信任因此是**遞移**的（可信裝置加入的裝置會被其他裝置自動信任），以通知留下來源供查核。以邀請碼加入的新裝置，其信任起點是邀請碼本身（持碼者才能產生或解開邀請包），不經指紋核對。

## 5. 模組切分（M1 規劃，尚未建立）

| crate | 職責 | POC 對應 |
|---|---|---|
| `git-adapter` | 固定路徑的 Git 執行、argv、環境隔離、輸出解析 | `poc/src/gitx.rs` |
| `crypto` | age 加解密、manifest 簽章與驗證、digest | `poc/src/crypto.rs` |
| `storage-git` | `StorageProvider` 的 Git 實作：fetch head、讀 blob、原子發布 | `poc/src/sync.rs` 的 storage 段 |
| `sync-core` | 狀態判定、push／fetch／pull 計畫與執行；不依賴 UI | `poc/src/sync.rs` 其餘 |
| `policy` | 專案授權、branch allowlist、未支援狀態檢查 | 未實作 |
| `journal` | SQLite：路徑對應、快取、操作紀錄、鎖 | 未實作 |
| `cli` | `amagi-sync status/push/pull/fetch/history`，JSON 輸出 | 未實作 |
| `app-ui` | Tauri 2 + Vue 3（M2） | 最小版已實作於 `desktop/`（前端）與 `desktop/src-tauri/`（後端，不納入主 workspace）：單一視窗的專案清單、狀態、Push／Pull、以路徑加入專案；只透過 `app-service` 的 `Service` 與既有 DTO。D21 起另有第一次設定、邀請新電腦、可取回專案、通知與重新加密。其餘畫面未實作，原型見 `docs/prototypes/` |

`StorageProvider` 需提供的語意（由 POC 歸納）：讀取目前 head 識別、讀取 head 下指定路徑的位元組、
「以某 head 為前提」原子發布一組檔案並在前提不成立時明確拒絕。

## 6. 假設

1. 單一使用者、多裝置；同一專案的同一分支通常只有一台裝置在前進。
2. 專案為完整（非 shallow／partial）的 SHA-1 repo，無 LFS、無 submodule。
3. storage 遠端對 non-force push 的拒絕語意與本機 bare repo 相同（GitHub 上**尚未實測**）。
4. 所有已核准裝置的公鑰透過可信管道交換（POC 以記憶體內直接交換代替）。
5. bundle 大小遠低於 GitHub 單檔上限（POC 的 bundle 僅數百 B 到數 KB，未驗證大檔行為）。

## 7. 未解風險

見 `TASKS.md`「已知限制與未解風險」與 `DECISIONS.md`「待老爺決策」。
