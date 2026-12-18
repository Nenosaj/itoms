import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import {
  button,
  fillTicket,
  heading,
  label,
  launch,
  startFrontend,
  submit,
} from "./ticket-browser-support.mjs";

const people = ["synthetic-alpha", "synthetic-beta", "synthetic-gamma"].map(
  (username, index) => ({ id: index + 1, username }),
);
const settings = { categories: ["General", "Network"], assignees: people };
const baseline = {
  id: 37,
  reference: "IT-000037",
  version: 1,
  title: "Fixture network ticket",
  kind: "incident",
  requester: "Synthetic requester",
  department: "Browser lab",
  category: "Network",
  description: "Fixture details.",
  created_at: "2026-01-01T00:00:00Z",
  updated_at: "2026-01-01T00:00:00Z",
  quick: false,
  status: "open",
  priority: 3,
  impact: 2,
  urgency: 2,
  assignees: [],
  priority_override: null,
  override_reason: null,
  pending_reason: null,
  resolution_notes: null,
  asset_reference: null,
  activity: [],
  attachments: [],
};
const empty = { items: [], page: 1, has_next: false };
let frontend;
let browser;
const coverageResults = new Map();
const measure = process.env.ITOMS_TEST_UI_COVERAGE === "1";

function executedRanges(functions) {
  // V8 offsets refer to UTF-16 units. A nested range can override the
  // execution count of a broader range, so prefer the narrowest span.
  const ranges = functions.flatMap((fn) => fn.ranges);
  const offsets = [
    ...new Set(ranges.flatMap((r) => [r.startOffset, r.endOffset])),
  ].sort((a, b) => a - b);
  ranges.sort(
    (a, b) => a.endOffset - a.startOffset - (b.endOffset - b.startOffset),
  );
  const covered = [];
  for (let i = 1; i < offsets.length; i++) {
    const start = offsets[i - 1];
    const end = offsets[i];
    const range = ranges.find(
      (candidate) =>
        candidate.startOffset <= start && end <= candidate.endOffset,
    );
    if (range?.count > 0) covered.push({ start, end });
  }
  return covered;
}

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
  if (measure)
    assert(
      coverageResults.size,
      "No transformed ticket modules were collected",
    );
  if (coverageResults.size) {
    let covered = 0;
    let total = 0;
    for (const { length, ranges } of coverageResults.values()) {
      let end = 0;
      for (const range of ranges.sort((a, b) => a.start - b.start)) {
        covered += Math.max(0, range.end - Math.max(end, range.start));
        end = Math.max(end, range.end);
      }
      total += length;
    }
    console.log(
      `Vue ticket modules, transformed JavaScript coverage: ${covered}/${total} code units (${((100 * covered) / total).toFixed(1)}%)`,
    );
  }
});

async function withPage(
  stub,
  act,
  { role = "admin", route = "#tickets" } = {},
) {
  const page = await browser.newPage();
  page.setDefaultTimeout(8_000);
  if (measure)
    await page.coverage.startJSCoverage({ resetOnNavigation: false });
  await page.route("**/api/**", async (request) => {
    const url = new URL(request.request().url());
    if (url.pathname === "/api/auth/session") {
      return role
        ? request.fulfill({ json: { username: "synthetic-alpha", role } })
        : request.fulfill({ status: 401, json: { error: "Signed out" } });
    }
    const custom = await stub(request, url);
    if (custom) return;
    if (url.pathname === "/api/tickets/options")
      return request.fulfill({ json: settings });
    if (url.pathname === "/api/tickets")
      return request.fulfill({ json: empty });
    if (url.pathname === "/api/tickets/37")
      return request.fulfill({ json: baseline });
    if (url.pathname === "/api/settings/profile")
      return request.fulfill({
        json: {
          username: "synthetic-alpha",
          role,
          display_name: "",
          version: 1,
          authenticator_enrolled: true,
          other_sessions: 0,
        },
      });
    if (url.pathname === "/api/settings/users")
      return request.fulfill({ json: { items: [], more: false } });
    if (url.pathname.startsWith("/api/knowledge/links/"))
      return request.fulfill({ json: { items: [], more: false } });
    return request.fulfill({ status: 404, json: { error: "Not found" } });
  });
  try {
    await page.goto(frontend.origin + "/" + route);
    await act(page);
  } finally {
    if (measure) {
      for (const entry of await page.coverage.stopJSCoverage()) {
        if (!entry.url.includes("/src/tickets/") || !entry.source) continue;
        const data = coverageResults.get(entry.url) ?? {
          length: entry.source.length,
          ranges: [],
        };
        data.ranges.push(...executedRanges(entry.functions));
        coverageResults.set(entry.url, data);
      }
    }
    await page.close();
  }
}

