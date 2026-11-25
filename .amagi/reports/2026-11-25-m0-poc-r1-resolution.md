---
type: review-resolution
project: amagi-sync
topic: m0-poc
round: r1
date: 2026-11-25
lead: Claude（天城）
reviewer: Codex
status: R1 已依老爺裁決（做法 A）修正，主導方重跑通過；未經複審、未 commit
---

# Amagi Sync M0 POC r1 審查評估

- 報告：`.amagi/reports/2026-11-25-m0-poc-r1-review.md`
- 交辦單：`.amagi/reports/2026-11-25-m0-poc-r1-brief.md`
- 範圍核對：報告註明 12 檔大小與時間符合交辦清單，審查後雜湊未變；審查方未修改受審成果。

## 必要修正

### R1 已信任的 manifest 消失時，被當作首次發布——採納，嚴重度：高

- **天城查證（靜態閱讀，未重跑審查方的 probe）**：
  - `poc/src/sync.rs:335–337`：`ls-tree` 結果為空即 `Ok(None)`，在 `last_trusted` 檢查（`:351`）之前返回。
  - `poc/src/sync.rs:379–384`：storage 分支不存在與 manifest 不存在，同樣回傳「無 manifest」。
  - `poc/src/sync.rs:592–603`：`(published, manifest)` 不是 `(Some, Some)` 一律走 `(None, None)`，跳過 ahead／behind 判定。
  - `poc/src/sync.rs:657`：無前代 manifest 時 generation 為 1。
  - `poc/src/sync.rs:767–769`：`try_publish` 成功之後才 `confirm_publish`。
  - 程式路徑與報告描述一致，錯誤成立。
- **理由**：這違反企劃 §4「成功後再驗證」之前不得造成錯誤發布的精神，以及 §6 的回滾防護；落後的裝置會以自己的合法簽章把遠端指回舊版本，而且是在遠端已被改動之後才報錯。觸發條件（有 storage 寫入權者刪除 manifest）與 S02 既有的威脅邊界相同，不是額外假設。
- **天城的補充**：審查方的 probe 我沒有親自執行，重現結果為審查方陳述；但靜態路徑足以確認缺陷存在，不需等重跑才採納。
- **修正方向（同意審查方）**：把「從未發布」與「曾信任、現在缺失」分成兩種結果；後者在計畫階段即拒絕，涵蓋 manifest 缺失與 storage 分支缺失。判斷依據不能只靠記憶體中的 `last_trusted`，還要看既有的 `refs/remotes/amagi/<branch>` 與專案註冊資訊。
- **驗收**：新增兩個負向案例（manifest 被刪、storage 分支消失），確認 Push／Pull／Status 報錯、storage HEAD 不因我方前進、可信 generation／digest 與工作區不變；G01、T02 的首次發布正向案例維持通過。
- **是否有真實取捨**：有一項。POC 的信任狀態只存在記憶體，要做到「重啟後仍能判斷」需引入持久化，這已接近 M1 的範圍。兩種做法：
  - A（建議）：POC 內以「記憶體可信狀態＋既有 amagi ref」判斷並補上負向測試；持久化列為 M1 必做項，寫入 `TASKS.md` 與 `DECISIONS.md`。
  - B：在 POC 就實作持久化。較完整，但 POC 會開始長成半個正式實作。

## 其他觀察（審查方未列為必修）

