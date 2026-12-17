import assert from "node:assert/strict";
import test from "node:test";
import { filterEntries, score } from "./search.mjs";

test("matches fuzzy subsequences case-insensitively", () => {
  assert.notEqual(score("Clipboard", "cbd"), null);
  assert.equal(score("Clipboard", "xyz"), null);
  assert.ok(score("clipboard", "clip") > score("c-l-i-p", "clip"));
});

test("preserves history order for equal matches", () => {
  const entries = [{ label: "first" }, { label: "second" }];
  assert.deepEqual(filterEntries(entries, ""), entries);
});
