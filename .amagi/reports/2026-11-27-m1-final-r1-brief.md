---
type: review-brief
project: amagi-sync
topic: m1-final
round: r1
date: 2026-11-27
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 總審交辦單（r1）

請獨立審查以下變更，適用 Codex／Claude；**只審不改受審成果**，允許寫入指定報告檔。

## 目的與驗收

- 計畫見 `.amagi/workflow-state.md`「工作線：M1 CLI 同步引擎」；依其「交叉審查節點」，本輪為**步驟 8 完成後的 M1 總審**。
- 本輪兩層範圍：
  1. **主要（逐行審）**：步驟 8 新增的驗收測試與 `TASKS.md` M1 驗收對照表。問題核心：**這些測試是否真的證明了它宣稱的驗收項**——斷言是否夠強、夾具是否真的製造出該情境、是否有測試因其他防線而「意外通過」。
  2. **次要（完成度稽核）**：對照 `ACCEPTANCE.md` 與 `TASKS.md` M1 對照表，判斷 M1（步驟 1–8）宣稱的 PASS／部分／NOT RUN 是否如實；有無宣稱 PASS 但缺證據或證據不足者。步驟 1–7 已經兩段審查（base r1／r2、core r1／r2）結案，**不需重審已結案項目**；若發現新的資料完整性缺陷仍請列出。
- 步驟 9（真實 GitHub）、步驟 10（SourceTree）不在本輪，皆需老爺參與。

## Repo／版本／比較範圍

