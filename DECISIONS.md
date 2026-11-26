# Amagi Sync — 技術決策紀錄

> 依據：M0 POC 實測（`poc/`，2026-11-25）。每項標明「已由 POC 驗證」或「僅為提案」。
> 與 `PROJECT_PLAN.md` 有出入之處列於 D03（老爺已於 2026-11-25 核可）。

## D01 age 採 Rust library（`age` crate），不採 CLI ——已由 POC 驗證

- **現況**：本機未安裝 age／rage CLI；`age` crate 0.12.1 可用。
- **取捨**

  | | Rust library | 固定版本 CLI |
  |---|---|---|
  | 執行檔信任 | 隨應用程式編譯，無外部執行檔路徑問題 | 需固定路徑並驗證版本／雜湊 |
  | 明文處理 | 可在行程內流式處理，不必落地 | 透過 pipe 或暫存檔 |
  | 錯誤處理 | 型別化（`NoMatchingKeys`、`InvalidMac`…） | 解析 stderr 與 exit code |
  | 安裝體驗 | 使用者不需另裝工具 | 需隨附或要求安裝 |
  | 成熟度 | crate 自述為 **BETA**；相依套件多（鎖檔共 169 個 crate） | 參考實作，審視較多 |

- **決定**：採 library，版本鎖定 `=0.12.1`。
- **附帶條件（M1 必做）**：與參考 age CLI 互通測試（確保密文可用官方工具離線復原）；`cargo audit`（本機尚未安裝，**未執行**）；評估相依套件面。

## D02 manifest 簽章：Ed25519，先簽後加密，簽原始位元組 ——已由 POC 驗證

- **library**：`ed25519-dalek` 2.2.0，驗證用 `verify_strict`。
- **簽章範圍**：`"amagi-sync/manifest/v1\n"` 前綴（domain separation）＋ `payload_json` 的**原始位元組**。
  接收端先對收到的位元組驗簽，通過才解析 JSON——不依賴 canonical JSON 重新序列化，避開序列化歧義。
- **payload 內含**：`schema_version`、`project_id`、`generation`、`previous_manifest_digest`、物件清單（密文與明文 SHA-256、長度、prerequisites、refs）、`target_refs`、`device_id`、`operation_id`、`created_at`。
- **順序**：sign-then-encrypt。簽章與簽章者 ID 都在密文內，storage 上看不到是哪台裝置發布。
- **信任**：接收端只接受 pin 住的 `device_id → 公鑰`；另檢查 payload 的 `device_id` 與信封簽章者一致。
- **未定**：`ed25519-dalek` 已有 3.0.0。POC 鎖在 2.x（API 已知），M1 再評估升級。

## D03 storage 本機端採「bare 鏡像 + plumbing」——已由 POC 驗證；老爺 2026-11-25 核可

- **企劃原文**：「獨立本機 clone + Git 原生 push/fetch」。
- **POC 做法**：仍是獨立本機 repo、仍用原生 push/fetch，但為 **bare**，以暫時 index 與 `commit-tree` 組 commit，`git push <url> <sha>:refs/heads/main`。
- **理由**
  - 沒有工作目錄，明文不可能誤落其中。
  - 發布失敗不需回復任何東西（無 reset／clean），只留下無人引用的物件。
  - 讀取任何版本的檔案用 `cat-file blob <commit>:<path>`，不需 checkout。
- **代價**：使用者無法直接在檔案總管看到 storage 內容；除錯需靠工具。
- **裁決**：老爺於 2026-11-25 核可採用 bare 鏡像。`PROJECT_PLAN.md` §3「獨立本機 clone」一詞自此解讀為獨立的本機 bare 鏡像；M1 的 `storage-git` 依此實作，並需提供檢視 storage 內容的診斷功能以彌補無法直接瀏覽。

## D04 原子發布與競態：單一 commit + non-force push + 重新計畫 ——已由 POC 驗證

- 密文物件與 manifest 放進同一個 storage commit。
- 被拒後重新 fetch、重新驗證、重新判定狀態、重新組 commit；上限 3 次。不合併他人 manifest。
- 不同專案並發時，重新計畫後以新的 storage head 為 parent（T02）。
- 同一分支並發時，重新計畫會判定為 diverged 並停止（T01）。
- **提案（未驗證）**：GitHub 端另開 branch protection 禁止 force push 與刪除，作為第二道防線。

