---
type: review-resolution
project: amagi-sync
topic: m1-final
round: r1
date: 2026-11-27
lead: Claude（天城）
review: .amagi/reports/2026-11-27-m1-final-r1-review.md
---

# Amagi Sync M1 總審 r1：主導方評估與修正

## 版本核對

- 報告審查的是 HEAD `a66c405` ＋ 未提交工作目錄，三個受審檔大小與 SHA-256 前綴與交辦單一致（報告「審查版本與範圍」表）。主導方讀報告時受審檔未再變動，評估以該版本為準。

## 逐項評估

| 項目 | 裁決 | 嚴重度 | 理由 |
|---|---|---|---|
| R1 G11 首次發布快照被覆蓋 | **採納** | 中 | 已核對 `coverage.rs` 原 131／153 行：第一份 `before` 確實只用於斷言初始 ref，被第二份同名變數覆蓋，首次 Push／Status 階段無比對。審查方的突變（首次發布時 push origin）在原測試下存活，屬有效的測試漏報。標準修法、無取捨，逕修。 |
| R1 附帶建議：以 Git adapter 事件紀錄檢查「無 ref 變化的意外 push」 | **暫不採納，記為後續選項** | 低 | 收益是能抓到不改 ref 的遠端呼叫；成本是需在測試中接上事件紀錄並維護允許清單。現行產品碼不對專案 repo 執行任何 push／remote 指令（`repo.rs` 模組註解與呼叫點），快照比對已足以支撐 G11 的宣稱。於 `TASKS.md` G11 列註明「不觀測遠端物件庫的孤兒物件」。 |
| R2 G05 缺 staged 案例 | **採納（補案例）** | 中 | 新增 `g05_staged_changes_are_kept_and_not_published`：Push 拒絕、`--allow-dirty` 後只發布已提交 commit（核對 manifest `target_refs`）、index 保留；Pull 拒絕且 index 不動。 |
| R2 G09 缺 partial clone 案例 | **採納（補案例）——並因此發現產品缺陷 F1** | 中 | 見下方 F1。 |
| R2 G10 缺 rebase 案例 | **採納（補案例）** | 中 | 新增 `g10_rebase_in_progress_is_refused`：`rebase --merge`、`rebase --apply` 兩種衝突，Push／Pull 皆 `Unsupported`，HEAD、兩分支、`.git/rebase-*` 保留，遠端不變。cherry-pick／revert／bisect 仍只有程式路徑，已於對照表註明。 |
| R2 T03 只證明「發布前不可達」 | **採納（降為部分）** | 中 | 同意改名不足以代表傳輸途中斷。函式改名為 `t03_remote_unreachable_before_publish_leaves_no_half_publish`，對照表降為「部分」並列明未測情境；不在本輪引入網路故障注入。 |
| T05「90 MiB 預檢」措辭（報告逐項表） | **採納** | 低 | 對照表改為「以縮小上限驗證機制；90 MiB 為設定值，未以實際 90 MiB 實跑」。 |
| T06 改測試方向、T08 設計 | 同意審查方判定 | — | 無需修正；T06 限定為「需要該物件的裝置」的說法維持。 |

## F1（本輪新發現的產品缺陷，因補 R2 案例而發現）

- **現象**：以真實 `git clone --filter=blob:none` 建立的 partial clone，`push` 未被拒絕（回傳 `Ok`）。
- **原因**：Git 2.45.1 的 partial clone 只寫 `remote.origin.promisor = true` 與 `partialclonefilter`，不寫 `extensions.partialClone`；`repo.rs` 原本只查後者。手動探測輸出：`.git/config` 無 `extensions` 段、`git config --get extensions.partialClone` exit 1、`objects/pack/` 有 `.promisor` 檔。
- **影響（中）**：違反 G09「明確拒絕、不假稱完整」。由於 git-adapter 強制 `GIT_NO_LAZY_FETCH`，缺 blob 時後續 Git 指令多半會失敗，而非靜默發布殘缺內容；但這是未經驗證的推論，仍須在前置檢查即拒絕。
- **修正**（`crates/sync-core/src/repo.rs`，新增 `is_partial_clone`）：依序查 `extensions.partialClone`、任一 `remote.*.promisor` 為 true、`objects/pack/` 下的 `.promisor` 檔（設定被移除時的後備）。屬標準修法、無取捨，逕修。
- **測試**：`g09_partial_clone_is_refused` 涵蓋三種情形——真實 partial clone、移除 promisor 設定後只剩 `.promisor` pack、一般 repo 只設 `remote.origin.promisor` 或只設 `extensions.partialClone`。fixture 以 `--no-checkout` clone（git-adapter 停用延遲抓取，checkout 會失敗；仍為真正的 partial clone）。
- **步驟 8 宣稱的更正**：交辦單寫「產品程式碼本輪未修改」；F1 修正後此說法不再成立，`crates/sync-core/src/repo.rs` 為本輪唯一產品變更。

## 驗證（主導方實跑，2026-11-27）

- `cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **115 通過、0 失敗**（112＋G05 staged、G09 partial、G10 rebase）。
- 突變檢查（暫改產品碼、測完還原，`git diff --stat crates/sync-core/src` 確認只剩 F1 修正）：

| 突變 | 目標測試 | 結果 |
|---|---|---|
| 首次發布時 `push origin refs/heads/main:refs/heads/review-leak`（重演審查方突變） | `g03_g11_*` | 被抓到（「首次發布／Status 改動了公司 remote」）；還原後對照組通過 |
| 拿掉 Push 的 dirty 檢查 | `g05_staged_*` | 被抓到 |
| 拿掉 `rebase-merge`／`rebase-apply` 判定 | `g10_rebase_*` | 被抓到 |
| 拿掉 `remote.*.promisor` 判定 | `g09_partial_*` | 被抓到（首次未被抓到：真實 partial clone 也有 `.promisor` pack，由後備層擋下；補「只設設定、無 pack」案例後抓到） |
| 拿掉 `extensions.partialClone` 判定 | `g09_partial_*` | 被抓到 |
| 拿掉 `.promisor` pack 後備 | `g09_partial_*` | 被抓到 |
| 原始產品碼（F1 修正前）跑新版 G09 | `g09_partial_*` | 失敗（push 回 `Ok`）——即 F1 的發現經過 |

- 突變輸出未另存檔；以上為主導方本輪實跑結果。

## 更新後的驗收統計（`TASKS.md` M1 對照表）

- PASS 18 項（G01–G06、G08、G09、G10、G11、S01、S02、S05、S06、T01、T02、T04、T06）；部分 9 項（G07、S03、S04、S07、S08、S10、T03、T05、T08）；NOT RUN：S09、T07、U01–U06。

## 下一步

- F1 是本輪新增的產品變更（約 30 行），且屬資料完整性前置檢查。**建議送 r2 複審**，範圍只限：`repo.rs` 的 `is_partial_clone`、`coverage.rs` 新增三項與 G11 兩階段比對、`TASKS.md` 對照表修訂。是否送審待老爺決定。
- 之後進 commit 預覽；M1 步驟 9（真實 GitHub，需老爺提供測試 repo）、步驟 10（SourceTree 實機）。
