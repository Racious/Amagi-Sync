---
title: Amagi Sync M2 A 段引擎補強 r1 獨立審查
type: review
date: 2026-12-01
reviewer: Codex 桌面互動審查（天城）
---

# 結論

**有必要先處理的問題：1 項高、3 項中，均有隔離合成反例。建議先修正／裁決，再結束 A 段審查。**

- R1：已匯入錨點的新裝置，遇到遠端 manifest 消失，仍能先發布另一條第 1 代 manifest 鏈，直到發布後讀回才拒絕。
- R2：信任匯入在設定檔寫入失敗後，留下已提交的 storage 紀錄；排除 I/O 障礙後，正常重試仍被 UNIQUE 約束阻擋。
- R3：非 checkout 分支在 Pull 檢查後被切入時，OID CAS 仍可成功，造成 HEAD 已前進、index／工作區仍舊，卻回報成功。
- R4：舊的有效信任清單可靜默移除後來加入的裝置／復原金鑰；錨點的單調檢查不能完整防止信任集合倒退。

另有既有測試的間歇失敗，這次取得一筆 Git 子行程 `exit -1`、stderr 空白的證據；**尚不能歸因為測試互相干擾，也不能宣稱已排除產品問題**。R3 是另外獨立重現的產品競態，不據此推定原先兩個間歇案例的根因。

# 實際版本與範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`；分支 `main`。
- Base／HEAD commit：`365e83bec6311eb24ef111cb4cff32cdfd16623d`；比較對象為未提交工作目錄，沒有 staged 變更。
- Brief：[2026-12-01-m2-engine-r1-brief.md](2026-12-01-m2-engine-r1-brief.md)。報告路徑採 brief 中的 `.amagi/reports/2026-12-01-m2-engine-r1-review.md`。
- 實查與交辦單 15:18 的清單相符：全部 tracked diff 23 檔、+5593／−732（包含作為證據讀取的 workflow-state）；受審範圍排除該 `.amagi` 檔後為 22 個 tracked 檔，另含 11 個未追蹤檔（app-service 7 檔、trust.rs、cache.rs、lifecycle.rs、multi.rs）。未將未追蹤檔漏當作無 diff。
- `poc/`、`docs/`、`.amagi/` 非受審成果；brief 與 workflow-state 僅作目的及完成宣稱的證據。D17–D19 按已核可決策評估；D20 仍待使用者確認；容量估算與 storage 完整性檢查已獲准延後，不算漏做。
- 受審 repo 內本輪只新增本報告；未修改受審程式、設定、既有文件、index 或 resolution，未 commit／push，未對真實遠端寫入，未修改使用者或受審 repo 的 Git config。交付前以副本中的 `source-hashes.json` 核對原有變更檔與未追蹤程式檔，SHA-256 差異為 0；staged 仍為空。

# 必要修正

## R1［高／P1］「從未發布」分支沒有納入匯入錨點，拒絕發生在遠端已被寫入之後

- **位置**：`crates/sync-core/src/lib.rs:667–682`（`ensure_never_trusted`）、`:876–885`（Fetch 的兩個 early return）；後續 `push_attempts`／`plan` 把空結果當作 generation 1。
- **觸發**：B 已匯入 A 的專案錨點，但尚未建立本機 `trust_state`／amagi refs；B 登記同 UUID 的既有本機 repo。遠端的該專案 manifest 被刪掉，或 storage 分支消失。
- **錯誤路徑**：`ensure_never_trusted` 只看 `journal.trust` 與本機隔離 ref，不看 `journal.anchor`；Fetch 回傳 `generation: None`，沒有到達 `verify_chain`。Push 因此可以 prepare／publish 新的第 1 代；讀回才遇到錨點不符，回 `PublishUnknown`。
- **實跑證據**：`review_anchor_missing_manifest_must_block_before_publish` 在合成本機 bare storage 刪除 manifest 後，Fetch 回 `Ok(Fetched { generation: None, ... })`，Push 回「推送已被遠端接受，但讀回確認失敗：第 1 代的 manifest digest 與錨點不同」，且遠端 head **確實改變**。`review_anchor_missing_storage_must_not_look_unpublished` 另確認整條 storage 分支不存在時同樣回未發布。
- **影響**：違反 D20／S04「已取得可信錨點須拒絕回滾」及安全首次發布規則。不是刪除既有 Git 物件，但新的 manifest 接續鏈已破壞，其他持有舊信任點的裝置會拒絕同步；回傳錯誤不能撤回已發生的發布。
- **方向**：把匯入錨點視為「已知曾發布」證據；遠端分支／manifest 缺失時，必須在任何 prepare／publish 前拒絕。兩個 early return 都需涵蓋，補上遠端 head、信任點、快取、專案 refs 不變的負向斷言。
- **反證結果**：`verify_from_anchor` 本身確實會拒絕，但它位於 early return 之後；本輪已證實這道防線太晚。這是 M2 引入錨點後的新缺口。

