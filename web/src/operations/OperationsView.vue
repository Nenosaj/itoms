<script setup lang="ts">
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  reactive,
  ref,
  shallowRef,
} from "vue";
import { statuses as ticketStatuses } from "../tickets/api";
import { addDays, formatDay, todayInManila } from "../calendar/dates";
import { request } from "../resources/api";
import { dateTime } from "../tasks/api";
import {
  OverviewError,
  readOverview,
  sourceLink,
  type RecordType,
  type Section,
  type SectionName,
  type Snapshot,
} from "./api";
import CountBars from "../components/ui/CountBars.vue";
import StatusDistribution from "../components/ui/StatusDistribution.vue";
import UiIcon from "../components/ui/UiIcon.vue";
import ReportTrend, { type TrendPoint } from "../reports/ReportTrend.vue";
import OperationsRows from "./OperationsRows.vue";

const props = defineProps<{ personal: boolean }>();
const title = computed(() => (props.personal ? "My Workspace" : "Dashboard"));
const snapshot = shallowRef<Snapshot>();
const loading = ref(true);
const error = ref("");
const trend = shallowRef<TrendPoint[]>();
const trendError = ref(false);
const heading = ref<HTMLElement>();
const refreshButton = ref<HTMLButtonElement>();
const descriptions: Partial<Record<SectionName, string>> = {
  tickets: "Open, In Progress, Pending or Reopened tickets.",
  tasks: "Open, In Progress or On Hold top-level tasks.",
  subtasks: "Open, In Progress or On Hold subtasks.",
  blocked_tasks: "Active top-level tasks with unfinished prerequisites.",
  blocked_subtasks: "Active subtasks with unfinished prerequisites.",
  projects: "Planned, In Progress or On Hold projects.",
  overdue: "Active work with deadlines before today.",
  due_today: "Active work due today in Asia/Manila.",
  activity: "Recorded operational actions over the last seven Manila dates.",
  accomplishments:
    "Current resolved and completed outcomes recorded over the last seven Manila dates.",
  contributions:
    "Work updates, resolutions and completions you recorded over the last seven Manila dates, including actions before reopening.",
  milestones: "Active milestones in projects assigned to you.",
  maintenance_upcoming:
    "Due today through the next six Manila dates, including tasks awaiting generation.",
  maintenance_completed:
    "Maintenance tasks completed in the last seven Manila dates.",
};
const labels: Record<SectionName, string> = {
  tickets: "Active tickets",
  tasks: "Active top-level tasks",
  subtasks: "Active subtasks",
  blocked_tasks: "Blocked top-level tasks",
  blocked_subtasks: "Blocked subtasks",
  projects: "Active projects",
  milestones: "Milestones in my projects",
  overdue: "Overdue work",
  due_today: "Due today",
  upcoming: "Upcoming deadlines",
  activity: "Recent activity",
  accomplishments: "Recent accomplishments",
  contributions: "My recent contributions",
  problems: "Active problems",
  changes: "Active changes",
  scheduled_changes: "Upcoming changes",
  reviews: "Outstanding change reviews",
  findings: "Unresolved findings",
  risks: "Active risks",
  elevated_risks: "High and critical risks",
  remediation_overdue: "Overdue finding remediation",
  risk_reviews: "Risk reviews",
  maintenance_upcoming: "Upcoming maintenance",
  maintenance_overdue: "Overdue maintenance",
  maintenance_completed: "Completed maintenance",
};
const typeLabels: Partial<Record<RecordType, string>> = {
  ticket: "Tickets",
  task: "Top-level tasks",
  subtask: "Subtasks",
  project: "Projects",
  milestone: "Milestones",
};
const ticketStates = ["open", "in_progress", "pending", "reopened"] as const;
const cards: SectionName[] = [
  "subtasks",
  "blocked_tasks",
  "blocked_subtasks",
  "findings",
  "risks",
  "elevated_risks",
  "remediation_overdue",
];
const queueOrder = computed<SectionName[]>(() =>
  props.personal
    ? [
        "due_today",
        "overdue",
        "blocked_tasks",
        "blocked_subtasks",
        "upcoming",
        "tickets",
        "tasks",
        "subtasks",
        "projects",
        "milestones",
        "problems",
        "changes",
        "reviews",
        "findings",
        "risks",
        "risk_reviews",
        "maintenance_overdue",
        "maintenance_upcoming",
        "contributions",
      ]
    : [
        "tickets",
        "overdue",
        "blocked_tasks",
        "blocked_subtasks",
        "upcoming",
        "projects",
        "problems",
        "scheduled_changes",
        "reviews",
        "risk_reviews",
        "maintenance_overdue",
        "maintenance_upcoming",
        "maintenance_completed",
        "activity",
        "accomplishments",
      ],
);
const workloads: Partial<Record<SectionName, string>> = {
  tickets: "tickets?active=true&sort=priority",
  tasks: "tasks?active=true&kind=top_level",
  subtasks: "tasks?active=true&kind=subtask",
  blocked_tasks: "tasks?active=true&blocked=true&kind=top_level",
  blocked_subtasks: "tasks?active=true&blocked=true&kind=subtask",
  projects: "projects?active=true",
  problems: "problems?active=true",
  changes: "changes?active=true",
  scheduled_changes: "changes?upcoming=true",
  findings: "findings?active=true",
  risks: "risks?active=true",
  elevated_risks: "risks?active=true&elevated=true",
  remediation_overdue: "findings?due=overdue",
};
const expanded = reactive<Partial<Record<SectionName, Section>>>({});
const pageErrors = reactive<Partial<Record<SectionName, string>>>({});
const requests = new Map<SectionName, AbortController>();
const paging = reactive(new Set<SectionName>());
let pending: AbortController | undefined;

