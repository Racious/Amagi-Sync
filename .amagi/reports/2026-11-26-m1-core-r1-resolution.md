---
type: review-resolution
project: amagi-sync
topic: m1-core
round: r1
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 同步核心 r1 評估與裁決

## 核對

- 報告：`.amagi/reports/2026-11-26-m1-core-r1-review.md`。所審為 `aec08e4` 至工作目錄，21 檔雜湊與交辦單相符。
- 主導方核對（2026-11-26）：
  - `crates/sync-core/src/lib.rs`（`9589f443f94c`）、`crates/keystore/src/lib.rs`（`82b31dc66ec4`）審查期間未變。
  - 已讀審查方 `D:\projects\agent\Amagi Sync\.review-m1-core-r1\probes.txt`：`REVOKE_LATEST_SIGNER error=Some(Crypto(UntrustedSigner(…)))`、`PAIR_NO_COMMIT outcome=NothingToPush remote_unchanged=true restore_error=…NoMatchingKeys`、`READBACK_FAILURE remote_commits=1 journal=Failed recovery_pending=0`。
  - 程式上確認：`push_attempts` 在 `Relation::Equal` 直接回 `NothingToPush`（`lib.rs:630`），checkpoint 判斷在其後的 `plan`；`TrustSet::signers` 只含目前裝置；發布成功後的確認 `fetch()?` 錯誤會被外層記為 `Failed`。
- 主導方未重跑審查方副本。

## 逐項評估

| # | 項目 | 評估 | 嚴重度 | 理由 |
|---|---|---|---|---|
| R1 | 撤銷曾簽署已接受 manifest 的裝置後，Fetch／Pull／Push 全被 `UntrustedSigner` 阻斷 | **採納** | 高 | 已重現。撤銷是正常安全操作，不應讓專案無法同步。但如何處理「已撤銷裝置的歷史簽章」有實質取捨，**呈老爺裁決**（見下）。 |
| R2 | 版本相同時提前返回，加入／撤銷裝置或新增復原金鑰後若無新 commit，不發布 checkpoint | **採納** | 中 | 已重現，且與 D12 及 CLI 訊息「下次 Push 會發布新 checkpoint」不符。原測試每次都多做一個 commit，繞過了此路徑——測試設計的盲點。標準修法：Equal 但收件者集合改變時，以相同 tip 發布新一代完整 checkpoint。 |
| R3 | 推送成功後讀回失敗，被記為 `Failed` 並從恢復清單移除 | **採納** | 中 | 已重現。標準修法：推送一旦成功，之後的確認失敗一律記 `Unknown`、保留 planned commit；確認改以「遠端歷史是否含 planned commit」判斷，不要求遠端恰等於本機 tip（合法後繼發布不誤判）。`recover` 遇遠端分支消失時不定案為 `Failed`，維持 `Unknown`。 |
| 其餘 | Fetch 順序、D11／S04、Pull／restore、D15、DPAPI、權限、CLI、A1–A11 的判讀與界線 | 採納 | — | 審查方提出的界線一併採納為已知限制，不擴稱：Fetch 會寫入 Git 物件庫（工作區不變不等於 repo 無寫入）；`SyncLock` 不防原生 Git 或使用者同時操作；clap 參數錯誤不輸出 JSON；keystore 三檔並非跨檔交易；A5 負向偽造案例未測。 |

- 異議：無。

## R1 的取捨（待老爺裁決）

撤銷 B 後，本機遇到 B 簽署的 manifest 有兩種情況：

1. **B 在撤銷前發布、本機已驗證並記錄為信任點**（審查方重現的情況，也是最常見的情況）。
2. **B 在撤銷前發布、但本機尚未看過**（撤銷時 B 剛好發布了新版本，本機還沒 Pull）。

