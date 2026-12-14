<script setup lang="ts">
import { cva } from "class-variance-authority";

// Local shadcn-vue Badge, with variants for development probes.
const badgeVariants = cva(
  "inline-flex items-center rounded-md px-2 py-1 text-xs font-medium",
  {
    variants: {
      variant: {
        secondary: "bg-background text-muted",
        success: "bg-teal-100 text-teal-900",
        destructive: "bg-rose-100 text-rose-900",
      },
    },
    defaultVariants: { variant: "secondary" },
  },
);

defineProps<{ variant?: "secondary" | "success" | "destructive" }>();
</script>

<template>
  <span :class="badgeVariants({ variant })"><slot /></span>
</template>
