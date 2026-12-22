<script setup lang="ts">
withDefaults(
  defineProps<{
    variant?: "primary" | "secondary" | "ghost";
    type?: "button" | "submit";
    iconOnly?: boolean;
  }>(),
  { variant: "secondary", type: "button" },
);
</script>

<template>
  <button
    :type="type"
    :class="['ui-button', `ui-button-${variant}`, iconOnly && 'ui-button-icon']"
  >
    <slot />
  </button>
</template>