## R2［中／P2］匯入中途失敗會留下正常指令無法重試的半套設定

- **位置**：`crates/app-service/src/lib.rs:1265–1270`（匯入寫入順序）、`:614–624`（先寫 storage 列、再寫 config）；`crates/journal/src/lib.rs:491–505`（`storages.url` 唯一限制下的 INSERT）。
- **觸發**：新裝置尚未設定保管庫；有效清單含 URL 與錨點。錨點／storage 列已寫入後，`save_config` 因 I/O 失敗而中止。
- **實跑證據**：`review_import_write_failure_is_retryable` 以合成資料目錄中的 `config.json.tmp` 同名目錄注入寫入失敗。第一次回 `os error 5`，錨點已存在、`storage_info` 仍回「尚未設定保管庫」；移除障礙後再次匯入，仍回 `UNIQUE constraint failed: storages.url`。可信清單尚未進入最後的套用步驟。
- **影響**：不是單純「沒有跨 SQLite／檔案的原子交易」的抽象疑慮；新機配對可卡在 UI／CLI 無正常修復路徑的狀態。相同 URL 的 `storage add` 也會遇到該唯一限制。需要手動修資料或重建資料目錄才能脫離，且不可無意刪掉裝置金鑰。
- **方向**：匯入須具可恢復／冪等的交易邊界；至少讓已寫入的 storage 設定可由相同匯入安全續作，並在重啟後辨認未完成匯入。覆蓋每個寫入邊界的故障及重試，不只驗證格式錯誤時未寫入。單純交換三步順序會把半套狀態移到別處。
- **新舊區分**：先 SQLite、後 config 的 `storage_add` 模式在 base 已存在；M2 的新 `trust_import` 將它納入錨點／信任清單多步操作，這次反例針對新流程，屬本次目的直接相關的既有風險擴張。

## R3［中／P2］非 checkout 分支更新只保護 OID，未保護 checkout 狀態

- **位置**：`crates/sync-core/src/lib.rs:1750–1765`（一次取得 HEAD／worktree 分支集合）、`:1841–1852`（`pull_other_branch` 使用先前判斷後直接 CAS）。
- **觸發**：B 在 main、dev 落後；Pull 判斷 dev 未被 checkout 後，另一個 Git／SourceTree 操作把本工作區或另一個 worktree 切到 dev，dev 的 OID 尚未改變。Service 的鎖只限制 Amagi，不限制原生 Git／SourceTree。
- **實跑證據**：`review_checkout_during_pull_must_not_desync_index` 使用現成 `set_before_ref_update` hook 在 CAS 前執行正常 `git checkout dev`，沒有改動 OID。Pull 回 `Ok(RefsUpdated(["refs/heads/dev"]))`，`git status --porcelain` 卻從乾淨變成 `M  dev.txt`：HEAD 已到 dev 2，index／工作區仍為 dev 1。
- **影響**：無使用者編輯也產生 staged 反向差異；使用者依成功訊息繼續提交，可能把剛同步的內容反向提交掉。此反例未觀測到原始物件被刪除或工作檔被直接覆寫，嚴重度據此列中。
- **方向**：更新本機 ref 的臨界區必須同時保護／重新驗證 checkout 狀態，不能把舊 OID 相等當作「仍未被 checkout」。需納入同一工作區切分支、其他 worktree 切入與 Git 狀態鎖的設計；只在早期多查一次仍有時間差。若目前無法可靠做到，保守方案是該類情境只更新隔離 ref、拒絕本機分支快轉，對 D18 的行為取捨交老爺裁決。
- **反證結果**：既有 `g07_pull_update_ref_with_old_value_never_clobbers_concurrent_local_change` 改的是 OID，能被 CAS 擋住；本反例只改 checkout 狀態，既有保護不涵蓋。屬 M2 新增非 checkout 本機 ref 寫入路徑的問題。

## R4［中／P2］有效的舊信任清單可靜默刪除較新的信任成員

