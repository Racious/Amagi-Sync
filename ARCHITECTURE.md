# Amagi Sync — 架構（M0 驗證後版本）

> 狀態：M0 技術可行性驗證完成（2026-11-25）。本文件描述「POC 已實測可行」的資料流與模組邊界，
> 以及 M1 預計的 crate 切分。尚未實作的部分一律標註「未實作」。正式產品尚無任何程式碼。

## 1. 兩層 Git，嚴格分離

| 層 | 內容 | 誰操作 | Amagi 寫入範圍 |
|---|---|---|---|
| 專案 repo | 使用者的原始碼與歷史 | 使用者（SourceTree／原生 Git） | 僅 `refs/remotes/amagi/<branch>`、`refs/amagi/safety/<branch>`；Pull 時在條件成立下 `merge --ff-only` |
| storage repo | `projects/<uuid>/manifest.age`、`projects/<uuid>/objects/<id>.age` | 只有 Amagi | 以 plumbing 建 commit，non-force push |

- 專案 commit SHA 永不因同步而改變；storage commit SHA 與專案 SHA 無關。
- 不讀寫專案 repo 的 `origin`／`upstream`／config／hooks。

## 2. 資料流（POC 已實測）

### Push
1. `ls-remote` + `fetch`（無 `+`）取得 storage 最新 head 到本機 bare 鏡像。
2. 解密 manifest → 驗 Ed25519 簽章（pin 住的裝置公鑰）→ 檢查 `project_id`、`schema_version`、generation 不倒退。
3. 把已發布版本帶進專案 repo 的隔離 ref，以 `merge-base` 與 `rev-list --left-right --count` 判定狀態。
4. 僅 **ahead**（或首次發布）繼續；equal → 無事可做；behind／diverged／unrelated → 拒絕。
5. 建 bundle：首次 `git bundle create <f> refs/heads/<branch>`；之後 `git bundle create <f> <已發布SHA>..refs/heads/<branch>`。
6. 解析 bundle 標頭，確認只含 allowlist ref、prerequisites 全在已發布歷史內。
7. age 加密 bundle → 新 manifest（generation+1、前一版 digest、物件 digest）→ 簽章 → age 加密。
8. 在鏡像內以暫時 index + `hash-object`／`update-index --cacheinfo`／`write-tree`／`commit-tree` 組出**一個** commit（物件 + manifest），並檢查 tree 內所有路徑符合 allowlist。
9. `git push <url> <commit>:refs/heads/main`（non-force）。被拒 → 回到步驟 1 重新計畫（上限 3 次），不合併 manifest。
10. 成功後再 fetch 讀回：確認我方 commit 在遠端歷史內、manifest 可讀，才視為已同步。

### Fetch／Pull
1. 同 Push 步驟 1–2。
2. 依 manifest 物件鏈逐一處理本機缺少的版本：比對密文 SHA-256 → age 解密 → 比對明文 SHA-256 與長度 → `git bundle verify` → `git fetch <bundle> refs/heads/<b>:refs/remotes/amagi/<b>`（無 `+`）。
3. Fetch 到此為止，不碰工作區。
4. Pull 另外要求：目前分支 = 選定分支、`status --porcelain` 為空、關係為 behind → 先寫安全 ref，再 `git merge --ff-only`。其餘狀態只回報。

## 3. 並行與原子性

- 原子發布單位 = 一個 storage commit（密文物件與 manifest 同進同退）。
- 競態防護完全依賴 Git 的 ref compare-and-swap：non-force push 在遠端已前進時被拒。
- 失敗的發布只在本機鏡像留下無人引用的物件，不需要 reset／clean。
- 未實作：同一台裝置上 UI 與 CLI 的互斥鎖、operation journal、回應遺失後以 `operation_id` 查詢。

## 4. 信任模型

- 機密性：age X25519，recipients = 已核准裝置（未來加上離線復原金鑰）。
- 完整性與來源：manifest 由發布裝置的 Ed25519 金鑰簽章；接收端只信任 pin 住的公鑰。物件完整性由 manifest 內的 digest 傳遞。
- age 本身不驗證發件者，所以**不能只靠 age**——任何知道公鑰的人都能產生合法密文（POC 的偽造案例即為此情境）。
- 未實作：裝置配對與指紋核對流程、金鑰落地保存（DPAPI／credential store）、撤銷的傳播、manifest 鏈逐代驗證、新裝置的可信 checkpoint。

## 5. 模組切分（M1 規劃，尚未建立）

| crate | 職責 | POC 對應 |
|---|---|---|
| `git-adapter` | 固定路徑的 Git 執行、argv、環境隔離、輸出解析 | `poc/src/gitx.rs` |
| `crypto` | age 加解密、manifest 簽章與驗證、digest | `poc/src/crypto.rs` |
| `storage-git` | `StorageProvider` 的 Git 實作：fetch head、讀 blob、原子發布 | `poc/src/sync.rs` 的 storage 段 |
| `sync-core` | 狀態判定、push／fetch／pull 計畫與執行；不依賴 UI | `poc/src/sync.rs` 其餘 |
| `policy` | 專案授權、branch allowlist、未支援狀態檢查 | 未實作 |
| `journal` | SQLite：路徑對應、快取、操作紀錄、鎖 | 未實作 |
| `cli` | `amagi-sync status/push/pull/fetch/history`，JSON 輸出 | 未實作 |
| `app-ui` | Tauri 2 + Vue 3（M2） | 未實作；原型見 `docs/prototypes/` |

`StorageProvider` 需提供的語意（由 POC 歸納）：讀取目前 head 識別、讀取 head 下指定路徑的位元組、
「以某 head 為前提」原子發布一組檔案並在前提不成立時明確拒絕。

## 6. 假設

1. 單一使用者、多裝置；同一專案的同一分支通常只有一台裝置在前進。
2. 專案為完整（非 shallow／partial）的 SHA-1 repo，無 LFS、無 submodule。
3. storage 遠端對 non-force push 的拒絕語意與本機 bare repo 相同（GitHub 上**尚未實測**）。
4. 所有已核准裝置的公鑰透過可信管道交換（POC 以記憶體內直接交換代替）。
5. bundle 大小遠低於 GitHub 單檔上限（POC 的 bundle 僅數百 B 到數 KB，未驗證大檔行為）。

## 7. 未解風險

見 `TASKS.md`「已知限制與未解風險」與 `DECISIONS.md`「待老爺決策」。
