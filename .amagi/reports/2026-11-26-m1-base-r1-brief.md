---
type: review-brief
project: amagi-sync
topic: m1-base
round: r1
date: 2026-11-26
lead: Claude（天城）
reviewer: Codex
---

# Amagi Sync M1 基礎層審查交辦單（r1）

請獨立審查 M1 步驟 1–4 的實作，適用 Codex／Claude；**只審不改受審成果**，允許寫入指定報告檔。

## 目的與驗收

- M1 計畫（老爺 2026-11-26 核可）見 `.amagi/workflow-state.md`「工作線：M1 CLI 同步引擎」的「步驟清單」。本輪範圍為步驟 1–4：
  1. workspace 與 `git-adapter`：固定可信 Git 路徑與最低版本、argv 執行、環境政策、log 遮罩。
  2. `crypto`：age 流式加解密、manifest v1 schema、Ed25519 簽章、digest、checkpoint 欄位（D12）。
  3. `storage-git`：`StorageProvider`、bare 鏡像、原子發布、路徑 allowlist、90 MiB 預檢、不依賴 fetch 無 `+` 的 ref 更新（風險 17）。
  4. `journal`：SQLite 專案註冊、**信任狀態持久化**（R1 後續，D11）、操作紀錄與 `operation_id`、同機互斥鎖。
- 這四層是步驟 5 同步核心的地基。請以「同步核心直接建在這上面是否安全」為主要判準。

## Repo／版本／比較範圍

