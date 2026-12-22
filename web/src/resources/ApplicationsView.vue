<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from "vue";
import { json, message, request, type Page } from "./api";
import PageControls from "./PageControls.vue";
import UiIcon from "../components/ui/UiIcon.vue";
import { safeHref } from "./markdown";

const props = defineProps<{ route: string }>();
const icons = {
  globe: ["◎", "Web"],
  server: ["▤", "Server"],
  folder: ["▱", "Files"],
  book: ["▥", "Documentation"],
  shield: ["◇", "Security"],
  monitor: ["▣", "Workstation"],
} as const;
type Icon = keyof typeof icons;
const symbols = {
  globe: "globe",
  server: "server",
  folder: "projects",
  book: "knowledge",
  shield: "risks",
  monitor: "monitor",
} as const;
const defaults = () => ({
  name: "",
  description: "",
  category: "",
  destination: "",
  icon: "globe" as Icon,
  display_order: 0,
  archived: false,
});
type Entry = ReturnType<typeof defaults> & { id: number; version: number };
const form = reactive(defaults());
const query = ref("");
const archived = ref(false);
const applied = ref("archived=false");
const listing = ref<Page<Entry>>();
const current = ref<Entry>();
const page = ref(1);
const heading = ref<HTMLElement>();
const alert = ref<HTMLElement>();
const loading = ref(false);
const busy = ref(false);
const error = ref("");
const id = computed(() => /^(\d+)$/.exec(props.route)?.[1]);
const grouped = computed(() => {
  const groups: { category: string; entries: Entry[] }[] = [];
  for (const entry of listing.value?.items ?? []) {
    const group = groups.at(-1);
    if (group?.category.toLowerCase() === entry.category.toLowerCase())
      group.entries.push(entry);
    else groups.push({ category: entry.category, entries: [entry] });
  }
  return groups;
});
function showError(cause: unknown) {
  error.value = message(cause);
  void nextTick(() => alert.value?.focus());
}
let generation = 0;
async function load() {
  const requestId = ++generation;
  loading.value = true;
  error.value = "";
  try {
    if (!props.route) {
      const result = await request<Page<Entry>>(
        `applications?page=${page.value}&${applied.value}`,
      );
      if (requestId === generation) listing.value = result;
    } else if (props.route === "new") {
      Object.assign(form, defaults());
    } else if (id.value) {
      const result = await request<Entry>(`applications/${id.value}`);
      if (requestId === generation) {
        current.value = result;
        Object.assign(form, result);
      }
    } else throw new Error("Application entry not found.");
  } catch (cause) {
    if (requestId === generation) showError(cause);
  } finally {
    if (requestId === generation) loading.value = false;
  }
}
watch(
  () => props.route,
  async () => {
    current.value = undefined;
    void load();
    await nextTick();
    heading.value?.focus();
  },
  { immediate: true },
);
function apply() {
  applied.value = new URLSearchParams({
    q: query.value,
    archived: String(archived.value),
  }).toString();
  page.value = 1;
  void load();
}
async function save() {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await request(
      id.value ? `applications/${id.value}` : "applications",
      json(id.value ? "PUT" : "POST", {
        ...form,
        version: current.value?.version,
      }),
    );
    archived.value = form.archived;
    applied.value = new URLSearchParams({
      q: query.value,
      archived: String(archived.value),
    }).toString();
    page.value = 1;
    window.location.hash = "applications";
  } catch (cause) {
    showError(cause);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <section class="tasks mx-auto max-w-6xl space-y-5">
    <header class="flex flex-wrap items-end justify-between gap-3">
      <div>
        <a v-if="route" class="task-link text-sm" href="#applications"
          >Back to Application Hub</a
        >
        <h1 ref="heading" tabindex="-1" class="text-3xl font-bold">
          {{
            route === "new"
              ? "Add application"
              : route
                ? "Edit application"
                : "Application Hub"
          }}
        </h1>
      </div>
      <a v-if="!route" class="task-primary" href="#applications/new"
        >Add application</a
      >
    </header>
    <p v-if="error" ref="alert" role="alert" tabindex="-1" class="task-panel">
      {{ error }}
      <button class="task-link" @click="load">
        {{ route ? "Reload and discard edits" : "Retry" }}
      </button>
    </p>
    <p v-if="loading" role="status">Loading applications…</p>
    <template v-if="!route">
      <form
        class="task-panel flex flex-wrap items-end gap-3"
        @submit.prevent="apply"
      >
        <label class="min-w-0 flex-1"
          >Search applications
          <input v-model="query" maxlength="160" type="search"
        /></label>
        <label
          >Status
          <select v-model="archived">
            <option :value="false">Active</option>
            <option :value="true">Archived</option>
          </select></label
        >
        <button class="task-secondary">Apply filters</button>
      </form>
      <p v-if="!loading && listing && !grouped.length" class="task-panel">
        No matching applications.
      </p>
      <section
        v-for="group in loading ? [] : grouped"
        :key="group.category"
        class="workspace-section space-y-3"
      >
        <h2 class="wrap-anywhere text-lg font-semibold">
          {{ group.category }}
        </h2>
        <ul class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
          <li
            v-for="entry in group.entries"
            :key="entry.id"
            class="border-line hover:bg-subtle min-w-0 rounded-lg border p-4"
          >
            <div class="flex items-start gap-3">
              <span
                aria-hidden="true"
                class="bg-subtle text-accent grid size-9 shrink-0 place-items-center rounded-md"
                ><UiIcon :name="symbols[entry.icon]"
              /></span>
              <div class="min-w-0 space-y-2">
                <h3 class="wrap-anywhere font-semibold">
                  <a
                    v-if="!entry.archived && safeHref(entry.destination)"
                    class="task-link"
                    :href="safeHref(entry.destination)"
                    target="_blank"
                    rel="noopener noreferrer"
                    >{{ entry.name }} <span aria-hidden="true">↗</span
                    ><span class="sr-only"> (opens in a new tab)</span></a
                  >
                  <span v-else>{{ entry.name }}</span>
                </h3>
                <p
                  v-if="entry.description"
                  class="text-muted wrap-anywhere text-sm"
                >
                  {{ entry.description }}
                </p>
                <a
                  :href="`#applications/${entry.id}`"
                  class="task-link text-sm"
                  :aria-label="`Edit ${entry.name}`"
                  >Edit</a
                >
              </div>
            </div>
          </li>
        </ul>
      </section>
      <PageControls
        v-if="listing"
        :page="page"
        :more="listing.more"
        @change="
          (value) => {
            page = value;
            load();
          }
        "
      />
    </template>
    <form
      v-else-if="!loading && (current || route === 'new')"
      class="task-panel grid max-w-2xl gap-4"
      @submit.prevent="save"
    >
      <label>Name <input v-model="form.name" maxlength="120" required /></label>
      <label
        >Description
        <textarea v-model="form.description" maxlength="600" rows="3" />
      </label>
      <label
        >Category <input v-model="form.category" maxlength="80" required
      /></label>
      <label
        >Destination URL
        <input
          v-model="form.destination"
          type="url"
          maxlength="2048"
          placeholder="https://intranet.example.test"
          required
      /></label>
      <div class="grid gap-3 sm:grid-cols-2">
        <label
          >Icon
          <select v-model="form.icon">
            <option v-for="(icon, key) in icons" :key="key" :value="key">
              {{ icon[0] }} {{ icon[1] }}
            </option>
          </select></label
        >
        <label
          >Display order (lowest first)
          <input
            v-model.number="form.display_order"
            type="number"
            min="0"
            max="10000"
            required
        /></label>
      </div>
      <label
        >Status
        <select v-model="form.archived">
          <option :value="false">Active</option>
          <option :value="true">Archived</option>
        </select></label
      >
      <button class="task-primary justify-self-start" :disabled="busy">
        Save application
      </button>
    </form>
  </section>
</template>
