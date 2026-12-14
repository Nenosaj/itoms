import test from "node:test";
import assert from "node:assert/strict";

const down = process.env.ITOMS_TEST_DOWN === "1";
const origin = process.env.ITOMS_BROWSER_API ?? "http://127.0.0.1:38180";
assert.match(origin, /^http:\/\/127\.0\.0\.1:\d+$/);
for (const probe of ["health", "ready"]) {
  test(`live ${probe}`, async () => {
    const response = await fetch(`${origin}/api/${probe}`, {
      signal: AbortSignal.timeout(5000),
      redirect: "error",
    });
    const unavailable = down && probe === "ready";
    assert.equal(response.status, unavailable ? 503 : 200);
    const status = probe === "health" ? "ok" : "ready";
    assert.deepEqual(await response.json(), {
      status: unavailable ? "unavailable" : status,
    });
  });
}
