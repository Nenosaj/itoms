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
};

export const activityNames = {
  created: "Created",
  edited: "Edited",
  status_changed: "Status changed",
  completed: "Completed",
  reopened: "Reopened",
  cancelled: "Cancelled",
} as const;

export type TaskDetail = TaskSummary & {
  description: string;
  allowed_statuses: Status[];
  activity: {
    id: number;
    event: keyof typeof activityNames;
    actor: string;
    occurred_at: string;
    previous_status: Status | null;
    snapshot: Omit<TaskSummary, "overdue"> & { description: string };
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
