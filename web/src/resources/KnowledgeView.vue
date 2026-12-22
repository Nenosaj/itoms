<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from "vue";
import MarkdownContent from "./MarkdownContent.vue";
import PageControls from "./PageControls.vue";
import {
  caption,
  json,
  linkKinds,
  manila,
  message,
  request,
  sourceHref,
  type LinkKind,
  type Page,
  type RecordLink,
} from "./api";
import { safeHref } from "./markdown";

const props = defineProps<{ route: string }>();
const types = {
  sop: "Standard Operating Procedure",
  troubleshooting: "Troubleshooting Guide",
  known_error: "Known Error",
  technical: "Technical Documentation",
  reference: "General Reference",
};
type Type = keyof typeof types;
type Summary = {
  id: number;
  reference: string;
  title: string;
  summary: string;
  article_type: Type;
  category: string;
  tags: string[];
  status: string;
  updated_at: string;
};
type Article = Summary & {
  content: string;
  references_url: string[];
  links: RecordLink[];
  version: number;
  editor: string;
  author: string;
  created_at: string;
  attachments: { id: number; filename: string }[];
};
type Revision = Pick<
  Article,
  "version" | "title" | "updated_at" | "editor" | "status"
>;
type Target = { record_id: number; reference: string; title: string };
const defaults = () => ({
  title: "",
  summary: "",
  article_type: "sop" as Type,
  category: "",
  tags: "",
  content: "",
  references: "",
  status: "draft",
  links: [] as RecordLink[],
});

const form = reactive(defaults());
const filters = reactive({ q: "", category: "", article_type: "", status: "" });
const heading = ref<HTMLElement>();
const errorNode = ref<HTMLElement>();
const items = ref<Page<Summary>>();
const revisions = ref<Page<Revision>>();
const record = ref<Article>();
const historical = ref<Article>();
const error = ref("");
const targetError = ref("");
const targetQuery = ref("");
const targetKind = ref<LinkKind>("ticket");
const targets = ref<Target[]>([]);
const busy = ref(false);
const loading = ref(false);
const preview = ref(false);
const page = ref(1);
const historyPage = ref(1);
const applied = ref("");
const file = ref<File>();
const id = computed(
  () => /^(\d+)(?:\/revisions\/\d+|\/edit)?$/.exec(props.route)?.[1],
);
const editing = computed(
  () => props.route === "new" || props.route.endsWith("/edit"),
);
const previous = computed(() => /\/revisions\/(\d+)$/.exec(props.route)?.[1]);

function showError(cause: unknown) {
  error.value = message(cause);
  void nextTick(() => errorNode.value?.focus());
}
async function load() {
  const route = props.route;
  const token = ++generation;
  loading.value = true;
  error.value = "";
  try {
    if (!route) {
      const data = await request<Page<Summary>>(
        `knowledge?page=${page.value}&${applied.value}`,
      );
      if (token === generation) items.value = data;
    } else if (route === "new") {
      Object.assign(form, defaults());
    } else if (id.value) {
      const base = `knowledge/${id.value}`;
      const [article, older, history] = await Promise.all([
        request<Article>(base),
        previous.value
          ? request<Article>(`${base}/revisions/${previous.value}`)
          : undefined,
        editing.value || previous.value
          ? undefined
          : request<Page<Revision>>(
              `${base}/revisions?page=${historyPage.value}`,
            ),
      ]);
      if (token !== generation) return;
      record.value = article;
      historical.value = older;
      revisions.value = history;
      if (editing.value)
        Object.assign(form, article, {
          tags: article.tags.join(", "),
          references: article.references_url.join("\n"),
          links: [...article.links],
        });
    } else {
      throw new Error("Article not found.");
    }
  } catch (cause) {
    if (token === generation) showError(cause);
  } finally {
    if (token === generation) loading.value = false;
  }
}
let generation = 0;
watch(
  () => props.route,
  async () => {
    record.value = undefined;
    historical.value = undefined;
    revisions.value = undefined;
    historyPage.value = 1;
    file.value = undefined;
    preview.value = false;
    targets.value = [];
    targetQuery.value = "";
    targetError.value = "";
    const pending = load();
    await nextTick();
    heading.value?.focus();
    await pending;
  },
  { immediate: true },
);

