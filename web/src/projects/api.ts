import type { Assignee, Priority } from "../tasks/api";

export const projectStatuses = {
  planned: "Planned",
  in_progress: "In Progress",
  on_hold: "On Hold",
  completed: "Completed",
  cancelled: "Cancelled",
} as const;

export type ProjectStatus = keyof typeof projectStatuses;
export type Membership = {
  project_id: number | null;
  milestone_id: number | null;
};
export type ProjectLink = {
  id: number;
  title: string;
  reference: string;
  status: ProjectStatus;
};
export type MilestoneLink = {
  id: number;
  title: string;
  status: ProjectStatus;
};
export type Work = MilestoneLink & {
  version: number;
  deadline: string | null;
  overdue: boolean;
  eligible_tasks: number;
  done_tasks: number;
  completed_at: string | null;
  completer: string | null;
  cancellation_reason: string | null;
};
export type Project = Work &
  ProjectLink & {
    priority: Priority;
    start_date: string | null;
    assignees: Assignee[];
  };
type Activity = {
  id: number;
  event: keyof typeof projectEvents;
  actor: string;
  occurred_at: string;
  details: {
    previous_status?: ProjectStatus;
    snapshot?: Work & {
      description: string;
      start_date?: string;
      assignees?: Assignee[];
      priority?: Priority;
    };
    task_id?: number;
    previous_membership?: Membership;
    new_membership?: Membership;
  };
};
type DetailFields = {
  description: string;
  activity: Activity[];
  allowed_statuses: ProjectStatus[];
  closure_blocked: boolean;
};
export type ProjectDetail = Project & DetailFields & { milestones: Work[] };
export type MilestoneDetail = Work & DetailFields & { project_id: number };
export type ProjectPage = { items: Project[]; page: number; has_next: boolean };

export const projectEvents = {
  created: "Created",
  edited: "Edited",
  status_changed: "Status changed",
  completed: "Completed",
  reopened: "Reopened",
  cancelled: "Cancelled",
  task_membership_changed: "Task membership changed",
} as const;

export function projectProgress(work: Work) {
  return work.eligible_tasks
    ? `${work.done_tasks} of ${work.eligible_tasks} tasks done (${Math.floor((100 * work.done_tasks) / work.eligible_tasks)}%)`
    : "No eligible tasks";
}

export function membershipLabel(membership: Membership) {
  if (membership.project_id === null) return "No project";
  return `Project #${membership.project_id}${membership.milestone_id === null ? "" : `, milestone #${membership.milestone_id}`}`;
}

export class ProjectError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message);
  }
}

export async function projectRequest<T>(
  path = "",
  init: RequestInit = {},
): Promise<T> {
  const response = await fetch("/api/projects" + path, {
    ...init,
    cache: "no-store",
    redirect: "error",
  });
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new ProjectError(
      body?.error ??
        (response.status === 401
          ? "Sign in to access projects."
          : "The project request failed."),
      response.status,
    );
  }
  return response.json();
}
