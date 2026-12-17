<script setup lang="ts">
import { computed, onUnmounted, reactive, ref, watch } from "vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import LinkedServiceRecords from "../service/LinkedServiceRecords.vue";
import {
  filtersFromHash,
  listQuery,
  updateListHash,
} from "../operations/list-filters";
import TicketForm from "./TicketForm.vue";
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
      if (!signal.aborted) page.value = result;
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
  (route) => {
    page.value = undefined;
    ticket.value = undefined;
    saved.value = "";
    if (isList.value && (route.includes("?") || hashFiltered)) {
      hashFiltered = route.includes("?");
      appliedFilters = filtersFromHash(route, defaultFilters);
      Object.assign(filters, appliedFilters);
    }
    void load();
  },
  { immediate: true },
);
onUnmounted(() => currentLoad?.abort());

function applyFilters() {
  appliedFilters = { ...filters };
  if (updateListHash("tickets", props.route, listQuery(appliedFilters))) return;
  void load();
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
</script>

<template>
  <div class="tickets mx-auto max-w-6xl space-y-5">
    <header class="flex flex-wrap items-end justify-between gap-4">
      <div class="min-w-0">
        <a v-if="!isList" href="#tickets" class="ticket-link mb-2 inline-block"
          >Back to tickets</a
        >
        <p v-if="ticket && !isList" class="text-muted text-sm font-semibold">
          {{ ticket.reference }} ·
          {{ ticket.quick ? "Quick ticket" : "Standard ticket" }}
        </p>
        <h1 tabindex="-1" class="text-3xl font-bold break-words">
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
        <p v-if="mode === 'quick'" class="text-muted mt-2">
          Log completed work. Quick tickets start resolved with priority P4
          unless adjusted.
        </p>
      </div>
      <div v-if="isList" class="flex flex-wrap gap-2">
        <a href="#tickets/quick" class="ticket-secondary">Quick ticket</a>
        <a href="#tickets/standard" class="ticket-primary"
          >New standard ticket</a
        >
      </div>
      <button
        v-if="ticket && !editing && !loading"
        type="button"
        class="ticket-secondary"
        @click="editing = true"
      >
        Edit ticket
      </button>
    </header>
    <p v-if="loading" role="status" class="text-muted">Loading tickets…</p>
    <div v-if="error" class="ticket-panel" role="alert">
      <p>{{ error }}</p>
      <button
        v-if="
          conflict ||
          optionsRevision !== accountRevision ||
          (!ticket && !page && !mode)
        "
        type="button"
        class="ticket-secondary mt-2"
        @click="load(page?.page)"
      >
        Reload
      </button>
    </div>
    <p v-if="saved" role="status" class="text-muted">{{ saved }}</p>

    <template v-if="isList && options">
      <form
        class="ticket-panel grid gap-3 sm:grid-cols-2 xl:grid-cols-4"
        @submit.prevent="applyFilters"
      >
        <label class="sm:col-span-2"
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
            <option v-for="(label, key) in statuses" :key="key" :value="key">
              {{ label }}
            </option>
          </select>
        </div>
        <div>
          <label for="ticket-filter-kind">Classification</label
          ><select id="ticket-filter-kind" v-model="filters.kind">
            <option value="">All</option>
            <option v-for="(label, key) in kinds" :key="key" :value="key">
              {{ label }}
            </option>
          </select>
        </div>
        <div>
          <label for="ticket-filter-category">Category</label
          ><select id="ticket-filter-category" v-model="filters.category">
            <option value="">All</option>
            <option v-for="category in options.categories" :key="category">
              {{ category }}
            </option>
          </select>
        </div>
        <div>
          <label for="ticket-filter-priority">Priority</label
          ><select id="ticket-filter-priority" v-model="filters.priority">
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
            <option value="updated">Recently updated</option>
            <option value="newest">Newest</option>
            <option value="oldest">Oldest</option>
            <option value="priority">Highest priority</option>
          </select>
        </div>
        <div class="flex flex-wrap gap-2 sm:col-span-2">
          <button :disabled="loading" class="ticket-primary">
            Apply filters
          </button>
          <button
            type="button"
            :disabled="loading"
            class="ticket-secondary"
            @click="clearFilters"
          >
            Clear
          </button>
        </div>
      </form>
      <section
        v-if="!loading && page"
        aria-label="Ticket results"
        class="ticket-panel"
      >
        <p v-if="!page.items.length" class="text-muted">
          No tickets match these filters.
        </p>
        <ul v-else class="divide-line divide-y">
          <li
            v-for="item in page.items"
            :key="item.id"
            class="grid gap-2 py-3 first:pt-0 last:pb-0 lg:grid-cols-[minmax(0,1fr)_minmax(0,0.65fr)_auto]"
          >
            <div class="min-w-0">
              <a
                :href="'#tickets/' + item.id"
                class="ticket-link font-semibold break-words"
                >{{ item.reference }} · {{ item.title }}</a
              >
              <p class="text-muted text-sm break-words">
                {{ item.requester }} · {{ item.department }} ·
                {{ item.category }}
              </p>
            </div>
            <div class="text-sm break-all">
              <p>{{ assigneeNames(item.assignees) }}</p>
              <p class="text-muted">{{ dateLabel(item.updated_at) }}</p>
            </div>
            <div class="flex flex-wrap items-start gap-2">
              <StatusBadge
                :variant="
                  item.status === 'resolved'
                    ? 'success'
                    : item.status === 'cancelled'
                      ? 'destructive'
                      : 'secondary'
                "
                >{{ statuses[item.status] }}</StatusBadge
              >
              <StatusBadge
                :variant="item.priority === 1 ? 'destructive' : 'secondary'"
                >P{{ item.priority }}</StatusBadge
              >
            </div>
          </li>
        </ul>
        <nav
          v-if="page.items.length || page.page > 1"
          aria-label="Ticket pages"
          class="mt-4 flex flex-wrap items-center gap-3"
        >
          <button
            class="ticket-secondary"
            :disabled="page.page === 1"
            @click="load(page.page - 1)"
          >
            Previous
          </button>
          <span>Page {{ page.page }}</span>
          <button
            class="ticket-secondary"
            :disabled="!page.has_next"
            @click="load(page.page + 1)"
          >
            Next
          </button>
        </nav>
      </section>
    </template>

    <TicketForm
      v-if="mode && options && !loading"
      :key="mode"
      :mode="mode"
      :options="options"
      :busy="busy"
      class="ticket-panel"
      @save="create"
    />

    <template v-if="ticket && options && !loading && !mode && !isList">
      <LinkedServiceRecords kind="ticket" :id="ticket.id" />
      <section v-if="editing" class="ticket-panel" aria-label="Edit ticket">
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
          class="ticket-secondary mt-3"
          :disabled="busy"
          @click="editing = false"
        >
          Cancel edit
        </button>
      </section>
      <section
        v-else
        class="ticket-panel space-y-4"
        aria-label="Ticket description"
      >
        <div class="flex flex-wrap gap-2">
          <StatusBadge
            :variant="ticket.status === 'resolved' ? 'success' : 'secondary'"
            >{{ statuses[ticket.status] }}</StatusBadge
          >
          <StatusBadge
            :variant="ticket.priority === 1 ? 'destructive' : 'secondary'"
            >P{{ ticket.priority }}</StatusBadge
          >
        </div>
        <p class="whitespace-pre-wrap break-words">{{ ticket.description }}</p>
        <dl class="grid gap-3 break-words sm:grid-cols-2">
          <div>
            <dt class="text-muted text-sm">Requester</dt>
            <dd>{{ ticket.requester }} · {{ ticket.department }}</dd>
          </div>
          <div>
            <dt class="text-muted text-sm">Classification</dt>
            <dd>{{ kinds[ticket.kind] }} · {{ ticket.category }}</dd>
          </div>
          <div>
            <dt class="text-muted text-sm">Assignees</dt>
            <dd class="break-all">{{ assigneeNames(ticket.assignees) }}</dd>
          </div>
          <div>
            <dt class="text-muted text-sm">External asset</dt>
            <dd>{{ ticket.asset_reference || "None" }}</dd>
          </div>
          <div v-if="ticket.override_reason">
            <dt class="text-muted text-sm">Priority justification</dt>
            <dd>{{ ticket.override_reason }}</dd>
          </div>
          <div v-if="ticket.pending_reason">
            <dt class="text-muted text-sm">Pending reason</dt>
            <dd>{{ ticket.pending_reason }}</dd>
          </div>
          <div v-if="ticket.resolution_notes">
            <dt class="text-muted text-sm">Resolution</dt>
            <dd class="whitespace-pre-wrap">{{ ticket.resolution_notes }}</dd>
          </div>
        </dl>
      </section>

      <section
        class="ticket-panel space-y-4"
        aria-labelledby="attachments-heading"
      >
        <h2 id="attachments-heading" class="text-lg font-semibold">
          Attachments
        </h2>
        <p v-if="!ticket.attachments.length" class="text-muted">
          No attachments yet.
        </p>
        <ul v-else class="space-y-2">
          <li
            v-for="attachment in ticket.attachments"
            :key="attachment.id"
            class="break-all"
          >
            <a
              class="ticket-link"
              :href="
                '/api/tickets/' + ticket.id + '/attachments/' + attachment.id
              "
              >{{ attachment.filename }}</a
            >
            <span class="text-muted text-sm">
              · {{ Math.ceil(attachment.size / 1024) }} KB ·
              {{ attachment.actor }}</span
            >
          </li>
        </ul>
        <form class="flex flex-wrap items-end gap-3" @submit.prevent="upload">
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
          <button :disabled="busy || !uploadFile" class="ticket-secondary">
            Upload attachment
          </button>
        </form>
        <p class="text-muted text-sm">
          PDF, PNG, JPEG, TXT, LOG and CSV. Use letters, numbers, spaces, dots,
          underscores, hyphens or parentheses in filenames.
        </p>
      </section>

      <section
        class="ticket-panel space-y-4"
        aria-labelledby="activity-heading"
      >
        <h2 id="activity-heading" class="text-lg font-semibold">Activity</h2>
        <form class="grid gap-3" @submit.prevent="addNote">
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
          <button :disabled="busy" class="ticket-primary w-fit">
            Add update
          </button>
        </form>
        <ol class="divide-line divide-y">
          <li
            v-for="entry in ticket.activity"
            :key="entry.id"
            class="space-y-2 py-3 break-words"
          >
            <p>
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
    </template>
  </div>
</template>
