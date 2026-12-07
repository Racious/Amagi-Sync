# Amagi Sync — 任務與驗收紀錄

## M0 技術可行性驗證（2026-11-25）

### 如何重跑

在 `amagi-sync/` 目錄下一道指令：

```powershell
cargo run --manifest-path poc/Cargo.toml
```

- 每次執行在 `poc/work/run-<時間>-<pid>/` 建立全新隔離目錄（不刪除舊的；可手動移除 `poc/work/`）。
- 結果摘要寫入 `poc/evidence/<run 編號>-summary.txt`，每一道 git 指令與輸出寫入 `poc/evidence/<run 編號>-run.log`；重跑不會覆寫先前的證據。
- `poc/evidence/LATEST.txt` 只記最近一次的 run 編號與結果，是指標、不是證據。
- 任何檢查點失敗時 exit code 為 1。
- 執行期間不連線任何網路；首次建置時 cargo 會從 crates.io 下載相依套件。

### 工具版本（實測）

| 工具 | 版本 | 備註 |
|---|---|---|
| Git | 2.45.1.windows.1 | 從 PATH 解析（`/mingw64/bin/git`） |
| rustc／cargo | 1.95.0／1.95.0 | `stable-x86_64-pc-windows-msvc` |
| age CLI | **未安裝** | `age`、`age-keygen`、`rage` 皆不在 PATH |
| `age` crate | 0.12.1 | 鎖定 `=0.12.1`；`age-core` 0.12.0 |
| `ed25519-dalek` | 2.2.0 | crates.io 另有 3.0.0，未採用 |
| `x25519-dalek`／`curve25519-dalek`／`chacha20poly1305` | 2.0.1／4.1.3／0.10.1 | age 的相依 |
| `sha2`／`rand`／`serde_json`／`uuid` | 0.10.9／0.8.8／1.0.154／1.29.3 | |
| cargo-audit | **未安裝** | dependency audit 未執行 |

### 任務清單

- [x] 檢查工具版本
- [x] 建立 `ARCHITECTURE.md`、`DECISIONS.md`、`TASKS.md`
- [x] `poc/`：合成 repo + 本機 bare storage 的隔離 POC（Rust，約 2,860 行）
- [x] 完整／增量 bundle，A→B→A 三輪往返
- [x] age 加解密、錯誤金鑰、撤銷
- [x] equal／ahead／behind／diverged／unrelated 判定
- [x] storage non-force push 競態（決定性交錯 + 真實雙執行緒）
- [x] 密文／manifest／簽章竄改
- [x] 審查 r1 必要修正 R1：曾信任的 manifest／storage 分支消失時拒絕重新初始化，並補負向案例
- [ ] SourceTree Custom Actions POC（企劃 M0 項目；**不在本次任務範圍，未做**）
- [ ] 真實 GitHub Private repo 測試（需老爺提供核准的測試 repo）

### 驗收結果（本次指定七項）

下方證據取自 `poc/evidence/run-1795597116-40540-summary.txt` 與 `run-1795597116-40540-run.log`：71 個檢查點、失敗 0、git 呼叫 2463 次（含審查 r1 的 R1 修正與 7 個新檢查點）。這一次由主導工作階段重跑驗證時產生；下方證據數值皆取自這兩個檔案。

執行歷程：R1 修正前的版本共跑四次，皆 64／0；加入 R1 負向案例後、修正前跑一次為 71／4（四個負向檢查點如預期失敗）；修正後共四次皆 71／0：`run-1795596891-10704`（M0 工作階段）、`run-1795597116-40540`（主導工作階段）、`run-1795597616-25160`（M0 工作階段的穩定性重跑，僅留摘要 `run-1795597616-25160-summary.txt`，git 呼叫 2453 次，真實並行段為 A 勝）、`run-1795597869-31740`（證據檔改為帶 run 編號後的首次執行，摘要與 log 皆在）。`run-1795596891-10704` 的證據檔已在改名機制之前被覆寫，未保留。各次執行的隨機值（物件 ID、密文大小、storage commit SHA）互不相同。Codex 審查方另在獨立副本重跑修正前版本，亦為 64／0。

| ID | 結果 | 檢查點 | 範圍說明 |
|---|---|---|---|
| G01 | **PASS** | 8／8 | 完整 bundle、空目錄還原、整條物件鏈（1 完整 + 13 增量）重建 |
| G02 | **PASS** | 19／19 | 三輪 B→A、A→B，共 6 次增量 |
| G04 | **PASS** | 6／6 | 五種狀態皆實際構造 |
| S01 | **PASS** | 7／7 | 正確／錯誤／撤銷金鑰 |
| S02 | **PASS** | 9／9 | 7 種竄改 + 對照組 |
| T01 | **PASS** | 6／6 | 以測試掛勾製造決定性交錯（非牆鐘時間的同時） |
| T02 | **PASS** | 6／6 | 決定性交錯 + 真實雙執行緒同時 push |
| R1（審查補強） | **PASS** | 7／7 | 非 `ACCEPTANCE.md` 編號；曾信任的 manifest／storage 分支消失時的拒絕路徑 |

以上皆為**本機合成資料 + 本機 bare repo** 的結果。依 `ACCEPTANCE.md`，不得替代實際 Windows 兩機／GitHub／SourceTree 測試。

### 證據

以下輸出摘自 `poc/evidence/run-1795597116-40540-summary.txt` 與 `run-1795597116-40540-run.log`（路徑前綴 `…\run-1795597116-40540\` 省略）。
commit 時間由 git 呼叫序號決定：程式不變時前段 SHA 相同，但程式改動或競態勝負會改變呼叫次數，連帶改變其後的 SHA。storage 的 UUID、物件 ID、commit SHA、密文大小每次不同。

#### G01 初次完整 bundle，新裝置還原

```
[A] $ git bundle create "…\tmp-A\push-23aa….bundle" refs/heads/main          exit=0
[B] $ git fetch --no-tags "…\tmp-B\pull-23aa….bundle" refs/heads/main:refs/remotes/amagi/main
     * [new branch]      main       -> amagi/main
[A] $ git fsck --full --strict                                                exit=0
```

```
[PASS] 首次發布為完整 bundle，僅含 allowlist ref — Published { generation: 1, kind: "full" } bundle=5438B pack物件=15 (rev-list --objects main=15) heads=["refs/heads/main"]
[PASS] 新裝置（空目錄）Pull 還原 — Initialized("8152d433a60629cbe175eeb5c3b6773caeea1633")
[PASS] A 與新裝置 B — commit A=8152d433 B=8152d433 | tree d1c4a6f9=d1c4a6f9 | amagi-ref 8152d433/8152d433 | fsck A=true B=true
[PASS] B 只得到選定 refs — B refs=[refs/heads/main, refs/remotes/amagi/main] private-wip commit ac4c3cb2 存在於 B=false
[PASS] 工作區檔案內容雜湊一致（含 binary、中文空格路徑）
[PASS] 空目錄由整條物件鏈還原 — manifest gen=14 物件鏈長度=14（1 完整 + 13 增量）
[PASS] A 與全新還原 — commit A=49e84f5f B=49e84f5f | tree 6005240e=6005240e | fsck A=true B=true
```

A 端另有未選取的 `private-wip` 分支與 `v-local-only` tag，確認其 commit 未出現在 B。

#### G02 A→B→A 多輪增量

```
[B] $ git bundle create "…\tmp-B\push-5157….bundle" 8152d433a60629cbe175eeb5c3b6773caeea1633..refs/heads/main
[A] $ git bundle verify "…\tmp-A\pull-5157….bundle"
    The bundle contains this ref:
    ed390503890e90ec91bea212cf6157731f6227ff refs/heads/main
    The bundle requires this ref:
    8152d433a60629cbe175eeb5c3b6773caeea1633
