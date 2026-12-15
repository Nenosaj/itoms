import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import {
  button,
  checkReflow,
  enroll,
  heading,
  label,
  submit,
} from "./ticket-browser-support.mjs";

const first = "browser-task-author";
const second = "browser-task-peer";
const title = "Browser standalone task";
const taskLink = (page) => page.getByRole("link", { name: title, exact: true });
const tasksLink = (page) =>
  page.getByRole("link", { name: "Tasks", exact: true });

async function fillStatus(page, status) {
  await button(page, "Edit task").click();
  await label(page, "Status").selectOption(status);
}

async function taskFormIdentifiers(page) {
  const form = page.getByRole("form", { name: "Task form" });
  const ids = await form
    .locator("input, textarea, select")
    .evaluateAll((controls) => controls.map((control) => control.id));
  assert(ids.every(Boolean), "Each task field has an id");
  assert.equal(new Set(ids).size, ids.length, "Task field ids are unique");
  const assignees = await form
    .getByRole("checkbox")
    .evaluateAll((controls) => controls.map((control) => control.id));
  assert(assignees.length >= 2);
  assert(assignees.every((id) => /^task-edit-assignee-\d+$/.test(id)));
  return assignees;
}

export async function taskBrowserWorkflow(browser, origin, password) {
  const author = await browser.newPage({
    viewport: { width: 375, height: 900 },
    colorScheme: "dark",
  });
  const peer = await browser.newPage({
    viewport: { width: 1440, height: 900 },
  });
  for (const page of [author, peer]) page.setDefaultTimeout(10_000);

  try {
    assert.equal(
      (await author.request.get(origin + "/api/tasks")).status(),
      401,
    );
    await enroll(author, origin, first, password);
    await enroll(peer, origin, second, password);

    let release;
    const waiting = new Promise((resolve) => {
      release = resolve;
    });
    await author.route(
      (url) => url.pathname === "/api/tasks",
      async (route) => {
        await waiting;
        await route.continue();
      },
      { times: 1 },
    );
    try {
      await tasksLink(author).click();
      await author.getByRole("status").getByText("Loading tasks…").waitFor();
    } finally {
      release();
    }
    await author.getByText("No tasks match these filters.").waitFor();
    await author.getByRole("link", { name: "New task", exact: true }).click();
    await heading(author, "New task").waitFor();
    assert.equal(
      await label(author, "Title").evaluate((element) =>
        element.checkValidity(),
      ),
      false,
    );
    await label(author, "Title").fill(title);
    const disclosure = author
      .locator("summary")
      .filter({ hasText: "Account security" });
    await disclosure.click();
    const provisioning = author
      .locator("form")
      .filter({ has: heading(author, "Create local account") });
    await provisioning.getByLabel(/^Username/).fill("browser-task-provisioned");
    try {
      await provisioning
        .getByLabel(/^Initial password/)
        .fill(randomBytes(24).toString("hex"));
    } catch {
      throw new Error("Could not enter the synthetic provisioning password");
    }
    await provisioning
      .getByLabel("Role", { exact: true })
      .selectOption("operator");
    await submit(author, "Create account", "POST", "/api/auth/users", 201);
    await author
      .getByRole("checkbox", { name: "browser-task-provisioned", exact: true })
      .waitFor();
    assert.equal(await label(author, "Title").inputValue(), title);
    const assigneeIds = await taskFormIdentifiers(author);
    await disclosure.click();
    await label(author, "Description").fill("Synthetic manual verification");
    await label(author, "Priority").selectOption("urgent");
    await label(author, "Deadline (optional)").fill("2000-02-29");
    await author.getByRole("checkbox", { name: first, exact: true }).check();
    await author.getByRole("checkbox", { name: second, exact: true }).check();
    const created = await (
      await submit(author, "Create task", "POST", "/api/tasks", 201)
    ).json();
    const url = "/api/tasks/" + created.id;
    await heading(author, title).waitFor();
    await heading(author, title).and(author.locator(":focus")).waitFor();
    assert.equal(created.status, "open");
    assert.equal(created.overdue, true);
    assert.deepEqual(
      created.assignees.map((assignee) => assignee.username).sort(),
      [first, second],
    );
    await author
      .getByRole("region", { name: "Task details" })
      .getByText("Overdue", { exact: true })
      .waitFor();

    await peer.goto(origin + "/#tasks/" + created.id);
    await heading(peer, title).waitFor();
    await button(author, "Edit task").click();
    assert.deepEqual(await taskFormIdentifiers(author), assigneeIds);
    await label(author, "Description").fill("My unsaved note");
    await button(peer, "Edit task").click();
    const statusSelect = label(peer, "Status");
    await statusSelect.focus();
    await peer.keyboard.press("Home");
    await peer.keyboard.press("ArrowDown");
    await peer.keyboard.press("ArrowDown");
    assert.equal(await statusSelect.inputValue(), "on_hold");
    await submit(peer, "Save task", "PUT", url, 200);
    await heading(peer, title).and(peer.locator(":focus")).waitFor();
    await submit(author, "Save task", "PUT", url, 409);
    await author
      .getByRole("alert")
      .getByText(/This task changed/)
      .waitFor();
    assert.equal(
      await label(author, "Description").inputValue(),
      "My unsaved note",
    );
    await button(author, "Reload tasks").click();
    await author
      .getByRole("region", { name: "Task details" })
      .getByText("On Hold", { exact: true })
      .waitFor();

    await fillStatus(peer, "done");
    const done = await (
      await submit(peer, "Save task", "PUT", url, 200)
    ).json();
    assert.equal(done.completer, second);
    assert.equal(done.overdue, false);
    await peer
      .getByRole("region", { name: "Task history" })
      .getByText("Completed · " + second, { exact: true })
      .waitFor();

    await tasksLink(peer).click();
    await taskLink(peer).waitFor();
    assert.equal(
      await peer.getByText("Completed tasks in results: 1").count(),
      1,
    );
    const href = await taskLink(peer).getAttribute("href");
    await button(peer, "Kanban").click();
    const doneColumn = heading(peer, "Done").locator("..");
    assert.equal(
      await doneColumn
        .getByRole("link", { name: title, exact: true })
        .getAttribute("href"),
      href,
    );
    for (const width of [375, 768, 1440]) {
      const light = await checkReflow(peer, width, "light");
      const dark = await checkReflow(peer, width, "dark");
      assert.notEqual(light, dark);
    }
    await button(peer, "List").click();
    assert.equal(await taskLink(peer).getAttribute("href"), href);

    await peer.route(
      (address) => address.pathname === "/api/tasks",
      (route) =>
        route.fulfill({
          status: 503,
          json: { error: "Synthetic task list interruption." },
        }),
      { times: 1 },
    );
    await label(peer, "Search tasks").fill("Browser standalone");
    await submit(peer, "Apply task filters", "GET", "/api/tasks", 503);
    await peer
      .getByRole("alert")
      .getByText("Synthetic task list interruption.")
      .waitFor();
    await submit(peer, "Reload tasks", "GET", "/api/tasks", 200);
    await taskLink(peer).click();

    await fillStatus(peer, "open");
    await submit(peer, "Save task", "PUT", url, 200);
    await peer
      .getByRole("region", { name: "Task history" })
      .getByText("Reopened · " + second, { exact: true })
      .waitFor();
    await fillStatus(peer, "cancelled");
    await taskFormIdentifiers(peer);
    assert.equal(
      await label(peer, "Cancellation reason").evaluate((element) =>
        element.checkValidity(),
      ),
      false,
    );
    await label(peer, "Cancellation reason").fill(
      "Synthetic activity withdrawn",
    );
    const cancelled = await (
      await submit(peer, "Save task", "PUT", url, 200)
    ).json();
    assert.equal(cancelled.status, "cancelled");
    assert.equal(cancelled.overdue, false);
    await peer
      .getByRole("region", { name: "Task details" })
      .getByText("Synthetic activity withdrawn", { exact: true })
      .waitFor();
    assert.equal(await button(peer, "Edit task").count(), 0);

    await tasksLink(peer).click();
    await label(peer, "Status filter").selectOption("cancelled");
    await submit(peer, "Apply task filters", "GET", "/api/tasks", 200);
    await taskLink(peer).waitFor();
    await peer
      .getByText("Completed tasks in results: 0", { exact: true })
      .waitFor();
    await button(peer, "Kanban").click();
    await heading(peer, "Cancelled")
      .locator("..")
      .getByRole("link", { name: title, exact: true })
      .waitFor();
  } finally {
    await author.close();
    await peer.close();
  }
}

