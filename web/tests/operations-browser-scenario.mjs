import assert from "node:assert/strict";
import { enroll, heading, label } from "./ticket-browser-support.mjs";

export async function operationsBrowserWorkflow(browser, origin, password) {
  const alpha = await browser.newPage();
  const beta = await browser.newPage();
  const name = "Synthetic Slice 5 joint ticket";
  const resolvedName = "Synthetic Slice 5 prior resolution";
  const nav = (page, label) =>
    page
      .getByRole("navigation", { name: "Application" })
      .getByRole("link", { name: label, exact: true });
  const get = async (page, path) => {
    const response = await page.request.get(`${origin}/api/${path}`);
    assert.equal(response.status(), 200, path);
    return response.json();
  };
  const write = async (page, path, method, data, expected) => {
    const response = await page.request.fetch(`${origin}/api/${path}`, {
      method,
      data,
      headers: { Origin: origin },
    });
    assert.equal(response.status(), expected, path);
    return response.json();
  };
  try {
    await enroll(alpha, origin, "browser-operations-alpha", password);
    await enroll(beta, origin, "browser-operations-beta", password);
    const { assignees } = await get(alpha, "tickets/options");
    const first = assignees.find(
      (user) => user.username === "browser-operations-alpha",
    ).id;
    const second = assignees.find(
      (user) => user.username === "browser-operations-beta",
    ).id;
    const before = await get(alpha, "dashboard");
    const fields = {
      description: "Synthetic overview work",
      requester: "Synthetic requester",
      department: "Slice 5 synthetic",
      kind: "incident",
      category: "General",
    };
    await write(
      alpha,
      "tickets",
      "POST",
      {
        ...fields,
        quick: false,
        title: name,
        impact: 1,
        urgency: 1,
        assignee_ids: [first, second],
      },
      201,
    );
    const quick = {
      ...fields,
      quick: true,
      title: resolvedName,
      resolution_notes: "Synthetic completion",
      assignee_ids: [second],
    };
    const resolved = await write(alpha, "tickets", "POST", quick, 201);
    await alpha.goto(origin);
    await heading(alpha, "Dashboard").waitFor();
    assert.equal(new URL(alpha.url()).hash, "");
    const after = await get(alpha, "dashboard");
    assert.equal(
      after.sections.tickets.total,
      before.sections.tickets.total + 1,
    );
    assert.equal(
      after.accomplishments_by_type.ticket,
      (before.accomplishments_by_type.ticket ?? 0) + 1,
    );
    for (const page of [alpha, beta]) {
      await nav(page, "My Workspace").click();
      await heading(page, "My Workspace").waitFor();
      const scope = await get(page, "workspace");
      assert.deepEqual(
        scope.sections.tickets.items.map((row) => row.title),
        [name],
      );
    }
    await beta
      .getByRole("link", { name: "View all active tickets", exact: true })
      .press("Enter");
    await heading(beta, "Tickets").and(beta.locator(":focus")).waitFor();
    assert.equal(await label(beta, "Assignee").inputValue(), "mine");

    await write(
      beta,
      `tickets/${resolved.id}`,
      "PUT",
      {
        ...quick,
        status: "reopened",
        version: resolved.version,
        resolution_notes: null,
      },
      200,
    );
    const department = await get(beta, "dashboard");
    assert.equal(
      department.accomplishments_by_type.ticket ?? 0,
      before.accomplishments_by_type.ticket ?? 0,
    );
    const firstHistory = await get(alpha, "workspace");
    const secondHistory = await get(beta, "workspace");
    assert.deepEqual(
      firstHistory.sections.contributions.items.map((row) => [
        row.title,
        row.status,
      ]),
      [[resolvedName, "reopened"]],
    );
    assert.equal(secondHistory.sections.contributions.total, 0);
    await nav(alpha, "Development overview").click();
    await heading(alpha, "Development overview")
      .and(alpha.locator(":focus"))
      .waitFor();
  } finally {
    await alpha.close();
    await beta.close();
  }
}
