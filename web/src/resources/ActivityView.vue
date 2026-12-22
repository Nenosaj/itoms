<script setup lang="ts">
import { nextTick, reactive, ref, watch } from "vue";
import {
  caption,
  manila,
  message,
  request,
  sourceHref,
  type Page,
} from "./api";
import PageControls from "./PageControls.vue";

const props = defineProps<{ route: string; admin: boolean }>();
type Row = {
  id: number;
  occurred_at: string;
  actor: string | null;
  subject: string | null;
  action: string;
  module: string;
  outcome: string;
  reason: string | null;
  reference: string | null;
  record_kind: string | null;
  record_id: number | null;
  project_id: number | null;
  details: Record<string, number | boolean | string> | null;
};
const modules = {
  tickets: "Tickets",
  tasks: "Tasks",
  projects: "Projects",
  problems: "Problems",
  changes: "Changes",
  findings: "Findings",
  risks: "Risks",
  maintenance: "Maintenance",
  knowledge: "Knowledge Base",
  applications: "Application Hub",
  settings: "Settings",
  security: "Security",
};
const filters = reactive({
  q: "",
  actor: "",
  module: "",
  action: "",
  from: "",
  to: "",
});
const list = ref<Page<Row>>();
const detail = ref<Row>();
const page = ref(1);
const applied = ref("");
const error = ref("");
const loading = ref(false);
const heading = ref<HTMLElement>();
const alert = ref<HTMLElement>();
let generation = 0;

async function load() {
  const token = ++generation;
  loading.value = true;
  error.value = "";
  try {
    if (props.route) {
      if (!/^\d+$/.test(props.route))
        throw new Error("Activity record not found.");
      const row = await request<Row>(`activity/${props.route}`);
      if (token === generation) detail.value = row;
    } else {
      const result = await request<Page<Row>>(
        `activity?page=${page.value}&${applied.value}`,
      );
      if (token === generation) list.value = result;
    }
  } catch (cause) {
    if (token === generation) {
      error.value = message(cause);
      void nextTick(() => alert.value?.focus());
    }
  } finally {
    if (token === generation) loading.value = false;
  }
}
watch(
  () => props.route,
  async () => {
    detail.value = undefined;
    void load();
    await nextTick();
    heading.value?.focus();
  },
  { immediate: true },
);
function apply() {
  applied.value = new URLSearchParams(
    Object.entries(filters)
      .map(([key, value]) => [key, value.trim()])
      .filter(([, value]) => value),
  ).toString();
  page.value = 1;
  void load();
}
const moduleName = (key: string) =>
  modules[key as keyof typeof modules] ?? caption(key);
const display = (value: string | number | boolean) =>
  typeof value === "boolean" ? (value ? "Yes" : "No") : value;
</script>

