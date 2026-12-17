<script setup lang="ts">
import { ref, watch } from "vue";
import {
  labels,
  relatedHref,
  serviceRequest,
  type Kind,
  type Related,
} from "./api";

const props = defineProps<{ kind: Kind; id: number }>();
const items = ref<Related[]>([]);
const loading = ref(true);
const failed = ref(false);
const retry = ref(0);
watch(
  [() => props.kind, () => props.id, retry],
  async ([kind, id], _, cleanup) => {
    const controller = new AbortController();
    cleanup(() => controller.abort());
    items.value = [];
    failed.value = false;
    loading.value = true;
    try {
      const result = await serviceRequest<{ items: Related[] }>(
        `service-links/${kind}/${id}`,
        { signal: controller.signal },
      );
      if (!controller.signal.aborted) items.value = result.items;
    } catch {
      if (!controller.signal.aborted) failed.value = true;
    } finally {
      if (!controller.signal.aborted) loading.value = false;
    }
  },
  { immediate: true },
);
</script>

<template>
  <section class="task-panel space-y-2" aria-label="Service management links">
    <h2 class="font-semibold">Related Problems and Changes</h2>
    <p v-if="loading" role="status">Loading related records…</p>
    <template v-else-if="failed">
      <p role="alert">Related records could not be loaded.</p>
      <button type="button" class="task-secondary" @click="retry++">
        Retry links
      </button>
    </template>
    <p v-else-if="!items.length" class="text-muted text-sm">
      No linked service records.
    </p>
    <ul v-else class="space-y-1">
      <li v-for="row in items" :key="`${row.kind}:${row.id}`">
        <a :href="relatedHref(row)" class="task-link wrap-anywhere"
          >{{ row.reference ?? labels[row.kind] }} · {{ row.title }}</a
        >
      </li>
    </ul>
  </section>
</template>
