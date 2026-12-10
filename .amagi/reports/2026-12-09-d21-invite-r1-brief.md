---
type: review-brief
project: amagi-sync
topic: d21-invite
round: r1
date: 2026-12-09
lead: Claude（天城）
reviewer: Codex
---

# 審查交辦單：D21 邀請碼加入新裝置＋信任名單自動同步＋專案探索 r1

## 目的與驗收

- 目的：使用者實際配對兩台電腦後回饋「全都是指令要一步步來、還要除錯」「來回確認要好幾回，等於要回家好幾次才能設定完這一次」，裁示「做邀請碼」，並確認「只有第一次要邀請碼」「每一台都能給邀請碼」；查出三台以上可信清單不會自動一致後裁示「一起做 重新規劃下」。
- 驗收（企劃 v2，見 `.amagi/workflow-state.md`「工作線：邀請碼加入新裝置＋信任名單自動同步」）：
  1. 已加入的任一台電腦可產生邀請碼；新電腦只輸入保管庫位址＋邀請碼即完成初始化、保管庫設定、配對與信任錨點，不必回到原電腦。
  2. 邀請碼單次使用、有期限、可取消；失敗的加入不留下半初始化狀態。
  3. 三台以上的可信清單與撤銷經保管庫自動收斂，不需每兩台互相配對。
  4. 新電腦不必抄寫專案 ID 即可列出並取回專案。
  5. CLI 與視窗皆可完成上述流程。
  6. 既有安全不變量不退步：保管庫只含密文；讀取類操作不發布、不檢查可見性（S09）；未確認為 Private 不發布；祕密不落地於輸出與日誌。
- 依據文件：`DECISIONS.md` D21（含末項「實作時的細部裁定（待老爺確認）」）、`ARCHITECTURE.md`「邀請碼、信任名單自動同步、專案探索」、`TASKS.md` 同名段落、`AGENTS.md`、`ACCEPTANCE.md`。

## Repo／版本／比較範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- Base：`1c39c9de68a932675e83351979ead859c6734f23`（＝`origin/main`）。Head：**未提交的工作目錄**（無 staged；含 unstaged 與未追蹤檔）。
- 範圍取得時間：2026-12-09 12:40。若接手時範圍已變，請在報告註明實際所見。
- 檢視方式：`git status --short --untracked-files=all`、`git diff 1c39c9d`；未追蹤檔直接讀檔。
- 已追蹤的修改（32 檔）：
  - 引擎：`crates/crypto/src/{lib.rs,manifest.rs}`、`crates/keystore/src/lib.rs`、`crates/storage-git/src/{lib.rs,path.rs}`、`crates/journal/src/lib.rs`、`crates/sync-core/src/lib.rs`
  - 服務層：`crates/app-service/src/{lib.rs,dto.rs}`
  - CLI：`crates/cli/src/app.rs`、`crates/cli/Cargo.toml`、`Cargo.lock`
  - 測試：`crates/{crypto,keystore,storage-git,journal}/tests/*.rs`、`crates/app-service/tests/{service.rs,visibility.rs}`、`crates/cli/tests/cli.rs`
  - 桌面：`desktop/src-tauri/src/{core.rs,lib.rs}`、`desktop/src-tauri/tests/core.rs`、`desktop/src/{App.vue,api.ts,text.ts,text.test.ts,style.css}`、`desktop/e2e/drive.mjs`
  - 文件：`ARCHITECTURE.md`、`DECISIONS.md`、`TASKS.md`、`.amagi/workflow-state.md`
- 未追蹤（屬受審範圍，10 檔）：`crates/crypto/src/invite.rs`、`crates/keystore/src/invites.rs`、`crates/app-service/src/{trust_sync.rs,invite.rs,available.rs}`、`crates/app-service/tests/{trust_sync.rs,invite.rs}`、`desktop/src/{SetupPanel.vue,InvitePanel.vue,AvailablePanel.vue}`。
- 不在範圍：`poc/`、`docs/`、`pairing/`（本機排除）、`.amagi/history`、`desktop/node_modules`、`desktop/dist`、各 `target/`。

## 必要背景

