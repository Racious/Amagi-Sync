<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import {
  api,
  toCmdError,
  type AppInfo,
  type AvailableProjects,
  type Project,
  type StatusView,
  type TrustNotice,
} from "./api.ts";
import AvailablePanel from "./AvailablePanel.vue";
import InvitePanel from "./InvitePanel.vue";
import SetupPanel from "./SetupPanel.vue";
import UpdatePanel from "./UpdatePanel.vue";
import {
  errorMessage,
  folderName,
  formatTime,
  noticeText,
  notesOf,
  parentDir,
  pullMessage,
  pushView,
  refLines,
  rotateOutcome,
  withTrustNote,
  stateOf,
  type Message,
} from "./text.ts";

interface Row {
  project: Project;
  /** 最近一次取得的狀態；取得失敗時為 null（不保留舊狀態，避免把舊資料當成現況） */
  view: StatusView | null;
  statusError: Message | null;
  /** 最近一次 Push／Pull／重新加密／取回的結果 */
  message: Message | null;
  /** 因未提交變更被擋下、等待使用者確認的動作 */
  confirmDirty: "push" | "rotate" | null;
  /** 等待確認的那次操作已另外發布了信任清單：確認後的結果要接著交代 */
  trustNoted: boolean;
  loading: boolean;
}

const info = ref<AppInfo | null>(null);
const rows = reactive<Row[]>([]);
/** 同一時間只執行一個操作（服務層共用一把鎖，併發只會得到「忙碌中」） */
const busy = ref(false);
const fatal = ref<Message | null>(null);
/** 第一次設定等整體性操作的結果 */
const flash = ref<Message | null>(null);

const adding = ref(false);
const addRepo = ref("");
const addBranch = ref("main");
const addError = ref<Message | null>(null);

const inviting = ref(false);
const storageUrl = ref("");
const storageError = ref<Message | null>(null);

/** 尚未查看的信任名單變動 */
const notices = ref<TrustNotice[]>([]);
/** 保管庫裡可取回的專案；尚未取得或取得失敗時為 null */
const available = ref<AvailableProjects | null>(null);
const availableError = ref<Message | null>(null);

/** 建議取回位置的上層資料夾：與本機第一個專案相同 */
const baseDir = computed(() => (rows.length > 0 ? parentDir(rows[0].project.repo) : null));

async function exclusive(work: () => Promise<void>): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  try {
    await work();
  } finally {
    busy.value = false;
  }
}

