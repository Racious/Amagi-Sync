<script setup lang="ts">
import { onMounted, reactive, ref } from "vue";
import { api, toCmdError, type AppInfo, type Project, type StatusView } from "./api.ts";
import {
  errorMessage,
  folderName,
  notesOf,
  pullMessage,
  pushMessage,
  refLines,
  stateOf,
  type Message,
} from "./text.ts";

interface Row {
  project: Project;
  /** 最近一次取得的狀態；取得失敗時為 null（不保留舊狀態，避免把舊資料當成現況） */
  view: StatusView | null;
  statusError: Message | null;
  /** 最近一次 Push／Pull 的結果 */
  message: Message | null;
  /** Push 因未提交變更被擋下，等待使用者確認 */
  confirmDirty: boolean;
  loading: boolean;
}

const info = ref<AppInfo | null>(null);
const rows = reactive<Row[]>([]);
/** 同一時間只執行一個操作（服務層共用一把鎖，併發只會得到「忙碌中」） */
const busy = ref(false);
const fatal = ref<Message | null>(null);

const adding = ref(false);
const addRepo = ref("");
const addBranch = ref("main");
const addError = ref<Message | null>(null);

async function exclusive(work: () => Promise<void>): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  try {
    await work();
  } finally {
    busy.value = false;
  }
}

async function refreshRow(row: Row): Promise<void> {
  row.loading = true;
  try {
    row.view = await api.projectStatus(row.project.repo);
    row.statusError = null;
  } catch (e) {
    row.view = null;
    row.statusError = errorMessage(toCmdError(e));
  } finally {
    row.loading = false;
  }
}

/** 重新整理失敗時每一列顯示的說明：舊狀態已清除，不得當成現況。 */
const UNCONFIRMED: Message = {
  tone: "error",
  text: "重新整理失敗，未能確認此專案的狀態",
  details: [],
};

async function loadAll(): Promise<void> {
  fatal.value = null;
  // 先讓既有各列的狀態失效：之後任何一步失敗，都不會留下看似剛確認過的舊狀態
  for (const row of rows) {
    row.view = null;
    row.statusError = null;
    row.confirmDirty = false;
    row.loading = true;
  }
  try {
    info.value = await api.appInfo();
    if (!info.value.initialized) {
      rows.splice(0);
      return;
    }
    const projects = await api.listProjects();
    const previous = new Map(rows.map((r) => [r.project.project_id, r]));
    rows.splice(
      0,
      rows.length,
      ...projects.map((project) => ({
        project,
        view: null,
        statusError: null,
        message: previous.get(project.project_id)?.message ?? null,
        confirmDirty: false,
        loading: true,
      })),
    );
    // 逐一查詢：每次查詢都會取得同一把鎖
    for (const row of rows) {
      await refreshRow(row);
    }
  } catch (e) {
    fatal.value = errorMessage(toCmdError(e));
    for (const row of rows) {
      if (row.loading) {
        row.loading = false;
        row.view = null;
        row.statusError = UNCONFIRMED;
      }
    }
  }
}

function refreshAll(): Promise<void> {
  return exclusive(loadAll);
}

function push(row: Row, allowDirty: boolean): Promise<void> {
  return exclusive(async () => {
    row.message = null;
    row.confirmDirty = false;
    try {
      const report = await api.push(row.project.repo, allowDirty);
      if (report.outcome.kind === "refused_dirty") {
        row.confirmDirty = true;
      } else {
        row.message = pushMessage(report);
      }
    } catch (e) {
      row.message = errorMessage(toCmdError(e));
    }
    await refreshRow(row);
  });
}

function pull(row: Row): Promise<void> {
  return exclusive(async () => {
    row.message = null;
    row.confirmDirty = false;
    try {
      const report = await api.pull(row.project.repo);
      row.message = pullMessage(report);
    } catch (e) {
      row.message = errorMessage(toCmdError(e));
    }
    await refreshRow(row);
  });
}

function addProject(): Promise<void> {
  return exclusive(async () => {
    addError.value = null;
    try {
      const project = await api.projectAdd(addRepo.value, addBranch.value);
      const row: Row = reactive({
        project,
        view: null,
        statusError: null,
        message: null,
        confirmDirty: false,
        loading: true,
      });
      rows.push(row);
      adding.value = false;
      addRepo.value = "";
      addBranch.value = "main";
      await refreshRow(rows[rows.length - 1]);
    } catch (e) {
      addError.value = errorMessage(toCmdError(e));
    }
  });
}

onMounted(refreshAll);
</script>