- 硬性限制：測試只用合成資料；不得對任何真實遠端寫入；不得以示意成功替代實測；不改 git config；保管庫只可含密文、位址不得含帳密；審查方只審不改。
- 已裁決（使用者）：做邀請碼；只有第一次需要；每台都能發；信任名單自動同步一併做；企劃 v2 核可後動工。
- 可討論的設計選擇（主導方實作時自行決定，**尚未經使用者逐項確認**，請對等評估）：
  1. 邀請碼＝120 位元隨機祕密＋1 個檢查字元（25 字 Crockford base32）；保管庫檔名 `invites/<id>.age` 的 id 由邀請碼的網域前綴 SHA-256 導出。邀請包以 age scrypt 加密（工作因子 2^15、解密上限 2^18）。
  2. 邀請包內含新裝置的**完整祕密金鑰**（由邀請端產生）；新電腦以「持有邀請碼」作為信任包內簽署者的依據，不核對指紋。
  3. 邀請包用後以新 commit 刪除（Git 歷史仍留有密文）。
  4. 信任為遞移：可信裝置簽署的清單所新增的裝置會被自動信任，僅留通知。
  5. 讀取類操作只匯入信任清單、不發布本機的清單檔；唯讀查詢 30 秒節流；同步失敗不讓操作失敗。
  6. 邀請逾期自動撤銷替它產生的裝置；邀請時個別專案未能輪替不中止邀請。
  7. 視窗「產生邀請碼」以畫面說明代替逐專案的未提交變更確認（送 `allow_dirty = true`）；CLI `device invite` 不設「確認顯示祕密」旗標。
  8. manifest 新增選填 `project_name`（沿用上一代，否則取資料夾名）。`ManifestPayload` 為 `deny_unknown_fields`，**舊版程式無法讀新 manifest**，須所有裝置同時更新。
  9. `join` 寫入本機前先完成全部驗證；寫入後的收尾（刪邀請包、發布自己的清單）失敗不算加入失敗。
  10. 服務層結果型別直接 `Serialize`；`InviteCreatedDto` 為唯一含祕密的 DTO。

## 完成宣稱與證據

- 計畫與軌跡：`.amagi/workflow-state.md` 該工作線的「步驟結果」步驟 1–10（每步含做了什麼、改了哪些檔、驗證結果、過程中的失敗）。
- 實作位置：
  - 邀請碼與邀請包：`crates/crypto/src/invite.rs`
  - 邀請端暫存：`crates/keystore/src/invites.rs`
  - 保管庫路徑與同 commit 增刪：`crates/storage-git/src/{path.rs,lib.rs}`（`list`、`prepare_changes`）
  - journal v5：`crates/journal/src/lib.rs`（`trust_files`、`trust_events`、`meta`）
  - 信任同步：`crates/app-service/src/trust_sync.rs`；接線在 `crates/app-service/src/lib.rs`（各公開方法內的 `trust_sync_quiet`／`trust_sync_locked` 呼叫）
  - 邀請／加入／取消：`crates/app-service/src/invite.rs`
  - 可取回清單：`crates/app-service/src/available.rs`；專案名稱：`crates/sync-core/src/lib.rs`（`folder_name`、`project_name`）
  - CLI：`crates/cli/src/app.rs`（「邀請碼、信任名單同步、可取回專案（D21）」一節、`notice_hint`、`restore_out`）
  - 視窗：`desktop/src-tauri/src/core.rs`（檔尾 D21 各節）、`desktop/src/{SetupPanel,InvitePanel,AvailablePanel}.vue`、`App.vue`、`text.ts`
