<script setup lang="ts">
import PageHeader from "../components/ui/PageHeader.vue";
import UiIcon from "../components/ui/UiIcon.vue";
import ProjectProgress from "./ProjectProgress.vue";
import { computed, nextTick, onUnmounted, reactive, ref, watch } from "vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import LinkedServiceRecords from "../service/LinkedServiceRecords.vue";
import {
  filtersFromHash,
  listQuery,
  updateListHash,
} from "../operations/list-filters";
import {
  dateTime,
  jsonBody,
  names,
  priorities,
  request,
  type Assignee,
} from "../tasks/api";
import ProjectForm from "./ProjectForm.vue";
import {
  membershipLabel,
  projectEvents,
  ProjectError,
  projectProgress,
  projectRequest,
  projectStatuses,
  type MilestoneDetail,
  type ProjectDetail,
  type ProjectPage,
} from "./api";

const props = defineProps<{ route: string; accountRevision: number }>();
const isList = computed(() => !props.route.split("?")[0]);
const defaults = { q: "", status: "", priority: "", assignee: "", overdue: "" };
const filters = reactive({ ...defaults });
let applied = { ...defaults };
const page = ref<ProjectPage>();
const project = ref<ProjectDetail>();
const milestone = ref<MilestoneDetail>();
const assignees = ref<Assignee[]>([]);
const optionsError = ref("");
const retryOptions = ref(0);
const heading = ref<HTMLElement>();
const loading = ref(true);
const saving = ref(false);
const editing = ref(false);
const stale = ref(false);
const error = ref("");
const notice = ref("");
let pending: AbortController | undefined;
let hashFiltered = false;
let focusAfterNavigation = false;

const projectId = computed(
  () => props.route.match(/^(\d+)(?:$|\/milestones\/(?:\d+|new)$)/)?.[1],
);
const milestoneId = computed(
  () => props.route.match(/\/milestones\/(\d+)$/)?.[1],
);
const newProject = computed(() => props.route === "new");
const newMilestone = computed(() =>
  Boolean(projectId.value && props.route.endsWith("/milestones/new")),
);
const selected = computed(() =>
  milestoneId.value ? milestone.value : project.value,
);
const isMilestone = computed(() =>
  Boolean(milestoneId.value || newMilestone.value),
);
const canAddMilestone = computed(
  () =>
    project.value && !["completed", "cancelled"].includes(project.value.status),
);

function describe(error: unknown) {
  return error instanceof Error ? error.message : "The project request failed.";
}

