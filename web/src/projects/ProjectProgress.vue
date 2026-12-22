<script setup lang="ts">
import { projectProgress, type Work } from "./api";

defineProps<{ work: Work }>();
</script>

<template>
  <div class="min-w-0 space-y-1.5">
    <progress
      v-if="work.eligible_tasks"
      class="portfolio-progress block"
      :aria-label="`Task completion for ${work.title}`"
      :value="work.done_tasks"
      :max="work.eligible_tasks"
      :title="projectProgress(work)"
    />
    <p class="text-muted text-xs tabular-nums">{{ projectProgress(work) }}</p>
  </div>
</template>