- 主導方實跑的證據（2026-12-09，本機）：
  - 主 workspace：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace`：239 通過、0 失敗（exit 0；修正補充測試後的最終一次。前一次 238 通過為加入補充測試之前）。
  - 桌面後端：`cargo fmt -- --check`、`cargo clippy --all-targets -- -D warnings` exit 0；`cargo test` 9 通過、0 失敗。
  - 前端：`npm test` 15 通過；`npm run build`（`vue-tsc --noEmit`＋`vite build`）exit 0。
  - 實機 `desktop/e2e/drive.mjs`：95 項全過、0 失敗（release 視窗＋release CLI；項目見 `TASKS.md`）。
  - 突變檢查 11 項皆被對應測試抓到（清單見 `TASKS.md`）。其中 M9 第一次的「被抓到」是假象（對應測試當時因夾具錯誤本來就失敗），修正測試、確認未突變時通過後重驗才成立——其餘 10 項所用的測試在突變前皆有通過紀錄，但突變腳本本身不檢查基準，請留意。
- **既有測試的修改（請特別檢查是否掩蓋回歸）**：
  - `crates/app-service/tests/service.rs` `t07_batch_result_follows_reality_when_state_changes_after_plan`：量測 commit 數前加 `b.trust_sync()`。
  - `crates/cli/tests/cli.rs` `d20_status_rotation_rotate_trust_export_import_and_restore`：量測前加 `device sync`。
  - 兩者原因相同：發布類操作現在會先多發布一個「本機信任清單檔」的 commit；原斷言（計畫不發布、輪替只發布一次）未改。
  - `crates/journal/tests/journal.rs`：schema 版本斷言 4→5。`desktop/src/text.test.ts`：待輪替說明的斷言由「輪替」改為「重新加密」且不得出現「命令列」。
- 未測／未涵蓋（詳見 `TASKS.md` 該段「未涵蓋」）：真實 GitHub Private 保管庫；兩台實體電腦；邀請發布時遠端同時前進的重試路徑；時間流逝造成的逾期（以夾具模擬）；視窗的剪貼簿、離線取消畫面、多數通知種類的實機觸發；新舊版混用。
- 已知問題：主 workspace 全套測試先前有偶發失敗的紀錄（`PublishUnknown`／`ls-tree 失敗`，根因未明，見 `TASKS.md` M2 B 段）；本輪各次全套執行未重現。

## 審查重點

- 重要缺陷與需求完成度；同時檢查「宣稱完成卻缺證據」與「diff 中計畫未涵蓋的變更」。未證實不等於未實作。
- 請特別看：
  1. **邀請包與邀請碼的密碼學**：`crypto/src/invite.rs` 的 scrypt 用法與工作因子、120 位元祕密是否足以抵抗對保管庫密文的離線猜測；`invite_id` 由邀請碼雜湊導出是否洩漏可用於加速猜測的資訊；檢查字元的作法；`open_invite` 對惡意輸入（過大、非 scrypt、工作因子過高）的處理。
  2. **邀請包留在 Git 歷史**：已使用的邀請包含有已加入裝置的祕密金鑰，取得保管庫讀取權＋邀請碼者可還原。這是否可接受；有無更好的做法（例如新裝置加入後自行換發金鑰），成本與風險。
  3. **`join` 的順序與原子性**（`app-service/src/invite.rs`）：寫入前是否真的完成全部驗證；每個失敗點之後資料目錄的狀態；以同一邀請碼重試能否接續；已初始化的資料目錄是否可能被覆蓋金鑰或被錯誤綁定保管庫；採信包內簽署者（`plan_trust_import(&bundle, Some(&signer.fingerprint()))`）是否有可被濫用之處。
  4. **信任同步的採信規則**（`trust_sync.rs` 的 `process_file`、`import_trust_files`）：是否有任何路徑能讓不可信、已撤銷或金鑰不符的簽署者影響本機可信清單；已撤銷裝置能否藉清單檔復活自己或他人；異常檔案是否可能造成操作失敗或無限迴圈；以 blob ID 記錄「已處理」是否會漏掉應重新處理的情況。
  5. **S09 不變量**：讀取類操作是否確實不發布、不做可見性檢查；`publish_trust_changes` 是否一定在 `ensure_storage_private` 之後；`invite`／`invite_cancel`／`join` 的發布路徑有無繞過。
  6. **邀請生命週期**（`trust_sync.rs` 的 `tidy_invites`、`keystore/src/invites.rs`）：已使用／逾期／取消的判定是否可能誤判（例如把別人刪掉邀請包當成「已使用」）；逾期自動撤銷是否可能撤銷到已合法加入的裝置；發布成功但 `invite_confirm` 之前當機的狀態；祕密清除時機。
  7. **祕密外洩面**：邀請碼、新裝置祕密金鑰是否可能出現在錯誤訊息、JSON、Debug 輸出、journal 或測試以外的檔案；`InviteCreatedDto`；CLI `--code` 參數。
  8. **既有測試的兩處修改**是否合理，或其實顯示了應修的行為（例如發布類操作多一個 commit 是否該避免）。
  9. **相容性**：`project_name` 與新保管庫路徑對舊版程式的影響是否有更平順的作法；journal v4→v5 升級。
  10. **視窗**：`allow_dirty = true` 的確認方式是否足夠；是否有任何路徑把失敗或未完成顯示成成功；邀請碼在前端記憶體與 DOM 的停留；`suggestDest` 以保管庫來的名稱組路徑的防護；`api.ts` 手寫型別與 Rust 端是否逐欄一致。
- 原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本與風險。純偏好與低收益細節省略，不以發現數為目標。

## 報告與接手

- 報告（`type: review`）：`.amagi/reports/2026-12-09-d21-invite-r1-review.md`
  - 本機絕對路徑：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-12-09-d21-invite-r1-review.md`
- 回報內容：核心結論、必要修正（位置／影響／證據／方向）、值得比較的方案、驗證限制（有才列）。
- 接手：主導方讀報告後逐項評估，裁決與修正證據寫入 `.amagi/reports/2026-12-09-d21-invite-r1-resolution.md`。
