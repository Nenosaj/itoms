<script setup lang="ts">
import { computed, nextTick, onUnmounted, reactive, ref, watch } from "vue";
import PageHeader from "../components/ui/PageHeader.vue";
import UiIcon from "../components/ui/UiIcon.vue";
import UiPagination from "../components/ui/UiPagination.vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import UserAvatar from "../components/ui/UserAvatar.vue";
import LinkedServiceRecords from "../service/LinkedServiceRecords.vue";
import {
  filtersFromHash,
  listQuery,
  updateListHash,
} from "../operations/list-filters";
import TicketForm from "./TicketForm.vue";
import TicketInspector from "./TicketInspector.vue";
import {
  activityNames,
  dateLabel,
  jsonBody,
  kinds,
  request,
  statuses,
  TicketError,
  type Fields,
  type Options,
  type Status,
  type TicketDetail,
  type TicketPage,
} from "./api";

const props = defineProps<{ route: string; accountRevision: number }>();
const options = ref<Options>();
const optionsRevision = ref(-1);
const page = ref<TicketPage>();
const ticket = ref<TicketDetail>();
const inspected = ref<{ id: number; reference: string }>();
let queueRoute = "";
let queuePage = 1;
let returnTicket: string | undefined;
const loading = ref(true);
const busy = ref(false);
const error = ref("");
const saved = ref("");
const conflict = ref(false);
const editing = ref(false);
const note = ref("");
const noteKind = ref("work_update");
const uploadFile = ref<File>();
const fileInput = ref<HTMLInputElement>();
const defaultFilters = {
  q: "",
  status: "",
  kind: "",
  category: "",
  priority: "",
  assignee: "",
  sort: "updated",
};
const filters = reactive({ ...defaultFilters });
const advancedFilterCount = computed(
  () =>
    [filters.kind, filters.category, filters.priority].filter(Boolean).length,
);
let appliedFilters = { ...defaultFilters };
let currentLoad: AbortController | undefined;
let hashFiltered = false;

const mode = computed(() =>
  props.route === "quick" || props.route === "standard" ? props.route : null,
);
const isList = computed(() => !props.route.split("?")[0]);

function report(cause: unknown) {
  error.value =
    cause instanceof Error ? cause.message : "Something went wrong. Try again.";
  conflict.value = cause instanceof TicketError && cause.status === 409;
}

async function refreshOptions(signal: AbortSignal) {
  const revision = props.accountRevision;
  const result = await request<Options>("/options", { signal });
  if (!signal.aborted && revision === props.accountRevision) {
    options.value = result;
    optionsRevision.value = revision;
  }
}

watch(
  () => props.accountRevision,
  async (_, __, onCleanup) => {
    const controller = new AbortController();
    onCleanup(() => controller.abort());
    try {
      await refreshOptions(controller.signal);
    } catch (cause) {
      if (!controller.signal.aborted) report(cause);
    }
  },
);

async function load(number = 1, resetEditor = true) {
  currentLoad?.abort();
  const controller = new AbortController();
  currentLoad = controller;
  const route = props.route;
  const selectedFilters = appliedFilters;
  loading.value = true;
  error.value = "";
  conflict.value = false;
  if (resetEditor) {
    editing.value = false;
    note.value = "";
    uploadFile.value = undefined;
  }
  const signal = controller.signal;
  try {
    if (optionsRevision.value !== props.accountRevision) {
      await refreshOptions(signal);
    }
    if (isList.value) {
      const query = listQuery(selectedFilters);
      query.set("page", String(number));
      const result = await request<TicketPage>("?" + query, { signal });
      if (!signal.aborted) {
        page.value = result;
        queueRoute = route;
        queuePage = number;
      }
    } else if (route !== "quick" && route !== "standard") {
      if (!/^\d+$/.test(route)) throw new Error("Ticket not found.");
      const result = await request<TicketDetail>("/" + route, { signal });
      if (!signal.aborted) ticket.value = result;
    }
  } catch (cause) {
    if (!signal.aborted) report(cause);
  } finally {
    if (!signal.aborted) loading.value = false;
  }
}

