<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import AuthGate from "./AuthGate.vue";
import CalendarView from "./calendar/CalendarView.vue";
import StatusBadge from "./components/ui/StatusBadge.vue";
import { check } from "./probes";
import MaintenanceView from "./maintenance/MaintenanceView.vue";
import OperationsView from "./operations/OperationsView.vue";
import ProjectsView from "./projects/ProjectsView.vue";
import ServiceView from "./service/ServiceView.vue";
import { caption, type Module as RecordModule } from "./service/api";
import TasksView from "./tasks/TasksView.vue";
import TicketsView from "./tickets/TicketsView.vue";
import ActivityView from "./resources/ActivityView.vue";
import ApplicationsView from "./resources/ApplicationsView.vue";
import KnowledgeBacklinks from "./resources/KnowledgeBacklinks.vue";
import KnowledgeView from "./resources/KnowledgeView.vue";
import SettingsView from "./resources/SettingsView.vue";
import type { LinkKind } from "./resources/api";

const accountRevision = ref(0);
const groups = {
  Resources: { knowledge: "Knowledge Base", applications: "Application Hub" },
  Administration: { activity: "Activity Logs", settings: "Settings" },
};

const checking = ref(true);
const live = ref(false);
const ready = ref(false);
const locationHash = ref(window.location.hash);
const main = ref<HTMLElement>();
const showsTickets = computed(() =>
  /^#tickets(?:[/?]|$)/.test(locationHash.value),
);
const ticketRoute = computed(() =>
  locationHash.value.replace(/^#tickets\/?/, ""),
);
const showsTasks = computed(() => /^#tasks(?:[/?]|$)/.test(locationHash.value));
const taskRoute = computed(() => locationHash.value.replace(/^#tasks\/?/, ""));
const showsProjects = computed(() =>
  /^#projects(?:[/?]|$)/.test(locationHash.value),
);
const projectRoute = computed(() =>
  locationHash.value.replace(/^#projects\/?/, ""),
);
const showsCalendar = computed(() =>
  /^#calendar(?:\?|$)/.test(locationHash.value),
);
const calendarRoute = computed(() =>
  locationHash.value.slice("#calendar".length),
);
const showsOverview = computed(() => locationHash.value === "#overview");
const showsWorkspace = computed(() => locationHash.value === "#workspace");
const showsMaintenance = computed(() =>
  /^#maintenance(?:[/?]|$)/.test(locationHash.value),
);
const maintenanceRoute = computed(() =>
  locationHash.value.replace(/^#maintenance\/?/, ""),
);
const serviceModule = computed(
  () =>
    /^#(problems|changes|findings|risks)(?:[/?]|$)/.exec(
      locationHash.value,
    )?.[1] as RecordModule | undefined,
);
const serviceRoute = computed(() =>
  locationHash.value.replace(/^#(?:problems|changes|findings|risks)\/?/, ""),
);
const resourceModule = computed(
  () =>
    /^#(knowledge|applications|activity|settings)(?:\/|$)/.exec(
      locationHash.value,
    )?.[1],
);
const resourceRoute = computed(() =>
  locationHash.value.replace(/^#[^/]+\/?/, ""),
);
const knowledgeTarget = computed(() => {
  const match =
    /^#(tickets|tasks|projects|problems|changes|findings|risks)\/(\d+)$/.exec(
      locationHash.value,
    );
  if (match) return { kind: match[1].slice(0, -1) as LinkKind, id: match[2] };
  const maintenance = /^#maintenance\/(schedules|templates)\/(\d+)$/.exec(
    locationHash.value,
  );
  if (maintenance)
    return {
      kind: `maintenance_${maintenance[1].slice(0, -1)}` as LinkKind,
      id: maintenance[2],
    };
  return undefined;
});
const showsDashboard = computed(
  () =>
    !showsWorkspace.value &&
    !showsOverview.value &&
    !showsTickets.value &&
    !showsTasks.value &&
    !showsProjects.value &&
    !showsCalendar.value &&
    !showsMaintenance.value &&
    !resourceModule.value &&
    !serviceModule.value,
);

function navigate() {
  const fromOperations = showsDashboard.value || showsWorkspace.value;
  const destination = window.location.hash;
  locationHash.value = destination;
  if (
    fromOperations &&
    (showsTickets.value ||
      showsTasks.value ||
      showsProjects.value ||
      showsOverview.value ||
      resourceModule.value)
  ) {
    void nextTick(() => {
      if (locationHash.value === destination)
        main.value?.querySelector<HTMLElement>("h1")?.focus();
    });
  }
}

async function refresh() {
  checking.value = true;
  const results = await Promise.all([check("health"), check("ready")]);
  live.value = results[0];
  ready.value = results[1];
  checking.value = false;
}

onMounted(() => {
  try {
    const theme = localStorage.getItem("itoms-theme");
    if (theme === "light" || theme === "dark")
      document.documentElement.style.colorScheme = theme;
  } catch {
    // The browser's default color scheme remains available.
  }
  window.addEventListener("hashchange", navigate);
  void refresh();
});
onUnmounted(() => window.removeEventListener("hashchange", navigate));
</script>

<template>
  <AuthGate
    v-slot="{ profile }"
    :settings="resourceModule === 'settings'"
    @account-created="accountRevision++"
  >
    <a
      class="sr-only focus:not-sr-only"
      href="#main-content"
      @click.prevent="main?.focus()"
      >Skip to main content</a
    >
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
            href="#dashboard"
            :aria-current="showsDashboard ? 'page' : undefined"
            class="block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsDashboard && 'bg-teal-300/15 text-teal-200'"
            >Dashboard</a
          >
          <a
            href="#workspace"
            :aria-current="showsWorkspace ? 'page' : undefined"
            class="mt-1 block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsWorkspace && 'bg-teal-300/15 text-teal-200'"
            >My Workspace</a
          >
          <a
            href="#overview"
            :aria-current="showsOverview ? 'page' : undefined"
            class="block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsOverview && 'bg-teal-300/15 text-teal-200'"
            >Development overview</a
          >
          <a
            href="#calendar"
            :aria-current="showsCalendar ? 'page' : undefined"
            class="mt-1 block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsCalendar && 'bg-teal-300/15 text-teal-200'"
            >Calendar</a
          >
          <a
            href="#tickets"
            :aria-current="showsTickets ? 'page' : undefined"
            class="mt-1 block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsTickets && 'bg-teal-300/15 text-teal-200'"
            >Tickets</a
          >
          <a
            href="#tasks"
            :aria-current="showsTasks ? 'page' : undefined"
            class="mt-1 block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsTasks && 'bg-teal-300/15 text-teal-200'"
            >Tasks</a
          >
          <a
            href="#projects"
            :aria-current="showsProjects ? 'page' : undefined"
            class="mt-1 block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsProjects && 'bg-teal-300/15 text-teal-200'"
            >Projects</a
          >
          <a
            v-for="name in [
              'problems',
              'changes',
              'findings',
              'risks',
            ] as const"
            :key="name"
            :href="`#${name}`"
            :aria-current="serviceModule === name ? 'page' : undefined"
            class="mt-1 block rounded-md px-3 py-2 font-medium capitalize hover:bg-slate-800"
            :class="serviceModule === name && 'bg-teal-300/15 text-teal-200'"
            >{{ caption(name) }}</a
          >
          <a
            href="#maintenance"
            :aria-current="showsMaintenance ? 'page' : undefined"
            class="mt-1 block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
            :class="showsMaintenance && 'bg-teal-300/15 text-teal-200'"
            >Preventive Maintenance</a
          >
          <div>
            <section v-for="(items, group) in groups" :key="group" class="mt-5">
              <h2
                class="mb-1 flex justify-between text-xs font-semibold tracking-wide text-slate-400"
              >
                {{ group }}
              </h2>
              <ul class="text-slate-300">
                <li v-for="(label, key) in items" :key="key">
                  <a
                    :href="`#${key}`"
                    :aria-current="resourceModule === key ? 'page' : undefined"
                    class="mt-1 block rounded-md px-3 py-2 font-medium hover:bg-slate-800"
                    :class="
                      resourceModule === key && 'bg-teal-300/15 text-teal-200'
                    "
                    >{{ label }}</a
                  >
                </li>
              </ul>
              <p
                v-if="group === 'Administration'"
                class="px-3 py-2 text-slate-400"
              >
                Reports &amp; Analytics · Planned
              </p>
            </section>
          </div>
        </nav>
      </aside>
      <main
        id="main-content"
        ref="main"
        tabindex="-1"
        class="min-w-0 flex-1 p-5 md:p-10 lg:p-14"
      >
        <TicketsView
          v-if="showsTickets"
          :route="ticketRoute"
          :account-revision="accountRevision"
        />
        <TasksView
          v-else-if="showsTasks"
          :route="taskRoute"
          :account-revision="accountRevision"
        />
        <ProjectsView
          v-else-if="showsProjects"
          :route="projectRoute"
          :account-revision="accountRevision"
        />
        <CalendarView
          v-else-if="showsCalendar"
          :route="calendarRoute"
          :account-revision="accountRevision"
        />
        <ServiceView
          v-else-if="serviceModule"
          :key="serviceModule"
          :module="serviceModule"
          :route="serviceRoute"
          :account-revision="accountRevision"
        />
        <MaintenanceView
          v-else-if="showsMaintenance"
          :route="maintenanceRoute"
          :account-revision="accountRevision"
        />
        <KnowledgeView
          v-else-if="resourceModule === 'knowledge'"
          :route="resourceRoute"
        />
        <ApplicationsView
          v-else-if="resourceModule === 'applications'"
          :route="resourceRoute"
        />
        <ActivityView
          v-else-if="resourceModule === 'activity'"
          :route="resourceRoute"
          :admin="profile.role === 'admin'"
        />
        <SettingsView
          v-else-if="resourceModule === 'settings'"
          :username="profile.username"
          :admin="profile.role === 'admin'"
          :account-revision="accountRevision"
        />
        <OperationsView
          v-else-if="showsDashboard || showsWorkspace"
          :key="showsWorkspace ? 'workspace' : 'dashboard'"
          :personal="showsWorkspace"
        />
        <div v-else class="mx-auto max-w-4xl">
          <p class="text-muted text-xs font-semibold tracking-widest uppercase">
            Foundation A / Local development
          </p>
          <h1 tabindex="-1" class="mt-3 text-3xl font-bold tracking-tight">
            Development overview
          </h1>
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
        <KnowledgeBacklinks
          v-if="knowledgeTarget"
          :kind="knowledgeTarget.kind"
          :id="knowledgeTarget.id"
        />
      </main>
    </div>
  </AuthGate>
</template>
