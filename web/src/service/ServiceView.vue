<script setup lang="ts">
import RiskMatrix from "./RiskMatrix.vue";
import { statusTone } from "../components/ui/statusTone";
import { computed, nextTick, onUnmounted, ref, watch } from "vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import { dateTime, jsonBody, names, type Assignee } from "../tasks/api";
import {
  caption,
  labels,
  moduleKinds,
  relatedHref,
  serviceRequest,
  type Detail,
  type History,
  type Kind,
  type Module,
  type Page,
  type Related,
  type Summary,
} from "./api";

const props = defineProps<{
  module: Module;
  route: string;
  accountRevision: number;
}>();
const problem = computed(() => props.module === "problems");
const change = computed(() => props.module === "changes");
const finding = computed(() => props.module === "findings");
const risk = computed(() => props.module === "risks");
const governance = computed(() => finding.value || risk.value);
const kind = computed(() => moduleKinds[props.module]);
const label = computed(() => labels[kind.value]);
const path = computed(() => props.route.split("?")[0]);
const heading = ref<HTMLElement>();
const errorMessage = ref<HTMLElement>();
const assignees = ref<Assignee[]>([]);
const assignmentError = ref("");
const record = ref<Detail>();
const list = ref<Page<Summary>>();
const linkRows = ref<Related[]>([]);
const historyRows = ref<History[]>([]);
const historyBefore = ref<number | null>(null);
const error = ref("");
const loading = ref(false);
const busy = ref(false);
const editing = ref(false);
const draft = ref<Record<string, string>>({});
const procedureConfirmed = ref(false);
const chosenStaff = ref<number[]>([]);
const pendingReview = ref({ decision: "approved", comment: "" });
const q = ref("");
const statusFilter = ref("");
const priorityFilter = ref("");
const typeFilter = ref("");
const sourceFilter = ref("");
const dueFilter = ref("");
const mine = ref(false);
const filters = [
  "active",
  "upcoming",
  "review",
  "eligible",
  "elevated",
] as const;
const applied = ref(new URLSearchParams());
const searchKind = ref<Kind>("ticket");
const searchTerm = ref("");
const searchRows = ref<Related[]>([]);
const searchDone = ref(false);
const file = ref<HTMLInputElement>();
let current: AbortController | undefined;
let disposed = false;
onUnmounted(() => {
  disposed = true;
  current?.abort();
});

