<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{
  entries: {
    label: string;
    accessibleLabel?: string;
    value: number;
    href?: string;
    tone?: "alert" | "calm";
  }[];
  label: string;
}>();
const maximum = computed(() =>
  Math.max(1, ...props.entries.map((entry) => entry.value)),
);
</script>

<template>
  <ul :aria-label="label" class="space-y-1.5">
    <li v-for="entry in entries" :key="entry.label">
      <component
        :is="entry.href ? 'a' : 'div'"
        :href="entry.href"
        :aria-label="entry.accessibleLabel"
        :title="`${entry.label}: ${entry.value}`"
        class="group grid grid-cols-[minmax(5rem,.8fr)_minmax(2rem,1fr)_minmax(3ch,auto)] items-center gap-3 rounded-sm py-1 text-xs"
        :class="entry.href && 'hover:text-accent'"
      >
        <span
          class="font-medium wrap-anywhere"
          :class="entry.href && 'group-hover:underline'"
          >{{ entry.label }}</span
        >
        <span
          aria-hidden="true"
          class="bg-line/65 h-2 overflow-hidden rounded-sm"
        >
          <span
            class="block h-full rounded-sm"
            :class="
              entry.tone === 'alert'
                ? 'bg-attention'
                : entry.tone === 'calm'
                  ? 'bg-chart-secondary'
                  : 'bg-action'
            "
            :style="{ width: `${(100 * entry.value) / maximum}%` }"
          />
        </span>
        <span class="text-right font-semibold tabular-nums">{{
          entry.value
        }}</span>
      </component>
    </li>
  </ul>
</template>
