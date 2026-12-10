<script setup lang="ts">
// 第一次設定：以邀請碼加入已在使用的電腦，或把這台設定為第一台。
import { ref } from "vue";
import { api, toCmdError, type AppInfo } from "./api.ts";
import { errorMessage, initMessage, joinedMessage, type Message } from "./text.ts";

const props = defineProps<{
  info: AppInfo;
  busy: boolean;
  /** 與主畫面共用的互斥：同一時間只執行一個操作 */
  exclusive: (work: () => Promise<void>) => Promise<void>;
  /** 完成後重新載入主畫面（須在同一個互斥區段內呼叫） */
  reload: () => Promise<void>;
}>();
const emit = defineEmits<{ done: [message: Message] }>();

const mode = ref<"join" | "first">("join");
const url = ref("");
const code = ref("");
const error = ref<Message | null>(null);

function join(): Promise<void> {
  return props.exclusive(async () => {
    error.value = null;
    try {
      const joined = await api.join(url.value, code.value);
      // 邀請碼用完即失效，不留在畫面上
      code.value = "";
      emit("done", joinedMessage(joined));
      await props.reload();
    } catch (e) {
      error.value = errorMessage(toCmdError(e));
    }
  });
}

function init(): Promise<void> {
  return props.exclusive(async () => {
    error.value = null;
    try {
      emit("done", initMessage(await api.init()));
      await props.reload();
    } catch (e) {
      error.value = errorMessage(toCmdError(e));
    }
  });
}
</script>

<template>
  <section class="setup" data-testid="not-initialized">
    <h2>設定這台電腦</h2>
    <p class="dim">資料目錄：{{ info.data_dir }}</p>
    <div class="choice">
      <button
        :class="{ primary: mode === 'join' }"
        data-testid="setup-join-tab"
        :disabled="busy"
        @click="mode = 'join'"
      >
        我有邀請碼
      </button>
      <button
        :class="{ primary: mode === 'first' }"
        data-testid="setup-first-tab"
        :disabled="busy"
        @click="mode = 'first'"
      >
        這是第一台電腦
      </button>
    </div>

    <form v-if="mode === 'join'" class="panel form" data-testid="join-form" @submit.prevent="join">
      <p>
        在已經使用 Amagi Sync 的電腦上按「邀請新電腦」，把畫面顯示的兩項資訊填到這裡。只需要做這一次。若顯示「尚未完成加入」（例如暫時連不上保管庫），排除原因後以同一組邀請碼再按一次「加入」即可接續。
      </p>
      <label>
        保管庫位址
        <input
          v-model="url"
          data-testid="join-url"
          placeholder="https://github.com/帳號/保管庫.git"
          spellcheck="false"
        />
      </label>
      <label>
        邀請碼
        <input
          v-model="code"
          data-testid="join-code"
          placeholder="XXXXX-XXXXX-XXXXX-XXXXX-XXXXX"
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <div class="actions">
        <button type="submit" class="primary" data-testid="join-submit" :disabled="busy">加入</button>
      </div>
    </form>

    <div v-else class="panel form" data-testid="first-form">
      <p>會在這台電腦產生一把裝置金鑰（存放在上方的資料目錄，受 Windows 帳號保護）。完成後再設定保管庫位址。</p>
      <p class="dim">之後要加入其他電腦時，在這台按「邀請新電腦」即可，不必在每台電腦重做這一步。</p>
      <div class="actions">
        <button class="primary" data-testid="init-submit" :disabled="busy" @click="init">開始設定</button>
      </div>
    </div>

    <p v-if="error" class="msg" :class="error.tone" data-testid="setup-error">{{ error.text }}</p>
  </section>
</template>
