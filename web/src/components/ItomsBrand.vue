<script setup lang="ts">
defineProps<{ compact?: boolean }>();
</script>

<template>
  <div class="flex items-center gap-2.5" aria-label="ITOMS">
    <svg
      aria-hidden="true"
      viewBox="0 0 36 36"
      class="size-9 shrink-0"
      fill="none"
    >
      <rect x="1" y="1" width="34" height="34" rx="8" class="fill-brand" />
      <path
        d="M7 18h6l3.7-8 4.1 16 3.4-8H29"
        class="stroke-brand-mark"
        stroke-width="2.3"
        stroke-linecap="round"
      />
    </svg>
    <span
      v-if="!compact"
      aria-hidden="true"
      class="flex flex-col leading-tight"
    >
      <strong class="text-lg font-bold tracking-tight">ITOMS</strong>
      <span class="text-nav-muted text-[0.69rem]">IT Operations</span>
    </span>
  </div>
</template>