[A] $ git merge --ff-only refs/remotes/amagi/main
    Updating 8152d43..ed39050
    Fast-forward
```

| 輪次 | 方向 | generation | bundle 大小 | pack 物件數 | `BASE..ref` 必要物件 | 全歷史物件 |
|---|---|---|---|---|---|---|
| 1 | B→A | 2 | 504 B | 4 | 4 | 19 |
| 1 | A→B | 3 | 867 B | 8 | 8 | 27 |
| 2 | B→A | 4 | 496 B | 4 | 4 | 31 |
| 2 | A→B | 5 | 863 B | 8 | 8 | 39 |
| 3 | B→A | 6 | 498 B | 4 | 4 | 43 |
| 3 | A→B | 7 | 813 B | 8 | 8 | 51 |

- 每次 Pull 皆為 `FastForwarded`，之後雙方 commit SHA、tree SHA、隔離 ref 相同且 fsck 通過（6 次比對全過）。
- 「只傳必要物件」的依據：bundle 內 pack 標頭的物件數等於 `git rev-list --objects --count BASE..ref`。
- 結尾：`commit 數 A=13 B=13 預期=13；merge commit A=0 B=0；rev-list 完全相同=true`。

#### G04 狀態判定

```
[B] $ git rev-list --left-right --count ed390503…...8152d433…        →  1	0
```

```
[PASS] equal — A=Some(Equal) B=Some(Equal)
[PASS] ahead — A=Some(Ahead(1))
[PASS] behind：Push 被拒、repo 不變 — B=Some(Behind(1)) push=RefusedBehind(1) 前後快照相同=true
[PASS] behind → Pull fast-forward → equal — B=Some(Equal)
[PASS] diverged：Pull 只 fetch 到隔離 ref、不自動合併、不覆蓋 — A=Some(Diverged(1, 1)) pull=RefusedDiverged(1, 1) refs/remotes/amagi/main=a1abb6b2（B 的 commit）工作區不變=true
[PASS] unrelated：Push 與 Pull 皆拒絕，本機不被覆蓋 — U=Some(Unrelated) push=RefusedUnrelated pull=RefusedUnrelated 工作區不變=true
```

「不變」的比對內容：HEAD、`refs/heads/main`、tree、`git status --porcelain`、工作區全部檔案的 SHA-256。

#### S01 正確／錯誤／撤銷金鑰

```
[PASS] 正確金鑰可解密 manifest 與 bundle，明文 digest 相符 — manifest.age 4144B、object 1338B
[PASS] 錯誤金鑰解密安全失敗（無部分明文） — manifest → "age decrypt: NoMatchingKeys"；object → "age decrypt: NoMatchingKeys"
[PASS] 未配對裝置 Pull 被拒，repo 保持空白 — err="manifest decrypt failed: age decrypt: NoMatchingKeys" head=(unborn) refs=''
[PASS] 撤銷後 C 無法解密新 manifest 與新 bundle — 撤銷前 C 可解 gen7=true；gen8 manifest → NoMatchingKeys；新 object → NoMatchingKeys；B 仍可解=true
[PASS] （已知限制）撤銷前的舊密文 C 仍可解
[PASS] 撤銷後 B 正常 Pull；A／B 仍一致
```

#### S02 密文、manifest、簽章竄改

做法：複製 storage（`git clone --bare`），在副本上以新 commit 置換檔案，讓 B 對副本 Pull。B 當時落後一代，確實需要下載。

| 竄改 | 拒絕訊息 | B 的 HEAD／refs／status／檔案雜湊 | 殘留明文 |
|---|---|---|---|
| 密文物件翻轉 1 bit | `ciphertext digest mismatch: object 2c0b8ced…` | 不變 | 0 |
| 密文物件截斷一半 | `ciphertext digest mismatch: object 2c0b8ced…` | 不變 | 0 |
| manifest.age 標頭翻轉 1 bit | `manifest decrypt failed: age decrypt: InvalidMac` | 不變 | 0 |
| manifest.age 內文翻轉 1 bit | `manifest decrypt failed: age payload: decryption error` | 不變 | 0 |
| 改 payload、保留原簽章 | `manifest signature verification failed` | 不變 | 0 |
| 冒用 A 的 device_id、以攻擊者金鑰簽章，並附惡意 bundle | `manifest signature verification failed` | 不變 | 0 |
| 未核准的簽章者 | `untrusted signer: dev-evil` | 不變 | 0 |

- 後三項的密文皆為**合法 age 密文**（攻擊者知道公鑰即可產生），僅因簽章被擋下；惡意 commit 未進入 B 的物件庫。
- 對照組：指回未竄改的 storage 後 B 正常 fast-forward，與 A 一致。

#### T01 兩裝置同時 Push 同一分支

```
[A] $ git push --porcelain "…/storage-remote.git" 43ace05f…:refs/heads/main      exit=1
    !	43ace05f…:refs/heads/main	[rejected] (fetch first)
```

```
[PASS] B 成功；A 被拒 → 重新 fetch → 判定分歧 → 安全拒絕 — B=Published { generation: 13 } A=RefusedDiverged(1, 1) A嘗試次數=2
[PASS] storage 只前進一代、指向 B 的 commit；A 被拒的發布未進入遠端 — manifest gen=13 target=a1abb6b2 (B=a1abb6b2)；storage commit 數=15；A 被拒 commit 存在於遠端=false
[PASS] A 的分支、工作區、index 未被改動 — main 仍為 85900ef9
[PASS] 使用者手動 merge 後：A 轉為 ahead 並可 Push，B fast-forward — A=Some(Ahead(2)) prerequisites=["a1abb6b2", "3fb3b797"]
[PASS] 手動合併並同步後 A／B 一致 — commit A=49e84f5f B=49e84f5f
[PASS] 最終 commit 數符合預期（唯一的 merge commit 為使用者手動建立） — commit 數=21 預期=21
```

交錯方式：A 依舊 head 完成計畫後，測試掛勾讓 B 完整發布，A 才 push。這是決定性重現，不是兩個行程真的同時執行。

#### T02 不同專案並行 Push

```
[A] $ git push --porcelain "…/storage-remote.git" 3d4ca2d2…:refs/heads/main      exit=1
    !	3d4ca2d2…:refs/heads/main	[remote rejected] (failed to update ref)
    remote: error: cannot lock ref 'refs/heads/main': is at 88e577f3… but expected 6e4e6cf0…