function apply() {
  applied.value = new URLSearchParams(
    Object.entries(filters).filter(([, value]) => value),
  ).toString();
  page.value = 1;
  void load();
}
async function mutate(action: () => Promise<void>) {
  if (busy.value) return;
  error.value = "";
  busy.value = true;
  try {
    await action();
  } catch (cause) {
    showError(cause);
  } finally {
    busy.value = false;
  }
}
const save = () =>
  mutate(async () => {
    const data = {
      title: form.title,
      summary: form.summary,
      article_type: form.article_type,
      category: form.category,
      tags: form.tags
        .split(",")
        .map((tag) => tag.trim())
        .filter(Boolean),
      content: form.content,
      references_url: form.references
        .split(/\r?\n/)
        .map((url) => url.trim())
        .filter(Boolean),
      status: form.status,
      links: form.links.map(({ kind, record_id }) => ({ kind, record_id })),
      version: record.value?.version,
    };
    const result = await request<Article>(
      id.value ? `knowledge/${id.value}` : "knowledge",
      json(id.value ? "PUT" : "POST", data),
    );
    window.location.hash = `knowledge/${result.id}`;
  });
const restore = () =>
  mutate(async () => {
    const result = await request<Article>(
      `knowledge/${id.value}/revisions/${previous.value}/restore`,
      json("POST", { version: record.value?.version }),
    );
    window.location.hash = `knowledge/${result.id}`;
  });
const attach = (event: SubmitEvent) => {
  const uploadForm = event.currentTarget as HTMLFormElement;
  return mutate(async () => {
    if (!file.value) return;
    await request(
      `knowledge/${id.value}/attachments?${new URLSearchParams({ name: file.value.name })}`,
      { method: "POST", body: file.value },
    );
    file.value = undefined;
    uploadForm.reset();
    await load();
  });
};
async function findTargets() {
  const kind = targetKind.value;
  const q = targetQuery.value;
  targetError.value = "";
  targets.value = [];
  try {
    const result = await request<Target[]>(
      `knowledge/targets?${new URLSearchParams({ kind, q })}`,
    );
    if (targetKind.value !== kind || targetQuery.value !== q) return;
    targets.value = result;
    if (!result.length) targetError.value = "No matching records.";
  } catch (cause) {
    targetError.value = message(cause);
  }
}
function add(target: Target) {
  if (
    !form.links.some(
      (entry) =>
        entry.kind === targetKind.value && entry.record_id === target.record_id,
    )
  )
    form.links.push({
      kind: targetKind.value,
      record_id: target.record_id,
      reference: target.reference,
    });
}
const shown = computed(() => historical.value ?? record.value);
</script>

