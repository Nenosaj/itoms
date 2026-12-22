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
import LinkedServiceRecords from "../service/LinkedServiceRecords.vue";
import {
  filtersFromHash,
  listQuery,
  updateListHash,
} from "../operations/list-filters";
import ProjectPicker from "../projects/ProjectPicker.vue";
import { membershipLabel, type Membership } from "../projects/api";
import TaskForm from "./TaskForm.vue";
import TaskPrerequisites from "./TaskPrerequisites.vue";
import MaintenanceTaskPanel from "../maintenance/MaintenanceTaskPanel.vue";
import {
  activityNames,
  dateTime,
  jsonBody,
  names,
  priorities,
  progress,
  request,
  statuses,
  TaskError,
  type Assignee,
  type Fields,
  type RelatedTask,
  type Status,
  type TaskDetail,
  type TaskPage,
} from "./api";

const props = defineProps<{ route: string; accountRevision: number }>();
const defaults = {
  q: "",
  status: "",
  priority: "",
  assignee: "",
  overdue: "",
  blocked: "",
  kind: "",
};
const filters = reactive({ ...defaults });
let applied = { ...defaults };
const page = ref<TaskPage>();
const task = ref<TaskDetail>();
const assignees = ref<Assignee[]>();
const relationshipsAvailable = ref(false);
const projectsAvailable = ref(false);
const noMembership = { project_id: null, milestone_id: null };
const filterMembership = ref<Membership>({ ...noMembership });
const appliedMembership = ref<Membership>({ ...noMembership });
const formMembership = ref<Membership>({ ...noMembership });
const editingMembership = ref(false);
const view = ref<"list" | "kanban">("list");
const loading = ref(true);
const saving = ref(false);
const savingPrerequisites = ref(false);
const editing = ref(false);
const creatingSubtask = ref(false);
const error = ref("");
const errorBlockers = ref<RelatedTask[]>([]);
const optionsError = ref("");
const notice = ref("");
const stale = ref(false);
const optionRetry = ref(0);
const taskHeading = ref<HTMLElement>();
const focusAfterSave = ref<number>();
let currentLoad: AbortController | undefined;
let hashFiltered = false;

