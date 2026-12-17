export type RecordType =
  | "ticket"
  | "task"
  | "subtask"
  | "project"
  | "problem"
  | "finding"
  | "risk"
  | "maintenance_task"
  | "maintenance_schedule"
  | "change"
  | "milestone";
export type SectionName =
  | "tickets"
  | "tasks"
  | "subtasks"
  | "blocked_tasks"
  | "blocked_subtasks"
  | "projects"
  | "milestones"
  | "overdue"
  | "due_today"
  | "upcoming"
  | "activity"
  | "accomplishments"
  | "contributions"
  | "problems"
  | "changes"
  | "scheduled_changes"
  | "findings"
  | "risks"
  | "elevated_risks"
  | "remediation_overdue"
  | "risk_reviews"
  | "maintenance_upcoming"
  | "maintenance_overdue"
  | "maintenance_completed"
  | "reviews";

export type Entry = {
  key: string;
  record_type: RecordType;
  id: number;
  title: string;
  reference: string | null;
  status: string;
  priority: string | null;
  deadline: string | null;
  blocked: boolean;
  overdue: boolean;
  project_id: number | null;
  project_title: string | null;
  progress: { done: number; eligible: number } | null;
  actor: string | null;
  action: string | null;
  occurred_at: string | null;
  scheduled_at: string | null;
};

export type Section = {
  total: number;
  items: Entry[];
  next_cursor: string | null;
};
export type Snapshot = {
  today: string;
  as_of: string;
  time_zone: "Asia/Manila";
  ticket_status: Record<string, number>;
  ticket_priority: Record<string, number>;
  accomplishments_by_type: Partial<Record<RecordType, number>>;
  sections: Partial<Record<SectionName, Section>>;
};

export class OverviewError extends Error {
  constructor(
    message: string,
    public status: number,
  ) {
    super(message);
  }
}

export async function readOverview(
  personal: boolean,
  signal: AbortSignal,
  section?: SectionName,
  cursor?: string,
) {
  const params = new URLSearchParams();
  if (section) params.set("section", section);
  if (cursor) params.set("cursor", cursor);
  const response = await fetch(
    `/api/${personal ? "workspace" : "dashboard"}${params.size ? `?${params}` : ""}`,
    {
      signal,
      cache: "no-store",
      redirect: "error",
    },
  ).catch(() => {
    throw new Error("The overview could not be loaded.");
  });
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new OverviewError(
      body?.error ?? "The overview could not be loaded.",
      response.status,
    );
  }
  return (await response.json()) as Snapshot;
}

export function sourceLink(row: Entry) {
  switch (row.record_type) {
    case "ticket":
      return `#tickets/${row.id}`;
    case "task":
    case "subtask":
      return `#tasks/${row.id}`;
    case "project":
      return `#projects/${row.id}`;
    case "milestone":
      return `#projects/${row.project_id}/milestones/${row.id}`;
    case "problem":
      return `#problems/${row.id}`;
    case "change":
      return `#changes/${row.id}`;
    case "finding":
      return `#findings/${row.id}`;
    case "risk":
      return `#risks/${row.id}`;
    case "maintenance_task":
      return `#tasks/${row.id}`;
    case "maintenance_schedule":
      return `#maintenance/schedules/${row.id}`;
  }
}
