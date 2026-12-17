import type { Membership, MilestoneLink, ProjectLink } from "../projects/api";
import type { MaintenanceTask } from "../maintenance/api";

export const statuses = {
  open: "Open",
  in_progress: "In Progress",
  on_hold: "On Hold",
  done: "Done",
  cancelled: "Cancelled",
} as const;

export const priorities = {
  low: "Low",
  medium: "Medium",
  high: "High",
  urgent: "Urgent",
} as const;

export type Status = keyof typeof statuses;
export type Priority = keyof typeof priorities;
export type Assignee = { id: number; username: string };
export type Fields = {
  title: string;
  description: string;
  priority: Priority;
  deadline: string | null;
  assignee_ids: number[];
};

export type TaskSummary = Pick<Fields, "title" | "priority" | "deadline"> & {
  id: number;
  version: number;
  status: Status;
  assignees: Assignee[];
  overdue: boolean;
  creator: string;
  created_at: string;
  completed_at: string | null;
  completer: string | null;
  cancellation_reason: string | null;
  parent_id: number | null;
  child_count: number;
  eligible_children: number;
  done_children: number;
  blocked: boolean;
  project?: ProjectLink | null;
  milestone?: MilestoneLink | null;
};

export type RelatedTask = Pick<TaskSummary, "id" | "title" | "status">;

export function progress(task: TaskSummary) {
  return task.eligible_children
    ? `${task.done_children} of ${task.eligible_children} subtasks done`
    : "No non-cancelled subtasks";
}

export const activityNames = {
  created: "Created",
  edited: "Edited",
  status_changed: "Status changed",
  completed: "Completed",
  reopened: "Reopened",
  cancelled: "Cancelled",
  subtask_added: "Subtask added",
  prerequisites_changed: "Prerequisites changed",
  membership_changed: "Project membership changed",
} as const;

export type TaskDetail = TaskSummary & {
  maintenance?: MaintenanceTask | null;
  description: string;
  allowed_statuses: Status[];
  transition_reasons: Partial<Record<Status, string>>;
  parent: RelatedTask | null;
  children: RelatedTask[];
  prerequisites: RelatedTask[];
  activity: {
    id: number;
    event: keyof typeof activityNames;
    actor: string;
    occurred_at: string;
    previous_status: Status | null;
    snapshot: Pick<
      TaskSummary,
      | "title"
      | "status"
      | "priority"
      | "assignees"
      | "deadline"
      | "cancellation_reason"
    > & { description: string };
    relationship_change?: {
      child_id?: number;
      before?: number[];
      after?: number[];
      previous_membership?: Membership;
      new_membership?: Membership;
    } | null;
  }[];
};

export type TaskPage = {
  items: TaskSummary[];
  page: number;
  has_next: boolean;
  completed_count: number;
};

export class TaskError extends Error {
  constructor(
    message: string,
    public status: number,
    public blockedBy: RelatedTask[] = [],
  ) {
    super(message);
  }
}

export async function request<T>(
  path = "",
  init: RequestInit = {},
): Promise<T> {
  const response = await fetch("/api/tasks" + path, {
    ...init,
    cache: "no-store",
    redirect: "error",
  });
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new TaskError(
      body?.error ??
        (response.status === 401
          ? "Sign in to access tasks."
          : "The task request failed."),
      response.status,
      body?.blocked_by,
    );
  }
  return response.json();
}

export function jsonBody(method: "POST" | "PUT", body: object): RequestInit {
  return {
    method,
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
}

const manilaTime = new Intl.DateTimeFormat("en-PH", {
  timeZone: "Asia/Manila",
  dateStyle: "medium",
  timeStyle: "short",
});

export function dateTime(value: string) {
  return manilaTime.format(new Date(value));
}

export function names(assignees: Assignee[]) {
  return (
    assignees.map((assignee) => assignee.username).join(", ") || "Unassigned"
  );
}
