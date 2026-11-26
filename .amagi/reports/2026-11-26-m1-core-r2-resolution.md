---
type: review-resolution
project: amagi-sync
topic: m1-core
round: r2
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 同步核心 r2 評估與裁決

## 核對

- 報告：`.amagi/reports/2026-11-26-m1-core-r2-review.md`。21 檔雜湊與交辦單相符；審查方另建隔離副本 `D:\projects\agent\Amagi Sync\.review-m1-core-r2-independent`。
- 主導方核對（2026-11-26）：`crates/sync-core/src/lib.rs`（`21fef5d8adf5`）審查期間未變；已讀審查方 `probes.txt`：`R3_JOURNAL_FAULT … remote_delta=1 journal=Failed pending=0`、`reopened_recover_count=0`。程式上確認兩處 `finish_op(op, OpState::Unknown, …)?` 的 `?` 會讓 journal 錯誤繞過 `PublishUnknown`，外層改記 `Failed`。
- 主導方未重跑審查方副本。

## 逐項評估

| # | 報告項目 | 評估 | 嚴重度 | 理由 |
|---|---|---|---|---|
| R1／D16 | 可關閉；審查方另補驗中間代由撤銷者簽署、journal 重建、跨專案重放三種情境皆拒絕 | 採納 | — | 與 D16 意圖一致。 |
| R2 | 可關閉；另補驗新增復原收件者與 Behind 時集合不同仍拒絕 | 採納 | — | — |
| R3 殘留 | 「記為 Unknown」本身寫入失敗時，錯誤繞過 `PublishUnknown`，外層改記 `Failed`，失去查證資格 | **採納** | 中 | 已以合成 trigger 重現。屬錯誤處理契約缺口，正常環境不一定發生；標準修法、無取捨，依工作流逕修。 |
| 其他界線 | 遠端分支消失時 recover 回報 Unknown 但不改寫 journal 狀態；keystore 舊檔相容只驗 serde 解碼 | 採納為已知限制 | — | 前者仍在未定案清單、可再次查證，不另修。 |
| 宣稱用語 | r1 resolution「任何確認失敗記 Unknown」需限縮或修正後才能全稱 | 採納 | — | 本輪修正後成立；見下。 |

- 異議：無。需老爺裁決：無。

## 修正與證據

- `crates/sync-core/src/lib.rs`：新增 `mark_unknown(op, detail) -> SyncError`。盡力把操作記為 `Unknown`，**不論寫入是否成功都回傳 `PublishUnknown`**；寫入失敗時把 journal 錯誤附在 detail，操作停在已持久化的 `publishing`（含 planned commit）。推送後確認失敗、推送結果未知兩處都改用它，不再以 `?` 中途返回。外層 `push` 對 `PublishUnknown` 不寫終態（既有行為）。
- `crates/sync-core/Cargo.toml`：dev-dependency 加入 `rusqlite`（只供測試注入）。
- 測試 `core_r3_unknown_write_failure_keeps_operation_recoverable`：以合成資料庫上的 trigger 只讓「改為 unknown」失敗；斷言回傳 `PublishUnknown` 且 detail 含注入錯誤、遠端確實多 1 個 commit、操作仍在未定案清單且為 `Publishing`、移除 trigger 後 recover 查證為 `Succeeded`、遠端 commit 數不變。
- 既有回歸 `core_r3_readback_failure_after_publish_stays_recoverable`、`core_r3_recover_keeps_unknown_when_storage_branch_missing` 維持通過。
- 驗證：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **101 通過、0 失敗**。
- 突變：讓 `mark_unknown` 在寫入失敗時改回傳 journal 錯誤（舊行為）→ 新測試失敗；還原後全綠。
- 至此 r1 resolution 中「推送成功後任何確認失敗記 Unknown、保留查證資格」的宣稱，涵蓋 journal 寫入失敗的情況。

## 裁決

- R1、R2、R3（含殘留項）關閉。M1 步驟 5–7 審查結案。
- 不再送 r3：殘留項為中風險、修法局部，有回歸測試與突變證據。老爺若要再審可另行交辦。

## 下一步

- 出步驟 5–7 的 commit 預覽，待老爺確認。
- 之後進 M1 步驟 8（驗收測試補齊：A10／S05 密文流程、A11 跨行程鎖、G03、G06、G07 等）。
