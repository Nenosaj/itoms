const tones = {
  active: [
    "in_progress",
    "investigating",
    "assessed",
    "approved",
    "treatment_in_progress",
  ],
  success: [
    "resolved",
    "completed",
    "done",
    "published",
    "monitoring",
    "succeeded",
  ],
  warning: ["pending", "pending_review", "on_hold", "known_error", "skipped"],
  destructive: ["cancelled", "rolled_back", "failed", "rejected"],
  reopened: ["reopened"],
} as const;

type Tone = keyof typeof tones;

export function statusTone(value: string): Tone | "secondary" {
  return (
    (Object.keys(tones) as Tone[]).find((tone) =>
      (tones[tone] as readonly string[]).includes(value),
    ) ?? "secondary"
  );
}
