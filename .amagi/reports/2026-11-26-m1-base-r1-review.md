---
title: Amagi Sync M1 基礎層 r1 獨立審查
type: review
date: 2026-11-26
reviewer: Codex desktop（互動式獨立審查）
project: amagi-sync
round: r1
---

# Amagi Sync M1 基礎層 r1 獨立審查

## 結論

**有兩項必要修正，不建議步驟 5 直接依目前介面建造同步核心。** 基礎元件與測試已具實質內容，本輪獨立執行 fmt、嚴格 Clippy 與 workspace 測試，全部通過（53／0）；但 storage 發布介面無法與 journal 的「發布前持久化 planned commit」接合，另有 URL query token 明文入資料庫及遮罩漏出問題。全綠未覆蓋這兩個邊界。

## 版本與範圍

- Brief：`.amagi/reports/2026-11-26-m1-base-r1-brief.md`，完整閱讀。
- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，`main`，HEAD `a0b534a8ad3b89e24a4095a57d5d97dfde0a6c4b`。
- 比較 HEAD 至工作目錄，含未追蹤 workspace／crates；25 個指定檔案大小與 SHA-256 前綴於審查前後全部符合 brief。
- 原有變更：workflow-state、DECISIONS；未追蹤 brief、Cargo.toml／lock、.gitignore、crates。workflow-state 僅作計畫與完成宣稱來源，不列受審成果；未審改 poc。
- 本輪未修改受審程式或設定、未 apply、commit 或對外 push；僅寫本報告。驗證在 repo 外 `.review-m1-base-r1` 副本，全部為合成資料／測試金鑰與本機 Git remote。

## 必要修正

### R1［高；靜態確認］發布 API 在遠端副作用前不提供 planned commit，無法接合 T03／T04 的 journal

- **位置**：`crates/storage-git/src/lib.rs:78–82,306–401`；`crates/journal/src/lib.rs:521–537`。
- **路徑**：`publish(base, files)` 在內部建 tree／commit（`:341–384`），隨即 push（`:386–387`）；只有成功結果才提供 commit（`:388–389`）。若 Git 已接受發布但回應遺失，錯誤路徑沒有結構化 planned commit，`contains(head, commit)` 所需的 hash 也無法從 API 取得。
- **影響**：上層在呼叫 publish 前無從正確呼叫 `mark_publishing(... planned_commit ...)`，而呼叫後才記錄便留下「遠端已寫、本機仍為 Started／無 planned commit」的崩潰窗口。`operations_lifecycle_and_recovery_listing` 使用人工指定的 SHA，沒有驗證真實 storage 與 journal 可串成這個流程。此為跨 crate 契約缺口，不是要求提前完成整個 sync-core。
- **反證評估**：上層不能可靠重算這個 hash（commit 身份／日期與組建均在 storage 內）；從 EventSink 攔 argv 或錯誤字串擷取 hash 不是穩定、可持久化的領域契約。operation_id 可以成為另一種恢復依據，但目前 journal 的 Unknown 與 storage 的 contains 契約都以 planned commit 為主，未提供完整替代機制。
- **方向**：拆成 `prepare(base, files) -> PreparedPublish { commit, base, ... }` 與 `publish_prepared(...)`。上層先將計畫與 operation_id 持久化成功，再允許遠端副作用；未知結果亦攜帶該計畫。另一可行方案是在 push 前提供必須成功的持久化回呼，但要明確定義回呼失敗不得 push。只讓錯誤攜帶 hash 不足以補上 push 中途崩潰窗口。
- **驗收**：以真實合成 storage＋journal 整合驗證：持久化失敗時遠端不動；journal 已記 publishing 後模擬回應遺失／重開，可用原 planned commit 查明遠端結果，不能產生重複發布。尚未實際注入「成功但回應遺失」；本項依公開 API 與可達執行順序確認。

### R2［高；合成反例已重現］URL query 的 token 可明文寫入 journal，亦不會被 argv／stderr 遮罩

- **位置**：`crates/journal/src/lib.rs:281–295,548–556`；`crates/git-adapter/src/redact.rs:10–64`；事件／錯誤使用處 `crates/git-adapter/src/lib.rs:265–274,302–313`。
- **路徑**：`add_storage` 用 `redact_arg(url) != url` 判斷含帳密；但遮罩只辨識 `scheme://userinfo@host` 與授權標頭，不處理 query。故 `https://storage.invalid/repo.git?access_token=SYNTHETIC_QUERY_TOKEN` 會原樣通過並 INSERT。相同字串經 redact_arg／redact_text 均原樣保留，會流向事件 argv、含 URL 的錯誤 stderr，以及 journal 的 detail。只要使用者提供這類 URL，就在任何網路操作之前違反「SQLite／log 不存 token」限制。
- **實證**：隔離副本加入 `review_probe_query_secret_is_persisted`，實際 add_storage 後讀回 URL，另檢查兩個公開遮罩函式；結果：

