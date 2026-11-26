---
type: review-brief
project: amagi-sync
topic: m1-core
round: r1
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 同步核心審查交辦單（r1）

請獨立審查 M1 步驟 5–7 的實作，適用 Codex／Claude；**只審不改受審成果**，允許寫入指定報告檔。

## 目的與驗收

- 計畫見 `.amagi/workflow-state.md`「工作線：M1 CLI 同步引擎」的步驟清單；本輪範圍：
  5. `sync-core`：前置檢查、Status／Fetch／Pull／Push、manifest 鏈逐代驗證（S04）、重新計畫、回應遺失查詢（T04）、中斷恢復（T03）、新裝置還原。
  6. 裝置金鑰：DPAPI 保存、配對與指紋、撤銷、離線復原金鑰。
  7. `cli`：指令、JSON 輸出、標準化 exit code、無互動時安全失敗。
- 主要判準：**同步核心是否會在任何路徑上破壞資料完整性**——改寫或遺失使用者的 commit、覆蓋工作區、把舊版本發布成新版、接受未授權或被竄改的內容、洩漏金鑰或明文。
- 前一輪基礎層審查留下的 A1–A11（`.amagi/reports/2026-11-26-m1-base-r1-resolution.md`）列為本輪驗收條件，處理方式見下方「完成宣稱」。

## Repo／版本／比較範圍

