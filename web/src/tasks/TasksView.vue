<script setup lang="ts">
import {
  computed,
  onUnmounted,
  reactive,
  ref,
  watch,
  watchPostEffect,
} from "vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import TaskForm from "./TaskForm.vue";
import {
  activityNames,
  dateTime,
  jsonBody,
  names,
  priorities,
  request,
  statuses,
  TaskError,
  type Assignee,
  type Fields,
  type Status,
  type TaskDetail,
  type TaskPage,
} from "./api";

const props = defineProps<{ route: string; accountRevision: number }>();
const defaults = { q: "", status: "", priority: "", assignee: "", overdue: "" };
const filters = reactive({ ...defaults });
let applied = { ...defaults };
const page = ref<TaskPage>();
const task = ref<TaskDetail>();
const assignees = ref<Assignee[]>();
const view = ref<"list" | "kanban">("list");
const loading = ref(true);
const saving = ref(false);
const editing = ref(false);
const error = ref("");
const optionsError = ref("");
const notice = ref("");
const stale = ref(false);
const optionRetry = ref(0);
const taskHeading = ref<HTMLElement>();
const focusAfterSave = ref<number>();
let currentLoad: AbortController | undefined;

const isList = computed(() => props.route === "");
const creating = computed(() => props.route === "new");
const columns = computed(() => {
  const tasks = page.value?.items ?? [];
  if (view.value === "list") return [{ key: "list", label: "", tasks }];
  return Object.entries(statuses)
    .filter(([status]) => !applied.status || status === applied.status)
    .map(([key, label]) => ({
      key,
      label,
      tasks: tasks.filter((row) => row.status === key),
    }));
});

function describe(cause: unknown) {
  return cause instanceof Error ? cause.message : "The task request failed.";
}

