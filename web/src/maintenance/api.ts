import type { Priority } from "../tasks/api";

export type ChecklistItem = { label: string; required: boolean };
export type Activity = {
  id: number;
  actor: string;
  event: string;
  occurred_at: string;
  details: Record<string, unknown>;
};
export type MaintenanceTask = {
  schedule_id: number;
  reference: string;
  original_date: string;
  category: string;
  procedure_reference: string;
  checklist: ChecklistItem[];
  completed_items: number[];
  completion_notes: string;
  activity: Activity[];
  evidence: {
    id: number;
    filename: string;
    actor: string;
    uploaded_at: string;
  }[];
};
export type Template = {
  id: number;
  version: number;
  title: string;
  description: string;
  category: string;
  procedure_reference: string;
  checklist: ChecklistItem[];
  assignee_ids: number[];
  priority: Priority;
  archived: boolean;
};
export type Schedule = {
  id: number;
  reference: string;
  version: number;
  title: string;
  category: string;
  template_id: number;
  start_date: string;
  end_date: string | null;
  next_date: string | null;
  frequency: string;
  interval_unit: string | null;
  interval_count: number | null;
  lead_days: number;
  inherit_assignment: boolean;
  assignee_ids: number[];
  status: "active" | "paused" | "archived";
};
