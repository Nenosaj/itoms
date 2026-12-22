<template>
  <header class="flex flex-wrap items-end justify-between gap-3 pb-2">
    <div class="min-w-0 space-y-1">
      <slot />
    </div>
    <div v-if="$slots.actions" class="flex flex-wrap items-center gap-2">
      <slot name="actions" />
    </div>
  </header>
</template>
