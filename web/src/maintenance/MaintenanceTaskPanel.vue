<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import StatusBadge from "../components/ui/StatusBadge.vue";
import { caption, serviceRequest } from "../service/api";
import { dateTime, jsonBody, type TaskDetail } from "../tasks/api";

const props = defineProps<{ task: TaskDetail }>();
const emit = defineEmits<{ updated: [task: TaskDetail]; reload: [] }>();
const item = computed(() => props.task.maintenance!);
const active = computed(
  () => !["done", "cancelled"].includes(props.task.status),
);
const completed = ref([...item.value.completed_items]);
const notes = ref(item.value.completion_notes);
const action = ref<"skip" | "reschedule" | "reopen">("reschedule");
const reason = ref("");
const date = ref("");
const upload = ref<HTMLInputElement>();
const alert = ref<HTMLElement>();
const busy = ref(false);
const error = ref("");
const base = computed(() => `/api/maintenance/tasks/${props.task.id}`);

async function perform(url: string, options: RequestInit) {
  busy.value = true;
  error.value = "";
  try {
    const updated = await serviceRequest<TaskDetail>(
      url.slice("/api/".length),
      options,
    );
    emit("updated", updated);
  } catch (cause) {
    error.value =
      cause instanceof Error ? cause.message : "The maintenance action failed.";
    await nextTick();
    alert.value?.focus();
  } finally {
    busy.value = false;
  }
}

function saveProgress() {
  return perform(
    base.value,
    jsonBody("PUT", {
      version: props.task.version,
      completed_items: completed.value,
      completion_notes: notes.value,
    }),
  );
}

function dispose() {
  return perform(
    `${base.value}/disposition`,
    jsonBody("POST", {
      version: props.task.version,
      action: props.task.status === "done" ? "reopen" : action.value,
      reason: reason.value,
      date: active.value && action.value === "reschedule" ? date.value : null,
    }),
  );
}

function attach() {
  const file = upload.value?.files?.[0];
  if (!file) return;
  const query = new URLSearchParams({
    name: file.name,
    version: String(props.task.version),
  });
  return perform(`${base.value}/evidence?${query}`, {
    method: "POST",
    body: file,
  });
}
</script>

<template>
  <section
    class="task-panel space-y-4"
    aria-labelledby="maintenance-task-heading"
  >
    <div class="flex flex-wrap items-center gap-3">
      <h2 id="maintenance-task-heading" class="text-lg font-semibold">
        Preventive maintenance
      </h2>
      <a
        class="task-link"
        :href="`#maintenance/schedules/${item.schedule_id}`"
        >{{ item.reference }}</a
      >
      <StatusBadge v-if="task.status === 'cancelled'">Skipped</StatusBadge>
    </div>
    <p>
      {{ item.category }} · Originally scheduled
      {{ item.original_date }} (Asia/Manila)
    </p>
    <p v-if="item.procedure_reference" class="wrap-anywhere">
      Procedure reference: {{ item.procedure_reference }}
    </p>
    <p v-if="error" ref="alert" role="alert" tabindex="-1" class="space-x-2">
      <span>{{ error }}</span>
      <button
        type="button"
        class="task-secondary"
        :disabled="busy"
        @click="emit('reload')"
      >
        Reload Task
      </button>
    </p>

    <form class="space-y-3" @submit.prevent="saveProgress">
      <fieldset :disabled="!active || busy" class="space-y-2">
        <legend class="font-semibold">Checklist</legend>
        <p v-if="!item.checklist.length" class="text-muted">
          No checklist items.
        </p>
        <label
          v-for="(entry, index) in item.checklist"
          :key="index"
          class="flex gap-2 wrap-anywhere"
        >
          <input v-model="completed" type="checkbox" :value="index + 1" />
          <span
            >{{ entry.label }}
            <span v-if="entry.required" class="text-muted"
              >(required)</span
            ></span
          >
        </label>
        <label for="maintenance-notes">Completion notes</label>
        <textarea
          id="maintenance-notes"
          v-model="notes"
          rows="3"
          maxlength="8000"
        />
      </fieldset>
      <template v-if="active">
        <p class="text-muted text-sm">
          Save all required checklist items and completion notes before marking
          this Task Done.
        </p>
        <button class="task-primary" :disabled="busy">
          Save maintenance progress
        </button>
      </template>
    </form>

    <div class="space-y-2">
      <h3 class="font-semibold">Evidence</h3>
      <p v-if="!item.evidence.length" class="text-muted">
        No evidence attached.
      </p>
      <ul v-else class="space-y-1">
        <li v-for="file in item.evidence" :key="file.id" class="wrap-anywhere">
          <a class="task-link" :href="`${base}/evidence/${file.id}`">{{
            file.filename
          }}</a>
          · {{ file.actor }} · {{ dateTime(file.uploaded_at) }}
        </li>
      </ul>
      <form
        v-if="active"
        class="flex flex-wrap items-end gap-2"
        @submit.prevent="attach"
      >
        <div>
          <label for="maintenance-file">Evidence file (up to 25 MiB)</label>
          <input
            id="maintenance-file"
            ref="upload"
            type="file"
            required
            accept=".pdf,.png,.jpg,.jpeg,.txt,.log,.csv"
          />
        </div>
        <button class="task-secondary" :disabled="busy">Attach evidence</button>
      </form>
    </div>

    <details v-if="active || task.status === 'done'" class="space-y-2">
      <summary>
        {{
          task.status === "done" ? "Reopen maintenance" : "Skip or reschedule"
        }}
      </summary>
      <form class="space-y-2" @submit.prevent="dispose">
        <p v-if="task.status === 'done'" class="text-muted">
          Reopening clears the current checklist and notes. Prior completion and
          evidence stay in history.
        </p>
        <div v-else>
          <label for="maintenance-action">Maintenance action</label>
          <select id="maintenance-action" v-model="action">
            <option value="reschedule">Reschedule</option>
            <option value="skip">Skip</option>
          </select>
        </div>
        <div v-if="active && action === 'reschedule'">
          <label for="maintenance-new-date">New date (Asia/Manila)</label>
          <input
            id="maintenance-new-date"
            v-model="date"
            type="date"
            required
          />
        </div>
        <label for="maintenance-reason">Reason</label>
        <textarea
          id="maintenance-reason"
          v-model="reason"
          required
          maxlength="1000"
          rows="2"
        />
        <button class="task-secondary" :disabled="busy">
          {{ task.status === "done" ? "Reopen" : caption(action) }}
        </button>
      </form>
    </details>

    <div class="space-y-2">
      <h3 class="font-semibold">Maintenance history</h3>
      <ul class="space-y-2">
        <li v-for="event in item.activity" :key="event.id">
          <strong>{{ caption(event.event) }}</strong> · {{ event.actor }} ·
          {{ dateTime(event.occurred_at) }}
          <p
            v-if="event.details.reason"
            class="whitespace-pre-wrap wrap-anywhere"
          >
            {{ event.details.reason }}
          </p>
          <p v-if="event.details.previous_date" class="wrap-anywhere">
            {{ event.details.previous_date }} → {{ event.details.date }}
          </p>
          <p
            v-if="event.details.completion_notes"
            class="whitespace-pre-wrap wrap-anywhere"
          >
            {{ event.details.completion_notes }}
          </p>
        </li>
      </ul>
    </div>
  </section>
</template>
