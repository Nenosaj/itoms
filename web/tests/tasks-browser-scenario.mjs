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
    await author
      .getByRole("link", { name: "Account security", exact: true })
      .click();
    await button(author, "User Administration").click();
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
    await tasksLink(author).click();
    await author.getByRole("link", { name: "New task", exact: true }).click();
    await heading(author, "New task").waitFor();
    assert.equal(
      await label(author, "Title").evaluate((element) =>
        element.checkValidity(),
      ),
      false,
    );
    await label(author, "Title").fill(title);
    await author
      .getByRole("checkbox", { name: "browser-task-provisioned", exact: true })
      .waitFor();
    assert.equal(await label(author, "Title").inputValue(), title);
    const assigneeIds = await taskFormIdentifiers(author);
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
      await peer.getByText("Completed top-level tasks: 1").count(),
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
      .getByText("Completed top-level tasks: 0", { exact: true })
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

export async function taskRelationshipWorkflow(browser, origin, password) {
  const page = await browser.newPage({ viewport: { width: 375, height: 900 } });
  page.setDefaultTimeout(10_000);
  const parentTitle = "Relationship review parent";
  const childTitle = "Relationship review child";
  const prerequisiteTitle = "Relationship review prerequisite";
  const region = (name) => page.getByRole("region", { name });
  const link = (scope, name) => scope.getByRole("link", { name, exact: true });
  async function create(title) {
    await tasksLink(page).click();
    await link(page, "New task").click();
    await label(page, "Title").fill(title);
    return (
      await submit(page, "Create task", "POST", "/api/tasks", 201)
    ).json();
  }
  async function changeStatus(task, status) {
    await fillStatus(page, status);
    return (
      await submit(page, "Save task", "PUT", "/api/tasks/" + task.id, 200)
    ).json();
  }
  try {
    await enroll(page, origin, "browser-task-relationships", password);
    const prerequisite = await create(prerequisiteTitle);
    const parent = await create(parentTitle);
    const addChild = button(page, "Add subtask");
    await addChild.focus();
    await page.keyboard.press("Enter");
    await label(page, "Title").and(page.locator(":focus")).waitFor();
    await label(page, "Title").fill(childTitle);
    await label(page, "Deadline (optional)").fill("2000-02-29");
    const child = await (
      await submit(page, "Create subtask", "POST", "/api/tasks", 201)
    ).json();
    assert.equal(child.parent_id, parent.id);
    await heading(page, childTitle).and(page.locator(":focus")).waitFor();
    const prerequisites = region("Prerequisites");
    const search = label(page, "Find a prerequisite");
    const searchPattern = "Acceptance prerequisite candidate";
    for (let i = 0; i < 26; i++) {
      const response = await page.request.post(origin + "/api/tasks", {
        headers: { Origin: origin },
        data: { title: searchPattern + " " + i, priority: "medium" },
      });
      assert.equal(response.status(), 201);
    }
    await search.fill(searchPattern);
    await submit(page, "Search prerequisites", "GET", "/api/tasks", 200);
    const next = prerequisites.getByRole("button", {
      name: "Next",
      exact: true,
    });
    await next.focus();
    await page.keyboard.press("Enter");
    await prerequisites
      .getByRole("button", {
        name: "Add prerequisite " + searchPattern + " 0",
        exact: true,
      })
      .waitFor();
    const pageFocus = await page.evaluate(() =>
      document.activeElement.textContent.trim().slice(0, 80),
    );
    await page.route(
      (url) =>
        url.pathname === "/api/tasks" &&
        url.searchParams.get("q") === "Unavailable search",
      (route) =>
        route.fulfill({
          status: 503,
          json: { error: "Synthetic prerequisite search failure" },
        }),
      { times: 1 },
    );
    await search.fill("Unavailable search");
    await submit(page, "Search prerequisites", "GET", "/api/tasks", 503);
    await prerequisites
      .getByRole("alert")
      .getByText("Synthetic prerequisite search failure")
      .waitFor();
    const staleResults = await prerequisites
      .getByRole("list", { name: /prerequisite search results/i })
      .count();
    await label(page, "Find a prerequisite").fill(prerequisiteTitle);
    await submit(page, "Search prerequisites", "GET", "/api/tasks", 200);
    let releaseSave;
    const waitForRelease = new Promise((resolve) => {
      releaseSave = resolve;
    });
    let startedSave;
    const waitingForSave = new Promise((resolve) => {
      startedSave = resolve;
    });
    await page.route(
      "**/api/tasks/" + child.id + "/prerequisites",
      async (route) => {
        startedSave();
        await waitForRelease;
        await route.continue();
      },
      { times: 1 },
    );
    let editEnabledDuringSave;
    const pendingAdd = submit(
      page,
      "Add prerequisite " + prerequisiteTitle,
      "PUT",
      "/api/tasks/" + child.id + "/prerequisites",
      200,
    );
    await waitingForSave;
    try {
      editEnabledDuringSave = await button(page, "Edit task").isEnabled();
    } finally {
      releaseSave();
    }
    const added = await (await pendingAdd).json();
    assert.deepEqual(
      { pageFocus, staleResults, editEnabledDuringSave },
      {
        pageFocus: "Prerequisite search results",
        staleResults: 0,
        editEnabledDuringSave: false,
      },
    );
    assert.equal(added.blocked, true);
    await heading(page, "Prerequisites").and(page.locator(":focus")).waitFor();
    await prerequisites.getByText("Unsatisfied", { exact: true }).waitFor();
    await button(page, "Edit task").click();
    assert.equal(
      await label(page, "Status").getByRole("option", { name: "Done" }).count(),
      0,
    );
    await page
      .getByRole("form", { name: "Task form" })
      .getByText(/complete all unsatisfied prerequisites/i)
      .first()
      .waitFor();
    await button(page, "Cancel editing").click();

    await tasksLink(page).click();
    await label(page, "Task type filter").selectOption("subtask");
    await label(page, "Blocking filter").selectOption("true");
    await submit(page, "Apply task filters", "GET", "/api/tasks", 200);
    const results = region("Task results");
    const childLink = link(results, childTitle);
    const href = await childLink.getAttribute("href");
    for (const view of ["Kanban", "List"]) {
      await button(page, view).click();
      assert.equal(await childLink.getAttribute("href"), href);
      await results.getByText("Blocked", { exact: true }).waitFor();
      for (const width of [375, 768, 1440]) {
        for (const scheme of ["light", "dark"])
          await checkReflow(page, width, scheme);
      }
    }
    await childLink.click();
    await link(prerequisites, prerequisiteTitle).click();
    await changeStatus(prerequisite, "done");
    await page.goto(origin + href);
    await heading(page, childTitle).waitFor();
    assert.equal(
      await prerequisites.getByText("Unsatisfied", { exact: true }).count(),
      0,
    );
    await changeStatus(child, "in_progress");
    await link(prerequisites, prerequisiteTitle).click();
    await changeStatus(prerequisite, "open");
    await page.goto(origin + href);
    await prerequisites.getByText("Unsatisfied", { exact: true }).waitFor();
    await region("Task details")
      .getByText("In Progress", { exact: true })
      .waitFor();
    for (const width of [375, 768, 1440]) {
      for (const scheme of ["light", "dark"])
        await checkReflow(page, width, scheme);
    }
    await submit(
      page,
      "Remove prerequisite " + prerequisiteTitle,
      "PUT",
      "/api/tasks/" + child.id + "/prerequisites",
      200,
    );
    await prerequisites.getByText("No prerequisites.").waitFor();
    const completed = await changeStatus(child, "done");
    assert.equal(completed.completer, "browser-task-relationships");
    await link(region("Task details"), parentTitle).click();
    await region("Subtasks").getByText("1 of 1 subtasks done").waitFor();
    await region("Task details").getByText("Open", { exact: true }).waitFor();
    await changeStatus(parent, "done");
    await link(region("Subtasks"), childTitle).click();
    await button(page, "Edit task").click();
    assert.equal(
      await label(page, "Status")
        .getByRole("option", { name: "Open (reopen)" })
        .count(),
      0,
    );
    await page.getByText(/reopen the parent task before reopening/i).waitFor();

    // The existing dev server can be serving the new source against a Slice 1 API.
    await page.route("**/api/tasks/options", async (route) => {
      const response = await route.fetch();
      const { assignees } = await response.json();
      await route.fulfill({ response, json: { assignees } });
    });
    await page.route("**/api/tasks/" + child.id, async (route) => {
      const response = await route.fetch();
      const detail = await response.json();
      for (const field of [
        "blocked",
        "parent_id",
        "parent",
        "child_count",
        "eligible_children",
        "done_children",
        "children",
        "prerequisites",
        "transition_reasons",
      ])
        delete detail[field];
      await route.fulfill({ response, json: detail });
    });
    await page.reload();
    await button(page, "Edit task").click();
    assert.equal(await label(page, "Status").inputValue(), "done");
    assert.equal(await region("Prerequisites").count(), 0);
  } finally {
    await page.close();
  }
}