- **位置**：`crates/keystore/src/lib.rs:293–315`（devices／recovery 整份取自匯入清單）；`crates/crypto/src/trust.rs:42–43`（created_at 僅顯示）；`crates/app-service/src/lib.rs:1205–1270`。
- **觸發**：A 的舊檔含 A／B，之後 A 加入 C，B 已匯入含 C 的新檔；B 再匯入那份由仍可信的 A 簽署的舊檔。沒有專案錨點，或錨點未前進時，錨點檢查不會擋。
- **實跑證據**：`review_old_trust_bundle_drops_new_device` 先確認 B 已有 C，再重放舊檔；匯入回成功、`devices: 2`，C 從清單消失。整個過程沒有跳過驗簽，也沒有提供錯誤公鑰。
- **影響**：下一輪發布可把 C 排除；若 C 曾簽署 B 尚須驗證的 manifest，還會導致未知簽署者阻擋同步。相同邏輯也會移除後加的復原金鑰。**沒有證據顯示可復活本機已撤銷裝置**，撤銷聯集保護仍在，故不誇大為撤銷繞過或機密外洩。
- **方向**：採取明確的信任狀態防倒退／衝突處理；不要只以有效簽章代表新清單。最小方案是新增項目合併、撤銷維持單調聯集，缺席不等於撤銷；若保留整份取代，應保存可核對的版本關係，對成員刪除顯示差異並要求明確裁決。單比 created_at 不足以處理多裝置時鐘及各裝置各自新增的情況。
- **設計性質**：整份取代是 D20 的擬定設計，不是作者偏離已核可 D18／D19；本項要求主導方評估實際收益與風險，不能由審查方逕改設計。

# 交辦已知疑慮的獨立判斷

| 疑慮 | 判斷 |
|---|---|
| 舊信任清單重放 | 已實證，中；見 R4。 |
| trust_import 三項寫入非原子 | 已實證具體無法重試的中度故障；見 R2。不是要求為了形式把所有儲存硬併成一種。 |
| verify_from_anchor 以訊息前綴辨識 | `sync-core/src/lib.rs:802–817` 只把既有錯誤重新分類；匹配不到仍回原錯誤，沒有 fail-open。列低風險維護建議，不列阻擋項；日後用明確錯誤型別取代即可。 |
| 公開 Service::with_engine 可繞過 Private 檢查 | `app-service/src/lib.rs:796` 的閉包確實可直接 Push；但目前 CLI 發布走有檢查的專用方法，沒有找到可由 CLI 輸入觸發的繞過路徑。列 API 邊界風險，建議 UI 接線前收窄可見性，不當成現有 CLI 漏洞。 |
| Private 檢查與發布間的時間差 | 屬目前 D17 做法的限制，未證明可用一次檢查保證整段發布期間永遠 private。此輪未對真實遠端改可見性或寫入。 |
| 間歇測試失敗 | 見下節：本輪有另一個非預期 Git 非零退出，原先 t07／s09 案例未重現。不能以重跑通過關閉，也不能無 stderr 就斷言鏡像 commit 被刪。 |

# 完成度與驗收證據核對

| 項目 | 審查結果 |
|---|---|
| 步驟 1 共用服務層 | Service／DTO 與 CLI 薄殼有實作；既有 CLI 測試 11 項本輪通過。 |
| 步驟 2／G07 | allowlist、逐 ref Push／Pull、tag 不可變、指標型 bundle、checkpoint、worktree 拒絕都有實作及相應測試；R3 表明目前 PASS 不能延伸到同步期間切分支的安全性。 |
| 步驟 3／T07、T08 | 批次逐專案結果、partial／failed 彙總、整批鎖、離線 stale 與不以快取決策皆有程式及測試。本輪 service 7 項、cache 4 項通過；桌面 UI 未做不算 A 段漏做。 |
| 步驟 4／S01、S03、S04 | 金鑰輪替、可信清單驗簽／指紋、撤銷 digest 限定接受、錨點驗證都有實作；R1、R2、R4 必須納入完成度。無錨點仍 TOFU、已有 trust_state 不採較新 anchor，TASKS 已明載限制，不誤報為漏實作。 |
| 步驟 5／S09 | 專用 Push／batch Push／rotate 入口確有檢查；本輪 visibility 整合 9 項通過。TASKS.md:305 及步驟 5 表後仍寫「真實 GitHub 未實測」，與 workflow-state:587–610 的 Private／Public 對照及單機三代往返記錄不一致，主導方應補記來源與範圍；該實測是主導方記錄，本輪未獨立對真實 GitHub 重演。 |
| journal v1→v4 | 每段 schema＋user_version 在同一 SQLite transaction；v4 複製 operations 後換表亦在同一 transaction。既有 v1 真正建表 fixture 與 v3 operations／cache 保留案例均有斷言，本輪 journal 18 項通過。未發現需修的升級缺陷；未注入磁碟滿／真正崩潰。分段升級中途失敗可留在最後成功版本，不能把它與 R2 跨儲存部分寫入混為一談。 |
| 計畫外變更／宣稱 | 變更可對應步驟 1–5；ureq／rustls 相依、NotARecipient、逐 ref DTO 與既有測試語意調整均有計畫或決策脈絡。未發現有實質影響卻無計畫歸屬的額外變更。步驟 2／3／5 的突變有效性仍是子代理陳述；步驟 4 為主導方記錄，本輪沒有重做突變，不將其標成審查方實證。 |

# 獨立驗證與間歇失敗

