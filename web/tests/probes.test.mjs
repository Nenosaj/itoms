import test from "node:test";
import assert from "node:assert/strict";
import { check } from "../src/probes.ts";

for (const [probe, status] of [
  ["health", "ok"],
  ["ready", "ready"],
]) {
  test(`${probe} requires a matching 200 response`, async () => {
    const request = async (url, options) => {
      assert.equal(url, `/api/${probe}`);
      assert.equal(options.cache, "no-store");
      assert.equal(options.redirect, "error");
      assert.ok(options.signal instanceof AbortSignal);
      return Response.json({ status });
    };
    assert.equal(await check(probe, request), true);
    for (const response of [
      Response.json({ status }, { status: 503 }),
      Response.json({ status: probe === "health" ? "ready" : "ok" }),
      Response.json({ status: "unknown" }),
      new Response("invalid"),
    ]) {
      assert.equal(await check(probe, async () => response), false);
    }
    const offline = async () => {
      throw new Error("offline");
    };
    assert.equal(await check(probe, offline), false);
  });
}