watch(
  [() => props.accountRevision, retryOptions],
  async (_, __, cleanup) => {
    const controller = new AbortController();
    cleanup(() => controller.abort());
    optionsError.value = "";
    try {
      const result = await request<{ assignees: Assignee[] }>("/options", {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) assignees.value = result.assignees;
    } catch (cause) {
      if (!controller.signal.aborted) optionsError.value = describe(cause);
    }
  },
  { immediate: true },
);

async function load(number = 1) {
  pending?.abort();
  const controller = new AbortController();
  pending = controller;
  const init = { signal: controller.signal };
  error.value = "";
  stale.value = false;
  editing.value = false;
  loading.value = true;
  const id = projectId.value;
  const nested = milestoneId.value;
  try {
    if (isList.value) {
      const params = listQuery(applied);
      params.set("page", String(number));
      const result = await projectRequest<ProjectPage>("?" + params, init);
      if (!controller.signal.aborted) page.value = result;
    } else if (id) {
      const [result, child] = await Promise.all([
        projectRequest<ProjectDetail>("/" + id, init),
        nested
          ? projectRequest<MilestoneDetail>(`/${id}/milestones/${nested}`, init)
          : undefined,
      ]);
      if (!controller.signal.aborted) {
        project.value = result;
        milestone.value = child;
      }
    } else if (!newProject.value) {
      throw new Error("Project not found.");
    }
  } catch (cause) {
    if (!controller.signal.aborted) error.value = describe(cause);
  } finally {
    if (!controller.signal.aborted) {
      loading.value = false;
      if (focusAfterNavigation) {
        focusAfterNavigation = false;
        await nextTick();
        heading.value?.focus();
      }
    }
  }
}
watch(
  () => props.route,
  (route) => {
    page.value = undefined;
    project.value = undefined;
    milestone.value = undefined;
    notice.value = "";
    if (isList.value && (route.includes("?") || hashFiltered)) {
      hashFiltered = route.includes("?");
      applied = filtersFromHash(route, defaults);
      Object.assign(filters, applied);
    }
    void load();
  },
  { immediate: true },
);
onUnmounted(() => pending?.abort());

function apply() {
  applied = { ...filters };
  if (updateListHash("projects", props.route, listQuery(applied))) return;
  void load();
}

function cancel() {
  if (newProject.value) window.location.hash = "projects";
  else if (newMilestone.value)
    window.location.hash = "projects/" + projectId.value;
  else {
    editing.value = false;
    error.value = "";
    heading.value?.focus();
  }
}

async function save(fields: object) {
  if (saving.value || stale.value) return;
  saving.value = true;
  error.value = "";
  const route = props.route;
  const id = projectId.value;
  const nested = milestoneId.value;
  try {
    if (newProject.value || newMilestone.value) {
      const result = await projectRequest<ProjectDetail | MilestoneDetail>(
        id ? `/${id}/milestones` : "",
        jsonBody("POST", fields),
      );
      if (props.route !== route) return;
      focusAfterNavigation = true;
      window.location.hash = id
        ? `projects/${id}/milestones/${result.id}`
        : "projects/" + result.id;
    } else {
      if (nested) {
        const result = await projectRequest<MilestoneDetail>(
          `/${id}/milestones/${nested}`,
          jsonBody("PUT", fields),
        );
        if (props.route !== route) return;
        milestone.value = result;
      } else {
        const result = await projectRequest<ProjectDetail>(
          "/" + id,
          jsonBody("PUT", fields),
        );
        if (props.route !== route) return;
        project.value = result;
      }
      editing.value = false;
      notice.value = "Changes saved.";
      await nextTick();
      heading.value?.focus();
    }
  } catch (cause) {
    if (props.route === route) {
      error.value = describe(cause);
      stale.value = cause instanceof ProjectError && cause.status === 409;
    }
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div class="tasks pilot-page">
    <PageHeader>
      <div class="min-w-0">
        <a
          v-if="!isList"
          class="ui-link wrap-anywhere"
          :href="isMilestone ? '#projects/' + projectId : '#projects'"
          >{{ isMilestone ? (project?.title ?? "Project") : "Projects" }}</a
        >
        <div class="flex items-center gap-3">
          <span class="workspace-module-icon"><UiIcon name="projects" /></span>
          <h1
            ref="heading"
            tabindex="-1"
            class="text-2xl font-semibold wrap-anywhere"
          >
            {{
              newProject
                ? "New project"
                : newMilestone
                  ? "New milestone"
                  : (selected?.title ?? "Projects")
            }}
          </h1>
        </div>
        <p v-if="project && !isMilestone" class="text-muted">
          {{ project.reference }}
        </p>
      </div>
      <template
        v-if="
          isList ||
          (!loading &&
            !editing &&
            !newMilestone &&
            selected?.allowed_statuses.length)
        "
        #actions
      >
        <a
          v-if="isList"
          class="ui-button ui-button-primary"
          href="#projects/new"
          ><UiIcon name="plus" />New project</a
        >
        <button
          v-else-if="
            !loading &&
            !editing &&
            !newMilestone &&
            selected?.allowed_statuses.length
          "
          type="button"
          class="ui-button ui-button-secondary"
          @click="editing = true"
        >
          {{
            selected.status === "completed"
              ? isMilestone
                ? "Reopen milestone"
                : "Reopen project"
              : isMilestone
                ? "Edit milestone"
                : "Edit project"
          }}
        </button>
      </template>
    </PageHeader>
    <p v-if="loading" role="status" class="workspace-message">
      <UiIcon name="clock" />Loading projects…
    </p>
    <p v-if="notice" role="status">{{ notice }}</p>
    <div v-if="error" class="workspace-message workspace-error" role="alert">
      <p>{{ error }}</p>
      <button
        v-if="stale || !editing"
        type="button"
        class="ui-button ui-button-secondary"
        @click="load(page?.page ?? 1)"
      >
        Reload
      </button>
    </div>
    <div v-if="optionsError && (isList || editing || newProject)" role="alert">
      {{ optionsError }}
      <button
        type="button"
        class="ui-button ui-button-secondary"
        @click="retryOptions++"
      >
        Retry assignees
      </button>
    </div>
    <template v-if="isList">
      <form
        class="ui-panel queue-toolbar grid items-end gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-[minmax(0,1.3fr)_repeat(4,minmax(0,1fr))]"
        aria-label="Project filters"
        @submit.prevent="apply"
      >
        <label for="project-search"
          >Search projects
          <input
            id="project-search"
            v-model="filters.q"
            type="search"
            maxlength="160"
            placeholder="Reference, title or description"
          />
        </label>
        <div>
          <label for="project-status-filter">Status</label>
          <select id="project-status-filter" v-model="filters.status">
            <option value="active">Active statuses</option>
            <option value="">All statuses</option>
            <option
              v-for="(label, key) in projectStatuses"
              :key="key"
              :value="key"
            >
              {{ label }}
            </option>
          </select>
        </div>
        <div>
          <label for="project-priority-filter">Priority</label>
          <select id="project-priority-filter" v-model="filters.priority">
            <option value="">All priorities</option>
            <option v-for="(label, key) in priorities" :key="key" :value="key">
              {{ label }}
            </option>
          </select>
        </div>
        <div>
          <label for="project-assignee-filter">Assignee</label>
          <select id="project-assignee-filter" v-model="filters.assignee">
            <option value="mine">Assigned to me</option>
            <option value="">All assignees</option>
            <option value="unassigned">Unassigned</option>
            <option
              v-for="user in assignees"
              :key="user.id"
              :value="String(user.id)"
            >
              {{ user.username }}
            </option>
          </select>
        </div>
        <div>
          <label for="project-overdue-filter">Overdue</label>
          <select id="project-overdue-filter" v-model="filters.overdue">
            <option value="">Any deadline state</option>
            <option value="true">Overdue</option>
            <option value="false">Not overdue</option>
          </select>
        </div>
        <div
          class="border-line col-span-full flex flex-wrap justify-end gap-2 border-t pt-2.5"
        >
          <button class="ui-button ui-button-primary" :disabled="loading">
            Apply project filters
          </button>
          <button
            type="button"
            class="ui-button ui-button-secondary"
            @click="
              Object.assign(filters, defaults);
              apply();
            "
          >
            Clear
          </button>
        </div>
      </form>
      <section
        v-if="page && !loading && !error"
        class="record-surface"
        aria-label="Project results"
      >
        <header class="workspace-band flex items-center justify-between gap-2">
          <h2 class="flex items-center gap-2 text-sm font-semibold">
            <UiIcon name="projects" class="text-accent" /> Project portfolio
          </h2>
          <span v-if="page.items.length" class="text-muted text-xs tabular-nums"
            >{{ page.items.length }} on this page</span
          >
        </header>
        <p v-if="!page.items.length" class="workspace-message border-0">
          <UiIcon name="inbox" /> No projects match these filters.
        </p>
        <template v-else>
          <div
            aria-hidden="true"
            class="portfolio-row bg-subtle text-muted hidden py-2 text-xs font-semibold md:grid"
          >
            <span>Project</span><span>Status</span><span>Task progress</span
            ><span>Owner / Deadline</span>
          </div>
          <ul class="divide-line divide-y">
            <li v-for="item in page.items" :key="item.id" class="portfolio-row">
              <div class="flex min-w-0 items-start gap-2.5">
                <span class="workspace-module-icon !size-8"
                  ><UiIcon name="projects"
                /></span>
                <div class="min-w-0">
                  <a
                    :href="'#projects/' + item.id"
                    class="ui-link block text-sm font-semibold wrap-anywhere"
                    ><span class="mr-1.5 text-xs tabular-nums">{{
                      item.reference
                    }}</span
                    >{{ item.title }}</a
                  >
                  <p class="text-muted mt-0.5 text-xs tabular-nums">
                    {{ priorities[item.priority] }}
                  </p>
                </div>
              </div>
              <div class="flex flex-wrap gap-1.5">
                <StatusBadge
                  :variant="
                    item.status === 'completed'
                      ? 'success'
                      : item.status === 'on_hold'
                        ? 'warning'
                        : item.status === 'in_progress'
                          ? 'active'
                          : 'secondary'
                  "
                  >{{ projectStatuses[item.status] }}</StatusBadge
                >
                <StatusBadge v-if="item.overdue" variant="destructive"
                  >Overdue</StatusBadge
                >
              </div>
              <ProjectProgress :work="item" />
              <p class="text-xs wrap-anywhere">
                <strong class="font-medium">{{ names(item.assignees) }}</strong
                ><span class="text-muted mt-0.5 block tabular-nums">{{
                  item.deadline ?? "No deadline"
                }}</span>
              </p>
            </li>
          </ul>
        </template>
        <nav
          v-if="page.page > 1 || page.has_next"
          aria-label="Project pages"
          class="border-line flex justify-end gap-2 border-t px-4 py-2"
        >
          <button
            class="ui-button ui-button-secondary"
            type="button"
            :disabled="page.page === 1"
            @click="load(page.page - 1)"
          >
            Previous
          </button>
          <button
            class="ui-button ui-button-secondary"
            type="button"
            :disabled="!page.has_next"
            @click="load(page.page + 1)"
          >
            Next
          </button>
        </nav>
      </section>
    </template>
    <ProjectForm
      v-else-if="
        !loading &&
        (newProject || (newMilestone && project) || (editing && selected))
      "
      :key="route + ':' + selected?.version"
      :item="editing ? selected : undefined"
      :milestone="isMilestone"
      :assignees="assignees"
      :busy="saving || stale || (!isMilestone && Boolean(optionsError))"
      @save="save"
      @cancel="cancel"
    />
    <template v-else-if="selected && project && !loading">
      <LinkedServiceRecords
        v-if="!isMilestone"
        kind="project"
        :id="project.id"
      />
      <section
        class="ui-panel space-y-4"
        :aria-label="isMilestone ? 'Milestone details' : 'Project details'"
      >
        <div class="flex flex-wrap gap-2">
          <StatusBadge variant="secondary">{{
            projectStatuses[selected.status]
          }}</StatusBadge>
          <StatusBadge v-if="selected.overdue" variant="destructive"
            >Overdue</StatusBadge
          >
        </div>
        <p
          v-if="selected.description"
          class="whitespace-pre-wrap wrap-anywhere"
        >
          {{ selected.description }}
        </p>
        <dl class="grid gap-3 sm:grid-cols-2">
          <div>
            <dt>Progress</dt>
            <dd><ProjectProgress :work="selected" /></dd>
          </div>
          <div>
            <dt>Deadline</dt>
            <dd>{{ selected.deadline ?? "No deadline" }}</dd>
          </div>
          <template v-if="!isMilestone">
            <div>
              <dt>Priority</dt>
              <dd>{{ priorities[project.priority] }}</dd>
            </div>
            <div>
              <dt>Start date</dt>
              <dd>{{ project.start_date ?? "No start date" }}</dd>
            </div>
            <div>
              <dt>Assigned staff</dt>
              <dd class="wrap-anywhere">{{ names(project.assignees) }}</dd>
            </div>
          </template>
          <div v-if="selected.completed_at">
            <dt>Completed</dt>
            <dd>
              {{ selected.completer }} · {{ dateTime(selected.completed_at) }}
            </dd>
          </div>
          <div v-if="selected.cancellation_reason">
            <dt>Cancellation reason</dt>
            <dd class="wrap-anywhere">{{ selected.cancellation_reason }}</dd>
          </div>
        </dl>
        <div class="flex flex-wrap gap-3">
          <a
            class="ui-link"
            :href="
              '#tasks?project_id=' +
              project.id +
              (milestone ? '&milestone_id=' + milestone.id : '')
            "
            >View tasks</a
          >
          <a
            v-if="
              canAddMilestone &&
              !['completed', 'cancelled'].includes(selected.status)
            "
            class="ui-link"
            :href="
              '#tasks/new?project_id=' +
              project.id +
              (milestone ? '&milestone_id=' + milestone.id : '')
            "
            >New task</a
          >
        </div>
      </section>
      <section
        v-if="!isMilestone"
        class="ui-panel space-y-3"
        aria-labelledby="project-milestones"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <h2 id="project-milestones" class="text-lg font-semibold">
            Milestones
          </h2>
          <a
            v-if="canAddMilestone"
            class="ui-button ui-button-secondary"
            :href="'#projects/' + project.id + '/milestones/new'"
            >New milestone</a
          >
        </div>
        <p v-if="!project.milestones.length" class="text-muted">
          No milestones.
        </p>
        <ul v-else class="space-y-2">
          <li
            v-for="item in project.milestones"
            :key="item.id"
            class="flex flex-wrap items-center gap-2 wrap-anywhere"
          >
            <a
              :href="'#projects/' + project.id + '/milestones/' + item.id"
              class="ui-link min-w-0"
              >{{ item.title }}</a
            >
            <StatusBadge variant="secondary">{{
              projectStatuses[item.status]
            }}</StatusBadge>
            <StatusBadge v-if="item.overdue" variant="destructive"
              >Overdue</StatusBadge
            >
            <span class="text-muted text-sm">{{ projectProgress(item) }}</span>
          </li>
        </ul>
      </section>
      <section
        class="workspace-section space-y-2"
        aria-labelledby="project-history"
      >
        <h2 id="project-history" class="text-lg font-semibold">
          Activity history
        </h2>
        <p v-if="!selected.activity.length" class="text-muted">No activity.</p>
        <ol v-else class="space-y-2">
          <li
            v-for="event in selected.activity"
            :key="event.id"
            class="wrap-anywhere"
          >
            <p>
              {{ projectEvents[event.event] }} · {{ event.actor }} ·
              {{ dateTime(event.occurred_at) }}
            </p>
            <p
              v-if="
                event.details.previous_membership &&
                event.details.new_membership
              "
              class="text-muted text-sm"
            >
              <a class="ui-link" :href="'#tasks/' + event.details.task_id"
                >Task #{{ event.details.task_id }}</a
              >
              · {{ membershipLabel(event.details.previous_membership) }} →
              {{ membershipLabel(event.details.new_membership) }}
            </p>
            <details v-if="event.details.snapshot" class="text-sm">
              <summary>Record at this event</summary>
              <p>
                {{ event.details.snapshot.title }} ·
                {{ projectStatuses[event.details.snapshot.status] }}
              </p>
              <p>Deadline {{ event.details.snapshot.deadline ?? "not set" }}</p>
              <p v-if="event.details.snapshot.priority">
                Priority {{ priorities[event.details.snapshot.priority] }}
              </p>
              <p v-if="event.details.snapshot.start_date">
                Start {{ event.details.snapshot.start_date }}
              </p>
              <p v-if="event.details.snapshot.assignees">
                {{ names(event.details.snapshot.assignees) }}
              </p>
              <p v-if="event.details.snapshot.cancellation_reason">
                {{ event.details.snapshot.cancellation_reason }}
              </p>
              <p class="whitespace-pre-wrap">
                {{ event.details.snapshot.description }}
              </p>
            </details>
          </li>
        </ol>
      </section>
    </template>
  </div>
</template>