```

```
[PASS] B（專案二）先成功；A（專案一）被拒後重算 storage HEAD 並成功 — B=Published { generation: 1, kind: "full" } A=Published { generation: 11, kind: "incremental" } A嘗試次數=2 拒絕訊息="[rejected] (fetch first)"
[PASS] 兩專案 manifest 皆存在且可驗證，storage 歷史線性 — 專案一 gen=11 專案二 gen=1 storage commit 數=12 merge=0
[PASS] 真實同時 push：恰一方成功、另一方被拒 — A=false B=true
[PASS] 敗方重新計畫後成功；兩專案 manifest 均未遺失 — 專案一 gen=12 專案二 gen=2 storage commit 數=14 merge=0
[PASS] 並行後專案一 B Pull 正常；A／B 一致
```

真實並行段：兩個執行緒以 `Barrier` 同步後各自 push 依同一 head 計畫好的 commit。九次執行皆恰一方成功（M0 工作階段八次、主導工作階段一次；有留下記錄的勝方為五次 B、一次 A，其餘三次只確認該檢查點通過）；未做大量重複的壓力測試。

#### R1 曾信任的 manifest／storage 分支消失（審查 r1 必要修正）

缺陷（Codex r1 審查發現）：已信任的 manifest 或 storage 分支消失時，舊程式回報「尚未發布」，落後裝置的 Push 會以完整 bundle、generation 1 重新發布舊版本，遠端被改動後才報錯。

修正（`poc/src/sync.rs`）：
- `read_manifest`（約 335–345 行）：manifest 不存在時，若記憶體中已有此專案的可信 generation 即回傳錯誤。
- 新增 `ensure_never_trusted`（約 379–396 行），由 `fetch_project` 在「storage 分支不存在」與「manifest 不存在」兩處呼叫（約 407、411 行）：記憶體可信狀態或既有 `refs/remotes/amagi/<branch>` 任一存在即拒絕。
- Status／Pull／Push 都經過 `fetch_project`，因此在計畫階段即停止，不會建立 bundle 或 push。真正的「從未發布」（兩者皆無）維持原行為。

案例做法：A 發布 generation 15；B 只做 Status，已信任 generation 15 但分支落後一版。接著在 storage 副本上製造破壞，讓 B 對副本依序執行 Status、Pull、Push。每種破壞各測兩種信任來源：記憶體可信狀態仍在；模擬重啟（清空記憶體狀態，只剩既有 amagi ref）。

| 案例 | 修正前 | 修正後 |
|---|---|---|
| manifest 被刪、密文物件保留（記憶體狀態） | **FAIL**：status=`Ok(None)`、pull=`NothingPublished`；push 後才報 `manifest rollback: generation 1 < 可信 15`；storage HEAD `4ac9c8b3→493dff2f` | **PASS**：三者皆 `trusted state missing`；storage HEAD `2937b1a6→2937b1a6` |
| manifest 被刪、密文物件保留（模擬重啟） | **FAIL**：status、pull 同上；push 後報「已發布 ref 非 fast-forward」；storage HEAD `d50a49da→40a0c3e9` | **PASS**：三者皆 `trusted state missing`；storage HEAD `907f3a45→907f3a45` |
| storage 分支消失（記憶體狀態） | **FAIL**：push 重新建立分支，storage HEAD `None→14d17243` | **PASS**：三者皆 `trusted state missing`；storage HEAD `None→None` |
| storage 分支消失（模擬重啟） | **FAIL**：push 重新建立分支，storage HEAD `None→fc1e5bd4` | **PASS**：三者皆 `trusted state missing`；storage HEAD `None→None` |

- 修正前後皆成立：可信 generation／digest 不變、B 的 HEAD／refs／status／檔案雜湊不變、無殘留暫存。修正前失敗的原因是 Status／Pull 未報錯，且 storage HEAD 被我方推進。
- 修正後另由 log 確認：四個受害鏡像（`mirror-B-r1-*`）沒有任何 `git push`、`hash-object`、`commit-tree`；R1 段只有 A 的那一次正常發布呼叫 `bundle create`。
- 前置與對照組（3 個檢查點）：B 確為 `Behind(1)` 且可信 generation=15；真正的 storage 未受影響，B 事後正常 fast-forward 並與 A 一致。
- 未退化：G01 首次發布與 T02 新專案首次並行發布維持通過（兩者皆無可信狀態、無 amagi ref）。
- 錯誤訊息只出現在 `*-summary.txt`；`*-run.log` 只記 git 指令，不記回傳的錯誤字串。
- 修正前的失敗輸出未保留在 `poc/evidence/`（已被修正後的執行覆寫），上表「修正前」欄為當次執行（`run-1795596817-15100`）的實際輸出抄錄；「修正後」欄取自 `run-1795597116-40540-summary.txt`。

### 附帶檢查（非完整驗收，僅 POC 層級）

| ID | 結果 | 說明 |
|---|---|---|
| S05（部分） | PASS | storage 全歷史 34 個 blob：路徑皆在 allowlist、皆以 `age-encryption.org/v1` 開頭、不含合成明文標記／專案目錄名／`refs/heads`／`AGE-SECRET-KEY`／`git bundle`；commit 訊息皆為 `amagi-sync: publish`。只比對已知標記，不等於完整的秘密掃描 |
| S07（部分） | PASS | 流程結束後暫存目錄無殘留檔案。未測 crash recovery、ACL、非同步目錄 |
| storage fsck | PASS | `git fsck --full --strict`；storage commit 數（17）等於成功發布次數 |

### 其餘驗收項

| ID | 結果 | 原因 |
|---|---|---|
| G03 | NOT RUN | 未建立 origin／Gitea 情境 |
| G05 | NOT RUN | Pull 的 dirty 檢查已寫入 POC 但未以測試觸發；Push 的未提交警告未實作 |
| G06 | NOT RUN | 僅含 binary 與中文空格路徑的新增；刪檔、rename、注入字元未測 |
| G07 | NOT RUN | 僅單分支；未選分支／tag 不外流已在 G01 佐證，但多分支與選定 tag 未測 |
| G08 | NOT RUN | missing prerequisite 的拒絕路徑已寫入但未觸發 |
| G09、G10 | NOT RUN | 未實作 LFS／submodule／shallow／partial／unborn／merge·rebase 進行中的偵測 |
| G11 | NOT RUN | 合成 repo 沒有 origin；POC 不呼叫任何 `remote`／`config` 寫入指令，但未以前後比對驗證 |
| S03 | NOT RUN | S02 的兩個偽造案例涵蓋部分情境，未依 S03 單獨設計 |
| S04 | NOT RUN | 僅有 generation 不倒退與鏡像 fetch 非 fast-forward 即失敗兩道檢查，未構造回滾／分叉攻擊 |
| S06、S08、S09、S10 | NOT RUN | 未實作金鑰保存／復原、路徑 traversal 測試、private 狀態檢查、專案授權 |
| T03–T08 | NOT RUN | 未實作 journal、operation_id 查詢、容量預檢、批次、離線標記 |
| U01–U06 | NOT RUN | 需 SourceTree、兩台 Windows 實機、安裝程式 |

### 已知限制與未解風險

1. **只在本機 bare repo 上驗證**。GitHub 的拒絕訊息、認證、網路中斷、大小限制、private 狀態檢查皆未測。
2. **bundle 全程在記憶體內處理**，無流式、無 90 MiB 預檢、無解密資源上限。
3. **manifest 無限增長**且新裝置須重放整條鏈（見 `DECISIONS.md` D08）。
4. **後來加入的裝置解不開舊物件**（舊物件以當時的 recipients 加密）。POC 未測此情境。
5. **回滾偵測不完整**：未逐代驗證 `previous_manifest_digest` 鏈；新裝置沒有可信 checkpoint 指紋。
6. **金鑰只存在行程記憶體**：未測配對流程、指紋核對、DPAPI／credential store、備份復原。
7. **無行程崩潰與中斷測試**；無同機互斥鎖；無 journal。
8. **Git 從 PATH 解析**，未固定可信路徑；本機 Git 2.45.1 並非最新，上線前應確認安全更新。
9. **POC 的 Git 環境隔離**（忽略 global／system config）不能直接沿用到使用者的專案 repo。
10. **`age` crate 自述為 BETA**，鎖檔共 169 個 crate；尚未 `cargo audit`，也未與參考 age CLI 做互通測試。
11. **未偵測未支援狀態**：shallow／partial、LFS、submodule、SHA-256 repo、進行中的 merge／rebase。
12. **明文暫存檔**寫在 POC 工作目錄內，未設 ACL；刪除不等於安全抹除。
13. **真實並行只測單一配對、少量次數**，不足以宣稱在高競爭下無誤。
14. **storage 外層 metadata**（commit 時間、物件大小、發布頻率）仍可見；POC 以固定通用作者發布。
15. **可信狀態未持久化**：R1 的判斷只靠行程記憶體與專案 repo 內的 amagi ref。若使用者刪除該 ref、換一份新的 clone，或專案尚未 fetch 過，就沒有依據可拒絕重新初始化。
16. **`gitx.rs` 把 argv、stdout、stderr 原樣寫入 log**，用於真實 repo 前須加遮罩。
17. **fetch 不加 `+` 是否保證只能 fast-forward**：本機 Git 2.45.1 實測會拒絕，但審查方指出官方文件對 `refs/heads`、`refs/tags` 以外的描述與此不一致，不可視為跨版本保證。
18. `poc/work/` 每跑一次增加約 5 MB，不會自動清除；`poc/target/` 約 560 MB。

## M1 CLI 同步引擎（2026-11-26 起）

### 如何重跑

```powershell
cargo test --workspace
```

- 全部為合成 repo、執行時產生的測試金鑰、本機 bare storage；不連網。
- 2026-11-27 步驟 8 及總審 r1、r2 修正後：116 項通過、0 失敗；`cargo fmt --all -- --check` 通過、`cargo clippy --workspace --all-targets -- -D warnings` 0 警告。

### 驗收對照（本機合成環境；不替代 Windows 兩機、真實 GitHub、SourceTree）

測試檔：`crates/sync-core/tests/sync.rs`（以下簡稱 sync）、`crates/sync-core/tests/coverage.rs`（coverage）、`crates/cli/tests/cli.rs`（cli）、各 crate 自身測試。

| ID | 結果 | 依據 | 範圍說明 |
|---|---|---|---|
| G01 | PASS | sync `g01_*`、cli | 新裝置以隔離目錄重建、fsck 後才搬入；未選分支不外流 |
| G02 | PASS | sync `g02_*` | 三輪往返、無 merge commit、增量小於 checkpoint |
| G03 | PASS | coverage `g03_g11_*` | 已推 Gitea、未推 origin；只推 origin 的 commit 對 Amagi 仍為 ahead |
| G04 | PASS | sync `g04_*` | 五種狀態；分歧與無共同歷史不覆蓋 |
| G05 | PASS | sync `g05_*`、coverage `g05_staged_*`、cli | untracked／unstaged／staged 三種：Push 需 `--allow-dirty` 且只發布已提交 commit；拒絕、發布、Pull 拒絕前後皆比對 index（`ls-files --stage` 的 mode／blob／stage）與工作檔位元組 |
| G06 | PASS | coverage `g06_*` | 刪檔、rename、binary、中文／日文／emoji／空格、`$()`、反引號、`;&`、`--upload-pack=`、`-n` 等檔名；tree 與位元組一致、無注入副作用 |
| G07 | PASS（M2 步驟 2，待交叉審查） | sync-core `multi.rs` 15 項、coverage `g07_*`、sync `pull_not_on_branch_*`、crypto `g07_*`、journal `g07_*`、app-service `g07_*`、cli `g07_*` | 多分支 allowlist 與選定 tag（D18）：只發布 allowlist 內的 ref（未選分支／tag 的 commit 與 tag 物件不外流）；逐 ref 獨立 Push／Pull；指標型 bundle 與 root 退回 checkpoint；tag 只在已發布歷史內可發布且不可移動；manifest 含 allowlist 外 ref、已發布 ref 消失、tag 改指向皆在 Fetch 拒絕且不動任何 ref；Pull 不切分支，非 checkout 分支以帶舊值 `update-ref` 快轉、被其他 worktree checkout 者拒絕（M2 r1 審查 R3：CAS 前一刻重查 checkout 狀態、CAS 後複查，見下方）。突變檢查 5 項皆被抓到 |
| G08 | PASS | coverage `g08_*` | 合法簽章但 prerequisite 缺失 → `MissingPrerequisite`，工作區、隔離 ref、信任點不變 |
| G09、G10 | PASS | sync `g09_g10_*`、coverage `g09_partial_*`、`g10_rebase_*` | LFS、submodule、shallow、unborn、partial clone（真實 `--filter` clone、僅設定、僅 `.promisor` pack、經 alternates 借用 partial 物件庫四種；借用完整 repo 的 shared clone 不誤擋）、merge／rebase-merge／rebase-apply 進行中；原狀態保留。**cherry-pick／revert／bisect 進行中只有程式路徑、未以測試觸發** |
| G11 | PASS | coverage `g03_g11_*` | 兩階段比對：首次發布＋Status 前後、增量 Push／Pull／Fetch／Recover 前後，`.git/config` 位元組、origin／upstream 追蹤 ref、兩個遠端 refs 皆不變。只看 logical refs，不觀測遠端物件庫的孤兒物件 |
| S01 | PASS | sync `s01_*`、crypto；M2 步驟 4：sync-core `lifecycle.rs` `d20_revoked_device_*` | 撤銷後新資料無法解開。D20（待交叉審查）：撤銷後 status 顯示待輪替（`extra` 含被撤銷裝置），輪替後被撤銷裝置解不開新 manifest 與新物件（錯誤型別 `NotARecipient`），未輪替的專案持續顯示待輪替。**撤銷不會自動輪替**（D16），撤銷傳到其他裝置須人工匯出／匯入信任清單檔 |
| S02 | PASS | sync `s02_*`、crypto | 密文、manifest、簽章者竄改 |
| S03 | 部分 | sync `s02_*`（未受信任簽章者）、crypto（冒名）、keystore（配對須核對指紋）；M2 步驟 4：crypto `d20_trust_bundle_*`、keystore `d20_import_*`、app-service `tests/lifecycle.rs` `d20_trust_import_*`／`d20_import_*` | 未另設 manifest 層的獨立情境。D20（待交叉審查）：信任清單檔的簽章被改一個位元、內容被改、信封換簽署者、未知欄位、簽署者不在本機可信清單且未提供或提供錯誤指紋、簽署者已被本機撤銷、同一 device_id 公鑰與本機不同、本機不在清單或被列為撤銷 → 皆整份拒絕，且可信清單、設定檔、journal（錨點、信任點、專案登記）皆不變 |
| S04 | 部分 | sync `s04_*`；M2 步驟 4：sync-core `lifecycle.rs` `d20_anchor_is_enforced_on_first_trust`、journal `d20_anchor_*`、app-service `d20_trust_import_*`／`d20_anchor_*`、cli `d20_status_rotation_*` | 已配對裝置偵測回滾、分叉、斷鏈、鏡像重建後回滾。D20（待交叉審查）：**匯入信任清單檔的新裝置**首次信任必須經過錨點——storage 回滾到錨點之前、錨點之後的 manifest 早於錨點、錨點同代換成另一份合法簽章的 manifest、錨點 digest 與實際不符、錨點版本未加密給本機（輪替前匯出）皆拒絕；錨點只許前進。仍列「部分」：**沒有匯入信任清單檔的新裝置維持 TOFU**（只標記 `trust_origin = false`，不阻擋）；已有信任點的裝置不再檢查較新的錨點 |
| S05 | PASS | coverage `s05_*` | storage 全歷史每個 blob 皆為 age 密文；不含合成明文、檔名、專案路徑、device_id、私鑰前綴、bundle 標頭；commit 為通用身份。只比對已知標記，不等於完整秘密掃描 |
| S06 | PASS | sync `s06_*`、keystore | 復原金鑰可還原、不能發布 |
| S07 | 部分 | coverage `s07_*`、sync `t04_*` | `recover` 清除殘留暫存檔與兩處一次性 ref、不刪非本程式檔案；明文只在 `tmp_dir`。**未設 ACL、刪除不等於安全抹除、未測真實行程崩潰** |
| S08 | 部分 | storage（allowlist、異常 tree 項目）、git-adapter（分支名稱驗證）、sync `apply_object` 標頭比對 | 未以引擎層構造 traversal 攻擊 |
| S09 | 部分（M2 步驟 5 縮減版，本機合成＋主導方單機真實 GitHub 實測；待交叉審查） | app-service `visibility.rs` 單元 `s09_*` 4 項、`tests/visibility.rs` `s09_*` 9 項、dto `s09_*`、cli `s09_*` 2 項 | 發布前（Push、批次 Push、輪替）檢查保管庫可見性，只有本機路徑與「GitHub 未登入查不到＋本機 Git 認證 `ls-remote` 成功」放行；公開、無法確認（逾時、限流、5xx、轉址、格式異常、ls-remote 失敗）、非 GitHub 主機一律擋下且不呼叫引擎、保管庫 head 與 journal 不變。自動化測試的 HTTP 探測全程以假探測替代；真實 GitHub 見下方「真實 GitHub 實測」 |
| S10 | 部分 | coverage `s10_*` | 未登記專案、不在可信集合的裝置皆拒絕；企業控制面不在本工具範圍 |
| T01 | PASS | sync `t01_*` | 決定性交錯 |
| T02 | PASS | sync `t02_*` | |
| T03 | 部分 | coverage `t03_remote_unreachable_before_publish_*` | **發布前**遠端不可達 → `PublishUnknown`；遠端無半發布、舊版可 Pull；`recover` 定案為未發布；重推成功。**未測傳輸途中斷線（遠端已收到部分資料）**，需故障注入，列為後續驗證 |
| T04 | PASS | sync `t04_*`、`core_r3_*` | |
| T05 | 部分 | coverage `t05_*`、storage（`with_limits` 縮尺測試） | 以縮小上限驗證「超限於發布前停止、遠端不變、暫存清除」；90 MiB 為設定值，**未以實際 90 MiB 資料實跑；磁碟不足未測** |
| T06 | PASS | coverage `t06_*` | 物件被刪 → 需要該物件的裝置報錯、本機不變；補回後恢復 |
| T07 | PASS（M2 步驟 3，Service／CLI 層；待交叉審查） | app-service `tests/service.rs` `t07_*` 5 項、cli `t07_t08_*`、dto `t07_t08_*` | 批次 Push／Pull／Fetch（D19）：先出計畫（將執行／略過＋原因，不發布、不動分支、不留操作紀錄），再逐專案執行；整批只取一次鎖、鎖被持有時整批 Busy 且不動任何專案；一個可發布＋dirty＋分歧＋目錄不存在的四專案批次，逐專案為 succeeded／refused／refused／failed、`all_ok` 為假、遠端恰多一個發布、其餘已發布狀態不變；計畫後另一裝置搶先發布時以實際結果（refused）為準；多分支部分 ref 被略過為 partial。**未涵蓋**：桌面 UI 的批次畫面與進度顯示（M2 步驟 8）；「收件者改變需 checkpoint」在計畫中會被預告為「已是最新」（計畫不讀收件者集合，執行時仍會正確發布） |
| T08 | PASS（M2 步驟 3，引擎／Service／CLI 層；待交叉審查） | coverage `t08_*`、sync-core `cache.rs` 4 項、app-service `t08_*` 2 項、storage `t08_*`、journal `t08_*` 2 項、cli `t07_t08_*` | 離線時 status／fetch／pull／push 一律回報連線錯誤，不推進信任點、隔離 ref、storage head、快取。D19：journal 存最後確認的已發布狀態（只在 Fetch／Push 成功後寫入）；`status_view` 只在連不上保管庫且有快取時回 stale（內容為離線前的確認值、確認時間不因離線查詢前進、本機變更即時反映），回滾／竄改／信任狀態缺失／已撤銷簽署者照常報錯；CLI `status` 離線印出「未確認（最後確認於 …）」、exit 3。**未涵蓋**：桌面 UI 的 stale 標記（M2 步驟 7）；從未發布（無 manifest）的專案離線時沒有快取、照舊報錯 |
| U01–U06 | NOT RUN | — | 需 SourceTree、兩台 Windows、安裝程式 |

### M2 步驟 4：裝置生命週期（D20；2026-11-30，待交叉審查）

| 項目 | 結果 | 依據 | 範圍說明 |
|---|---|---|---|
| 待輪替狀態 | PASS（引擎／Service／CLI） | sync-core `lifecycle.rs` `d20_added_device_*`、`d20_revoked_device_*`；cli `d20_status_rotation_*` | 新增裝置 → `missing`；撤銷 → `extra`；輪替後消失；CLI `status` JSON 多 `rotation`（不需輪替為 null）、待輪替時文字多一行 |
| 輪替（`rotate`） | PASS（Service／CLI） | app-service `d20_rotate_*`、`d20_service_new_device_*`；cli `d20_status_rotation_*` | 可輪替＝succeeded（完整 checkpoint）、本機落後＝refused（checkpoint 被擋）、不需輪替＝unchanged，`all_ok` 為假；`--plan` 不發布 |
| 信任清單檔 | PASS（crypto／keystore／Service／CLI） | crypto `d20_trust_bundle_*`、keystore `d20_import_*`、app-service `d20_trust_import_*`、`d20_existing_device_*`、`d20_import_keeps_*`、`d20_anchor_only_*`；cli `d20_status_rotation_*` | 見 S03；既有裝置不需指紋匯入後收件者集合與簽署裝置相同、下一次 Push 為增量；本機已撤銷者不恢復；檔案不含本機私鑰與復原金鑰祕密（測試斷言） |
| 新裝置信任錨點 | 部分 | 見 S04 | 見 S04（無錨點者仍為 TOFU） |
| 已撤銷簽署者 | PASS（引擎／Service／CLI） | sync-core `d20_inspect_revoked_*`、`d20_accept_revoked_*`；journal `d20_first_trust_*`；cli `d20_revoked_inspect_and_accept` | `inspect` 前後專案 ref、信任點、快取、操作紀錄、storage head 記錄、接受紀錄完全相同；`accept` 只到指定 digest（其後由已撤銷裝置簽署者仍被拒）、非完整或不在鏈上的 digest 拒絕且不留紀錄、留 `accept_revoked` 操作紀錄 |
| 「尚未加密給本機」 | PASS | sync-core `d20_added_device_*`（`NotARecipient`）、app-service `d20_service_new_device_*`（`ServiceError::NotRecipient`）、cli `d20_status_rotation_*`（`not_recipient: true`） | 以錯誤型別判定，不比對字串 |
| journal schema v4 | PASS | journal `d20_v3_database_upgrades_*`、`d20_anchor_*`、`d20_first_trust_*` | v3 → v4 保留信任點、快取、操作紀錄（含重建 `operations` 表）；錨點與接受紀錄的讀寫與防呆 |

- **D12 第二點**（manifest 只列最近一份 checkpoint 及其後的增量）：讀碼確認**已實作**——`crates/sync-core/src/lib.rs` 計畫發布時 `checkpoint` 為真則物件清單自空清單起算、否則沿用前一代物件清單（`let (generation, previous, mut objects) = match prev` 一段）；`crates/crypto/src/manifest.rs` `validate` 要求第一個物件為 Full、Full 只能出現在第一個。既有測試 `core_r1_revoked_latest_signer_already_accepted_can_rotate` 斷言輪替後 `objects.len() == 1`。
- **未涵蓋**：桌面 UI；真實 GitHub 與兩台 Windows；信任清單檔的傳遞方式（由使用者自行搬移檔案）；匯入寫入途中失敗（三種儲存非原子）只以「config 寫入失敗」一個邊界做故障注入（見下方 r1 審查修正 R2），錨點寫入與可信清單寫入失敗未注入；「捨棄已撤銷裝置的版本」不提供（D20 已知限制）。
- 信任清單檔的套用規則已由「整份取代」改為「新增合併＋撤銷聯集」，見下方 r1 審查修正 R4。

### M2 步驟 5（縮減版）：保管庫 Private 驗證（S09；2026-12-01，待交叉審查）

依老爺 2026-12-01 裁決只做安全底線；容量估算、storage 完整性檢查、快取／TTL 延後。

| 項目 | 結果 | 依據 | 範圍說明 |
|---|---|---|---|
| URL 判讀 | PASS（單元） | app-service `visibility.rs` `s09_url_table`、`s09_windows_drive_paths_*` | GitHub 三種形式（https、`git@github.com:`、`ssh://git@github.com/`），`.git` 可有可無，scheme／主機不分大小寫；多餘路徑、結尾斜線、owner／repo 不合字元規則、帶帳密、非 `git` 使用者、相似網域（`github.com.evil.example`、`www.github.com`、埠號、`http://`）、其他主機皆為「非 GitHub」；本機路徑只認 Windows 磁碟機絕對路徑（僅 Windows）、POSIX 絕對路徑、`file:///`，相對路徑、UNC、`file://host`、`transport::` 皆不算 |
| API 回應判讀 | PASS（單元） | `visibility.rs` `s09_api_response_interpretation` | 200 且 `private == false` → Public；404 → 再查 ls-remote；200 但 `private` 為真／缺欄位／非 JSON、3xx、403、429、5xx、其他 → 無法確認 |
| 判定與放行 | PASS（Service，本機合成） | `tests/visibility.rs` `s09_local_path_*`、`s09_not_found_and_ls_remote_ok_*`、`s09_not_found_and_ls_remote_fails_*`、`s09_indeterminate_probe_blocks`、`s09_non_github_remote_*` | 本機路徑 → Local 且不探測；404＋ls-remote 成功 → Private、可發布；404＋ls-remote 失敗 → 擋；逾時／限流／5xx → 擋；非 GitHub → 擋且不探測 |
| 被擋時不改狀態 | PASS（Service） | `s09_public_blocks_every_publish_path`、`s09_rotate_is_blocked_before_publishing` | `push`、`push_report`、`batch_run(push)`、`rotate` 皆回 `StorageNotPrivate`；保管庫 head、journal（保管庫列、專案、信任點、操作紀錄筆數）不變；批次未開始任何專案；輪替對照組（Private 時同一輪替確實發布） |
| 範圍 | PASS（Service） | `s09_batch_push_checks_once_*`、`s09_fetch_pull_status_and_plan_are_not_checked` | 批次 Push 三專案只探測一次；Fetch、Pull、status、status_view、restore、批次計畫、批次 Fetch／Pull 不探測、照常運作 |
| CLI | PASS | cli `s09_storage_check_reports_local_vault`、`s09_push_is_blocked_*` | `storage check`（文字與 JSON：`visibility.kind`、`publish_allowed`；不允許發布時 exit 1）；Push、`batch push`、`device rotate` 被擋 exit 1，JSON `storage_not_private: true`，文字含原因與處理方式 |

