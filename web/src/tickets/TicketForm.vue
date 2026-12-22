<script setup lang="ts">
import { computed, reactive, ref } from "vue";
import {
  kinds,
  statuses,
  type Fields,
  type Status,
  type Options,
  type Ticket,
} from "./api";

const props = defineProps<{
  mode: "quick" | "standard" | "edit";
  ticket?: Ticket;
  options: Options;
  busy: boolean;
}>();
const emit = defineEmits<{
  save: [fields: Fields, status: Status];
}>();
const original = props.ticket;
const quick = props.mode === "quick";
const fields = reactive<Fields>({
  title: original?.title ?? "",
  description: original?.description ?? "",
  kind: original?.kind ?? "incident",
  requester: original?.requester ?? "",
  department: original?.department ?? "",
  category: original?.category ?? "General",
  asset_reference: original?.asset_reference ?? "",
  impact: original ? original.impact : quick ? null : 2,
  urgency: original ? original.urgency : quick ? null : 2,
  priority_override: original?.priority_override ?? null,
  override_reason: original?.override_reason ?? "",
  pending_reason: original?.pending_reason ?? "",
  resolution_notes: original?.resolution_notes ?? "",
  assignee_ids: original?.assignees.map((person) => person.id) ?? [],
});
const status = ref<Status>(original?.status ?? (quick ? "resolved" : "open"));
const destinations: Record<Status, Status[]> = {
  open: ["in_progress", "pending", "resolved", "cancelled"],
  in_progress: ["pending", "resolved", "cancelled"],
  pending: ["in_progress", "resolved", "cancelled"],
  resolved: ["closed", "reopened"],
  closed: ["reopened"],
  reopened: ["in_progress", "pending", "resolved", "cancelled"],
  cancelled: ["reopened"],
};
const allowed = original
  ? [original.status, ...destinations[original.status]]
  : [];
const calculated = computed(() =>
  fields.impact && fields.urgency
    ? Math.min(4, fields.impact + fields.urgency - 1)
    : 4,
);
const optionalMatrix = quick || original?.quick;
const expanded = ref(!quick);

function submit() {
  emit(
    "save",
    {
      ...fields,
      override_reason:
        fields.priority_override === null ? null : fields.override_reason,
    },
    status.value,
  );
}
</script>

<template>
  <form class="space-y-5" @submit.prevent="submit">
    <fieldset :disabled="busy" class="grid min-w-0 gap-4 sm:grid-cols-2">
      <label class="sm:col-span-2"
        >Title <input v-model="fields.title" required maxlength="160"
      /></label>
      <label class="sm:col-span-2"
        >Description
        <textarea
          v-model="fields.description"
          rows="3"
          required
          maxlength="8000"
        />
      </label>
      <label
        >Requester name
        <input v-model="fields.requester" required maxlength="120"
      /></label>
      <label
        >Department <input v-model="fields.department" required maxlength="120"
      /></label>
      <div>
        <label for="ticket-kind">Classification</label
        ><select id="ticket-kind" v-model="fields.kind">
          <option v-for="(label, key) in kinds" :key="key" :value="key">
            {{ label }}
          </option>
        </select>
      </div>
      <div>
        <label for="ticket-category">Category</label
        ><select id="ticket-category" v-model="fields.category" required>
          <option v-for="category in options.categories" :key="category">
            {{ category }}
          </option>
        </select>
      </div>
      <div v-if="original">
        <label for="ticket-status">Status</label
        ><select id="ticket-status" v-model="status">
          <option v-for="key in allowed" :key="key" :value="key">
            {{ statuses[key] }}
          </option>
        </select>
      </div>
      <label v-if="status === 'pending'" class="sm:col-span-2"
        >Pending reason
        <textarea
          v-model="fields.pending_reason"
          rows="2"
          required
          maxlength="1000"
        />
      </label>
      <label
        v-if="status === 'resolved' || status === 'closed'"
        class="sm:col-span-2"
        >Resolution notes
        <textarea
          v-model="fields.resolution_notes"
          rows="3"
          required
          maxlength="4000"
        />
      </label>
    </fieldset>

    <button
      v-if="quick && !expanded"
      type="button"
      class="ui-button ui-button-secondary"
      @click="expanded = true"
    >
      Add optional details
    </button>
    <fieldset
      v-if="expanded"
      :disabled="busy"
      class="grid min-w-0 gap-4 sm:grid-cols-2"
    >
      <legend class="mb-3 text-base font-semibold">
        Priority and assignment
      </legend>
      <div>
        <label for="ticket-impact">Impact</label
        ><select
          id="ticket-impact"
          v-model="fields.impact"
          :required="!optionalMatrix"
        >
          <option v-if="optionalMatrix" :value="null">Unspecified</option>
          <option :value="1">High</option>
          <option :value="2">Medium</option>
          <option :value="3">Low</option>
        </select>
      </div>
      <div>
        <label for="ticket-urgency">Urgency</label
        ><select
          id="ticket-urgency"
          v-model="fields.urgency"
          :required="!optionalMatrix"
        >
          <option v-if="optionalMatrix" :value="null">Unspecified</option>
          <option :value="1">High</option>
          <option :value="2">Medium</option>
          <option :value="3">Low</option>
        </select>
      </div>
      <div>
        <label for="ticket-priority-override">Priority override</label
        ><select
          id="ticket-priority-override"
          v-model="fields.priority_override"
        >
          <option :value="null">Use calculated P{{ calculated }}</option>
          <option v-for="level in 4" :key="level" :value="level">
            P{{ level }}
          </option>
        </select>
      </div>
      <label v-if="fields.priority_override !== null"
        >Priority justification
        <textarea
          v-model="fields.override_reason"
          rows="2"
          required
          maxlength="1000"
        />
      </label>
      <fieldset class="min-w-0 sm:col-span-2">
        <legend>Assignees (up to two)</legend>
        <div class="mt-2 flex flex-wrap gap-x-4 gap-y-2">
          <label
            v-for="person in options.assignees"
            :key="person.id"
            class="flex items-center gap-2 break-all"
          >
            <input
              v-model="fields.assignee_ids"
              :value="person.id"
              type="checkbox"
              :disabled="
                fields.assignee_ids.length >= 2 &&
                !fields.assignee_ids.includes(person.id)
              "
            />
            {{ person.username }}
          </label>
        </div>
      </fieldset>
      <label class="sm:col-span-2"
        >External asset reference (optional)
        <input v-model="fields.asset_reference" maxlength="300" />
      </label>
    </fieldset>
    <div class="flex flex-wrap gap-3">
      <button class="ui-button ui-button-primary" :disabled="busy">
        {{
          busy
            ? "Saving…"
            : original
              ? "Save changes"
              : quick
                ? "Create resolved ticket"
                : "Create open ticket"
        }}
      </button>
      <a v-if="!original" class="ui-button ui-button-secondary" href="#tickets"
        >Cancel</a
      >
    </div>
  </form>
</template>
