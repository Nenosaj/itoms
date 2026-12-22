<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import AppNavigation from "./components/AppNavigation.vue";
import ItomsBrand from "./components/ItomsBrand.vue";
import { navigationGroups } from "./components/navigation";
import AuthGate from "./AuthGate.vue";
import CalendarView from "./calendar/CalendarView.vue";
import StatusBadge from "./components/ui/StatusBadge.vue";
import UiButton from "./components/ui/UiButton.vue";
import UiIcon from "./components/ui/UiIcon.vue";
import UserAvatar from "./components/ui/UserAvatar.vue";
import { check } from "./probes";
import MaintenanceView from "./maintenance/MaintenanceView.vue";
import OperationsView from "./operations/OperationsView.vue";
import ProjectsView from "./projects/ProjectsView.vue";
import ReportsView from "./reports/ReportsView.vue";
import ServiceView from "./service/ServiceView.vue";
import type { Module as RecordModule } from "./service/api";
import TasksView from "./tasks/TasksView.vue";
import TicketsView from "./tickets/TicketsView.vue";
import ActivityView from "./resources/ActivityView.vue";
import ApplicationsView from "./resources/ApplicationsView.vue";
import KnowledgeBacklinks from "./resources/KnowledgeBacklinks.vue";
import KnowledgeView from "./resources/KnowledgeView.vue";
import SettingsView from "./resources/SettingsView.vue";
import type { LinkKind } from "./resources/api";

const accountRevision = ref(0);
const collapsed = ref(false);
const drawer = ref<HTMLDialogElement>();
const drawerOpen = ref(false);
const desktop = window.matchMedia("(min-width: 64rem)");

function toggleSidebar() {
  collapsed.value = !collapsed.value;
  try {
    localStorage.setItem(
      "itoms-sidebar",
      collapsed.value ? "collapsed" : "expanded",
    );
  } catch {
    // The current session can still change the sidebar.
  }
}

function openDrawer() {
  drawer.value?.showModal();
  drawerOpen.value = drawer.value?.open ?? false;
}

function closeDrawer() {
  drawer.value?.close();
}

function closeDrawerOnDesktop() {
  if (desktop.matches) closeDrawer();
}

function selectDrawerLink() {
  closeDrawer();
  void nextTick(() => main.value?.focus());
}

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
    /^#(knowledge|applications|activity|settings|reports)(?:\/|$)/.exec(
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
const activePage = computed(() =>
  showsDashboard.value
    ? "dashboard"
    : (locationHash.value.slice(1).split(/[/?]/, 1)[0] ?? "dashboard"),
);
const navigationContext = computed(() => {
  for (const group of navigationGroups) {
    const link = group.links.find(([key]) => key === activePage.value);
    if (link) return { group: group.label, label: link[1] };
  }
  return { group: "Workspace", label: "Dashboard" };
});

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
    collapsed.value = localStorage.getItem("itoms-sidebar") === "collapsed";
  } catch {
    // The browser's default color scheme remains available.
  }
  window.addEventListener("hashchange", navigate);
  desktop.addEventListener("change", closeDrawerOnDesktop);
  void refresh();
});
onUnmounted(() => {
  window.removeEventListener("hashchange", navigate);
  desktop.removeEventListener("change", closeDrawerOnDesktop);
});
</script>