const problemStates = [
  "open",
  "investigating",
  "known_error",
  "resolved",
  "closed",
  "reopened",
  "cancelled",
];
const changeStates = [
  "draft",
  "pending_review",
  "planned",
  "in_progress",
  "completed",
  "failed",
  "rolled_back",
  "cancelled",
];
const findingTransitions: Record<string, string[]> = {
  open: ["open", "in_progress", "resolved", "cancelled"],
  in_progress: ["in_progress", "resolved", "cancelled"],
  reopened: ["reopened", "in_progress", "resolved", "cancelled"],
  resolved: ["closed", "reopened"],
  closed: ["reopened"],
  cancelled: [],
};
const riskTransitions: Record<string, string[]> = {
  identified: ["identified", "assessed", "cancelled"],
  assessed: [
    "assessed",
    "treatment_in_progress",
    "monitoring",
    "closed",
    "cancelled",
  ],
  treatment_in_progress: [
    "treatment_in_progress",
    "monitoring",
    "closed",
    "cancelled",
  ],
  monitoring: ["monitoring", "treatment_in_progress", "closed", "cancelled"],
  reopened: ["reopened", "assessed", "cancelled"],
  closed: ["reopened"],
  cancelled: [],
};
const statuses = computed(() => {
  if (finding.value) return Object.keys(findingTransitions);
  if (risk.value) return Object.keys(riskTransitions);
  return problem.value ? problemStates : changeStates;
});
const priorities = computed(() =>
  problem.value
    ? ["low", "medium", "high", "urgent"]
    : ["low", "medium", "high", "critical"],
);
const types = ["standard", "normal", "emergency"];
const categories = [
  "infrastructure",
  "security",
  "operations",
  "documentation",
  "other",
];
const sources = ["assessment", "inspection", "incident", "audit", "other"];
const strategies = ["mitigate", "accept", "avoid", "transfer"];
const ratings = ["1", "2", "3", "4", "5"];
const typeKey = computed(() =>
  finding.value ? "category" : risk.value ? "strategy" : "change_type",
);
const typeLabel = computed(() =>
  finding.value ? "Category" : risk.value ? "Treatment strategy" : "Type",
);
const priorityLabel = computed(() =>
  finding.value
    ? "Severity"
    : risk.value
      ? "Risk classification"
      : problem.value
        ? "Priority"
        : "Risk",
);
const typeOptions = computed(() =>
  finding.value ? categories : risk.value ? strategies : types,
);
const allowedLinks = computed<Kind[]>(() => {
  if (finding.value) return ["risk", "project", "task", "problem", "change"];
  if (risk.value) return ["finding", "project", "task", "problem", "change"];
  return problem.value
    ? ["ticket", "task", "change", "finding", "risk"]
    : ["ticket", "task", "project", "problem", "finding", "risk"];
});
const longFields = computed((): Record<string, string> => {
  if (finding.value)
    return {
      description: "Description",
      recommended_action: "Recommended corrective action",
      resolution: "Remediation results",
      reason: "Reopening or cancellation reason",
    };
  if (risk.value)
    return {
      description: "Risk description",
      consequences: "Potential consequences",
      controls: "Existing controls",
      treatment_plan: "Treatment plan",
      justification: "Treatment justification",
      review_notes: "Review and assessment notes",
      treatment_outcome: "Treatment outcome",
      reason: "Reopening or cancellation reason",
    };
  return problem.value
    ? {
        description: "Description",
        investigation: "Investigation notes",
        root_cause: "Root cause",
        workaround: "Workaround and known-error notes",
        resolution: "Resolution notes",
        reason: "Reopening or cancellation reason",
      }
    : {
        description: "Description",
        justification: "Justification (explain urgency for emergencies)",
        risk_assessment: "Risk assessment",
        impact: "Impact assessment",
        implementation_plan: "Implementation plan",
        rollback_plan: "Rollback plan",
        outcome: "Implementation or rollback outcome",
        validation: "Post-implementation validation results",
        reason: "Cancellation reason",
      };
});
const governanceDetails = computed(
  (): Record<string, string> =>
    finding.value
      ? {
          category: "Category",
          source: "Source",
          source_reference: "Source document reference",
          deadline: "Remediation deadline (Asia/Manila)",
        }
      : {
          strategy: "Treatment strategy",
          deadline: "Treatment deadline (Asia/Manila)",
          review_date: "Review date (Asia/Manila)",
        },
);
const riskRatings = [
  { key: "initial_likelihood", label: "Initial likelihood", initial: true },
  { key: "initial_impact", label: "Initial impact", initial: true },
  { key: "residual_likelihood", label: "Residual likelihood", initial: false },
  { key: "residual_impact", label: "Residual impact", initial: false },
] as const;
const transitions = computed(() => {
  const previous = record.value?.record.status;
  if (finding.value) return findingTransitions[previous ?? ""] ?? [];
  if (risk.value) return riskTransitions[previous ?? ""] ?? [];
  const type = draft.value.change_type;
  const needsReview =
    type === "normal" &&
    ["high", "critical"].includes(String(draft.value.risk));
  if (problem.value) {
    if (
      ["open", "investigating", "known_error", "reopened"].includes(
        previous ?? "",
      )
    )
      return [
        ...new Set([
          previous!,
          "investigating",
          "known_error",
          "resolved",
          "cancelled",
        ]),
      ];
    return previous === "resolved" ? ["closed", "reopened"] : ["reopened"];
  }
  switch (previous) {
    case "draft":
      return [
        "draft",
        needsReview ? "pending_review" : "planned",
        ...(type === "emergency" ? ["in_progress"] : []),
        "cancelled",
      ];
    case "pending_review":
      return [
        "pending_review",
        "draft",
        ...(!needsReview ? ["planned"] : []),
        "cancelled",
      ];
    case "planned":
      return ["planned", "draft", "in_progress", "cancelled"];
    case "in_progress":
      return ["in_progress", "completed", "failed", "rolled_back"];
    case "failed":
      return ["rolled_back"];
    default:
      return [];
  }
});
const frozen = computed(
  () => change.value && Boolean(record.value?.record.actual_start),
);
const editable = computed(
  () =>
    (!governance.value && problem.value) ||
    !["completed", "rolled_back", "cancelled"].includes(
      record.value?.record.status ?? "",
    ),
);

function failure(cause: unknown) {
  error.value = cause instanceof Error ? cause.message : "The request failed.";
}

function newDraft(data?: Detail) {
  const fields: Record<string, string> = {
    title: "",
    status: risk.value ? "identified" : change.value ? "draft" : "open",
  };
  for (const key of Object.keys(longFields.value)) fields[key] = "";
  Object.assign(
    fields,
    finding.value
      ? {
          category: "infrastructure",
          source: "assessment",
          severity: "medium",
          source_reference: "",
          deadline: "",
        }
      : risk.value
        ? {
            strategy: "mitigate",
            initial_likelihood: "1",
            initial_impact: "1",
            residual_likelihood: "",
            residual_impact: "",
            deadline: "",
            review_date: "",
          }
        : problem.value
          ? { priority: "medium" }
          : {
              change_type: "normal",
              risk: "low",
              procedure_reference: "",
              planned_start_local: "",
              planned_end_local: "",
            },
  );
  if (data)
    for (const key of Object.keys(fields)) {
      const value = data.record[key];
      if (typeof value === "string" || typeof value === "number")
        fields[key] = String(value);
    }
  draft.value = fields;
  if (data && !transitions.value.includes(fields.status))
    draft.value.status = "";
  procedureConfirmed.value = data?.record.procedure_confirmed === true;
  chosenStaff.value = data?.assignees.map((person) => person.id) ?? [];
}

function endpoint() {
  return `${props.module}/${path.value}`;
}

async function load(page = 1) {
  current?.abort();
  const controller = new AbortController();
  current = controller;
  const init = { signal: controller.signal };
  loading.value = true;
  error.value = "";
  try {
    if (!path.value) {
      const params = new URLSearchParams(applied.value);
      params.set("page", String(page));
      const result = await serviceRequest<Page<Summary>>(
        `${props.module}?${params}`,
        init,
      );
      if (!controller.signal.aborted) list.value = result;
    } else if (/^\d+$/.test(path.value)) {
      const [data, links, history] = await Promise.all([
        serviceRequest<Detail>(endpoint(), init),
        serviceRequest<{ items: Related[] }>(
          `service-links/${kind.value}/${path.value}`,
          init,
        ),
        serviceRequest<{ items: History[]; before: number | null }>(
          `${endpoint()}/history`,
          init,
        ),
      ]);
      if (!controller.signal.aborted) {
        record.value = data;
        linkRows.value = links.items;
        historyRows.value = history.items;
        historyBefore.value = history.before;
      }
    } else if (path.value === "new") newDraft();
    else throw new Error("Service record not found.");
  } catch (cause) {
    if (!controller.signal.aborted) failure(cause);
  } finally {
    if (!controller.signal.aborted) loading.value = false;
  }
}

