import { request, type Assignee } from "../tasks/api";

export const recordTypes = {
  task: "Task",
  subtask: "Subtask",
  project: "Project",
  milestone: "Milestone",
  change: "Change",
  finding: "Finding",
  risk: "Risk",
  maintenance_schedule: "Preventive maintenance",
} as const;

export const statusFilters = {
  active_or_completed: "Active + completed",
  active: "Active",
  completed: "Completed",
  cancelled: "Cancelled",
  all: "All statuses",
} as const;

export const entryKinds = {
  task_deadline: "Task deadline",
  subtask_deadline: "Subtask deadline",
  project_start: "Project start",
  project_deadline: "Project deadline",
  milestone_deadline: "Milestone deadline",
  change_window: "Scheduled change",
  remediation_deadline: "Remediation deadline",
  treatment_deadline: "Treatment deadline",
  risk_review: "Risk review",
  maintenance_occurrence: "Maintenance task",
  maintenance_schedule: "Scheduled maintenance",
} as const;

export const entryStatuses = {
  open: "Open",
  planned: "Planned",
  in_progress: "In Progress",
  on_hold: "On Hold",
  done: "Done",
  completed: "Completed",
  cancelled: "Cancelled",
  failed: "Failed",
  rolled_back: "Rolled Back",
  resolved: "Resolved",
  closed: "Closed",
  reopened: "Reopened",
  identified: "Identified",
  assessed: "Assessed",
  treatment_in_progress: "Treatment In Progress",
  monitoring: "Monitoring",
} as const;

export type Filters = {
  record_type: keyof typeof recordTypes | "";
  assignee: string;
  status: keyof typeof statusFilters;
};

export type Entry = {
  id: string;
  record_type: keyof typeof recordTypes | "maintenance_task";
  kind: keyof typeof entryKinds;
  date: string;
  title: string;
  status: keyof typeof entryStatuses;
  overdue: boolean;
  source_id: number;
  project_id: number | null;
  project_title: string | null;
  milestone_id: number | null;
  milestone_title: string | null;
  starts_at: string | null;
  ends_at: string | null;
};

export type CalendarPage = {
  from: string;
  to: string;
  today: string;
  time_zone: "Asia/Manila";
  items: Entry[];
  next_cursor: string | null;
};

export async function loadCalendar(
  query: string,
  signal: AbortSignal,
): Promise<CalendarPage> {
  const response = await fetch(`/api/calendar?${query}`, {
    signal,
    cache: "no-store",
    redirect: "error",
  }).catch(() => {
    throw new Error("The calendar could not be loaded.");
  });
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new Error(body?.error ?? "The calendar could not be loaded.");
  }
  return response.json();
}

export async function loadAssignees(signal: AbortSignal) {
  return (await request<{ assignees: Assignee[] }>("/options", { signal }))
    .assignees;
}

export function sourceLink(entry: Entry) {
  switch (entry.record_type) {
    case "task":
    case "subtask":
      return `#tasks/${entry.source_id}`;
    case "project":
      return `#projects/${entry.source_id}`;
    case "milestone":
      return `#projects/${entry.project_id}/milestones/${entry.source_id}`;
    case "change":
      return `#changes/${entry.source_id}`;
    case "finding":
      return `#findings/${entry.source_id}`;
    case "risk":
      return `#risks/${entry.source_id}`;
    case "maintenance_task":
      return `#tasks/${entry.source_id}`;
    case "maintenance_schedule":
      return `#maintenance/schedules/${entry.source_id}`;
  }
}
