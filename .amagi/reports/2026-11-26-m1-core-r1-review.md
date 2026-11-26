---
title: Amagi Sync M1 同步核心 r1 獨立審查
type: review
date: 2026-11-26
reviewer: Codex desktop（互動式獨立審查）
project: amagi-sync
round: r1
---

# Amagi Sync M1 同步核心 r1 獨立審查

## 結論

**有三項必要修正，建議處理後再驗收步驟 5–7。** 其中撤銷歷史簽章者的處理會阻斷正常同步；另有無新 commit 時跳過裝置集合 checkpoint，以及發布後讀回失敗被錯記為終態 Failed。

本輪原版隔離副本獨立執行 fmt、嚴格 Clippy、workspace 測試全部通過，**94／0、exit 0**；另加三個合成反例均重現下述問題。沒有在本輪已執行情境中觀察到使用者 commit 被覆寫或工作區遭破壞，但現有證據不足以宣稱所有失敗／並行情境均安全。

## 版本與範圍

- Brief：`.amagi/reports/2026-11-26-m1-core-r1-brief.md`，完整閱讀。
- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，`main`，HEAD `aec08e4ce9ac90c99a423524274065098a8a9858`。比較 HEAD 至未提交工作目錄，含 CLI、keystore、sync-core 未追蹤檔。
- 21 個指定檔案的大小及 SHA-256 前綴全部符合 brief；審查後再核對。另讀必要的既有 crypto／storage／journal 契約、規格、D15 與軌跡完成宣稱；未將 .amagi 軌跡當成受審程式，未改 poc。
- 已知一分支／一保管庫、TOFU、CLI 無復原金鑰匯入流程及不寫 log 檔，依交辦視為範圍界線，不列缺陷。
- 未修改受審成果、未 apply、commit 或對外 push；僅寫本報告。所有動態驗證位於 repo 外 `.review-m1-core-r1`，採合成資料、測試金鑰與本機 bare remote。

## 必要修正

### R1［高；已重現］撤銷曾發布 manifest 的裝置後，正常驗證／checkpoint 發布可被永久阻斷

- **位置**：`crates/sync-core/src/lib.rs:133–137,362–367,400–410,623`；`crates/keystore/src/lib.rs:172–186`。
- **觸發**：A/B 皆可信；B 發布最新一代，A 正常 Pull 並已持久化信任該版本；A 隨後撤銷 B，再提交新內容並 Push。
- **錯誤路徑**：撤銷會把 B 從當前 devices 刪掉，`TrustSet::signers` 只回當前裝置。Push 先 Fetch，`open_manifest_at` 對已接受的舊 manifest 仍僅用當前 signer 集合驗簽，故最新版本由 B 簽署時立刻 UntrustedSigner，完全到不了發布新 checkpoint。即使最新不是 B，verify_chain 中尚需讀取的歷史版本若由已撤銷者簽署，也有同一問題。
- **證據**：`review_probe_revoke_latest_signer` 先讓 B 發布，A Pull 成功，撤銷 B 後 A 有新 commit。結果 `Crypto(UntrustedSigner(<B ID>))`，不能發布。
- **影響**：正常的安全撤銷操作會封鎖受影響專案的後續 Fetch／Pull／Push，已持久化的可信歷史也無法作為輪替基礎。這是核心同步／撤銷可用性問題，不是聲稱資料已被破壞。
- **方向**：將「歷史可信簽章公鑰／已驗證 digest」與「目前可發布／收件者授權」分開。對已持久化的可信點或明確撤銷截止點，保留可驗證的歷史錨；新資料仍不得接受撤銷後的簽章。輪替須從可信點延伸並發布由目前可信裝置簽署的新 checkpoint，不可為了可用性無條件重新信任被撤銷者。
- **驗收**：latest signer 正是被撤銷者、以及中間代由被撤銷者簽署但尚未被本機接受兩種案例，明確決定可接續／拒絕及復原政策；對已接受歷史至少能安全輪替。另測撤銷後冒用其金鑰發布的新內容仍被拒絕。

### R2［中；已重現］版本 Equal 時提前返回，裝置集合改變但無新 commit 不會發布 checkpoint

- **位置**：`crates/sync-core/src/lib.rs:627–638`（Equal 直接 NothingToPush），`:688–700`（recipients 比對在後面的 plan 才執行）；CLI 加入裝置後的成功訊息在 `crates/cli/src/app.rs:501` 附近。
- **觸發與影響**：A 已發布目前 commit，加入裝置 C 後直接 Push。結果 NothingToPush，storage 沒變；C 仍沒有被加密給它的 checkpoint，因此還原 NoMatchingKeys。新增復原金鑰亦受影響；撤銷後在內容不變時也無法主動完成 manifest／checkpoint 的收件者輪替。這與 D12「新增／撤銷裝置強制 checkpoint」及 CLI「下次 Push 會發布新 checkpoint」不符。
- **證據**：`review_probe_pair_without_new_commit`：

