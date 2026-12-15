<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref } from "vue";
import {
  jsonBody,
  request,
  statuses,
  TaskError,
  type RelatedTask,
  type TaskDetail,
  type TaskPage,
} from "./api";

const props = defineProps<{ task: TaskDetail; editable: boolean }>();
const emit = defineEmits<{
  updated: [task: TaskDetail];
  reload: [];
  saving: [busy: boolean];
}>();
const active = computed(
  () => !["done", "cancelled"].includes(props.task.status),
);
const canAdd = computed(() => props.editable && props.task.status === "open");
const canRemove = computed(() => props.editable && active.value);
const query = ref("");
let applied = "";
let search: AbortController | undefined;
const results = ref<TaskPage>();
const searching = ref(false);
const saving = ref(false);
const problem = ref("");
const stale = ref(false);
const heading = ref<HTMLElement>();
const resultsHeading = ref<HTMLElement>();
const searchInput = ref<HTMLInputElement>();
const candidates = computed(() =>
  (results.value?.items ?? []).filter(
    (task) =>
      task.id !== props.task.id &&
      task.status !== "cancelled" &&
      !props.task.prerequisites.some((saved) => saved.id === task.id),
  ),
);
onUnmounted(() => search?.abort());

async function find(page = 1) {
  search?.abort();
  const controller = new AbortController();
  search = controller;
  searching.value = true;
  results.value = undefined;
  problem.value = "";
  try {
    const params = new URLSearchParams({ q: applied, page: String(page) });
    const response = await request<TaskPage>("?" + params, {
      signal: controller.signal,
    });
    if (!controller.signal.aborted) results.value = response;
  } catch (error) {
    if (!controller.signal.aborted) problem.value = message(error);
  } finally {
    if (!controller.signal.aborted) searching.value = false;
  }
  await nextTick();
  if (!controller.signal.aborted) {
    (resultsHeading.value ?? searchInput.value)?.focus();
  }
}

function message(error: unknown) {
  return error instanceof Error ? error.message : "The task request failed.";
}

async function change(candidate: RelatedTask, add: boolean) {
  if (saving.value || stale.value) return;
  const ids = props.task.prerequisites
    .map((task) => task.id)
    .filter((id) => id !== candidate.id);
  if (add) ids.push(candidate.id);
  saving.value = true;
  emit("saving", true);
  problem.value = "";
  try {
    const result = await request<TaskDetail>(
      `/${props.task.id}/prerequisites`,
      jsonBody("PUT", { version: props.task.version, prerequisite_ids: ids }),
    );
    emit("updated", result);
    await nextTick();
    heading.value?.focus();
  } catch (error) {
    problem.value = message(error);
    stale.value = error instanceof TaskError && error.status === 409;
  } finally {
    saving.value = false;
    emit("saving", false);
  }
}
</script>

<template>
  <section class="task-panel space-y-3" aria-labelledby="task-prerequisites">
    <h2
      id="task-prerequisites"
      ref="heading"
      tabindex="-1"
      class="text-lg font-semibold"
    >
      Prerequisites
    </h2>
    <p v-if="task.blocked" class="text-sm">
      Complete the unsatisfied prerequisites before starting or completing this
      task. Remove a link if the prerequisite is no longer needed.
    </p>
    <p v-if="!task.prerequisites.length" class="text-muted text-sm">
      No prerequisites.
    </p>
    <ul v-else class="space-y-2">
      <li
        v-for="prerequisite in task.prerequisites"
        :key="prerequisite.id"
        class="flex flex-wrap items-center gap-2 wrap-anywhere"
      >
        <a class="task-link min-w-0" :href="'#tasks/' + prerequisite.id">{{
          prerequisite.title
        }}</a>
        <span class="text-muted text-sm">{{
          statuses[prerequisite.status]
        }}</span>
        <span v-if="prerequisite.status !== 'done'" class="text-sm font-medium"
          >Unsatisfied</span
        >
        <button
          v-if="canRemove"
          type="button"
          class="task-secondary"
          :aria-label="'Remove prerequisite ' + prerequisite.title"
          :disabled="saving || stale"
          @click="change(prerequisite, false)"
        >
          Remove
        </button>
      </li>
    </ul>
    <div v-if="problem" role="alert">
      <p>{{ problem }}</p>
      <button
        v-if="stale"
        type="button"
        class="task-secondary"
        @click="emit('reload')"
      >
        Reload task
      </button>
    </div>
    <form
      v-if="canAdd"
      class="flex flex-wrap items-end gap-2"
      aria-label="Find prerequisites"
      @submit.prevent="
        applied = query.trim();
        find();
      "
    >
      <div class="min-w-0">
        <label for="task-prerequisite-search">Find a prerequisite</label>
        <input
          id="task-prerequisite-search"
          ref="searchInput"
          v-model="query"
          type="search"
          maxlength="160"
          placeholder="Title or description"
        />
      </div>
      <button class="task-secondary" :disabled="searching || saving || stale">
        Search prerequisites
      </button>
    </form>
    <p v-if="canAdd && searching" role="status">Searching tasks…</p>
    <template v-if="canAdd && results && !searching">
      <h3
        id="task-prerequisite-results"
        ref="resultsHeading"
        tabindex="-1"
        class="text-sm font-semibold"
      >
        Prerequisite search results
      </h3>
      <p v-if="!candidates.length" class="text-muted text-sm">
        No eligible results on this page.
      </p>
      <ul v-else class="space-y-2" aria-labelledby="task-prerequisite-results">
        <li
          v-for="candidate in candidates"
          :key="candidate.id"
          class="flex flex-wrap items-center gap-2 wrap-anywhere"
        >
          <span class="min-w-0">{{ candidate.title }}</span>
          <span class="text-muted text-sm">{{
            statuses[candidate.status]
          }}</span>
          <button
            type="button"
            class="task-secondary"
            :aria-label="'Add prerequisite ' + candidate.title"
            :disabled="saving || stale"
            @click="change(candidate, true)"
          >
            Add
          </button>
        </li>
      </ul>
      <nav
        v-if="results.page > 1 || results.has_next"
        aria-label="Prerequisite result pages"
        class="flex flex-wrap gap-2"
      >
        <button
          type="button"
          class="task-secondary"
          :disabled="results.page === 1"
          @click="find(results.page - 1)"
        >
          Previous
        </button>
        <button
          type="button"
          class="task-secondary"
          :disabled="!results.has_next"
          @click="find(results.page + 1)"
        >
          Next
        </button>
      </nav>
    </template>
  </section>
</template>
