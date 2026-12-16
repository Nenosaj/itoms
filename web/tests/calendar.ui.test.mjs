import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import {
  button,
  heading,
  launch,
  startFrontend,
} from "./ticket-browser-support.mjs";

let frontend;
let browser;
before(
  async () => {
    frontend = await startFrontend();
    browser = await launch();
  },
  { timeout: 45_000 },
);
after(async () => {
  await browser?.close();
  await frontend?.close();
});

const today = "2024-02-29";
const makeEntry = (source_id, title = `Synthetic task ${source_id}`) => ({
  id: `task_deadline:${source_id}`,
  record_type: "task",
  kind: "task_deadline",
  date: today,
  source_id,
  title,
  status: "open",
  overdue: true,
  project_id: null,
  project_title: null,
  milestone_id: null,
  milestone_title: null,
});

test(
  "Calendar ignores a delayed response from a previous filter",
  async () => {
    const started = Promise.withResolvers();
    const release = Promise.withResolvers();
    const settled = Promise.withResolvers();
    try {
      await withCalendar(
        async (request, params) => {
          if (params.get("status") === "active") {
            started.resolve();
            await release.promise;
            try {
              await request.fulfill({
                json: pageFor(params, [makeEntry(2, "Stale filter result")]),
              });
            } catch (error) {
              if (!/closed|aborted|interception/i.test(String(error)))
                throw error;
            } finally {
              settled.resolve();
            }
            return;
          }
          const item =
            params.get("status") === "completed"
              ? {
                  ...makeEntry(3, "Latest filter result"),
                  status: "done",
                  overdue: false,
                }
              : makeEntry(1, "Initial result");
          await request.fulfill({ json: pageFor(params, [item]) });
        },
        async (page) => {
          const status = page.getByLabel("Status", { exact: true });
          await page.getByRole("link", { name: /^Initial result/ }).waitFor();
          await status.selectOption("active");
          await started.promise;
          await status.selectOption("completed");
          const latest = page.getByRole("link", {
            name: /^Latest filter result/,
          });
          await latest.waitFor();
          release.resolve();
          await settled.promise;
          await page.evaluate(() => new Promise(requestAnimationFrame));
          assert.equal(await latest.count(), 1);
          assert.equal(
            await page
              .getByRole("link", { name: /^Stale filter result/ })
              .count(),
            0,
          );
        },
      );
    } finally {
      release.resolve();
    }
  },
  { timeout: 25_000 },
);

async function withCalendar(stub, act) {
  const page = await browser.newPage();
  page.setDefaultTimeout(8_000);
  await page.route("**/api/**", (request) => {
    const url = new URL(request.request().url());
    switch (url.pathname) {
      case "/api/auth/session":
        return request.fulfill({
          json: { username: "calendar-tester", role: "operator" },
        });
      case "/api/tasks/options":
        return request.fulfill({
          json: { assignees: [{ id: 1, username: "synthetic-staff" }] },
        });
      case "/api/calendar":
        return stub(request, url.searchParams);
      case "/api/health":
      case "/api/ready":
        return request.fulfill({
          json: { status: url.pathname.endsWith("health") ? "ok" : "ready" },
        });
      default:
        return request.fulfill({
          status: 404,
          json: { error: "Synthetic endpoint unavailable" },
        });
    }
  });
  try {
    await page.goto(`${frontend.origin}/#calendar?view=month&date=${today}`);
    await heading(page, "Calendar").waitFor();
    await act(page);
  } finally {
    await page.close();
  }
}

function pageFor(params, items = [], next_cursor = null) {
  return {
    from: params.get("from"),
    to: params.get("to"),
    today,
    time_zone: "Asia/Manila",
    items,
    next_cursor,
  };
}