watch(
  () => props.route,
  async (route, previous) => {
    inspected.value = undefined;
    page.value = undefined;
    ticket.value = undefined;
    saved.value = "";
    if (isList.value && (route.includes("?") || hashFiltered)) {
      hashFiltered = route.includes("?");
      appliedFilters = filtersFromHash(route, defaultFilters);
      Object.assign(filters, appliedFilters);
    }
    await load(isList.value && route === queueRoute ? queuePage : 1);
    if (!isList.value || route !== props.route) return;
    const key = returnTicket ?? previous;
    returnTicket = undefined;
    if (key && /^\d+$/.test(key)) await focusQueueRow(Number(key));
  },
  { immediate: true },
);
onUnmounted(() => currentLoad?.abort());

function applyFilters() {
  inspected.value = undefined;
  queuePage = 1;
  appliedFilters = { ...filters };
  if (updateListHash("tickets", props.route, listQuery(appliedFilters))) return;
  void load();
}

async function focusQueueRow(id: number) {
  await nextTick();
  const row = document.getElementById(`ticket-preview-${id}`);
  (row ?? document.getElementById("ticket-queue-title"))?.focus();
}

function closeInspector() {
  const id = inspected.value?.id;
  inspected.value = undefined;
  if (id) void focusQueueRow(id);
}

function changePage(number: number) {
  inspected.value = undefined;
  void load(number);
}

function clearFilters() {
  Object.assign(filters, defaultFilters);
  applyFilters();
}

async function mutate(action: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  conflict.value = false;
  saved.value = "";
  try {
    await action();
  } catch (cause) {
    report(cause);
  } finally {
    busy.value = false;
  }
}

function create(fields: Fields) {
  void mutate(async () => {
    const record = await request<TicketDetail>(
      "",
      jsonBody("POST", { ...fields, quick: mode.value === "quick" }),
    );
    window.location.hash = "tickets/" + record.id;
  });
}

function save(fields: Fields, status: Status) {
  const current = ticket.value;
  if (!current) return;
  void mutate(async () => {
    const result = await request<TicketDetail>(
      "/" + current.id,
      jsonBody("PUT", { ...fields, status, version: current.version }),
    );
    if (props.route === String(current.id)) {
      ticket.value = result;
      editing.value = false;
      saved.value = "Ticket updated.";
    }
  });
}

function addNote() {
  const current = ticket.value;
  if (!current) return;
  void mutate(async () => {
    const result = await request<TicketDetail>(
      "/" + current.id + "/updates",
      jsonBody("POST", { kind: noteKind.value, note: note.value }),
    );
    if (props.route === String(current.id)) {
      ticket.value = result;
      note.value = "";
      saved.value = "Update added.";
    }
  });
}

function upload() {
  const current = ticket.value;
  const file = uploadFile.value;
  if (!current || !file) return;
  void mutate(async () => {
    if (file.size > 25 * 1024 * 1024)
      throw new Error("Attachments may be up to 25 MB.");
    const result = await request<TicketDetail>(
      "/" +
        current.id +
        "/attachments?" +
        new URLSearchParams({ name: file.name }),
      {
        method: "POST",
        body: file,
      },
    );
    if (props.route === String(current.id)) {
      ticket.value = result;
      uploadFile.value = undefined;
      if (fileInput.value) fileInput.value.value = "";
      saved.value = "Attachment added.";
    }
  });
}

function selectFile(event: Event) {
  uploadFile.value = (event.target as HTMLInputElement).files?.[0];
}

function assigneeNames(people: { username: string }[]) {
  return people.map((person) => person.username).join(", ") || "Unassigned";
}

