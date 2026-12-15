<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import {
  projectRequest,
  type Membership,
  type ProjectDetail,
  type ProjectPage,
} from "./api";

const props = defineProps<{
  prefix: string;
  activeOnly?: boolean;
  disabled?: boolean;
  autofocus?: boolean;
}>();
const value = defineModel<Membership>({ required: true });
const pendingSearch = ref("");
const query = ref({ q: "", page: 1, retry: 0 });
const rows = ref<ProjectPage>();
const selected = ref<ProjectDetail>();
const searchError = ref("");
const detailError = ref("");
const loading = ref(false);
const detailRetry = ref(0);
const searchInput = ref<HTMLInputElement>();
onMounted(() => {
  if (props.autofocus) searchInput.value?.focus();
});

watch(
  query,
  async (search, _, cleanup) => {
    const controller = new AbortController();
    cleanup(() => controller.abort());
    rows.value = undefined;
    loading.value = true;
    searchError.value = "";
    try {
      const params = new URLSearchParams({
        q: search.q,
        page: String(search.page),
      });
      if (props.activeOnly) params.set("active", "true");
      const result = await projectRequest<ProjectPage>("?" + params, {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) rows.value = result;
    } catch (error) {
      if (!controller.signal.aborted)
        searchError.value = String((error as Error).message);
    } finally {
      if (!controller.signal.aborted) loading.value = false;
    }
  },
  { immediate: true },
);

watch(
  [() => value.value.project_id, detailRetry],
  async ([id], _, cleanup) => {
    selected.value = undefined;
    detailError.value = "";
    if (!id) return;
    const controller = new AbortController();
    cleanup(() => controller.abort());
    try {
      const project = await projectRequest<ProjectDetail>("/" + id, {
        signal: controller.signal,
      });
      if (!controller.signal.aborted) selected.value = project;
    } catch (error) {
      if (!controller.signal.aborted)
        detailError.value = (error as Error).message;
    }
  },
  { immediate: true },
);

const options = computed(() =>
  (rows.value?.items ?? []).filter((row) => row.id !== value.value.project_id),
);
const milestones = computed(() =>
  (selected.value?.milestones ?? []).filter(
    (milestone) =>
      !props.activeOnly ||
      !["completed", "cancelled"].includes(milestone.status),
  ),
);

function pickProject(event: Event) {
  const id = Number((event.target as HTMLSelectElement).value);
  if (id !== value.value.project_id)
    value.value = { project_id: id || null, milestone_id: null };
}

function pickMilestone(event: Event) {
  const id = Number((event.target as HTMLSelectElement).value);
  value.value = { ...value.value, milestone_id: id || null };
}

function searchProjects() {
  query.value = {
    q: pendingSearch.value.trim(),
    page: 1,
    retry: query.value.retry + 1,
  };
}

function pageProjects(page: number) {
  query.value = { ...query.value, page };
  searchInput.value?.focus();
}
</script>

<template>
  <fieldset :disabled="disabled" class="min-w-0 space-y-2">
    <legend class="text-sm font-medium">Project and milestone</legend>
    <div class="flex flex-wrap items-end gap-2">
      <label :for="prefix + '-project-search'" class="min-w-0">
        Find project
        <input
          :id="prefix + '-project-search'"
          ref="searchInput"
          v-model="pendingSearch"
          type="search"
          maxlength="160"
          @keydown.enter.prevent="searchProjects"
        />
      </label>
      <button class="task-secondary" type="button" @click="searchProjects">
        Search projects
      </button>
    </div>
    <p v-if="loading" role="status">Loading projects…</p>
    <p v-if="searchError" role="alert">{{ searchError }}</p>
    <p
      v-if="rows && !options.length && !value.project_id"
      class="text-muted text-sm"
    >
      No matching projects.
    </p>
    <div class="grid gap-2 sm:grid-cols-2">
      <div class="min-w-0">
        <label :for="prefix + '-project'">Project</label>
        <select
          :id="prefix + '-project'"
          :value="value.project_id ?? ''"
          @change="pickProject"
        >
          <option value="">
            {{ activeOnly ? "No project" : "Any project" }}
          </option>
          <option v-if="value.project_id" :value="value.project_id">
            {{ selected?.reference ?? "Project #" + value.project_id }}
            {{ selected?.title }}
          </option>
          <option v-for="row in options" :key="row.id" :value="row.id">
            {{ row.reference }} · {{ row.title }}
          </option>
        </select>
      </div>
      <div v-if="value.project_id" class="min-w-0">
        <label :for="prefix + '-milestone'">Milestone</label>
        <select
          :id="prefix + '-milestone'"
          :value="value.milestone_id ?? ''"
          :disabled="!selected"
          @change="pickMilestone"
        >
          <option value="">
            {{ activeOnly ? "No milestone" : "Any milestone" }}
          </option>
          <option
            v-if="
              value.milestone_id &&
              !milestones.some((row) => row.id === value.milestone_id)
            "
            :value="value.milestone_id"
          >
            Milestone #{{ value.milestone_id }}
          </option>
          <option v-for="row in milestones" :key="row.id" :value="row.id">
            {{ row.title }}
          </option>
        </select>
      </div>
    </div>
    <div v-if="detailError" role="alert">
      {{ detailError }}
      <button type="button" class="task-secondary" @click="detailRetry++">
        Reload project
      </button>
    </div>
    <nav
      v-if="rows && (rows.page > 1 || rows.has_next)"
      aria-label="Project search pages"
      class="flex gap-2"
    >
      <button
        type="button"
        class="task-secondary"
        :disabled="rows.page === 1"
        @click="pageProjects(rows.page - 1)"
      >
        Previous projects
      </button>
      <button
        type="button"
        class="task-secondary"
        :disabled="!rows.has_next"
        @click="pageProjects(rows.page + 1)"
      >
        Next projects
      </button>
    </nav>
  </fieldset>
</template>
