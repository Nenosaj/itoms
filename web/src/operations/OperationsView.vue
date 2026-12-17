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
import { dateTime } from "../tasks/api";
import {
  OverviewError,
  readOverview,
  type RecordType,
  type Section,
  type SectionName,
  type Snapshot,
} from "./api";
import OperationsRows from "./OperationsRows.vue";

const props = defineProps<{ personal: boolean }>();
const title = computed(() => (props.personal ? "My Workspace" : "Dashboard"));
const snapshot = shallowRef<Snapshot>();
const loading = ref(true);
const error = ref("");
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
  "tickets",
  "tasks",
  "subtasks",
  "blocked_tasks",
  "blocked_subtasks",
  "projects",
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
  clearPages();
  error.value = "Sign in with a staff account to view this overview.";
  return true;
}

async function refresh() {
  pending?.abort();
  clearPages();
  const request = new AbortController();
  pending = request;
  loading.value = true;
  error.value = "";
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
  <div class="mx-auto max-w-6xl space-y-5">
    <header class="flex flex-wrap items-start justify-between gap-4">
      <div>
        <h1
          ref="heading"
          tabindex="-1"
          class="text-3xl font-bold tracking-tight"
        >
          {{ title }}
        </h1>
        <p class="text-muted mt-1 text-sm">
          {{
            personal
              ? "Your assignments and recorded work"
              : "Department workload and operational activity"
          }}
        </p>
      </div>
      <button
        ref="refreshButton"
        type="button"
        class="task-secondary"
        :aria-disabled="loading"
        @click="!loading && refresh()"
      >
        {{ loading ? "Refreshing…" : "Refresh" }}
      </button>
    </header>

    <nav aria-label="Quick actions" class="flex flex-wrap gap-2">
      <a href="#tickets/quick" class="task-secondary">Quick ticket</a>
      <a href="#tickets/standard" class="task-secondary">Standard ticket</a>
      <a href="#tasks/new" class="task-secondary">New task</a>
      <a href="#projects/new" class="task-secondary">New project</a>
    </nav>

    <p v-if="loading && !snapshot" role="status" class="text-muted">
      Loading overview…
    </p>
    <div v-if="error" class="task-panel space-y-2" role="alert">
      <p>
        {{
          snapshot
            ? "Refresh failed. Showing the last successful snapshot."
            : error
        }}
      </p>
      <button class="task-secondary" type="button" @click="retry">
        Retry overview
      </button>
    </div>

    <template v-if="snapshot">
      <p class="text-muted text-sm" role="status">
        {{ loading ? "Refreshing. " : "" }}As of
        <time :datetime="snapshot.as_of">{{ dateTime(snapshot.as_of) }}</time> ·
        {{ snapshot.time_zone }}
      </p>
      <section
        v-if="!personal"
        aria-labelledby="operations-workload"
        class="space-y-3"
      >
        <h2 id="operations-workload" class="text-lg font-semibold">
          Active workload
        </h2>
        <div class="grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
          <a
            v-for="name in cards"
            :key="name"
            :href="workloadLink(name)"
            class="task-panel task-link flex items-center justify-between gap-2"
          >
            {{ labels[name] }}
            <span class="text-xl font-semibold">{{
              snapshot.sections[name]?.total ?? 0
            }}</span>
          </a>
        </div>
      </section>

      <div class="grid items-start gap-4 xl:grid-cols-2">
        <section
          v-for="name in queueOrder"
          :key="name"
          class="task-panel min-w-0"
          :aria-labelledby="`operations-${name}`"
        >
          <div class="mb-3 flex flex-wrap items-baseline justify-between gap-2">
            <h2
              :id="`operations-${name}`"
              tabindex="-1"
              class="text-lg font-semibold"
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
              class="task-link text-sm"
              >View all {{ sectionLabel(name).toLowerCase() }}</a
            >
          </div>
          <p v-if="sectionDescription(name)" class="text-muted mb-3 text-sm">
            {{ sectionDescription(name) }}
          </p>
          <div v-if="name === 'tickets'" class="mb-4 space-y-2 text-sm">
            <ul
              aria-label="Active tickets by priority"
              class="flex flex-wrap gap-x-4 gap-y-1"
            >
              <li v-for="priority in 4" :key="priority">
                <a
                  :href="ticketLink(`active=true&priority=${priority}`)"
                  class="task-link"
                  >P{{ priority }} ({{
                    snapshot.ticket_priority[priority] ?? 0
                  }})</a
                >
              </li>
            </ul>
            <ul
              v-if="!personal"
              aria-label="Active tickets by status"
              class="flex flex-wrap gap-x-4 gap-y-1"
            >
              <li v-for="status in ticketStates" :key="status">
                <a :href="ticketLink(`status=${status}`)" class="task-link"
                  >{{ ticketStatuses[status] }} ({{
                    snapshot.ticket_status[status] ?? 0
                  }})</a
                >
              </li>
            </ul>
          </div>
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
        </section>
      </div>
    </template>
  </div>
</template>
