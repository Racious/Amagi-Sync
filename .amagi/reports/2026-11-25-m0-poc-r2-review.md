---
title: Amagi Sync M0 POC r2 獨立複審
type: review
date: 2026-11-26
reviewer: Codex desktop（互動式獨立複審）
project: amagi-sync
round: r2
---

# Amagi Sync M0 POC r2 獨立複審

## 結論

**r1 必要修正 R1 可在老爺已裁決的 POC 範圍內關閉；本輪沒有新增必要修正。**

- 修正後版本獨立重跑：71 個檢查點、失敗 0、exit 0；R1 群組 7／0。
- 同一份新測試搭配 r1 原版 `sync.rs`，確認重新編譯後實跑：71 個檢查點、失敗 4、exit 1；恰好四個 R1 負向檢查點失敗，其他檢查點通過。新增測試確實能抓到原缺陷。
- 正常首次發布、T02 新專案首次並行發布、空目錄及完整物件鏈還原維持通過。
- fmt 與嚴格 Clippy 通過。證據檔改名未改動既有檢查點判定邏輯。

本結論不表示持久化信任、完整回滾防護或整體 M0／產品 release gate 已完成；本輪遵照裁決，不將 POC 未持久化列為缺陷。

## 審查版本與範圍

- Brief：`.amagi/reports/2026-11-25-m0-poc-r2-brief.md`，完整閱讀；另閱讀 r1 resolution 及前輪已知結論。
- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，分支 `main`。
- 受審 commit：`3258846a8a867ca55de613c60c32e41f63f04cdc`；目前 HEAD：`4061dad5cdc46cb98d426a24b301076fce2952e1`。
- `3258846..4061dad` 僅改 history 與 workflow-state；四個受審檔與 `3258846` 無差異。工作區原有修改僅 r2 brief，與交辦相符；未變動該修改。
- 範圍：`poc/src/sync.rs`、`poc/src/main.rs`、`DECISIONS.md`、`TASKS.md`。四檔大小／時間符合 brief；審查前後 SHA-256 相同。
- r1 未提交；比對 `.review-m0-r1/poc/src/sync.rs`，SHA-256 為前輪記錄的 `1E0E7925376DF3AEA30D0F9D70A5E16F876BAC51C367B86F573E027AE82A2E0F`。r1 main 副本曾附加審查用 test module 宣告；僅於新隔離目錄移除該尾段，還原出的 SHA-256 為前輪記錄的 `D06D672C15F9768F045B553242447062560EF63D5EFE1A0D475D3024CDF85BB2`，據此比對作者差異，未把審查側尾段當成作者變更。
- 本輪只寫指定報告；未 apply、修改受審成果、commit、對外 push 或連 GitHub。測試用 Git 操作全部限隔離合成 repo。

## R1 關閉依據

### 缺失路徑已在發布前阻止

- `sync.rs:337–345`：manifest 缺失且 `last_trusted` 有該專案時，直接回 `trusted state missing`。
- `sync.rs:382–395`：`ensure_never_trusted` 檢查記憶體可信狀態及既有 `refs/remotes/amagi/<branch>`；任一存在即拒絕。
- `sync.rs:406–412`：storage 分支缺失及 manifest 缺失的兩個 None 路徑，都在返回「尚未發布」前檢查；有記憶體狀態的 manifest 缺失會由 `read_manifest` 更早拒絕。
- Status（`:569`）、Pull（`:842`）、Push 計畫（`:616`）皆經 `fetch_project`（`:400`）。直接 Fetch 即此函式，沒有另外一條繞過防護的入口。
- Push 每次重試都在 `:778–779` 重新呼叫 `plan_push`；錯誤以 `?` 返回，不會沿用前次計畫落入首次發布。因此重試也受同一防護。此部分為靜態呼叫路徑確認，未另注入重試途中刪除狀態的動態案例。

### 四個負向檢查點有有效反證

`main.rs:1375–1489` 的 R1 群組先讓 B 只做 Status：B 已信任 generation 15，但工作分支為 Behind(1)。之後在 storage 副本分別製造 manifest 刪除與分支消失，各測保留記憶體可信狀態／清空狀態但保留 amagi ref。

測試的 PASS 需要：fixture 正確、Status／Pull／Push 全回指定錯誤、storage HEAD 前後一致、可信 generation/digest 不變、完整 B 快照相同、暫存為空。`drop_path_commit`（`:263`）保留其他 tree 項目，以原 HEAD 為 parent 新增 commit；不是用無效密文或缺少所有資料來掩蓋缺陷。

| 案例 | r1 sync.rs ＋新測試 | 修正後版本 |
|---|---|---|
| manifest 缺失，記憶體可信狀態仍在 | FAIL：Status=`Ok(None)`、Pull=`NothingPublished`；Push 已推進 storage 才報 rollback | PASS：三操作均先拒絕，storage HEAD 不變 |
| manifest 缺失，只剩 amagi ref | FAIL：Status／Pull 同上；Push 已推進 storage 才報非 fast-forward | PASS：三操作均先拒絕，storage HEAD 不變 |
| storage 分支消失，記憶體可信狀態仍在 | FAIL：Push 重建 storage 分支，之後報 rollback | PASS：三操作均先拒絕，storage HEAD 保持 None |
| storage 分支消失，只剩 amagi ref | FAIL：Push 重建 storage 分支，之後報非 fast-forward | PASS：三操作均先拒絕，storage HEAD 保持 None |

