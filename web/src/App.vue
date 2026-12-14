<script setup lang="ts">
import { onMounted, ref } from "vue";
import AuthGate from "./AuthGate.vue";
import StatusBadge from "./components/ui/StatusBadge.vue";
import { check } from "./probes";

const groups = {
  Overview: ["Dashboard", "My Workspace", "Calendar"],
  Operations: ["Tickets", "Problems", "Changes", "Tasks", "Projects"],
  Governance: ["Preventive Maintenance", "Findings", "Risks"],
  Resources: ["Knowledge Base", "Application Hub"],
  Administration: ["Reports & Analytics", "Activity Logs", "Settings"],
};

const checking = ref(true);
const live = ref(false);
const ready = ref(false);

async function refresh() {
  checking.value = true;
  const results = await Promise.all([check("health"), check("ready")]);
  live.value = results[0];
  ready.value = results[1];
  checking.value = false;
}

onMounted(refresh);
</script>

<template>
  <AuthGate>
    <a class="sr-only focus:not-sr-only" href="#overview">Skip to overview</a>
    <div class="flex min-h-screen flex-col md:flex-row">
      <aside
        class="flex flex-col bg-slate-950 px-6 py-5 text-slate-100 md:w-72 md:shrink-0"
      >
        <div class="flex items-center gap-3 text-lg font-bold">
          <span
            class="grid size-9 place-items-center rounded-lg bg-teal-300 text-slate-950"
            aria-hidden="true"
            >IT</span
          >
          ITOMS
        </div>
        <nav aria-label="Application" class="mt-6 text-sm">
          <a
            href="#overview"
            aria-current="page"
            class="block rounded-md bg-teal-300/15 px-3 py-2 font-medium text-teal-200"
            >Development overview</a
          >
          <details class="mt-4 md:hidden">
            <summary class="cursor-pointer py-2">Planned modules</summary>
            <ul class="space-y-2 pl-3 text-slate-300">
              <li v-for="item in Object.values(groups).flat()" :key="item">
                {{ item }}
              </li>
            </ul>
          </details>
          <div class="hidden md:block">
            <section v-for="(items, group) in groups" :key="group" class="mt-5">
              <h2
                class="mb-1 flex justify-between text-xs font-semibold tracking-wide text-slate-400"
              >
                {{ group }} <span class="font-normal">Planned</span>
              </h2>
              <ul class="text-slate-300">
                <li v-for="item in items" :key="item" class="py-1">
                  {{ item }}
                </li>
              </ul>
            </section>
          </div>
        </nav>
      </aside>
      <main id="overview" tabindex="-1" class="flex-1 p-5 md:p-10 lg:p-14">
        <div class="mx-auto max-w-4xl">
          <p class="text-muted text-xs font-semibold tracking-widest uppercase">
            Foundation A / Local development
          </p>
          <h1 class="mt-3 text-3xl font-bold tracking-tight">
            Development overview
          </h1>
          <p class="text-muted mt-2">All business modules are planned.</p>
          <section class="border-line bg-card mt-8 rounded-xl border shadow-sm">
            <header
              class="flex flex-wrap items-center justify-between gap-3 p-5"
            >
              <h2 class="text-lg font-semibold">Service checks</h2>
              <button
                class="rounded-md bg-teal-800 px-4 py-2 text-sm font-medium text-white hover:bg-teal-900 disabled:opacity-60"
                :disabled="checking"
                @click="refresh"
              >
                {{ checking ? "Checking…" : "Check again" }}
              </button>
            </header>
            <dl aria-live="polite">
              <div
                v-for="(passed, label) in {
                  'API health': live,
                  'Database readiness': ready,
                }"
                :key="label"
                class="border-line flex flex-wrap items-center justify-between gap-2 border-t p-5 text-sm"
              >
                <dt>{{ label }}</dt>
                <dd>
                  <StatusBadge
                    :variant="
                      checking
                        ? 'secondary'
                        : passed
                          ? 'success'
                          : 'destructive'
                    "
                  >
                    {{ checking ? "Checking…" : passed ? "Passed" : "Failed" }}
                  </StatusBadge>
                </dd>
              </div>
            </dl>
          </section>
          <p v-if="!checking && !live" class="text-muted mt-4 text-sm">
            Check the local API before troubleshooting database readiness.
          </p>
          <p v-else-if="!checking && !ready" class="text-muted mt-4 text-sm">
            Check the development database and local credentials, then retry.
          </p>
        </div>
      </main>
    </div>
  </AuthGate>
</template>