test("quick form requires resolution evidence and submits without a priority override", async () => {
  let created;
  await withPage(
    async (request, url) => {
      if (
        url.pathname !== "/api/tickets" ||
        request.request().method() !== "POST"
      )
        return;
      created = request.request().postDataJSON();
      await request.fulfill({
        status: 201,
        json: { ...baseline, ...created, status: "resolved", priority: 4 },
      });
      return true;
    },
    async (page) => {
      await heading(page, "Quick ticket").waitFor();
      assert.equal(
        await label(page, "Title").evaluate((input) => input.checkValidity()),
        false,
      );
      await fillTicket(page, "Quick synthetic work");
      assert.equal(
        await label(page, "Resolution notes").evaluate((input) =>
          input.checkValidity(),
        ),
        false,
      );
      await button(page, "Create resolved ticket").click();
      assert.equal(created, undefined);
      await label(page, "Resolution notes").fill("Completed at intake.");
      await submit(page, "Create resolved ticket", "POST", "/api/tickets", 201);
      assert.equal(created.quick, true);
      assert.equal(created.impact, null);
      assert.equal(created.urgency, null);
      assert.equal(created.priority_override, null);
      await heading(page, baseline.title).waitFor();
    },
    { route: "#tickets/quick" },
  );
});

test("standard form previews matrix priority, validates overrides and limits assignments to two", async () => {
  let created;
  await withPage(
    async (request, url) => {
      if (
        url.pathname !== "/api/tickets" ||
        request.request().method() !== "POST"
      )
        return;
      created = request.request().postDataJSON();
      await request.fulfill({ status: 201, json: baseline });
      return true;
    },
    async (page) => {
      await heading(page, "Standard ticket").waitFor();
      await fillTicket(page, "Standard synthetic work", "service_request");
      for (const [impact, row] of [
        [1, [1, 2, 3]],
        [2, [2, 3, 4]],
        [3, [3, 4, 4]],
      ]) {
        await label(page, "Impact").selectOption(String(impact));
        for (const [index, priority] of row.entries()) {
          await label(page, "Urgency").selectOption(String(index + 1));
          assert.equal(
            await label(page, "Priority override")
              .locator("option")
              .first()
              .textContent(),
            `Use calculated P${priority}`,
          );
        }
      }
      await page.getByRole("checkbox", { name: people[0].username }).check();
      await page.getByRole("checkbox", { name: people[1].username }).check();
      assert(
        await page
          .getByRole("checkbox", { name: people[2].username })
          .isDisabled(),
      );
      await page.getByRole("checkbox", { name: people[0].username }).uncheck();
      await page.getByRole("checkbox", { name: people[2].username }).check();
      await label(page, "Priority override").selectOption("1");
      assert.equal(
        await label(page, "Priority justification").evaluate((input) =>
          input.checkValidity(),
        ),
        false,
      );
      await button(page, "Create open ticket").click();
      assert.equal(created, undefined);
      await label(page, "Priority justification").fill(
        "Both test workstations affected.",
      );
      await submit(page, "Create open ticket", "POST", "/api/tickets", 201);
      assert.deepEqual(created.assignee_ids, [2, 3]);
      assert.equal(created.priority_override, 1);
      assert.equal(created.override_reason, "Both test workstations affected.");
    },
    { route: "#tickets/standard" },
  );
});

test("ticket loading covers a failed options fetch, retry and empty results", async () => {
  let unblock;
  const released = new Promise((resolve) => {
    unblock = resolve;
  });
  let attempts = 0;
  await withPage(
    async (request, url) => {
      if (url.pathname !== "/api/tickets/options" || ++attempts !== 1) return;
      await released;
      await request.fulfill({
        status: 503,
        json: { error: "Synthetic network failure" },
      });
      return true;
    },
    async (page) => {
      try {
        await page.getByRole("status").getByText("Loading tickets…").waitFor();
        unblock();
        await page
          .getByRole("alert")
          .getByText("Synthetic network failure")
          .waitFor();
        await button(page, "Reload").click();
        await page.getByText("No tickets match these filters.").waitFor();
        assert.equal(attempts, 2);
      } finally {
        unblock();
      }
    },
  );
});

test("editing shows permitted lifecycle actions and handles a stale edit without losing input before reload", async () => {
  let edits = 0;
  await withPage(
    async (request, url) => {
      if (
        url.pathname !== "/api/tickets/37" ||
        request.request().method() !== "PUT"
      )
        return;
      ++edits;
      await request.fulfill({
        status: 409,
        json: { error: "This ticket changed. Reload it before saving." },
      });
      return true;
    },
    async (page) => {
      await heading(page, baseline.title).waitFor();
      await button(page, "Edit ticket").click();
      assert.deepEqual(
        await label(page, "Status").locator("option").allTextContents(),
        ["Open", "In Progress", "Pending", "Resolved", "Cancelled"],
      );
      await label(page, "Status").selectOption("pending");
      assert.equal(
        await label(page, "Pending reason").evaluate((input) =>
          input.checkValidity(),
        ),
        false,
      );
      await label(page, "Pending reason").fill(
        "Pending approval from the lab.",
      );
      await submit(page, "Save changes", "PUT", "/api/tickets/37", 409);
      await page
        .getByRole("alert")
        .getByText(/ticket changed/)
        .waitFor();
      assert.equal(
        await label(page, "Pending reason").inputValue(),
        "Pending approval from the lab.",
      );
      await button(page, "Reload").click();
      await button(page, "Edit ticket").waitFor();
      assert.equal(edits, 1);
    },
    { route: "#tickets/37" },
  );
});

