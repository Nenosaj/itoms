<script setup lang="ts">
import { cva } from "class-variance-authority";

const badgeVariants = cva(
  "inline-flex items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium leading-none",
  {
    variants: {
      variant: {
        secondary: "bg-subtle text-muted",
        active: "bg-selected text-accent",
        success: "bg-success-bg text-success",
        warning: "bg-warning-bg text-warning",
        destructive: "bg-danger-bg text-danger",
        reopened: "bg-reopened-bg text-reopened",
      },
    },
    defaultVariants: { variant: "secondary" },
  },
);

defineProps<{
  variant?:
    | "secondary"
    | "active"
    | "success"
    | "warning"
    | "destructive"
    | "reopened";
}>();
</script>

<template>
  <span :class="badgeVariants({ variant })">
    <span
      v-if="variant && variant !== 'secondary'"
      aria-hidden="true"
      class="size-1.5 shrink-0 rounded-full bg-current"
    />
    <slot />
  </span>
</template>
