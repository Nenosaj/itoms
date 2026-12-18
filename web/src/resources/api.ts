export type Page<T> = { items: T[]; more: boolean };
export async function request<T>(
  path: string,
  init: RequestInit = {},
): Promise<T> {
  const response = await fetch("/api/" + path, {
    ...init,
    cache: "no-store",
    redirect: "error",
  });
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new Error(
      body?.error ??
        (response.status === 413
          ? "The request exceeds the size limit."
          : "The request could not be completed. Try again."),
    );
  }
  return (response.status === 204 ? undefined : await response.json()) as T;
}
export function json(method: "POST" | "PUT", body: object): RequestInit {
  return {
    method,
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
}
export function message(cause: unknown) {
  return cause instanceof Error
    ? cause.message
    : "The request could not be completed.";
}
export const manila = new Intl.DateTimeFormat("en-PH", {
  dateStyle: "medium",
  timeStyle: "short",
  timeZone: "Asia/Manila",
});
export const caption = (value: string) =>
  value.replaceAll("_", " ").replace(/^./, (letter) => letter.toUpperCase());

export const linkKinds = {
  ticket: "Ticket",
  problem: "Problem",
  change: "Change",
  task: "Task",
  project: "Project",
  finding: "Finding",
  risk: "Risk",
  maintenance_schedule: "Maintenance schedule",
  maintenance_template: "Maintenance template",
};
export type LinkKind = keyof typeof linkKinds;
export type RecordLink = {
  kind: LinkKind;
  record_id: number;
  reference: string;
};
export function sourceHref(
  kind: string | null,
  id: number | null,
  project?: number | null,
) {
  if (!id) return undefined;
  if (kind === "milestone" && project)
    return `#projects/${project}/milestones/${id}`;
  if (kind === "maintenance_schedule") return `#maintenance/schedules/${id}`;
  if (kind === "maintenance_template") return `#maintenance/templates/${id}`;
  if (kind === "knowledge") return `#knowledge/${id}`;
  if (kind === "application") return `#applications/${id}`;
  if (kind && Object.hasOwn(linkKinds, kind)) return `#${kind}s/${id}`;
  return undefined;
}
