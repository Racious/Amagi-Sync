---
type: review-resolution
project: amagi-sync
topic: m1-base
round: r2
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 基礎層 r2 評估與裁決

## 核對

- 報告：`.amagi/reports/2026-11-26-m1-base-r2-review.md`。所審 24 檔雜湊與交辦單相符；審查方另建隔離副本 `D:\projects\agent\Amagi Sync\.review-m1-base-r2`。
- 主導方核對（2026-11-26）：
  - `crates/git-adapter/src/redact.rs`（`0e745b5bd7a4`）、`crates/journal/src/lib.rs`（`0f8b282916a9`）在審查期間未被改動。
  - 已讀審查方 `probes.txt`：`SCP_QUERY validation_rejects=true argv_leaks=true persisted_detail_leaks=true`。程式上確認舊版 `redact_urls` 只處理含 `://` 的 token。
- 主導方未重跑審查方副本。

## 逐項評估

| # | 報告項目 | 評估 | 嚴重度 | 理由 |
|---|---|---|---|---|
| R1 | 兩階段發布、journal 接合、持久化失敗順序、防呆與重推 | 採納「可關閉」 | — | 與主導方的實作意圖一致。審查方提醒的界線也採納：`StalePrepared` 防呆不是鏡像身份的密碼學綁定；另一鏡像若剛好有同一 commit 仍可通過——此時推送的是同一份內容，不會造成錯誤發布。測試名稱不擴稱為鏡像身份驗證。 |
| R2 | 註冊與 `GitStorage::open` 的輸入驗證 | 採納「修正達成」 | — | — |
| R2-a | scp／無 scheme 形式的 query／fragment 未被遮罩，token 可進 journal detail | **採納** | 中 | 已重現且屬防禦縱深缺口；正常註冊路徑已擋，影響面小於 r1 的 R2。標準修法、無實質取捨，依工作流逕修並攤開評估。 |
| O1–O5 | 皆達成 | 採納 | — | 審查方補充的界線（整段 2000 字元為行前檢查、未注入物件庫損毀）採納為已知限制，不需修正。 |
| URL 邊界補充 | `%3F`／`%23` 不等同分隔、含空格的本機路徑被拒 | 採納 | — | 含空格的本機 remote 路徑被拒是目前明訂的嚴格政策；若日後需要支援，另行決定。 |

- 異議：無。
- 需老爺裁決：無（R2-a 為中風險、標準修法）。

## 修正與證據（R2-a）

- `crates/git-adapter/src/redact.rs`：`redact_urls` 改為以空白與引號切出 token 逐一處理（新增 `redact_token`）：
  - 含 `://`：同前，遮 userinfo 與 query／fragment。
  - 不含 `://` 但含 `:`、`/`、`\`、`@`（scp 形式、Windows 或 POSIX 路徑）：遮 `?`／`#` 之後的內容。
  - 其他一般文字（如 `what?`、`issue #12`）不動。
- 輸入驗證 `validate_remote_url` 未放寬。
- 測試：
  - 單元 `masks_query_and_fragment_without_scheme`：scp query、scp fragment、Windows 路徑、POSIX 路徑四種，經 `redact_arg` 與 `redact_text` 皆不含原 token；一般文字不受影響。
  - 整合 `op_detail_scp_query_token_is_redacted`：`finish_op` 存入的 detail 讀回不含 token；同一字串註冊仍被拒、不留資料列。
- 驗證（主導方實跑）：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **65 通過、0 失敗**（r2 審查時 63）。
- 突變檢查（腳本暫改、必定還原、確認無殘留）：拿掉「無 scheme token 的遮罩分支」→ 上述兩個新測試皆失敗；還原後全綠。

## 裁決

- R1、R2（含 R2-a）、O1–O5 關閉。基礎層（M1 步驟 1–4）審查結案。
- 不再送 r3：R2-a 為中風險、修法局部且有測試與突變證據。若老爺希望再審，可另行交辦。

## 下一步

- 出基礎層 commit 預覽，待老爺確認。
- 之後進入 M1 步驟 5 同步核心；r1 resolution 的 A1–A11 為步驟 5／6 驗收條件。