const path = computed(() => props.route.split("?")[0]);
const isList = computed(() => path.value === "");
const creating = computed(() => path.value === "new");
const canChangeMembership = computed(
  () =>
    task.value &&
    !task.value.maintenance &&
    task.value.parent_id === null &&
    !["done", "cancelled"].includes(task.value.status) &&
    ![task.value.project?.status, task.value.milestone?.status].some(
      (status) => status === "completed" || status === "cancelled",
    ),
);
const canAddSubtask = computed(
  () =>
    task.value &&
    !task.value.maintenance &&
    task.value.parent_id === null &&
    !["done", "cancelled"].includes(task.value.status),
);
const columns = computed(() => {
  const tasks = page.value?.items ?? [];
  if (view.value === "list") return [{ key: "list", label: "", tasks }];
  return Object.entries(statuses)
    .filter(
      ([status]) =>
        !applied.status ||
        status === applied.status ||
        (applied.status === "active" &&
          status !== "done" &&
          status !== "cancelled"),
    )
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
      const options = await request<{
        assignees: Assignee[];
        task_relationships?: boolean;
        task_projects?: boolean;
      }>("/options", {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) {
        assignees.value = options.assignees;
        relationshipsAvailable.value = options.task_relationships === true;
        projectsAvailable.value = options.task_projects === true;
      }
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
  errorBlockers.value = [];
  stale.value = false;
  editing.value = false;
  editingMembership.value = false;
  creatingSubtask.value = false;
  const route = path.value;
  try {
    if (!route) {
      const query = listQuery(applied);
      query.set("page", String(number));
      for (const [key, value] of Object.entries(appliedMembership.value))
        if (value !== null) query.set(key, String(value));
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
  (route, previous) => {
    if (props.route !== String(focusAfterSave.value)) {
      focusAfterSave.value = undefined;
    }
    page.value = undefined;
    task.value = undefined;
    savingPrerequisites.value = false;
    notice.value = "";
    const query = new URLSearchParams(route.split("?")[1]);
    const requested = {
      project_id: Number(query.get("project_id")) || null,
      milestone_id: Number(query.get("milestone_id")) || null,
    };
    if (
      isList.value &&
      (route.includes("?") || previous?.includes("?") || hashFiltered)
    ) {
      hashFiltered = route.includes("?");
      applied = filtersFromHash(route, defaults);
      Object.assign(filters, applied);
      filterMembership.value = requested;
      appliedMembership.value = requested;
    }
    formMembership.value = requested;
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
  appliedMembership.value = { ...filterMembership.value };
  const query = listQuery(applied);
  for (const [key, value] of Object.entries(appliedMembership.value))
    if (value !== null) query.set(key, String(value));
  if (updateListHash("tasks", props.route, query)) return;
  page.value = undefined;
  void load();
}

function clearFilters() {
  Object.assign(filters, defaults);
  filterMembership.value = { ...noMembership };
  applyFilters();
}

async function save(fields: Fields, status: Status, reason: string | null) {
  if (saving.value) return;
  const route = props.route;
  const current = task.value;
  const parent = creatingSubtask.value ? current : undefined;
  saving.value = true;
  error.value = "";
  errorBlockers.value = [];
  notice.value = "";
  stale.value = false;
  try {
    const result =
      current && !parent
        ? await request<TaskDetail>(
            "/" + current.id,
            jsonBody("PUT", {
              ...fields,
              status,
              version: current.version,
              cancellation_reason: reason,
            }),
          )
        : await request<TaskDetail>(
            "",
            jsonBody(
              "POST",
              parent
                ? {
                    ...fields,
                    parent_id: parent.id,
                    parent_version: parent.version,
                  }
                : {
                    ...fields,
                    ...(projectsAvailable.value ? formMembership.value : {}),
                  },
            ),
          );
    if (props.route !== route) return;
    focusAfterSave.value = result.id;
    if (current && !parent) {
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
      errorBlockers.value = cause instanceof TaskError ? cause.blockedBy : [];
    }
  } finally {
    saving.value = false;
  }
}

function startMembershipEdit() {
  formMembership.value = {
    project_id: task.value?.project?.id ?? null,
    milestone_id: task.value?.milestone?.id ?? null,
  };
  error.value = "";
  errorBlockers.value = [];
  editingMembership.value = true;
}

async function saveMembership() {
  const current = task.value;
  if (saving.value || stale.value || !current) return;
  const route = props.route;
  saving.value = true;
  error.value = "";
  notice.value = "";
  try {
    const result = await request<TaskDetail>(
      `/${current.id}/membership`,
      jsonBody("PUT", {
        version: current.version,
        membership: formMembership.value,
      }),
    );
    if (props.route !== route) return;
    task.value = result;
    editingMembership.value = false;
    focusAfterSave.value = result.id;
    notice.value = "Project membership saved.";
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
        v-else-if="
          task?.allowed_statuses.length &&
          !editing &&
          !editingMembership &&
          !creatingSubtask &&
          !loading
        "
        type="button"
        class="task-secondary"
        :disabled="savingPrerequisites"
        @click="editing = true"
      >
        Edit task
      </button>
    </header>
    <p v-if="loading" class="text-muted" role="status">Loading tasks…</p>
    <div v-if="error" class="task-panel" role="alert">
      <p>{{ error }}</p>
      <ul
        v-if="errorBlockers.length"
        class="mt-2 list-inside list-disc wrap-anywhere"
      >
        <li v-for="blocker in errorBlockers" :key="blocker.id">
          <a :href="'#tasks/' + blocker.id" class="task-link">{{
            blocker.title
          }}</a>
          · {{ statuses[blocker.status] }}
        </li>
      </ul>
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
            id="task-filter-search"
            v-model="filters.q"
            type="search"
            maxlength="160"
            placeholder="Title or description"
        /></label>
        <div>
          <label for="task-filter-status">Status filter</label>
          <select id="task-filter-status" v-model="filters.status">
            <option value="active">Active statuses</option>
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
            <option value="mine">Assigned to me</option>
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
        <div v-if="relationshipsAvailable">
          <label for="task-filter-kind">Task type filter</label>
          <select id="task-filter-kind" v-model="filters.kind">
            <option value="top_level">Top-level tasks</option>
            <option value="">All task types</option>
            <option value="standalone">Top-level without subtasks</option>
            <option value="parent">Parent</option>
            <option value="subtask">Subtask</option>
          </select>
        </div>
        <div v-if="relationshipsAvailable">
          <label for="task-filter-blocked">Blocking filter</label>
          <select id="task-filter-blocked" v-model="filters.blocked">
            <option value="">Any blocking state</option>
            <option value="true">Blocked</option>
            <option value="false">Not blocked</option>
          </select>
        </div>
        <ProjectPicker
          v-if="projectsAvailable"
          v-model="filterMembership"
          prefix="task-filter-membership"
          class="sm:col-span-2"
        />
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
        <div class="segmented-control" role="group" aria-label="Task view">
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
          {{
            relationshipsAvailable
              ? "Completed top-level tasks"
              : "Completed tasks in results"
          }}:
          {{ page.completed_count }}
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
            class="min-w-0"
            :class="
              view === 'kanban'
                ? 'bg-subtle rounded-lg p-3'
                : 'workspace-section'
            "
          >
            <h2 v-if="column.label" class="mb-2 font-semibold">
              {{ column.label }}
            </h2>
            <p v-if="!column.tasks.length" class="text-muted text-sm">
              No tasks on this page.
            </p>
            <ul
              v-else
              :class="view === 'kanban' ? 'space-y-2' : 'divide-line divide-y'"
            >
              <li
                v-for="row in column.tasks"
                :key="row.id"
                class="min-w-0 space-y-2 py-3"
                :class="
                  view === 'kanban'
                    ? 'bg-card rounded-md px-3'
                    : 'task-queue-row'
                "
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
                  <StatusBadge v-if="row.parent_id" variant="secondary"
                    >Subtask</StatusBadge
                  >
                  <StatusBadge v-else-if="row.child_count" variant="secondary"
                    >Parent</StatusBadge
                  >
                  <StatusBadge v-if="row.blocked" variant="destructive"
                    >Blocked</StatusBadge
                  >
                  <span class="text-muted text-sm">{{
                    row.deadline ?? "No deadline"
                  }}</span>
                </div>
                <p v-if="row.child_count" class="text-muted text-sm">
                  {{ progress(row) }}
                </p>
                <p v-if="row.project" class="text-muted text-sm wrap-anywhere">
                  <a class="task-link" :href="'#projects/' + row.project.id"
                    >{{ row.project.reference }} · {{ row.project.title }}</a
                  ><template v-if="row.milestone">
                    · {{ row.milestone.title }}</template
                  >
                </p>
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
    >
      <ProjectPicker
        v-if="projectsAvailable"
        v-model="formMembership"
        prefix="task-create-membership"
        active-only
        :disabled="saving"
        class="sm:col-span-2"
      />
    </TaskForm>
    <template v-if="task && !loading">
      <section
        v-if="creatingSubtask && assignees"
        class="space-y-3"
        aria-labelledby="new-subtask-heading"
      >
        <h2 id="new-subtask-heading" class="text-lg font-semibold">
          New subtask
        </h2>
        <TaskForm subtask :assignees="assignees" :busy="saving" @save="save" />
        <button
          type="button"
          class="task-secondary"
          :disabled="saving"
          @click="
            creatingSubtask = false;
            taskHeading?.focus();
          "
        >
          Cancel subtask creation
        </button>
      </section>
      <template v-else-if="editing && assignees">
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
          <StatusBadge v-if="task.parent" variant="secondary"
            >Subtask</StatusBadge
          >
          <StatusBadge v-else-if="task.child_count" variant="secondary"
            >Parent</StatusBadge
          >
          <StatusBadge v-if="task.blocked" variant="destructive"
            >Blocked</StatusBadge
          >
        </div>
        <p v-if="task.parent" class="wrap-anywhere">
          Parent task ·
          <a class="task-link" :href="'#tasks/' + task.parent.id">{{
            task.parent.title
          }}</a>
        </p>
        <p v-if="task.description" class="whitespace-pre-wrap break-words">
          {{ task.description }}
        </p>
        <dl class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <dt class="text-muted text-sm">Created</dt>
            <dd class="break-words">
              {{ task.maintenance ? "Maintenance scheduler" : task.creator }} ·
              {{ dateTime(task.created_at) }}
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
      <MaintenanceTaskPanel
        v-if="task.maintenance && !editing"
        :key="task.version"
        :task="task"
        @reload="
          focusAfterSave = task.id;
          load();
        "
        @updated="
          (updated) => {
            if (task?.id === updated.id) {
              task = updated;
              focusAfterSave = updated.id;
            }
          }
        "
      />
      <LinkedServiceRecords
        v-if="!creatingSubtask && !editing"
        kind="task"
        :id="task.id"
      />
      <section
        v-if="
          projectsAvailable && !creatingSubtask && !editing && !task.maintenance
        "
        class="task-panel space-y-2"
        aria-labelledby="task-membership"
      >
        <h2 id="task-membership" class="text-lg font-semibold">
          Project membership
        </h2>
        <p v-if="task.project" class="wrap-anywhere">
          <a class="task-link" :href="'#projects/' + task.project.id"
            >{{ task.project.reference }} · {{ task.project.title }}</a
          >
          <template v-if="task.milestone">
            ·
            <a
              class="task-link"
              :href="
                '#projects/' +
                task.project.id +
                '/milestones/' +
                task.milestone.id
              "
              >{{ task.milestone.title }}</a
            >
          </template>
        </p>
        <p v-else class="text-muted">No project.</p>
        <p v-if="task.parent_id" class="text-muted text-sm">
          Membership follows the parent task.
        </p>
        <form
          v-if="editingMembership"
          class="space-y-2"
          @submit.prevent="saveMembership"
        >
          <ProjectPicker
            v-model="formMembership"
            prefix="task-edit-membership"
            active-only
            autofocus
            :disabled="saving || stale"
          />
          <div class="flex flex-wrap gap-2">
            <button class="task-primary" :disabled="saving || stale">
              Save membership
            </button>
            <button
              type="button"
              class="task-secondary"
              :disabled="saving"
              @click="
                editingMembership = false;
                error = '';
                taskHeading?.focus();
              "
            >
              Cancel membership edit
            </button>
          </div>
        </form>
        <button
          v-else-if="canChangeMembership"
          type="button"
          class="task-secondary"
          :disabled="savingPrerequisites || saving"
          @click="startMembershipEdit"
        >
          Change project membership
        </button>
      </section>
      <section
        v-if="
          !creatingSubtask &&
          (task.child_count ||
            (canAddSubtask && !editing && !editingMembership))
        "
        class="task-panel space-y-3"
        aria-labelledby="task-subtasks"
      >
        <h2 id="task-subtasks" class="text-lg font-semibold">Subtasks</h2>
        <p v-if="task.child_count">{{ progress(task) }}</p>
        <ul v-if="task.children.length" class="space-y-2">
          <li
            v-for="child in task.children"
            :key="child.id"
            class="flex flex-wrap gap-2 wrap-anywhere"
          >
            <a class="task-link min-w-0" :href="'#tasks/' + child.id">{{
              child.title
            }}</a>
            <span class="text-muted text-sm">{{ statuses[child.status] }}</span>
          </li>
        </ul>
        <p v-else class="text-muted text-sm">No subtasks.</p>
        <button
          v-if="canAddSubtask && !editing && !editingMembership"
          type="button"
          class="task-secondary"
          :disabled="!assignees || savingPrerequisites"
          @click="creatingSubtask = true"
        >
          Add subtask
        </button>
      </section>
      <TaskPrerequisites
        v-if="relationshipsAvailable && !creatingSubtask && !task.maintenance"
        :key="task.id"
        :task="task"
        :editable="!editing && !editingMembership"
        @updated="task = $event"
        @saving="savingPrerequisites = $event"
        @reload="load()"
      />
      <section
        class="task-panel space-y-3"
        aria-labelledby="task-history-heading"
      >
        <h2 id="task-history-heading" class="text-lg font-semibold">
          Task history
        </h2>
        <ol class="activity-timeline">
          <li
            v-for="activity in task.activity"
            :key="activity.id"
            class="space-y-1 py-3 break-words"
          >
            <p class="font-medium">
              {{ activityNames[activity.event] }} · {{ activity.actor }}
            </p>
            <p v-if="activity.relationship_change?.child_id" class="text-sm">
              <a
                class="task-link"
                :href="'#tasks/' + activity.relationship_change.child_id"
              >
                Subtask #{{ activity.relationship_change.child_id }}
              </a>
            </p>
            <p
              v-else-if="
                activity.relationship_change?.previous_membership &&
                activity.relationship_change.new_membership
              "
              class="text-sm wrap-anywhere"
            >
              {{
                membershipLabel(
                  activity.relationship_change.previous_membership,
                )
              }}
              →
              {{ membershipLabel(activity.relationship_change.new_membership) }}
            </p>
            <p
              v-else-if="activity.relationship_change?.after"
              class="text-sm wrap-anywhere"
            >
              Prerequisite IDs ·
              {{ activity.relationship_change.before?.join(", ") || "None" }} →
              {{ activity.relationship_change.after.join(", ") || "None" }}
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
