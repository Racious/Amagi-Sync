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
| `app-ui` | Tauri 2 + Vue 3（M2） | 最小版已實作於 `desktop/`（前端）與 `desktop/src-tauri/`（後端，不納入主 workspace）：單一視窗的專案清單、狀態、Push／Pull、以路徑加入專案；只透過 `app-service` 的 `Service` 與既有 DTO。其餘畫面未實作，原型見 `docs/prototypes/` |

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
