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

## D17 M2 先行與桌面程式技術選擇 ——老爺 2026-11-27 核可；未實作

- **順序調整**：M1 步驟 9（真實 GitHub）、10（SourceTree）需老爺參與，改為穿插進行；M2 先開工。偏離 AGENTS.md「先核心／CLI 再 UI」的理由：本機核心驗證已完成（116 項測試、三段審查），UI 只透過共用服務層呼叫引擎，真實 GitHub 驗證若發現問題，主要影響保管庫連線層。M2 內仍先補引擎（A 段）再做介面（B 段）。
- **Private 驗證（S09）**：未登入呼叫 GitHub API 查 repo——回 200 且為 public 即阻擋；回 404 時，再以使用者現有 Git 認證 `ls-remote` 成功，判定「存在且非公開」。不另外保存 GitHub token；任何一步無法確認即禁止上傳。實機驗證與 M1 步驟 9 合併。
- **安裝程式**：NSIS，使用者層級安裝、免系統管理員。
- **套件**：同意安裝 `tauri-cli` 與前端 npm 依賴（B 段開始時）。
- **用語**：`docs/UI_DESIGN.md` §9 四項維持原型現況。

## D18 多分支 allowlist 與選定 tag（G07）——老爺 2026-11-30 核可（含下列實作調整）；已實作，待交叉審查

- **allowlist**：專案層級，分支至少一個、tag 可為空；只有 allowlist 內的本機 ref 會被發布。名稱不得只有大小寫不同。
- **接收端**：manifest 的 ref 集合必須在本機 allowlist 內，否則 Fetch 停止並列出缺少的 ref，不寫任何 ref。已發布的 ref 不得消失，已發布的 tag 不得改指向。
  - 未採「接收端照單全收、allowlist 只管發布」：完整 checkpoint 的 bundle 內 ref 名稱取自本機 ref，本機沒有對應分支的裝置將無法產生 checkpoint（也就無法在該機完成裝置撤銷後的輪替）。
- **Push**：逐 ref 獨立；可發布者一次發布成同一代，受阻者（behind／diverged／unrelated／tag 衝突）略過並逐項回報，其已發布 tip 不變。
- **tag**：只在指向的 commit 位於已發布分支歷史內時可發布；發布後不可移動；本機同名不同值視為衝突，不發布也不覆寫。
- **指標型 bundle**：ref 的 tip 已在已發布歷史內時，以「排除該 commit 的 parents」另打小 bundle；該 commit 無 parent 時整次發布退回完整 checkpoint。
- **checkpoint 前提**：所有已發布 ref 在本機須為 equal／ahead（tag 為相同值），否則不進行並指出受阻的 ref。
- **Pull**：逐 ref 獨立、不切換分支。checkout 中的分支維持 `merge --ff-only`；其他分支先寫安全 ref 再以帶舊值的 `update-ref` 快轉，本機沒有就建立；被其他 worktree checkout 者拒絕；tag 沒有就建立、不同值不覆寫。
  - 此項改變 M1 行為：原本不在選定分支上一律拒絕（`RefusedNotOnBranch`）。
- **新機還原**：以 manifest 的 ref 集合作為該機 allowlist；checkout 的分支由呼叫端指定。
- **格式版本**：manifest `SCHEMA_VERSION` 維持 1（尚無對外發布版本）；journal `user_version` 升 2。
- **實作調整（老爺 2026-11-30 一併核可）**：
  - 退回完整 checkpoint 的條件為「root commit，或與已發布歷史無共同祖先」。
  - 退回 checkpoint 被「checkpoint 前提」擋住、且非因收件者改變時：只略過該些 ref，其餘照常增量發布。
  - 指標型 bundle 一個 commit 一包，同一代可有多個物件。
  - 新機還原的 allowlist 取「已登記 ∪ manifest」。
  - `target_refs` 至少要有一個分支（不能只有 tag）。
  - `RefusedNotOnBranch` 變體保留但不再產生。
  - Git 2.45.1 實測修正兩項推論：annotated tag 的 commit 已發布時也走指標型 bundle；其他 worktree 的 checkout 須以 `git worktree list` 自行偵測。

