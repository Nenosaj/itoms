import assert from "node:assert/strict";
import {
  button,
  checkReflow,
  enroll,
  heading,
  label,
  openModule,
  submit,
} from "./ticket-browser-support.mjs";

export async function projectBrowserWorkflow(browser, origin, password) {
  const page = await browser.newPage();
  page.setDefaultTimeout(10_000);
  const link = (name) => page.getByRole("link", { name, exact: true });
  const title = "Browser synthetic project " + "W".repeat(120);
  const milestoneTitle = "Browser synthetic milestone";
  const taskTitle = "Browser synthetic project task";
  try {
    await enroll(page, origin, "browser-project-reviewer", password);
    await openModule(page, "Projects");
    await link("New project").click();
    await label(page, "Title").fill(title);
    const project = await (
      await submit(page, "Create project", "POST", "/api/projects", 201)
    ).json();
    await heading(page, title).and(page.locator(":focus")).waitFor();
    await page.getByText("No eligible tasks", { exact: true }).waitFor();

    await link("New milestone").click();
    await label(page, "Title").fill(milestoneTitle);
    const path = "/api/projects/" + project.id + "/milestones";
    const milestone = await (
      await submit(page, "Create milestone", "POST", path, 201)
    ).json();
    await heading(page, milestoneTitle).waitFor();
    for (const theme of ["light", "dark"]) {
      await checkReflow(page, 375, theme);
    }

    await link("New task").click();
    await label(page, "Title").fill(taskTitle);
    const task = await (
      await submit(page, "Create task", "POST", "/api/tasks", 201)
    ).json();
    assert.equal(task.project.id, project.id);
    assert.equal(task.milestone.id, milestone.id);
    await heading(page, taskTitle).waitFor();
    const childTitle = "Browser synthetic inherited task";
    const childResponse = await page.request.post(origin + "/api/tasks", {
      headers: { Origin: origin },
      data: {
        title: childTitle,
        priority: "low",
        parent_id: task.id,
        parent_version: task.version,
      },
    });
    assert.equal(childResponse.status(), 201);
    const child = await childResponse.json();
    assert.equal(child.milestone.id, milestone.id);

    await link(milestoneTitle).click();
    await link("View tasks").click();
    const list = page.getByRole("region", { name: "Task results" });
    const filteredTask = list.getByRole("link", {
      name: taskTitle,
      exact: true,
    });
    await filteredTask.waitFor();
    await list.getByRole("link", { name: childTitle, exact: true }).waitFor();
    assert.equal(await list.locator("li").count(), 2);
    const filters = page.getByRole("form", { name: "Task filters" });
    assert.equal(
      await label(filters, "Project").inputValue(),
      String(project.id),
    );
    assert.equal(
      await label(filters, "Milestone").inputValue(),
      String(milestone.id),
    );
    await button(page, "Kanban").click();
    await filteredTask.waitFor();
    await list.getByRole("link", { name: childTitle, exact: true }).waitFor();
    assert.equal(await list.locator("li").count(), 2);
    await filteredTask.click();

    await button(page, "Change project membership").click();
    const membership = page.getByRole("region", { name: "Project membership" });
    await label(membership, "Project").selectOption("");
    const updated = await (
      await submit(
        page,
        "Save membership",
        "PUT",
        "/api/tasks/" + task.id + "/membership",
        200,
      )
    ).json();
    assert.equal(updated.project, null);
    await membership.getByText("No project.", { exact: true }).waitFor();

    await openModule(page, "Projects");
    const projectLink = page
      .getByRole("region", { name: "Project results" })
      .getByRole("link", { name: title })
      .and(page.locator(`a[href="#projects/${project.id}"]`));
    await projectLink.waitFor();
    const failedQuery = "synthetic failed project search";
    await page.route(
      (url) =>
        url.pathname === "/api/projects" &&
        url.searchParams.get("q") === failedQuery,
      (route) =>
        route.fulfill({
          status: 503,
          json: { error: "Synthetic project search failure" },
        }),
      { times: 1 },
    );
    await label(page, "Search projects").fill(failedQuery);
    await submit(page, "Apply project filters", "GET", "/api/projects", 503);
    await page
      .getByRole("alert")
      .getByText("Synthetic project search failure")
      .waitFor();
    assert.equal(await projectLink.count(), 0);
    await label(page, "Search projects").fill(project.reference);
    await submit(page, "Apply project filters", "GET", "/api/projects", 200);
    await projectLink.click();
    await heading(page, title).waitFor();
    await link(milestoneTitle).click();
    await button(page, "Edit milestone").click();
    await label(page, "Status").selectOption("completed");
    await submit(page, "Save changes", "PUT", path + "/" + milestone.id, 200);
    const details = page.getByRole("region", { name: "Milestone details" });
    await details.getByText("Completed", { exact: true }).first().waitFor();
    await details.getByText("No eligible tasks", { exact: true }).waitFor();
  } finally {
    await page.close();
  }
}