```text
PAIR_NO_COMMIT outcome=NothingToPush remote_unchanged=true
restore_error=Some(Crypto(Decrypt("NoMatchingKeys")))
```

- **反證**：原 `d12_new_device_gets_checkpoint_and_can_restore` 在配對後額外建立一個 commit，原撤銷／復原測試也有新 commit，故繞過此早退，無法捕捉本缺陷。
- **方向**：Equal 且 recipients／可信集合未變才 no-op；Equal 但需輪替時允許以相同專案 tip 發布新 generation 的完整 checkpoint，保留 previous digest 與信任鏈。Behind／Diverged／Unrelated 的安全拒絕維持。
- **驗收**：不製造新使用者 commit 即完成加入／撤銷／新增復原收件者 checkpoint；新裝置可還原，專案 commit SHA 不變，只有 storage generation 前進。集合無變的 Equal 仍 no-op。

### R3［中；已重現］Push 已成功但發布後讀回失敗，被標記 Failed 並從恢復清單移除

- **位置**：`crates/sync-core/src/lib.rs:605–615,646–652,887–898`。
- **觸發**：publish_prepared 已成功，接著確認用的 fetch 因網路／讀取錯誤失敗，或遠端已被下一位合法發布者推進而不再等於 local。
- **錯誤路徑**：只有 publish_prepared 的 Err 被轉成 PublishUnknown；其成功之後的 `self.fetch()?` 或確認錯誤直接返回其他 SyncError，外層將之 finish_op(Failed)。終態 Failed 不在 unfinished_ops，日後 recover 不再查證。
- **證據**：`review_probe_successful_push_readback_failure_is_terminal_failed` 使用真實 GitStorage，僅包裝 provider 在成功 publish 後令確認 fetch 回合成讀取錯誤。遠端實際已有一個 commit，journal 卻 Failed，未定案清單為空：

```text
READBACK_FAILURE remote_commits=1 journal=Failed recovery_pending=0
```

- **影響**：發布事實與本機歷史矛盾，使用者得到失敗後無法藉 recover 完成既定確認流程。不宣稱本反例已造成重複發布；問題是失去查證資格及錯誤終態。
- **方向**：分開「確定未發布」與「已推送／仍待確認」。Push 已產生遠端副作用後，確認失敗應保留 Publishing／Unknown（或明確新增待確認狀態）及 planned commit。後續確認應以 storage 是否包含 planned commit、manifest／operation_id 的有效性判斷；不要求遠端永遠恰等於原 tip，以免合法後繼發布被誤判。
- **驗收**：成功 Push 後確認 fetch 失敗，重開後 recover 可查證；若已被合法後繼發布取代，仍能認出原發布已落地；確認本身不能再發布新 commit。保留真正被拒／計畫失敗的 Failed 分類。

## 其餘重點與完成度