- 位置：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`，HEAD `a0b534a`。
- **受審內容尚未提交**：比較範圍為 HEAD 至目前工作目錄，含未追蹤檔。`git status --short` 為：`M .amagi/workflow-state.md`、`M DECISIONS.md`、`?? .gitignore`、`?? Cargo.lock`、`?? Cargo.toml`、`?? crates/`。
- 受審檔案（取得時間 2026-11-26 14:16；大小為位元組，雜湊為 SHA-256 前 12 碼）。接手時若不同請先回報：

| 檔案 | 大小 | SHA-256 |
|---|---|---|
| `Cargo.toml` | 454 | `146571d2c517` |
| `Cargo.lock` | 45763 | `4c5b4e3eb0d7` |
| `.gitignore` | 9 | `306fd52e74fc` |
| `crates/git-adapter/Cargo.toml` | 367 | `84cc800fee4f` |
| `crates/git-adapter/src/lib.rs` | 9889 | `54920f5eeee8` |
| `crates/git-adapter/src/redact.rs` | 3780 | `e2bf7635f8f7` |
| `crates/git-adapter/src/refs.rs` | 3990 | `d85c34d6363d` |
| `crates/git-adapter/src/version.rs` | 2692 | `42636d44cada` |
| `crates/git-adapter/tests/env_isolation.rs` | 1862 | `f13e07ca44dc` |
| `crates/git-adapter/tests/run.rs` | 6560 | `2fd7b3b5a606` |
| `crates/crypto/Cargo.toml` | 632 | `41be47a509fe` |
| `crates/crypto/src/lib.rs` | 1445 | `3f7e3075e07c` |
| `crates/crypto/src/keys.rs` | 5116 | `c09aad32d45e` |
| `crates/crypto/src/manifest.rs` | 10573 | `f28a0a2a248e` |
| `crates/crypto/src/stream.rs` | 5600 | `986641fac803` |
| `crates/crypto/tests/crypto.rs` | 15685 | `e4d8d635038e` |
| `crates/storage-git/Cargo.toml` | 417 | `0ffb0515c250` |
| `crates/storage-git/src/lib.rs` | 17516 | `dd73838e63ac` |
| `crates/storage-git/src/path.rs` | 3405 | `236e0809476a` |
| `crates/storage-git/tests/storage.rs` | 14020 | `9d5a7a9e71c2` |
| `crates/journal/Cargo.toml` | 601 | `6da7ddd53991` |
| `crates/journal/src/lib.rs` | 21425 | `48b3e55f7597` |
| `crates/journal/src/lock.rs` | 1123 | `bfe43763fb7f` |
| `crates/journal/tests/journal.rs` | 8518 | `36a837afda2a` |
| `DECISIONS.md` | 9345 | `ac6f4eea6eb0` |

- `.amagi/workflow-state.md` 為軌跡檔，審查期間主導方可能追加內容，不列入受審範圍。
- `poc/` 未變更，不在範圍內（僅作對照參考）。

## 必要背景

- **硬性限制**（`AGENTS.md`、`PROJECT_PLAN.md`）：只用合成 repo 與測試金鑰；不對外 push、不連 GitHub；不用 `reset --hard`、`clean -fd`、force push、自動 stash；Git 以 argv 呼叫；金鑰、token、原始碼、專案名稱不得進入明文 storage 或 log；不得假造測試結果。
- **已裁決**：
  - D03：storage 本機端為 bare 鏡像＋plumbing。
  - D11：「從未發布」與「曾信任、現在缺失」分開處理；M1 必須以持久化信任狀態為準。
  - D12：manifest 只列最近一份完整 checkpoint 及其後增量；新增或撤銷裝置時強制發布新 checkpoint。
  - D13：新裝置由新 checkpoint 起還原，舊物件不重新加密。
  - D14：Git 最低版本 2.45.0。
- **可討論的設計選擇**（非需求，歡迎提出更佳方案）：
  - `ConfigPolicy::Inherit` 保留的 `GIT_*` 變數只有 `GIT_SSH`、`GIT_SSH_COMMAND`、`GIT_SSH_VARIANT`、`GIT_ASKPASS`。
  - storage 鏡像上的每次 Git 呼叫加 `-c core.hooksPath=<空目錄>`、`core.fsmonitor=false`、`commit.gpgSign=false`；專案 repo 尚未決定是否也停用 hook。
  - `StoragePath` allowlist 不允許任何公開說明檔（企劃允許「固定公開格式說明」，目前刻意不開）。
  - 單次發布上限 512 MiB 為天城自訂的保守值。
  - `fetch_head` 先 `ls-remote` 再 fetch 到一次性 ref；兩者之間遠端若前進，以 fetch 到的值為準。
  - `crypto` 內 `is_branch_ref` 與 `git-adapter` 的 `validate_branch_name` 規則重複一份（避免 crypto 相依 git-adapter）。

## 完成宣稱與證據

- 軌跡：`.amagi/workflow-state.md`「工作線：M1 CLI 同步引擎」→「步驟結果」步驟 0–4。
- 主導方實跑（天城，2026-11-26，Windows 11、rustc／cargo 1.95.0、Git 2.45.1.windows.1）：
  - `cargo fmt --all -- --check`：通過。
  - `cargo clippy --workspace --all-targets -- -D warnings`：0 警告。
  - `cargo test --workspace`：53 通過、0 失敗（git-adapter 單元 12＋整合 8；crypto 整合 13；storage-git 單元 2＋整合 9；journal 整合 9）。
  - 突變檢查（暫改程式、測完還原、還原後重跑全綠）：拿掉 `GIT_*` 清除、log 不遮罩 argv、manifest 簽章者一致性檢查、storage ancestry 驗證、storage tree allowlist 檢查、信任狀態回滾檢查、分叉檢查——對應測試皆失敗。
  - 一項突變**未**被測試抓到：拿掉解密後的「尾端多餘資料」檢查，測試仍通過（age 本身已拒絕尾端資料）。天城保留該檢查作冗餘防線。
- 僅為主導方陳述、未經獨立驗證：上述突變檢查的過程（未留存輸出檔）。
- **未做**（已記入軌跡）：
  - 與官方 age CLI 互通測試（需下載 age，待老爺同意）、`cargo audit`（未安裝）。
  - Inherit 模式未以測試驗證會讀到使用者設定。
  - 互斥鎖只測同行程兩個 handle，未測兩個獨立行程。
  - SQLite 與鏡像的檔案 ACL 未設定。
  - 真實 GitHub 的拒絕訊息格式與認證（M1 步驟 9）。

## 審查重點

1. **環境與注入**：`git-adapter` 清除 `GIT_*` 的方式是否足以防止呼叫端環境改變 repo 位置或注入設定；`Inherit` 模式在專案 repo 上的風險（hooks、fsmonitor、`core.sshCommand` 等）是否需要在步驟 5 前處理；`GitExe::discover` 的 PATH 搜尋是否有 Windows 特有的劫持路徑。
2. **遮罩完整性**：`redact.rs` 對 URL 帳密與授權標頭的遮罩有無漏洞；log 事件與 `GitError` 是否可能帶出 stdout、金鑰或 token。
3. **加密與 manifest**：`decrypt_stream` 的上限與錯誤處理是否會把未驗證明文交給呼叫端；`ManifestPayload::validate` 的不變式是否足以支撐步驟 5（尤其 checkpoint 與 target_refs 一致性）；`check_successor` 是否足以做 S04 逐代驗證；`DeviceSecret` 序列化有無留下未清零的祕密副本。
4. **storage 原子性與回滾**：`fetch_head` 的 ancestry＋CAS 流程、一次性 ref 清理、`check_tree` 的完整性；`publish` 的「被拒」與「結果未知」分類是否可靠（`--porcelain` 解析）；`versions_of` 用 `--first-parent` 是否會漏掉 manifest 版本。
5. **信任狀態持久化**：`record_trust` 的只前進規則與交易邊界；`set_storage_head` CAS；操作狀態機（started → publishing → succeeded／failed／unknown）能否支撐 T03、T04 的恢復；`SyncLock` 在 Windows 上的語意。
6. **完成度稽核**：步驟 1–4 宣稱的內容是否都有實作與測試；有無計畫外的變更；文件（`DECISIONS.md` D12–D14）是否與程式一致。

同時檢查宣稱完成卻缺證據之處；未證實不等於未實作。原案與替代案對等；有明確收益可提出更佳方案，簡述收益、成本及風險。純偏好與低收益細節省略，不以發現數為目標。

## 報告

- 路徑（本機絕對）：`D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-base-r1-review.md`
- frontmatter：`type: review`
- Vault 相對路徑：無。本專案審查檔依 Vault 交接活頁所記，放在 repo `.amagi/reports/`。

回報內容：核心結論、必要修正（位置／影響／證據／方向）、值得比較的方案及驗證限制（有才列）；請註明實際執行的指令與僅靜態閱讀的部分。

## 接手

主導方讀報告後逐項評估，裁決與修正證據寫入 `D:\projects\agent\Amagi Sync\amagi-sync\.amagi\reports\2026-11-26-m1-base-r1-resolution.md`，附下一步。
