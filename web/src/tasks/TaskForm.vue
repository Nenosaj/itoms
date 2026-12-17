<script setup lang="ts">
import { onMounted, reactive, ref } from "vue";
import {
  priorities,
  statuses,
  type Assignee,
  type Fields,
  type Status,
  type TaskDetail,
} from "./api";

const props = defineProps<{
  task?: TaskDetail;
  assignees: Assignee[];
  busy: boolean;
  subtask?: boolean;
}>();
const emit = defineEmits<{
  save: [fields: Fields, status: Status, reason: string | null];
}>();
const initial = props.task;
const fields = reactive<Fields>({
  title: initial?.title ?? "",
  description: initial?.description ?? "",
  priority: initial?.priority ?? "medium",
  deadline: initial?.deadline ?? null,
  assignee_ids: initial?.assignees.map((person) => person.id) ?? [],
});
const status = ref<Status>(initial?.status ?? "open");
const reason = ref("");
const titleInput = ref<HTMLInputElement>();
onMounted(() => {
  if (props.subtask) titleInput.value?.focus();
});
</script>

<template>
  <form
    class="task-panel grid gap-4 sm:grid-cols-2"
    aria-label="Task form"
    @submit.prevent="
      emit(
        'save',
        { ...fields, deadline: fields.deadline || null },
        status,
        status === 'cancelled' ? reason : null,
      )
    "
  >
    <label class="sm:col-span-2"
      >Title
      <input
        id="task-edit-title"
        ref="titleInput"
        v-model="fields.title"
        :readonly="Boolean(initial?.maintenance)"
        required
        maxlength="160"
    /></label>
    <label class="sm:col-span-2"
      >Description
      <textarea
        id="task-edit-description"
        v-model="fields.description"
        :readonly="Boolean(initial?.maintenance)"
        rows="4"
        maxlength="8000"
      />
    </label>
    <div>
      <label for="task-edit-priority">Priority</label>
      <select
        id="task-edit-priority"
        v-model="fields.priority"
        :disabled="Boolean(initial?.maintenance)"
      >
        <option
          v-for="(caption, value) in priorities"
          :key="value"
          :value="value"
        >
          {{ caption }}
        </option>
      </select>
    </div>
    <div>
      <label for="task-edit-deadline">Deadline (optional)</label>
      <input
        id="task-edit-deadline"
        v-model="fields.deadline"
        :disabled="Boolean(initial?.maintenance)"
        type="date"
        min="0001-01-01"
        max="9999-12-31"
        aria-describedby="task-deadline-help"
      />
      <p id="task-deadline-help" class="text-muted mt-1 text-sm">
        All day, Asia/Manila.
      </p>
    </div>
    <div v-if="initial">
      <label for="task-edit-status">Status</label>
      <select id="task-edit-status" v-model="status">
        <option
          v-for="value in initial.allowed_statuses"
          :key="value"
          :value="value"
        >
          {{
            initial.status === "done" && value === "open"
              ? "Open (reopen)"
              : statuses[value]
          }}
        </option>
      </select>
      <ul
        v-if="
          initial.transition_reasons &&
          Object.keys(initial.transition_reasons).length
        "
        class="text-muted mt-2 space-y-1 text-sm"
      >
        <li
          v-for="(explanation, unavailable) in initial.transition_reasons"
          :key="unavailable"
        >
          {{ statuses[unavailable] }} · {{ explanation }}
        </li>
      </ul>
    </div>
    <label v-if="status === 'cancelled'" class="sm:col-span-2"
      >Cancellation reason
      <textarea
        id="task-edit-cancellation-reason"
        v-model="reason"
        rows="2"
        required
        maxlength="1000"
      />
    </label>
    <fieldset
      class="min-w-0 sm:col-span-2"
      :disabled="Boolean(initial?.maintenance)"
    >
      <legend class="font-medium">Assignees (optional, up to two)</legend>
      <p v-if="!assignees.length" class="text-muted mt-1 text-sm">
        No eligible IT accounts.
      </p>
      <div class="mt-2 flex flex-wrap gap-x-4 gap-y-2">
        <label
          v-for="person in assignees"
          :key="person.id"
          class="flex items-center gap-2 break-all"
        >
          <input
            :id="`task-edit-assignee-${person.id}`"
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
    <slot />
    <button class="task-primary w-fit" :disabled="busy">
      {{
        busy
          ? "Saving…"
          : initial
            ? "Save task"
            : subtask
              ? "Create subtask"
              : "Create task"
      }}
    </button>
  </form>
</template>
