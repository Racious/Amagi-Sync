---
title: Amagi Sync M1 基礎層 r2 獨立複審
type: review
date: 2026-11-26
reviewer: Codex desktop（互動式獨立複審）
project: amagi-sync
round: r2
---

# Amagi Sync M1 基礎層 r2 獨立複審

## 結論

**R1 可關閉；R2 的輸入驗證已修正，但遮罩仍有一項中風險缺口，尚不宜全數關閉。O1–O5 已達成本輪修正目的。**

本輪隔離副本實跑 fmt、嚴格 Clippy、workspace 測試皆通過，63／0。另以合成 scp 形式字串重現：驗證器拒絕，但遮罩不處理，journal detail 可原樣保存 token。此反例未連線任何服務。

## 版本與範圍

- 完整閱讀 brief：`.amagi/reports/2026-11-26-m1-base-r2-brief.md`，以及 r1 resolution「修正與證據」。
- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`；`main`；HEAD `a0b534a8ad3b89e24a4095a57d5d97dfde0a6c4b`。受審為未提交工作目錄，含未追蹤 crates。
- 24 檔大小與 SHA-256 前綴全部符合 brief。比對 r1 隔離副本的 storage、redact、journal、manifest 與測試差異；r1 journal 測試副本曾附加 reviewer probe，未當作作者刪除的測試。
- .amagi 軌跡僅作背景；poc 未動。本輪只寫指定報告，未修改受審成果、未 apply、commit 或對外 push。

## 仍需修正

### R2-a［中；已重現］scp／無 scheme 的遠端形式未被 query／fragment 遮罩，token 仍可入 detail

- **位置**：`crates/git-adapter/src/redact.rs:98–135`，尤其 `while let Some(pos) = rest.find("://")`；`crates/journal/src/lib.rs:548–556` 的 detail 遮罩與儲存。
- **觸發**：錯誤/detail 或 argv 含 `git@storage.invalid:repo.git?access_token=SYNTH_SCP_TOKEN`；亦適用同類無 `://` 的 fragment 字串。
- **路徑**：`validate_remote_url` 在註冊／storage open 正確拒絕此值，因此本項**不是 storage URL 註冊繞過**。但 `redact_arg`／`redact_text` 只掃含 `://` 的 token，完全保留 scp 形式；`finish_op` 接受錯誤文字後，只靠 redact_text 即寫入資料庫。錯誤文字入口不會再經 URL 註冊驗證，防禦層仍有缺口。GitEvent.args 與 GitError.args 使用相同 redact_arg，亦沒有這種形式的遮罩保障。
- **實證**：隔離副本追加 `review_probe_scp_query_secret_leaks_in_detail`，先斷言驗證器拒絕，再呼叫公開 redact_arg，以及 begin_op／finish_op／operation 實際讀回資料庫 detail；結果：

```text
SCP_QUERY validation_rejects=true argv_leaks=true persisted_detail_leaks=true
```

- **影響**：帶 token 的 scp 形式錯誤字串會在應有的防禦遮罩之後仍明文持久化；目前正常註冊路徑已被阻擋，影響面小於 r1 的任意 query URL 可註冊問題，因此列中風險。
- **方向**：讓 query／fragment 遮罩涵蓋支援或可能出現在錯誤中的 scp／本機路徑形式，不只 `scheme://`。可採保守地遮住 URL-like token 中 `?`／`#` 後的內容；不要為了遮罩而放寬輸入驗證。補 scp query、scp fragment 與無 scheme 本機形式的 redact_arg／redact_text／finish_op 測試；原有正常路徑及 URL userinfo／Authorization 案例維持通過。
- **驗收**：上述合成 token 經遮罩或 finish_op 後不可再讀出；註冊仍拒絕且不留 storage row。此次 probe 是「斷言洩漏存在」而通過，不表示功能驗收成功。

## 關閉判讀

