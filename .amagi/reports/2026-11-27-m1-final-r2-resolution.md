---
type: review-resolution
project: amagi-sync
topic: m1-final
round: r2
date: 2026-11-27
lead: Claude（天城）
review: .amagi/reports/2026-11-27-m1-final-r2-review.md
---

# Amagi Sync M1 總審 r2：主導方評估與修正

## 版本核對

- 報告審查版本與 r2 交辦單四檔雜湊一致（報告「版本與範圍」表）；主導方讀報告時受審檔未再變動。

## 逐項評估

| 項目 | 裁決 | 嚴重度 | 理由 |
|---|---|---|---|
| R2-1 F1 的 pack 後備未檢查 alternates | **採納** | 中 | 審查方以標準 `git clone --shared` 借用 partial repo 物件庫重現：preflight 無判定，直到 `bundle create` 才以一般 Git 錯誤失敗。違反 G09「前置明確拒絕」。主導方也同意審查方的方向：由 Git 列出實際物件庫，不自行遍歷 alternates。屬標準修法、無取捨，逕修。 |
| R2-2 G05 staged 案例無法證明 index 內容保留 | **採納** | 中 | `status --porcelain` 相同不代表 blob 相同；審查方的「改寫 staged 內容」突變在原測試下存活。附帶指出 `cat-file -e staged.txt` 把檔名當 object expression，也一併修正。測試缺口，標準修法，逕修。 |
| r1 R1／G10／T03／T05 關閉、F1 布林解析與 linked worktree 判定 | 同意 | — | 無需動作。 |
| 審查方附註：malformed boolean 時 helper 忽略 config 非零狀態 | 同意不另列 | — | 審查方實測後續 `git status` 仍會失敗並拒絕；維持現狀。 |

## 修正

### R2-1（`crates/sync-core/src/repo.rs`）

- 新增 `object_dirs`：自身 `objects` 目錄，加上 `git -c core.quotepath=false count-objects -v` 輸出的每一行 `alternate:`。巢狀 alternates、循環與重複都由 Git 解析，本程式不自行遍歷；相對路徑以自身物件目錄為基準。
- 新增 `unquote_c_style`：`core.quotepath=false` 下，路徑仍可能因 `"`、`\`、控制字元而被加引號。依 Git 的 C-style 規則解開；格式不符或解出非 UTF-8 一律報錯（fail closed，preflight 失敗、不同步）。附單元測試。
- `is_partial_clone` 的 pack 後備改為逐一檢查上述所有物件庫的 `pack/*.promisor`。
- 事前探測（暫存目錄、已刪除）：Git 2.45.1 的 `count-objects -v` 預設把非 ASCII 路徑以八進位引號輸出；加 `core.quotepath=false` 後為原樣 UTF-8。

### R2-2（`crates/sync-core/tests/coverage.rs` `g05_staged_*`）

- 拒絕 Push、`--allow-dirty` Push、Pull 拒絕三個時點前後，皆比對 `ls-files --stage`（mode／blob OID／stage）、`status --porcelain`、相關工作檔位元組。依審查方建議，不比對 index 原始位元組。
- 「已發布 commit 不含 staged 檔」改為檢查 `<c3>:staged.txt`。

### G09 測試擴充

- partial repo 目錄改名為含空白與中文的 `partial 空格`，讓 alternates 路徑經過引號處理。
- 新增 shared clone 借用 partial 物件庫的案例：fixture 斷言 alternates 檔存在、本身無 promisor 設定，Push 須回 `Unsupported(partial)`、遠端不變。
- 新增對照案例：shared clone 借用完整 repo 的物件庫，須能正常首次發布（不誤擋 alternates 本身）。

## 驗證（主導方實跑，2026-11-27）

- `cargo test --workspace` **116 通過、0 失敗**（115＋`unquote_c_style_paths` 單元測試）；之後把單元測試模組移到檔尾（clippy `items_after_test_module`，只搬位置、未改邏輯），重跑 `cargo fmt --all -- --check` 通過、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告、`cargo test -p amagi-sync-core --lib` 1 通過。
- 突變檢查（暫改產品碼、測完還原，`git diff --stat crates/sync-core/src` 確認只剩修正）：

| 突變 | 目標測試 | 結果 |
|---|---|---|
| `object_dirs` 忽略 `alternate:` 行（等同 r2 受審版本的行為） | `g09_partial_*` | 被抓到 |
| `push(true)` 時改寫 `staged.txt` 並重新 `git add`（重演審查方突變） | `g05_staged_*` | 被抓到（「發布後 index 須不變」） |

- 突變輸出未另存檔。

## 驗收統計

- 不變：PASS 18、部分 9、NOT RUN：S09、T07、U01–U06。G05、G09 列的範圍說明已更新為實際測試內容。

## 剩餘限制（如實揭露，不在本輪處理）

- alternates 多層、循環、特殊權限只靠 Git 自身解析，未另以測試覆蓋；不同 Git 版本的 `count-objects -v` 輸出格式未驗證（M1 已裁決下限 2.45.0，D14）。
- cherry-pick／revert／bisect、傳輸途中斷線、真實 90 MiB／磁碟不足、GitHub、SourceTree、兩台 Windows 仍未測。

## 下一步

- 本輪修正皆為審查方指明方向的標準修法，新增程式碼都有突變驗證。天城判斷**不需 r3**，M1 總審可結案；老爺若希望 R2-1 的 alternates 解析再經獨立確認，可再送 r3（範圍只限 `object_dirs`／`unquote_c_style`）。
- 下一步是 commit 預覽，納入步驟 8 與總審 r1、r2 的全部成果。之後依序是 M1 步驟 9（真實 GitHub，需老爺提供測試 repo）、步驟 10（SourceTree 實機）。