test("Calendar filters persist across periods and month keyboard selection reveals source links", async () => {
  await withCalendar(
    (request, params) => {
      const present = params.get("from") <= today && today < params.get("to");
      return request.fulfill({
        json: pageFor(params, present ? [makeEntry(27)] : []),
      });
    },
    async (page) => {
      const day = page.locator(`[data-day="${today}"]`);
      const previousDay = page.locator('[data-day="2024-02-28"]');
      const link = page.getByRole("link", {
        name: "Synthetic task 27 (Task deadline)",
      });
      await link.waitFor();
      assert.equal(await link.getAttribute("href"), "#tasks/27");
      await day.focus();
      await day.press("ArrowLeft");
      assert.equal(
        await previousDay.evaluate((node) => node === document.activeElement),
        true,
      );
      await previousDay.press("Enter");
      await heading(page, "Wednesday, February 28, 2024").waitFor();
      assert.equal(await link.count(), 0);
      await button(page, "Today").click();
      await link.waitFor();
      await page
        .getByLabel("Record type", { exact: true })
        .selectOption("task");
      await page.waitForURL(/record_type=task/);
      await page.getByLabel("Assignee", { exact: true }).selectOption("1");
      await page.waitForURL(/assignee=1/);
      await page.getByLabel("Status", { exact: true }).selectOption("active");
      await page.waitForURL(/status=active/);
      async function switchView(name, from) {
        const pending = page.waitForResponse((response) => {
          const url = new URL(response.url());
          return (
            url.pathname === "/api/calendar" &&
            url.searchParams.get("from") === from
          );
        });
        await button(page, name).click();
        const result = await pending;
        await link.waitFor();
        return Object.fromEntries(new URL(result.url()).searchParams);
      }
      assert.deepEqual(await switchView("Week", "2024-02-26"), {
        from: "2024-02-26",
        to: "2024-03-04",
        record_type: "task",
        assignee: "1",
        status: "active",
      });
      assert.deepEqual(await switchView("Agenda", today), {
        from: today,
        to: "2024-03-30",
        record_type: "task",
        assignee: "1",
        status: "active",
      });
      await link.click();
      await page.waitForURL("**/#tasks/27");
      await heading(page, "Task details").waitFor();
      await page.goBack();
      await link.waitFor();
      assert.equal(
        await page.locator(":focus").getAttribute("id"),
        "calendar-title",
      );
      assert.equal(
        await button(page, "Agenda").getAttribute("aria-pressed"),
        "true",
      );
      assert.equal(
        await page.getByLabel("Status", { exact: true }).inputValue(),
        "active",
      );
    },
  );
});

test("Calendar keeps dense days compact and retries failed partial and full results", async () => {
  let failMore = true;
  let failNextMonth = true;
  await withCalendar(
    (request, params) => {
      if (params.has("cursor")) {
        if (failMore) {
          failMore = false;
          return request.fulfill({
            status: 503,
            json: { error: "Synthetic page failure" },
          });
        }
        return request.fulfill({ json: pageFor(params, [makeEntry(11)]) });
      }
      if (params.get("from") === "2024-02-26") {
        if (failNextMonth) {
          failNextMonth = false;
          return request.fulfill({
            status: 503,
            json: { error: "Synthetic range failure" },
          });
        }
        return request.fulfill({ json: pageFor(params) });
      }
      return request.fulfill({
        json: pageFor(
          params,
          Array.from({ length: 10 }, (_, index) => makeEntry(index + 1)),
          "synthetic-cursor",
        ),
      });
    },
    async (page) => {
      const entries = page.getByRole("region", {
        name: "Thursday, February 29, 2024",
      });
      await button(page, "Show all 10 loaded entries for this date").waitFor();
      assert.equal(await entries.getByRole("link").count(), 8);
      await button(page, "Load more entries").click();
      await page.getByText("Synthetic page failure").waitFor();
      assert.equal(await entries.getByRole("link").count(), 8);
      await button(page, "Retry loading more entries").click();
      await button(page, "Show all 11 loaded entries for this date").press(
        "Enter",
      );
      await button(page, "Show first 8 entries").waitFor();
      await entries.locator('a[href="#tasks/11"]').waitFor();
      assert.equal(await entries.getByRole("link").count(), 11);
      await button(page, "Next").click();
      await page.getByText("Synthetic range failure").waitFor();
      assert.equal(
        await page.getByRole("link", { name: /^Synthetic task/ }).count(),
        0,
      );
      await button(page, "Retry calendar").click();
      await page
        .getByText("No entries match this period and filters.")
        .waitFor();
      assert.equal(await page.locator(":focus").getAttribute("role"), "status");
    },
  );
});
