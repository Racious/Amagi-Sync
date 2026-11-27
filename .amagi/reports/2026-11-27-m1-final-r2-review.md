---
title: Amagi Sync M1 總審複審 r2
type: review
date: 2026-11-27
reviewer: Codex desktop（互動審查）
---

# Amagi Sync M1 總審複審 r2

## 結論

**r1 R1 可關閉；r1 R2 部分關閉，G05「index 保留」仍缺有效斷言；F1 已修正常見 partial clone，但 alternates 路徑仍漏判。** 本輪有兩項必要修正，皆為中等嚴重度。未發現已證實的資料損壞；測試證據缺口不等於產品已發生該錯誤。

依 `codex-review` 技能執行。主要依據為同目錄 `2026-11-27-m1-final-r2-brief.md`、`2026-11-27-m1-final-r1-resolution.md`，並對照 r1 brief／review。只審本輪差異，未重開 T06／T08、D03、D11–D16 等已同意項目。

## 版本與範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，`main`，HEAD `a66c40566ef15bdcbf05c629e0c0e5e9c5a85343`。
- 比較：HEAD 至未提交成果；coverage 另與 r1 隔離副本的 `coverage.original.rs` 比較。產品變更僅 `repo.rs`；common 與 r1 相同。
- 接手及完成前四檔雜湊一致，符合交辦單。既有 dirty／untracked 成果未改；本 repo 僅新增本報告。未 apply、commit、push 真實專案或修改全域 Git 設定。

| 檔案 | bytes | SHA-256 |
|---|---:|---|
| crates/sync-core/src/repo.rs | 13519 | 43281c3914cded320e698dbb9c491f09178ad9c2a92297bd4cea1ed00236ff3f |
| crates/sync-core/tests/coverage.rs | 34812 | 5b777dcd6ebf0a48f389c183b21c60db2a9821e70e4db6d27c740ba4141ac5cc |
| crates/sync-core/tests/common/mod.rs | 13399 | 66d9b6d264e83711f29bf75c003bc7d6a597c9d29e705811b64cf559c06112ef |
| TASKS.md | 27466 | f494ed59aa3193500bcdc52822b25cc2942938e501a1649ba759002683307c3c |

## 必要修正

### R2-1［中］F1 的 pack 後備未檢查 alternates，仍可越過 G09 preflight

