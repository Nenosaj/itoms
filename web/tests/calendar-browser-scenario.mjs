import assert from "node:assert/strict";
import {
  button,
  enroll,
  heading,
  label,
  submit,
} from "./ticket-browser-support.mjs";

export async function calendarBrowserWorkflow(browser, origin, password) {
  const page = await browser.newPage();
  page.setDefaultTimeout(10_000);
  const day = "2000-01-05";
  const taskTitle = "Calendar browser source";
  const open = (kind) =>
    page.getByRole("link", { name: `${taskTitle} (${kind})`, exact: true });
  const create = async (path, data) => {
    const response = await page.request.post(origin + path, {
      data,
      headers: { Origin: origin },
    });
    assert.equal(response.status(), 201, path);
    return response.json();
  };
  try {
    await enroll(page, origin, "browser-calendar-reviewer", password);
    const project = await create("/api/projects", {
      title: "Calendar browser project",
      priority: "low",
      start_date: day,
      deadline: day,
    });
    const milestone = await create(`/api/projects/${project.id}/milestones`, {
      title: "Calendar browser milestone",
      deadline: day,
    });
    const task = await create("/api/tasks", {
      title: taskTitle,
      priority: "low",
      deadline: day,
      project_id: project.id,
      milestone_id: milestone.id,
    });
    await create("/api/tasks", {
      title: "Calendar browser child",
      priority: "low",
      deadline: day,
      parent_id: task.id,
      parent_version: task.version,
    });
    await page.goto(`${origin}/#calendar?view=month&date=${day}`);
    await open("Task deadline").waitFor();
    for (const [name, path] of [
      ["Calendar browser project (Project start)", `#projects/${project.id}`],
      [
        "Calendar browser project (Project deadline)",
        `#projects/${project.id}`,
      ],
      [
        "Calendar browser milestone (Milestone deadline)",
        `#projects/${project.id}/milestones/${milestone.id}`,
      ],
      ["Calendar browser child (Subtask deadline)", null],
    ]) {
      const link = page.getByRole("link", { name, exact: true });
      await link.waitFor();
      if (path) assert.equal(await link.getAttribute("href"), path);
    }
    await label(page, "Record type").selectOption("task");
    await page.waitForURL(/record_type=task/);
    for (const view of ["Week", "Agenda"]) {
      await button(page, view).click();
      await page.waitForURL(new RegExp(`view=${view.toLowerCase()}`));
      await open("Task deadline").waitFor();
      assert.equal(await label(page, "Record type").inputValue(), "task");
    }
    await open("Task deadline").click();
    await heading(page, taskTitle).waitFor();
    await button(page, "Edit task").click();
    await label(page, "Deadline (optional)").fill("2000-02-15");
    await submit(page, "Save task", "PUT", `/api/tasks/${task.id}`, 200);
    await page
      .getByRole("region", { name: "Task details" })
      .getByText("2000-02-15", { exact: true })
      .waitFor();
    await page.goBack();
    await page
      .getByText("No entries match this period and filters.", { exact: true })
      .waitFor();
    assert.equal(
      await page.locator(":focus").getAttribute("id"),
      "calendar-title",
    );
    assert.equal(await label(page, "Record type").inputValue(), "task");
    await button(page, "Next").click();
    await open("Task deadline").waitFor();
    assert.equal(
      await open("Task deadline").getAttribute("href"),
      `#tasks/${task.id}`,
    );
  } finally {
    await page.close();
  }
}
