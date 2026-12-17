<script setup lang="ts">
import { computed, ref, useId } from "vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import { dateTime } from "../tasks/api";
import { entryKinds, entryStatuses, sourceLink, type Entry } from "./api";

const props = defineProps<{ entries: Entry[] }>();
const listId = useId();
const expanded = ref(false);
const previewSize = 8;
const visible = computed(() =>
  expanded.value ? props.entries : props.entries.slice(0, previewSize),
);
</script>

<template>
  <button
    v-if="entries.length > previewSize"
    type="button"
    class="task-secondary mb-3"
    :aria-expanded="expanded"
    :aria-controls="listId"
    @click="expanded = !expanded"
  >
    {{
      expanded
        ? `Show first ${previewSize} entries`
        : `Show all ${entries.length} loaded entries for this date`
    }}
  </button>
  <ul :id="listId" class="divide-line divide-y">
    <li
      v-for="entry in visible"
      :key="entry.id"
      class="min-w-0 py-3 first:pt-0 last:pb-0"
    >
      <div class="mb-1 flex flex-wrap items-center gap-1.5">
        <StatusBadge>{{ entryKinds[entry.kind] }}</StatusBadge>
        <StatusBadge
          :variant="
            ['done', 'completed', 'resolved', 'closed'].includes(entry.status)
              ? 'success'
              : 'secondary'
          "
        >
          {{ entryStatuses[entry.status] }}
        </StatusBadge>
        <StatusBadge v-if="entry.overdue" variant="destructive"
          >Overdue</StatusBadge
        >
      </div>
      <a :href="sourceLink(entry)" class="task-link font-medium wrap-anywhere">
        {{ entry.title
        }}<span class="sr-only"> ({{ entryKinds[entry.kind] }})</span>
      </a>
      <p
        v-if="entry.starts_at && entry.ends_at"
        class="text-muted mt-1 text-sm"
      >
        {{ dateTime(entry.starts_at) }} –
        {{ dateTime(entry.ends_at) }} (Asia/Manila)
      </p>
      <p
        v-if="entry.project_title && entry.record_type !== 'project'"
        class="text-muted mt-1 text-sm wrap-anywhere"
      >
        {{ entry.project_title
        }}<template
          v-if="entry.milestone_title && entry.record_type !== 'milestone'"
        >
          / {{ entry.milestone_title }}</template
        >
      </p>
    </li>
  </ul>
</template>