| 項目 | 評估 | 處置 |
|---|---|---|
| `previous_manifest_digest` 已簽入但未驗證鏈接 | 採納為事實；文件已揭露、S04 為 NOT RUN | 列入 M1 設計輸入，與 R1 的修正一起考量 |
| T01 是決定性交錯，非同分支雙執行緒壓測 | 採納；文件已如實註明 | 不改，對外敘述不得擴稱 |
| S01 的撤銷是測試程式手動替換 recipients | 採納 | 不改；撤銷傳播屬 M1 |
| 路徑／refs 無完整邊界驗證、未處理 reparse point | 採納；S08 已列未實作 | M1 必做 |
| D07「無論成敗都刪除」措辭過於絕對 | 採納，嚴重度：低 | 修正文件措辭為「一般流程會嘗試清理」，可隨 R1 一併修 |
| `gitx.rs` 記錄 argv／stdout／stderr | 採納 | M1 用於真實 repo 前須加遮罩，列入 `TASKS.md` |
| fetch 無 `+` 是否保證只能 fast-forward，Git 文件與 2.45.1 實測有落差 | 採納為風險，方案值得比較 | M1 設計時決定是否改為一次性隔離 ref＋帶 old OID 的 `update-ref`；與「Git 版本下限」決策一併處理 |
| checkpoint 須連同信任錨設計，不得成為繞過 generation 檢查的入口 | 採納 | 併入待決策 #2、#3 |
| age 保留 library | 同意，無異議 | 維持 D01 |

## 完成度結論

- 七項驗收在本機合成案例上經審查方獨立重跑，仍為 64／0；審查方未發現恆真斷言。
- 因 R1，目前的發布流程**不宜直接作為 M1 基礎**；修正並補上負向測試後再進 M1。
- 企劃 M0 尚缺 SourceTree Custom Actions POC，不能宣稱 M0 全部完成。

## 裁決與修正證據（2026-11-25）

- **裁決**：老爺選「A：POC 內修正」。持久化不在 POC 實作，列為 M1 必做項。
- **修正**（由原 M0 工作階段執行）：
  - `poc/src/sync.rs:18` 新增錯誤標記 `TRUSTED_STATE_MISSING`。
  - `poc/src/sync.rs:337–345`：manifest 不存在時，若記憶體中有可信 generation 即回傳錯誤，不再回 `None`。
  - `poc/src/sync.rs:382–395` 新增 `ensure_never_trusted`：以「記憶體可信狀態」或「既有 `refs/remotes/amagi/<branch>`」任一存在為據，拒絕重新初始化；用於 storage 分支缺失與 manifest 缺失兩條路徑。
- **主導方實跑**（天城，修正後）：
  - `cargo fmt --manifest-path poc/Cargo.toml -- --check`：exit 0。
  - `cargo clippy --quiet --manifest-path poc/Cargo.toml -- -D warnings`：exit 0。
  - `cargo run --quiet --manifest-path poc/Cargo.toml`：exit 0，檢查點 71、失敗 0。新增 R1 群組 7／0；G01 8、G02 19、G04 6、S01 7、S02 9、T01 6、T02 6 與修正前相同，無退化。
  - R1 四個負向檢查點（manifest 被刪／storage 分支消失 × 記憶體可信狀態仍在／模擬重啟僅剩 amagi ref）：Status、Pull、Push 皆回 `trusted state missing`；storage HEAD 前後相同、可信狀態不變、B 快照相同、殘留暫存 0。另有前置 1 項與對照組 2 項（真正的 storage 未受影響時 B 正常 Pull 且與 A 一致）。
- **僅為作者陳述、主導方未驗證**：四個負向案例「在修正前的程式上皆失敗」。天城只跑了修正後的版本，未還原舊程式重跑。
- **已知界線**：
  - 「模擬重啟」只涵蓋 amagi ref 仍在的情況；全新 clone 或 amagi ref 被清除後，POC 無從判斷，需靠 M1 的持久化信任狀態。
  - 其他觀察表中各項（前代 digest 鏈接驗證、路徑邊界驗證、log 遮罩等）未在本次處理，仍為 M1 輸入。
  - 審查方未複審此修正。

## 下一步

1. 老爺決定是否交 Codex 做 r2 複審（範圍：R1 修正與新增測試）。天城建議做——此處是安全邏輯，且「修正前會失敗」尚無獨立證據。
2. 待決策表剩餘四項、SourceTree Custom Actions POC 仍未處理。