- 測試方法：HTTP 探測以注入的假探測取代；「GitHub URL、資料在本機」以保管庫鏡像的 repo 設定 `url.<本機 bare repo>.insteadOf <GitHub URL>` 讓 Git 自身改寫 URL，產品邏輯沒有任何測試分支。
- **真實 GitHub 實測（主導方記錄，2026-12-01）**：主導方已以合成專案對真實 GitHub Private repo 實測——單機兩組資料目錄模擬兩台裝置，Push／restore／Pull 三代往返成功；保管庫只含 `.age` 檔。此為主導方執行並記錄，審查方未獨立重演。
- **未涵蓋**：真正的第二台電腦、proxy、release build；真實 GitHub API 的限流與轉址情境；桌面 UI 的顯示；`Service::with_engine` 為公開 API，呼叫端可在閉包內直接呼叫引擎的 push 而繞過檢查（現有 CLI 不經此路徑）；檢查與發布之間 repository 被改為公開（TOCTOU）無法防範；每次發布前皆連 GitHub API 一次（未做快取），未登入每小時 60 次的限流可能使大量連續發布被擋。
- **間歇失敗（未查明根因）**：本步驟共跑 5 次全套，其中 2 次各有 1 項失敗、重跑即通過——(1) 既有 `service.rs` `t07_batch_pull_one_refused_*` 的前置 `restore` 回錯（保管庫為本機路徑，可見性檢查只讀設定，未留下錯誤訊息）；(2) `s09_public_blocks_every_publish_path` 的前置 Push（Private 放行之後、引擎發布階段）回「發布結果未知：待發布 commit 與準備時不符或已不在鏡像中」（`publish_prepared` 的 `rev-list --parents` 失敗）。兩者皆在引擎／storage 路徑、不在可見性檢查內；疑為並行負載下的 Windows 檔案存取暫時失敗，待查。