## D19 批次與離線快取（T07、T08）——老爺 2026-11-30 核可（含下列實作調整）；已實作，待交叉審查

- **快取內容**：journal 另存每個專案「最後一次成功確認」的已發布 ref 集合、generation、storage head 與確認時間（schema v3）。只在 Fetch 完整通過驗證後寫入，與信任點同步前進；失敗的 Fetch 不寫。
- **快取用途僅限顯示**：Push／Pull／Fetch 的任何判斷都不讀快取；離線時這三個動作照舊以連線錯誤失敗（M1 的 T08 行為不變）。
- **離線狀態**：引擎提供不連網的狀態查詢——本機狀態即時計算、已發布狀態取自快取，結果一律帶「未確認」標記與最後確認時間。從未確認過的專案沒有快取，照舊回報錯誤。
- **只有連不上保管庫才退回快取**：竄改、回滾、信任狀態缺失、已撤銷簽署者等錯誤一律照常報錯，不得以快取遮蓋。
- **批次**：
  - 先出計畫：逐專案列「將執行」或「略過＋原因」；計畫只是預告，實際結果以執行為準。
  - 執行：整個批次只取一次互斥鎖，逐專案依序執行；單一專案失敗或被拒不中止其餘專案。
  - 結果：逐專案列出，彙總分為成功／部分完成／無變化／被拒／失敗／略過；只要有部分完成、被拒或失敗，就不得呈現為全數成功，CLI exit code 亦非 0。
- **CLI**：新增 `batch <push|pull|fetch>`（`--plan` 只出計畫）；`status` 離線且有快取時印出標記「未確認」的快取狀態，exit code 維持與現行離線錯誤相同。
- **實作調整（老爺 2026-11-30 一併核可）**：
  - 出計畫時以連網 status 預告，會前進隔離 ref、信任點與快取；不發布、不動分支與工作區。
  - 「略過」只用於尚未發布的專案；有未提交變更歸被拒；未登記或目錄不存在歸失敗。
  - 批次 Fetch 成功不分「有更新」與「無變化」。
  - Push 後的快取更新沿用發布後的讀回確認，不另寫入。
  - 「連不上保管庫」涵蓋 `ls-remote`／`fetch` 指令失敗的所有原因（含認證失敗、位址錯誤），僅影響顯示。

## D20 裝置生命週期（D12、D13、D16 後續）——天城 2026-11-30 擬定，待老爺確認；已實作；交叉審查 r1 後依老爺 2026-12-01 裁決調整（見末項），設計整體仍待老爺確認

- **現況**：收件者改變時，下一次 Push 會自動發布完整 checkpoint（D12 已於 M1 實作）；缺的是「看得見哪些專案還沒輪替」「一次輪替全部」「新裝置的信任起點」「信任清單如何傳到其他裝置」「已撤銷簽署者版本的復原」。
- **待輪替狀態**：專案最新物件的收件者與本機可信清單不同時，狀態標為「待輪替」，並列出多出與缺少的裝置（例如「仍加密給已撤銷裝置 X」）。新增或撤銷裝置後的輸出列出受影響專案。
- **輪替指令**：對所有待輪替專案執行 Push（沿用批次與 D18 的規則）。不另設「只輪替、不發布新 commit」的模式——checkpoint 的 bundle 取自本機分支，本機領先的 commit 會一併發布，計畫中須明示；本機落後或分歧的專案無法在本機輪替，如實列為受阻。
  - 撤銷不自動輪替（D16 已否決「撤銷即跨專案連網交易」）；未輪替前狀態持續顯示待輪替。