```text
QUERY_TOKEN persisted=true argv_leaks=true stderr_leaks=true
```

- **方向**：認證交 GCM／SSH 的既定設計下，應以明確 URL 格式政策在註冊與 storage 入口拒絕可能攜密的 query／fragment，或只接受精確定義的非敏感參數。遮罩應另作防禦，處理 query secrets，而非把遮罩函式當輸入驗證器。不得將原值放進拒絕錯誤。補上事件、GitError 及 finish_op detail 的相關測試。
- **驗收**：帶合成 query token 的 URL 不得留下 storage row；輸入驗證失敗的錯誤、事件與持久化 detail 均不得含原 token；原有 userinfo／Authorization 遮罩測試繼續通過。反例未連線 `.invalid` 或任何服務。

## 其餘重點判讀與完成度

| 項目 | 本輪判讀與供步驟 5 使用的界線 |
|---|---|
| Git 環境 | apply_env 對環境名稱轉大寫後清除 GIT_*；Isolated 全清，Inherit 只留四個連線／認證變數。RunOpts.env 可在清除後重新覆寫，屬內部可信能力，不得暴露為任意 CLI／UI 參數。現有注入測試確實包含 GIT_DIR／WORK_TREE／CONFIG_COUNT。 |
| Inherit | 保留使用者認證設定有合理收益；同時保留 repo/global hooks、fsmonitor、sshCommand 的執行能力，不能把 Inherit 當成沙箱。步驟 5 須決定讀取／驗證命令是否停用 hooks/fsmonitor，並把必要認證與一般可執行設定分開。尚無 Inherit 實測，不能宣稱這部分安全邊界已經動態驗證。 |
| GitExe | discover 排除相對／空 PATH 項，固定找到的絕對路徑，降低隱含 cwd 搜尋；但仍信任第一個 PATH git.exe，at 只查檔案與版本，不是執行檔來源驗證。首次設定需明確信任來源並保存選定路徑；不能把「絕對路徑」直接等同「可信來源」。未做 Windows 假 Git 劫持實測。 |
| 日誌 | stdout 只記長度是有效邊界；GitOutput 保留原始 stdout/stderr 供程式使用，呼叫端不可直接 Debug 落檔。GitEvent.cwd 與一般 argv／stderr 仍可能含專案路徑／名稱；若沿用 AGENTS 的名稱不入 log 規則，步驟 5 要使用 opaque ID 與命令類別。redact_text 的 2000 門檻在加入整行之前檢查，單一超長行並沒有硬性長度上限，不宜當輸出資源上限。 |
| 解密 | decrypt_stream 在最終成功前可能已交出部分明文，文件已清楚要求錯誤時丟棄輸出；decrypt_bytes 不回傳失敗輸出。此流式契約可行，但步驟 5 必須寫隔離暫存，完成 AEAD／digest／長度驗證後才讀入 Git 或更新 refs，不能直接 pipe 進有副作用的 Git。 |
| Manifest | validate 已要求第一個 Full、其後 Incremental、完整物件無 prerequisites、digest／ID／ref 形狀與最後累積 refs 等於 target_refs。它只驗結構，未證明 prerequisites 可達、bundle 實際 refs 與宣告相同、branch FF 或 recipients 等於當次授權集合；這些需要 sync-core 的 Git／信任政策。重複的 branch 規則亦非完全一致（crypto 未排除短名 HEAD／refs/ 開頭），上層仍須用同一 allowlist 驗證，不能只信任「已驗 manifest」。 |
| S04 | check_successor 驗同專案、generation+1、previous digest，具逐代驗證所需原語；未自行從持久化 trust 開始走整條鏈。VerifiedManifest 的欄位公開，呼叫端也能自行構造，型別本身不是不可偽造的驗證憑證。 |
| DeviceSecret | 回傳值與 hex 字串有 Zeroizing，簽章金鑰啟用 zeroize；`signing.to_bytes()` 仍產生普通 32-byte 暫存副本，沒有可證明所有編譯器／格式化暫存都清零的保證。不將普通堆疊暫存直接等同已發生金鑰外洩；步驟 6 保存金鑰時應避免擴大副本／Debug 暴露。 |
| fetch_head | 一次性 ref→ancestry→tree→帶 old OID 的 update-ref 順序正確；不再依賴無 + 的隱含規則。分支不存在回 None 且保留追蹤 ref，sync-core 必須聯同 journal trust 執行 D11 拒絕重新初始化。清理為 best effort，crash 後 incoming ref 可能留下，屬啟動清理責任。 |
| storage 檢查 | check_tree 驗路徑、mode、blob 型別，並不證明內容已加密；目前測試直接以合成明文 bytes 發布，這是 storage 原語測試，不能稱為 S05 密文驗收。上層必須只交密文。read 用完整 Vec 讀 blob，沒有讀取端大小預檢；寫入端 90 MiB／512 MiB 不限制惡意遠端大 blob，步驟 5 使用前須安排讀取上限。 |
| publish 分類 | 單 ref porcelain 的 ! 行有明確拒絕訊號；其他錯誤走 Err 符合保守查證方向。現有測試驗本機拒絕／不存在 remote，沒有真實 GitHub 或回應遺失的證據；且恢復介面仍有 R1。 |
| versions_of | --first-parent 只完整涵蓋線性 storage 歷史。fetch_head 只驗舊 head 是 ancestor，不拒絕 merge，所以有寫入者可新增 merge，側支上的 manifest 版本不會被枚舉。逐代簽章鏈應安全拒絕缺代，不能跳過失敗；步驟 5 要決定明確拒絕 merge storage 歷史，或遍歷 DAG 以 signed digest 重建，不能把此函式當任意 Git DAG 的完整版本清單。本輪未注入 merge 動態案例。 |
| journal | record_trust 使用 Immediate transaction，較低代與同代異 digest 會拒絕，重開仍在；高代可跳代，符合它是已驗證狀態的儲存層，不可替代 check_successor。相同 manifest 更新 storage_head 不驗 Git ancestry；set_storage_head 也只做 CAS，呼叫端需先驗 ancestry 並持 SyncLock。 |
| 操作與鎖 | started/publishing/unknown 可列未完成，unknown 可查證後定案，具恢復原語，但不是完整 T03/T04 實作（見 R1）。SyncLock 使用 OS File::try_lock，現有測試只驗同一行程不同 handle；跨行程與崩潰釋放尚未獨立驗證，不判成未實作。 |