function workloadLink(name: SectionName) {
  if (name === "reviews")
    return `#changes?review=true${props.personal ? "&eligible=true" : ""}`;
  if (name === "risk_reviews")
    return props.personal
      ? "#risks?mine=true&due=review_queue"
      : "#risks?due=review_upcoming";
  const route = workloads[name];
  return route ? `#${route}${props.personal ? "&mine=true" : ""}` : undefined;
}

function ticketLink(query: string) {
  return `#tickets?sort=priority&${query}${props.personal ? "&mine=true" : ""}`;
}

const headlineSections = computed<SectionName[]>(() =>
  props.personal
    ? ["due_today", "overdue", "upcoming", "contributions"]
    : ["tickets", "tasks", "projects", "overdue"],
);
const priorityBars = computed(() =>
  [1, 2, 3, 4].map((priority) => ({
    label: `P${priority}`,
    accessibleLabel: `P${priority} (${snapshot.value?.ticket_priority[priority] ?? 0})`,
    value: snapshot.value?.ticket_priority[priority] ?? 0,
    href: ticketLink(`active=true&priority=${priority}`),
    tone: (priority <= 2 ? "alert" : "calm") as "alert" | "calm",
  })),
);
const statusBars = computed(() =>
  ticketStates.map((status) => ({
    label: ticketStatuses[status],
    value: snapshot.value?.ticket_status[status] ?? 0,
    href: ticketLink(`status=${status}`),
  })),
);
const assignmentBars = computed(() =>
  (["tickets", "tasks", "subtasks", "projects"] as const).map((name) => ({
    label: labels[name],
    value: snapshot.value?.sections[name]?.total ?? 0,
    href: workloadLink(name),
  })),
);
const nextWork = computed(() =>
  (["overdue", "due_today", "upcoming"] as const).flatMap((name) => {
    const item = snapshot.value?.sections[name]?.items[0];
    return item ? [{ name, item }] : [];
  }),
);

function sectionLabel(name: SectionName) {
  return props.personal && name === "upcoming" ? "Next six days" : labels[name];
}

function sectionDescription(name: SectionName) {
  if (name === "upcoming")
    return props.personal
      ? "Active deadlines tomorrow through six days from today."
      : "Active deadlines today through six days from today.";
  return descriptions[name];
}

function clearPages() {
  for (const request of requests.values()) request.abort();
  requests.clear();
  paging.clear();
  for (const name of queueOrder.value) {
    delete expanded[name];
    delete pageErrors[name];
  }
}

function sessionRejected(cause: unknown) {
  if (!(cause instanceof OverviewError) || ![401, 403].includes(cause.status))
    return false;
  snapshot.value = undefined;
  trend.value = undefined;
  clearPages();
  error.value = "Sign in with a staff account to view this overview.";
  return true;
}

async function refreshTrend(signal: AbortSignal) {
  trend.value = undefined;
  trendError.value = false;
  const anchor = todayInManila();
  const from = addDays(anchor, -6);
  try {
    const result = await request<{ trend: TrendPoint[] }>(
      `reports?report=trends&period=custom&module=tickets&from=${from}&to=${anchor}`,
      { signal },
    );
    if (!signal.aborted)
      trend.value = result.trend.filter((point) => point.date <= anchor);
  } catch {
    if (!signal.aborted) trendError.value = true;
  }
}

