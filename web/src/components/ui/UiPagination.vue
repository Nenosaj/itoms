<script setup lang="ts">
import UiButton from "./UiButton.vue";

defineProps<{
  label: string;
  page: number;
  hasNext: boolean;
  busy?: boolean;
}>();
defineEmits<{ change: [page: number] }>();
</script>

<template>
  <nav
    :aria-label="label"
    class="flex flex-wrap items-center justify-end gap-2"
  >
    <span aria-live="polite" class="text-muted mr-2 text-sm tabular-nums"
      >Page {{ page }}</span
    >
    <UiButton :disabled="busy || page <= 1" @click="$emit('change', page - 1)"
      >Previous</UiButton
    >
    <UiButton :disabled="busy || !hasNext" @click="$emit('change', page + 1)"
      >Next</UiButton
    >
  </nav>
</template>