D12 的 schema 形狀已落地；新增／撤銷裝置強制 checkpoint 與 D13 真正新裝置還原仍待步驟 5／6，文件標未實作合理。D14 最低 2.45.0 已由 GitExe 實作與測試，DECISIONS 標題仍寫「未實作」，屬狀態待更新，沒有據此推定程式缺漏。未發現另做 UI／CLI 或改動 poc 的計畫外實作。

## 值得比較的方案

- R1 建議採準備／發布兩階段，讓 core 擁有持久化與恢復順序；成本是一個公開 PreparedPublish 契約及物件可達性／清理測試，收益是避免將 journal 依賴塞入 storage。回呼方案改動較小，但須測回呼失敗與不可重入邊界。
- storage 保留裸鏡像、較嚴格路徑 allowlist 與可調 512 MiB 上限均有合理性，沒有必要為偏好改回工作目錄或開放 README。first-parent 最小方案是對 protocol history 拒絕 merge；完整 DAG 重建成本較高，只在產品確實要支援非線性 storage 時採用。

## 實際驗證與限制

- 隔離副本：`D:\projects\agent\Amagi Sync\.review-m1-base-r1`；未複製原 target 或 poc，沒有沿用先前審查共用 target。
- `cargo fmt --manifest-path <副本>/Cargo.toml --all -- --check`：exit 0。
- 副本執行 `cargo clippy --offline --locked --workspace --all-targets -- -D warnings`：exit 0；`clippy.txt`。
- `cargo test --offline --locked --workspace`：exit 0、53 通過／0 失敗；`tests.txt`。git-adapter 12 單元＋8 整合、crypto 13、storage 2 單元＋9 整合、journal 9。
- 原版檢查完成後，僅於副本 journal 測試檔追加一個 observational probe，執行 `cargo test --offline --locked -p amagi-journal review_probe -- --nocapture`：exit 0、1 通過，`probes.txt`。該測試通過表示 R2 洩漏確實存在，不是產品驗收成功。
- 使用提升執行本機合成 Git 測試，未連外。未重演主導方七項突變的過程；未保存的歷史突變結果仍為作者陳述，本輪 53／0 不替它背書。
- 版本／hash／diff、四 crate 實作與測試、manifest／journal 契約及 D12–D14 為靜態審閱；R1 為契約順序確認，R2 有額外反例。未做 age CLI 互通、cargo audit、跨行程鎖、ACL、真實 GitHub，也未宣稱完成同步核心或 S04/T03/T04 整體驗收。

## 接手

請主導方逐項攤開評估 R1、R2（採納／部分採納／異議、理由、嚴重度），高風險或有實質取捨者依既定流程呈老爺裁決；寫入 `.amagi/reports/2026-11-26-m1-base-r1-resolution.md` 並附下一步。建議先修發布／journal 契約與祕密邊界、補相應整合測試，再將表中的上層責任列為步驟 5 明確驗收條件。審查方未代填裁決或修改成果。