watch(
  [() => props.accountRevision, optionRetry],
  async (_, __, cleanup) => {
    const controller = new AbortController();
    cleanup(() => controller.abort());
    optionsError.value = "";
    try {
      const options = await request<{ assignees: Assignee[] }>("/options", {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) assignees.value = options.assignees;
    } catch (cause) {
      if (!controller.signal.aborted) optionsError.value = describe(cause);
    }
  },
  { immediate: true },
);

async function load(number = 1) {
  currentLoad?.abort();
  const controller = new AbortController();
  currentLoad = controller;
  loading.value = true;
  error.value = "";
  stale.value = false;
  editing.value = false;
  const route = props.route;
  try {
    if (!route) {
      const query = new URLSearchParams({ page: String(number) });
      for (const [key, value] of Object.entries(applied))
        if (value.trim()) query.set(key, value.trim());
      const result = await request<TaskPage>("?" + query, {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) page.value = result;
    } else if (route !== "new") {
      if (!/^\d+$/.test(route)) throw new Error("Task not found.");
      const result = await request<TaskDetail>("/" + route, {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) task.value = result;
    }
  } catch (cause) {
    if (!controller.signal.aborted) error.value = describe(cause);
  } finally {
    if (!controller.signal.aborted) loading.value = false;
  }
}

watch(
  () => props.route,
  () => {
    if (props.route !== String(focusAfterSave.value)) {
      focusAfterSave.value = undefined;
    }
    page.value = undefined;
    task.value = undefined;
    notice.value = "";
    void load();
  },
  { immediate: true },
);
watchPostEffect(() => {
  const heading = taskHeading.value;
  if (
    heading &&
    focusAfterSave.value !== undefined &&
    task.value?.id === focusAfterSave.value &&
    props.route === String(focusAfterSave.value) &&
    !loading.value &&
    !editing.value
  ) {
    focusAfterSave.value = undefined;
    heading.focus();
  }
});
onUnmounted(() => currentLoad?.abort());

function applyFilters() {
  applied = { ...filters };
  page.value = undefined;
  void load();
}

function clearFilters() {
  Object.assign(filters, defaults);
  applyFilters();
}

async function save(fields: Fields, status: Status, reason: string | null) {
  if (saving.value) return;
  const route = props.route;
  const current = task.value;
  saving.value = true;
  error.value = "";
  notice.value = "";
  stale.value = false;
  try {
    const result = current
      ? await request<TaskDetail>(
          "/" + current.id,
          jsonBody("PUT", {
            ...fields,
            status,
            version: current.version,
            cancellation_reason: reason,
          }),
        )
      : await request<TaskDetail>("", jsonBody("POST", fields));
    if (props.route !== route) return;
    focusAfterSave.value = result.id;
    if (current) {
      task.value = result;
      editing.value = false;
      notice.value = "Task updated.";
    } else {
      window.location.hash = "tasks/" + result.id;
    }
  } catch (cause) {
    if (props.route === route) {
      error.value = describe(cause);
      stale.value = cause instanceof TaskError && cause.status === 409;
    }
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div class="tasks mx-auto max-w-6xl space-y-5">
    <header class="flex flex-wrap items-end justify-between gap-4">
      <div class="min-w-0">
        <a v-if="!isList" href="#tasks" class="task-link mb-2 inline-block"
          >Back to tasks</a
        >
        <p v-if="task" class="text-muted text-sm">Task #{{ task.id }}</p>
        <h1
          ref="taskHeading"
          tabindex="-1"
          class="text-3xl font-bold break-words"
        >
          {{
            isList
              ? "Tasks"
              : creating
                ? "New task"
                : (task?.title ?? "Task details")
          }}
        </h1>
      </div>
      <a v-if="isList" href="#tasks/new" class="task-primary">New task</a>
      <button
        v-else-if="task?.allowed_statuses.length && !editing && !loading"
        type="button"
        class="task-secondary"
        @click="editing = true"
      >
        Edit task
      </button>
    </header>
    <p v-if="loading" class="text-muted" role="status">Loading tasks…</p>
    <div v-if="error" class="task-panel" role="alert">
      <p>{{ error }}</p>
      <button
        v-if="stale || (!task && !creating)"
        class="task-secondary mt-2"
        type="button"
        @click="load(page?.page)"
      >
        Reload tasks
      </button>
    </div>
    <div v-if="optionsError" role="alert" class="task-panel">
      <p>Could not load assignees. {{ optionsError }}</p>
      <button class="task-secondary mt-2" type="button" @click="optionRetry++">
        Retry assignees
      </button>
    </div>
    <p v-if="notice" class="text-muted" role="status">{{ notice }}</p>

    <template v-if="isList">
      <form
        class="task-panel grid gap-3 sm:grid-cols-2 xl:grid-cols-3"
        aria-label="Task filters"
        @submit.prevent="applyFilters"
      >
        <label
          >Search tasks
          <input
            v-model="filters.q"
            type="search"
            maxlength="160"
            placeholder="Title or description"
        /></label>
        <div>
          <label for="task-filter-status">Status filter</label>
          <select id="task-filter-status" v-model="filters.status">
            <option value="">All statuses</option>
            <option
              v-for="(caption, value) in statuses"
              :key="value"
              :value="value"
            >
              {{ caption }}
            </option>
          </select>
        </div>
        <div>
          <label for="task-filter-priority">Priority filter</label>
          <select id="task-filter-priority" v-model="filters.priority">
            <option value="">All priorities</option>
            <option
              v-for="(caption, value) in priorities"
              :key="value"
              :value="value"
            >
              {{ caption }}
            </option>
          </select>
        </div>
        <div>
          <label for="task-filter-assignee">Assignee filter</label>
          <select id="task-filter-assignee" v-model="filters.assignee">
            <option value="">All tasks</option>
            <option value="unassigned">Unassigned</option>
            <option
              v-for="person in assignees"
              :key="person.id"
              :value="String(person.id)"
            >
              {{ person.username }}
            </option>
          </select>
        </div>
        <div>
          <label for="task-filter-deadline">Deadline filter</label>
          <select id="task-filter-deadline" v-model="filters.overdue">
            <option value="">Any deadline state</option>
            <option value="true">Overdue</option>
            <option value="false">Not overdue</option>
          </select>
        </div>
        <div class="flex flex-wrap items-end gap-2">
          <button class="task-primary" :disabled="loading">
            Apply task filters
          </button>
          <button
            type="button"
            class="task-secondary"
            :disabled="loading"
            @click="clearFilters"
          >
            Clear
          </button>
        </div>
      </form>
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex gap-2" role="group" aria-label="Task view">
          <button
            type="button"
            class="task-secondary"
            :aria-pressed="view === 'list'"
            @click="view = 'list'"
          >
            List
          </button>
          <button
            type="button"
            class="task-secondary"
            :aria-pressed="view === 'kanban'"
            @click="view = 'kanban'"
          >
            Kanban
          </button>
        </div>
        <p v-if="page && !loading" class="text-muted text-sm">
          Completed tasks in results: {{ page.completed_count }}
        </p>
      </div>
      <section v-if="page && !loading" aria-label="Task results">
        <p v-if="!page.items.length" class="task-panel text-muted">
          No tasks match these filters.
        </p>
        <div
          v-else
          :class="
            view === 'kanban'
              ? 'grid items-start gap-3 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-5'
              : ''
          "
        >
          <section
            v-for="column in columns"
            :key="column.key"
            class="task-panel min-w-0"
          >
            <h2 v-if="column.label" class="mb-2 font-semibold">
              {{ column.label }}
            </h2>
            <p v-if="!column.tasks.length" class="text-muted text-sm">
              No tasks on this page.
            </p>
            <ul v-else class="divide-line divide-y">
              <li
                v-for="row in column.tasks"
                :key="row.id"
                class="min-w-0 space-y-2 py-3 first:pt-1 last:pb-1"
              >
                <a
                  :href="'#tasks/' + row.id"
                  class="task-link font-semibold break-words"
                  >{{ row.title }}</a
                >
                <p class="text-muted text-sm break-all">
                  {{ names(row.assignees) }}
                </p>
                <div class="flex flex-wrap items-center gap-2">
                  <StatusBadge
                    :variant="row.status === 'done' ? 'success' : 'secondary'"
                    >{{ statuses[row.status] }}</StatusBadge
                  >
                  <StatusBadge
                    :variant="
                      row.priority === 'urgent' ? 'destructive' : 'secondary'
                    "
                    >{{ priorities[row.priority] }}</StatusBadge
                  >
                  <StatusBadge v-if="row.overdue" variant="destructive"
                    >Overdue</StatusBadge
                  >
                  <span class="text-muted text-sm">{{
                    row.deadline ?? "No deadline"
                  }}</span>
                </div>
              </li>
            </ul>
          </section>
        </div>
        <nav
          v-if="page.items.length || page.page > 1"
          aria-label="Task pages"
          class="mt-4 flex flex-wrap items-center gap-3"
        >
          <button
            type="button"
            class="task-secondary"
            :disabled="page.page === 1"
            @click="load(page.page - 1)"
          >
            Previous
          </button>
          <span>Page {{ page.page }}</span>
          <button
            type="button"
            class="task-secondary"
            :disabled="!page.has_next"
            @click="load(page.page + 1)"
          >
            Next
          </button>
        </nav>
      </section>
    </template>

    <TaskForm
      v-if="creating && assignees"
      :assignees="assignees"
      :busy="saving"
      @save="save"
    />
    <template v-if="task && !loading">
      <template v-if="editing && assignees">
        <TaskForm
          :key="task.version"
          :task="task"
          :assignees="assignees"
          :busy="saving"
          @save="save"
        />
        <button
          type="button"
          class="task-secondary"
          :disabled="saving"
          @click="editing = false"
        >
          Cancel editing
        </button>
      </template>
      <section v-else class="task-panel space-y-3" aria-label="Task details">
        <div class="flex flex-wrap gap-2">
          <StatusBadge
            :variant="task.status === 'done' ? 'success' : 'secondary'"
            >{{ statuses[task.status] }}</StatusBadge
          >
          <StatusBadge
            :variant="task.priority === 'urgent' ? 'destructive' : 'secondary'"
            >{{ priorities[task.priority] }}</StatusBadge
          >
          <StatusBadge v-if="task.overdue" variant="destructive"
            >Overdue</StatusBadge
          >
        </div>
        <p v-if="task.description" class="whitespace-pre-wrap break-words">
          {{ task.description }}
        </p>
        <dl class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <dt class="text-muted text-sm">Created</dt>
            <dd class="break-words">
              {{ task.creator }} · {{ dateTime(task.created_at) }}
            </dd>
          </div>
          <div>
            <dt class="text-muted text-sm">Assignees</dt>
            <dd class="break-all">{{ names(task.assignees) }}</dd>
          </div>
          <div>
            <dt class="text-muted text-sm">Deadline (Asia/Manila)</dt>
            <dd>{{ task.deadline || "No deadline" }}</dd>
          </div>
          <div v-if="task.completed_at">
            <dt class="text-muted text-sm">Completed</dt>
            <dd class="break-words">
              {{ task.completer }} · {{ dateTime(task.completed_at) }}
            </dd>
          </div>
          <div v-if="task.cancellation_reason" class="sm:col-span-2">
            <dt class="text-muted text-sm">Cancellation reason</dt>
            <dd class="whitespace-pre-wrap wrap-anywhere">
              {{ task.cancellation_reason }}
            </dd>
          </div>
        </dl>
      </section>
      <section
        class="task-panel space-y-3"
        aria-labelledby="task-history-heading"
      >
        <h2 id="task-history-heading" class="text-lg font-semibold">
          Task history
        </h2>
        <ol class="divide-line divide-y">
          <li
            v-for="activity in task.activity"
            :key="activity.id"
            class="space-y-1 py-3 break-words"
          >
            <p class="font-medium">
              {{ activityNames[activity.event] }} · {{ activity.actor }}
            </p>
            <p class="text-muted text-sm">
              {{ dateTime(activity.occurred_at) }} ·
              <template
                v-if="
                  activity.previous_status &&
                  activity.previous_status !== activity.snapshot.status
                "
              >
                {{ statuses[activity.previous_status] }} →
              </template>
              {{ statuses[activity.snapshot.status] }}
            </p>
            <details>
              <summary class="cursor-pointer text-sm">
                Record at this point
              </summary>
              <dl
                class="mt-2 grid grid-cols-1 gap-2 text-sm wrap-anywhere sm:grid-cols-2"
              >
                <div>
                  <dt class="text-muted">Title</dt>
                  <dd>{{ activity.snapshot.title }}</dd>
                </div>
                <div>
                  <dt class="text-muted">Priority</dt>
                  <dd>{{ priorities[activity.snapshot.priority] }}</dd>
                </div>
                <div>
                  <dt class="text-muted">Assignees</dt>
                  <dd>
                    {{ names(activity.snapshot.assignees) }}
                  </dd>
                </div>
                <div>
                  <dt class="text-muted">Deadline</dt>
                  <dd>{{ activity.snapshot.deadline || "No deadline" }}</dd>
                </div>
                <div
                  v-if="activity.snapshot.cancellation_reason"
                  class="sm:col-span-2"
                >
                  <dt class="text-muted">Cancellation reason</dt>
                  <dd class="whitespace-pre-wrap">
                    {{ activity.snapshot.cancellation_reason }}
                  </dd>
                </div>
                <div v-if="activity.snapshot.description" class="sm:col-span-2">
                  <dt class="text-muted">Description</dt>
                  <dd class="whitespace-pre-wrap">
                    {{ activity.snapshot.description }}
                  </dd>
                </div>
              </dl>
            </details>
          </li>
        </ol>
      </section>
    </template>
  </div>
</template>