## D05 專案 repo 只寫隔離 ref ——已由 POC 驗證

- 已發布版本一律進 `refs/remotes/amagi/<branch>`，fetch 不加 `+`（只能 fast-forward）。
- Pull 前寫 `refs/amagi/safety/<branch>` 記錄原位置。
- 分歧時只更新隔離 ref，由使用者以 SourceTree／原生 Git 手動合併。

## D06 狀態判定 ——已由 POC 驗證

- 相同 SHA → equal；`git merge-base` exit 1 → unrelated；否則 `rev-list --left-right --count A...B`。
- 另以 `merge-base --is-ancestor` 交叉檢查，不一致即報錯。不使用日期。

## D07 完整性檢查順序 ——已由 POC 驗證

密文 SHA-256（解密前）→ age 解密 → 明文 SHA-256 與長度 → `git bundle verify` → fetch。
任何一步失敗即停止。一般流程（成功與可回傳的錯誤路徑）會嘗試清理明文暫存檔，但這不是保證：刪檔失敗會被忽略，寫檔中途失敗、panic、行程崩潰時可能殘留。正式版須另做啟動清理與 ACL（S07），不得沿用「一定會刪除」的說法。

## D08 manifest 攜帶完整物件鏈 ——POC 權宜做法，M1 須重新設計

- POC 的 manifest 列出從完整 bundle 起的所有增量，每次發布增長一筆（最終執行實測：第 7 代時 manifest.age 為 4059 B）。
- 問題：無限增長；新裝置必須重放整條鏈；撤銷或新增裝置後舊物件的 recipients 不會改變。
- **提案**：定期發布新的完整 checkpoint（以當前 recipients 加密），manifest 只保留最近一個 checkpoint 之後的鏈。

## D09 Git 執行環境隔離 ——POC 做法，正式版待定

- POC 以 `GIT_CONFIG_GLOBAL=<空檔>`、`GIT_CONFIG_NOSYSTEM=1`、`GIT_TERMINAL_PROMPT=0`、`LC_ALL=C` 執行所有 Git。
- 正式版對**專案 repo**不能一律忽略使用者 config（例如 `safe.directory`、憑證設定），需逐項決定。
- POC 從 PATH 解析 `git`（可用 `AMAGI_POC_GIT` 指定）；「固定可信執行檔路徑」**尚未實作**。

## D10 POC 以 Rust 撰寫

- 與正式技術棧一致，直接驗證 library 選型；`gitx`／`crypto`／`sync` 可作為 M1 crate 的起點（需重寫錯誤型別與流式處理）。

## D11 「從未發布」與「曾信任、現在缺失」分開處理 ——審查 r1 的 R1；老爺 2026-11-25 裁決採做法 A；已由 POC 驗證

- **緣由**：Codex r1 審查重現——已信任的 manifest（或 storage 分支）消失時，舊程式視為首次發布，落後裝置會以合法簽章把遠端重新發布成舊版本，之後才報錯。
- **決定**：遠端看起來沒有此專案的發布時，先問「本機是否曾信任過」。曾信任即回傳 `trusted state missing` 錯誤，Status／Pull／Push 都在計畫階段停止；不建立 bundle、不 push。
- **POC 的判斷依據（做法 A）**：行程記憶體中的 `last_trusted`，加上專案 repo 內既有的 `refs/remotes/amagi/<branch>`。後者在行程重啟後仍在，POC 以「清空記憶體狀態」的變體驗證。
- **未採做法 B**（在 POC 實作持久化）：會讓 POC 長成半個正式實作。
- **M1 必做**：信任狀態持久化（最後可信 generation、digest、storage head、專案註冊資訊）。amagi ref 只是輔助訊號，使用者可刪除，新的 clone 也沒有。
- **重新初始化**：只能經由明確的復原流程，不得因遠端為空而自動發生。checkpoint（D08）設計時同樣不得成為繞過 generation 檢查的入口。
- **驗證**：四個負向案例在修正前皆失敗、修正後皆通過；G01 與 T02 的首次發布未退化（見 `TASKS.md` R1 段）。

## D12 checkpoint 與 manifest 壓縮 ——老爺 2026-11-26 核可（M1 計畫一併核准）；未實作