test("operator sees ticket controls and can add work and evidence with visible attribution", async () => {
  const ticket = structuredClone(baseline);
  await withPage(
    async (request, url) => {
      if (url.pathname === "/api/tickets/37") {
        await request.fulfill({ json: ticket });
        return true;
      }
      if (url.pathname === "/api/tickets/37/updates") {
        const { kind, note } = request.request().postDataJSON();
        ticket.activity.unshift({
          id: 10,
          actor: "synthetic-alpha",
          kind,
          note,
          occurred_at: baseline.updated_at,
        });
        await request.fulfill({ json: ticket });
        return true;
      }
      if (url.pathname === "/api/tickets/37/attachments") {
        ticket.attachments.push({
          id: 19,
          filename: url.searchParams.get("name"),
          size: 17,
          actor: "synthetic-alpha",
        });
        await request.fulfill({ status: 201, json: ticket });
        return true;
      }
    },
    async (page) => {
      await button(page, "Edit ticket").waitFor();
      await page.getByText("Account security", { exact: true }).click();
      await heading(page, "Settings").waitFor();
      assert.equal(await button(page, "User Administration").count(), 0);
      await page.goBack();
      await button(page, "Edit ticket").waitFor();
      await label(page, "Update text").fill("Synthetic <b>work</b> marker");
      await submit(page, "Add update", "POST", "/api/tickets/37/updates", 200);
      await page.getByRole("status").getByText("Update added.").waitFor();
      const activity = page.getByRole("region", { name: "Activity" });
      await activity
        .getByText("Synthetic <b>work</b> marker", { exact: true })
        .waitFor();
      await activity.getByText("synthetic-alpha", { exact: true }).waitFor();
      assert.equal(await activity.locator("b").count(), 0);
      assert(await button(page, "Upload attachment").isDisabled());
      await label(page, "Choose a file (up to 25 MB)").setInputFiles({
        name: "notes.txt",
        mimeType: "text/plain",
        buffer: Buffer.from("synthetic evidence"),
      });
      await submit(
        page,
        "Upload attachment",
        "POST",
        "/api/tickets/37/attachments",
        201,
      );
      await page.getByRole("status").getByText("Attachment added.").waitFor();
      assert.equal(
        await page
          .getByRole("link", { name: "notes.txt", exact: true })
          .getAttribute("href"),
        "/api/tickets/37/attachments/19",
      );
    },
    { route: "#tickets/37", role: "operator" },
  );
});

test("pagination retains the applied search until Apply filters is pressed again", async () => {
  const queries = [];
  await withPage(
    async (request, url) => {
      if (url.pathname !== "/api/tickets") return;
      queries.push(url.searchParams.get("q") ?? "");
      await request.fulfill({
        json: {
          items: [baseline],
          page: Number(url.searchParams.get("page")),
          has_next: true,
        },
      });
      return true;
    },
    async (page) => {
      await label(page, "Search tickets").fill("network");
      await submit(page, "Apply filters", "GET", "/api/tickets", 200);
      await label(page, "Search tickets").fill("unapplied draft");
      await submit(page, "Next", "GET", "/api/tickets", 200);
      assert.deepEqual(queries, ["", "network", "network"]);
    },
  );
});

test("a newly provisioned IT account is available in the next assignment form", async () => {
  const newPerson = { id: 9, username: "synthetic-delta" };
  let provisioned = false;
  await withPage(
    async (request, url) => {
      if (url.pathname === "/api/auth/users") {
        provisioned = true;
        await request.fulfill({ status: 201 });
        return true;
      }
      if (url.pathname === "/api/tickets/options") {
        const assignees = provisioned ? [...people, newPerson] : people;
        await request.fulfill({ json: { ...settings, assignees } });
        return true;
      }
    },
    async (page) => {
      await page.getByText("No tickets match these filters.").waitFor();
      await page.getByText("Account security", { exact: true }).click();
      await button(page, "User Administration").click();
      await page.getByLabel(/^Username \(/).fill(newPerson.username);
      await page
        .getByLabel(/^Initial password/)
        .fill("Synthetic form input only");
      await submit(page, "Create account", "POST", "/api/auth/users", 201);
      await page.getByRole("link", { name: "Tickets", exact: true }).click();
      await page.getByRole("link", { name: "New standard ticket" }).click();
      await label(page, "Impact").waitFor();
      assert.equal(
        await page
          .getByRole("checkbox", { name: newPerson.username, exact: true })
          .count(),
        1,
        "The assignment form should offer the newly provisioned account without a page reload",
      );
    },
  );
});