<template>
  <section class="tasks mx-auto max-w-6xl space-y-5">
    <header>
      <a v-if="route" href="#activity" class="task-link text-sm"
        >Back to Activity Logs</a
      >
      <h1 ref="heading" tabindex="-1" class="text-3xl font-bold">
        {{ route ? "Activity details" : "Activity Logs" }}
      </h1>
      <p v-if="!route" class="text-muted mt-1 text-sm">
        Asia/Manila · Most recent 30 days by default
      </p>
    </header>
    <p v-if="error" ref="alert" role="alert" tabindex="-1" class="task-panel">
      {{ error }} <button class="task-link" @click="load">Retry</button>
    </p>
    <p v-if="loading" role="status">Loading activity…</p>
    <template v-if="!route">
      <form
        class="context-toolbar grid items-end gap-3 sm:grid-cols-2 xl:grid-cols-3"
        @submit.prevent="apply"
      >
        <label
          >Search <input v-model="filters.q" type="search" maxlength="160"
        /></label>
        <label
          >Actor username <input v-model="filters.actor" maxlength="64"
        /></label>
        <label
          >Module
          <select v-model="filters.module">
            <option value="">All visible modules</option>
            <template v-for="(label, key) in modules" :key="key"
              ><option
                v-if="admin || (key !== 'security' && key !== 'settings')"
                :value="key"
              >
                {{ label }}
              </option></template
            >
          </select></label
        >
        <label
          >Action code
          <input
            v-model="filters.action"
            maxlength="80"
            placeholder="e.g. ticket_created"
        /></label>
        <label>From <input v-model="filters.from" type="date" /></label>
        <label>Through <input v-model="filters.to" type="date" /></label>
        <button class="task-secondary justify-self-start">Apply filters</button>
      </form>
      <p v-if="!loading && list && !list.items.length" class="task-panel">
        No matching activity.
      </p>
      <ul
        v-if="!loading && list?.items.length"
        class="workspace-section activity-timeline"
      >
        <li
          v-for="row in list.items"
          :key="row.id"
          class="grid gap-1 py-3 first:pt-0 last:pb-0 sm:grid-cols-[minmax(0,1fr)_auto]"
        >
          <div class="min-w-0">
            <a
              class="task-link wrap-anywhere font-medium"
              :href="`#activity/${row.id}`"
              >{{ caption(row.action) }}</a
            >
            <p class="text-muted wrap-anywhere text-sm">
              {{ moduleName(row.module) }} ·
              {{ row.actor ?? "System or unauthenticated" }}
              <span v-if="row.reference">· {{ row.reference }}</span> ·
              {{ caption(row.outcome) }}
            </p>
          </div>
          <time class="text-muted text-sm" :datetime="row.occurred_at">{{
            manila.format(new Date(row.occurred_at))
          }}</time>
        </li>
      </ul>
      <PageControls
        v-if="list"
        :page="page"
        :more="list.more"
        @change="
          (value) => {
            page = value;
            load();
          }
        "
      />
    </template>
    <article v-else-if="detail" class="workspace-section space-y-4">
      <h2 class="wrap-anywhere text-xl font-semibold">
        {{ caption(detail.action) }}
      </h2>
      <dl class="grid gap-3 sm:grid-cols-2">
        <div>
          <dt class="font-semibold">Timestamp (Asia/Manila)</dt>
          <dd>{{ manila.format(new Date(detail.occurred_at)) }}</dd>
        </div>
        <div>
          <dt class="font-semibold">Module</dt>
          <dd>{{ moduleName(detail.module) }}</dd>
        </div>
        <div>
          <dt class="font-semibold">Actor</dt>
          <dd>{{ detail.actor ?? "System or unauthenticated" }}</dd>
        </div>
        <div>
          <dt class="font-semibold">Outcome</dt>
          <dd>{{ caption(detail.outcome) }}</dd>
        </div>
        <div v-if="detail.reason">
          <dt class="font-semibold">Reason</dt>
          <dd>{{ detail.reason }}</dd>
        </div>
        <div>
          <dt class="font-semibold">Action code</dt>
          <dd class="wrap-anywhere font-mono text-sm">{{ detail.action }}</dd>
        </div>
        <div v-if="detail.subject">
          <dt class="font-semibold">Affected account</dt>
          <dd>{{ detail.subject }}</dd>
        </div>
        <div v-if="detail.reference">
          <dt class="font-semibold">Record</dt>
          <dd>
            <a
              v-if="
                sourceHref(
                  detail.record_kind,
                  detail.record_id,
                  detail.project_id,
                )
              "
              class="task-link"
              :href="
                sourceHref(
                  detail.record_kind,
                  detail.record_id,
                  detail.project_id,
                )
              "
              >{{ detail.reference }}</a
            ><span v-else>{{ detail.reference }}</span>
          </dd>
        </div>
      </dl>
      <div v-if="detail.details && Object.keys(detail.details).length">
        <h3 class="mb-2 font-semibold">Recorded changes</h3>
        <dl class="grid gap-2 sm:grid-cols-2">
          <div v-for="(value, key) in detail.details" :key="key">
            <dt class="text-muted text-sm">{{ caption(key) }}</dt>
            <dd>{{ display(value) }}</dd>
          </div>
        </dl>
      </div>
    </article>
  </section>
</template>