- **信任清單檔**：可信裝置匯出一份以自身 Ed25519 簽章的檔案，內容為完整可信清單（裝置、復原金鑰公鑰、已撤銷）、保管庫 URL、各專案的信任錨點（generation、manifest digest、storage head）與 allowlist。不含任何祕密。
  - 新裝置加入：匯入時須輸入簽署裝置的指紋（與配對相同的人工核對），通過後採用整份清單並保存錨點；本機必須在清單的裝置之列。
  - 既有裝置更新：簽署者已是本機可信裝置時可直接匯入，用以同步新增與撤銷。
  - 單向規則：本機已撤銷的裝置不因匯入而恢復；不得移除本機自己；簽章或格式不符即整份拒絕、不做部分套用。
- **新裝置信任錨點（補 S04）**：有錨點的專案，首次信任時 manifest 鏈必須經過錨點（同 generation 的 digest 相同、且目前版本不早於錨點），否則拒絕；沒有錨點者維持 TOFU 並在結果中標明。
- **已撤銷簽署者的版本（D16 後續）**：
  - 檢視指令：不改任何狀態，列出該版本的簽署裝置、generation、digest、各 ref 的 SHA，以及自信任點起有幾個版本由已撤銷裝置簽署。
  - 接受指令：須輸入完整 manifest digest；只接受自信任點到該 digest 為止、鏈接連續的版本，之後由已撤銷裝置簽署的版本仍拒絕；記入本機操作紀錄。
  - 不提供「捨棄已撤銷裝置的版本」的自動流程：那需要改寫保管庫歷史，其他裝置會視為回滾；列為已知限制，留待 M3。
- **交叉審查 r1 後的調整（老爺 2026-12-01 裁決「依建議修正」）**：
  - 匯入由「採用整份清單」改為「新增合併＋撤銷聯集」：匯入只會加入裝置、復原金鑰與撤銷紀錄；清單缺席不等於移除，要移除裝置必須明確撤銷。原因：有效的舊清單檔重放會靜默移除較新加入的成員（R4）。
  - 有信任錨點的專案，遠端分支或 manifest 消失時不得視為「從未發布」，須在寫入前拒絕（R1）。
  - 匯入中途失敗後，以同一份清單重試須能完成（保管庫設定冪等，R2）。
  - Pull 更新未 checkout 的本機分支時，更新前一刻與更新後各重查一次 checkout 狀態（R3 方案甲）；殘餘時間差為已知限制。

## 待老爺決策

| # | 議題 | 天城建議 |
|---|---|---|
| 1 | D03：storage 本機端用 bare 鏡像 | **已定案：採用**（2026-11-25） |
| 2 | D08：checkpoint 與 manifest 壓縮策略 | **已定案**（2026-11-26）→ D12 |
| 3 | 新增裝置如何取得舊歷史 | **已定案**（2026-11-26）→ D13 |
| 4 | Git 版本下限 | **已定案**（2026-11-26）→ D14 |
| 5 | 真實 GitHub Private 測試 repo | **已定案**（2026-12-01）：老爺提供 `Racious/amagi-sync-store`，已以合成專案實測 |
| 6 | D18：多分支與 tag 的十一項設計決定（接收端嚴格比對 allowlist、Pull 可快轉非 checkout 分支、tag 不可移動等） | **已定案：採用**（2026-11-30，含實作調整） |
| 7 | 已發布的 ref 能否從 allowlist 移除 | 目前允許（移除後該機 Fetch 停止）；建議改為禁止 |
| 8 | Pull 中途某 ref 更新失敗時的回報 | 目前整體回錯、先前已更新者不復原；建議維持不復原，但在結果中列出已更新的 ref |
| 9 | D19：批次與離線快取的設計（快取只供顯示、只有連線失敗才退回快取、批次不因單一專案失敗而中止） | **已定案：採用**（2026-11-30，含實作調整） |
| 10 | D20：裝置生命週期的設計（輪替沿用 Push 規則、已簽署的信任清單檔、新裝置信任錨點、已撤銷簽署者版本只提供「明確接受」） | 依 D20 內容採用；老爺可逐項否決 |
