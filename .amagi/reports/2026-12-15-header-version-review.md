---
title: Amagi Sync 標題列常駐版號獨立審查
type: review
date: 2026-12-15
reviewer: Codex 互動審查
---

目前狀態：r1 已完成，無必要修正，待主導方評估。基準見本輪末尾。

<!-- ROUNDS -->

## r1

### 版本與範圍

2026-12-15，main，HEAD dba3298acc77118d5b5ceef1b4bb51f002172b97。依 .amagi/reports/2026-12-15-header-version-brief.md 審查 git diff dba3298 -- desktop。無 staged 變更。App.vue +2、style.css +7、e2e/drive.mjs +2 均在計畫內。軌跡只用於核對宣稱。

### 結論與必要修正

本輪無重大發現，無必要修正。版號成功載入後，主畫面、第一次設定與 fatal 畫面共用同一標題列。

- desktop/src/App.vue:295–355 的 loadVersion 與 refreshAll 分別啟動。header 在 main 之外，設定狀態與 fatal 均不會卸載版號。版號是 h1 的同層元素，drive.mjs:201 的精確文字檢查仍成立。style.css:64–125 讓內容區獨立捲動。狀態列及檢查更新未改。
- desktop/src/api.ts:301 → src-tauri/src/update.rs:84–86 取執行中套件版號，無須先讀取專案資料。tauri.conf.json:4 仍是 0.2.2，符合範圍。若版號 IPC 尚未完成或本身失敗，v-if 會隱藏版號，失敗後本次掛載不重試。這與本機資訊載入失敗顯示 fatal 是兩件事。

### 測試能抓到什麼

在 repo 外的 TEMP 以 Node 記憶體合成 text 回傳值，抽取 drive.mjs:209、210、368 原斷言執行，退出 0。以下依序為狀態列、主畫面標題、第一次設定標題的判定。

| 標題／狀態列 | 狀態列 | 主畫面 | 第一次設定 |
|---|---|---|---|
| null／null | 失敗 | 失敗 | 失敗 |
| null／版本 0.2.2 | 通過 | 失敗 | 失敗 |
| v0.2.1／版本 0.2.2 | 通過 | 失敗 | 通過 |
| v0.2.2／版本 0.2.2 | 通過 | 通過 | 通過 |
| v0.2.1／版本 0.2.1 | 通過 | 通過 | 通過 |

兩邊缺失時，主畫面比較的是 null 與字串 vundefined，不會誤過。第一次設定只驗格式，兩處同步顯示舊版也能通過。drive.mjs:146–160 全頁查詢 innerText，未限制位置或驗證實際可見性，idle 也未等待獨立的版號請求。

### 值得比較的方案

保留共用版號來源。若要加強回歸保障，可讓兩項檢查都在 header.bar 內限時等候可見元素，比對本次受測建置的預期版號，並保留狀態列一致性檢查。成本是提供與受測執行檔配套的版本資料，直接讀另一版工作樹設定可能誤報。用錯版、移出標題列及隱藏元素三種情境驗證。

### 證據與限制

git diff --check dba3298 -- desktop 退出 0，僅換行轉換警告。軌跡 1422–1424 與 brief 一致，記載 build 通過、單測 23／0、實機 e2e 108／0 及兩筆 v0.2.2。指定材料未附完整輸出與各命令退出碼，本輪未重跑這三項。fatal 依程式分支判讀，未實機誘發，亦未目視最小寬度 720 的排版。合成斷言結果不代表實機驗證。

### 接手

主導方逐項評估測試補強與未測邊界，將裁決、修正證據（如有）及下一步記於 .amagi/reports/2026-12-15-header-version-resolution.md。

### 交辦單基準

.amagi/reports/2026-12-15-header-version-brief.md 自輪次標記起 N=41，原始位元組 SHA-256 848a2e3bae9c4bfcfe400392e28df38db22c2f04eaa7348fb40485567c89e3d9，計算退出 0。
