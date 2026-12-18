<script setup lang="ts">
defineProps<{ page: number; more: boolean }>();
defineEmits<{ change: [page: number] }>();
</script>
<template>
  <nav
    v-if="page > 1 || more"
    aria-label="Result pages"
    class="flex flex-wrap items-center gap-3"
  >
    <button
      class="task-secondary"
      :disabled="page === 1"
      @click="$emit('change', page - 1)"
    >
      Previous
    </button>
    <span aria-live="polite">Page {{ page }}</span>
    <button
      class="task-secondary"
      :disabled="!more || page >= 400"
      @click="$emit('change', page + 1)"
    >
      Next
    </button>
  </nav>
</template>