async function refresh() {
  pending?.abort();
  clearPages();
  const request = new AbortController();
  pending = request;
  loading.value = true;
  error.value = "";
  if (!props.personal) void refreshTrend(request.signal);
  try {
    const result = await readOverview(props.personal, request.signal);
    if (!request.signal.aborted) snapshot.value = result;
  } catch (cause) {
    if (!request.signal.aborted && !sessionRejected(cause))
      error.value = cause instanceof Error ? cause.message : "Refresh failed.";
  } finally {
    if (!request.signal.aborted) loading.value = false;
  }
}

async function loadMore(name: SectionName, event: MouseEvent) {
  const current = expanded[name] ?? snapshot.value?.sections[name];
  if (!current?.next_cursor || paging.has(name) || loading.value) return;
  const button = event.currentTarget as HTMLButtonElement;
  const request = new AbortController();
  requests.set(name, request);
  paging.add(name);
  delete pageErrors[name];
  try {
    const result = await readOverview(
      props.personal,
      request.signal,
      name,
      current.next_cursor,
    );
    if (request.signal.aborted) return;
    const page = result.sections[name];
    if (!page) throw new Error("This section could not be loaded.");
    const items = new Map(current.items.map((item) => [item.key, item]));
    for (const item of page.items) items.set(item.key, item);
    const returnFocus = !page.next_cursor && document.activeElement === button;
    expanded[name] = { ...page, items: [...items.values()] };
    if (returnFocus) {
      await nextTick();
      if (!request.signal.aborted)
        document.getElementById(`operations-${name}`)?.focus();
    }
  } catch (cause) {
    if (!request.signal.aborted && !sessionRejected(cause))
      pageErrors[name] =
        cause instanceof Error
          ? cause.message
          : "More results could not be loaded.";
  } finally {
    if (requests.get(name) === request) {
      requests.delete(name);
      paging.delete(name);
    }
  }
}

function retry() {
  refreshButton.value?.focus();
  void refresh();
}

onMounted(() => {
  heading.value?.focus();
  void refresh();
});
onUnmounted(() => {
  pending?.abort();
  clearPages();
});
</script>

