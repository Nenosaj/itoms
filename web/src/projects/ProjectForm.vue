<script setup lang="ts">
import { onMounted, reactive, ref } from "vue";
import { priorities, type Assignee, type Priority } from "../tasks/api";
import {
  projectStatuses,
  type MilestoneDetail,
  type ProjectDetail,
  type ProjectStatus,
} from "./api";

const props = defineProps<{
  milestone: boolean;
  item?: ProjectDetail | MilestoneDetail;
  assignees: Assignee[];
  busy: boolean;
}>();
const emit = defineEmits<{ save: [fields: object]; cancel: [] }>();
const project =
  props.item && "reference" in props.item ? props.item : undefined;
const fields = reactive({
  title: props.item?.title ?? "",
  description: props.item?.description ?? "",
  deadline: props.item?.deadline ?? "",
  start_date: project?.start_date ?? "",
  priority: project?.priority ?? ("medium" as Priority),
  assignee_ids: project?.assignees.map(({ id }) => id) ?? [],
});
const status = ref<ProjectStatus>(props.item?.allowed_statuses[0] ?? "planned");
const reason = ref("");
const titleInput = ref<HTMLInputElement>();
onMounted(() => titleInput.value?.focus());

function save() {
  const work = {
    title: fields.title,
    description: fields.description,
    deadline: fields.deadline || null,
  };
  emit("save", {
    ...work,
    ...(props.milestone
      ? {}
      : {
          start_date: fields.start_date || null,
          priority: fields.priority,
          assignee_ids: fields.assignee_ids,
        }),
    ...(props.item
      ? {
          version: props.item.version,
          status: status.value,
          cancellation_reason:
            status.value === "cancelled" ? reason.value : null,
        }
      : {}),
  });
}
</script>

<template>
  <form
    class="task-panel space-y-3"
    :aria-label="milestone ? 'Milestone form' : 'Project form'"
    @submit.prevent="save"
  >
    <fieldset :disabled="busy" class="min-w-0 space-y-3">
      <label for="project-work-title"
        >Title
        <input
          id="project-work-title"
          ref="titleInput"
          v-model="fields.title"
          required
          maxlength="160"
        />
      </label>
      <label for="project-work-description"
        >Description
        <textarea
          id="project-work-description"
          v-model="fields.description"
          maxlength="8000"
          rows="4"
        />
      </label>
      <div class="grid gap-3 sm:grid-cols-2">
        <div v-if="!milestone">
          <label for="project-work-priority">Priority</label>
          <select id="project-work-priority" v-model="fields.priority">
            <option v-for="(label, id) in priorities" :key="id" :value="id">
              {{ label }}
            </option>
          </select>
        </div>
        <label v-if="!milestone" for="project-work-start"
          >Start date (optional)
          <input
            id="project-work-start"
            v-model="fields.start_date"
            type="date"
          />
        </label>
        <label for="project-work-deadline"
          >Deadline (optional)
          <input
            id="project-work-deadline"
            v-model="fields.deadline"
            type="date"
            :min="fields.start_date || undefined"
          />
        </label>
        <div v-if="item">
          <label for="project-work-status">Status</label>
          <select id="project-work-status" v-model="status">
            <option
              v-for="next in item.allowed_statuses"
              :key="next"
              :value="next"
            >
              {{
                item.status === "completed"
                  ? "In Progress (reopen)"
                  : projectStatuses[next]
              }}
            </option>
          </select>
        </div>
      </div>
      <p v-if="item?.closure_blocked" class="text-muted text-sm">
        Finish or cancel all member
        {{ milestone ? "tasks" : "tasks and milestones" }} before closing.
      </p>
      <label v-if="status === 'cancelled'" for="project-work-reason"
        >Cancellation reason
        <textarea
          id="project-work-reason"
          v-model="reason"
          required
          maxlength="1000"
        />
      </label>
      <fieldset v-if="!milestone" class="space-y-1">
        <legend>IT staff assignments</legend>
        <p v-if="!assignees.length" class="text-muted text-sm">
          No assignees available.
        </p>
        <label
          v-for="assignee in assignees"
          :key="assignee.id"
          :for="'project-assignee-' + assignee.id"
          class="flex items-center gap-2"
        >
          <input
            :id="'project-assignee-' + assignee.id"
            v-model="fields.assignee_ids"
            type="checkbox"
            :value="assignee.id"
            :disabled="
              fields.assignee_ids.length >= 2 &&
              !fields.assignee_ids.includes(assignee.id)
            "
          />
          {{ assignee.username }}
        </label>
      </fieldset>
      <div class="flex flex-wrap gap-2">
        <button class="task-primary">
          {{
            item
              ? item.status === "completed"
                ? "Reopen"
                : "Save changes"
              : milestone
                ? "Create milestone"
                : "Create project"
          }}
        </button>
        <button type="button" class="task-secondary" @click="emit('cancel')">
          Cancel
        </button>
      </div>
    </fieldset>
  </form>
</template>
