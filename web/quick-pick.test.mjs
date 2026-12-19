import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker } from "./test-harness.mjs";

test("Alt-1 … Alt-9 choose the matching row without navigating", async () => {
  const entries = Array.from({ length: 12 }, (_, i) => ({ line: `${i + 1}`, label: `entry ${i + 1}` }));
  const picker = await loadPicker((command) => (command === "list_entries" ? entries : undefined));

  const badges = picker.items.children.map((row) =>
    row.children[0].children.find((child) => child.className === "entry-index")?.textContent);
  assert.deepEqual(badges.slice(0, 9), ["1", "2", "3", "4", "5", "6", "7", "8", "9"]);
  assert.deepEqual(badges.slice(9), [undefined, undefined, undefined], "only nine rows get a number");

  picker.keydown(key("3", { code: "Digit3", altKey: true }));
  await new Promise(setImmediate);
  assert.deepEqual(picker.called("choose_entry").map((call) => call.args.line), ["3"]);

  // Numbers follow the filtered list, not the history position.
  picker.elements.get("#query").value = "entry 1";
  picker.elements.get("#query").handlers.input();
  picker.keydown(key("2", { code: "Digit2", altKey: true }));
  await new Promise(setImmediate);
  const second = picker.items.children[1].children[0].children[1].textContent;
  assert.equal(picker.called("choose_entry").at(-1).args.line, second.replace("entry ", ""));

  // A digit without Alt is typed into the search box, not picked.
  picker.keydown(key("4", { code: "Digit4" }));
  await new Promise(setImmediate);
  assert.equal(picker.called("choose_entry").length, 2);
});