### M2 A 段交叉審查 r1 修正（2026-12-01，老爺裁決「依建議修正」，R3 採方案甲）

審查報告與裁決：`.amagi/reports/2026-12-01-m2-engine-r1-{review,resolution}.md`。審查方的反例已改寫為本 repo 的回歸測試（前綴 `m2r1_`），修正前皆確認失敗且原因與報告相符。

| 項目 | 修正 | 回歸測試 | 修正前失敗情形 |
|---|---|---|---|
| R1（高）錨點未納入「從未發布」判斷 | `sync-core` `ensure_never_trusted` 加查 `journal.anchor`：有錨點即回 `AnchorRejected`。Fetch 的兩個 early return（storage 分支不存在、manifest 不存在）皆在任何 prepare／publish 之前拒絕 | sync-core `lifecycle.rs` `m2r1_anchor_with_missing_manifest_rejects_before_publish`、`m2r1_anchor_with_missing_storage_branch_rejects_before_publish`（Fetch、Push 皆為 `AnchorRejected`；遠端 storage head、信任點、已發布快取、專案 refs 不變） | Fetch 回 `Ok(Fetched { generation: None, .. })`（兩情境皆同） |
| R2（中）匯入中途失敗無法重試 | `app-service` `storage_add_locked` 冪等：config 尚未設定保管庫時，若 journal 已有同 URL 的 storage 列即沿用其 id 再寫 config（新增 `Journal::storage_by_url`）；config 已設定者（不論 URL）照舊拒絕。未做跨儲存交易 | app-service `tests/lifecycle.rs` `m2r1_trust_import_retry_after_config_write_failure_completes`（`config.json.tmp` 同名目錄注入寫入失敗 → 移除後同一份清單重試成功；保管庫、可信清單、錨點齊全，可經錨點還原；已設定後再 `storage add` 仍拒絕） | 重試回 `UNIQUE constraint failed: storages.url` |
| R3（中）Pull 期間切分支 | `sync-core` `pull_other_branch`：CAS（帶舊值 `update-ref`）前一刻以 `checked_out_now` 重新讀取本工作區 HEAD 與所有 worktree，已被 checkout 即回 `CheckedOutElsewhere`、不更新 ref（建立新分支的路徑亦同）；CAS 後再查一次，此時才發現被切入者回新結果 `RefPullResult::AdvancedWorktreeStale { from, to }`——彙總為 `PartiallyRefused`、操作紀錄 failed、批次為 `partial`，CLI 提示「確認無未提交變更後在該工作區執行 git reset --hard 或重新 checkout」。另增測試用 `Engine::set_after_ref_update` | sync-core `multi.rs` `m2r1_checkout_switched_before_cas_is_refused_and_worktree_stays_clean`（審查方反例：hook 在 CAS 前 `git checkout dev`）、`m2r1_checkout_detected_after_cas_reports_worktree_stale_not_success`（after hook 模擬殘餘時間差） | 兩項皆回 `FastForwarded`；前者另使工作區出現 staged 反向差異 |
| R4（中）舊信任清單移除較新成員 | `keystore` `plan_trust_import` 由整份取代改為「新增合併＋撤銷聯集」：revoked ＝ 本機 ∪ 清單；devices／recovery ＝（本機 ∪ 清單）扣除 revoked。清單缺席不等於移除；清單把本機仍信任的裝置列為撤銷時移入 revoked。既有保護全保留。`TrustImported`／DTO 新增 `added`、`newly_revoked`，CLI 訊息同步 | app-service `m2r1_old_trust_bundle_cannot_drop_newer_members`（較新裝置、復原金鑰、只有本機知道的裝置皆保留）、`m2r1_bundle_revocation_is_monotonic_and_old_bundle_cannot_revive`（保護性測試，修正前亦通過） | 重放舊清單後較新裝置 C 消失（`role_of(C) == None`） |
| 診斷訊息 | `storage-git` `StalePrepared` 改為帶 `detail`：`rev-list` 非零退出時保留經遮罩的 exit code 與 stderr（分類與上層行為不變）；parent 不符時記錄比對內容。`git-adapter`：沒有 exit code（Unix 訊號終止）改以 `NO_EXIT_CODE` 標記、不再與真實 -1 混用；`GitError::Failed` 訊息以 `describe_exit` 呈現負值結束碼的十六進位（Windows 上 -1 註明「行程實際回傳、非無法取得」，0xC0000000 以上註明 NTSTATUS 異常終止），stderr 空白時明示。無法啟動仍為 `GitError::Spawn`。未加重試 | storage `prepare_has_no_remote_side_effect_*`（斷言帶 `rev-list`、`exit 128` 的診斷）、git-adapter `run.rs` `m2r1_failed_message_distinguishes_exit_kinds_and_empty_stderr` | — |

