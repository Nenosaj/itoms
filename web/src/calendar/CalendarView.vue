<script setup lang="ts">
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
  shallowRef,
  watch,
} from "vue";
import type { Assignee } from "../tasks/api";
import {
  loadAssignees,
  loadCalendar,
  recordTypes,
  statusFilters,
  type Entry,
  type Filters,
} from "./api";
import CalendarEntries from "./CalendarEntries.vue";
import {
  addDays,
  daysIn,
  formatDay,
  formatPeriod,
  period,
  step,
  timeZone,
  todayInManila,
  validAnchor,
  views,
  type View,
} from "./dates";

const props = defineProps<{ route: string; accountRevision: number }>();
const viewLabels = { month: "Month", week: "Week", agenda: "Agenda" };
const weekdays = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const keyOffsets: Record<string, number> = {
  ArrowLeft: -1,
  ArrowRight: 1,
  ArrowUp: -7,
  ArrowDown: 7,
};
let observedToday = todayInManila();
const today = ref(observedToday);
const fallbackAnchor = observedToday;

const route = computed(() => new URLSearchParams(props.route));
const view = computed(
  () => views.find((item) => item === route.value.get("view")) ?? "month",
);
const anchor = computed(() => {
  const day = route.value.get("date");
  return validAnchor(day) ? day : fallbackAnchor;
});
const filters = computed<Filters>(() => {
  const { value } = route;
  const type = value.get("record_type") as Filters["record_type"];
  const status = value.get("status") as Filters["status"];
  const assignee = value.get("assignee") ?? "";
  return {
    record_type: Object.hasOwn(recordTypes, type) ? type : "",
    status: Object.hasOwn(statusFilters, status)
      ? status
      : "active_or_completed",
    assignee: /^(unassigned|[1-9]\d{0,18})$/.test(assignee) ? assignee : "",
  };
});

function hashFor(nextView: View, date: string, nextFilters: Filters) {
  const params = new URLSearchParams({ view: nextView, date });
  if (nextFilters.record_type)
    params.set("record_type", nextFilters.record_type);
  if (nextFilters.assignee) params.set("assignee", nextFilters.assignee);
  if (nextFilters.status !== "active_or_completed")
    params.set("status", nextFilters.status);
  return `#calendar?${params}`;
}

function navigate(
  nextView = view.value,
  date = anchor.value,
  nextFilters = filters.value,
) {
  if (validAnchor(date))
    window.location.hash = hashFor(nextView, date, nextFilters);
}

function changeFilter(key: keyof Filters, event: Event) {
  const value = (event.target as HTMLSelectElement).value;
  navigate(view.value, anchor.value, { ...filters.value, [key]: value });
}

const range = computed(() => period(view.value, anchor.value));
const dates = computed(() => daysIn(range.value));
const periodLabel = computed(() => formatPeriod(view.value, anchor.value));
const previous = computed(() => step(view.value, anchor.value, -1));
const next = computed(() => step(view.value, anchor.value, 1));
const query = computed(() => {
  const params = new URLSearchParams(range.value);
  Object.entries(filters.value).forEach(([name, value]) => {
    if (value) params.set(name, value);
  });
  return params.toString();
});

const entries = shallowRef<Entry[]>([]);
const cursor = ref<string | null>(null);
const loading = ref(true);
const loadingMore = ref(false);
const error = ref("");
const moreError = ref("");
const heading = ref<HTMLElement>();
const resultsStatus = ref<HTMLElement>();
const loadMoreButton = ref<HTMLButtonElement>();
const monthGrid = ref<HTMLElement>();
const focusedDate = ref(anchor.value);
const selectedDay = computed(() => formatDay(anchor.value));
let request: AbortController | undefined;

const grouped = computed(() => {
  const result = new Map<string, Entry[]>();
  for (const entry of entries.value) {
    const day = result.get(entry.date);
    if (day) day.push(entry);
    else result.set(entry.date, [entry]);
  }
  return result;
});
const visibleDays = computed(() =>
  view.value === "agenda" ? [...grouped.value.keys()] : dates.value,
);
const announcement = computed(() => {
  if (loading.value) return `Loading ${periodLabel.value}.`;
  if (error.value) return "Calendar results unavailable.";
  if (!entries.value.length)
    return `${periodLabel.value}. No matching entries.`;
  return `${periodLabel.value}. ${entries.value.length} ${cursor.value ? "loaded " : ""}${entries.value.length === 1 ? "entry" : "entries"}.`;
});

