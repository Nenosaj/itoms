import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { calendarBrowserWorkflow } from "./calendar-browser-scenario.mjs";
import { operationsBrowserWorkflow } from "./operations-browser-scenario.mjs";
import { projectBrowserWorkflow } from "./projects-browser-scenario.mjs";
import {
  taskBrowserWorkflow,
  taskExpandedHistoryReflow,
  taskRelationshipWorkflow,
} from "./tasks-browser-scenario.mjs";
import {
  button,
  checkReflow,
  enroll,
  fillTicket,
  heading,
  label,
  launch,
  startFrontend,
  submit,
} from "./ticket-browser-support.mjs";

const admin = "browser-review-admin";
const peer = "browser-peer-admin";
const password = process.env.ITOMS_BROWSER_SYNTHETIC_PASSWORD;
const api = process.env.ITOMS_BROWSER_API;
const port = Number(process.env.ITOMS_BROWSER_FRONT_PORT);
assert(
  password && /^http:\/\/127\.0\.0\.1:\d+$/.test(api) && port > 1024,
  "Use node tests/tickets/run.mjs browser",
);
let browser;
let frontend;

before(
  async () => {
    frontend = await startFrontend({ api, port });
    browser = await launch();
  },
  { timeout: 45_000 },
);

after(async () => {
  await browser?.close();
  await frontend?.close();
});

test(
  "standalone task lifecycle and shared list and Kanban",
  { timeout: 95_000 },
  async () => {
    await taskBrowserWorkflow(browser, frontend.origin, password);
  },
);

test(
  "expanded task history wraps long descriptions at mobile widths",
  { timeout: 30_000 },
  async () => {
    await taskExpandedHistoryReflow(browser, frontend.origin, password);
  },
);

test(
  "subtasks and prerequisites through task details, List and Kanban",
  { timeout: 60_000 },
  async () => {
    await taskRelationshipWorkflow(browser, frontend.origin, password);
  },
);

test(
  "projects, milestones and inherited task filters share the same records",
  { timeout: 60_000 },
  async () => {
    await projectBrowserWorkflow(browser, frontend.origin, password);
  },
);

test(
  "Calendar links dated work to source records and reloads after an edit",
  { timeout: 60_000 },
  async () => {
    await calendarBrowserWorkflow(browser, frontend.origin, password);
  },
);

test(
  "Dashboard and two workspaces distinguish joint work, accomplishments and historical contributions",
  { timeout: 60_000 },
  async () => {
    await operationsBrowserWorkflow(browser, frontend.origin, password);
  },
);

async function record(page, route, note, kind = "work_update") {
  await label(page, "Update type").selectOption(kind);
  await label(page, "Update text").fill(note);
  await submit(page, "Add update", "POST", route + "/updates", 200);
  await page.getByText(note, { exact: true }).waitFor();
}

async function editStatus(page, route, status, notes) {
  await button(page, "Edit ticket").click();
  await label(page, "Status").selectOption(status);
  if (notes) await label(page, "Resolution notes").fill(notes);
  return (await submit(page, "Save changes", "PUT", route, 200)).json();
}

async function assertResponsive(page) {
  for (const width of [375, 768, 1440]) {
    const light = await checkReflow(page, width, "light");
    const dark = await checkReflow(page, width, "dark");
    assert.notEqual(light, dark);
  }
}

test("anonymous browser cannot see ticket controls or fetch private endpoints", async () => {
  const page = await browser.newPage();
  try {
    await page.goto(frontend.origin + "/#tickets/1");
    await button(page, "Sign in").waitFor();
    assert.equal(await button(page, "Edit ticket").count(), 0);
    for (const path of ["", "/1", "/options", "/1/attachments/1"]) {
      const response = await page.request.get(
        frontend.origin + "/api/tickets" + path,
      );
      assert.equal(response.status(), 401);
    }
  } finally {
    await page.close();
  }
});

