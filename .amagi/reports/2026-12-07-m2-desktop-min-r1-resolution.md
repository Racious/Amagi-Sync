---
type: review-resolution
project: amagi-sync
topic: m2-desktop-min
round: r1
date: 2026-12-07
lead: Claude（天城）
reviewer: Codex
---

# 評估與修正結果：M2 B 段最小桌面視窗 r1

- 報告：`.amagi/reports/2026-12-07-m2-desktop-min-r1-review.md`（15:44 落檔）。
- 範圍核對：報告所列 base `956a6b5`、26 檔範圍與交辦一致；報告記錄的四個關鍵檔 SHA-256 為修正前的版本，下列修正之後這四檔中 `App.vue`、`api.ts`、`text.ts` 已變更。
- 使用者指示（2026-12-07）：審查報告出來後自行偵測並接續，不需提醒。兩項必要修正皆為「明確有效＋標準修法＋無實質取捨」的中度問題，依工作流逕行修正；「視窗關閉策略」有真實取捨，未動手，呈使用者裁決。

## 逐項評估

| 項目 | 嚴重度 | 評估 | 理由 |
|---|---|---|---|
| R1 專案狀態與 Push 訊息忽略逐 ref 差異 | 中 | **採納** | 屬實。`stateOf` 只看彙總 `relation`，`PushReport` 型別漏了 `refs`。視窗雖只能加入單分支，但清單會載入 CLI 登記的多分支專案，使用者會把「主要分支已發布」誤認為全部完成，正好違反「不製造成功假象」。 |
| R2 整體重新整理失敗時殘留舊狀態 | 中 | **採納** | 屬實。`loadAll` 的 catch 只設橫幅，既有各列仍顯示上一次的「已同步」。 |
| 非預期錯誤形狀（`kind` 不認得時 `errorMessage` 回 undefined） | 低（審查方未列必修） | **採納** | 目前後端不會送出這種形狀，但修法只有幾行，且能避免日後新增錯誤種類時畫面空白。 |
| 型別非完整鏡像（`Status.fetched` 省略未使用欄位） | 資訊 | 不修 | 前端只宣告用得到的欄位，屬刻意的子集；造成問題的 `refs` 已隨 R1 補齊。 |
| `core:default` 不等於只允許六個指令 | 資訊 | **採納（文件）** | 交辦單與 `TASKS.md` 的說法過度簡化，已更正措辭：安全邊界在「本機前端＋Rust 服務層檢查」，不是 capability。 |
| 29 項腳本未隨交辦保存、無法獨立重跑 | 完成度 | **採納** | 腳本改為自足（自建合成環境、自行啟動與關閉視窗）並納入 repo `desktop/e2e/drive.mjs`。 |
| `json_shapes_match_frontend_types` 不足以支持「逐欄完整一致」 | 完成度 | **部分採納** | 同意該測試只驗少數欄位，文件已不再宣稱逐欄一致。本輪未加自動比對兩端型別的機制（需引入型別產生工具，超出最小範圍）；改以前端測試的型別化 fixture 與實機腳本涵蓋實際用到的欄位。 |
| 方案 1：逐 ref 語意放前端或共用服務層 | 方案 | 採審查方建議的前者 | 只改前端，不擴張引擎與 CLI 的回歸範圍。`blocked` 的判定與服務層 `push_ref_blocked`／批次分類保持一致，並在程式註解標明對應來源。 |
| 方案 2：獨立 desktop 套件或納入 workspace | 方案 | 維持現案 | 與審查方結論相同。`TASKS.md` 已分列兩套驗證命令。 |
| 方案 3：視窗關閉時 Push 進行中 | 方案 | **待使用者裁決** | 見下方。 |
| 偶發失敗不應以「負載導致」定論 | 提醒 | **採納** | 同意。文件措辭改為「根因未明」，不再推測。 |

## 待使用者裁決：視窗關閉時 Push 進行中

