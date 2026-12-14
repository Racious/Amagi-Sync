<script setup lang="ts">
// 自動更新（D22）：啟動時在背景檢查一次；有新版才顯示。安裝與其他操作互斥。
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { onBeforeUnmount, onMounted, ref } from "vue";
import { api, toCmdError, UPDATE_PROGRESS_EVENT, type UpdateProgress } from "./api.ts";
import {
  afterUpdateCheck,
  afterUpdateCheckError,
  afterUpdateInstallError,
  afterUpdateInstallReturned,
  UPDATE_CHANGED_NOTE,
  updateNoteLines,
  updateProgressText,
  updateTitle,
  type UpdateState,
} from "./text.ts";

const props = defineProps<{
  busy: boolean;
  /** 與其他操作共用的互斥區段：同步進行中不安裝，安裝中也不開始同步 */
  exclusive: (work: () => Promise<void>) => Promise<void>;
}>();

const state = ref<UpdateState>({ kind: "idle" });
let unlisten: UnlistenFn | null = null;

/** 檢查更新不動本機資料、不取同步鎖，不需要與其他操作互斥。 */
async function check(silent: boolean): Promise<void> {
  if (state.value.kind === "checking" || state.value.kind === "installing") return;
  state.value = { kind: "checking" };
  try {
    state.value = afterUpdateCheck(await api.updateCheck(), silent);
  } catch (e) {
    state.value = afterUpdateCheckError(toCmdError(e), silent);
  }
}

function install(): Promise<void> {
  return props.exclusive(async () => {
    const current = state.value;
    const info = current.kind === "available" || current.kind === "error" ? current.info : null;
    if (info === null) return;
    state.value = { kind: "installing", info, progress: null };
    try {
      // 成功時程式會被安裝程式結束，等不到回傳；有回傳代表沒有安裝（版本已變或已無新版）
      state.value = afterUpdateInstallReturned(await api.updateInstall());
    } catch (e) {
      state.value = afterUpdateInstallError(toCmdError(e), info);
    }
  });
}

onMounted(async () => {
  unlisten = await listen<UpdateProgress>(UPDATE_PROGRESS_EVENT, (event) => {
    if (state.value.kind === "installing") {
      state.value = { ...state.value, progress: event.payload };
    }
  });
  await check(true);
});

onBeforeUnmount(() => unlisten?.());

defineExpose({ check, state });
</script>

<template>
  <section
    v-if="state.kind === 'available' || state.kind === 'installing'"
    class="panel update"
    data-testid="update"
  >
    <div class="panel-head">
      <h3>{{ updateTitle(state.info) }}</h3>
      <span class="spacer" />
      <template v-if="state.kind === 'available'">
        <button class="primary" data-testid="update-install" :disabled="busy" @click="install">
          下載並安裝
        </button>
        <button data-testid="update-later" @click="state = { kind: 'idle' }">稍後</button>
      </template>
      <span v-else data-testid="update-progress">{{ updateProgressText(state.progress) }}</span>
    </div>
    <p v-if="state.kind === 'installing'" class="dim">
      下載完成並驗證簽章後會自動安裝，程式將關閉並重新開啟；期間請勿關閉視窗。
    </p>
    <template v-else>
      <p v-if="state.changed" class="dim" data-testid="update-changed">{{ UPDATE_CHANGED_NOTE }}</p>
      <ul v-if="updateNoteLines(state.info.notes).length > 0" class="notes">
        <li v-for="line in updateNoteLines(state.info.notes)" :key="line">{{ line }}</li>
      </ul>
    </template>
  </section>
  <section v-else-if="state.kind === 'error'" class="panel update fail" data-testid="update-error">
    <div class="panel-head">
      <h3>{{ state.info ? "更新未完成" : "無法檢查更新" }}</h3>
      <span class="spacer" />
      <button v-if="state.info" data-testid="update-retry" :disabled="busy" @click="install">再試一次</button>
      <button data-testid="update-dismiss" @click="state = { kind: 'idle' }">關閉</button>
    </div>
    <p>{{ state.message }}</p>
  </section>
  <p v-else-if="state.kind === 'up_to_date'" class="msg ok" data-testid="update-none">
    目前已是最新版本
  </p>
</template>