- 位置：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`，HEAD `a66c405`（M1 步驟 5–7，已推 `origin/main`）。
- **受審內容尚未提交**：`a66c405` 至目前工作目錄。已追蹤檔用 `git diff a66c405 -- <檔案>`；`coverage.rs` 為未追蹤新檔。
- 受審檔案（取得時間 2026-11-27 11:32；SHA-256 前 12 碼）。接手時若不同請先回報：

| 檔案 | 狀態 | 大小 | SHA-256 |
|---|---|---|---|
| `crates/sync-core/tests/coverage.rs` | 新增（未追蹤） | 28183 | `d970b175e215` |
| `crates/sync-core/tests/common/mod.rs` | 修改（+45：`run_cfg`、`engine_new_err`） | 13399 | `66d9b6d264e8` |
| `TASKS.md` | 修改（+52：M1 驗收對照表） | 26697 | `7eac393f9e8f` |

- **產品程式碼本輪未修改**（`crates/*/src/` 對 `a66c405` 無差異，可用 `git diff --stat a66c405 -- crates` 確認）。
- `.amagi/workflow-state.md` 為軌跡、不在受審範圍；`poc/` 未變。

## 必要背景

- 硬性限制：合成資料與測試金鑰、不連 GitHub、不用破壞性 Git 指令、Git 一律 argv、金鑰／token／原始碼不入明文 storage 或 log、不得假造測試結果（`AGENTS.md`、`ACCEPTANCE.md` 首段）。
- 已裁決：D03、D11–D16（`DECISIONS.md`）。
- M1 已知範圍限制（非缺陷）：每專案一個分支、每裝置一個保管庫；新裝置首次信任為 TOFU；CLI 無「以復原金鑰還原」指令；不寫 log 檔；離線時無「快取＋stale 標記」（UI 層，M2）。
- 可討論的設計選擇：
  - T06：已擁有全部 commit 的裝置，Fetch 略過缺失物件、不察覺 storage 損壞（`TASKS.md`「步驟 8 觀察」）。主導方判定為正確行為、建議 M2 評估完整性檢查指令。
  - T08：離線一律回報 `SyncError::Storage`，不降級顯示快取狀態。
  - T03 以「推送前把 bare 遠端目錄改名」模擬網路中斷；T05 以縮小 `max_bundle_bytes` 觸發；S07 以手動放置殘留檔與一次性 ref 模擬崩潰——皆非真實行程崩潰或真實網路。

## 完成宣稱與證據

- 軌跡：`.amagi/workflow-state.md`「步驟 8 子計畫」與「步驟 8（測試補齊，2026-11-27）」。
- 主導方實跑（2026-11-27，Windows 11、rustc／cargo 1.95.0、Git 2.45.1.windows.1）：
  - `cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **112 通過、0 失敗**（原 101＋本輪 11）；`coverage.rs` 單獨約 30 秒。
- 首輪 11 項中 2 項失敗，皆判定為測試本身的錯並改測試（T05 誤用 `history()` 排序；T06 錯誤預期 A 會報錯）。**T06 的預期是改成符合現行程式行為**——請判斷這樣改是否合理，或掩蓋了應修的缺陷。
- 主導方陳述、未留輸出檔：突變檢查 5 項（暫改 `sync-core/src/lib.rs`、`git checkout` 還原）：
  - 拿掉 `apply_object` 的 prerequisite 檢查 → G08 失敗；拿掉 `plan` 的 bundle 上限 → T05 失敗；`recover` 一律判定已落地 → T03 失敗；`cleanup_temp` 不看前綴 → S07 失敗。
  - `sync_storage_head` 把 `fetch_head` 失敗當作「無分支」→ T08 首次**未失敗**（第二道防線改報 `TrustedStateMissing`）；收緊 T08 為須 `SyncError::Storage` 後失敗。
- **未測**：真實行程崩潰、磁碟不足、引擎層 traversal 攻擊（S08 只靠 storage／git-adapter 層測試）、新裝置可信 checkpoint 指紋、S09、T07、U01–U06；A11（跨行程鎖）仍只測同行程兩個 handle。

## 審查重點

1. **測試是否證明了宣稱**（逐項看 `coverage.rs`）：
   - G03／G11：快照比對（`.git/config` 位元組、origin／upstream 追蹤 ref、兩個 bare 遠端的 refs）是否足以證明「不寫入公司 remote」；有無漏掉的寫入面（例如 `FETCH_HEAD`、reflog、`packed-refs`、hooks）。
   - G06：特殊字元檔名是否真的經過 Amagi 會傳 argv 的路徑（Amagi 本身不以檔名當 argv，注入面可能在別處）；「無 pwned 檔」的檢查位置是否涵蓋。
   - G08：偽造的 manifest 是否真的通過所有前置驗證、到達 prerequisite 檢查（而非被別的檢查擋下卻剛好同類錯誤）。
   - T03：改名遠端是否真實代表「上傳中斷」；`PublishUnknown` 之後 `recover` 判定 `Failed` 的依據是否可靠。
   - S05：禁止字串清單是否合理；只比對已知標記的限制是否如實揭露。
   - S07、T05、T06、T08、S10、G07：同上，有無「因別的防線而通過」的情形。
2. **完成度稽核**：`TASKS.md` M1 對照表每一列的 PASS／部分／NOT RUN 與引用測試是否相符；「部分」的說明是否如實；有無應標「部分」卻標 PASS。
3. **T06 觀察與 T08 設計**：是否應在 M1 內處理，或維持列入 M2。
4. 新增夾具（`run_cfg`、`engine_new_err`）是否正確、會不會讓既有測試行為改變。

同時檢查宣稱完成卻缺證據之處、diff 無計畫涵蓋的變更；未證實不等於未實作。原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本及風險。純偏好與低收益細節省略，不以發現數為目標。

## 報告

- 路徑（本機絕對）：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-27-m1-final-r1-review.md`
- frontmatter：`type: review`
- Vault 相對路徑：無（本專案審查檔放在 repo `.amagi/reports/`）。

回報內容：核心結論、必要修正（位置／影響／證據／方向）、值得比較的方案及驗證限制（有才列）；請註明實際執行的指令與僅靜態閱讀的部分。

## 接手

主導方讀報告後逐項評估，裁決與修正證據寫入 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-27-m1-final-r1-resolution.md`，附下一步。
