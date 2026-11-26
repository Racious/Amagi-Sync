---
type: review-brief
project: amagi-sync
topic: m1-base
round: r2
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 基礎層複審交辦單（r2）

請獨立複審 r1 必要修正 R1、R2 及附帶修正 O1–O5 的結果，適用 Codex／Claude；**只審不改受審成果**，允許寫入指定報告檔。本輪只補差異，r1 已判讀可信的項目不必重審。

## 前輪文件

- r1 交辦單：`.amagi/reports/2026-11-26-m1-base-r1-brief.md`
- r1 報告：`.amagi/reports/2026-11-26-m1-base-r1-review.md`
- r1 評估、裁決與修正證據：`.amagi/reports/2026-11-26-m1-base-r1-resolution.md`（「修正與證據」一節）

## 目的與驗收

依 r1 報告的「方向」「驗收」：

- **R1**：發布改為兩階段，上層能在任何遠端副作用之前持久化 planned commit；持久化失敗時遠端不動；記了 publishing 之後模擬回應遺失或重開，可用原 planned commit 查明遠端結果，不重複發布。
- **R2**：帶 query／fragment token 的 URL 不得留下 storage row；輸入驗證錯誤、log 事件、`GitError`、持久化 detail 均不得含原 token；原有 userinfo／Authorization 遮罩測試持續通過。
- **O1–O5**：storage 歷史拒絕 merge、讀取端大小上限、crypto 分支規則補齊、遮罩單行上限、D14 標題更正。
- A1–A11 已列為步驟 5／6 驗收條件，本輪不處理，不必重提。

## Repo／版本／比較範圍

- 位置：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`，HEAD `a0b534a`；受審內容仍未提交。
- **差異基準**：審查方 r1 隔離副本 `D:\projects\agent\Amagi Sync\.review-m1-base-r1`（若仍保有，可直接 `git diff --no-index` 比對）；或以 r1 交辦單的檔案雜湊表為基準。
- 目前檔案（取得時間 2026-11-26 14:50；SHA-256 前 12 碼）。接手時若不同請先回報：

| 檔案 | 大小 | SHA-256 | 相對 r1 |
|---|---|---|---|
| `Cargo.toml` | 454 | `146571d2c517` | 未變 |
| `Cargo.lock` | 45781 | `ee3cd1bb3b47` | 變更（storage-git 新增 dev 相依 journal） |
| `crates/crypto/Cargo.toml` | 632 | `41be47a509fe` | 未變 |
| `crates/crypto/src/keys.rs` | 5116 | `c09aad32d45e` | 未變 |
| `crates/crypto/src/lib.rs` | 1445 | `3f7e3075e07c` | 未變 |
| `crates/crypto/src/manifest.rs` | 10631 | `3234408a0946` | 變更（O3） |
| `crates/crypto/src/stream.rs` | 5600 | `986641fac803` | 未變 |
| `crates/crypto/tests/crypto.rs` | 16183 | `98bc900209ea` | 變更（O3 測試） |
| `crates/git-adapter/Cargo.toml` | 367 | `84cc800fee4f` | 未變 |
| `crates/git-adapter/src/lib.rs` | 9920 | `80327f515fae` | 變更（匯出 `validate_remote_url`、`UrlError`） |
| `crates/git-adapter/src/redact.rs` | 8487 | `0e745b5bd7a4` | 變更（R2、O4） |
| `crates/git-adapter/src/refs.rs` | 3990 | `d85c34d6363d` | 未變 |
| `crates/git-adapter/src/version.rs` | 2692 | `42636d44cada` | 未變 |
| `crates/git-adapter/tests/env_isolation.rs` | 1862 | `f13e07ca44dc` | 未變 |
| `crates/git-adapter/tests/run.rs` | 7292 | `6e956f839e77` | 變更（R2 測試） |
| `crates/journal/Cargo.toml` | 601 | `6da7ddd53991` | 未變 |
| `crates/journal/src/lib.rs` | 21367 | `0f8b282916a9` | 變更（R2） |
| `crates/journal/src/lock.rs` | 1123 | `bfe43763fb7f` | 未變 |
| `crates/journal/tests/journal.rs` | 9221 | `bc7924176b50` | 變更（R2 測試） |
| `crates/storage-git/Cargo.toml` | 535 | `b58c4b1ee548` | 變更（dev 相依 journal） |
| `crates/storage-git/src/lib.rs` | 21018 | `94defe59ba96` | 變更（R1、R2、O1、O2） |
| `crates/storage-git/src/path.rs` | 3405 | `236e0809476a` | 未變 |
| `crates/storage-git/tests/storage.rs` | 20503 | `0fbcc3b70c2a` | 變更（R1、R2、O1、O2 測試） |
| `DECISIONS.md` | 9377 | `4c5acef1133f` | 變更（O5） |

- `.gitignore` 未變。`.amagi/` 下的軌跡檔與審查檔不在受審範圍；`poc/` 未變。

## 必要背景

- 硬性限制與已裁決事項同 r1 交辦單（合成資料、不連 GitHub、不用破壞性 Git 指令、argv、金鑰／token／原始碼不入明文 storage 或 log；D03、D11–D14）。
- 老爺 2026-11-26 裁決「依建議修正」：R1 採兩階段（`prepare`／`publish_prepared`），**不採**持久化回呼方案；R2 採「輸入驗證拒絕 query／fragment／帳密」＋「遮罩另作防禦」。
- 可討論的設計選擇：
  - `validate_remote_url` 對 `ssh://` 允許只有使用者名稱（如 `git@`），拒絕帶密碼；http(s) 拒絕任何 userinfo；scp 形式（`git@host:path`）因無 `://` 不檢查 userinfo。
  - `publish_prepared` 推送前的兩道防呆（commit 在本鏡像、parent 等於準備時的 base）互相涵蓋；`PreparedPublish` 欄位私有、無公開建構子。
  - 移除原本的一步式 `publish`，避免上層誤用；測試以 test-only trait 合成。