<template>
  <AuthGate
    v-slot="{ profile, signOut, busy }"
    :settings="resourceModule === 'settings'"
    @account-created="accountRevision++"
  >
    <a
      class="sr-only focus:not-sr-only"
      href="#main-content"
      @click.prevent="main?.focus()"
      >Skip to main content</a
    >
    <div class="flex min-h-dvh">
      <aside
        class="border-nav-line bg-nav text-nav-ink sticky top-0 hidden h-dvh shrink-0 flex-col border-r lg:flex"
        :class="collapsed ? 'w-16' : 'w-56'"
      >
        <div
          class="flex shrink-0 items-center px-4 pt-5 pb-4"
          :class="collapsed && 'justify-center'"
        >
          <ItomsBrand :compact="collapsed" />
        </div>
        <AppNavigation :active="activePage" :collapsed="collapsed" />
        <a
          href="#settings"
          class="text-nav-ink hover:bg-nav-hover mx-3 my-3 flex min-w-0 items-center gap-2 rounded-md p-2"
          :class="collapsed && 'justify-center'"
          :aria-label="
            collapsed ? 'Account security for ' + profile.username : undefined
          "
        >
          <UserAvatar :name="profile.username" />
          <span v-if="!collapsed" class="min-w-0">
            <strong class="block truncate text-xs">{{
              profile.username
            }}</strong>
            <span class="text-muted text-[0.6875rem]">Account settings</span>
          </span>
        </a>
      </aside>

      <div class="min-w-0 flex-1">
        <div
          class="border-line bg-background flex min-h-14 flex-wrap items-center justify-between gap-x-2 gap-y-1 border-b px-4 py-1 sm:px-6 xl:px-10"
        >
          <div class="flex items-center gap-2.5">
            <UiButton
              variant="ghost"
              icon-only
              class="lg:hidden"
              aria-label="Open navigation"
              aria-controls="mobile-navigation"
              :aria-expanded="drawerOpen"
              @click="openDrawer"
            >
              <UiIcon name="menu" />
            </UiButton>
            <UiButton
              variant="ghost"
              icon-only
              class="hidden lg:inline-flex"
              :aria-label="collapsed ? 'Expand sidebar' : 'Collapse sidebar'"
              :aria-expanded="!collapsed"
              @click="toggleSidebar"
            >
              <UiIcon name="sidebar" />
            </UiButton>
            <span class="text-sm font-semibold lg:hidden">{{
              navigationContext.label
            }}</span>
            <div
              aria-label="Current workspace section"
              class="hidden items-center gap-2 text-[0.8125rem] lg:flex"
            >
              <span class="text-muted">{{ navigationContext.group }}</span>
              <UiIcon name="chevron" class="text-muted !size-3" />
              <span class="font-semibold">{{ navigationContext.label }}</span>
            </div>
          </div>
          <div
            class="flex min-w-0 flex-wrap items-center justify-end gap-x-1 gap-y-1 text-sm"
          >
            <a
              v-if="resourceModule !== 'settings'"
              class="ui-button ui-button-ghost"
              href="#settings"
            >
              <UiIcon name="settings" class="hidden sm:block" />
              Account security
            </a>
            <UiButton variant="ghost" :disabled="busy" @click="signOut">
              <UiIcon name="logout" class="hidden sm:block" />
              Sign out
            </UiButton>
          </div>
        </div>
        <dialog
          id="mobile-navigation"
          ref="drawer"
          aria-label="Navigation"
          class="bg-nav text-nav-ink m-0 h-dvh max-h-dvh w-[min(18rem,calc(100%-2.5rem))] max-w-none overflow-hidden p-0 backdrop:bg-black/45"
          @close="drawerOpen = false"
          @click.self="closeDrawer"
        >
          <div class="flex h-full flex-col">
            <div
              class="border-nav-line flex items-center justify-between border-b px-3 py-2"
            >
              <ItomsBrand />
              <UiButton
                variant="ghost"
                icon-only
                autofocus
                class="!text-nav-ink hover:!bg-nav-hover focus-visible:!outline-focus"
                aria-label="Close navigation"
                @click="closeDrawer"
                ><UiIcon name="close"
              /></UiButton>
            </div>
            <AppNavigation :active="activePage" @select="selectDrawerLink" />
          </div>
        </dialog>
        <main
          id="main-content"
          ref="main"
          tabindex="-1"
          class="app-workspace min-w-0 px-4 py-6 sm:px-6 lg:px-8 xl:px-10 xl:py-9"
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
          <ReportsView v-else-if="resourceModule === 'reports'" />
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
            <p
              class="text-muted text-xs font-semibold tracking-widest uppercase"
            >
              Foundation A / Local development
            </p>
            <h1 tabindex="-1" class="mt-3 text-3xl font-bold tracking-tight">
              Development overview
            </h1>
            <section
              class="border-line bg-card mt-8 rounded-xl border shadow-sm"
            >
              <header
                class="flex flex-wrap items-center justify-between gap-3 p-5"
              >
                <h2 class="text-lg font-semibold">Service checks</h2>
                <button
                  class="ui-button ui-button-primary"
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
                      {{
                        checking ? "Checking…" : passed ? "Passed" : "Failed"
                      }}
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
    </div>
  </AuthGate>
</template>