function statusVariant(status: TicketDetail["status"]) {
  switch (status) {
    case "resolved":
      return "success";
    case "open":
    case "closed":
      return "secondary";
    case "reopened":
      return "reopened";
    case "cancelled":
      return "destructive";
    case "pending":
      return "warning";
    default:
      return "active";
  }
}
</script>

<template>
  <div class="tickets pilot-page">
    <PageHeader>
      <nav
        v-if="!isList"
        aria-label="Ticket breadcrumb"
        class="text-muted mb-2 flex flex-wrap items-center gap-1.5 text-xs"
      >
        <a
          :href="'#tickets' + queueRoute"
          class="ui-link inline-flex items-center gap-1"
          aria-label="Back to tickets"
          >Tickets</a
        >
        <UiIcon name="chevron" class="size-3" />
        <span v-if="ticket" class="text-accent font-semibold tabular-nums">{{
          ticket.reference
        }}</span>
        <span v-else>{{ mode ? "Create" : "Details" }}</span>
      </nav>
      <div class="flex min-w-0 items-center gap-3">
        <h1
          id="ticket-queue-title"
          tabindex="-1"
          class="wrap-anywhere text-2xl font-semibold tracking-tight"
        >
          {{
            isList
              ? "Tickets"
              : mode === "quick"
                ? "Quick ticket"
                : mode === "standard"
                  ? "Standard ticket"
                  : (ticket?.title ?? "Ticket details")
          }}
        </h1>
      </div>
      <p v-if="isList" class="text-muted mt-1 text-sm">
        Track incidents and service requests.
      </p>
      <p
        v-if="ticket && !isList"
        class="text-muted mt-2 flex flex-wrap items-center gap-2 text-xs"
      >
        {{ ticket.quick ? "Quick ticket" : "Standard ticket" }}
        <StatusBadge
          class="lg:hidden"
          :variant="statusVariant(ticket.status)"
          >{{ statuses[ticket.status] }}</StatusBadge
        >
        <span class="lg:hidden">P{{ ticket.priority }}</span>
      </p>
      <p v-if="mode === 'quick'" class="text-muted mt-2">
        Log completed work. Quick tickets start resolved with priority P4 unless
        adjusted.
      </p>
      <template v-if="isList || (ticket && !editing && !loading)" #actions>
        <template v-if="isList">
          <a href="#tickets/quick" class="ui-button ui-button-secondary"
            >Quick ticket</a
          >
          <a href="#tickets/standard" class="ui-button ui-button-primary"
            ><UiIcon name="plus" /> New standard ticket</a
          >
        </template>
        <button
          v-if="ticket && !editing && !loading"
          type="button"
          class="ui-button ui-button-secondary"
          @click="editing = true"
        >
          <UiIcon name="edit" /> Edit ticket
        </button>
      </template>
    </PageHeader>
    <p v-if="loading" role="status" class="workspace-message">
      <UiIcon name="clock" class="text-accent" />Loading tickets…
    </p>
    <div v-if="error" class="workspace-message workspace-error" role="alert">
      <UiIcon name="problems" />
      <div>
        <p class="font-semibold">Ticket request failed</p>
        <p class="mt-1">{{ error }}</p>
        <button
          v-if="
            conflict ||
            optionsRevision !== accountRevision ||
            (!ticket && !page && !mode)
          "
          type="button"
          class="ui-button ui-button-secondary mt-2"
          @click="load(page?.page)"
        >
          Reload
        </button>
      </div>
    </div>
    <p v-if="saved" role="status" class="text-muted">{{ saved }}</p>

    <div
      v-if="isList && options"
      class="ticket-workspace"
      :class="{ 'ticket-workspace-split': inspected }"
    >
      <div class="ticket-queue min-w-0 space-y-3">
        <form
          class="record-surface queue-toolbar"
          aria-label="Ticket filters"
          @submit.prevent="applyFilters"
        >
          <div
            class="grid items-end gap-3 px-3.5 py-3 min-[26rem]:grid-cols-2 md:grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)_minmax(0,1fr)_minmax(0,1fr)]"
          >
            <label class="min-w-0 min-[26rem]:col-span-2 md:col-span-1"
              >Search tickets
              <input
                v-model="filters.q"
                type="search"
                maxlength="160"
                placeholder="Reference, title, requester or asset"
              />
            </label>
            <div>
              <label for="ticket-filter-status">Status</label
              ><select id="ticket-filter-status" v-model="filters.status">
                <option value="active">Active statuses</option>
                <option value="">All</option>
                <option
                  v-for="(label, key) in statuses"
                  :key="key"
                  :value="key"
                >
                  {{ label }}
                </option>
              </select>
            </div>
            <div>
              <label for="ticket-filter-assignee">Assignee</label
              ><select id="ticket-filter-assignee" v-model="filters.assignee">
                <option value="mine">Assigned to me</option>
                <option value="">All</option>
                <option
                  v-for="person in options.assignees"
                  :key="person.id"
                  :value="String(person.id)"
                >
                  {{ person.username }}
                </option>
              </select>
            </div>
            <div>
              <label for="ticket-filter-sort">Sort by</label
              ><select id="ticket-filter-sort" v-model="filters.sort">
                <option value="updated">Latest update</option>
                <option value="newest">Newest</option>
                <option value="oldest">Oldest</option>
                <option value="priority">Highest priority</option>
              </select>
            </div>
          </div>
          <div
            class="border-line flex flex-wrap items-start justify-between gap-x-3 gap-y-2 border-t px-3.5 py-2"
          >
            <details class="min-w-0 flex-1">
              <summary
                class="ui-button ui-button-ghost w-fit cursor-pointer list-none"
              >
                <UiIcon name="filter" /> More filters
                <span
                  v-if="advancedFilterCount"
                  class="bg-selected text-accent rounded px-1.5 text-xs tabular-nums"
                  >{{ advancedFilterCount }} selected</span
                >
                <UiIcon name="chevron" class="size-3" />
              </summary>
              <div class="grid max-w-2xl gap-3 pt-2 sm:grid-cols-3">
                <div>
                  <label for="ticket-filter-kind">Classification</label
                  ><select id="ticket-filter-kind" v-model="filters.kind">
                    <option value="">All</option>
                    <option
                      v-for="(label, key) in kinds"
                      :key="key"
                      :value="key"
                    >
                      {{ label }}
                    </option>
                  </select>
                </div>
                <div>
                  <label for="ticket-filter-category">Category</label
                  ><select
                    id="ticket-filter-category"
                    v-model="filters.category"
                  >
                    <option value="">All</option>
                    <option
                      v-for="category in options.categories"
                      :key="category"
                    >
                      {{ category }}
                    </option>
                  </select>
                </div>
                <div>
                  <label for="ticket-filter-priority">Priority</label
                  ><select
                    id="ticket-filter-priority"
                    v-model="filters.priority"
                  >
                    <option value="">All</option>
                    <option
                      v-for="priority in 4"
                      :key="priority"
                      :value="String(priority)"
                    >
                      P{{ priority }}
                    </option>
                  </select>
                </div>
              </div>
            </details>
            <div class="flex flex-wrap items-center gap-2">
              <button :disabled="loading" class="ui-button ui-button-primary">
                Apply filters
              </button>
              <button
                type="button"
                :disabled="loading"
                class="ui-button ui-button-secondary"
                @click="clearFilters"
              >
                Clear
              </button>
            </div>
          </div>
        </form>
        <section
          v-if="!loading && page"
          aria-label="Ticket results"
          class="record-surface"
        >
          <div
            class="workspace-band flex flex-wrap items-center justify-between gap-2"
          >
            <h2 class="flex items-center gap-2 text-sm font-semibold">
              <UiIcon name="tickets" class="text-accent" /> Ticket queue
            </h2>
            <span
              v-if="page.items.length"
              class="text-muted text-xs tabular-nums"
              >{{ page.items.length }} on this page</span
            >
          </div>
          <div
            v-if="!page.items.length"
            class="flex items-start gap-3 px-4 py-7"
          >
            <span class="workspace-module-icon"><UiIcon name="inbox" /></span>
            <div>
              <p class="text-sm font-semibold">
                No tickets match these filters.
              </p>
              <p class="text-muted mt-1 text-sm">
                Adjust the search or clear the filters to see more records.
              </p>
            </div>
          </div>
          <table
            v-else
            class="ui-table queue-table table-fixed"
            aria-label="Tickets in queue"
          >
            <thead>
              <tr>
                <th scope="col" class="w-[69%] lg:w-[43%]">Ticket</th>
                <th scope="col" class="w-[31%] lg:w-[14%]">Status</th>
                <th scope="col" class="hidden w-[10%] lg:table-cell">
                  Priority
                </th>
                <th scope="col" class="hidden w-[16%] lg:table-cell">
                  Assignee
                </th>
                <th scope="col" class="hidden w-[17%] lg:table-cell">
                  Updated
                </th>
              </tr>
            </thead>
            <tbody class="divide-line divide-y">
              <tr
                v-for="item in page.items"
                :key="item.id"
                class="group hover:bg-background focus-within:bg-selected/40"
                :class="{ 'bg-selected/60': inspected?.id === item.id }"
              >
                <td>
                  <div class="flex min-w-0 items-start gap-2.5">
                    <span
                      class="text-accent bg-selected hidden size-7 shrink-0 place-items-center rounded-md min-[26rem]:grid"
                      :title="kinds[item.kind]"
                      ><UiIcon
                        :name="
                          item.kind === 'incident' ? 'overview' : 'tickets'
                        "
                    /></span>
                    <div class="min-w-0">
                      <a
                        :href="'#tickets/' + item.id"
                        class="group/link flex flex-wrap items-baseline gap-x-2 rounded-sm text-sm font-semibold wrap-anywhere"
                        @click="returnTicket = String(item.id)"
                      >
                        <span
                          class="text-accent text-xs font-semibold tabular-nums"
                          >{{ item.reference }}</span
                        >
                        <span
                          class="group-hover/link:text-accent group-hover/link:underline group-hover/link:underline-offset-2"
                          >{{ item.title }}</span
                        >
                      </a>
                      <button
                        :id="'ticket-preview-' + item.id"
                        type="button"
                        class="ui-link mt-1 rounded-sm text-xs font-medium"
                        :aria-label="'Inspect ' + item.reference"
                        :aria-expanded="inspected?.id === item.id"
                        :aria-controls="
                          inspected ? 'ticket-inspector' : undefined
                        "
                        @click="inspected = item"
                      >
                        Inspect
                      </button>
                      <p class="text-muted mt-1 text-xs wrap-anywhere">
                        {{ item.requester }} · {{ item.department }} ·
                        {{ item.category }}
                      </p>
                      <p
                        class="text-muted mt-1 text-xs wrap-anywhere lg:hidden"
                      >
                        {{ assigneeNames(item.assignees) }} ·
                        {{ dateLabel(item.updated_at) }}
                      </p>
                    </div>
                  </div>
                </td>
                <td>
                  <StatusBadge :variant="statusVariant(item.status)">{{
                    statuses[item.status]
                  }}</StatusBadge>
                  <div class="text-muted mt-1 text-xs lg:hidden">
                    P{{ item.priority }}
                  </div>
                </td>
                <td class="hidden lg:table-cell">
                  <span
                    class="flex items-center gap-1.5 text-xs font-semibold"
                    :class="
                      item.priority === 1
                        ? 'text-danger'
                        : item.priority === 2
                          ? 'text-warning'
                          : 'text-muted'
                    "
                    ><UiIcon name="flag" class="size-3.5" />P{{
                      item.priority
                    }}</span
                  >
                </td>
                <td class="hidden lg:table-cell">
                  <span
                    class="flex items-center gap-2 text-xs wrap-anywhere"
                    :class="!item.assignees.length && 'text-muted'"
                  >
                    <UserAvatar
                      v-if="item.assignees[0]"
                      :name="item.assignees[0].username"
                    />
                    <UiIcon v-else name="person" />
                    {{ assigneeNames(item.assignees) }}
                  </span>
                </td>
                <td
                  class="text-muted hidden text-xs tabular-nums lg:table-cell"
                >
                  <time :datetime="item.updated_at">{{
                    dateLabel(item.updated_at)
                  }}</time>
                </td>
              </tr>
            </tbody>
          </table>
          <UiPagination
            v-if="page.items.length || page.page > 1"
            class="border-line border-t px-4 py-2"
            label="Ticket pages"
            :page="page.page"
            :has-next="page.has_next"
            @change="changePage"
          />
        </section>
      </div>
      <TicketInspector
        v-if="inspected"
        :id="inspected.id"
        :reference="inspected.reference"
        @close="closeInspector"
      />
    </div>

    <TicketForm
      v-if="mode && options && !loading"
      :key="mode"
      :mode="mode"
      :options="options"
      :busy="busy"
      class="ui-panel"
      @save="create"
    />

    <template v-if="ticket && options && !loading && !mode && !isList">
      <div
        class="grid items-start gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(17rem,.43fr)]"
      >
        <div class="min-w-0 space-y-4">
          <section v-if="editing" class="ui-panel" aria-label="Edit ticket">
            <TicketForm
              :key="ticket.version"
              mode="edit"
              :options="options"
              :ticket="ticket"
              :busy="busy"
              @save="save"
            />
            <button
              type="button"
              class="ui-button ui-button-secondary mt-3"
              :disabled="busy"
              @click="editing = false"
            >
              Cancel edit
            </button>
          </section>
          <section
            v-else
            class="record-surface"
            aria-labelledby="description-heading"
          >
            <div class="workspace-band flex items-center gap-2">
              <UiIcon name="document" class="text-accent" />
              <h2 id="description-heading" class="text-sm font-semibold">
                Description
              </h2>
            </div>
            <div class="space-y-4 px-4 py-3.5 text-sm">
              <p
                class="max-w-[72ch] whitespace-pre-wrap wrap-anywhere leading-relaxed"
              >
                {{ ticket.description }}
              </p>
              <div v-if="ticket.pending_reason" class="text-warning">
                <h3 class="font-semibold">Pending reason</h3>
                <p class="whitespace-pre-wrap wrap-anywhere">
                  {{ ticket.pending_reason }}
                </p>
              </div>
              <div v-if="ticket.resolution_notes">
                <h3 class="font-semibold">Resolution</h3>
                <p class="whitespace-pre-wrap wrap-anywhere">
                  {{ ticket.resolution_notes }}
                </p>
              </div>
            </div>
          </section>
          <section
            class="ui-panel space-y-4"
            aria-labelledby="activity-heading"
          >
            <h2
              id="activity-heading"
              class="flex items-center gap-2 text-sm font-semibold"
            >
              <UiIcon name="activity" class="text-accent" /> Activity
            </h2>
            <form
              class="border-line bg-background grid gap-3 rounded-md border p-3"
              @submit.prevent="addNote"
            >
              <div class="max-w-xs">
                <label for="ticket-note-kind">Update type</label
                ><select id="ticket-note-kind" v-model="noteKind">
                  <option value="work_update">Work update</option>
                  <option value="comment">Comment</option>
                </select>
              </div>
              <label
                >Update text
                <textarea v-model="note" rows="3" required maxlength="4000" />
              </label>
              <button
                :disabled="busy"
                class="ui-button ui-button-primary w-fit"
              >
                Add update
              </button>
            </form>
            <p v-if="!ticket.activity.length" class="text-muted text-sm">
              No ticket activity recorded yet.
            </p>
            <ol v-else class="activity-timeline">
              <li
                v-for="entry in ticket.activity"
                :key="entry.id"
                class="space-y-2 py-3 break-words"
              >
                <p>
                  <UserAvatar :name="entry.actor" class="mr-1 align-middle" />
                  <strong>{{ entry.actor }}</strong>
                  {{ activityNames[entry.kind].toLowerCase() }}
                  <span class="text-muted text-sm"
                    >· {{ dateLabel(entry.occurred_at) }}</span
                  >
                </p>
                <p v-if="entry.note" class="whitespace-pre-wrap">
                  {{ entry.note }}
                </p>
                <details v-if="entry.snapshot" class="text-sm">
                  <summary class="cursor-pointer">
                    {{ statuses[entry.snapshot.status] }} · P{{
                      entry.snapshot.priority
                    }}
                    · {{ assigneeNames(entry.snapshot.assignees) }}
                  </summary>
                  <dl class="mt-2 grid gap-2 sm:grid-cols-2">
                    <div>
                      <dt class="text-muted">Title</dt>
                      <dd>{{ entry.snapshot.title }}</dd>
                    </div>
                    <div>
                      <dt class="text-muted">Requester</dt>
                      <dd>
                        {{ entry.snapshot.requester }} ·
                        {{ entry.snapshot.department }}
                      </dd>
                    </div>
                    <div>
                      <dt class="text-muted">Classification</dt>
                      <dd>
                        {{ kinds[entry.snapshot.kind] }} ·
                        {{ entry.snapshot.category }}
                      </dd>
                    </div>
                    <div>
                      <dt class="text-muted">External asset</dt>
                      <dd>{{ entry.snapshot.asset_reference || "None" }}</dd>
                    </div>
                    <div>
                      <dt class="text-muted">Impact / urgency</dt>
                      <dd>
                        {{ entry.snapshot.impact ?? "—" }} /
                        {{ entry.snapshot.urgency ?? "—" }} (1 High, 3 Low)
                      </dd>
                    </div>
                    <div v-if="entry.snapshot.override_reason">
                      <dt class="text-muted">Priority justification</dt>
                      <dd>{{ entry.snapshot.override_reason }}</dd>
                    </div>
                    <div v-if="entry.snapshot.pending_reason">
                      <dt class="text-muted">Pending reason</dt>
                      <dd>{{ entry.snapshot.pending_reason }}</dd>
                    </div>
                    <div v-if="entry.snapshot.resolution_notes">
                      <dt class="text-muted">Resolution</dt>
                      <dd>{{ entry.snapshot.resolution_notes }}</dd>
                    </div>
                    <div class="sm:col-span-2">
                      <dt class="text-muted">Description</dt>
                      <dd class="whitespace-pre-wrap">
                        {{ entry.snapshot.description }}
                      </dd>
                    </div>
                  </dl>
                </details>
              </li>
            </ol>
          </section>
        </div>
        <div class="min-w-0 space-y-3.5">
          <aside aria-labelledby="ticket-properties" class="record-properties">
            <div class="workspace-band flex items-center gap-2">
              <UiIcon name="settings" class="text-accent" />
              <h2 id="ticket-properties" class="text-sm font-semibold">
                Ticket properties
              </h2>
            </div>
            <dl class="divide-line divide-y px-3.5 text-[0.8125rem]">
              <div class="property-row">
                <dt>Status</dt>
                <dd>
                  <StatusBadge :variant="statusVariant(ticket.status)">{{
                    statuses[ticket.status]
                  }}</StatusBadge>
                </dd>
              </div>
              <div class="property-row">
                <dt>Priority</dt>
                <dd>
                  <span
                    class="flex items-center gap-1.5 font-semibold"
                    :class="
                      ticket.priority === 1
                        ? 'text-danger'
                        : ticket.priority === 2
                          ? 'text-warning'
                          : ''
                    "
                    ><UiIcon name="flag" />P{{ ticket.priority }}</span
                  >
                </dd>
              </div>
              <div class="property-row">
                <dt>Assignees</dt>
                <dd class="flex items-center gap-2">
                  <UserAvatar
                    v-if="ticket.assignees[0]"
                    :name="ticket.assignees[0].username"
                  />
                  <UiIcon v-else name="person" class="text-muted" />
                  <span>{{ assigneeNames(ticket.assignees) }}</span>
                </dd>
              </div>
              <div class="property-row">
                <dt>Requester</dt>
                <dd>
                  {{ ticket.requester
                  }}<span class="text-muted block text-xs">{{
                    ticket.department
                  }}</span>
                </dd>
              </div>
              <div class="property-row">
                <dt>Classification</dt>
                <dd>
                  {{ kinds[ticket.kind]
                  }}<span class="text-muted block text-xs">{{
                    ticket.category
                  }}</span>
                </dd>
              </div>
              <div class="property-row">
                <dt>External asset</dt>
                <dd>{{ ticket.asset_reference || "None" }}</dd>
              </div>
              <div v-if="ticket.override_reason" class="property-row">
                <dt>Priority justification</dt>
                <dd>{{ ticket.override_reason }}</dd>
              </div>
            </dl>
            <dl
              class="bg-subtle border-line grid gap-2 border-t px-3.5 py-3 text-xs"
            >
              <div class="flex flex-wrap justify-between gap-x-2">
                <dt class="text-muted">Created</dt>
                <dd>
                  <time :datetime="ticket.created_at">{{
                    dateLabel(ticket.created_at)
                  }}</time>
                </dd>
              </div>
              <div class="flex flex-wrap justify-between gap-x-2">
                <dt class="text-muted">Updated</dt>
                <dd>
                  <time :datetime="ticket.updated_at">{{
                    dateLabel(ticket.updated_at)
                  }}</time>
                </dd>
              </div>
            </dl>
          </aside>
          <section
            class="ui-panel space-y-4"
            aria-labelledby="attachments-heading"
          >
            <h2
              id="attachments-heading"
              class="flex items-center gap-2 text-sm font-semibold"
            >
              <UiIcon name="attachment" class="text-accent" /> Attachments
            </h2>
            <p v-if="!ticket.attachments.length" class="text-muted">
              No attachments yet.
            </p>
            <ul v-else class="space-y-2">
              <li
                v-for="attachment in ticket.attachments"
                :key="attachment.id"
                class="wrap-anywhere"
              >
                <a
                  class="ui-link"
                  :href="
                    '/api/tickets/' +
                    ticket.id +
                    '/attachments/' +
                    attachment.id
                  "
                  >{{ attachment.filename }}</a
                >
                <span class="text-muted mt-0.5 block text-xs">
                  {{ Math.ceil(attachment.size / 1024) }} KB ·
                  {{ attachment.actor }}</span
                >
              </li>
            </ul>
            <form
              class="flex flex-wrap items-end gap-3"
              @submit.prevent="upload"
            >
              <label class="min-w-0 max-w-full"
                >Choose a file (up to 25 MB)
                <input
                  ref="fileInput"
                  class="max-w-full"
                  type="file"
                  accept=".pdf,.png,.jpg,.jpeg,.txt,.log,.csv"
                  @change="selectFile"
                />
              </label>
              <button
                :disabled="busy || !uploadFile"
                class="ui-button ui-button-secondary"
              >
                Upload attachment
              </button>
            </form>
            <p class="text-muted text-sm">
              PDF, PNG, JPEG, TXT, LOG and CSV. Use letters, numbers, spaces,
              dots, underscores, hyphens or parentheses in filenames.
            </p>
          </section>
          <LinkedServiceRecords kind="ticket" :id="ticket.id" />
        </div>
      </div>
    </template>
  </div>
</template>
