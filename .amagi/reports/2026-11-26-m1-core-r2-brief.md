---
type: review-brief
project: amagi-sync
topic: m1-core
round: r2
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 同步核心複審交辦單（r2）

請獨立複審 r1 必要修正 R1–R3 的結果，適用 Codex／Claude；**只審不改受審成果**，允許寫入指定報告檔。本輪只補差異，r1 已判讀可信的項目不必重審。

## 前輪文件

- r1 交辦單：`.amagi/reports/2026-11-26-m1-core-r1-brief.md`
- r1 報告：`.amagi/reports/2026-11-26-m1-core-r1-review.md`
- r1 評估、裁決與修正證據：`.amagi/reports/2026-11-26-m1-core-r1-resolution.md`（「R1 的取捨」「修正與證據」兩節）
- 新增決策：`DECISIONS.md` D16

## 目的與驗收

依 r1 報告各項「方向」「驗收」：

- **R1**（老爺裁決方案 A，D16）：已撤銷裝置的簽章，只有在 manifest digest 等於本機 journal 已持久化的信任點時承認，可據以輪替；本機未接受過的版本一律拒絕（`RevokedSigner`），工作區不動；撤銷後以被撤銷者金鑰發布的新內容仍被拒。
- **R2**：不製造新 commit 即完成加入／撤銷／新增復原收件者的 checkpoint；專案 commit 不變、只有 storage generation 前進；集合不變時仍 no-op。
- **R3**：推送成功後確認失敗不得記為 `Failed`；重開後 recover 可查證；已被合法後繼發布取代時仍能認出原發布已落地；確認本身不重新發布。真正被拒或計畫失敗仍為 `Failed`。

## Repo／版本／比較範圍

- 位置：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`，HEAD `aec08e4`；受審內容仍未提交。
- **差異基準**：您的 r1 隔離副本 `D:\projects\agent\Amagi Sync\.review-m1-core-r1`，或 r1 交辦單的雜湊表。
- 目前檔案（取得時間 2026-11-26 16:48；SHA-256 前 12 碼）。接手時若不同請先回報：

| 檔案 | 大小 | SHA-256 | 相對 r1 |
|---|---|---|---|
| `Cargo.toml` | 507 | `c8d44ee44b99` | 未變 |
| `Cargo.lock` | 49606 | `451c666a8a4d` | 未變 |
| `DECISIONS.md` | 11324 | `07ec313e778e` | 變更（新增 D16） |
| `crates/crypto/src/lib.rs` | 1460 | `4c2966d4fe1f` | 未變 |
| `crates/crypto/src/manifest.rs` | 11734 | `d9a08d712fe2` | 未變 |
| `crates/crypto/tests/crypto.rs` | 16194 | `509378de737e` | 未變 |
| `crates/storage-git/src/lib.rs` | 22186 | `365cab9a0118` | 未變 |
| `crates/storage-git/tests/storage.rs` | 21337 | `1f13490f5259` | 未變 |
| `crates/cli/Cargo.toml` | 835 | `d9f548398220` | 未變 |
| `crates/cli/src/app.rs` | 26818 | `f79d1c9edc6e` | 變更（載入與顯示 `revoked`） |
| `crates/cli/src/main.rs` | 1047 | `0b8b38892465` | 未變 |
| `crates/cli/tests/cli.rs` | 11116 | `c5b5a45a0d25` | 未變 |
| `crates/keystore/Cargo.toml` | 929 | `f9d5c5d26fcc` | 未變 |
| `crates/keystore/src/dpapi.rs` | 4063 | `923277fbd18d` | 未變 |
| `crates/keystore/src/lib.rs` | 7731 | `7d14d154d5c7` | 變更（R1：`revoked`） |
| `crates/keystore/tests/keystore.rs` | 5461 | `2b05e0226082` | 變更（R1 測試） |
| `crates/sync-core/Cargo.toml` | 597 | `a8fa226821fd` | 未變 |
| `crates/sync-core/src/lib.rs` | 41197 | `21fef5d8adf5` | 變更（R1、R2、R3） |
| `crates/sync-core/src/repo.rs` | 12064 | `aee7b8f4fbf0` | 未變 |
| `crates/sync-core/tests/common/mod.rs` | 12135 | `3f42f1bb1c1a` | 未變 |
| `crates/sync-core/tests/sync.rs` | 40588 | `f747b1e5fbfa` | 變更（6 項回歸測試） |

- `.amagi/` 軌跡與審查檔不在受審範圍；`poc/` 未變。

## 必要背景

- 硬性限制與已裁決事項同 r1；新增 **D16**（老爺 2026-11-26 選方案 A，未採方案 B「撤銷前簽章一律接受」與方案 C「撤銷前強制輪替」）。
- 可討論的設計選擇：
  - `TrustConfig.revoked` 以 `serde(default)` 相容舊檔；復原金鑰撤銷時直接移除，不進 `revoked`；已撤銷者不得以同一 device_id 重新加入。
  - `confirm_published` 以「遠端歷史包含我方 commit」確認，不要求遠端恰等於本機 tip。
  - `recover`：從未記 planned commit 視為確定未發布（`Failed`）；遠端分支消失時維持 `Unknown`、不定案。
  - R2 的 checkpoint 與一般 checkpoint 相同路徑：完整 bundle、generation + 1、保留 `previous_manifest_digest`。

## 完成宣稱與證據

- 修正明細與對應測試：r1 resolution「修正與證據」表。
- 主導方實跑（2026-11-26）：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **100 通過、0 失敗**（r1 時 94）。
- 主導方陳述、未留輸出檔：突變 5 項皆被抓到（其中一項首次寫法造成編譯失敗，改寫後才抓到）。
- 未做：r1 已列的未測項不變。

## 審查重點

1. **R1／D16 是否正確且未擴大信任**：已撤銷簽章的放行條件是否只限「digest 等於 journal 信任點」；`verify_chain` 中間版本、`plan` 讀上一代、Fetch 讀最新三處是否一致；有無途徑讓被撤銷者的新內容被接受（例如信任點尚未記錄、journal 被重建、同 digest 重放到別的專案）；keystore 的 `revoked` 遷移與「不得重新加入」語意。
2. **R2**：`recipients_changed` 的比較基準（最後一個物件的收件者）在各種 manifest 狀態下是否正確；Equal 時發布 checkpoint 會不會在不該發布時發布（例如 Behind 被誤判）；與 R1 輪替的互動。
3. **R3**：推送成功後各失敗點的 journal 狀態；`confirm_published` 會不會把別人的發布誤認為我方；`recover` 三種分支的判斷。
4. **有無新引入的問題**；新測試是否只用合成資料、未連外。
5. **文件一致性**：D16 與 r1 resolution 的宣稱是否與程式和測試相符。

原案與替代案對等；純偏好與低收益細節省略，不以發現數為目標。

## 報告

- 路徑（本機絕對）：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-core-r2-review.md`
- frontmatter：`type: review`
- Vault 相對路徑：無（本專案審查檔放在 repo `.amagi/reports/`）。

回報內容：R1–R3 是否關閉、仍需修正的項目（位置／影響／證據／方向）、驗證限制；請註明實際執行的指令與僅靜態閱讀的部分。

## 接手

主導方讀報告後逐項評估，裁決與修正證據寫入 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-core-r2-resolution.md`，附下一步。