## 完成宣稱與證據

- 修正明細與對應測試：r1 resolution「修正與證據」表。
- 主導方實跑（2026-11-26，Windows 11、rustc／cargo 1.95.0、Git 2.45.1.windows.1）：`cargo fmt --all -- --check` 通過；`cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test --workspace` 63 通過、0 失敗（r1 時 53）。
- 主導方陳述、未留輸出檔：突變檢查——拿掉 query 遮罩、註冊時 URL 驗證、merge 拒絕、讀取大小上限、crypto 的 `HEAD` 排除，對應測試皆失敗；`publish_prepared` 兩道防呆單獨拿掉任一道測試仍通過、兩道同時拿掉才失敗。
- 未做：真實「網路中斷導致結果未知」的注入（R1 的回應遺失以「推送後不記錄結果、重開查證」模擬）；其餘同 r1 未做清單。

## 審查重點

1. **R1 是否真正關閉**：兩階段介面能否讓上層在任何遠端副作用前持久化；`prepare` 是否確實不碰遠端；`publish_prepared` 的防呆是否足夠、會不會誤擋合法重推；`journal_recovery_with_planned_commit` 是否真實涵蓋 r1 指出的崩潰窗口，有無仍可能重複發布的路徑。
2. **R2 是否真正關閉**：`validate_remote_url` 的規則有無漏洞（大小寫、編碼、scp 形式、Windows 路徑、`file://`）；所有存入或傳給 Git 的 URL 入口是否都經過驗證；遮罩的 query／fragment 處理有無遺漏格式。
3. **O1、O2**：merge 拒絕的範圍計算（首次為全歷史、之後為 `old..new`）是否正確；讀取大小檢查與實際讀取之間有無落差。
4. **有無新引入的問題**：介面改動是否破壞 r1 已確認的行為；新增測試是否以合成資料進行、未連外。
5. **文件一致性**：r1 resolution 的宣稱是否與程式和測試相符。

原案與替代案對等；純偏好與低收益細節省略，不以發現數為目標。

## 報告

- 路徑（本機絕對）：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-base-r2-review.md`
- frontmatter：`type: review`
- Vault 相對路徑：無（本專案審查檔放在 repo `.amagi/reports/`）。

回報內容：R1、R2 是否關閉、O1–O5 是否達成、仍需修正的項目（位置／影響／證據／方向）、驗證限制；請註明實際執行的指令與僅靜態閱讀的部分。

## 接手

主導方讀報告後逐項評估，裁決與修正證據寫入 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-base-r2-resolution.md`，附下一步。