<template>
  <div class="pilot-page">
    <header class="operations-intro">
      <div class="operations-intro-header">
        <div class="min-w-0">
          <div>
            <h1
              ref="heading"
              tabindex="-1"
              class="text-2xl font-semibold tracking-tight"
            >
              {{ title }}
            </h1>
            <p class="operations-context mt-1">
              <span>{{
                personal
                  ? "Your assigned work and contributions"
                  : "Department workload and recorded activity"
              }}</span>
              <template v-if="snapshot"
                ><span aria-hidden="true">·</span
                ><span>{{
                  new Intl.DateTimeFormat("en-PH", {
                    timeZone: "Asia/Manila",
                    dateStyle: "long",
                  }).format(new Date(snapshot.as_of))
                }}</span></template
              >
            </p>
          </div>
        </div>
        <button
          ref="refreshButton"
          type="button"
          class="ui-button ui-button-secondary"
          :aria-disabled="loading"
          @click="!loading && refresh()"
        >
          <UiIcon name="clock" /> {{ loading ? "Refreshing…" : "Refresh" }}
        </button>
      </div>
      <div
        v-if="snapshot"
        class="operations-figures border-line border-y"
        :aria-label="
          personal ? 'My workload totals' : 'Department workload totals'
        "
      >
        <component
          v-for="name in headlineSections"
          :key="name"
          :is="workloadLink(name) ? 'a' : 'div'"
          :href="workloadLink(name)"
          class="operations-figure"
        >
          <span class="text-muted font-medium">{{ sectionLabel(name) }}</span>
          <strong
            class="text-2xl font-semibold tabular-nums"
            :class="
              name === 'overdue' && (snapshot.sections[name]?.total ?? 0) > 0
                ? 'text-attention'
                : 'text-foreground'
            "
            >{{ snapshot.sections[name]?.total ?? 0 }}</strong
          >
        </component>
      </div>
      <nav aria-label="Quick actions" class="mt-3 flex flex-wrap gap-2">
        <a href="#tickets/quick" class="ui-button ui-button-primary"
          ><UiIcon name="plus" /> Quick ticket</a
        >
        <a href="#tickets/standard" class="ui-button ui-button-secondary"
          >Standard ticket</a
        >
        <a href="#tasks/new" class="ui-button ui-button-secondary">New task</a>
        <a href="#projects/new" class="ui-button ui-button-secondary"
          >New project</a
        >
      </nav>
    </header>

    <p v-if="loading && !snapshot" role="status" class="workspace-message">
      <UiIcon name="clock" /> Loading overview…
    </p>
    <div v-if="error" class="workspace-message workspace-error" role="alert">
      <UiIcon name="problems" />
      <div>
        <p>
          {{
            snapshot
              ? "Refresh failed. Showing the last successful snapshot."
              : error
          }}
        </p>
        <button
          class="ui-button ui-button-secondary mt-2"
          type="button"
          @click="retry"
        >
          Retry overview
        </button>
      </div>
    </div>

    <template v-if="snapshot">
      <div
        v-if="!personal"
        class="grid items-start gap-5 xl:grid-cols-[minmax(0,1.8fr)_minmax(16rem,1fr)]"
      >
        <section class="operations-chart p-4" aria-labelledby="dashboard-trend">
          <h2 id="dashboard-trend" class="text-base font-semibold">
            Ticket activity over seven days
          </h2>
          <p class="text-muted mt-1 text-xs">
            Recorded ticket events and current outcomes · Asia/Manila
          </p>
          <template v-if="trend?.length">
            <ReportTrend :points="trend" />
            <details class="mt-1 text-xs">
              <summary class="cursor-pointer font-medium text-accent">
                Ticket activity data table
              </summary>
              <table
                class="ui-table mt-2"
                aria-label="Ticket activity by Manila date"
              >
                <thead>
                  <tr>
                    <th scope="col">Date</th>
                    <th scope="col">Events</th>
                    <th scope="col">Outcomes</th>
                  </tr>
                </thead>
                <tbody class="divide-line divide-y">
                  <tr v-for="point in trend" :key="point.date">
                    <th scope="row">{{ point.date }}</th>
                    <td>{{ point.events }}</td>
                    <td>{{ point.outcomes }}</td>
                  </tr>
                </tbody>
              </table>
            </details>
          </template>
          <p v-else-if="trendError" class="text-muted mt-3 text-sm">
            Ticket activity could not be loaded. Refresh to retry.
          </p>
          <p v-else-if="trend" class="text-muted mt-3 text-sm">
            No ticket activity periods were returned.
          </p>
          <p v-else role="status" class="text-muted mt-3 text-sm">
            Loading ticket activity…
          </p>
        </section>
        <section class="workspace-section" aria-labelledby="department-status">
          <h2 id="department-status" class="text-base font-semibold">
            Active tickets by status
          </h2>
          <p class="text-muted mt-1 mb-3 text-xs">Current department queue</p>
          <StatusDistribution
            label="Active tickets by status"
            :entries="statusBars"
          />
        </section>
      </div>
      <div
        v-if="personal"
        class="grid items-start gap-4 xl:grid-cols-[minmax(0,1.4fr)_minmax(0,1fr)]"
      >
        <section class="operations-chart" aria-labelledby="personal-next">
          <header
            class="workspace-band flex items-center justify-between gap-2"
          >
            <h2
              id="personal-next"
              class="flex items-center gap-2 text-sm font-semibold"
            >
              <UiIcon name="clock" class="text-accent" /> Up next
            </h2>
            <span class="text-muted text-xs">Asia/Manila</span>
          </header>
          <ol v-if="nextWork.length" class="divide-line divide-y">
            <li
              v-for="{ name, item } in nextWork"
              :key="name"
              class="grid grid-cols-[minmax(5.25rem,.42fr)_minmax(0,1fr)] items-start gap-3 px-4 py-3 text-sm"
            >
              <span
                class="font-semibold"
                :class="name === 'overdue' ? 'text-attention' : 'text-muted'"
                >{{ sectionLabel(name) }}</span
              >
              <div class="min-w-0">
                <a
                  :href="sourceLink(item)"
                  class="ui-link block font-semibold wrap-anywhere"
                  >{{ item.title }}</a
                ><time
                  v-if="item.deadline"
                  :datetime="item.deadline"
                  class="text-muted text-xs tabular-nums"
                  >{{ formatDay(item.deadline) }}</time
                >
              </div>
            </li>
          </ol>
          <p v-else class="text-muted px-4 py-4 text-sm">
            No assigned deadlines in these queues.
          </p>
        </section>
        <section class="operations-chart" aria-labelledby="personal-balance">
          <header
            class="workspace-band flex items-center justify-between gap-2"
          >
            <h2
              id="personal-balance"
              class="flex items-center gap-2 text-sm font-semibold"
            >
              <UiIcon name="workspace" class="text-accent" /> Assigned work by
              type
            </h2>
            <span class="text-muted text-xs">My workload</span>
          </header>
          <div class="px-4 py-3">
            <CountBars
              label="Assigned work by type"
              :entries="assignmentBars"
            />
          </div>
        </section>
      </div>
      <div
        v-else
        class="grid items-start gap-4 xl:grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)]"
      >
        <section
          class="workspace-section"
          aria-labelledby="department-priority"
        >
          <header
            class="workspace-band flex items-center justify-between gap-2"
          >
            <h2
              id="department-priority"
              class="flex items-center gap-2 text-sm font-semibold"
            >
              <UiIcon name="flag" class="text-accent" /> Active ticket
              priorities
            </h2>
            <span class="text-muted text-xs">Department</span>
          </header>
          <div class="px-4 py-3">
            <CountBars
              label="Active tickets by priority"
              :entries="priorityBars"
            />
          </div>
        </section>
        <section class="workspace-section">
          <h2 class="text-sm font-semibold">Workload by module</h2>
          <div class="mt-3 grid gap-2 sm:grid-cols-2">
            <a
              v-for="name in cards"
              :key="name"
              :href="workloadLink(name)"
              class="ui-link flex justify-between gap-2 text-sm"
              ><span>{{ labels[name] }}</span
              ><strong class="tabular-nums">{{
                snapshot.sections[name]?.total ?? 0
              }}</strong></a
            >
          </div>
        </section>
      </div>
      <div
        class="border-line flex flex-wrap items-baseline justify-between gap-2 border-b pb-2"
      >
        <h2 class="text-base font-semibold tracking-tight">
          {{ personal ? "My work queues" : "Department triage" }}
        </h2>
        <p class="text-muted text-xs" role="status">
          {{ loading ? "Refreshing. " : "" }}As of
          <time :datetime="snapshot.as_of">{{ dateTime(snapshot.as_of) }}</time>
        </p>
      </div>
      <div class="grid items-start gap-4 md:grid-cols-2 xl:grid-cols-3">
        <section
          v-for="(name, index) in queueOrder"
          :key="name"
          class="workspace-section min-w-0"
          :class="index === 0 && 'xl:col-span-2'"
          :aria-labelledby="`operations-${name}`"
        >
          <div
            class="workspace-band flex flex-wrap items-baseline justify-between gap-2"
          >
            <h2
              :id="`operations-${name}`"
              tabindex="-1"
              class="text-sm font-semibold"
            >
              {{ sectionLabel(name) }}
              <span
                v-if="personal && workloadLink(name)"
                class="text-muted text-sm font-normal"
                >({{ snapshot.sections[name]?.total ?? 0 }})</span
              >
            </h2>
            <a
              v-if="workloadLink(name)"
              :href="workloadLink(name)"
              class="ui-link text-xs"
              >View all {{ sectionLabel(name).toLowerCase() }}</a
            >
          </div>
          <div class="px-3.5 py-3">
            <p v-if="sectionDescription(name)" class="text-muted mb-2 text-xs">
              {{ sectionDescription(name) }}
            </p>
            <ul
              v-if="name === 'accomplishments'"
              aria-label="Current outcomes by record type"
              class="mb-3 flex flex-wrap gap-x-4 gap-y-1 text-sm"
            >
              <li v-for="(label, type) in typeLabels" :key="type">
                {{ label }} ({{ snapshot.accomplishments_by_type[type] ?? 0 }})
              </li>
            </ul>
            <OperationsRows
              v-if="(expanded[name] ?? snapshot.sections[name])?.items.length"
              :items="(expanded[name] ?? snapshot.sections[name])?.items ?? []"
              :today="snapshot.today"
              :personal="personal"
            />
            <p v-else class="text-muted text-sm">No matching records.</p>
            <p v-if="pageErrors[name]" role="alert" class="mt-3 text-sm">
              {{ pageErrors[name] }}
            </p>
            <button
              v-if="(expanded[name] ?? snapshot.sections[name])?.next_cursor"
              type="button"
              class="task-secondary mt-3"
              :aria-disabled="paging.has(name) || loading"
              @click="loadMore(name, $event)"
            >
              {{
                paging.has(name)
                  ? "Loading…"
                  : `Load more ${sectionLabel(name).toLowerCase()}`
              }}
            </button>
          </div>
        </section>
      </div>
    </template>
  </div>
</template>
