import assert from "node:assert/strict";
import test from "node:test";
import { markdown, safeHref } from "../src/resources/markdown.ts";

test("Markdown emits text for HTML and never turns unsafe destinations into links", () => {
  const result = markdown(
    "<img src=x onerror=alert(1)>\n\n[Click](javascript:alert(1)) [Data](data:text/html,script)\n\n[Guide](https://docs.internal/guide)",
  );
  assert.equal(result[0].lines[0][0].type, "text");
  assert.match(result[0].lines[0][0].text, /onerror/);
  assert.equal(
    result[1].lines[0].some((span) => span.href),
    false,
  );
  assert.equal(result[2].lines[0][0].href, "https://docs.internal/guide");
  for (const value of [
    "//docs.internal",
    "file:///tmp/read",
    "java\nscript:alert(1)",
    "https:///docs.internal",
    "https://user:pass@docs.internal",
    "https://docs.internal\\@elsewhere",
  ]) {
    assert.equal(safeHref(value), undefined);
  }
  assert.equal(
    safeHref("http://10.12.3.4:8080/#guide"),
    "http://10.12.3.4:8080/#guide",
  );
});

test("Markdown keeps code literal and supports headings, emphasis and list items", () => {
  const result = markdown(
    "# Runbook\n\n- **Check** logs\n- *Restart* manually\n\n```text\n<a href='javascript:x'>literal</a>\n```",
  );
  assert.deepEqual(
    result.map((block) => block.type),
    ["h2", "ul", "pre"],
  );
  assert.equal(result[1].lines[0][0].type, "strong");
  assert.equal(result[1].lines[1][0].type, "em");
  assert.equal(result[2].lines[0][0].type, "text");
});