watch(
  () => [props.module, props.route],
  async () => {
    applied.value = new URLSearchParams(props.route.split("?")[1]);
    q.value = applied.value.get("q") ?? "";
    statusFilter.value = applied.value.get("status") ?? "";
    priorityFilter.value = applied.value.get("priority") ?? "";
    typeFilter.value = applied.value.get(typeKey.value) ?? "";
    sourceFilter.value = applied.value.get("source") ?? "";
    dueFilter.value = applied.value.get("due") ?? "";
    mine.value = applied.value.get("mine") === "true";
    record.value = undefined;
    list.value = undefined;
    editing.value = false;
    searchTerm.value = "";
    searchKind.value = allowedLinks.value[0];
    searchRows.value = [];
    searchDone.value = false;
    pendingReview.value = { decision: "approved", comment: "" };
    void load();
    await nextTick();
    heading.value?.focus();
  },
  { immediate: true },
);
watch(
  () => props.accountRevision,
  async (_, __, cleanup) => {
    const controller = new AbortController();
    cleanup(() => controller.abort());
    assignmentError.value = "";
    try {
      const data = await serviceRequest<{ assignees: Assignee[] }>(
        "tasks/options",
        { signal: controller.signal },
      );
      if (!controller.signal.aborted) assignees.value = data.assignees;
    } catch {
      if (!controller.signal.aborted)
        assignmentError.value =
          "Staff options could not be loaded. Reload before editing assignments.";
    }
  },
  { immediate: true },
);

function apply(clear = false) {
  const params = new URLSearchParams();
  if (!clear) {
    for (const key of filters)
      if (applied.value.get(key) === "true") params.set(key, "true");
    for (const [key, value] of Object.entries({
      q: q.value,
      status: statusFilter.value,
      priority: priorityFilter.value,
      [typeKey.value]: typeFilter.value,
      source: sourceFilter.value,
      due: dueFilter.value,
    }))
      if (value) params.set(key, value);
    if (mine.value) params.set("mine", "true");
  }
  const hash = `#${props.module}${params.size ? `?${params}` : ""}`;
  if (window.location.hash === hash) void load();
  else window.location.hash = hash;
}

async function mutation(action: (isCurrent: () => boolean) => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  const module = props.module;
  const route = props.route;
  const isCurrent = () =>
    !disposed && props.module === module && props.route === route;
  try {
    await action(isCurrent);
  } catch (cause) {
    if (isCurrent()) {
      failure(cause);
      await nextTick();
      if (isCurrent()) errorMessage.value?.focus();
    }
  } finally {
    busy.value = false;
  }
}

async function reloadRecord() {
  const route = props.route;
  editing.value = false;
  await load(list.value?.page ?? 1);
  await nextTick();
  if (!disposed && props.route === route) {
    (error.value ? errorMessage.value : heading.value)?.focus();
  }
}

function save() {
  void mutation(async (isCurrent) => {
    const dates = governance.value
      ? {
          deadline: draft.value.deadline || null,
          ...(risk.value
            ? { review_date: draft.value.review_date || null }
            : {}),
        }
      : {};
    const scores = risk.value
      ? Object.fromEntries(
          riskRatings.map(({ key }) => [
            key,
            draft.value[key] ? Number(draft.value[key]) : null,
          ]),
        )
      : {};
    const data = {
      ...draft.value,
      ...dates,
      ...scores,
      assignee_ids: chosenStaff.value,
      procedure_confirmed: procedureConfirmed.value,
      planned_start_local: draft.value.planned_start_local || null,
      planned_end_local: draft.value.planned_end_local || null,
    };
    const selected = record.value;
    const result = await serviceRequest<Detail>(
      selected ? endpoint() : props.module,
      jsonBody(selected ? "PUT" : "POST", {
        ...data,
        version: selected?.record.version,
      }),
    );
    if (!isCurrent()) return;
    editing.value = false;
    if (selected) {
      record.value = result;
      await load();
      await nextTick();
      if (isCurrent()) heading.value?.focus();
    } else window.location.hash = `${props.module}/${result.record.id}`;
  });
}

function decide() {
  if (!record.value) return;
  const version = record.value.record.version;
  void mutation(async (isCurrent) => {
    await serviceRequest(
      `${endpoint()}/reviews`,
      jsonBody("POST", { ...pendingReview.value, version }),
    );
    if (!isCurrent()) return;
    pendingReview.value.comment = "";
    await load();
    await nextTick();
    if (isCurrent()) heading.value?.focus();
  });
}

function search() {
  void mutation(async (isCurrent) => {
    const kind = searchKind.value;
    const data = await serviceRequest<Page<Omit<Related, "kind">>>(
      `${kind}s?${new URLSearchParams({ q: searchTerm.value })}`,
    );
    if (!isCurrent() || kind !== searchKind.value) return;
    searchRows.value = data.items
      .map((item) => ({ ...item, kind }))
      .filter(
        (item) =>
          !linkRows.value.some(
            (row) => row.kind === kind && row.id === item.id,
          ),
      );
    searchDone.value = true;
  });
}

