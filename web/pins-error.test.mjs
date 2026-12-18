import assert from "node:assert/strict";
import test from "node:test";
import { loadPicker } from "./test-harness.mjs";

const label = (row) => row.children[0].children[1].textContent;

test("the history still shows when pins.json cannot be read", async () => {
  const picker = await loadPicker((command) => {
    if (command === "list_entries") return [{ line: "1", label: "hello", kind: "text" }];
    if (command === "list_pins") throw "pins.json: expected value at line 1";
    return undefined;
  });
  assert.equal(picker.items.children.length, 1);
  assert.equal(label(picker.items.children[0]), "hello");
  assert.match(picker.elements.get("#error").textContent, /pins\.json/);
});
