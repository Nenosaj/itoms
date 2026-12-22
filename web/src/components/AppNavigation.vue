<script setup lang="ts">
import UiIcon from "./ui/UiIcon.vue";

import { navigationGroups } from "./navigation";

defineProps<{ active: string; collapsed?: boolean }>();
defineEmits<{ select: [] }>();
</script>

<template>
  <nav
    aria-label="Application"
    class="min-h-0 flex-1 space-y-3.5 overflow-y-auto px-3 py-2"
  >
    <section
      v-for="group in navigationGroups"
      :key="group.label"
      :aria-label="group.label"
    >
      <h2
        v-if="!collapsed"
        class="text-nav-muted mb-1 px-2 text-[0.6875rem] font-semibold"
      >
        {{ group.label }}
      </h2>
      <ul class="space-y-0.5">
        <li v-for="[key, label] in group.links" :key="key">
          <a
            :href="`#${key}`"
            :aria-current="active === key ? 'page' : undefined"
            :aria-label="collapsed ? label : undefined"
            :title="collapsed ? label : undefined"
            class="text-nav-muted hover:bg-nav-hover hover:text-nav-ink aria-[current=page]:bg-nav-active aria-[current=page]:text-accent flex min-h-8 items-center gap-2.5 rounded-md px-2 text-xs font-medium aria-[current=page]:font-semibold focus-visible:outline-focus"
            :class="collapsed && 'justify-center'"
            @click="$emit('select')"
          >
            <UiIcon :name="key" class="size-[0.9375rem] shrink-0" />
            <span v-if="!collapsed">{{ label }}</span>
          </a>
        </li>
      </ul>
    </section>
  </nav>
</template>