export async function taskExpandedHistoryReflow(browser, origin, password) {
  const page = await browser.newPage({ viewport: { width: 375, height: 900 } });
  page.setDefaultTimeout(10_000);
  try {
    await enroll(page, origin, "browser-task-history", password);
    await tasksLink(page).click();
    await page.getByRole("link", { name: "New task", exact: true }).click();
    await label(page, "Title").fill("Synthetic history wrapping");
    const description = "W".repeat(4000);
    await label(page, "Description").fill(description);
    const created = await (
      await submit(page, "Create task", "POST", "/api/tasks", 201)
    ).json();
    const history = page.getByRole("region", { name: "Task history" });
    await history.getByText("Record at this point", { exact: true }).click();
    await checkReflow(page, 375, "light");
    await fillStatus(page, "cancelled");
    const longTitle = "T".repeat(160);
    const reason = "R".repeat(1000);
    await label(page, "Title").fill(longTitle);
    await label(page, "Cancellation reason").fill(reason);
    await submit(page, "Save task", "PUT", "/api/tasks/" + created.id, 200);
    const snapshots = history.locator("details");
    await snapshots.nth(0).locator("summary").click();
    for (const width of [375, 768, 1440]) {
      for (const theme of ["light", "dark"]) {
        await checkReflow(page, width, theme);
        const values = await snapshots.nth(0).locator("dd").allTextContents();
        assert(
          values.includes(longTitle) &&
            values.includes(reason) &&
            values.includes(description),
        );
      }
    }
  } finally {
    await page.close();
  }
}
