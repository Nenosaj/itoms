import assert from "node:assert/strict";
import { test } from "node:test";
import {
  button,
  heading,
  label,
  launch,
  startFrontend,
  submit,
} from "./ticket-browser-support.mjs";

test("Change review submits the displayed version and refreshes the independent decision", async () => {
  const frontend = await startFrontend();
  let browser;
  try {
    browser = await launch();
    const page = await browser.newPage();
    page.setDefaultTimeout(8000);
    const detail = {
      record: {
        id: 1,
        version: 4,
        title: "Synthetic emergency change",
        reference: "CHG-000001",
        status: "failed",
        change_type: "emergency",
        risk: "high",
        outcome: "Synthetic implementation failed.",
      },
      assignees: [{ id: 2, username: "synthetic-implementer" }],
      evidence: [],
      review: {
        outstanding: "retrospective",
        can_review: true,
        decision: null,
        history: [],
      },
    };
    let decision;
    await page.route("**/api/**", async (route) => {
      const { pathname } = new URL(route.request().url());
      switch (pathname) {
        case "/api/auth/session":
          return route.fulfill({
            json: { username: "synthetic-peer", role: "operator" },
          });
        case "/api/changes/1":
          return route.fulfill({ json: detail });
        case "/api/service-links/change/1":
          return route.fulfill({
            json: {
              items: [
                {
                  kind: "problem",
                  id: 9,
                  title: "Synthetic related problem",
                  reference: "PRB-000009",
                },
              ],
            },
          });
        case "/api/changes/1/reviews":
          decision = route.request().postDataJSON();
          detail.record.version++;
          detail.review = {
            outstanding: null,
            can_review: false,
            decision: decision.decision,
            history: [
              {
                id: 1,
                revision: 1,
                phase: "retrospective",
                decision: decision.decision,
                reviewer: "synthetic-peer",
                comment: decision.comment,
                reviewed_at: "2026-12-16T02:00:00Z",
              },
            ],
          };
          return route.fulfill({ json: detail });
        default:
          return route.fulfill({
            json: { items: [], before: null, assignees: [] },
          });
      }
    });
    await page.goto(frontend.origin + "/#changes/1");
    await page.getByText("Retrospective review due").waitFor();
    const link = page.getByRole("link", { name: /Synthetic related problem/ });
    assert.equal(await link.getAttribute("href"), "#problems/9");
    await label(page, "Decision").selectOption("rejected");
    await label(page, "Review comments").fill("Synthetic follow-up required.");
    await submit(
      page,
      "Record decision",
      "POST",
      "/api/changes/1/reviews",
      200,
    );
    assert.deepEqual(decision, {
      version: 4,
      decision: "rejected",
      comment: "Synthetic follow-up required.",
    });
    await page.getByText("Synthetic follow-up required.").waitFor();
    await page
      .getByText("Retrospective review due")
      .waitFor({ state: "hidden" });
    assert.equal(await heading(page, "Synthetic emergency change").count(), 1);
  } finally {
    await browser?.close();
    await frontend.close();
  }
});

test("Finding validation and stale errors keep focus on the error and allow recovery", async () => {
  const frontend = await startFrontend();
  let browser;
  try {
    browser = await launch();
    const page = await browser.newPage();
    page.setDefaultTimeout(8000);
    const detail = {
      record: {
        id: 1,
        version: 2,
        title: "Synthetic keyboard finding",
        reference: "FND-000001",
        description: "Synthetic controls",
        status: "open",
        category: "operations",
        source: "inspection",
        severity: "high",
      },
      assignees: [],
      evidence: [],
      review: null,
    };
    await page.route("**/api/**", (route) => {
      const request = route.request();
      switch (new URL(request.url()).pathname) {
        case "/api/auth/session":
          return route.fulfill({
            json: { username: "synthetic-governance", role: "operator" },
          });
        case "/api/findings/1":
          if (request.method() !== "PUT")
            return route.fulfill({ json: detail });
          if (!request.postDataJSON().resolution)
            return route.fulfill({
              status: 400,
              json: { error: "Document remediation results." },
            });
          detail.record.version = 3;
          return route.fulfill({
            status: 409,
            json: { error: "This record was changed by another staff member." },
          });
        default:
          return route.fulfill({
            json: { items: [], before: null, assignees: [] },
          });
      }
    });
    await page.goto(frontend.origin + "/#findings/1");
    await button(page, "Edit finding").press("Enter");
    await page.locator("#service-status").selectOption("resolved");
    await page.locator("#service-title").fill("Draft finding title");
    await button(page, "Save changes").press("Enter");
    const alert = page.getByRole("alert");
    await alert.filter({ hasText: "Document remediation results." }).waitFor();
    await page.locator('[role="alert"]:focus').waitFor();
    assert.equal(
      await page.locator("#service-title").inputValue(),
      "Draft finding title",
    );
    await page
      .locator("#service-resolution")
      .fill("Recorded synthetic remediation.");
    await button(page, "Save changes").press("Enter");
    await alert
      .filter({ hasText: "changed by another staff member" })
      .waitFor();
    await page.locator('[role="alert"]:focus').waitFor();
    assert.equal(
      await page.locator("#service-resolution").inputValue(),
      "Recorded synthetic remediation.",
    );
    await button(page, "Discard edits and reload").press("Enter");
    await page.locator("h1:focus").waitFor();
    assert.equal(await heading(page, "Synthetic keyboard finding").count(), 1);
  } finally {
    await browser?.close();
    await frontend.close();
  }
});
