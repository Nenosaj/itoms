export const statuses = {
  open: "Open",
  in_progress: "In Progress",
  pending: "Pending",
  resolved: "Resolved",
  closed: "Closed",
  reopened: "Reopened",
  cancelled: "Cancelled",
} as const;

export const kinds = {
  incident: "Incident",
  service_request: "Service request",
} as const;

export type Status = keyof typeof statuses;
export type Kind = keyof typeof kinds;
export type Person = { id: number; username: string };
export type Options = { categories: string[]; assignees: Person[] };

export type Fields = {
  title: string;
  description: string;
  kind: Kind;
  requester: string;
  department: string;
  category: string;
  asset_reference: string | null;
  impact: number | null;
  urgency: number | null;
  priority_override: number | null;
  override_reason: string | null;
  pending_reason: string | null;
  resolution_notes: string | null;
  assignee_ids: number[];
};

export type Ticket = Omit<Fields, "assignee_ids"> & {
  id: number;
  reference: string;
  quick: boolean;
  version: number;
  priority: number;
  status: Status;
  updated_at: string;
  created_at: string;
  assignees: Person[];
};

export type Activity = {
  id: number;
  actor: string;
  occurred_at: string;
  kind: keyof typeof activityNames;
  note: string | null;
  snapshot: Ticket | null;
};

export const activityNames = {
  created: "Created ticket",
  updated: "Edited ticket",
  resolved: "Recorded resolution",
  comment: "Commented",
  work_update: "Recorded work",
  attachment: "Added attachment",
} as const;

export type Attachment = {
  id: number;
  filename: string;
  size: number;
  actor: string;
};
export type TicketDetail = Ticket & {
  activity: Activity[];
  attachments: Attachment[];
};
export type TicketPage = { items: Ticket[]; page: number; has_next: boolean };

export class TicketError extends Error {
  status: number;

  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

export async function request<T>(
  path = "",
  init: RequestInit = {},
): Promise<T> {
  const response = await fetch("/api/tickets" + path, {
    ...init,
    cache: "no-store",
    redirect: "error",
  });
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new TicketError(
      body?.error ??
        (response.status === 401
          ? "Sign in to access tickets."
          : "The ticket request failed."),
      response.status,
    );
  }
  return response.json();
}

export function jsonBody(method: string, body: object): RequestInit {
  return {
    method,
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
}

const dateFormatter = new Intl.DateTimeFormat("en-PH", {
  timeZone: "Asia/Manila",
  dateStyle: "medium",
  timeStyle: "short",
});

export function dateLabel(value: string) {
  return dateFormatter.format(new Date(value));
}
