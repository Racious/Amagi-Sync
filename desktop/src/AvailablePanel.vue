<script setup lang="ts">
// 保管庫裡可取回的專案：新加入的電腦不必知道專案 ID。
// 這台還沒有該專案 → 選位置後按「取回」；已經 clone 過 → 填既有資料夾後按「接上既有資料夾」。
import { computed, reactive, watch } from "vue";
import { api, toCmdError, type AvailableProject, type AvailableProjects, type Project } from "./api.ts";
import {
  attachMessage,
  availableLabel,
  availableNotes,
  defaultBranch,
  errorMessage,
  restoreMessage,
  suggestDest,
  type Message,
} from "./text.ts";

const props = defineProps<{
  available: AvailableProjects | null;
  /** 取得清單失敗的原因 */
  error: Message | null;
  busy: boolean;
  exclusive: (work: () => Promise<void>) => Promise<void>;
  /** 建議位置的上層資料夾（本機既有專案所在處）；沒有時為 null */
  baseDir: string | null;
  /** 取回後由主畫面加入清單並更新狀態（在同一個互斥區段內完成） */
  restored: (project: Project, message: Message) => Promise<void>;
}>();

interface Form {
  dest: string;
  branch: string;
  error: Message | null;
}

const forms = reactive<Record<string, Form>>({});

/** 尚未登記在本機的專案 */
const pending = computed(() =>
  (props.available?.projects ?? []).filter((p) => p.registered_at === null),
);
const notes = computed(() => (props.available ? availableNotes(props.available) : []));

watch(
  [pending, () => props.baseDir],
  () => {
    for (const p of pending.value) {
      const f = forms[p.project_id];
      if (f === undefined) {
        forms[p.project_id] = {
          dest: suggestDest(props.baseDir, p),
          branch: defaultBranch(p),
          error: null,
        };
      } else if (f.dest === "") {
        // 使用者還沒填：有了依據就帶入建議位置
        f.dest = suggestDest(props.baseDir, p);
      }
    }
  },
  { immediate: true },
);

const items = computed(() =>
  pending.value
    .map((p) => ({ p, f: forms[p.project_id] }))
    .filter((x): x is { p: AvailableProject; f: Form } => x.f !== undefined),
);

function restore(p: AvailableProject, f: Form): Promise<void> {
  return props.exclusive(async () => {
    f.error = null;
    try {
      const done = await api.restore(p.project_id, f.dest, f.branch);
      await props.restored(done.project, restoreMessage(f.branch, done.project.repo, done.result));
    } catch (e) {
      f.error = errorMessage(toCmdError(e));
    }
  });
}

/** 這台已經有同一專案的 clone：登記到同一個專案 ID，不動工作區。 */
function attach(p: AvailableProject, f: Form): Promise<void> {
  return props.exclusive(async () => {
    f.error = null;
    try {
      const done = await api.attach(p.project_id, f.dest, f.branch);
      await props.restored(done.project, attachMessage(done.project.repo, done.status_note));
    } catch (e) {
      f.error = errorMessage(toCmdError(e));
    }
  });
}
</script>

<template>
  <section
    v-if="items.length > 0 || notes.length > 0 || error"
    class="panel"
    data-testid="available"
  >
    <div class="panel-head">
      <h3>保管庫裡可取回的專案</h3>
    </div>
    <p v-if="error" class="msg" :class="error.tone" data-testid="available-error">
      無法取得保管庫裡的專案清單：{{ error.text }}
    </p>
    <ul class="avail">
      <li v-for="{ p, f } in items" :key="p.project_id" :data-testid="`avail-${availableLabel(p)}`">
        <div class="title">
          <strong>{{ availableLabel(p) }}</strong>
          <span class="mono dim">{{ p.branches.join("、") }}</span>
          <span class="dim">第 {{ p.generation }} 代</span>
        </div>
        <form class="add" @submit.prevent="restore(p, f)">
          <label>
            資料夾（絕對路徑）。取回：填不存在或空的資料夾；這台已經 clone 過：填那個既有資料夾
            <input
              v-model="f.dest"
              data-testid="avail-dest"
              placeholder="D:\projects\my-project"
              spellcheck="false"
            />
          </label>
          <label v-if="p.branches.length > 1" class="narrow">
            分支
            <select v-model="f.branch" data-testid="avail-branch">
              <option v-for="b in p.branches" :key="b" :value="b">{{ b }}</option>
            </select>
          </label>
          <button type="submit" class="primary" data-testid="avail-restore" :disabled="busy">
            取回
          </button>
          <button type="button" data-testid="avail-attach" :disabled="busy" @click="attach(p, f)">
            接上既有資料夾
          </button>
        </form>
        <p v-if="f.error" class="msg" :class="f.error.tone" data-testid="avail-error">
          {{ f.error.text }}
        </p>
      </li>
    </ul>
    <ul v-if="notes.length > 0" class="notes" data-testid="available-notes">
      <li v-for="note in notes" :key="note">{{ note }}</li>
    </ul>
  </section>
</template>
