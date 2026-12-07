---
type: review-resolution
project: amagi-sync
topic: m2-engine
round: r1
date: 2026-12-01
lead: Claude（天城）
status: 老爺 2026-12-01 裁決「依建議修正」（R3 採方案甲）；已修正並由主導方驗收（2026-12-07）
---

# M2 A 段引擎補強 r1：主導方評估

對應報告：`2026-12-01-m2-engine-r1-review.md`。以下為天城的評估與建議；**尚未動手修正**，R1（高風險）、R3、R4（有取捨）依工作流先呈老爺裁決。

| 項目 | 嚴重度 | 評估 | 理由 | 建議修法 |
|---|---|---|---|---|
| R1 錨點未納入「從未發布」判斷 | 高 | 採納 | 天城讀碼核對：`ensure_never_trusted` 只查信任點與隔離 ref，未查 `journal.anchor`；Codex 有實跑反例且遠端 head 確實被改。屬步驟 4 引入的缺口。 | `ensure_never_trusted` 加查錨點，有錨點即拒絕；補兩個負向測試（manifest 被刪、storage 分支消失），斷言遠端 head、信任點、快取、ref 皆不變。標準修法、無取捨。 |
| R2 匯入中途失敗後無法重試 | 中 | 採納（最小修法） | 反例具體：config 寫入失敗後，storage 列已存在，重試撞 UNIQUE。 | `storage_add_locked` 改為冪等：同 URL 的 storage 列已存在則沿用其 id 再寫 config；錨點寫入本已可重複。補故障注入＋重試測試。不做完整跨儲存交易（成本高、收益有限）。 |
| R3 Pull 期間切分支造成 HEAD 與 index 不一致 | 中 | 採納，修法有取捨 | 反例成立；但需在 Pull 進行的極短時間內由外部切到該分支才會發生。 | 方案甲（建議）：CAS 前一刻重新讀取 checkout 狀態，已被切入即改為拒絕；CAS 後再查一次，若發現被切入則回報警告並指示處理。保留 D18 的便利，殘餘時間差記為已知限制。方案乙：未 checkout 的本機分支一律不動、只更新隔離 ref；最安全，但回家後切到別的分支需再 Pull 一次，偏離 D18。 |
| R4 舊信任清單重放移除較新成員 | 中 | 採納，改 D20 設計 | 與天城交辦時的疑慮相同，Codex 已實證；不會復活已撤銷者。 | 改為「新增合併＋撤銷聯集」：匯入只會加入成員與撤銷，清單缺席不等於移除；要移除裝置必須明確撤銷。比整份取代簡單且不依賴時鐘。更新 D20 與既有測試。 |
| 間歇失敗（Git 子行程 exit −1、stderr 空白） | 未定 | 採納其建議，另行追查 | 根因仍未知，Codex 又見一例（`t03_*` 的 preflight `rev-parse`）；exit −1 且無輸出，較像行程層級問題而非 Git 邏輯錯誤，但未證實。 | 本輪先做：`storage-git` 把非零退出轉成 StalePrepared 時保留經遮罩的指令、exit、stderr，不再丟失診斷。根因追查列為獨立待辦，不阻擋本次提交，但不得宣稱已解決。 |
| TASKS.md 仍寫「真實 GitHub 未實測」 | 低 | 採納 | 與 workflow-state 的實測紀錄不一致。 | 更新 TASKS.md，註明實測範圍（單機雙資料目錄、合成專案、主導方執行）。 |
| `verify_from_anchor` 字串前綴 | 低 | 採納，延後 | Codex 確認不會 fail-open。 | 列待辦，日後改明確錯誤型別。 |
| `Service::with_engine` 可繞過 Private 檢查 | 低 | 採納，延後 | 現有 CLI 無觸發路徑。 | UI 接線（步驟 6）前收窄可見性。 |
| Private 檢查與發布間的時間差 | — | 接受風險 | D17 做法的固有限制。 | 無。 |

無異議項目。未採信「全部通過」作為穩定性證據；Codex 該次全套為 148 通過、1 失敗後中止，已如實保留。

## 修正與驗證證據（2026-12-07 主導方驗收）

修正由子代理於 2026-12-01 施工（其工作階段中斷、未交回報告）；主導方 2026-12-07 逐項讀碼並獨立驗證。

| 項目 | 修正位置 | 回歸測試（前綴 `m2r1_`） | 突變檢查（主導方執行） |
|---|---|---|---|
| R1 | `sync-core/src/lib.rs` `ensure_never_trusted` 加查 `journal.anchor`，回 `AnchorRejected` | `lifecycle.rs`：`m2r1_anchor_with_missing_manifest_rejects_before_publish`、`m2r1_anchor_with_missing_storage_branch_rejects_before_publish` | 使錨點檢查失效 → 兩項皆失敗 |
| R2 | `app-service/src/lib.rs` `storage_add_locked`：同 URL 的 storage 列已存在即沿用；`journal` 新增 `storage_by_url`；config 已設定者仍拒絕 | `app-service/tests/lifecycle.rs`：`m2r1_trust_import_retry_after_config_write_failure_completes` | 取消沿用 → 失敗 |
| R3（甲） | `sync-core/src/lib.rs` `pull_other_branch`：CAS 前一刻 `checked_out_now` 重查即拒絕；CAS 後複查，被切入回新結果 `AdvancedWorktreeStale`（CLI／批次不計為成功） | `multi.rs`：`m2r1_checkout_switched_before_cas_is_refused_and_worktree_stays_clean`、`m2r1_checkout_detected_after_cas_reports_worktree_stale_not_success` | 分別拿掉前、後檢查 → 對應測試各自失敗 |
| R4 | `keystore/src/lib.rs` `plan_trust_import`：devices／recovery＝本機 ∪ 清單，再扣除撤銷聯集 | `app-service/tests/lifecycle.rs`：`m2r1_old_trust_bundle_cannot_drop_newer_members`、`m2r1_bundle_revocation_is_monotonic_and_old_bundle_cannot_revive` | 合併時忽略本機既有 → 失敗 |
| 診斷 | `storage-git` `StalePrepared { detail }` 保留經遮罩的指令、exit code、stderr；`git-adapter` 失敗訊息區分 exit 種類與空白 stderr | `git-adapter/tests/run.rs`：`m2r1_failed_message_distinguishes_exit_kinds_and_empty_stderr`；`storage.rs` 既有斷言改為要求帶診斷 | 未做 |
| 文件 | `TASKS.md` 更正真實 GitHub 實測敘述、新增「M2 A 段交叉審查 r1 修正」；`ARCHITECTURE.md`；`DECISIONS.md` D20 | — | — |

- 驗證：`cargo fmt --all -- --check` exit 0；`cargo clippy --workspace --all-targets -- -D warnings` exit 0；`cargo test --workspace` 203 通過、0 失敗（修正前 195，新增 8）。突變檢查前後各跑一次全套，結果相同。
- 既有測試改動（對照修正前備份）：僅 `storage-git/tests/storage.rs` 一處，`Err(StalePrepared)` 改為 `Err(StalePrepared { detail: Some(d) })` 並斷言診斷內容——較原本嚴格，未放寬。
- 未解：間歇測試失敗根因未明（本輪主導方三次全套皆未重現）；已保留診斷以利下次捕捉。R3 重查與 CAS 之間的殘餘時間差為已知限制。延後項：`verify_from_anchor` 字串前綴、`Service::with_engine` 可見性。
- 未做複審（r2）：修正皆為報告指明的方向且有反例轉成的回歸測試；是否送 r2 由老爺決定。

## 下一步

出 Commit 預覽，待老爺確認。