| 項目 | 結論 | 證據與界線 |
|---|---|---|
| R1 兩階段發布 | 可關閉 | `storage-git/src/lib.rs:110–117,363–469`：prepare 只組本機 index／blob／tree／commit，驗 tree 後回 PreparedPublish，沒有 fetch、ls-remote 或 push；上層可取得 base／commit 並先持久化。公開一步式 publish 已移除，測試的 PublishNow 僅為 test-only trait。 |
| R1 journal 接合 | 已證明可接合 | `storage-git/tests/storage.rs:584`：先 prepare→mark_publishing→publish_prepared，成功後不記錄終態；另一操作只記 publishing、不推送。關閉再重開 journal／storage，以原 planned commit 及 contains 分別定案 Succeeded／Failed，遠端仍僅一筆發布。它是明確的故障窗口模擬，不是真實網路故障注入。 |
| R1 持久化失敗 | API 順序已可安全實作 | prepare 不碰遠端，因此持久化失敗時只要不呼叫 publish_prepared 就不會發布；現有測試驗「只 prepare 不發布」的遠端不變，沒有另外注入 SQLite 寫入失敗。此處契約要求由上層執行，不宣稱 storage 自動確認 journal 已成功。 |
| R1 防呆／重推 | 可行，無必要修正 | PreparedPublish 欄位私有、無公開建構子；publish_prepared 驗 commit 及 parent/base。測試證明無該物件的另一鏡像回 StalePrepared，同一 prepared 重推為 no-op、無第二筆發布。該檢查不等同密碼學綁定鏡像／URL：若另一鏡像本就有同一 commit，仍可能通過；不要把測試名稱擴稱為全面鏡像身份驗證。 |
| R2 註冊／open | 修正達成 | journal::add_storage 與 GitStorage::open 都先 validate_remote_url；後者甚至在建立鏡像前拒絕。query／fragment 以 literal ?/# 一律拒絕，錯誤不含原值；HTTP(S) userinfo 拒絕，SSH 可只有使用者名、不准 literal 密碼分隔冒號。scheme 判斷不分大小寫。 |
| R2 log／error／detail | 部分達成，見 R2-a | `scheme://` query／fragment、userinfo 與授權標頭有測試；GitError／Event 測試以 loopback 127.0.0.1:9 失敗連線產生錯誤，不連 GitHub。scp 形式未涵蓋，新增 probe 已重現。 |
| O1 merge 拒絕 | 達成 | fetch_head 在 ancestry 驗證後、更新追蹤 ref 之前，以首次全可達歷史／後續 old..new 查 merge。因 old 已是 new 的 ancestor，後續區間包含所有新可達側支及 merge，沒有只掃 first-parent 的遺漏。測試涵蓋已知 c1 後出現 merge及全新鏡像首次取得，拒絕後舊追蹤 ref 不動。 |
| O2 讀取上限 | 達成 | `storage-git/src/lib.rs:343–355`：先由 ls-tree 取得完整 blob OID，cat-file -s 檢查，再以同一 OID 讀取，遠端 HEAD 前進不會把它換成別的物件；不是用可變路徑重新取值。測試上限10、blob11拒絕。未注入本機 object database 損毀或惡意置換。 |
| O3 分支規則 | 達成 | crypto is_branch_ref 補 `b != HEAD` 與 `!b.starts_with(refs/)`，與前輪 git-adapter 已有規則一致；結構驗證表新增兩項反例。 |
| O4 單行上限 | 達成 | redact_text 對遮罩後每行最多取500字元再加截斷標示；有5000字元單行案例。整段約2000的門檻仍在行前檢查，並非逐字精確2000，但符合本輪解決「單行無界」目的。 |
| O5 D14 | 達成 | DECISIONS.md:105 改成已實作 GitExe，與程式相符。 |

### URL 邊界補充

- scp、Windows 路徑、file:// 都會先接受相同的 ?/# 與空白／控制字元拒絕檢查；無 scheme 並不繞過這條輸入政策。scp 的 user 名稱並非 HTTP 密碼欄位，不因存在 git@ 就判作祕密。
- `%3F`／`%23` 出現在 HTTP URL path 不等同真實 query／fragment 分隔，不能單憑編碼字串推定驗證繞過。本輪未進行真實 SSH／HTTP 協定解析互通測試，也未據此宣稱支援任意 remote helper scheme。
- 禁止空白也會拒絕含空格的本機 remote 路徑，屬目前已明列的嚴格輸入政策；未以未承諾的 remote 路徑支援擴大本輪必修。

## 實際執行與限制

- 隔離目錄：`D:\projects\agent\Amagi Sync\.review-m1-base-r2`，複製 Cargo.toml／lock、crates；建置與測試產物均留該處，未共用 r1 target。
- `cargo fmt --manifest-path <副本>/Cargo.toml --all -- --check`：exit 0。
- 副本 `cargo clippy --offline --locked --workspace --all-targets -- -D warnings`：exit 0；`clippy.txt`。
- `cargo test --offline --locked --workspace`：exit 0，63 通過／0 失敗；`tests.txt`。包含 crypto 13、git-adapter 15 單元＋9 整合、journal 10、storage 2 單元＋14 整合。
- 原版檢查完成後，只在副本 journal tests 附加合成反例，執行 `cargo test --offline --locked -p amagi-journal review_probe -- --nocapture`：exit 0、1個 observational probe 通過；`probes.txt`，證明 R2-a 存在。
- 以提升執行支援本機合成 Git transport；沒有對外 push／連 GitHub。既有 GitError 遮罩測試連線目的地僅 127.0.0.1:9；probe 沒有網路動作。
- 實作差異、呼叫順序、URL 分類、parent/base 防呆、merge 範圍與 OID 讀取的判讀為靜態閱讀；新增整合測試及63項為本輪實跑。未重演主導方未留輸出的突變過程，不將突變陳述當成本輪獨立證據。
- 沒有真實網路中斷／kill process 注入；恢復測試為關閉物件後重開、查 journal 的模擬。未重新審查已移交 A1–A11，也未將它們重列為本輪缺陷。

## 接手

主導方逐項評估 R2-a（採納／部分採納／異議＋理由＋嚴重度），在 `.amagi/reports/2026-11-26-m1-base-r2-resolution.md` 記錄 R1／O1–O5 關閉判讀與 R2 補正證據。修正遮罩缺口後做必要回歸，再決定基礎層提交及步驟5。審查方未代填裁決或修改成果。