async function refresh(append = false) {
  const continuation = append ? cursor.value : null;
  if (append && (!continuation || loadingMore.value || loading.value)) return;
  request?.abort();
  const current = new AbortController();
  request = current;
  const params = new URLSearchParams(query.value);
  if (continuation) params.set("cursor", continuation);
  loading.value = !append;
  loadingMore.value = append;
  moreError.value = "";
  if (!append) {
    entries.value = [];
    cursor.value = null;
    error.value = "";
  }
  try {
    const page = await loadCalendar(params.toString(), current.signal);
    if (current.signal.aborted) return;
    today.value = page.today;
    if (append) {
      const merged = new Map(entries.value.map((entry) => [entry.id, entry]));
      for (const entry of page.items) merged.set(entry.id, entry);
      // A record moving across the cursor while paging should keep its latest date and position.
      entries.value = [...merged.values()].sort((a, b) => {
        const left = a.date + a.kind;
        const right = b.date + b.kind;
        return left < right ? -1 : left > right ? 1 : a.source_id - b.source_id;
      });
    } else {
      entries.value = page.items;
    }
    const restoreFocus =
      append &&
      !page.next_cursor &&
      document.activeElement === loadMoreButton.value;
    cursor.value = page.next_cursor;
    if (restoreFocus) void nextTick(() => resultsStatus.value?.focus());
  } catch (failure) {
    if (current.signal.aborted) return;
    const message =
      failure instanceof Error
        ? failure.message
        : "The calendar could not be loaded.";
    if (append) moreError.value = message;
    else error.value = message;
  } finally {
    if (!current.signal.aborted) {
      loading.value = false;
      loadingMore.value = false;
    }
  }
}

function retryCalendar() {
  resultsStatus.value?.focus();
  void refresh();
}

const assignees = ref<Assignee[]>([]);
const assigneeError = ref(false);
const assigneesLoading = ref(false);
let assigneeRequest: AbortController | undefined;

async function refreshAssignees() {
  assigneeRequest?.abort();
  const current = new AbortController();
  assigneeRequest = current;
  assigneesLoading.value = true;
  assigneeError.value = false;
  try {
    const choices = await loadAssignees(current.signal);
    if (!current.signal.aborted) assignees.value = choices;
  } catch {
    if (!current.signal.aborted) assigneeError.value = true;
  } finally {
    if (!current.signal.aborted) assigneesLoading.value = false;
  }
}

function selectDay(date: string) {
  if (validAnchor(date)) navigate("month", date);
}

function moveDay(event: KeyboardEvent, day: string) {
  const offset = keyOffsets[event.key];
  if (!offset) return;
  event.preventDefault();
  const target = addDays(day, offset);
  if (!dates.value.includes(target) || !validAnchor(target)) return;
  focusedDate.value = target;
  monthGrid.value
    ?.querySelector<HTMLButtonElement>(`[data-day="${target}"]`)
    ?.focus();
}

function refreshAtMidnight() {
  const currentDay = todayInManila();
  if (currentDay === observedToday) return;
  observedToday = currentDay;
  void refresh();
}

let midnightTimer: number | undefined;
watch(anchor, (day) => {
  focusedDate.value = day;
});
watch(query, () => void refresh(), { immediate: true });
watch(
  () => props.accountRevision,
  () => void refreshAssignees(),
  { immediate: true },
);
onMounted(() => {
  heading.value?.focus();
  if (!validAnchor(route.value.get("date"))) {
    window.location.replace(hashFor(view.value, anchor.value, filters.value));
  }
  window.addEventListener("focus", refreshAtMidnight);
  document.addEventListener("visibilitychange", refreshAtMidnight);
  midnightTimer = window.setInterval(refreshAtMidnight, 30_000);
});
onUnmounted(() => {
  request?.abort();
  assigneeRequest?.abort();
  window.clearInterval(midnightTimer);
  window.removeEventListener("focus", refreshAtMidnight);
  document.removeEventListener("visibilitychange", refreshAtMidnight);
});
</script>

