<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{
  entries: { label: string; value: number; href?: string }[];
  label: string;
  layout?: "stacked";
}>();
const colors = [
  "var(--color-muted)",
  "var(--color-action)",
  "var(--color-warning)",
  "var(--color-reopened)",
];
const total = computed(() =>
  props.entries.reduce((sum, entry) => sum + entry.value, 0),
);
const segments = computed(() => {
  let offset = 0;
  return props.entries.map((entry, index) => {
    const start = offset;
    const length = total.value ? (100 * entry.value) / total.value : 0;
    offset += length;
    return { ...entry, start, length, color: colors[index % colors.length] };
  });
});
</script>

<template>
  <div
    :class="
      layout === 'stacked'
        ? 'space-y-3'
        : 'grid grid-cols-[minmax(4rem,6rem)_minmax(0,1fr)] items-center gap-4'
    "
  >
    <div
      v-if="layout === 'stacked' && total"
      aria-hidden="true"
      class="bg-line flex h-2 gap-px overflow-hidden rounded-full"
    >
      <span
        v-for="segment in segments.filter((item) => item.value > 0)"
        :key="segment.label"
        :style="{ flexGrow: segment.value, backgroundColor: segment.color }"
      />
    </div>
    <svg
      v-if="layout !== 'stacked'"
      viewBox="0 0 100 100"
      aria-hidden="true"
      class="w-full"
    >
      <circle
        cx="50"
        cy="50"
        r="42"
        fill="none"
        :stroke-width="8"
        stroke="var(--color-line)"
      />
      <g transform="rotate(-90 50 50)">
        <circle
          v-for="segment in segments.filter((item) => item.length > 0)"
          :key="segment.label"
          cx="50"
          cy="50"
          r="42"
          fill="none"
          :stroke-width="8"
          pathLength="100"
          :stroke="segment.color"
          :stroke-dasharray="`${Math.max(0.1, segment.length - 1)} 100`"
          :stroke-dashoffset="-segment.start"
        />
      </g>
      <text
        x="50"
        y="56"
        text-anchor="middle"
        fill="currentColor"
        class="text-xl font-semibold"
      >
        {{ total }}
      </text>
    </svg>
    <ul :aria-label="label" class="space-y-1.5">
      <li v-for="segment in segments" :key="segment.label">
        <component
          :is="segment.href ? 'a' : 'div'"
          :href="segment.href"
          class="flex items-center gap-2 rounded-sm text-xs"
          :class="segment.href && 'hover:text-accent'"
        >
          <span
            aria-hidden="true"
            class="size-2 shrink-0 rounded-sm"
            :style="{ backgroundColor: segment.color }"
          />
          <span class="flex-1 wrap-anywhere">{{ segment.label }}</span>
          <strong class="tabular-nums">{{ segment.value }}</strong>
        </component>
      </li>
    </ul>
  </div>
</template>