修正後獨立實跑的四個受害鏡像日誌中，`push`、`hash-object`、`commit-tree`、`bundle create` 呼叫數均為 0，佐證拒絕發生在發布前，而非只改報錯字串。

### 正向案例未誤擋

- G01 首次發布兩種可信訊號皆不存在，仍可完整發布；G01 共 8 項通過。
- T02 在已有其他專案的 storage 中首次發布新專案，該新專案的可信狀態與 amagi ref 皆無，仍可發布及在競態後重算；T02 共 6 項通過。
- 新裝置由空目錄還原時 manifest 存在，走正常驗證／重建，不會進入缺失狀態防護；首次及全鏈還原均通過。
- R1 最後對照組仍可從未受影響的 storage 正常 Pull，且 A／B 一致。

## 文件與證據改名

- `DECISIONS.md` D11 與實作一致：做法 A 使用記憶體可信狀態＋既有 amagi ref，持久化列 M1 必做，重新初始化需明確復原流程。
- 「模擬重啟」實際是保留 B repo/ref 與 identity，另建 Device 鏡像並清空 `last_trusted`，不是跨行程金鑰／信任恢復測試。TASKS 風險 15 及 D11 已揭露新 clone、amagi ref 被清除等界線，沒有把它擴稱成完整重啟後信任防護。若記憶體與 ref 同時沒有，本 POC 仍無法辨識曾發布；這是已裁決範圍，未重開為缺陷。
- D07 已改成一般流程「嘗試清理」，並列刪除失敗、寫檔中途失敗、panic/crash 等限制，符合前輪建議。
- TASKS 明確以 `run-1795597116-40540-*` 作主要摘錄來源，另記改名後的 `run-1795597869-31740-*`。兩組現存摘要均為 71 個 PASS；最新原證據 log 可解析出 2,463 道 Git 呼叫，與其摘要一致，四個受害鏡像沒有發布動作。`LATEST.txt` 正確指向 `run-1795597869-31740`。
- `main.rs` 相較還原出的 r1 原檔，只有 R1 fixture/helper／檢查群組，以及 `main()` 的 run ID、log／summary 檔名、提示與指標輸出變更。證據改名部分（`:1606–1615,1662–1676`）不改 `Rep::ck`、成功條件、失敗統計或 exit code。
- 作者歷次執行次數及已被覆寫的特定 run／hash 無法追認；本輪實際重現「舊實作四項失敗、新實作全過」，足以獨立確認測試有效，不冒稱恢復了已遺失的當次輸出。

## 實際執行與驗證限制

隔離根：`D:\projects\agent\Amagi Sync\.review-m0-r2`。`fixed/` 為本次 Cargo 與四份 Rust 原檔副本，產物留在該根下；`legacy/` 使用同一份新 main 與 r1 原版 sync。為讓新測試編譯，僅在 legacy main 附加同值的 `TRUSTED_STATE_MISSING` 常數；不修改 r1 sync 行為，也不修改受審檔。

| 實際指令／檢查 | 結果與產物 |
|---|---|
| `git status --short`、`git log`、`git rev-parse`、`git diff 3258846 4061dad --stat`、四檔與 3258846 比對 | 版本／工作區符合 brief；Git 本輪僅讀取受審 repo |
| `git diff --no-index`、`Get-FileHash -Algorithm SHA256` | 比對 r1 原始同步實作及還原 main；四個受審檔審查前後雜湊未變 |
| `cargo fmt --manifest-path fixed/Cargo.toml -- --check` | exit 0 |
| `cargo clippy --offline --locked --manifest-path fixed/Cargo.toml -- -D warnings` | exit 0；`clippy.txt` |
| `cargo run --offline --locked --quiet --manifest-path fixed/Cargo.toml` | exit 0；71／0、Git 2,453 次；`fixed-output.txt`、`fixed/evidence/run-1795664373-12444-*` |
| `cargo run --offline --locked --manifest-path legacy/Cargo.toml --target-dir fixed/target`（強制重新編譯後） | exit 1；71 項、失敗 4、R1 為 3 通過／4 失敗，其他皆通過；`legacy-rebuilt-output.txt`、`legacy/evidence/run-1795664582-34040-*`；Git 2,527 次 |
| 工具版本實跑 | cargo／rustc 1.95.0；Git 2.45.1.windows.1 |

- **對照執行校正**：第一次 legacy 命令共用 target，誤沿用 fixed 的已建置二進位；其輸出工作目錄為 `fixed/work/`，故該次 71／0 明確排除，不當作舊版證據。之後只更新隔離 legacy 來源時間強制重編，輸出確認 `Compiling ... legacy` 及 `legacy/work/`，再採用其 71／4 結果。`legacy-output.txt` 保留首次無效對照，避免混淆。
- 動態結果限同一台 Windows、本機合成 repo／測試金鑰；沿用已授權的提升執行以支援本機 Git transport。未連外服務，也未變更使用者 Git remote。
- 規格、D11／D07、TASKS、workflow-state、呼叫路徑與 evidence 改名 diff 為靜態閱讀／解析；未重做前輪全面審查、相依稽核、GitHub、SourceTree 或真實跨機測試。
- 本輪沒有必要另提替代方案；既有做法符合已裁決的 POC 目的。

## 接手

請主導方將 R1 關閉評估與本輪證據記入 `.amagi/reports/2026-11-25-m0-poc-r2-resolution.md`。本報告只作獨立複審結論，未代填主導方裁決。M1 持久化與其他既定未完項依原規劃接續。