- 位置：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`，HEAD `aec08e4`（基礎層，已推送）。
- **受審內容尚未提交**：`aec08e4` 至目前工作目錄，含未追蹤的 `crates/cli/`、`crates/keystore/`、`crates/sync-core/`。可用 `git diff aec08e4 -- <檔案>` 看已追蹤檔的差異。
- 受審檔案（取得時間 2026-11-26 16:20；SHA-256 前 12 碼）。接手時若不同請先回報：

| 檔案 | 大小 | SHA-256 |
|---|---|---|
| `Cargo.toml` | 507 | `c8d44ee44b99` |
| `Cargo.lock` | 49606 | `451c666a8a4d` |
| `DECISIONS.md` | 10057 | `2e47410c9137` |
| `crates/crypto/src/lib.rs` | 1460 | `4c2966d4fe1f` |
| `crates/crypto/src/manifest.rs` | 11734 | `d9a08d712fe2` |
| `crates/crypto/tests/crypto.rs` | 16194 | `509378de737e` |
| `crates/storage-git/src/lib.rs` | 22186 | `365cab9a0118` |
| `crates/storage-git/tests/storage.rs` | 21337 | `1f13490f5259` |
| `crates/sync-core/Cargo.toml` | 597 | `a8fa226821fd` |
| `crates/sync-core/src/lib.rs` | 37423 | `9589f443f94c` |
| `crates/sync-core/src/repo.rs` | 12064 | `aee7b8f4fbf0` |
| `crates/sync-core/tests/common/mod.rs` | 12135 | `3f42f1bb1c1a` |
| `crates/sync-core/tests/sync.rs` | 31546 | `5b2949173dc3` |
| `crates/keystore/Cargo.toml` | 929 | `f9d5c5d26fcc` |
| `crates/keystore/src/dpapi.rs` | 4063 | `923277fbd18d` |
| `crates/keystore/src/lib.rs` | 7174 | `82b31dc66ec4` |
| `crates/keystore/tests/keystore.rs` | 5183 | `387d2e4437fd` |
| `crates/cli/Cargo.toml` | 835 | `d9f548398220` |
| `crates/cli/src/main.rs` | 1047 | `0b8b38892465` |
| `crates/cli/src/app.rs` | 26748 | `b831b92687f8` |
| `crates/cli/tests/cli.rs` | 11116 | `c5b5a45a0d25` |

- `.amagi/` 軌跡與審查檔不在受審範圍；`poc/` 未變。

## 必要背景

- 硬性限制同前（合成資料、不連 GitHub、不用破壞性 Git 指令、argv、金鑰／token／原始碼不入明文 storage 或 log、不得假造測試結果）。
- 已裁決：D03、D11–D14（見 `DECISIONS.md`）；**D15（老爺 2026-11-26）**：Pull 快轉不執行使用者 Git hook。
- 範圍限制（已知、非缺陷）：M1 每專案一個分支、每裝置一個保管庫；新裝置首次信任為 TOFU（D13 的可信 checkpoint 指紋未實作）；CLI 尚無「以復原金鑰還原」的指令（引擎已支援）；不寫 log 檔。
- 可討論的設計選擇：
  - checkpoint 觸發條件：首次發布，或可信裝置集合（含復原金鑰）與上一個物件的收件者不同（`sync-core/src/lib.rs` `plan`）。
  - 復原金鑰只作收件者、不是簽章者；以它建立的 Engine 只能讀取與還原。
  - `keystore` 是唯一含 `unsafe` 的 crate（不沿用 workspace 的 `forbid`，改 crate 層 `deny`＋僅 `dpapi.rs` 模組 `allow`），每個 unsafe 區塊附 SAFETY 說明。未使用 Windows 認證管理員。
  - 可信清單只含公鑰，仍以 DPAPI 加密（防改寫）。
  - CLI `restore` 會先登記專案再還原；還原失敗時登記保留。

## 完成宣稱與證據

- 軌跡：`.amagi/workflow-state.md`「步驟結果」步驟 5、6、7 與 D15 裁決。
- 主導方實跑（2026-11-26，Windows 11、rustc／cargo 1.95.0、Git 2.45.1.windows.1）：
  - `cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` **94 通過、0 失敗**；`cargo build --release -p amagi-sync-cli` 成功。
  - sync-core 雙裝置整合 19 項、keystore 5 項、CLI 端到端 4 項（CLI 以 Inherit 設定實際讀取老爺的全域 Git 設定）。
- 主導方陳述、未留輸出檔：突變檢查共 23 項——同步核心 15 項中 13 項首輪被抓到；2 項未被抓到：「storage 分支消失」已補測試後抓到；「同代不同 digest」因 journal 層亦拒絕而屬雙層防線，保留。步驟 6 四項、`--git-dir` 一項皆被抓到。
- 實測發現：`safe.bareRepository=explicit` 使保管庫鏡像操作失敗，已改為 `--git-dir` 並補回歸測試（詳見軌跡步驟 7）。
- A1–A11 處理：A1（停用 hook／fsmonitor，D15）、A2（`init` 固定並顯示 Git 路徑）、A3（不寫 log 檔）、A4（解密只寫隔離暫存）、A5（比對 bundle 標頭與 manifest）、A6（`VerifiedManifest` 欄位私有）、A7（`verify_chain` 走完整鏈、Engine 在 `SyncLock` 下）、A8（`recover` 清理）已處理；A9（金鑰暫存副本）為已知限制；A10（S05 以密文流程）、A11（跨行程鎖）留待步驟 8。
- **未測**：G08 missing prerequisite（正常流程無法以公開 API 製造）；bundle 標頭與 manifest 不符（需偽造合法簽章 bundle）；G03、G06 rename／刪檔、G07、G11、S07 crash、T03 真實中斷、T05 大檔、T08；真實 GitHub；SourceTree。

## 審查重點

1. **資料完整性**：Fetch 的驗證順序是否有任何路徑在驗證完成前就改動 ref 或工作區；Pull 的 fast-forward 條件與安全 ref；`restore_new` 的 staging → rename 能否覆蓋既有資料；Push 的重新計畫是否可能把舊版本發布成新版。
2. **信任與回滾**：`sync_storage_head`、`ensure_never_trusted`、`verify_chain` 三層的組合是否涵蓋 D11 與 S04 所有情境；TOFU 的界線是否在文件與輸出中如實揭露；checkpoint 與 `previous_manifest_digest` 鏈接是否一致。
3. **操作紀錄與恢復**：`push` 的 `begin_op` → `mark_publishing` → `publish_prepared` → `finish_op` 在各種失敗點的狀態是否正確；`recover` 的判斷是否可能誤判或重複發布。
4. **金鑰**：`dpapi.rs` 的 FFI 正確性（指標、長度、釋放、清零）；`KeyStore` 的原子寫入與不覆蓋；配對與撤銷的語意；復原金鑰的權限邊界。
5. **CLI**：exit code 與 JSON 是否一致可靠；無互動時是否一定安全失敗；路徑正規化（Windows `\\?\`、相對路徑）與專案查找有無誤配；鎖的範圍是否涵蓋所有變更狀態的指令。
6. **完成度稽核**：步驟 5–7 宣稱的內容是否都有實作與測試；有無計畫外變更；`DECISIONS.md` D15 與程式是否一致。

同時檢查宣稱完成卻缺證據之處；未證實不等於未實作。原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本及風險。純偏好與低收益細節省略，不以發現數為目標。

## 報告

- 路徑（本機絕對）：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-core-r1-review.md`
- frontmatter：`type: review`
- Vault 相對路徑：無（本專案審查檔放在 repo `.amagi/reports/`）。

回報內容：核心結論、必要修正（位置／影響／證據／方向）、值得比較的方案及驗證限制（有才列）；請註明實際執行的指令與僅靜態閱讀的部分。

## 接手

主導方讀報告後逐項評估，裁決與修正證據寫入 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-core-r1-resolution.md`，附下一步。
