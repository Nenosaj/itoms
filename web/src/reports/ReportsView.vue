<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, ref } from "vue";
import { todayInManila } from "../calendar/dates";
import { caption, message, request, sourceHref } from "../resources/api";

const categories = {
  department: "Department Summary",
  individual: "Individual Accomplishments",
  service: "Service Management",
  work: "Work Management",
  governance: "Infrastructure Governance",
  maintenance: "Preventive Maintenance",
  workload: "Workload",
  trends: "Operational Trends",
};
const periods = ["daily", "weekly", "monthly", "quarterly", "annual", "custom"];
const modules = {
  tickets: "Tickets",
  problems: "Problems",
  changes: "Changes",
  tasks: "Tasks and subtasks",
  projects: "Projects and milestones",
  findings: "Findings",
  risks: "Risks",
  knowledge: "Knowledge Base",
  maintenance: "Preventive Maintenance",
};
const statuses =
  "assessed archived cancelled closed completed done draft failed identified in_progress investigating known_error monitoring on_hold open pending pending_review planned published reopened resolved rolled_back skipped treatment_in_progress".split(
    " ",
  );
type Person = { id: number; username: string };
type Metric = { group: string; label: string; value: string };
type Distribution = { kind: string; value: string; total: number };
type Row = {
  kind: string;
  id: number;
  reference: string;
  title: string;
  source: string;
  status: string;
  priority?: string;
  category?: string;
  deadline?: string;
  review_day?: string;
  project_id?: number;
  parent_id?: number;
  schedule_id?: number;
  scheduled_day?: string;
  blocked: boolean;
  overdue: boolean;
  at_manila?: string;
  action?: string;
  actor?: string;
  links: { kind: string; id: number }[];
};
type Report = {
  title: string;
  from: string;
  to: string;
  generated_manila: string;
  person: string | null;
  grain: string;
  total: number;
  more: boolean;
  page: number;
  items: Row[];
  metrics: Metric[];
  definitions: string[];
  metadata: [string, string][];
  trend: { date: string; outcomes: number; events: number }[];
  status_distribution: Distribution[];
  priority_distribution: Distribution[];
};
const today = todayInManila();
const filters = reactive({
  report: "department",
  period: "monthly",
  anchor: today,
  from: today,
  to: today,
  person: "",
  module: "",
  status: "",
  priority: "",
  category: "",
  assignment: "all",
  assignee: "",
  detail: "history",
});
const staff = ref<Person[]>([]);
const staffError = ref("");
const report = ref<Report>();
const error = ref("");
const exportError = ref("");
const alert = ref<HTMLElement>();
const exportAlert = ref<HTMLElement>();
const tableHeading = ref<HTMLElement>();
const heading = ref<HTMLElement>();
const loading = ref(false);
const downloading = ref("");
const applied = ref("");
const formats = ["pdf", "docx", "xlsx", "csv"] as const;
const metrics = computed(() => {
  const groups = new Map<string, Metric[]>();
  for (const metric of report.value?.metrics ?? []) {
    if (!groups.has(metric.group)) groups.set(metric.group, []);
    groups.get(metric.group)?.push(metric);
  }
  return [...groups];
});
const peak = computed(() =>
  Math.max(
    1,
    ...(report.value?.trend ?? []).map((point) =>
      Math.max(point.outcomes, point.events),
    ),
  ),
);
let pending = 0;
async function loadStaff() {
  staffError.value = "";
  try {
    staff.value = await request<Person[]>("reports/staff");
  } catch (cause) {
    staffError.value = message(cause);
  }
}
async function run(query: string, page = 1) {
  const ticket = ++pending;
  loading.value = true;
  error.value = "";
  exportError.value = "";
  try {
    const response = await request<Report>(`reports?${query}&page=${page}`);
    if (ticket !== pending) return;
    report.value = response;
    applied.value = query;
    window.history.replaceState(
      { ...window.history.state, itomsReport: { query, page } },
      "",
    );
  } catch (cause) {
    if (ticket === pending) {
      error.value = message(cause);
      await nextTick();
      alert.value?.focus();
    }
  } finally {
    if (ticket === pending) loading.value = false;
  }
}
function apply() {
  const fields = { ...filters, category: filters.category.trim() };
  const query = new URLSearchParams(
    Object.entries(fields).filter(
      ([key, value]) =>
        Boolean(value) &&
        (fields.period === "custom"
          ? key !== "anchor"
          : key !== "from" && key !== "to"),
    ),
  );
  void run(query.toString());
}
function categoryChanged() {
  filters.detail = ["workload", "maintenance"].includes(filters.report)
    ? "current"
    : "history";
}
async function page(number: number) {
  await run(applied.value, number);
  if (!error.value) tableHeading.value?.focus();
}
async function download(format: (typeof formats)[number]) {
  if (!report.value || downloading.value || loading.value) return;
  downloading.value = format;
  exportError.value = "";
  const current = report.value;
  try {
    const response = await fetch(
      `/api/reports/export/${format}?${applied.value}`,
      { method: "POST", cache: "no-store", redirect: "error" },
    );
    if (!response.ok) {
      const error = await response.json().catch(() => null);
      throw new Error(error?.error ?? "Export failed. Try again.");
    }
    const object = URL.createObjectURL(await response.blob());
    const link = document.createElement("a");
    link.href = object;
    link.download =
      response.headers
        .get("Content-Disposition")
        ?.match(/filename="([a-z0-9.-]+)"/)?.[1] ??
      `itoms-report-${current.from}-${current.to}.${format}`;
    link.click();
    window.setTimeout(() => URL.revokeObjectURL(object), 1000);
  } catch (cause) {
    exportError.value = message(cause);
    await nextTick();
    exportAlert.value?.focus();
  } finally {
    downloading.value = "";
  }
}
function recordHref(row: Row) {
  if (row.kind === "maintenance_schedule")
    return sourceHref(row.kind, row.schedule_id ?? row.id);
  return sourceHref(
    ["subtask", "maintenance"].includes(row.kind) ? "task" : row.kind,
    row.id,
    row.project_id,
  );
}
function actionName(value: string) {
  return (
    (
      {
        knowledge_revision: "Published article contribution",
        work_update: "Recorded work update",
        reassessed: "Risk review or reassessment",
        treatment_in_progress: "Risk treatment started",
      } as Record<string, string>
    )[value] ?? caption(value)
  );
}
onMounted(() => {
  heading.value?.focus();
  void loadStaff();
  const saved: unknown = window.history.state?.itomsReport;
  if (
    saved &&
    typeof saved === "object" &&
    "query" in saved &&
    typeof saved.query === "string" &&
    "page" in saved &&
    typeof saved.page === "number"
  ) {
    const query = new URLSearchParams(saved.query);
    for (const key of Object.keys(filters) as (keyof typeof filters)[]) {
      const value = query.get(key);
      if (value !== null) filters[key] = value;
    }
    void run(saved.query, saved.page);
  } else {
    apply();
  }
});
</script>