- 現況：關閉視窗即結束程式；若 Push 正在進行，結果可能是已發布、未發布或未確認，下次需以 CLI `recover` 查證。引擎有 publishing 紀錄與 recover 機制，不會因此損毀資料，但使用者會不知道那次 Push 有沒有成功。本輪未實測這個邊界。
- 選項甲（維持現況）：不改；在已知限制註明。
- 選項乙（關閉時等待）：操作進行中攔下關閉請求，顯示「同步進行中，完成後自動關閉」。需要後端追蹤進行中的操作並處理視窗生命週期，另須在「發布前」「發布後確認前」兩個時間點實測。
- 主導方建議：乙，但放在家中實機測試之後；這次提交先以甲交付並明列限制。

## 修正內容

| 項目 | 修正 | 位置 |
|---|---|---|
| R1 | `PushReport`／`PullReport` 補上 `refs` 與逐 ref 結果型別；`stateOf` 改為彙總 allowlist 內所有 ref，只有全部相等才是「已同步」，沒有逐 ref 資料時不顯示已同步；新增 `refState`、`refLines`（多 ref 時逐項列出）；`pushMessage`／`pullMessage` 改收完整報告，主要分支成功但有 ref 被擋時回「部分完成」（非成功樣式）並附逐 ref 明細 | `desktop/src/api.ts`、`text.ts`、`App.vue` |
| R2 | `loadAll` 開始時先讓既有各列失效（清除狀態、確認列）；前置查詢失敗時各列顯示「重新整理失敗，未能確認此專案的狀態」，保留專案名稱但不保留舊狀態 | `desktop/src/App.vue` |
| 錯誤形狀 | `toCmdError` 驗證 `kind` 是否為已知種類、`message` 是否為字串，否則歸為 `failed` | `desktop/src/api.ts` |
| 可重跑性 | 實機腳本納入 repo 並加入多分支（8 節）與重新整理失敗（9 節）情境 | `desktop/e2e/drive.mjs` |
| 前端測試 | 新增 9 項（Node 內建測試執行器，不增加執行期依賴；開發依賴加 `@types/node`） | `desktop/src/text.test.ts`、`package.json`、`tsconfig.json` |

## 驗證證據（主導方實跑）

- `cd desktop && npm test`：9 通過、0 失敗。涵蓋審查方指定的驗收：主要分支 equal 而次分支 ahead／behind／diverged／未發布皆不顯示已同步；Published＋其他 ref 被擋（behind、diverged、unrelated、tag 衝突、tag 不在歷史內、checkpoint 被擋）為部分完成；保留單分支、全部成功、stale 顯示的回歸案例；未知錯誤形狀歸為一般錯誤。
- `npm run build`（`vue-tsc --noEmit`＋`vite build`）exit 0。
- `desktop/src-tauri`：`cargo fmt --check` exit 0；`cargo clippy --all-targets -- -D warnings` 通過；`cargo test` 6 通過、0 失敗（後端未改）。
- 實機 `node e2e/drive.mjs`（重建後的 release 視窗）：46 項全過。新增情境以真實引擎重現審查方的反例——CLI 登記 `main`、`dev` 兩分支並發布；`main` 新增 commit、`dev` 退回一個 commit 後在視窗按 Push：訊息為「部分完成：已發布第 2 代…；但 dev 未發布」、非成功樣式、保管庫確實前進、專案狀態為「待下載（1／2 個）」而非已同步；Pull 後 `dev` 回到已發布 commit、整體已同步。把資料庫暫時換成無效檔案後重新整理：出現錯誤橫幅、兩列皆為「無法取得狀態」；復原後回到已同步。
- 主 workspace：本輪修正未動 `crates/`；`cargo fmt --all -- --check` exit 0。全套測試未因本輪修正重跑（先前 4 次的結果見交辦單）。

## 未做與限制

- 未送 r2 複審。
- 修正前的失敗未由主導方另行重現（以審查方的函式實測為據）；主導方的證據是修正後的測試與實機結果。
- 未做突變檢查。
- 視窗關閉策略待裁決（見上）。
- 兩端型別仍為手寫對應，沒有自動比對。

## 下一步

- 出 Commit 預覽，待使用者確認後提交。
- 使用者裁決視窗關閉策略。
- 跨機實測第 2–4 步；追查偶發測試失敗的根因。