function setLink(item: Related, linked: boolean) {
  if (!record.value) return;
  const version = record.value.record.version;
  void mutation(async (isCurrent) => {
    await serviceRequest(
      `${endpoint()}/links`,
      jsonBody("PUT", { kind: item.kind, target_id: item.id, linked, version }),
    );
    if (!isCurrent()) return;
    searchRows.value = searchRows.value.filter(
      (row) => row.id !== item.id || row.kind !== item.kind,
    );
    await load();
  });
}

function upload() {
  if (!file.value?.files?.[0] || !record.value) return;
  const selected = file.value.files[0];
  const version = record.value.record.version;
  void mutation(async (isCurrent) => {
    await serviceRequest(
      `${endpoint()}/evidence?${new URLSearchParams({ name: selected.name, version: String(version) })}`,
      { method: "POST", body: selected },
    );
    if (!isCurrent()) return;
    if (file.value) file.value.value = "";
    await load();
  });
}

function older() {
  void mutation(async (isCurrent) => {
    const result = await serviceRequest<{
      items: History[];
      before: number | null;
    }>(`${endpoint()}/history?before=${historyBefore.value}`);
    if (!isCurrent()) return;
    historyRows.value.push(...result.items);
    historyBefore.value = result.before;
  });
}

function historyValue(entry: History, key: string) {
  const data = entry.details.record;
  if (!data || typeof data !== "object") return "";
  const value = (data as Record<string, unknown>)[key];
  return typeof value === "string" || typeof value === "number"
    ? String(value)
    : "";
}
</script>