- 隔離副本：`D:\projects\agent\Amagi Sync\review-m2-r1-80941d`；只複製 Cargo.toml／Cargo.lock／crates，不帶來源 repo 的 `.git`。測試產物留在副本；合成資料使用獨立 TempDir。
- 工具：Windows、Git `2.45.1.windows.1`、cargo `1.95.0`、rustc `1.95.0`。Cargo 使用 `--offline --locked`；無套件下載、無真實遠端寫入。測試中既有 fixture 的 Git config 操作只作用於新建的合成 repo，沒有改動使用者 global config 或受審 repo config。
- 首兩次啟動因測試暫存根分別含空白、沙箱 `#` 而被既有 URL 檢查拒絕；屬環境前置失敗，保留 `baseline-tests.log`、`baseline-tests-2.log`，不拿來指認本次缺陷。之後以一般暫存根 `C:\Users\User\AppData\Local\Temp\amagi-m2-review-80941d` 執行。
- **既有全套原樣執行**：`cargo test --offline --locked --workspace`，`baseline-tests-3.log`：148 通過、1 失敗，Cargo 因失敗停止，後續 46 項當時未執行；沒有宣稱本輪全套一次 195／0。
  - 失敗為 `coverage::t03_remote_unreachable_before_publish_leaves_no_half_publish`，在預期故障注入之前的 preflight 執行 `git rev-parse --git-path rebase-merge` 得 `code: -1, stderr: ""`，並非預期的 PublishUnknown。
  - 單獨重跑該測試（`--test-threads=1`）通過：`t03-recheck.log`。原先被點名的 service t07 與 visibility s09 測試本輪均通過。
  - 各案例以 TempDir 分開鏡像／journal／repo，未找到它們共用相同鏡像或暫存名稱的程式路徑；但這不足以排除跨程序或系統因素。`storage-git/src/lib.rs:497–498` 會將任意 `rev-list` 非零退出轉成 StalePrepared 並丟掉原診斷，因此原交辦的 StalePrepared 訊息本身不證明 commit 消失。建議保留經遮罩的 command／cwd／exit／stderr／operation ID，再針對失敗位置追查；不要盲目重試發布，也不要僅靠降低測試並行度宣布修復。
- **補完未執行部分**：`cargo test --offline --locked -p amagi-sync-core --test lifecycle --test multi --test sync`，exit 0；`remaining-tests.log`：lifecycle 5／0、multi 15／0、sync 26／0，共 46 通過。加上 T03 單項重跑，195 個既有案例最終各有一次通過紀錄，但首次全套的一項失敗仍保留，不能改寫成單次全綠或穩定性已獲證明。
- **新增負向反例**：只新增在副本 tests，產品碼保持原樣；5 個「應安全拒絕／應可重試／不應刪除成員／不應產生 staged 差異」斷言全部如預期失敗，對應上述四個發現。
  - `crates/sync-core/tests/review_anchor.rs`：2 項；`review-core.log`。
  - `crates/sync-core/tests/review_race.rs`：1 項；`review-race.log`。
  - `crates/app-service/tests/review_repros.rs`：2 項；`review-service.log`。
- 本輪未重跑 fmt／clippy、未做 release build、真正雙機、proxy、實際磁碟滿、真實行程崩潰、真實 GitHub 互動。主導方已記錄的 fmt／clippy／195 通過與三代往返，仍保留為主導方證據；「某次全部通過」不能代替穩定性問題的根因證據。

# 值得比較的方案

- **信任同步：整份取代 vs 新增合併＋撤銷聯集**。後者可避免舊匯出刪除本機較新成員，不需要跨機時鐘排序，改動成本較小；代價是要移除裝置必須明確撤銷，不能靠清單缺席。若保留整份取代，需要版本／衝突／移除確認，複雜度較高。兩者都需保留同 ID 公鑰核對、本機不可移除、已撤銷不可復活等既有保護，補反向匯入及本機先新增成員測試後比較；D20 取捨由老爺裁決。
- **匯入可靠性：完整跨儲存原子化 vs 可恢復的匯入交易**。可先採匯入意圖記錄、冪等續作及未完成狀態防護，避免為此全面搬動 DPAPI／SQLite；成本是增加恢復狀態與故障注入案例。只讓各檔案各自 atomic rename，無法解決 R2 的整體一致性。

# 接手

- 請主導方逐項評估 R1–R4，將採納／部分採納／異議、理由與修正／驗證證據寫入 `.amagi/reports/2026-12-01-m2-engine-r1-resolution.md`。
- R1 為高風險；R3 的 Git 並行防護／D18 保守替代及 R4 的 D20 信任同步語意涉及實質取捨，依既有流程先呈老爺裁決。審查方未代填裁決、未修復受審成果。
- 間歇失敗仍留待追查；交付紀錄須保留這次失敗與成功重跑，勿只摘錄成功結果。