- **已知限制（R3 殘餘時間差）**：CAS 前的重查與 CAS 之間仍有極短時間差，Amagi 的互斥鎖管不到原生 Git／SourceTree。CAS 後才發現被切入時不回報成功，改回 `AdvancedWorktreeStale` 由使用者處理；無法完全消除。
- **已知限制（R4）**：要移除裝置必須明確撤銷，不能靠清單缺席。復原金鑰被撤銷時是自清單移除（不進 revoked，沿用既有設計），因此仍列有該復原金鑰的清單匯入後會再加入它——此行為在整份取代時已存在，本次未改。
- **已知限制（R2）**：只對 config 寫入失敗這個邊界做故障注入；錨點寫入與可信清單寫入的失敗未注入。
- 驗證與突變檢查：fmt、clippy `-D warnings` 皆 exit 0；`cargo test --workspace` 203 通過、0 失敗（新增 8 項 `m2r1_*`）；R1、R2、R3（CAS 前）、R3（CAS 後）、R4 五處突變皆被對應回歸測試抓到，還原後全綠。細節見 `.amagi/reports/2026-12-01-m2-engine-r1-resolution.md`。

### M2 B 段：最小桌面視窗（2026-12-07；交叉審查 r1 已修正，未送 r2）

依老爺「最基本需求先能達到就好」收斂為單一視窗；其餘畫面（首次啟動、裝置配對、restore、批次、紀錄、分歧引導、偏移計、設定）未實作，仍用 CLI。