test(
  "two MFA-authenticated technicians complete, reopen and complete an audited ticket",
  { timeout: 95_000 },
  async () => {
    const one = await browser.newPage({
      viewport: { width: 1440, height: 900 },
    });
    const two = await browser.newPage({
      viewport: { width: 375, height: 900 },
      acceptDownloads: true,
      colorScheme: "dark",
    });
    for (const page of [one, two]) page.setDefaultTimeout(10_000);
    try {
      await enroll(one, frontend.origin, admin, password);
      await enroll(two, frontend.origin, peer, password);

      await one
        .getByRole("link", { name: "New standard ticket", exact: true })
        .click();
      await fillTicket(one, "Browser joint network ticket");
      for (const technician of [admin, peer]) {
        await one
          .getByRole("checkbox", { name: technician, exact: true })
          .check();
      }
      await label(one, "Impact").selectOption("1");
      await label(one, "Urgency").selectOption("2");
      const ticket = await (
        await submit(one, "Create open ticket", "POST", "/api/tickets", 201)
      ).json();
      assert.equal(ticket.priority, 2);
      assert.equal(ticket.assignees.length, 2);
      const route = "/api/tickets/" + ticket.id;
      const url = frontend.origin + "/#tickets/" + ticket.id;
      await heading(one, ticket.title).waitFor();
      await two.goto(url);
      await heading(two, ticket.title).waitFor();

      await record(one, route, "Captured the initial lab symptoms.");
      await record(two, route, "Verified the switch port was blocked.");
      const bytes = Buffer.from("synthetic browser evidence\n");
      await label(two, "Choose a file (up to 25 MB)").setInputFiles({
        name: "browser-evidence.txt",
        mimeType: "text/plain",
        buffer: bytes,
      });
      await submit(
        two,
        "Upload attachment",
        "POST",
        route + "/attachments",
        201,
      );
      await two
        .getByRole("link", { name: "browser-evidence.txt", exact: true })
        .waitFor();

      await button(two, "Edit ticket").click();
      await button(one, "Edit ticket").click();
      await label(one, "Priority override").selectOption("1");
      await label(one, "Priority justification").fill(
        "Synthetic lab blocked for both technicians.",
      );
      await submit(one, "Save changes", "PUT", route, 200);
      await submit(two, "Save changes", "PUT", route, 409);
      await two
        .getByRole("alert")
        .getByText(/This ticket changed/)
        .waitFor();
      await button(two, "Reload").click();
      await two
        .getByRole("complementary", { name: "Ticket properties" })
        .getByText("Synthetic lab blocked for both technicians.", {
          exact: true,
        })
        .waitFor();

      await editStatus(one, route, "resolved", "Replaced the lab uplink.");
      await two.reload();
      await heading(two, ticket.title).waitFor();
      await editStatus(two, route, "reopened");
      await record(two, route, "Retested after the synthetic recurrence.");
      const resolved = await editStatus(
        two,
        route,
        "resolved",
        "Verified the replacement stayed up.",
      );
      assert.equal(resolved.status, "resolved");
      assert.equal(resolved.priority, 1);
      assert.deepEqual(
        resolved.activity
          .filter((event) => event.kind === "resolved")
          .map((event) => event.actor),
        [peer, admin],
      );
      await two
        .getByRole("region", { name: "Activity" })
        .getByText("Retested after the synthetic recurrence.", { exact: true })
        .waitFor();
      await two
        .getByText("Recorded resolution", { exact: false })
        .first()
        .waitFor();
      await assertResponsive(two);

      const downloading = two.waitForEvent("download");
      await two
        .getByRole("link", { name: "browser-evidence.txt", exact: true })
        .click();
      const download = await downloading;
      assert.equal(download.suggestedFilename(), "browser-evidence.txt");
      const chunks = [];
      for await (const chunk of await download.createReadStream())
        chunks.push(chunk);
      assert.deepEqual(Buffer.concat(chunks), bytes);

      await one
        .getByRole("link", { name: "Back to tickets", exact: true })
        .click();
      await one
        .getByRole("link", { name: "New standard ticket", exact: true })
        .click();
      await fillTicket(
        one,
        "Browser cancelled support request",
        "service_request",
      );
      const extra = await (
        await submit(one, "Create open ticket", "POST", "/api/tickets", 201)
      ).json();
      await heading(one, extra.title).waitFor();
      await editStatus(one, "/api/tickets/" + extra.id, "cancelled");

      await two
        .getByRole("link", { name: "Back to tickets", exact: true })
        .click();
      await label(two, "Search tickets").fill(ticket.reference);
      await label(two, "Status").selectOption("resolved");
      await submit(two, "Apply filters", "GET", "/api/tickets", 200);
      await two
        .getByRole("link", { name: new RegExp(ticket.reference) })
        .waitFor();
      assert.equal(
        await two
          .getByRole("link", { name: new RegExp(extra.reference) })
          .count(),
        0,
      );
      await assertResponsive(two);
      await two.getByRole("link", { name: "Skip to main content" }).focus();
      await two.keyboard.press("Enter");
      assert.equal(
        await two.evaluate(() => document.activeElement.id),
        "main-content",
      );
      await two.keyboard.press("Tab");
      assert.equal(
        await two.evaluate(() => document.activeElement.textContent.trim()),
        "Quick ticket",
      );
      assert(
        await two.evaluate(
          () =>
            getComputedStyle(document.activeElement).outlineStyle !== "none",
        ),
      );
      await two.keyboard.press("Enter");
      await heading(two, "Quick ticket").waitFor();
      await assertResponsive(two);
    } finally {
      await one.close();
      await two.close();
    }
  },
);
