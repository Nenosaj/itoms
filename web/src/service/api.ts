export type Module = "problems" | "changes" | "findings" | "risks";
export type Kind =
  | "problem"
  | "change"
  | "ticket"
  | "task"
  | "project"
  | "finding"
  | "risk"
  | "maintenance";
export const moduleKinds = {
  problems: "problem",
  changes: "change",
  findings: "finding",
  risks: "risk",
} as const;
export type Related = {
  kind: Kind;
  id: number;
  title: string;
  reference: string | null;
};
export type Summary = {
  id: number;
  title: string;
  reference: string;
  status: string;
  priority: string;
  change_type: string | null;
  review: string | null;
  category?: string | null;
  strategy?: string | null;
  deadline?: string | null;
  review_date?: string | null;
};
export type Page<T> = { items: T[]; has_next: boolean; page: number };
export type Detail = {
  record: {
    id: number;
    version: number;
    title: string;
    reference: string;
    status: string;
    actual_start?: string;
    actual_end?: string;
  } & Record<string, string | number | boolean | null | undefined>;
  assignees: { id: number; username: string }[];
  evidence: {
    id: number;
    filename: string;
    actor: string;
    uploaded_at: string;
  }[];
  review: null | {
    outstanding: string | null;
    decision: string | null;
    can_review: boolean;
    history: {
      id: number;
      revision: number;
      phase: string;
      decision: string;
      reviewer: string;
      reviewed_at: string;
      comment: string;
    }[];
  };
};
export type History = {
  id: number;
  actor: string;
  event: string;
  occurred_at: string;
  details: Record<string, unknown>;
};

export async function serviceRequest<T>(path: string, init: RequestInit = {}) {
  const response = await fetch(`/api/${path}`, {
    ...init,
    redirect: "error",
    cache: "no-store",
  });
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new Error(body?.error ?? "The service management request failed.");
  }
  return (await response.json()) as T;
}

export const labels: Record<Kind, string> = {
  problem: "Problem",
  change: "Change",
  finding: "Finding",
  risk: "Risk",
  maintenance: "Maintenance schedule",
  ticket: "Ticket",
  task: "Task",
  project: "Project",
};

export function relatedHref(row: Related) {
  if (row.kind === "maintenance") return `#maintenance/schedules/${row.id}`;
  return `#${row.kind}s/${row.id}`;
}
export function caption(status: string) {
  return status
    .split("_")
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ");
}