function newRow(project: Project, message: Message | null): Row {
  return {
    project,
    view: null,
    statusError: null,
    message,
    confirmDirty: null,
    trustNoted: false,
    loading: true,
  };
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

/** 通知存在本機，不連網；各操作之後重讀一次（同步可能帶來新的變動）。 */
async function loadNotices(): Promise<void> {
  notices.value = await api.trustNotices();
}

/** 可取回專案清單需連網；失敗不影響其他畫面，只在該區塊說明。 */
async function loadAvailable(): Promise<void> {
  try {
    available.value = await api.availableProjects();
    availableError.value = null;
  } catch (e) {
    available.value = null;
    availableError.value = errorMessage(toCmdError(e));
  }
}

async function loadAll(): Promise<void> {
  fatal.value = null;
  // 先讓既有各列的狀態失效：之後任何一步失敗，都不會留下看似剛確認過的舊狀態
  for (const row of rows) {
    row.view = null;
    row.statusError = null;
    row.confirmDirty = null;
    row.loading = true;
  }
  available.value = null;
  availableError.value = null;
  try {
    info.value = await api.appInfo();
    if (!info.value.initialized) {
      rows.splice(0);
      notices.value = [];
      return;
    }
    const projects = await api.listProjects();
    const previous = new Map(rows.map((r) => [r.project.project_id, r]));
    rows.splice(
      0,
      rows.length,
      ...projects.map((project) => newRow(project, previous.get(project.project_id)?.message ?? null)),
    );
    // 逐一查詢：每次查詢都會取得同一把鎖
    for (const row of rows) {
      await refreshRow(row);
    }
    if (info.value.storage_url !== null) {
      await loadAvailable();
    }
    await loadNotices();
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

/** 單一專案的操作結束後：更新該列，並重讀通知（失敗時維持原有通知，不影響操作結果）。 */
async function afterRowAction(row: Row): Promise<void> {
  await refreshRow(row);
  try {
    await loadNotices();
  } catch {
    /* 下次重新整理會再讀 */
  }
}

function push(row: Row, allowDirty: boolean): Promise<void> {
  return exclusive(async () => {
    row.message = null;
    row.confirmDirty = null;
    // 確認未提交變更後的重試：前一次若已發布信任清單，這次的結果要接著交代
    const carried = allowDirty && row.trustNoted;
    row.trustNoted = false;
    try {
      const view = pushView(await api.push(row.project.repo, allowDirty), carried);
      row.confirmDirty = view.confirmDirty ? "push" : null;
      row.message = view.message;
      row.trustNoted = view.trustNoted;
    } catch (e) {
      row.message = withTrustNote(errorMessage(toCmdError(e)), carried);
    }
    await afterRowAction(row);
  });
}

function pull(row: Row): Promise<void> {
  return exclusive(async () => {
    row.message = null;
    row.confirmDirty = null;
    try {
      const report = await api.pull(row.project.repo);
      row.message = pullMessage(report);
    } catch (e) {
      row.message = errorMessage(toCmdError(e));
    }
    await afterRowAction(row);
  });
}

/** 重新加密：發布加密給目前可信清單的完整版本（新加入的裝置才讀得到）。 */
function rotate(row: Row, allowDirty: boolean): Promise<void> {
  return exclusive(async () => {
    row.message = null;
    row.confirmDirty = null;
    const carried = allowDirty && row.trustNoted;
    row.trustNoted = false;
    try {
      const outcome = rotateOutcome(await api.rotate(row.project.repo, allowDirty), carried);
      row.confirmDirty = outcome.confirmDirty ? "rotate" : null;
      row.message = outcome.message;
      row.trustNoted = outcome.trustNoted;
    } catch (e) {
      row.message = withTrustNote(errorMessage(toCmdError(e)), carried);
    }
    await afterRowAction(row);
  });
}

function confirmDirty(row: Row): Promise<void> {
  return row.confirmDirty === "rotate" ? rotate(row, true) : push(row, true);
}

function addProject(): Promise<void> {
  return exclusive(async () => {
    addError.value = null;
    try {
      const project = await api.projectAdd(addRepo.value, addBranch.value);
      rows.push(newRow(project, null));
      adding.value = false;
      addRepo.value = "";
      addBranch.value = "main";
      await refreshRow(rows[rows.length - 1]);
    } catch (e) {
      addError.value = errorMessage(toCmdError(e));
    }
  });
}

/** 取回完成（由可取回專案區塊在同一個互斥區段內呼叫）。 */
async function onRestored(project: Project, message: Message): Promise<void> {
  rows.push(newRow(project, message));
  await refreshRow(rows[rows.length - 1]);
  await loadAvailable();
}

function setStorage(): Promise<void> {
  return exclusive(async () => {
    storageError.value = null;
    try {
      await api.storageAdd(storageUrl.value);
      storageUrl.value = "";
      flash.value = { tone: "ok", text: "已設定保管庫", details: [] };
      await loadAll();
    } catch (e) {
      storageError.value = errorMessage(toCmdError(e));
    }
  });
}

function ackNotices(): Promise<void> {
  return exclusive(async () => {
    const last = notices.value[notices.value.length - 1];
    if (last === undefined) return;
    try {
      await api.trustNoticesAck(last.event_id);
      await loadNotices();
    } catch (e) {
      fatal.value = errorMessage(toCmdError(e));
    }
  });
}

/** 目前執行中的版本；讀不到時不顯示 */
const version = ref<string | null>(null);
const updater = ref<InstanceType<typeof UpdatePanel> | null>(null);

async function loadVersion(): Promise<void> {
  try {
    version.value = await api.appVersion();
  } catch {
    version.value = null;
  }
}

function manualRefresh(): Promise<void> {
  flash.value = null;
  return refreshAll();
}

onMounted(() => {
  void loadVersion();
  void refreshAll();
});
</script>

<template>
  <div class="shell">
    <header class="bar">
      <h1>Amagi Sync</h1>
      <!-- 任何畫面（含第一次設定）都能確認目前版本 -->
      <span v-if="version" class="ver" data-testid="app-version">v{{ version }}</span>
      <span class="spacer" />
      <button
        v-if="info?.initialized && info.storage_url"
        data-testid="invite-toggle"
        :disabled="busy"
        @click="inviting = true"
      >
        邀請新電腦
      </button>
      <button
        v-if="info?.initialized"
        data-testid="add-toggle"
        :disabled="busy"
        @click="adding = !adding"
      >
        ＋ 加入專案
      </button>
      <button data-testid="refresh" :disabled="busy" @click="manualRefresh">重新整理</button>
    </header>

    <main class="content">
      <p v-if="fatal" class="banner fail" data-testid="fatal">{{ fatal.text }}</p>
      <UpdatePanel ref="updater" :busy="busy" :exclusive="exclusive" />
      <p v-if="flash" class="msg flash" :class="flash.tone" data-testid="flash">{{ flash.text }}</p>

      <SetupPanel
        v-if="info && !info.initialized"
        :info="info"
        :busy="busy"
        :exclusive="exclusive"
        :reload="loadAll"
        @done="flash = $event"
      />

      <template v-else-if="info">
        <form
          v-if="!info.storage_url"
          class="add"
          data-testid="no-storage"
          @submit.prevent="setStorage"
        >
          <label>
            尚未設定保管庫：請輸入保管庫位址（GitHub Private repository；位址不得含帳號密碼）
            <input
              v-model="storageUrl"
              data-testid="storage-url"
              placeholder="https://github.com/帳號/保管庫.git"
              spellcheck="false"
            />
          </label>
          <button type="submit" class="primary" data-testid="storage-submit" :disabled="busy">
            設定保管庫
          </button>
          <p v-if="storageError" class="msg" :class="storageError.tone" data-testid="storage-error">
            {{ storageError.text }}
          </p>
        </form>

        <section v-if="notices.length > 0" class="panel notice" data-testid="notices">
          <div class="panel-head">
            <h3>信任名單有變動</h3>
            <span class="spacer" />
            <button data-testid="notices-ack" :disabled="busy" @click="ackNotices">知道了</button>
          </div>
          <ul class="notes">
            <li v-for="n in notices" :key="n.event_id">
              <span class="dim">{{ formatTime(n.at) }}</span> {{ noticeText(n) }}
            </li>
          </ul>
        </section>

        <InvitePanel
          v-if="inviting"
          :busy="busy"
          :exclusive="exclusive"
          :reload="loadAll"
          @close="inviting = false"
        />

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

        <AvailablePanel
          :available="available"
          :error="availableError"
          :busy="busy"
          :exclusive="exclusive"
          :base-dir="baseDir"
          :restored="onRestored"
        />

        <p v-if="rows.length === 0 && !adding" class="empty" data-testid="no-projects">
          這台電腦尚未加入任何專案。按右上角「＋ 加入專案」登記本機的 Git 專案；保管庫裡已有的專案會列在上方，可直接取回。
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
            <div
              v-if="row.view?.status.rotation && row.confirmDirty === null"
              class="confirm"
              data-testid="rotation"
            >
              <span>
                裝置清單有變動：重新加密後，新加入的裝置才讀得到此專案（已撤銷的裝置則讀不到之後的版本）。
              </span>
              <button data-testid="rotate" :disabled="busy" @click="rotate(row, false)">重新加密</button>
            </div>
            <div v-if="row.confirmDirty !== null" class="confirm" data-testid="confirm-dirty">
              <span>
                工作區有未提交的變更。{{ row.confirmDirty === "rotate" ? "重新加密" : "Push" }}只會同步<strong>已提交</strong>的內容，未提交的部分不會上傳。
              </span>
              <button class="primary" data-testid="confirm-dirty-yes" :disabled="busy" @click="confirmDirty(row)">
                只同步已提交的內容
              </button>
              <button data-testid="confirm-dirty-no" :disabled="busy" @click="row.confirmDirty = null">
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
      <span v-if="version" data-testid="version">
        版本 {{ version }}
        <button
          class="linklike"
          data-testid="update-check"
          :disabled="updater?.state.kind === 'checking' || updater?.state.kind === 'installing'"
          @click="updater?.check(false)"
        >
          檢查更新
        </button>
      </span>
    </footer>
  </div>
</template>
