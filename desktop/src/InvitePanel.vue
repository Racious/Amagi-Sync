<script setup lang="ts">
// 邀請新電腦：產生邀請碼（只顯示這一次）、列出與取消尚未使用的邀請。
import { onMounted, ref } from "vue";
import { api, toCmdError, type InviteCreated, type InviteInfo } from "./api.ts";
import {
  cancelledMessage,
  errorMessage,
  formatTime,
  inviteRotationLines,
  shortId,
  type Message,
} from "./text.ts";

const props = defineProps<{
  busy: boolean;
  exclusive: (work: () => Promise<void>) => Promise<void>;
  reload: () => Promise<void>;
}>();
const emit = defineEmits<{ close: [] }>();

/** 剛建立的邀請；只存在於這個元件的記憶體，按「完成」即清除 */
const created = ref<InviteCreated | null>(null);
const list = ref<InviteInfo[]>([]);
const message = ref<Message | null>(null);
const copied = ref<"url" | "code" | null>(null);

async function loadList(): Promise<void> {
  try {
    list.value = await api.invites();
  } catch (e) {
    message.value = errorMessage(toCmdError(e));
  }
}

function create(): Promise<void> {
  return props.exclusive(async () => {
    message.value = null;
    try {
      // 畫面已說明「有未提交變更的專案只同步已提交內容」，按下按鈕即為確認
      created.value = await api.inviteCreate(true);
    } catch (e) {
      message.value = errorMessage(toCmdError(e));
    }
    await loadList();
    // 專案已重新加密，各列狀態需要更新
    await props.reload();
  });
}

function cancel(invite: InviteInfo): Promise<void> {
  return props.exclusive(async () => {
    message.value = null;
    try {
      message.value = cancelledMessage(await api.inviteCancel(invite.invite_id));
    } catch (e) {
      message.value = errorMessage(toCmdError(e));
    }
    await loadList();
    await props.reload();
  });
}

async function copy(text: string, which: "url" | "code"): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    copied.value = which;
  } catch {
    copied.value = null;
    message.value = { tone: "refused", text: "無法複製到剪貼簿，請手動選取文字", details: [] };
  }
}

function finish(): void {
  created.value = null;
  copied.value = null;
  emit("close");
}

onMounted(loadList);
</script>

<template>
  <section class="panel" data-testid="invite-panel">
    <div class="panel-head">
      <h3>邀請新電腦</h3>
      <span class="spacer" />
      <button v-if="!created" data-testid="invite-close" :disabled="busy" @click="emit('close')">
        關閉
      </button>
    </div>

    <template v-if="created">
      <p>在新電腦開啟 Amagi Sync，選「我有邀請碼」，輸入下面兩項：</p>
      <dl class="pairs">
        <dt>保管庫位址</dt>
        <dd>
          <span class="mono" data-testid="invite-url">{{ created.storage_url }}</span>
          <button @click="copy(created.storage_url, 'url')">
            {{ copied === "url" ? "已複製" : "複製" }}
          </button>
        </dd>
        <dt>邀請碼</dt>
        <dd>
          <span class="mono code" data-testid="invite-code">{{ created.code }}</span>
          <button @click="copy(created.code, 'code')">
            {{ copied === "code" ? "已複製" : "複製" }}
          </button>
        </dd>
      </dl>
      <p class="dim">
        有效至 {{ formatTime(created.expires_at) }}，只能使用一次。邀請碼只顯示這一次，按「完成」後無法再查看；它等同新電腦的金鑰，請勿交給他人，也不要存進保管庫；即使用過或過期也請勿外流，若已外流請撤銷該裝置。
      </p>
      <ul v-if="created.rotation.items.length > 0" class="notes" data-testid="invite-rotation">
        <li
          v-for="line in inviteRotationLines(created.rotation)"
          :key="line.text"
          :class="{ warn: !line.ok }"
        >
          {{ line.text }}
        </li>
      </ul>
      <p v-else class="dim">這台電腦還沒有加入任何專案；之後發布的專案會自動包含新電腦。</p>
      <p v-if="!created.rotation.all_ok" class="msg refused" data-testid="invite-rotation-warn">
        有專案尚未重新加密，新電腦暫時無法取回這些專案；排除原因後按該專案的「重新加密」即可。
      </p>
      <div class="actions">
        <button class="primary" data-testid="invite-done" @click="finish">完成（我已記下邀請碼）</button>
      </div>
    </template>

    <template v-else>
      <p>
        會替新電腦產生一把金鑰，並把這台電腦上的所有專案重新加密一次，讓新電腦讀得到；完成後顯示一組邀請碼。
      </p>
      <p class="dim">
        重新加密會<strong>立即發布</strong>各專案在這台電腦上已提交、尚未 Push 的版本；有未提交變更的專案只會同步<strong>已提交</strong>的內容。新電腦只需要輸入保管庫位址與邀請碼，之後不必再回到這台電腦操作。
      </p>
      <div class="actions">
        <button class="primary" data-testid="invite-create" :disabled="busy" @click="create">
          產生邀請碼
        </button>
      </div>
      <template v-if="list.length > 0">
        <h4>尚未使用的邀請</h4>
        <ul class="invites" data-testid="invite-list">
          <li v-for="i in list" :key="i.invite_id">
            <span>
              裝置 <span class="mono">{{ shortId(i.device_id) }}</span
              >，有效至 {{ formatTime(i.expires_at) }}
              <template v-if="i.cancel_requested === true">
                <span data-testid="invite-cancelling"
                  >（取消中：連上保管庫後自動完成；完成前邀請碼仍可能被使用）</span
                >
              </template>
              <template v-else-if="!i.published">（上次未完成；再按一次「產生邀請碼」會接續）</template>
            </span>
            <button data-testid="invite-cancel" :disabled="busy" @click="cancel(i)">
              {{ i.cancel_requested === true ? "再試一次取消" : "取消邀請" }}
            </button>
          </li>
        </ul>
      </template>
    </template>

    <p v-if="message" class="msg" :class="message.tone" data-testid="invite-message">
      {{ message.text }}
    </p>
  </section>
</template>