- 位置：`desktop/`（Vue 3＋TypeScript＋Vite）、`desktop/src-tauri/`（Tauri 2）。後端不納入主 workspace（根 `Cargo.toml` `exclude`），引擎與 CLI 的建置、測試不需要 Node。
- 如何重跑：
  - 前端：`cd desktop && npm install && npm run build`（含 `vue-tsc --noEmit`）；`npm test`（Node 內建測試執行器，9 項）。
  - 後端測試：`cd desktop/src-tauri && cargo test`（需先有 `desktop/dist`）；`cargo clippy --all-targets -- -D warnings`。
  - 執行檔：`cd desktop && npx tauri build --no-bundle` → `desktop/src-tauri/target/release/amagi-sync-desktop.exe`。資料目錄與 CLI 相同，可用 `AMAGI_SYNC_HOME` 覆寫。
  - 實機：`cd desktop && node e2e/drive.mjs`（需先建好 CLI 與視窗的 release 執行檔；自建合成環境、自行啟動與關閉視窗）。
  - 桌面套件不在主 workspace 內：主 workspace 的 fmt／clippy／test 全綠**不涵蓋**桌面，須另跑上列命令。
- 指令（`src-tauri/src/core.rs`，皆只呼叫 `Service`）：`app_info`、`list_projects`、`project_status`（`status_view`）、`project_add`、`push`（`push_report`）、`pull`（`pull_report`）。錯誤以 `ErrorKind` 型別化，前端不比對訊息字串。
- 安全：無任何 Tauri plugin；設 CSP、不載入遠端內容；`withGlobalTauri` 關閉；capabilities 為 `core:default`（這是一組核心權限，並不限制自訂指令或其路徑參數——安全邊界在本機前端與 Rust 服務層的檢查：`normalize`、須為已登記專案、Push 前的 Private 檢查）。Push 的 Private 檢查沿用服務層（S09），視窗無法繞過（未使用 `with_engine`）。
- 證據：
  - 後端 `tests/core.rs` 6 項（合成 repo＋本機 bare 保管庫）：未初始化／身分／保管庫顯示；錯誤輸入（空白、相對路徑、不存在、非 Git 資料夾、空分支）不登記；發布兩代與狀態關係；dirty 未確認時拒絕且保管庫不變、確認後發布且工作區未提交內容原封不動；鎖被持有時回 `busy` 且保管庫不變；JSON 形狀與前端型別一致。
  - 前端 `src/text.test.ts` 9 項：單分支各種關係；主要分支相等而其他分支 ahead／behind／diverged／未發布時不顯示已同步；Push 已發布但其他 ref 被擋為「部分完成」；Pull 彙總成功但有 ref 被拒為「部分完成」；離線快取顯示未確認；未知錯誤形狀歸為一般錯誤。
  - 實機 `e2e/drive.mjs`（真實 release 視窗，經 WebView2 遠端除錯埠實際點擊；合成專案＋本機 bare 保管庫；46 項全過，每一步另以 Git 指令核對保管庫 head 與工作區）：錯誤路徑被拒 → 加入專案（不發布）→ Push 第 1 代 → 新 commit 顯示「待上傳 1」→ dirty 時先出確認列且保管庫不變 → 確認後第 2 代、未提交內容仍在 → 本機退回一個 commit 顯示「待下載 1」、Push 被擋且保管庫不變 → Pull 後 HEAD 等於已發布 commit → CLI 登記的雙分支專案逐分支呈現、`main` 發布而 `dev` 落後時為「部分完成」且專案不顯示已同步、Pull 後才已同步 → 資料庫暫時無效時重新整理出現錯誤橫幅、各列不保留舊狀態，復原後回到已同步。
