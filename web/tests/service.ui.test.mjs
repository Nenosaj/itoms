import assert from "node:assert/strict";
import { test } from "node:test";
import {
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
