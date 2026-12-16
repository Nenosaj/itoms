export const views = ["month", "week", "agenda"] as const;
export type View = (typeof views)[number];
export const timeZone = "Asia/Manila";

const manilaDay = new Intl.DateTimeFormat("en-CA", {
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  timeZone,
});
const dateLabel = new Intl.DateTimeFormat("en-PH", {
  dateStyle: "full",
  timeZone: "UTC",
});
const monthLabel = new Intl.DateTimeFormat("en-PH", {
  month: "long",
  year: "numeric",
  timeZone: "UTC",
});
const rangeLabel = new Intl.DateTimeFormat("en-PH", {
  dateStyle: "medium",
  timeZone: "UTC",
});

// UTC is used only as an arithmetic coordinate for date-only values.
function civilDate(day: string) {
  return new Date(day + "T00:00:00Z");
}

function isoDay(date: Date) {
  return date.toISOString().slice(0, 10);
}

export function todayInManila(now = new Date()) {
  const parts = manilaDay.formatToParts(now);
  return ["year", "month", "day"]
    .map((type) => parts.find((part) => part.type === type)?.value)
    .join("-");
}

export function validAnchor(day: string | null): day is string {
  if (
    !day ||
    !/^\d{4}-\d{2}-\d{2}$/.test(day) ||
    day < "0002-01-01" ||
    day > "9998-12-31"
  )
    return false;
  const date = civilDate(day);
  return Number.isFinite(date.valueOf()) && isoDay(date) === day;
}

export function addDays(day: string, offset: number) {
  const date = civilDate(day);
  date.setUTCDate(date.getUTCDate() + offset);
  return isoDay(date);
}

function addMonths(day: string, offset: number) {
  const date = civilDate(day);
  const dayOfMonth = date.getUTCDate();
  date.setUTCMonth(date.getUTCMonth() + offset, 1);
  const lastDay = civilDate(isoDay(date));
  lastDay.setUTCMonth(lastDay.getUTCMonth() + 1, 0);
  date.setUTCDate(Math.min(dayOfMonth, lastDay.getUTCDate()));
  return isoDay(date);
}

function weekStart(day: string) {
  return addDays(day, -((civilDate(day).getUTCDay() + 6) % 7));
}

export function period(view: View, anchor: string) {
  if (view === "agenda") return { from: anchor, to: addDays(anchor, 30) };
  if (view === "week") {
    const from = weekStart(anchor);
    return { from, to: addDays(from, 7) };
  }
  const first = anchor.slice(0, 7) + "-01";
  const last = addDays(addMonths(first, 1), -1);
  return { from: weekStart(first), to: addDays(weekStart(last), 7) };
}

export function step(view: View, anchor: string, direction: -1 | 1) {
  return view === "month"
    ? addMonths(anchor, direction)
    : addDays(anchor, direction * (view === "week" ? 7 : 30));
}

export function daysIn({ from, to }: { from: string; to: string }) {
  const days = [];
  for (let day = from; day < to; day = addDays(day, 1)) days.push(day);
  return days;
}

export function formatDay(day: string) {
  return dateLabel.format(civilDate(day));
}

export function formatPeriod(view: View, anchor: string) {
  if (view === "month") return monthLabel.format(civilDate(anchor));
  const { from, to } = period(view, anchor);
  return rangeLabel.formatRange(civilDate(from), civilDate(addDays(to, -1)));
}