| 方案 | 情況 1 | 情況 2 | 代價 |
|---|---|---|---|
| **A（天城建議）：保留撤銷裝置的公鑰作「歷史簽章者」，只認已驗證的信任點** | 可接續：簽章者已撤銷，但 digest 等於本機持久化的信任點，視為已接受的歷史，可以此為基礎發布新 checkpoint | **拒絕**，明確報錯「收到已撤銷裝置的新發布」；工作區不動。需另行設計明確的復原指令（M2／M3），不自動處理 | 可信清單增加 `revoked` 欄位；撤銷時保存公鑰 |
| B：撤銷時記錄截止 generation，截止前的簽章一律接受 | 可接續 | 可接續（若 generation 在截止前） | 截止點須按專案記錄；被撤銷者若在撤銷前偷偷多發布幾代，也會被接受 |
| C：撤銷前強制先 Pull 並發布輪替 checkpoint，之後才刪除公鑰 | 可接續 | 撤銷流程中處理 | 撤銷變成需要連網、跨所有專案的多步交易，部分失敗難處理 |

- 天城建議 **方案 A**：與 D11「曾信任、現在缺失一律拒絕，不自動重新初始化」的保守原則一致；只放行本機已親自驗證過的內容，不擴大對被撤銷者的信任。情況 2 罕見，拒絕並清楚說明比自動接受安全。
- 方案 B 的風險：撤銷通常是因為裝置遺失或疑似外洩，截止點之前的內容未必可信。

## 裁決

- 老爺 2026-11-26：R1 採**方案 A**，記入 `DECISIONS.md` D16。R2、R3 依標準修法。

## 修正與證據（2026-11-26）

| # | 修改 | 測試 |
|---|---|---|
| R1 | keystore：`TrustConfig` 新增 `revoked`（`serde(default)`，舊檔相容）；撤銷時裝置公鑰移入 `revoked`（復原金鑰直接移除）；已撤銷者不得重新加入。sync-core：`TrustSet::full(devices, recovery, revoked)`；驗簽集合含已撤銷公鑰，但 `open_manifest_at` 對已撤銷者簽署的 manifest 只在 digest 等於 journal 信任點時承認，否則回 `RevokedSigner`；`verify_chain` 的中間版本因不等於信任點而一律拒絕。CLI 載入 `revoked` 並在 `device list` 顯示。 | `core_r1_revoked_latest_signer_already_accepted_can_rotate`（審查方反例：可輪替、新 checkpoint 只加密給 A、之後正常增量）；`core_r1_unseen_publish_by_revoked_device_is_refused`（fetch／pull／push 皆拒、工作區不動）；`core_r1_new_content_signed_by_revoked_key_is_refused`（輪替後以撤銷者金鑰偽造下一代被拒）；keystore 撤銷測試補 `revoked` 與不得重新加入 |
| R2 | `push_attempts`：`Equal` 且收件者集合未變才 `NothingToPush`；集合改變時以相同 tip 發布新一代完整 checkpoint（新增 `recipients_changed`）。 | `core_r2_pairing_without_new_commit_publishes_checkpoint`（審查方反例：不做新 commit 即發布第 2 代 checkpoint、專案 commit 不變、新裝置可還原、集合不變時仍 no-op）；`core_r1_revoked_latest…` 亦涵蓋撤銷後無新 commit 的輪替 |
| R3 | 推送成功後改呼叫 `confirm_published`：讀回並確認遠端歷史**包含**我方 commit（不要求恰等於本機 tip）；任何確認失敗記 `Unknown`、保留 planned commit、回傳 `PublishUnknown`。`recover`：從未記 planned commit → `Failed`；遠端分支消失 → 維持 `Unknown` 不定案。 | `core_r3_readback_failure_after_publish_stays_recoverable`（審查方反例：以包裝 provider 在發布後讀回注入錯誤；journal 為 Unknown、recover 查證為 Succeeded、遠端只多 1 個 commit）；`core_r3_recover_keeps_unknown_when_storage_branch_missing` |

- 驗證（主導方實跑）：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **100 通過、0 失敗**（審查時 94）。
- 突變檢查 5 項（D16 只認信任點、驗簽納入撤銷公鑰、R2 收件者變動、R3 確認失敗記未知、R3 遠端消失不定案）皆被抓到。其中「遠端消失不定案」第一次突變寫法造成編譯失敗，改寫後重跑才抓到。
- 修正過程無程式以外的變更；`poc/` 未動。

## 下一步

- 建議送 r2 複審：R1 牽涉信任模型與資料格式（`trust.dpapi` 新增欄位），屬高風險變更。
- 複審通過後出 commit 預覽，再進 M1 步驟 8（驗收測試）。