- 新增或撤銷裝置時，**強制**發布一份新的完整 checkpoint（以當時的 recipients 加密）。其餘時候是否定期發布，於 M1 實作時依實測大小再定。
- manifest 只列最近一份 checkpoint 及其後的增量；更早的物件留在 storage 歷史中，不再列入。
- checkpoint 發布仍走一般 generation 檢查（generation + 1、`previous_manifest_digest` 鏈接），不得成為繞過回滾檢查的入口（D11）。

## D13 新增裝置取得舊歷史 ——老爺 2026-11-26 核可；未實作

- 由既有可信裝置發布新的完整 checkpoint，新裝置從該 checkpoint 起還原。
- 舊物件不重新加密：新裝置只能讀 checkpoint 之後的物件，這是預期行為。
- 被撤銷的裝置仍可讀撤銷前已取得的舊密文（企劃 §6 已載明），不宣稱可追回。

## D14 Git 版本下限 ——老爺 2026-11-26 核可；已實作（`git-adapter` 的 `GitExe`）

- 程式啟動時檢查 Git 版本，低於 **2.45.0** 拒絕執行，並說明原因。
- 公司電腦為 2.45.1，符合；建議兩台電腦都升級至當前穩定版。家中電腦版本待確認。
- 風險 17（fetch 不加 `+` 的跨版本行為）不依賴版本下限解決，改以顯式 ancestry 驗證與帶 old OID 的 `update-ref` 處理（M1 步驟 3）。

## D15 Pull 快轉不執行使用者 Git hook ——老爺 2026-11-26 裁決；已實作

- Amagi 的 Pull 是同步動作，不是開發動作：`merge --ff-only` 一律以空的 hooks 目錄執行（`-c core.hooksPath=<空目錄>`），不執行專案內的 `post-merge` 等 hook。
- 專案 repo 上的其他命令（rev-parse、bundle、fetch 等）同樣停用 hook 與 fsmonitor（審查 A1）。
- `EngineConfig.run_user_hooks` 保留為設定項，預設 false；日後若要按專案開啟，需另行設計 UI 並明示風險。
- 證據：`crates/sync-core/tests/sync.rs` 的 `a1_user_hooks_do_not_run_by_default`；突變檢查拿掉停用設定時該測試失敗。

## D16 撤銷裝置的歷史簽章：只認本機已接受的信任點 ——老爺 2026-11-26 裁決（方案 A）；已實作

- **緣由**：審查 m1-core r1 的 R1——撤銷曾簽署最新 manifest 的裝置後，本機因不再信任其公鑰而無法驗證既有版本，整個專案無法同步、也無法輪替。
- **決定**：撤銷時把該裝置公鑰移入可信清單的 `revoked`（keystore），之後：
  - 不再加密給它，也不接受它的新發布。
  - 它簽署的 manifest，只有在 digest 等於本機 journal 已持久化的信任點時才承認（本機在撤銷前已親自驗證過），可作為輪替新 checkpoint 的基礎。
  - 它簽署、但本機從未接受的版本（例如撤銷前剛發布、本機還沒 Pull）一律拒絕，回報 `RevokedSigner`，工作區不動；需另行設計明確的復原指令（M2／M3），不自動處理。
- **未採**：方案 B（撤銷前的簽章一律接受）——裝置遺失或外洩時，撤銷前的內容未必可信；方案 C（撤銷前強制輪替）——撤銷變成跨專案、需連網的多步交易。
- 證據：`crates/sync-core/tests/sync.rs` 的 `core_r1_*` 三項；突變拿掉「只認信任點」或「驗簽納入撤銷公鑰」皆被抓到。

## 待老爺決策

| # | 議題 | 天城建議 |
|---|---|---|
| 1 | D03：storage 本機端用 bare 鏡像 | **已定案：採用**（2026-11-25） |
| 2 | D08：checkpoint 與 manifest 壓縮策略 | **已定案**（2026-11-26）→ D12 |
| 3 | 新增裝置如何取得舊歷史 | **已定案**（2026-11-26）→ D13 |
| 4 | Git 版本下限 | **已定案**（2026-11-26）→ D14 |
| 5 | 真實 GitHub Private 測試 repo | M1 步驟 9 前需要老爺提供一個明確核准的個人測試 repo |