- **Fetch**：順序為 storage ancestry／持久化 head 檢查、manifest 驗簽與逐代鏈、逐物件 digest／解密／標頭與 bundle verify，再匯入一次性 ref；最後才 CAS amagi ref。一次性 ref 在物件檢查後刪除。匯入 Git 物件庫是 Fetch 的必要副作用，不能把「工作區不變」擴稱成 repo 完全無寫入。若本機已有 tip，會跳過對應 object 下載，未宣稱完整 storage 掃描。
- **D11／S04**：sync_storage_head 對 journal 既有 head 驗 ancestry及消失拒絕；ensure_never_trusted 同時查持久化 trust 與 amagi ref；verify_chain 依版本列表由可信點逐代 check_follows。原測試有鏡像重建後回滾、同代 fork、斷鏈與曾信任 manifest 消失；首次 TOFU 為已知範圍限制。撤銷與歷史鏈交界仍有 R1。
- **Pull／restore**：一般 behind Pull 建安全 ref後 ff-only；dirty、非選定分支、diverged／unrelated 拒絕。restore_new 在同一 parent 的隨機 staging 初始化、還原、fsck，非空 target 先拒絕，完成時僅 remove_dir 空目錄後 rename，未見覆蓋非空資料的直接路徑。未測原生 Git／使用者在耗時 Fetch 期間同時切換分支或改動工作區；CLI 的 SyncLock 只能互斥本工具，不能代替此類原生 Git 並行保護，不把既有測試擴稱為外部並行安全證據。
- **D15**：CLI engine_config 固定 run_user_hooks=false；ProjectRepo 呼叫均帶 no-hooks 與 fsmonitor=false，自動 GC／maintenance 關閉。對 restore staging 的初始 git init 使用 raw adapter，當下不是 Pull 快轉；沒有據此判 D15 違反。原 hook 測試本輪通過。
- **恢復**：cleanup 及 planned commit 查詢已實作，但 R3 留下確認階段的缺口；recover 對消失 head直接視為未落地，未沿用 sync_storage_head 的完整持久化 head判定，對遠端消失的查證不宜擴稱為「確定從未發布」。這應隨 R3 的結果分類設計一併明確化。
- **DPAPI／keystore**：靜態檢查指標來源與 u32 長度轉換、使用者範圍且 UI_FORBIDDEN，成功後複製輸出、解密 API buffer 清零再 LocalFree；沒有發現可確認的 FFI 指標／釋放缺陷。DPAPI 加解密、竄改拒絕、配對指紋、不覆蓋已初始化、撤銷自己拒絕與復原收件者等五項 Windows 測試通過。固定 entropy 不是另一個祕密，也不防同使用者的惡意程式自行呼叫 DPAPI。檔案暫存＋rename 屬單檔原子替換，device/trust/config 並非一個跨檔交易；未注入初始化中途斷電。未新增 ACL與暫存副本清零為已揭露限制。
- **權限**：TrustSet 把 recovery 排除於 signers，Engine 對 recovery Push 明確拒絕；配對須核對指紋。這些正向／拒絕案例通過，不代表已處理歷史簽章撤銷時點。
- **CLI**：有 init/device/storage/project/status/fetch/pull/push/restore/history/recover；狀態變更主要路徑持有資料目錄 SyncLock。json 成功／應用錯誤輸出與 exit 1/3/4已有端到端測試；clap 參數錯誤仍走其預設 stderr／exit 2，不能將 `--json` 宣稱擴張為參數錯誤也必有一個 stdout JSON。normalize 存在路徑取 canonical，未存在路徑僅絕對化；未驗 UNC及其他複雜路徑別名。restore 既有 project_id 沿用原登記，呼叫者須理解本次 --repo 不會更新舊登記。
- **A1–A11**：A1/A2/A3/A4/A6/A7/A8 有對應程式；A5 有標頭比對但負向偽造案例未測；A9 明確限制；A10/S05 與 A11 跨行程鎖仍排後續。TOFU、CLI 無復原匯入與不寫 log 依已知範圍處理。未發現另行實作 UI／installer等計畫外成果。

## 值得比較的方案

- 信任資料建議保留「目前授權集合＋歷史公鑰與撤銷截止點／已驗證錨」，不要直接把撤銷等同刪除所有驗歷史的能力。收益是安全輪替與可復原性，成本是信任狀態遷移、時點規則及測試。替代方案可在撤銷前完成受鎖保護的 checkpoint 輪替並保存錨，但要處理遠端錯誤與各專案部分失敗，不能只交換兩個指令順序。
- R3 建議保留既有 planned commit 作事實查證，增補確認狀態分類即可，無需把重試變成重新發布。原兩階段 prepare／publish_prepared 可保留。

## 實際執行與限制

- 隔離副本：`D:\projects\agent\Amagi Sync\.review-m1-core-r1`，複製 Cargo.toml／lock／crates；未複製原 target或poc，所有產物留副本。
- `cargo fmt --manifest-path <副本>/Cargo.toml --all -- --check`：exit 0。
- `cargo clippy --offline --locked --workspace --all-targets -- -D warnings`：exit 0，`clippy.txt`。
- `cargo test --offline --locked --workspace`：exit 0，94／0，`tests.txt`；含sync-core 19、keystore 5、CLI 4。原版測試二進位已建置執行後，才在副本測試來源附加 probe；原版94項輸出與另一次probe輸出分開保留。
- `cargo test --offline --locked -p amagi-sync-core review_probe -- --nocapture`：exit 0，三個 observational probes 通過，`probes.txt`、`review-probes.rs`；通過表示缺陷被重現，不是產品正確。
- 另執行 `cargo test --offline --locked -p amagi-sync-core --no-run` 確認原版測試可建置，`probe-prepare.txt`。
- 合成Git／Windows DPAPI測試採提升執行；不連GitHub、不修改既有使用者remote。CLI測試Inherit會讀目前使用者設定，不因此寫入global config。
- 原始程式、diff、規格與完成宣稱為靜態審閱；本輪沒有執行 release build，亦未重演未留輸出的23項突變。沒有假稱驗證真實中斷、SourceTree、GitHub、缺 prerequisite／偽造標頭、跨行程鎖或所有未測驗收項。

## 接手

請主導方逐項攤開評估 R1–R3（採納／部分採納／異議、理由與嚴重度），高風險及歷史信任／撤銷有實質取捨者先呈老爺裁決。裁決與修正證據寫入 `.amagi/reports/2026-11-26-m1-core-r1-resolution.md`，附下一步；建議補齊上述反例與安全負向回歸後，再進步驟8總驗。審查方未代填主導方裁決或修改成果。