<template>
  <section class="mx-auto max-w-5xl space-y-5" aria-labelledby="calendar-title">
    <header>
      <h1
        id="calendar-title"
        ref="heading"
        tabindex="-1"
        class="text-3xl font-bold tracking-tight"
      >
        Calendar
      </h1>
      <p class="text-muted mt-1 text-sm">All-day dates · {{ timeZone }}</p>
    </header>

    <div class="flex flex-wrap items-center justify-between gap-3">
      <div role="group" aria-label="Calendar view" class="segmented-control">
        <button
          v-for="item in views"
          :key="item"
          type="button"
          class="task-secondary"
          :aria-pressed="view === item"
          @click="navigate(item)"
        >
          {{ viewLabels[item] }}
        </button>
      </div>
      <div
        role="group"
        aria-label="Calendar navigation"
        class="flex flex-wrap gap-2"
      >
        <button
          type="button"
          class="task-secondary"
          :disabled="!validAnchor(previous)"
          @click="navigate(view, previous)"
        >
          Previous
        </button>
        <button
          type="button"
          class="task-secondary"
          @click="navigate(view, today)"
        >
          Today
        </button>
        <button
          type="button"
          class="task-secondary"
          :disabled="!validAnchor(next)"
          @click="navigate(view, next)"
        >
          Next
        </button>
      </div>
    </div>

    <div
      class="context-toolbar tasks grid gap-4 sm:grid-cols-3"
      role="group"
      aria-label="Calendar filters"
    >
      <div>
        <label for="calendar-record-type">Record type</label>
        <select
          id="calendar-record-type"
          :value="filters.record_type"
          @change="changeFilter('record_type', $event)"
        >
          <option value="">All record types</option>
          <option
            v-for="(label, value) in recordTypes"
            :key="value"
            :value="value"
          >
            {{ label }}
          </option>
        </select>
      </div>
      <div>
        <label for="calendar-assignee">Assignee</label>
        <select
          id="calendar-assignee"
          :value="filters.assignee"
          aria-describedby="calendar-assignment-help"
          @change="changeFilter('assignee', $event)"
        >
          <option value="">All assignees</option>
          <option value="unassigned">Unassigned</option>
          <option
            v-if="
              filters.assignee &&
              filters.assignee !== 'unassigned' &&
              !assignees.some(
                (person) => String(person.id) === filters.assignee,
              )
            "
            :value="filters.assignee"
          >
            Staff #{{ filters.assignee }}
          </option>
          <option
            v-for="person in assignees"
            :key="person.id"
            :value="String(person.id)"
          >
            {{ person.username }}
          </option>
        </select>
        <span
          id="calendar-assignment-help"
          class="text-muted mt-1 block text-xs"
          >Milestones use their project’s assignees.</span
        >
        <span
          v-if="assigneesLoading"
          class="text-muted mt-1 block text-xs"
          role="status"
          >Loading staff choices…</span
        >
      </div>
      <div>
        <label for="calendar-status">Status</label>
        <select
          id="calendar-status"
          :value="filters.status"
          @change="changeFilter('status', $event)"
        >
          <option
            v-for="(label, value) in statusFilters"
            :key="value"
            :value="value"
          >
            {{ label }}
          </option>
        </select>
      </div>
      <div v-if="assigneeError" class="sm:col-span-3">
        <p role="alert" class="mb-2 text-sm">
          Staff choices could not be loaded.
        </p>
        <button type="button" class="task-secondary" @click="refreshAssignees">
          Retry staff choices
        </button>
      </div>
    </div>

    <section aria-labelledby="calendar-period">
      <h2 id="calendar-period" class="mb-2 text-xl font-semibold">
        {{ periodLabel }}
      </h2>
      <p
        ref="resultsStatus"
        class="sr-only focus:not-sr-only"
        role="status"
        tabindex="-1"
      >
        {{ announcement }}
      </p>
      <p v-if="loading" class="text-muted py-4">Loading calendar…</p>
      <div v-else-if="error" class="task-panel space-y-3">
        <p role="alert">{{ error }}</p>
        <button type="button" class="task-secondary" @click="retryCalendar">
          Retry calendar
        </button>
      </div>

      <p v-else-if="!entries.length" class="text-muted mb-3">
        No entries match this period and filters.
      </p>
      <div v-if="cursor" class="mb-3">
        <p v-if="moreError" class="mb-2 text-sm" role="alert">
          {{ moreError }}
        </p>
        <p v-else class="text-muted mb-2 text-sm">
          Showing {{ entries.length }} loaded entries in this period.
        </p>
        <button
          ref="loadMoreButton"
          type="button"
          class="task-secondary"
          :aria-disabled="loadingMore"
          @click="refresh(true)"
        >
          {{
            loadingMore
              ? "Loading more…"
              : moreError
                ? "Retry loading more entries"
                : "Load more entries"
          }}
        </button>
      </div>
      <template v-if="view === 'month'">
        <div
          ref="monthGrid"
          role="group"
          aria-label="Choose a date. Use the arrow keys to move between days."
          class="border-line bg-line grid grid-cols-7 gap-px overflow-hidden rounded-lg border"
        >
          <span
            v-for="weekday in weekdays"
            :key="weekday"
            aria-hidden="true"
            class="text-muted bg-subtle py-2 text-center text-xs font-medium"
            >{{ weekday }}</span
          >
          <button
            v-for="date in dates"
            :key="date"
            type="button"
            :data-day="date"
            :disabled="!validAnchor(date)"
            :tabindex="focusedDate === date ? 0 : -1"
            :aria-current="date === today ? 'date' : undefined"
            :aria-pressed="date === anchor"
            :aria-label="`${formatDay(date)}${date === today ? ', today' : ''}${grouped.has(date) ? `, ${grouped.get(date)?.length} ${cursor ? 'loaded ' : ''}${grouped.get(date)?.length === 1 ? 'entry' : 'entries'}` : ''}`"
            class="bg-card hover:bg-subtle flex min-h-11 min-w-0 flex-col items-center justify-center gap-1 text-xs focus-visible:outline-offset-[-2px] sm:min-h-16 sm:text-sm"
            :class="[
              date.slice(0, 7) !== anchor.slice(0, 7) && 'text-muted',
              date === today && 'font-bold underline underline-offset-2',
              date === anchor &&
                'bg-selected text-accent ring-accent ring-2 ring-inset',
            ]"
            @keydown="moveDay($event, date)"
            @focus="focusedDate = date"
            @click="selectDay(date)"
          >
            <span>{{ Number(date.slice(-2)) }}</span>
            <span
              v-if="grouped.has(date)"
              class="text-muted text-[0.625rem] leading-tight"
              aria-hidden="true"
              >{{ grouped.get(date)?.length }}</span
            >
          </button>
        </div>
        <section
          class="workspace-section mt-5"
          aria-labelledby="calendar-selected-day"
        >
          <h3 id="calendar-selected-day" class="mb-3 font-semibold">
            {{ selectedDay }}
          </h3>
          <CalendarEntries
            v-if="grouped.has(anchor)"
            :key="anchor"
            :entries="grouped.get(anchor) ?? []"
          />
          <p v-else-if="entries.length" class="text-muted text-sm">
            {{
              cursor
                ? "No entries loaded for this date yet."
                : "No matching entries for this date."
            }}
          </p>
        </section>
      </template>

      <div
        v-else-if="!loading && !error"
        :class="view === 'week' ? 'grid gap-3 xl:grid-cols-2' : 'space-y-3'"
      >
        <section
          v-for="date in visibleDays"
          :key="date"
          class="task-panel"
          :aria-labelledby="`calendar-day-${date}`"
        >
          <h3
            :id="`calendar-day-${date}`"
            class="mb-2 font-semibold"
            :aria-current="date === today ? 'date' : undefined"
          >
            {{ formatDay(date)
            }}<span
              v-if="date === today"
              class="text-muted ml-2 text-sm font-medium"
              >Today</span
            >
          </h3>
          <CalendarEntries
            v-if="grouped.has(date)"
            :entries="grouped.get(date) ?? []"
          />
          <p v-else class="text-muted text-sm">
            {{
              cursor
                ? "No entries loaded for this date yet."
                : "No matching entries."
            }}
          </p>
        </section>
      </div>
    </section>
  </section>
</template>
