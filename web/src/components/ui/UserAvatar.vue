<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{ name: string }>();
const words = computed(() =>
  props.name
    .trim()
    .split(/[\s._-]+/)
    .filter(Boolean),
);
const initials = computed(() =>
  (words.value.length > 1
    ? words.value
        .slice(0, 2)
        .map((word) => Array.from(word)[0])
        .join("")
    : Array.from(words.value[0] ?? "")
        .slice(0, 2)
        .join("")
  ).toLocaleUpperCase(),
);
</script>

<template>
  <span class="person-mark" aria-hidden="true">{{ initials }}</span>
</template>