- **未涵蓋**：真實 GitHub 保管庫經視窗操作（Private 檢查的畫面呈現）；離線時的「未確認」標示（文字與樣式已寫，未實機觸發）；分歧、待輪替、tag 衝突的畫面（只有型別對應，未實機觸發）；第二台裝置；高 DPI 與極窄視窗；安裝程式（未打包）；鍵盤操作與無障礙稽核；`App.vue` 的互動流程沒有單元測試（只有文字對應的 9 項與實機腳本）；兩端型別為手寫對應、沒有自動比對；視窗關閉時若 Push 進行中，程式直接結束，結果需以 CLI `recover` 查證（處理方式待老爺裁決，未實測此邊界）。
- **交叉審查 r1**（`.amagi/reports/2026-12-07-m2-desktop-min-r1-{brief,review,resolution}.md`）：R1（中）多分支專案把部分完成顯示成成功／已同步、R2（中）重新整理失敗時殘留舊狀態，皆採納並修正；另補未知錯誤形狀的處理、把實機腳本納入 repo。未送 r2。
- **偏離 PROJECT_PLAN**：未引入 Pinia 與 vue-i18n（單畫面不需要，畫面增加時再加）；深色主題僅跟隨系統，無手動切換。
- **發現（既有行為）**：`Service::project_add` 與 CLI `project add` 只記錄路徑，不檢查是否為 Git repo；視窗端另加「資料夾內須有 `.git`」的檢查，引擎層未改。
- **偶發失敗新證據**：本步驟主 workspace 全套跑 4 次：2 次各失敗 1 項（其中一次與 Tauri 建置同時進行）、2 次 203 通過 0 失敗。其中一次留下訊息：`d20_revoked_device_shows_extra_and_cannot_read_after_rotation` 的 Push 回 `PublishUnknown`「推送已被遠端接受，但讀回確認失敗：Git 輸出無法解析：ls-tree 失敗」。本次未改引擎程式；根因未明（是否與負載有關尚未證實），待查。

### 步驟 8 觀察

- T06：已擁有全部 commit 的裝置，Fetch 會略過缺失物件，不會察覺 storage 損壞；只有需要該物件的裝置（新裝置、落後裝置）才會報錯。是否要加「storage 完整性檢查」指令，待 M2 診斷功能一併評估。
- T08 突變檢查顯示「離線」有兩道防線（讀取失敗、以及「曾驗證的分支消失」）；測試已收緊為須回報連線錯誤，避免把斷線誤報成竄改。

## M1 建議下一步

1. 建立 cargo workspace，依 `ARCHITECTURE.md` §5 切出 `git-adapter`、`crypto`、`storage-git`、`sync-core`、`cli`，把 POC 情境改寫為 `cargo test` 整合測試。
2. Preflight 檢查：dirty／staged／untracked、unborn、shallow／partial、LFS、submodule、merge／rebase 進行中、object format（對應 G05、G09、G10、G11）。
3. 流式加解密與大小預檢（T05）；明文暫存目錄的 ACL 與啟動清理（S07）。
4. journal 與互斥鎖、`operation_id` 查詢、中斷恢復（T03、T04）。
   - **必做：信任狀態持久化**（每專案最後可信 generation、manifest digest、storage head，連同專案註冊資訊）。R1 的拒絕判斷在 M1 須以持久化狀態為準，不得只靠記憶體與 amagi ref；真正的重新初始化必須走明確的復原流程，不得由「遠端看起來是空的」自動觸發。
   - 補動態測試：push 重試途中遠端 manifest 或 storage 分支消失時，重新計畫須拒絕（審查 r2 僅靜態確認此路徑）。
5. manifest 鏈逐代驗證、回滾／分叉測試、checkpoint 與壓縮（S04、D08）。
6. 裝置配對、指紋核對、金鑰保存與離線復原金鑰（S01 完整版、S03、S06）。
7. CLI：`status`／`fetch`／`pull`／`push`，JSON 輸出與 exit code。
8. 取得老爺核准的個人 GitHub Private 測試 repo 後，重跑 T01／T02 與私有狀態檢查（S09）。
9. SourceTree Custom Actions POC（企劃列於 M0，尚未做）。
10. 安裝 `cargo-audit`、與 age CLI 互通測試、決定 Git 最低版本。
11. storage 追蹤 ref 的更新改為「抓到一次性隔離 ref → 顯式 ancestry 驗證 → 帶 old OID 的 `update-ref`」，不依賴 fetch 無 `+` 的隱含行為（審查 r1 建議，與 Git 版本下限一併決定）。
12. log 遮罩：`git-adapter` 不得把可能含敏感內容的 argv／輸出原樣落地。
