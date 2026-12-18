<script setup lang="ts">
import { ref, watch } from "vue";
import { caption, message, request, type LinkKind, type Page } from "./api";
import PageControls from "./PageControls.vue";
const props = defineProps<{ kind: LinkKind; id: string }>();
type Article = { id: number; reference: string; title: string; status: string };
const results = ref<Page<Article>>();
const error = ref("");
const page = ref(1);
const loading = ref(false);
let generation = 0;
async function load() {
  const token = ++generation;
  error.value = "";
  loading.value = true;
  try {
    const data = await request<Page<Article>>(
      `knowledge/links/${props.kind}/${props.id}?page=${page.value}`,
    );
    if (token === generation) results.value = data;
  } catch (cause) {
    if (token === generation) error.value = message(cause);
  } finally {
    if (token === generation) loading.value = false;
  }
}
watch(
  () => [props.kind, props.id],
  () => {
    page.value = 1;
    results.value = undefined;
    void load();
  },
  { immediate: true },
);
</script>
<template>
  <section
    class="task-panel mx-auto mt-6 max-w-6xl space-y-2"
    aria-label="Related knowledge articles"
  >
    <h2 class="font-semibold">Related knowledge articles</h2>
    <p v-if="loading" role="status" class="text-muted text-sm">
      Loading articles…
    </p>
    <p v-else-if="error" class="text-sm" role="alert">
      {{ error }} <button class="task-link" @click="load">Retry</button>
    </p>
    <p v-else-if="!results?.items.length" class="text-muted text-sm">
      No related articles.
    </p>
    <ul v-else class="space-y-1">
      <li v-for="item in results.items" :key="item.id">
        <a class="task-link wrap-anywhere" :href="`#knowledge/${item.id}`"
          >{{ item.reference }} · {{ item.title }}</a
        >
        <span class="text-muted text-sm">· {{ caption(item.status) }}</span>
      </li>
    </ul>
    <PageControls
      v-if="results"
      :page="page"
      :more="results.more"
      @change="
        (value) => {
          page = value;
          load();
        }
      "
    />
  </section>
</template>