<template>
  <div class="tasks service-workspace mx-auto max-w-5xl space-y-4">
    <header class="flex flex-wrap items-start justify-between gap-3">
      <div>
        <a v-if="path" :href="`#${module}`" class="task-link text-sm"
          >Back to {{ module }}</a
        >
        <p v-if="record" class="text-muted text-sm">
          {{ record.record.reference }}
        </p>
        <h1
          ref="heading"
          tabindex="-1"
          class="text-3xl font-bold wrap-anywhere"
        >
          {{
            record?.record.title ??
            (path === "new"
              ? `New ${label.toLowerCase()}`
              : path
                ? `${label} details`
                : caption(module))
          }}
        </h1>
        <p v-if="!path" class="text-muted mt-2 text-sm">
          {{
            {
              problems: "Investigations, known errors and workarounds.",
              changes: "Change planning, reviews and implementation.",
              findings: "Assessment evidence, remediation and verification.",
              risks: "Assessments, treatment and review obligations.",
            }[module]
          }}
        </p>
      </div>
      <a v-if="!path" :href="`#${module}/new`" class="task-primary"
        >New {{ label.toLowerCase() }}</a
      >
      <button
        v-else-if="record && !editing && editable"
        class="task-secondary"
        type="button"
        @click="
          newDraft(record);
          editing = true;
        "
      >
        Edit {{ label.toLowerCase() }}
      </button>
    </header>
    <p
      v-if="error"
      ref="errorMessage"
      class="task-panel"
      role="alert"
      tabindex="-1"
    >
      {{ error }}
      <button class="task-secondary" type="button" @click="reloadRecord">
        {{ editing ? "Discard edits and reload" : "Reload" }}
      </button>
    </p>
    <p v-if="loading" role="status">Loading {{ module }}…</p>

    <template v-if="!path">
      <form
        class="task-panel grid gap-3 sm:grid-cols-2 lg:grid-cols-4"
        aria-label="Service record filters"
        @submit.prevent="apply()"
      >
        <label :for="`${module}-search`"
          >Search <input :id="`${module}-search`" v-model="q" maxlength="160"
        /></label>
        <label :for="`${module}-status-filter`"
          >Status
          <select :id="`${module}-status-filter`" v-model="statusFilter">
            <option value="">All statuses</option>
            <option v-for="state in statuses" :key="state" :value="state">
              {{ caption(state) }}
            </option>
          </select></label
        >
        <label :for="`${module}-priority-filter`"
          >{{ priorityLabel }}
          <select :id="`${module}-priority-filter`" v-model="priorityFilter">
            <option value="">All</option>
            <option v-for="level in priorities" :key="level" :value="level">
              {{ caption(level) }}
            </option>
          </select></label
        >
        <label v-if="!problem" for="change-type-filter"
          >{{ typeLabel }}
          <select id="change-type-filter" v-model="typeFilter">
            <option value="">All types</option>
            <option v-for="type in typeOptions" :key="type" :value="type">
              {{ caption(type) }}
            </option>
          </select></label
        >
        <div v-if="finding">
          <label for="governance-source-filter">Source</label>
          <select id="governance-source-filter" v-model="sourceFilter">
            <option value="">All sources</option>
            <option v-for="source in sources" :key="source" :value="source">
              {{ caption(source) }}
            </option>
          </select>
        </div>
        <div v-if="governance">
          <label for="governance-due-filter">Deadlines and reviews</label>
          <select id="governance-due-filter" v-model="dueFilter">
            <option value="">All dates</option>
            <option value="overdue">
              {{ finding ? "Overdue remediation" : "Overdue treatment" }}
            </option>
            <template v-if="risk">
              <option value="review_due">Review due or overdue</option>
              <option value="review_upcoming">
                Reviews in the next seven Manila dates
              </option>
              <option value="review_queue">Upcoming and overdue reviews</option>
            </template>
          </select>
        </div>
        <label class="flex items-center gap-2" :for="`${module}-mine`"
          ><input :id="`${module}-mine`" v-model="mine" type="checkbox" />
          Assigned to me</label
        >
        <p
          v-if="filters.some((key) => applied.get(key) === 'true')"
          class="text-muted self-center text-sm"
        >
          {{
            filters
              .filter((key) => applied.get(key) === "true")
              .map(caption)
              .join(" · ")
          }}
        </p>
        <div class="flex flex-wrap gap-2">
          <button class="task-primary">Apply filters</button
          ><button type="button" class="task-secondary" @click="apply(true)">
            Clear filters
          </button>
        </div>
      </form>
      <section
        v-if="list && !loading && !error"
        class="record-surface"
        :aria-label="`${label} results`"
      >
        <p v-if="!list.items.length" class="workspace-message">
          No matching records.
        </p>
        <ul v-else class="divide-line divide-y">
          <li
            v-for="item in list.items"
            :key="item.id"
            class="hover:bg-subtle grid items-center gap-2 px-4 py-3 sm:grid-cols-[minmax(0,1.15fr)_minmax(0,1fr)]"
          >
            <a class="task-link wrap-anywhere" :href="`#${module}/${item.id}`"
              >{{ item.reference }} · {{ item.title }}</a
            >
            <div class="flex flex-wrap gap-1">
              <StatusBadge :variant="statusTone(item.status)">{{
                caption(item.status)
              }}</StatusBadge
              ><StatusBadge>{{ caption(item.priority) }}</StatusBadge
              ><StatusBadge v-if="item.change_type">{{
                caption(item.change_type)
              }}</StatusBadge
              ><StatusBadge v-if="item.category || item.strategy">{{
                caption(item.category ?? item.strategy ?? "")
              }}</StatusBadge
              ><span v-if="item.deadline" class="text-muted text-sm"
                >Due {{ item.deadline }}</span
              ><span v-if="item.review_date" class="text-muted text-sm"
                >Review {{ item.review_date }}</span
              ><StatusBadge v-if="item.review" variant="destructive">{{
                item.review === "prior"
                  ? "Approval required"
                  : "Retrospective review due"
              }}</StatusBadge>
            </div>
          </li>
        </ul>
        <div class="border-line flex items-center gap-2 border-t px-4 py-2">
          <button
            type="button"
            class="task-secondary"
            :disabled="list.page === 1"
            @click="load(list.page - 1)"
          >
            Previous</button
          ><span>Page {{ list.page }}</span
          ><button
            type="button"
            class="task-secondary"
            :disabled="!list.has_next"
            @click="load(list.page + 1)"
          >
            Next
          </button>
        </div>
      </section>
    </template>

    <form
      v-else-if="!loading && (path === 'new' || editing)"
      class="task-panel grid gap-3 sm:grid-cols-2"
      :aria-label="`${record ? 'Edit' : 'New'} ${label.toLowerCase()}`"
      @submit.prevent="save"
    >
      <label for="service-title" class="sm:col-span-2"
        >Title
        <input
          id="service-title"
          v-model="draft.title"
          required
          maxlength="160"
      /></label>
      <label v-if="record" for="service-status"
        >Status
        <select id="service-status" v-model="draft.status" required>
          <option
            v-if="!transitions.includes(String(draft.status))"
            disabled
            :value="draft.status"
          >
            Choose a status
          </option>
          <option v-for="state in transitions" :key="state" :value="state">
            {{ caption(state) }}
          </option>
        </select></label
      >
      <label v-if="problem" for="service-priority"
        >Priority
        <select id="service-priority" v-model="draft.priority">
          <option v-for="level in priorities" :key="level" :value="level">
            {{ caption(level) }}
          </option>
        </select></label
      >
      <template v-if="change">
        <label for="service-type"
          >Change type
          <select
            id="service-type"
            v-model="draft.change_type"
            :disabled="frozen"
          >
            <option v-for="type in types" :key="type" :value="type">
              {{ caption(type) }}
            </option>
          </select></label
        >
        <label for="service-risk"
          >Risk
          <select id="service-risk" v-model="draft.risk" :disabled="frozen">
            <option v-for="risk in priorities" :key="risk" :value="risk">
              {{ caption(risk) }}
            </option>
          </select></label
        >
        <label for="service-start"
          >Planned start (Asia/Manila)
          <input
            id="service-start"
            v-model="draft.planned_start_local"
            type="datetime-local"
            :disabled="frozen"
        /></label>
        <label for="service-end"
          >Planned end (Asia/Manila)
          <input
            id="service-end"
            v-model="draft.planned_end_local"
            type="datetime-local"
            :disabled="frozen"
        /></label>
        <template v-if="draft.change_type === 'standard'">
          <label for="service-procedure"
            >Procedure reference
            <input
              id="service-procedure"
              v-model="draft.procedure_reference"
              maxlength="200"
              :disabled="frozen"
          /></label>
          <label
            for="service-procedure-confirmed"
            class="flex items-center gap-2"
            ><input
              id="service-procedure-confirmed"
              v-model="procedureConfirmed"
              type="checkbox"
              :disabled="frozen"
            />
            Documented, repeatable and pre-authorized</label
          >
        </template>
        <p
          v-if="draft.change_type === 'emergency'"
          class="text-muted text-sm sm:col-span-2"
        >
          Emergency implementation can begin immediately with documented
          justification. An independent retrospective review is due after the
          outcome is recorded.
        </p>
      </template>
      <template v-if="finding">
        <div
          v-for="field in [
            { key: 'category', label: 'Category', options: categories },
            { key: 'source', label: 'Source', options: sources },
            { key: 'severity', label: 'Severity', options: priorities },
          ]"
          :key="field.key"
        >
          <label :for="`governance-${field.key}`">{{ field.label }}</label>
          <select :id="`governance-${field.key}`" v-model="draft[field.key]">
            <option
              v-for="option in field.options"
              :key="option"
              :value="option"
            >
              {{ caption(option) }}
            </option>
          </select>
        </div>
        <div>
          <label for="governance-source-reference"
            >Source document reference</label
          >
          <input
            id="governance-source-reference"
            v-model="draft.source_reference"
            maxlength="200"
          />
        </div>
      </template>
      <template v-if="risk">
        <div v-for="rating in riskRatings" :key="rating.key">
          <label :for="`governance-${rating.key}`">{{ rating.label }}</label>
          <select
            :id="`governance-${rating.key}`"
            v-model="draft[rating.key]"
            :disabled="rating.initial && Boolean(record?.record.assessed_at)"
          >
            <option v-if="!rating.initial" value="">Unassessed</option>
            <option v-for="value in ratings" :key="value" :value="value">
              {{ value }}
            </option>
          </select>
        </div>
        <div>
          <label for="governance-strategy">Treatment strategy</label>
          <select id="governance-strategy" v-model="draft.strategy">
            <option
              v-for="strategy in strategies"
              :key="strategy"
              :value="strategy"
            >
              {{ caption(strategy) }}
            </option>
          </select>
        </div>
        <div>
          <label for="governance-review-date">Review date (Asia/Manila)</label>
          <input
            id="governance-review-date"
            v-model="draft.review_date"
            type="date"
          />
        </div>
        <p class="text-muted text-sm sm:col-span-2">
          Scores are likelihood × impact. Record assessment notes before
          treatment. For acceptance, enter justification and a review date. To
          close, record the treatment outcome and both residual ratings.
        </p>
      </template>
      <div v-if="governance">
        <label for="governance-deadline"
          >{{
            finding ? "Remediation deadline" : "Treatment deadline"
          }}
          (Asia/Manila)</label
        >
        <input id="governance-deadline" v-model="draft.deadline" type="date" />
      </div>
      <fieldset :disabled="frozen" class="sm:col-span-2">
        <legend class="font-medium">Assignees (up to two)</legend>
        <p v-if="assignmentError" role="alert">{{ assignmentError }}</p>
        <label
          v-for="person in assignees"
          :key="person.id"
          :for="`service-staff-${person.id}`"
          class="flex items-center gap-2"
          ><input
            :id="`service-staff-${person.id}`"
            v-model="chosenStaff"
            type="checkbox"
            :value="person.id"
            :disabled="
              chosenStaff.length >= 2 && !chosenStaff.includes(person.id)
            "
          />
          {{ person.username }}</label
        >
      </fieldset>
      <p
        v-if="change"
        id="service-validation-help"
        class="text-muted text-sm sm:col-span-2"
      >
        To complete this change, enter validation results or attach validation
        evidence after recording the start of implementation.
      </p>
      <label
        v-for="(text, key) in longFields"
        :key="key"
        :for="`service-${key}`"
        class="sm:col-span-2"
        >{{ text }}
        <textarea
          :id="`service-${key}`"
          v-model="draft[key]"
          :required="key === 'description'"
          :aria-describedby="
            key === 'validation' ? 'service-validation-help' : undefined
          "
          :disabled="
            frozen &&
            [
              'justification',
              'risk_assessment',
              'impact',
              'implementation_plan',
              'rollback_plan',
            ].includes(String(key))
          "
          rows="3"
          maxlength="8000"
        />
      </label>
      <div class="flex gap-2">
        <button
          class="task-primary"
          :disabled="busy || Boolean(assignmentError)"
        >
          {{
            record ? "Save changes" : `Create ${label.toLowerCase()}`
          }}</button
        ><button
          v-if="record"
          type="button"
          class="task-secondary"
          @click="editing = false"
        >
          Cancel editing
        </button>
      </div>
    </form>

    <template v-else-if="record && !loading">
      <section
        class="workspace-section service-record space-y-3"
        aria-label="Record details"
      >
        <aside
          class="service-properties"
          aria-label="Current record properties"
        >
          <h2 class="mb-2 text-sm font-semibold">Properties</h2>
          <div class="flex flex-wrap gap-2">
            <StatusBadge :variant="statusTone(record.record.status)">{{
              caption(record.record.status)
            }}</StatusBadge
            ><StatusBadge v-if="!risk">{{
              caption(
                String(
                  record.record.priority ??
                    record.record.risk ??
                    record.record.severity,
                ),
              )
            }}</StatusBadge
            ><StatusBadge v-if="record.record.change_type">{{
              caption(String(record.record.change_type))
            }}</StatusBadge>
          </div>
          <p class="text-muted mt-2 text-sm">
            Assigned to {{ names(record.assignees) }}
          </p>
        </aside>
        <dl class="space-y-3">
          <template v-if="governance">
            <div v-for="(text, key) in governanceDetails" :key="key">
              <template v-if="record.record[key]">
                <dt class="font-semibold">{{ text }}</dt>
                <dd class="wrap-anywhere">
                  {{
                    key === "category" || key === "source" || key === "strategy"
                      ? caption(String(record.record[key]))
                      : record.record[key]
                  }}
                </dd>
              </template>
            </div>
          </template>
          <template v-if="risk">
            <div>
              <dt class="font-semibold">Initial assessment</dt>
              <dd>
                {{ record.record.initial_likelihood }} ×
                {{ record.record.initial_impact }} =
                {{ record.record.initial_score }} ·
                {{ caption(String(record.record.initial_class)) }}
              </dd>
            </div>
            <div>
              <dt class="font-semibold">Residual assessment</dt>
              <dd v-if="record.record.residual_score">
                {{ record.record.residual_likelihood }} ×
                {{ record.record.residual_impact }} =
                {{ record.record.residual_score }} ·
                {{ caption(String(record.record.residual_class)) }}
              </dd>
              <dd v-else>Unassessed</dd>
            </div>
          </template>
          <template v-for="(text, key) in longFields" :key="key"
            ><div v-if="record.record[key]">
              <dt class="font-semibold">{{ text }}</dt>
              <dd class="whitespace-pre-wrap wrap-anywhere">
                {{ record.record[key] }}
              </dd>
            </div></template
          >
          <div v-if="record.record.procedure_reference">
            <dt class="font-semibold">Procedure reference</dt>
            <dd>{{ record.record.procedure_reference }}</dd>
          </div>
          <div v-if="record.record.planned_start">
            <dt class="font-semibold">Planned window (Asia/Manila)</dt>
            <dd>
              {{ dateTime(String(record.record.planned_start)) }} –
              {{ dateTime(String(record.record.planned_end)) }}
            </dd>
          </div>
          <div v-if="record.record.actual_start">
            <dt class="font-semibold">Actual start (Asia/Manila)</dt>
            <dd>{{ dateTime(record.record.actual_start) }}</dd>
          </div>
          <div v-if="record.record.actual_end">
            <dt class="font-semibold">Actual end (Asia/Manila)</dt>
            <dd>{{ dateTime(record.record.actual_end) }}</dd>
          </div>
        </dl>
        <RiskMatrix
          v-if="
            risk &&
            record.record.initial_likelihood &&
            record.record.initial_impact
          "
          :initial="{
            likelihood: Number(record.record.initial_likelihood),
            impact: Number(record.record.initial_impact),
          }"
          :residual="
            record.record.residual_likelihood && record.record.residual_impact
              ? {
                  likelihood: Number(record.record.residual_likelihood),
                  impact: Number(record.record.residual_impact),
                }
              : undefined
          "
        />
      </section>

      <section
        v-if="record.review"
        class="task-panel space-y-3"
        aria-labelledby="service-review"
      >
        <h2 id="service-review" class="font-semibold">Peer review</h2>
        <p v-if="record.review.outstanding" role="status">
          <StatusBadge variant="destructive">{{
            record.review.outstanding === "prior"
              ? "Peer approval required"
              : "Retrospective review due"
          }}</StatusBadge>
        </p>
        <p
          v-if="record.review.outstanding && !record.review.can_review"
          class="text-muted text-sm"
        >
          A staff member independent of submission, the current plan revision
          and implementation must record this review.
        </p>
        <p
          v-else-if="
            !record.review.outstanding && !record.review.history.length
          "
          class="text-muted text-sm"
        >
          No review recorded.
        </p>
        <form
          v-if="record.review.can_review"
          class="space-y-2"
          aria-label="Record peer review"
          @submit.prevent="decide"
        >
          <div>
            <label for="service-decision">Decision</label>
            <select id="service-decision" v-model="pendingReview.decision">
              <option value="approved">Approve</option>
              <option value="rejected">Reject</option>
            </select>
          </div>
          <div>
            <label for="service-review-comment">Review comments</label>
            <textarea
              id="service-review-comment"
              v-model="pendingReview.comment"
              required
              maxlength="4000"
              rows="3"
            />
          </div>
          <button :disabled="busy" class="task-primary">Record decision</button>
        </form>
        <ol class="space-y-2">
          <li v-for="review in record.review.history" :key="review.id">
            <strong>{{ caption(review.decision) }}</strong> ·
            {{ caption(review.phase) }} review · {{ review.reviewer }} ·
            {{ dateTime(review.reviewed_at) }} · Revision {{ review.revision }}
            <p class="whitespace-pre-wrap wrap-anywhere">
              {{ review.comment }}
            </p>
          </li>
        </ol>
      </section>

      <section class="task-panel space-y-3" aria-labelledby="service-related">
        <h2 id="service-related" class="font-semibold">Related records</h2>
        <ul class="space-y-2">
          <li
            v-for="row in linkRows"
            :key="`${row.kind}:${row.id}`"
            class="flex flex-wrap items-center gap-2"
          >
            <a :href="relatedHref(row)" class="task-link wrap-anywhere"
              >{{ row.reference ?? labels[row.kind] }} · {{ row.title }}</a
            ><button
              type="button"
              class="task-secondary"
              :aria-label="`Unlink ${row.title}`"
              :disabled="busy"
              @click="setLink(row, false)"
            >
              Unlink
            </button>
          </li>
        </ul>
        <p v-if="!linkRows.length" class="text-muted text-sm">
          No related records.
        </p>
        <form
          class="flex flex-wrap items-end gap-2"
          aria-label="Find related record"
          @submit.prevent="search"
        >
          <label for="service-related-kind"
            >Record type
            <select
              id="service-related-kind"
              v-model="searchKind"
              @change="
                searchRows = [];
                searchDone = false;
              "
            >
              <option v-for="kind in allowedLinks" :key="kind" :value="kind">
                {{ labels[kind] }}
              </option>
            </select></label
          >
          <label for="service-related-search"
            >Title or reference
            <input
              id="service-related-search"
              v-model="searchTerm"
              maxlength="160"
              required /></label
          ><button class="task-secondary" :disabled="busy">Find record</button>
        </form>
        <p v-if="searchDone && !searchRows.length" class="text-muted text-sm">
          No unlinked results. Refine the search.
        </p>
        <ul class="space-y-2">
          <li
            v-for="row in searchRows"
            :key="row.id"
            class="flex flex-wrap items-center gap-2"
          >
            <a :href="relatedHref(row)" class="task-link wrap-anywhere"
              >{{ row.reference ?? labels[row.kind] }} · {{ row.title }}</a
            ><button
              type="button"
              class="task-secondary"
              :aria-label="`Link ${row.title}`"
              :disabled="busy"
              @click="setLink(row, true)"
            >
              Link
            </button>
          </li>
        </ul>
      </section>

      <section class="task-panel space-y-3" aria-labelledby="service-evidence">
        <h2 id="service-evidence" class="font-semibold">
          {{ change ? "Validation evidence" : "Evidence attachments" }}
        </h2>
        <p v-if="change" class="text-muted text-sm">
          Only files attached after implementation starts count toward
          completion. Earlier attachments stay available for reference.
        </p>
        <p v-if="!record.evidence.length" class="text-muted text-sm">
          No evidence attached.
        </p>
        <ul class="space-y-2">
          <li v-for="item in record.evidence" :key="item.id">
            <a
              :href="`/api/${endpoint()}/evidence/${item.id}`"
              class="task-link wrap-anywhere"
              >{{ item.filename }}</a
            >
            · {{ item.actor }} · {{ dateTime(item.uploaded_at) }}
          </li>
        </ul>
        <form
          class="flex flex-wrap items-end gap-2"
          aria-label="Upload evidence"
          @submit.prevent="upload"
        >
          <label for="service-file"
            >Evidence file (up to 25 MB)<input
              id="service-file"
              ref="file"
              type="file"
              required
              accept=".pdf,.png,.jpg,.jpeg,.txt,.log,.csv" /></label
          ><button class="task-secondary" :disabled="busy">
            Attach evidence
          </button>
        </form>
      </section>

      <section
        class="workspace-section space-y-3"
        aria-labelledby="service-history"
      >
        <h2 id="service-history" class="font-semibold">Activity history</h2>
        <ol class="space-y-2">
          <li v-for="entry in historyRows" :key="entry.id">
            <strong>{{ caption(entry.event) }}</strong> · {{ entry.actor }} ·
            {{ dateTime(entry.occurred_at) }}
            <details class="mt-1">
              <summary>Recorded details</summary>
              <dl
                v-if="
                  entry.details.record &&
                  typeof entry.details.record === 'object'
                "
                class="mt-1 space-y-2"
              >
                <template v-if="risk">
                  <div>
                    <dt class="font-medium">Initial assessment</dt>
                    <dd>
                      {{ historyValue(entry, "initial_likelihood") }} ×
                      {{ historyValue(entry, "initial_impact") }} =
                      {{ historyValue(entry, "initial_score") }} ·
                      {{ caption(historyValue(entry, "initial_class")) }}
                    </dd>
                  </div>
                  <div>
                    <dt class="font-medium">Residual assessment</dt>
                    <dd v-if="historyValue(entry, 'residual_score')">
                      {{ historyValue(entry, "residual_likelihood") }} ×
                      {{ historyValue(entry, "residual_impact") }} =
                      {{ historyValue(entry, "residual_score") }} ·
                      {{ caption(historyValue(entry, "residual_class")) }}
                    </dd>
                    <dd v-else>Unassessed</dd>
                  </div>
                  <div v-if="historyValue(entry, 'review_date')">
                    <dt class="font-medium">Review date (Asia/Manila)</dt>
                    <dd>{{ historyValue(entry, "review_date") }}</dd>
                  </div>
                </template>
                <template v-for="(text, key) in longFields" :key="key"
                  ><div v-if="historyValue(entry, String(key))">
                    <dt class="font-medium">{{ text }}</dt>
                    <dd class="whitespace-pre-wrap wrap-anywhere">
                      {{ historyValue(entry, String(key)) }}
                    </dd>
                  </div></template
                >
              </dl>
              <p v-else-if="entry.details.kind">
                {{ caption(String(entry.details.kind)) }} #{{
                  entry.details.id
                }}
              </p>
              <p v-else-if="entry.details.filename">
                {{ entry.details.filename }}
              </p>
            </details>
          </li>
        </ol>
        <button
          v-if="historyBefore"
          type="button"
          :disabled="busy"
          class="task-secondary"
          @click="older"
        >
          Load older activity
        </button>
      </section>
    </template>
  </div>
</template>
