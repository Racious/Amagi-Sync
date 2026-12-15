---
type: review-brief
topic: header-version
date: 2026-12-15
---

# 標題列常駐版號：審查交辦單

目前狀態：r1 待審。

<!-- ROUNDS -->

## r1

### 目的與驗收

- 老爺原話：「介面好像沒有地方顯示我們當前版本 這樣查起來要確認不太方便」；裁決「標題列常駐版號」。
- 驗收：任何畫面（含第一次設定畫面）都能在標題列看到目前版本；既有狀態列版號與「檢查更新」不變。

### Repo／範圍

- Repo：`D:\projects\agent\Amagi Sync\amagi-sync`，branch `main`，base `dba3298`（HEAD）。
- 範圍：工作樹未提交變更（unstaged），取得時間 2026-12-15 15:25 前後：
  - `desktop/src/App.vue`（+2）
  - `desktop/src/style.css`（+7）
  - `desktop/e2e/drive.mjs`（+2）
  - `.amagi/workflow-state.md`（軌跡，非受審）
- 比較：`git diff dba3298 -- desktop`。

### 必要背景

- 硬性限制：公司電腦，測試只用合成資料；不寫入正式資料目錄。
- 已裁決：放標題列（甲案），不是只補設定畫面（乙案）。
- 可討論：顯示格式（`v0.2.2`）、樣式、`v-if` 處理。
- 版號來源 `api.appVersion()`（Tauri `app_version`），於 `onMounted` 載入；讀不到時 `version` 為 null，既有行為。
- 本變更將隨後續 0.2.3 發布；版號升級不在本次範圍。

### 完成宣稱與證據

- 軌跡：`.amagi/workflow-state.md`「工作線：標題列常駐版號（0.2.3）」步驟 1–2。
- `npm run build`（vue-tsc＋vite）通過；`npm test` 23／0。
- 實機 e2e `node e2e/drive.mjs`（真實視窗、合成資料）108／0，含新增兩項：
  - 「標題列常駐顯示目前版本，且與狀態列一致」→ `"v0.2.2"`
  - 「第一次設定畫面的標題列也顯示目前版本」→ `"v0.2.2"`
- 未測：窄視窗下標題列擠壓的外觀（未截圖目視）。

### 審查重點

- 正確性：版號在第一次設定、錯誤（fatal）等狀態是否都會顯示；`h1` 文字檢查（e2e「視窗標題列顯示程式名稱」）不受影響。
- e2e 新檢查是否真的能抓到退化（例如比對寫法若兩邊都為 null 是否誤判通過）。
- 完成度：宣稱與 diff 是否一致，有無計畫外變更。
