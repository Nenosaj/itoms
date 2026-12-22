<script setup lang="ts">
import ReportTrend from "./ReportTrend.vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import StatusDistribution from "../components/ui/StatusDistribution.vue";
import PageHeader from "../components/ui/PageHeader.vue";
import UiIcon from "../components/ui/UiIcon.vue";
import UiPagination from "../components/ui/UiPagination.vue";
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
const elapsedTrend = computed(
  () => report.value?.trend.filter((point) => point.date <= today) ?? [],
);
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
const statusGroups = computed(() => {
  const grouped = new Map<string, { label: string; value: number }[]>();
  for (const entry of report.value?.status_distribution ?? []) {
    if (!grouped.has(entry.kind)) grouped.set(entry.kind, []);
    grouped
      .get(entry.kind)
      ?.push({ label: caption(entry.value), value: entry.total });
  }
  return [...grouped];
});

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
  <section class="tasks pilot-page">
    <PageHeader>
      <div class="flex items-center gap-3">
        <span class="workspace-module-icon"><UiIcon name="reports" /></span>
        <div>
          <h1
            ref="heading"
            tabindex="-1"
            class="text-2xl font-semibold tracking-tight"
          >
            Reports &amp; Analytics
          </h1>
          <p class="text-muted mt-1 text-sm">
            Reporting dates and timestamps use Asia/Manila.
          </p>
        </div>
      </div>
    </PageHeader>
    <div
      class="grid items-start gap-4 lg:grid-cols-[minmax(13.75rem,.3fr)_minmax(0,1fr)]"
    >
      <form
        class="record-surface report-builder self-start lg:sticky lg:top-4"
        aria-label="Report filters"
        @submit.prevent="apply"
      >
        <div class="workspace-band flex items-center gap-2">
          <UiIcon name="filter" class="text-accent" />
          <h2 class="text-sm font-semibold">Configure report</h2>
        </div>
        <div class="grid items-end gap-3 p-3.5 sm:grid-cols-2 lg:grid-cols-1">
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
              <input
                v-model="filters.to"
                type="date"
                :min="filters.from"
                required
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
                  filters.report === "individual"
                    ? "Select staff"
                    : "Department"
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
          <details class="border-line border-t pt-3 col-span-full">
            <summary class="w-fit cursor-pointer text-sm font-medium">
              Current record filters
            </summary>
            <p class="text-muted mt-2 text-sm">
              These filters use current record fields. Historical staff credit
              uses the recorded actor.
            </p>
            <div class="mt-3 grid gap-3 sm:grid-cols-2 lg:grid-cols-1">
              <label
                >Status
                <select v-model="filters.status">
                  <option value="">All</option>
                  <option
                    v-for="status in statuses"
                    :key="status"
                    :value="status"
                  >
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
                    filters.assignment === 'unassigned' &&
                    (filters.assignee = '')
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
          <p v-if="staffError" role="alert" class="col-span-full">
            {{ staffError }}
            <button type="button" class="ui-link" @click="loadStaff">
              Retry staff list
            </button>
          </p>
          <div class="border-line flex justify-end border-t pt-3 col-span-full">
            <button
              class="ui-button ui-button-primary w-full sm:w-auto lg:w-full"
              :disabled="loading"
            >
              <UiIcon name="reports" />
              {{ loading ? "Running report…" : "Run report" }}
            </button>
          </div>
        </div>
      </form>
      <div class="min-w-0 space-y-3.5">
        <p
          v-if="error"
          ref="alert"
          role="alert"
          tabindex="-1"
          class="workspace-message workspace-error"
        >
          <UiIcon name="problems" /> <span>{{ error }}</span>
        </p>
        <p v-if="loading" role="status" class="workspace-message">
          <UiIcon name="clock" class="text-accent" />Loading report…
        </p>
        <div v-if="!report && !loading && !error" class="workspace-message">
          <span class="workspace-module-icon"><UiIcon name="reports" /></span>
          <div>
            <h2 class="text-foreground font-semibold">
              No report is displayed
            </h2>
            <p class="mt-1">
              Choose the scope and period, then run the report.
            </p>
          </div>
        </div>
        <template v-if="report">
          <header
            class="record-surface flex flex-wrap items-start justify-between gap-x-4 gap-y-3"
            :aria-busy="loading"
          >
            <div class="min-w-0 px-3.5 pt-3.5">
              <h2 class="text-xl font-semibold tracking-tight">
                {{ report.title }}
              </h2>
              <p>
                {{ report.person ?? "Department" }} · {{ report.from }} through
                {{ report.to }}
              </p>
              <p class="text-muted text-sm">
                Generated {{ report.generated_manila }} Asia/Manila
              </p>
            </div>
            <div
              aria-label="Export applied report"
              class="space-y-2 px-3.5 pt-3.5"
            >
              <p
                class="text-muted flex items-center gap-2 text-xs font-semibold"
              >
                <UiIcon name="download" /> Export applied report
              </p>
              <div class="flex flex-wrap gap-2">
                <button
                  v-for="format in formats"
                  :key="format"
                  type="button"
                  class="ui-button ui-button-secondary"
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
              <p
                v-if="exportError"
                ref="exportAlert"
                role="alert"
                tabindex="-1"
              >
                {{ exportError }}
              </p>
            </div>
            <details
              class="bg-subtle border-line w-full border-t px-3.5 py-2 text-sm"
            >
              <summary class="cursor-pointer font-medium">
                Applied filters
              </summary>
              <dl class="mt-2 grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
                <div
                  v-for="[name, value] in report.metadata.slice(3)"
                  :key="name"
                >
                  <dt class="text-muted">{{ name }}</dt>
                  <dd class="wrap-anywhere">{{ value }}</dd>
                </div>
              </dl>
            </details>
          </header>
          <section
            v-if="report.trend.length"
            class="operations-chart"
            aria-labelledby="report-trend"
          >
            <header
              class="workspace-band flex flex-wrap items-center justify-between gap-2"
            >
              <h2
                id="report-trend"
                class="flex items-center gap-2 text-sm font-semibold"
              >
                <UiIcon name="overview" class="text-accent" /> Operational trend
                by {{ report.grain }}
              </h2>
              <span class="text-muted text-xs">Counts · Asia/Manila</span>
            </header>
            <ReportTrend :points="elapsedTrend" variant="bars" />
            <p
              v-if="!elapsedTrend.length"
              class="text-muted px-3.5 py-3 text-sm"
            >
              No dates in this period have elapsed.
            </p>
            <p
              v-else-if="elapsedTrend.length < report.trend.length"
              class="text-muted px-3.5 pb-2.5 text-xs"
            >
              The plot ends with the latest elapsed reporting date.
            </p>
            <details class="border-line border-t px-3.5 py-2.5 text-sm">
              <summary class="cursor-pointer font-medium">
                Trend data and definitions
              </summary>
              <p class="text-muted my-2 text-xs">
                Unique outcomes use the latest qualifying completion in the
                period. Recorded events retain repeat work.
              </p>
              <div
                class="ui-table-frame max-h-72 overflow-auto"
                role="region"
                tabindex="0"
                aria-label="Trend data"
              >
                <table class="ui-table tabular-nums">
                  <thead>
                    <tr>
                      <th scope="col">Period</th>
                      <th scope="col">Recorded events</th>
                      <th scope="col">Current outcomes</th>
                    </tr>
                  </thead>
                  <tbody class="divide-line divide-y">
                    <tr v-for="point in elapsedTrend" :key="point.date">
                      <td>{{ point.date }}</td>
                      <td>{{ point.events }}</td>
                      <td>{{ point.outcomes }}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </details>
          </section>

          <section
            v-for="[group, entries] in metrics"
            :key="group"
            class="record-surface"
          >
            <h2 class="workspace-band text-sm font-semibold">{{ group }}</h2>
            <dl class="grid grid-cols-2 sm:grid-cols-3 xl:grid-cols-4">
              <div
                v-for="metric in entries"
                :key="metric.label"
                class="border-line border-b px-3.5 py-2.5"
              >
                <dt class="text-muted wrap-anywhere text-sm">
                  {{ metric.label }}
                </dt>
                <dd
                  class="mt-1 text-xl font-semibold tracking-tight tabular-nums"
                >
                  {{ metric.value }}
                </dd>
              </div>
            </dl>
          </section>
          <details class="ui-panel">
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
                <div v-else-if="name === 'Status'" class="mt-3 space-y-5">
                  <section v-for="[kind, values] in statusGroups" :key="kind">
                    <h4 class="mb-1.5 text-sm font-semibold">
                      {{ caption(kind) }}
                    </h4>
                    <StatusDistribution
                      layout="stacked"
                      :label="caption(kind) + ' status counts'"
                      :entries="values"
                    />
                  </section>
                </div>
                <dl v-else class="mt-2 divide-y divide-line">
                  <div
                    v-for="entry in entries"
                    :key="`${entry.kind}-${entry.value}`"
                    class="flex justify-between gap-2 py-1 text-sm"
                  >
                    <dt>
                      {{ caption(entry.kind) }} · {{ caption(entry.value) }}
                    </dt>
                    <dd class="tabular-nums">{{ entry.total }}</dd>
                  </div>
                </dl>
              </div>
            </div>
          </details>

          <section class="record-surface" aria-labelledby="report-detail">
            <header class="workspace-band">
              <h2
                id="report-detail"
                ref="tableHeading"
                tabindex="-1"
                class="text-sm font-semibold"
              >
                {{ report.metadata[3]?.[1] }}
              </h2>
              <p class="text-muted text-xs">{{ report.total }} matching rows</p>
            </header>
            <p
              v-if="!report.items.length"
              class="text-muted px-3.5 py-5 text-sm"
            >
              No matching records for this detail view.
            </p>
            <div
              v-else
              class="overflow-x-auto"
              tabindex="0"
              role="region"
              aria-label="Report detail table"
            >
              <table
                class="ui-table min-w-[42rem]"
                aria-labelledby="report-detail"
              >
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
                    class="border-b border-line last:border-0 hover:bg-background"
                  >
                    <td class="max-w-xs wrap-anywhere p-2">
                      <a class="ui-link font-medium" :href="recordHref(row)"
                        >{{ row.reference }} · {{ row.title }}</a
                      >
                      <p class="text-muted">
                        {{ caption(row.kind)
                        }}<span v-if="row.source === 'forecast'">
                          · Forecast</span
                        >
                      </p>
                      <p v-if="row.project_id && row.kind !== 'project'">
                        <a
                          class="ui-link"
                          :href="sourceHref('project', row.project_id)"
                          >Project {{ row.project_id }}</a
                        >
                      </p>
                      <p v-if="row.parent_id">
                        <a
                          class="ui-link"
                          :href="sourceHref('task', row.parent_id)"
                          >Parent task {{ row.parent_id }}</a
                        >
                      </p>
                      <p v-if="row.schedule_id && row.kind === 'maintenance'">
                        <a
                          class="ui-link"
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
                            class="ui-link"
                            :href="sourceHref(link.kind, link.id)"
                            >{{ caption(link.kind) }} {{ link.id }}</a
                          >
                        </li>
                      </ul>
                    </td>
                    <td class="max-w-40 wrap-anywhere p-2">
                      <StatusBadge
                        :variant="
                          ['resolved', 'closed', 'done', 'completed'].includes(
                            row.status,
                          )
                            ? 'success'
                            : ['failed', 'cancelled', 'rolled_back'].includes(
                                  row.status,
                                )
                              ? 'destructive'
                              : [
                                    'pending',
                                    'on_hold',
                                    'pending_review',
                                  ].includes(row.status)
                                ? 'warning'
                                : 'secondary'
                        "
                        >{{ caption(row.status) }}</StatusBadge
                      >
                      <p v-if="row.priority" class="text-muted mt-1 text-xs">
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
            <UiPagination
              v-if="report.more || report.page > 1"
              class="border-line border-t px-3.5 py-2"
              label="Report result pages"
              :page="report.page"
              :has-next="report.more && report.page < 400"
              :busy="loading"
              @change="page"
            />
            <p
              v-if="report.page >= 400 && report.more"
              class="text-muted text-sm"
            >
              Refine the filters to view earlier results.
            </p>
          </section>
          <details class="ui-panel">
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
      </div>
    </div>
  </section>
</template>
