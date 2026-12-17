<script setup lang="ts">
import StatusBadge from "../components/ui/StatusBadge.vue";
import { formatDay } from "../calendar/dates";
import { dateTime } from "../tasks/api";
import { sourceLink, type Entry } from "./api";

defineProps<{ items: Entry[]; today: string; personal: boolean }>();
const types = {
  ticket: "Ticket",
  task: "Task",
  subtask: "Subtask",
  project: "Project",
  milestone: "Milestone",
  problem: "Problem",
  change: "Change",
  finding: "Finding",
  risk: "Risk",
  maintenance_task: "Maintenance task",
  maintenance_schedule: "Maintenance schedule",
};
const actions: Record<string, string> = {
  created: "Created",
  updated: "Updated",
  edited: "Edited",
  status_changed: "Changed status",
  work_update: "Logged work",
  comment: "Commented",
  attachment: "Added an attachment",
  completed: "Completed",
  resolved: "Resolved",
  reopened: "Reopened",
  cancelled: "Cancelled",
  prerequisites_changed: "Changed prerequisites",
  membership_changed: "Changed project membership",
};
const titleCase = (value: string) =>
  value
    .split("_")
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(" ");
</script>

<template>
  <ul class="divide-line divide-y">
    <li
      v-for="row in items"
      :key="row.key"
      class="min-w-0 py-3 first:pt-0 last:pb-0"
    >
      <div class="mb-1 flex flex-wrap items-center gap-1.5">
        <StatusBadge>{{
          row.record_type === "milestone" && personal
            ? "Project milestone"
            : types[row.record_type]
        }}</StatusBadge>
        <StatusBadge
          v-if="row.priority"
          :variant="
            ['1', 'urgent', 'critical'].includes(row.priority)
              ? 'destructive'
              : 'secondary'
          "
        >
          {{
            row.record_type === "ticket"
              ? `P${row.priority}`
              : titleCase(row.priority)
          }}
        </StatusBadge>
        <StatusBadge>{{ titleCase(row.status) }}</StatusBadge>
        <StatusBadge
          v-if="row.action === 'prior' || row.action === 'retrospective'"
          variant="destructive"
        >
          {{
            row.action === "prior"
              ? "Peer approval required"
              : "Retrospective review due"
          }}
        </StatusBadge>
        <StatusBadge v-if="row.blocked" variant="destructive"
          >Blocked</StatusBadge
        >
        <StatusBadge v-if="row.overdue" variant="destructive"
          >Overdue</StatusBadge
        >
        <StatusBadge v-else-if="row.deadline === today">Due today</StatusBadge>
      </div>
      <a :href="sourceLink(row)" class="task-link font-medium wrap-anywhere"
        >{{ row.reference ? `${row.reference} · ` : "" }}{{ row.title }}</a
      >
      <p v-if="row.project_title" class="text-muted mt-1 text-sm wrap-anywhere">
        {{ row.project_title }}
      </p>
      <p v-if="row.deadline" class="text-muted mt-1 text-sm">
        Due <time :datetime="row.deadline">{{ formatDay(row.deadline) }}</time>
      </p>
      <p v-if="row.scheduled_at" class="text-muted mt-1 text-sm">
        Scheduled {{ dateTime(row.scheduled_at) }} (Asia/Manila)
      </p>
      <p v-if="row.progress" class="text-muted mt-1 text-sm">
        {{
          row.progress.eligible
            ? `${row.progress.done} of ${row.progress.eligible} eligible tasks done`
            : "No eligible tasks"
        }}
      </p>
      <p
        v-if="row.occurred_at && row.action"
        class="text-muted mt-1 text-sm wrap-anywhere"
      >
        {{ actions[row.action] ?? titleCase(row.action) }} by {{ row.actor }} ·
        <time :datetime="row.occurred_at">{{ dateTime(row.occurred_at) }}</time>
      </p>
    </li>
  </ul>
</template>