- **位置**：[repo.rs:234](../../crates/sync-core/src/repo.rs#L234)–245；對照 [TASKS.md:295](../../TASKS.md#L295)、ACCEPTANCE.md G09。
- **觸發**：以真實 `--filter=blob:none --no-checkout` 建立 partial repo，再對它執行標準 `git clone --shared --no-checkout <partial> <borrower>`。borrower 藉 `objects/info/alternates` 借用帶 `.promisor` 的 pack，本身沒有 promisor 設定／pack。
- **原因**：`rev-parse --git-path objects/pack` 能解析 linked worktree 的 common object directory，但不會列出借用的其他 object stores。helper 只掃回傳的一個目錄，因而回 false。Git 官方文件明確允許透過 alternates 借用其他 object database；這不是任意放入無效檔案的模擬。[Git repository layout](https://git-scm.com/docs/gitrepository-layout/2.45.0)
- **實測**：獨立 probe 先以 `rev-list --objects --missing=print HEAD` 確認真正缺 blob，輸出 `?4b91917049c801cadc54c99384fb565526c022a4`；preflight 為 `unsupported=[]`。呼叫 `Engine::push(true)` 後，直到 `git bundle create` 才回 `fatal: unable to read ... / error: pack-objects died`，並非 `Unsupported(partial)`。遠端 HEAD 仍為 None，沒有證據顯示發布了殘缺內容。
- **影響**：G09 要求前置明確拒絕未支援型態；此路徑卻進入同步流程後回一般 Git 錯誤。這是 F1 修正尚未涵蓋的既有缺口，不是本輪新增的資料毀損回歸。brief 誠實列為未測，但本輪已有反例，不能再以單純 NOT RUN 處理。
- **方向**：辨識 repo 實際借用的 object stores，對其中的 promisor packs 套用同一拒絕政策。若自行遍歷 alternates，須處理 Git 路徑語意、相對路徑與循環／重複；優先評估讓 Git 列出實際 object stores。新增上述 shared clone 反例，同時加入「完整普通 repo 的 alternates 應通過」對照，避免一律拒絕所有 alternates。修好前 TASKS G09 應明列此已知失敗或降為部分。

### R2-2［中］G05 staged 案例不能證明宣稱的 index 內容保留

- **位置**：[coverage.rs:834](../../crates/sync-core/tests/coverage.rs#L834)、845–847；[TASKS.md:291](../../TASKS.md#L291)。
- **原因**：Push／Pull 後只核對 `status --porcelain` 的 `A  staged.txt`／`M  README.md` 與 HEAD。不同 staged blob 可以產生相同 status 字串，因此這些斷言證明 staged 狀態仍在，不能證明原內容未被替換。
- **獨立反證**：只在隔離副本的 `push(true)` 加入突變，將合成 `staged.txt` 改成另一段內容並重新 `git add`。輸出確認 index blob 從 `7d91f6f988b49dd27865a8132bc2f3bee990ef1f` 變成 `d61c3d952666f2d0fa7c7289b0f2f4ec07208db2`，但原封不動的 `g05_staged_changes_are_kept_and_not_published` 仍 **1 passed**。突變後已還原隔離副本；受審產品未改。
- **影響**：新增測試會放過使用者未提交內容被改寫的回歸，與 resolution／TASKS「index 保留／不動」宣稱不符。這是測試缺口，**不宣稱現行產品會改寫 index**。
- **方向**：各次 Push 拒絕、允許 dirty 的 Push、Pull 拒絕前後，比對 index 的 mode／blob OID／stage（例如 `git ls-files --stage`）與相關工作檔位元組；避免比對容易受 Git stat cache 更新影響的整份 index 原始 bytes。保留既有 manifest target_refs 等斷言。
- **附帶同處修正**：847 行 `cat-file -e staged.txt` 把檔名當 object expression，無法證明 commit 不含該路徑。若要保留該檢查，應指向具體 tree，例如 `<c3>:staged.txt`。833 行已精確核對 manifest 指向 c3，因此「只發布已提交 commit」本身已有獨立證據，此點不另列發現。

## 前輪關閉與完成度稽核

| 項目 | 判定 | 本輪證據與邊界 |
|---|---|---|
| r1 R1／G11 | **關閉** | 148–152 行在首次 Push＋Status 後即比對 initial；第二階段另取基準合理。重演首次發布向合成 origin 推送 review-leak 的突變，新斷言在 148 行失敗，確實抓到。未要求重新採納已暫緩的 adapter 事件紀錄方案。 |
| r1 R2／G05 | **部分關閉** | staged fixture 真正呼叫 git add；拒絕 dirty 與 allow-dirty 的 commit 選擇有有效斷言。index 原內容保留仍有 R2-2。 |
| r1 R2／G09 | **原案例補測要求可關閉；F1 尚未完整關閉** | 真實 filter clone、刪 promisor 設定後的 pack 後備、無 pack 時各別設定 remote.promisor／extensions.partialClone，均有對應拒絕斷言。config-only 案例避免兩層互相遮蔽。alternates 另見 R2-1。 |
| r1 R2／G10 | **關閉** | 實際製造相衝突的 commit；分別確認 rebase-merge／rebase-apply 目錄存在，Push／Pull 必須回含 rebase 的 Unsupported，HEAD／分支／marker／遠端不變。cherry-pick／revert／bisect 未測已揭露。 |
| r1 R2／T03 | **關閉** | 函式與表格限定發布前不可達，結果降部分；沒有把此證據當傳輸途中斷線。 |
| T05 | **關閉** | 90 MiB 為設定值、機制採縮小上限、磁碟不足未測，措辭符合測試。 |
| TASKS 統計 | **計數一致，但須納入本輪缺口** | 表內目前確為 PASS 18／部分 9／NOT RUN 8（S09、T07、U01–U06）。數量算對不代表 G05 index 宣稱與 G09 已知反例可忽略；修正或縮限對應列後再重算。 |

本輪新增產品 diff 與 F1 計畫相符，未見未交代的產品範圍擴張。common 未變。測試只使用合成檔案／金鑰、暫存 repo 與本機 bare 遠端；未連 GitHub。T06／T08 等已同意事項不另重審。

## F1 反證檢查與誤判評估

- **布林解析通過**：實測 true／TRUE／yes／on／1／42 與省略值的 true；false／FALSE／no／off／0／空值均不誤擋。多 remote、名稱含空白與點亦通過。`--type=bool` 由 Git 正規化後再判斷尾端 ` true`，在這些情境可靠。[Git config](https://git-scm.com/docs/git-config/2.45.0)
- **Inherit 通過合成 global 對照**：子行程以臨時 HOME／USERPROFILE／XDG_CONFIG_HOME 載入合成 `.gitconfig` 的 promisor=yes，會拒絕；清空該合成 global 後普通 repo 通過。這符合已明訂「有 promisor 設定即拒絕」的保守政策，不能僅因設定來自 global 就列誤判。未修改使用者真正的 global／system 設定。
- **無效 boolean 未構成成功繞過**：含另一個 true remote 的 malformed boolean probe，最終 preflight 回 `Unexpected("git status 失敗")`，並未被當正常 repo 接受。helper 自身忽略 config 非零狀態，但本次反證顯示後續防線仍拒絕，故不另列安全缺陷。
- **linked worktree 通過**：移除兩項 remote partial 設定，只靠主 repo 的 promisor pack；`--git-path objects/pack` 實際指向 common object directory，linked worktree 仍辨識為 partial。沒有觀察到借錯不相關 repo 的目錄。

## 實際執行與證據

隔離副本／輸出根：`D:\projects\agent\Amagi Sync\.review-m1-final-r2`。所有 Cargo 與突變均在該副本；受審 repo 僅執行讀取、hash、Git diff/status 檢查。測試需在一般使用者 TEMP 下執行，避開 sandbox TEMP 的 `#` 與 workspace 空白路徑對測試 URL 的影響；未放寬成外部網路測試。

| 實際指令／操作 | 結果 | 留存檔 |
|---|---|---|
| `git rev-parse HEAD`、`git status --short`、`git diff a66c405 -- crates/sync-core/src/repo.rs`、r1/r2 coverage 比對、`Get-FileHash -Algorithm SHA256` | 版本／範圍／快照相符 | 本報告記錄 |
| `git diff --check` | 通過，僅既有 LF→CRLF 提示 | 工具輸出 |
| `cargo fmt --all -- --check`（原始隔離快照、加入 probe 前） | 通過 | `fmt-original.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test coverage` | **14 passed、0 failed** | `coverage-original.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test review_f1 review_ -- --nocapture` | **4 passed、1 failed**；失敗為 alternates 缺口。另有 Inherit helper 子行程 1 passed | `probes-f1.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test review_f1 review_alternates -- --nocapture` | 擴充至 Engine Push 後重現；再改用標準 shared clone 重現，皆預期拒絕斷言失敗 | `probes-alternates-push.txt`、`probes-alternates-shared.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test coverage g03_g11_ -- --nocapture`（首次發布突變） | 1 failed，於新增斷言抓到，符合突變預期 | `mutant-g11.txt` |
| `cargo test --offline --locked -p amagi-sync-core --test coverage g05_staged_ -- --nocapture`（改寫 staged 內容突變） | **1 passed，突變存活** | `mutant-g05.txt`、`lib.mutant-g05.rs` |

獨立 probe 原碼：隔離副本 `crates/sync-core/tests/review_f1.rs`，保留最終 shared clone 版本。突變後 `lib.rs` 與受審原版 SHA-256 均為 `ae23c8a05835ea5729e06f96aeb8aae0cc993f44c76d325be8029394a82ee0a8`。

## 驗證限制與接手

- 未重跑全 workspace 115 項或 clippy；該兩項仍為主導方宣稱。未完整重演其六項突變，不能將主導方未留檔的突變結果列為本輪獨立證據。
- 靜態閱讀範圍：四個受審檔本輪差異、preflight／Push／Pull 必要呼叫路徑、Git adapter 環境清理、ACCEPTANCE／TASKS 相關列、r1/r2 文件。未廣泛重審步驟 1–7。
- system 層設定只核對 Inherit 程式路徑，未改系統設定做實測；未驗證不同 Git 版本、alternates 多層／循環／特殊路徑、物件目錄權限錯誤。linked worktree 本輪補驗不再只是未測。
- 未進行真實 GitHub／SourceTree／兩台 Windows、傳輸途中斷線、cherry-pick／revert／bisect、真實 90 MiB／磁碟耗盡測試。
- 主導方請逐項評估 R2-1、R2-2；裁決與修正證據寫入同目錄 `2026-11-27-m1-final-r2-resolution.md`，附下一步。審查方未代寫裁決或修正受審成果。