<template>
  <div class="shell">
    <header class="bar">
      <h1>Amagi Sync</h1>
      <span class="spacer" />
      <button
        v-if="info?.initialized"
        data-testid="add-toggle"
        :disabled="busy"
        @click="adding = !adding"
      >
        ＋ 加入專案
      </button>
      <button data-testid="refresh" :disabled="busy" @click="refreshAll">重新整理</button>
    </header>

    <main class="content">
      <p v-if="fatal" class="banner fail" data-testid="fatal">{{ fatal.text }}</p>

      <section v-if="info && !info.initialized" class="empty" data-testid="not-initialized">
        <h2>這台電腦尚未初始化</h2>
        <p>請先在命令列執行 <code>amagi-sync init</code>，再回到此視窗按「重新整理」。</p>
        <p class="dim">資料目錄：{{ info.data_dir }}</p>
      </section>

      <template v-else-if="info">
        <p v-if="!info.storage_url" class="banner warn" data-testid="no-storage">
          尚未設定保管庫：請在命令列執行 <code>amagi-sync storage add --url &lt;網址&gt;</code>
        </p>

        <form v-if="adding" class="add" data-testid="add-form" @submit.prevent="addProject">
          <label>
            專案資料夾（絕對路徑）
            <input
              v-model="addRepo"
              data-testid="add-repo"
              placeholder="D:\projects\my-project"
              spellcheck="false"
            />
          </label>
          <label class="narrow">
            分支
            <input v-model="addBranch" data-testid="add-branch" spellcheck="false" />
          </label>
          <button type="submit" class="primary" data-testid="add-submit" :disabled="busy">
            加入
          </button>
          <button type="button" :disabled="busy" @click="adding = false">取消</button>
          <p v-if="addError" class="msg" :class="addError.tone" data-testid="add-error">
            {{ addError.text }}
          </p>
        </form>

        <p v-if="rows.length === 0 && !adding" class="empty" data-testid="no-projects">
          尚未加入任何專案。按右上角「＋ 加入專案」登記本機的 Git 專案。
        </p>

        <ul class="rows">
          <li
            v-for="row in rows"
            :key="row.project.project_id"
            class="row"
            :class="{ stale: row.view?.kind === 'stale' }"
            :data-testid="`row-${folderName(row.project.repo)}`"
          >
            <div class="head">
              <div class="title">
                <strong>{{ folderName(row.project.repo) }}</strong>
                <span class="mono dim">{{ row.project.branches.join("、") }}</span>
              </div>
              <span v-if="row.loading" class="tag mute" data-testid="state">檢查中…</span>
              <span
                v-else-if="row.view"
                class="tag"
                :class="stateOf(row.view.status).tone"
                data-testid="state"
              >
                <span aria-hidden="true">{{ stateOf(row.view.status).icon }}</span>
                {{ stateOf(row.view.status).text }}
              </span>
              <span v-else class="tag fail" data-testid="state">
                <span aria-hidden="true">✕</span> 無法取得狀態
              </span>
              <span class="spacer" />
              <button
                data-testid="pull"
                :class="{ primary: row.view && stateOf(row.view.status).suggest === 'pull' }"
                :disabled="busy"
                @click="pull(row)"
              >
                Pull
              </button>
              <button
                data-testid="push"
                :class="{ primary: row.view && stateOf(row.view.status).suggest === 'push' }"
                :disabled="busy"
                @click="push(row, false)"
              >
                Push
              </button>
            </div>
            <p class="path mono dim">{{ row.project.repo }}</p>
            <p v-if="row.statusError" class="msg" :class="row.statusError.tone" data-testid="status-error">
              {{ row.statusError.text }}
            </p>
            <ul v-if="row.view && refLines(row.view.status).length > 0" class="notes" data-testid="refs">
              <li v-for="line in refLines(row.view.status)" :key="line" class="mono">{{ line }}</li>
            </ul>
            <ul v-if="row.view && notesOf(row.view).length > 0" class="notes" data-testid="notes">
              <li v-for="note in notesOf(row.view)" :key="note">{{ note }}</li>
            </ul>
            <div v-if="row.confirmDirty" class="confirm" data-testid="confirm-dirty">
              <span>
                工作區有未提交的變更。Push 只會同步<strong>已提交</strong>的內容，未提交的部分不會上傳。
              </span>
              <button class="primary" data-testid="confirm-dirty-yes" :disabled="busy" @click="push(row, true)">
                只同步已提交的內容
              </button>
              <button data-testid="confirm-dirty-no" :disabled="busy" @click="row.confirmDirty = false">
                取消
              </button>
            </div>
            <div v-if="row.message" class="msg" :class="row.message.tone" data-testid="message">
              {{ row.message.text }}
              <ul v-if="row.message.details.length > 0" data-testid="message-details">
                <li v-for="line in row.message.details" :key="line">{{ line }}</li>
              </ul>
            </div>
          </li>
        </ul>
      </template>
    </main>

    <footer v-if="info?.initialized" class="status" data-testid="statusbar">
      <span>保管庫：<span class="mono">{{ info.storage_url ?? "未設定" }}</span></span>
      <span class="spacer" />
      <span>此裝置指紋：<span class="mono">{{ info.fingerprint }}</span></span>
    </footer>
  </div>
</template>
