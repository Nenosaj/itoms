import assert from "node:assert/strict";
import test from "node:test";
import {
  addDays,
  daysIn,
  formatDay,
  period,
  step,
  todayInManila,
  validAnchor,
} from "../src/calendar/dates.ts";

test("Manila date changes at 16:00 UTC and civil date labels retain the original day", () => {
  assert.equal(todayInManila(new Date("2026-12-31T15:59:59Z")), "2026-12-31");
  assert.equal(todayInManila(new Date("2026-12-31T16:00:00Z")), "2027-01-01");
  assert.match(formatDay("2027-01-01"), /Friday.*January 1, 2027/);
  assert.equal(validAnchor("2024-02-29"), true);
  assert.equal(validAnchor("2025-02-29"), false);
  assert.equal(validAnchor("2026-12-31T16:00Z"), false);
});

test("month and week use Monday starts with exclusive boundaries", () => {
  const month = period("month", "2026-08-29");
  assert.deepEqual(month, { from: "2026-07-27", to: "2026-09-07" });
  assert.equal(daysIn(month).length, 42);
  assert.deepEqual(period("week", "2027-01-01"), {
    from: "2026-12-28",
    to: "2027-01-04",
  });
  assert.equal(step("month", "2024-01-31", 1), "2024-02-29");
  assert.equal(step("month", "2027-01-31", -1), "2026-12-31");
  assert.equal(step("week", "2027-01-01", 1), "2027-01-08");
});

test("agenda has 30 consecutive days across leap day and steps without overlapping", () => {
  const agenda = period("agenda", "2024-02-28");
  assert.deepEqual(agenda, { from: "2024-02-28", to: "2024-03-29" });
  const days = daysIn(agenda);
  assert.equal(days.length, 30);
  assert.equal(days[1], "2024-02-29");
  assert.equal(addDays(days.at(-1), 1), agenda.to);
  assert.equal(step("agenda", agenda.from, 1), agenda.to);
  assert.equal(step("agenda", agenda.to, -1), agenda.from);
});