<template>
  <section class="tasks mx-auto max-w-6xl space-y-5">
    <header>
      <h1 ref="heading" tabindex="-1" class="text-3xl font-bold">
        Reports &amp; Analytics
      </h1>
      <p class="text-muted mt-1 text-sm">
        Reporting dates and timestamps use Asia/Manila.
      </p>
    </header>
    <form
      class="task-panel grid items-end gap-3 sm:grid-cols-2 lg:grid-cols-3"
      @submit.prevent="apply"
    >
      <label
        >Report category
        <select v-model="filters.report" @change="categoryChanged">
          <option v-for="(name, key) in categories" :key="key" :value="key">
            {{ name }}
          </option>
        </select>
      </label>
      <label
        >Period
        <select v-model="filters.period">
          <option v-for="period in periods" :key="period" :value="period">
            {{ caption(period) }}
          </option>
        </select></label
      >
      <template v-if="filters.period === 'custom'">
        <label
          >From <input v-model="filters.from" type="date" required
        /></label>
        <label
          >Through
          <input v-model="filters.to" type="date" :min="filters.from" required
        /></label>
      </template>
      <label v-else
        >Anchor date <input v-model="filters.anchor" type="date" required
      /></label>
      <label
        >Reporting scope
        <select
          v-model="filters.person"
          :required="filters.report === 'individual'"
        >
          <option value="" :disabled="filters.report === 'individual'">
            {{
              filters.report === "individual" ? "Select staff" : "Department"
            }}
          </option>
          <option
            v-for="member in staff"
            :key="member.id"
            :value="String(member.id)"
          >
            {{ member.username }}
          </option>
        </select>
      </label>
      <label
        >Module
        <select v-model="filters.module">
          <option value="">All applicable modules</option>
          <option v-for="(name, key) in modules" :key="key" :value="key">
            {{ name }}
          </option>
        </select></label
      >
      <label
        >Detail dataset
        <select v-model="filters.detail">
          <option value="history">Recorded events in period</option>
          <option value="current">Current records</option>
        </select></label
      >
      <details class="sm:col-span-2 lg:col-span-3">
        <summary class="w-fit cursor-pointer text-sm font-medium">
          Current record filters
        </summary>
        <p class="text-muted mt-2 text-sm">
          These filters use current record fields. Historical staff credit uses
          the recorded actor.
        </p>
        <div class="mt-3 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
          <label
            >Status
            <select v-model="filters.status">
              <option value="">All</option>
              <option v-for="status in statuses" :key="status" :value="status">
                {{ caption(status) }}
              </option>
            </select></label
          >
          <label
            >Priority, severity or risk
            <select v-model="filters.priority">
              <option value="">All</option>
              <option
                v-for="priority in [
                  'p1',
                  'p2',
                  'p3',
                  'p4',
                  'low',
                  'medium',
                  'high',
                  'urgent',
                  'critical',
                ]"
                :key="priority"
                :value="priority"
              >
                {{ caption(priority) }}
              </option>
            </select>
          </label>
          <label
            >Category, type or strategy
            <input
              v-model="filters.category"
              maxlength="80"
              placeholder="Exact match"
          /></label>
          <label
            >Assignment
            <select
              v-model="filters.assignment"
              @change="
                filters.assignment === 'unassigned' && (filters.assignee = '')
              "
            >
              <option value="all">All</option>
              <option value="assigned">Assigned</option>
              <option value="joint">Jointly assigned</option>
              <option value="unassigned">Unassigned</option>
            </select>
          </label>
          <label
            >Assigned staff
            <select
              v-model="filters.assignee"
              :disabled="filters.assignment === 'unassigned'"
            >
              <option value="">All</option>
              <option
                v-for="member in staff"
                :key="member.id"
                :value="String(member.id)"
              >
                {{ member.username }}
              </option>
            </select>
          </label>
        </div>
      </details>
      <p v-if="staffError" role="alert" class="sm:col-span-2">
        {{ staffError }}
        <button type="button" class="task-link" @click="loadStaff">
          Retry staff list
        </button>
      </p>
      <button class="task-primary justify-self-start" :disabled="loading">
        {{ loading ? "Running report…" : "Run report" }}
      </button>
    </form>

    <p v-if="error" ref="alert" role="alert" tabindex="-1" class="task-panel">
      {{ error }}
    </p>
    <p v-if="loading" role="status">Loading report…</p>
    <template v-if="report">
      <header
        class="task-panel flex flex-wrap items-start justify-between gap-4"
        :aria-busy="loading"
      >
        <div>
          <h2 class="text-xl font-semibold">{{ report.title }}</h2>
          <p>
            {{ report.person ?? "Department" }} · {{ report.from }} through
            {{ report.to }}
          </p>
          <p class="text-muted text-sm">
            Generated {{ report.generated_manila }} Asia/Manila
          </p>
        </div>
        <div aria-label="Export applied report" class="space-y-2">
          <div class="flex flex-wrap gap-2">
            <button
              v-for="format in formats"
              :key="format"
              type="button"
              class="task-secondary"
              :disabled="loading || !!downloading"
              :aria-label="`Export ${format.toUpperCase()}`"
              @click="download(format)"
            >
              {{ format.toUpperCase() }}
            </button>
          </div>
          <p class="text-muted text-xs">
            Exports include up to 500 detail rows.
          </p>
          <p v-if="downloading" role="status">
            Preparing {{ downloading.toUpperCase() }}…
          </p>
          <p v-if="exportError" ref="exportAlert" role="alert" tabindex="-1">
            {{ exportError }}
          </p>
        </div>
        <details class="w-full text-sm">
          <summary class="cursor-pointer font-medium">Applied filters</summary>
          <dl class="mt-2 grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
            <div v-for="[name, value] in report.metadata.slice(3)" :key="name">
              <dt class="text-muted">{{ name }}</dt>
              <dd class="wrap-anywhere">{{ value }}</dd>
            </div>
          </dl>
        </details>
      </header>
      <section
        v-for="[group, entries] in metrics"
        :key="group"
        class="task-panel space-y-3"
      >
        <h2 class="text-lg font-semibold">{{ group }}</h2>
        <dl class="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-4">
          <div
            v-for="metric in entries"
            :key="metric.label"
            class="border-line rounded-md border p-2 sm:p-3"
          >
            <dt class="text-muted wrap-anywhere text-sm">{{ metric.label }}</dt>
            <dd class="mt-1 text-xl font-semibold tabular-nums">
              {{ metric.value }}
            </dd>
          </div>
        </dl>
      </section>
      <details class="task-panel">
        <summary class="cursor-pointer font-semibold">
          Current status and priority distributions
        </summary>
        <div class="mt-3 grid gap-4 md:grid-cols-2">
          <div
            v-for="[name, entries] in [
              ['Status', report.status_distribution],
              ['Priority, severity or risk', report.priority_distribution],
            ] as const"
            :key="name"
          >
            <h3 class="font-medium">{{ name }}</h3>
            <p v-if="!entries.length" class="text-muted text-sm">
              No matching records.
            </p>
            <dl v-else class="mt-2 divide-y divide-line">
              <div
                v-for="entry in entries"
                :key="`${entry.kind}-${entry.value}`"
                class="flex justify-between gap-2 py-1 text-sm"
              >
                <dt>{{ caption(entry.kind) }} · {{ caption(entry.value) }}</dt>
                <dd class="tabular-nums">{{ entry.total }}</dd>
              </div>
            </dl>
          </div>
        </div>
      </details>
      <details class="task-panel" :open="filters.report === 'trends'">
        <summary class="cursor-pointer font-semibold">
          Operational trend by {{ report.grain }}
        </summary>
        <p class="text-muted my-2 text-sm">
          Unique outcomes use the latest qualifying completion in the period.
          Recorded events retain repeat work.
        </p>
        <ol class="space-y-2">
          <li
            v-for="point in report.trend"
            :key="point.date"
            class="grid items-center gap-x-4 gap-y-1 border-t border-line pt-2 text-sm sm:grid-cols-[6rem_1fr_1fr]"
          >
            <time :datetime="point.date">{{ point.date }}</time>
            <div class="flex min-w-0 flex-wrap items-center gap-2">
              <meter
                class="min-w-24 flex-1 accent-teal-700"
                :max="peak"
                :value="point.outcomes"
                :aria-label="`Unique outcomes from ${point.date}`"
              /><span>{{ point.outcomes }} outcomes</span>
            </div>
            <div class="flex min-w-0 flex-wrap items-center gap-2">
              <meter
                class="min-w-24 flex-1 accent-teal-700"
                :max="peak"
                :value="point.events"
                :aria-label="`Recorded events from ${point.date}`"
              /><span>{{ point.events }} events</span>
            </div>
          </li>
        </ol>
      </details>
      <section class="task-panel space-y-4" aria-labelledby="report-detail">
        <header>
          <h2
            id="report-detail"
            ref="tableHeading"
            tabindex="-1"
            class="text-lg font-semibold"
          >
            {{ report.metadata[3]?.[1] }}
          </h2>
          <p class="text-muted text-sm">{{ report.total }} matching rows</p>
        </header>
        <p v-if="!report.items.length" class="text-muted">
          No matching records for this detail view.
        </p>
        <div v-else class="overflow-x-auto">
          <table class="w-full min-w-[48rem] text-left text-sm">
            <thead>
              <tr class="border-b border-line">
                <th scope="col" class="p-2">Record</th>
                <th scope="col" class="p-2">Current state</th>
                <th scope="col" class="p-2">Recorded action and actor</th>
                <th scope="col" class="p-2">Dates</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="(row, index) in report.items"
                :key="`${row.kind}:${row.id}:${index}`"
                class="border-b border-line align-top"
              >
                <td class="max-w-xs wrap-anywhere p-2">
                  <a class="task-link font-medium" :href="recordHref(row)"
                    >{{ row.reference }} · {{ row.title }}</a
                  >
                  <p class="text-muted">
                    {{ caption(row.kind)
                    }}<span v-if="row.source === 'forecast'"> · Forecast</span>
                  </p>
                  <p v-if="row.project_id && row.kind !== 'project'">
                    <a
                      class="task-link"
                      :href="sourceHref('project', row.project_id)"
                      >Project {{ row.project_id }}</a
                    >
                  </p>
                  <p v-if="row.parent_id">
                    <a
                      class="task-link"
                      :href="sourceHref('task', row.parent_id)"
                      >Parent task {{ row.parent_id }}</a
                    >
                  </p>
                  <p v-if="row.schedule_id && row.kind === 'maintenance'">
                    <a
                      class="task-link"
                      :href="
                        sourceHref('maintenance_schedule', row.schedule_id)
                      "
                      >Maintenance schedule</a
                    >
                  </p>
                  <ul
                    v-if="row.links.length"
                    class="mt-1 flex flex-wrap gap-x-2"
                  >
                    <li
                      v-for="link in row.links"
                      :key="`${link.kind}:${link.id}`"
                    >
                      <a
                        class="task-link"
                        :href="sourceHref(link.kind, link.id)"
                        >{{ caption(link.kind) }} {{ link.id }}</a
                      >
                    </li>
                  </ul>
                </td>
                <td class="max-w-40 wrap-anywhere p-2">
                  {{ caption(row.status) }}
                  <p v-if="row.priority" class="text-muted">
                    {{ caption(row.priority) }}
                  </p>
                  <p v-if="row.category" class="text-muted">
                    {{ row.category }}
                  </p>
                  <p v-if="row.overdue">Overdue</p>
                  <p v-if="row.blocked">Blocked</p>
                </td>
                <td class="p-2">
                  <p v-if="row.action">{{ actionName(row.action) }}</p>
                  <p v-if="row.actor" class="text-muted">{{ row.actor }}</p>
                  <p
                    v-else-if="
                      row.action ||
                      ['done', 'completed', 'resolved', 'closed'].includes(
                        row.status,
                      )
                    "
                    class="text-muted"
                  >
                    Attribution unavailable
                  </p>
                  <span v-else class="text-muted">—</span>
                </td>
                <td class="p-2 whitespace-nowrap">
                  <p v-if="row.at_manila">{{ row.at_manila }}</p>
                  <p v-if="row.deadline">Due {{ row.deadline }}</p>
                  <p v-if="row.review_day">Review {{ row.review_day }}</p>
                  <p v-if="row.scheduled_day && row.source !== 'forecast'">
                    Scheduled {{ row.scheduled_day }}
                  </p>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <nav
          v-if="report.more || report.page > 1"
          aria-label="Report result pages"
          class="flex flex-wrap items-center gap-3"
        >
          <button
            class="task-secondary"
            :disabled="loading || report.page === 1"
            @click="page(report.page - 1)"
          >
            Previous
          </button>
          <span aria-live="polite">Page {{ report.page }}</span>
          <button
            class="task-secondary"
            :disabled="loading || !report.more || report.page >= 400"
            @click="page(report.page + 1)"
          >
            Next
          </button>
        </nav>
        <p v-if="report.page >= 400 && report.more" class="text-muted text-sm">
          Refine the filters to view earlier results.
        </p>
      </section>
      <details class="task-panel">
        <summary class="cursor-pointer font-semibold">
          Metric definitions and limitations
        </summary>
        <ul class="mt-3 list-disc space-y-2 pl-5 text-sm">
          <li v-for="definition in report.definitions" :key="definition">
            {{ definition }}
          </li>
        </ul>
      </details>
    </template>
  </section>
</template>
