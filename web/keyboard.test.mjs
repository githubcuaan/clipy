import assert from "node:assert/strict";
import test from "node:test";
import { navigationDirection } from "./keyboard.mjs";

test("Ctrl-N and Ctrl-P navigate like the arrow keys", () => {
  const key = (name, ctrlKey = false) => ({
    key: name, ctrlKey, altKey: false, metaKey: false, shiftKey: false,
  });
  assert.equal(navigationDirection(key("n", true)), 1);
  assert.equal(navigationDirection(key("p", true)), -1);
  assert.equal(navigationDirection(key("ArrowDown")), 1);
  assert.equal(navigationDirection(key("ArrowUp")), -1);
  assert.equal(navigationDirection(key("n")), 0);
  assert.equal(navigationDirection({ ...key("p", true), shiftKey: true }), 0);
});
