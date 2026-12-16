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

const row = (id, title, record_type = "task") => ({
  key: `${record_type}:${id}`,
  id,
  title,
  record_type,
  status: "open",
  deadline: "2026-12-16",
  blocked: false,
  overdue: false,
  project_id: null,
  project_title: null,
  priority: null,
  progress: null,
  reference: null,
  actor: null,
  action: null,
  occurred_at: null,
});
const section = (items, next_cursor = null) => ({
  total: items.length + (next_cursor ? 1 : 0),
  items,
  next_cursor,
});
const overview = (sections) => ({
  today: "2026-12-16",
  as_of: "2026-12-16T02:00:00Z",
  time_zone: "Asia/Manila",
  ticket_status: { open: 1 },
  ticket_priority: { 1: 1 },
  accomplishments_by_type: {},
  sections,
});

async function withApp(handle, run) {
  const page = await browser.newPage();
  page.setDefaultTimeout(8_000);
  await page.route("**/api/**", async (request) => {
    const url = new URL(request.request().url());
    if (url.pathname === "/api/auth/session")
      return request.fulfill({
        json: { username: "operations-reviewer", role: "operator" },
      });
    if (url.pathname === "/api/health" || url.pathname === "/api/ready")
      return request.fulfill({
        json: { status: url.pathname.endsWith("ready") ? "ready" : "ok" },
      });
    if (url.pathname.endsWith("/options"))
      return request.fulfill({
        json: {
          categories: [],
          assignees: [],
          task_relationships: true,
          task_projects: true,
        },
      });
    if (await handle(request, url)) return;
    await request.fulfill({
      json: { items: [], page: 1, has_next: false, completed_count: 0 },
    });
  });
  try {
    await page.goto(frontend.origin);
    await run(page);
  } finally {
    await page.close();
  }
}

test("Dashboard lands by default and opens exact Ticket, Task and Project filters and creation links", async () => {
  await withApp(
    async (request, url) => {
      if (url.pathname !== "/api/dashboard") return false;
      await request.fulfill({
        json: overview({
          tickets: section([row(1, "Synthetic critical ticket", "ticket")]),
          tasks: section([]),
          projects: section([]),
        }),
      });
      return true;
    },
    async (page) => {
      await heading(page, "Dashboard").waitFor();
      await page
        .getByRole("link", { name: "Synthetic critical ticket" })
        .waitFor();
      for (const [caption, url] of [
        ["Quick ticket", "#tickets/quick"],
        ["Standard ticket", "#tickets/standard"],
        ["New task", "#tasks/new"],
        ["New project", "#projects/new"],
      ]) {
        assert.equal(
          await page
            .getByRole("link", { name: caption, exact: true })
            .getAttribute("href"),
          url,
        );
      }
      for (const [caption, pathname, expected] of [
        [
          "P1 (1)",
          "/api/tickets",
          { page: "1", sort: "priority", active: "true", priority: "1" },
        ],
        [
          /^Blocked subtasks\s*0$/,
          "/api/tasks",
          { page: "1", active: "true", blocked: "true", kind: "subtask" },
        ],
        [
          /^Active projects\s*0$/,
          "/api/projects",
          { page: "1", active: "true" },
        ],
      ]) {
        const response = page.waitForResponse(
          (res) => new URL(res.url()).pathname === pathname,
        );
        await page
          .getByRole("link", {
            name: caption,
            exact: typeof caption === "string",
          })
          .press("Enter");
        assert.deepEqual(
          Object.fromEntries(new URL((await response).url()).searchParams),
          expected,
        );
        assert.equal(await page.locator("main h1:focus").count(), 1);
        await page.goBack();
        await page
          .getByRole("link", { name: "Synthetic critical ticket" })
          .waitFor();
      }
      await page
        .getByRole("link", { name: "Development overview", exact: true })
        .click();
      await heading(page, "Development overview").waitFor();
    },
  );
});

test("My Workspace separates due work and contributions, loads more, and retains an explicitly stale snapshot on failed refresh", async () => {
  let attempts = 0;
  await withApp(
    async (request, url) => {
      if (url.pathname === "/api/dashboard") {
        await request.fulfill({ json: overview({}) });
        return true;
      }
      if (url.pathname !== "/api/workspace") return false;
      if (url.searchParams.has("cursor")) {
        assert.equal(url.searchParams.get("section"), "due_today");
        assert.equal(url.searchParams.get("cursor"), "due-cursor");
        await request.fulfill({
          json: overview({ due_today: section([row(2, "Second due task")]) }),
        });
      } else if (++attempts === 2) {
        await request.fulfill({ status: 503 });
      } else {
        assert.equal(url.search, "");
        await request.fulfill({
          json: overview({
            due_today: section([row(1, "First due task")], "due-cursor"),
            contributions: section([
              {
                ...row(9, "Reopened prior work"),
                action: "completed",
                actor: "operations-reviewer",
                occurred_at: "2026-12-15T03:00:00Z",
              },
            ]),
          }),
        });
      }
      return true;
    },
    async (page) => {
      await heading(page, "Dashboard").waitFor();
      await page
        .getByRole("link", { name: "My Workspace", exact: true })
        .click();
      await heading(page, "My Workspace").waitFor();
      await heading(page, "Next six days").waitFor();
      const due = page.getByRole("region", { name: "Due today" });
      await due.getByRole("link", { name: "First due task" }).waitFor();
      await button(page, "Load more due today").click();
      await due.getByRole("link", { name: "Second due task" }).waitFor();
      const history = page.getByRole("region", {
        name: "My recent contributions",
      });
      await history
        .getByRole("link", { name: "Reopened prior work" })
        .waitFor();
      assert.equal(
        await page
          .getByRole("link", { name: "View all active projects" })
          .getAttribute("href"),
        "#projects?active=true&mine=true",
      );
      await button(page, "Refresh").click();
      await page
        .getByText("Refresh failed. Showing the last successful snapshot.")
        .waitFor();
      await due.getByRole("link", { name: "First due task" }).waitFor();
      await button(page, "Retry overview").click();
      await page
        .getByText("Refresh failed. Showing the last successful snapshot.")
        .waitFor({ state: "hidden" });
      await button(page, "Refresh").waitFor();
    },
  );
});