<template>
  <section class="tasks mx-auto max-w-6xl space-y-5">
    <header class="flex flex-wrap items-end justify-between gap-3">
      <div class="min-w-0">
        <a
          v-if="route"
          class="task-link text-sm"
          :href="
            id && (editing || previous) ? `#knowledge/${id}` : '#knowledge'
          "
          >Back to
          {{ id && (editing || previous) ? "article" : "Knowledge Base" }}</a
        >
        <h1
          ref="heading"
          tabindex="-1"
          class="wrap-anywhere text-3xl font-bold"
        >
          {{
            route === "new"
              ? "New knowledge article"
              : editing
                ? "Edit article"
                : previous
                  ? `Revision ${previous}`
                  : (record?.title ?? "Knowledge Base")
          }}
        </h1>
      </div>
      <a v-if="!route" class="task-primary" href="#knowledge/new"
        >New article</a
      >
      <a
        v-else-if="record && !editing && !previous"
        class="task-primary"
        :href="`#knowledge/${record.id}/edit`"
        >Edit article</a
      >
    </header>
    <p
      v-if="error"
      ref="errorNode"
      role="alert"
      tabindex="-1"
      class="task-panel"
    >
      {{ error }}
      <button v-if="!editing" class="task-link" @click="load">Reload</button
      ><button v-else class="task-link" @click="load">
        Reload article and discard edits
      </button>
    </p>
    <p v-if="loading" role="status">Loading articles…</p>
    <template v-if="!route">
      <form
        class="task-panel grid items-end gap-3 sm:grid-cols-2 xl:grid-cols-[2fr_1fr_1fr_1fr_auto]"
        @submit.prevent="apply"
      >
        <label
          >Search
          <input
            v-model="filters.q"
            type="search"
            maxlength="160"
            placeholder="Title, reference, content or tag"
        /></label>
        <label
          >Category <input v-model="filters.category" maxlength="80"
        /></label>
        <label
          >Article type
          <select v-model="filters.article_type">
            <option value="">All types</option>
            <option v-for="(label, kind) in types" :key="kind" :value="kind">
              {{ label }}
            </option>
          </select></label
        >
        <label
          >Status
          <select v-model="filters.status">
            <option value="">Draft and published</option>
            <option
              v-for="status in ['draft', 'published', 'archived']"
              :key="status"
              :value="status"
            >
              {{ caption(status) }}
            </option>
          </select></label
        >
        <button class="task-secondary">Apply filters</button>
      </form>
      <p v-if="!loading && items && !items.items.length" class="task-panel">
        No matching articles.
      </p>
      <ul
        v-if="!loading && items?.items.length"
        class="workspace-section divide-line divide-y"
      >
        <li
          v-for="item in items.items"
          :key="item.id"
          class="space-y-1 py-3 first:pt-0 last:pb-0"
        >
          <a
            class="task-link wrap-anywhere font-semibold"
            :href="`#knowledge/${item.id}`"
            >{{ item.reference }} · {{ item.title }}</a
          >
          <p class="text-muted wrap-anywhere text-sm">
            {{ types[item.article_type] }} · {{ item.category }} ·
            {{ caption(item.status) }}
            <span v-if="item.tags.length">· {{ item.tags.join(", ") }}</span>
          </p>
          <p class="wrap-anywhere">{{ item.summary }}</p>
        </li>
      </ul>
      <PageControls
        v-if="items"
        :page="page"
        :more="items.more"
        @change="
          (value) => {
            page = value;
            load();
          }
        "
      />
    </template>
    <form
      v-else-if="editing && !loading && (record || route === 'new')"
      class="task-panel grid gap-4"
      @submit.prevent="save"
    >
      <label
        >Title <input v-model="form.title" maxlength="160" required
      /></label>
      <label
        >Summary
        <textarea v-model="form.summary" maxlength="600" rows="2" required />
      </label>
      <div class="grid gap-3 sm:grid-cols-3">
        <label
          >Type
          <select v-model="form.article_type">
            <option v-for="(label, kind) in types" :key="kind" :value="kind">
              {{ label }}
            </option>
          </select></label
        >
        <label
          >Category <input v-model="form.category" maxlength="80" required
        /></label>
        <label
          >Status
          <select v-model="form.status">
            <option
              v-for="status in ['draft', 'published', 'archived']"
              :key="status"
              :value="status"
            >
              {{ caption(status) }}
            </option>
          </select></label
        >
      </div>
      <label
        >Tags (comma separated, up to 12)
        <input v-model="form.tags" maxlength="504"
      /></label>
      <label
        >Content (Markdown)
        <textarea v-model="form.content" rows="12" maxlength="32000" required />
      </label>
      <button
        type="button"
        class="task-secondary justify-self-start"
        :aria-expanded="preview"
        @click="preview = !preview"
      >
        {{ preview ? "Hide preview" : "Preview Markdown" }}
      </button>
      <MarkdownContent
        v-if="preview"
        class="border-line rounded-md border p-3"
        :source="form.content"
      />
      <label
        >External documentation URLs (one per line, up to 8)
        <textarea v-model="form.references" rows="3" />
      </label>
      <fieldset class="border-line min-w-0 space-y-2 rounded-md border p-3">
        <legend>Linked operational records</legend>
        <ul v-if="form.links.length" class="space-y-1">
          <li
            v-for="(link, index) in form.links"
            :key="`${link.kind}/${link.record_id}`"
            class="flex flex-wrap items-center gap-2"
          >
            {{ linkKinds[link.kind] }} · {{ link.reference }}
            <button
              type="button"
              class="task-secondary"
              :aria-label="`Remove ${link.reference}`"
              @click="form.links.splice(index, 1)"
            >
              Remove
            </button>
          </li>
        </ul>
        <div class="grid items-end gap-3 sm:grid-cols-[1fr_2fr_auto]">
          <label
            >Record type
            <select
              v-model="targetKind"
              @change="
                targets = [];
                targetError = '';
              "
            >
              <option v-for="(label, key) in linkKinds" :key="key" :value="key">
                {{ label }}
              </option>
            </select></label
          >
          <label
            >Find by reference or title
            <input
              v-model="targetQuery"
              maxlength="160"
              @input="
                targets = [];
                targetError = '';
              "
              @keydown.enter.prevent="findTargets"
          /></label>
          <button
            type="button"
            class="task-secondary"
            :disabled="!targetQuery.trim()"
            @click="findTargets"
          >
            Find records
          </button>
        </div>
        <p v-if="targetError" role="status">{{ targetError }}</p>
        <ul v-if="targets.length" class="space-y-1">
          <li v-for="target in targets" :key="target.record_id">
            <button
              type="button"
              class="task-secondary wrap-anywhere text-left"
              :disabled="
                form.links.length >= 30 ||
                form.links.some(
                  (link) =>
                    link.kind === targetKind &&
                    link.record_id === target.record_id,
                )
              "
              @click="add(target)"
            >
              Add {{ target.reference }} · {{ target.title }}
            </button>
          </li>
        </ul>
      </fieldset>
      <button class="task-primary justify-self-start" :disabled="busy">
        Save article
      </button>
    </form>
    <template v-else-if="shown && !loading">
      <article class="workspace-section space-y-4">
        <p class="text-muted wrap-anywhere text-sm">
          {{ record?.reference }} · {{ types[shown.article_type] }} ·
          {{ shown.category }} · {{ caption(shown.status) }}
        </p>
        <h2 v-if="historical" class="text-xl font-semibold">
          {{ shown.title }}
        </h2>
        <p
          class="text-muted max-w-[68ch] text-base leading-relaxed wrap-anywhere"
        >
          {{ shown.summary }}
        </p>
        <MarkdownContent :source="shown.content" />
        <p v-if="shown.tags.length" class="wrap-anywhere text-sm">
          Tags · {{ shown.tags.join(", ") }}
        </p>
        <div v-if="shown.references_url.length">
          <h2 class="font-semibold">External documentation</h2>
          <ul>
            <li v-for="url in shown.references_url" :key="url">
              <a
                v-if="safeHref(url)"
                class="task-link wrap-anywhere"
                :href="safeHref(url)"
                target="_blank"
                rel="noopener noreferrer"
                >{{ url }}</a
              >
            </li>
          </ul>
        </div>
        <p class="text-muted text-sm">
          Revision {{ shown.version }} by {{ shown.editor }} ·
          {{ manila.format(new Date(shown.updated_at)) }}
        </p>
        <p v-if="!previous && record" class="text-muted text-sm">
          Created by {{ record.author }} ·
          {{ manila.format(new Date(record.created_at)) }}
        </p>
        <button
          v-if="historical && record && historical.version < record.version"
          class="task-secondary"
          :disabled="busy"
          @click="restore"
        >
          Restore content as a new revision
        </button>
      </article>
      <template v-if="!previous && record">
        <section class="task-panel space-y-3">
          <h2 class="font-semibold">Linked records</h2>
          <p v-if="!record.links.length" class="text-muted text-sm">
            No linked records.
          </p>
          <ul v-else class="flex flex-wrap gap-3">
            <li
              v-for="link in record.links"
              :key="`${link.kind}/${link.record_id}`"
            >
              <a class="task-link" :href="sourceHref(link.kind, link.record_id)"
                >{{ linkKinds[link.kind] }} · {{ link.reference }}</a
              >
            </li>
          </ul>
        </section>
        <section class="task-panel space-y-3">
          <h2 class="font-semibold">Attachments</h2>
          <p v-if="!record.attachments.length" class="text-muted text-sm">
            No attachments.
          </p>
          <ul v-else>
            <li v-for="item in record.attachments" :key="item.id">
              <a
                class="task-link wrap-anywhere"
                :href="`/api/knowledge/${record.id}/attachments/${item.id}`"
                >{{ item.filename }}</a
              >
            </li>
          </ul>
          <form
            class="grid items-end gap-2 sm:grid-cols-[1fr_auto]"
            @submit.prevent="attach"
          >
            <label
              >Add attachment
              <input
                type="file"
                accept=".pdf,.png,.jpg,.jpeg,.txt,.log,.csv"
                required
                @change="file = ($event.target as HTMLInputElement).files?.[0]"
            /></label>
            <button class="task-secondary" :disabled="busy || !file">
              Upload
            </button>
          </form>
        </section>
        <section v-if="revisions" class="workspace-section space-y-3">
          <h2 class="font-semibold">Revision history</h2>
          <ul class="activity-timeline">
            <li
              v-for="item in revisions.items"
              :key="item.version"
              class="py-3 wrap-anywhere"
            >
              <a
                class="task-link"
                :href="`#knowledge/${record.id}/revisions/${item.version}`"
                >Revision {{ item.version }} · {{ item.title }}</a
              >
              <p class="text-muted text-sm">
                {{ item.editor }} ·
                {{ manila.format(new Date(item.updated_at)) }} ·
                {{ caption(item.status) }}
              </p>
            </li>
          </ul>
          <PageControls
            :page="historyPage"
            :more="revisions.more"
            @change="
              (value) => {
                historyPage = value;
                load();
              }
            "
          />
        </section>
      </template>
    </template>
  </section>
</template>
