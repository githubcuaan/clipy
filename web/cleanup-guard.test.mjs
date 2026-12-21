import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

const plan = {
  all: 3, duplicates: 2, undated: 1,
  older: [{ days: 1, count: 2 }, { days: 7, count: 1 }, { days: 30, count: 0 }, { days: 90, count: 0 }],
};
const history = [
  { line: "3\tc", label: "c", kind: "text" },
  { line: "2\tb", label: "b", kind: "text" },
  { line: "1\ta", label: "a", kind: "text" },
];
const ctrlShiftD = key("D", { ctrlKey: true, shiftKey: true });
const rows = (picker) => picker.elements.get("#cleanup-list").children.map((row) => row.children[0].textContent);


test("'delete all' defaults to Cancel, empty choices do nothing, Esc steps back", async () => {
  const picker = await loadPicker((command) => {
    if (command === "list_entries") return history;
    if (command === "cleanup_plan") return { ...plan, duplicates: 0 };
    return undefined;
  });
  picker.keydown(ctrlShiftD);
  await tick();
  picker.keydown(key("Enter"));
  const list = picker.elements.get("#cleanup-list");
  assert.equal(list.children[0].getAttribute("aria-selected"), "true");
  picker.keydown(key("Enter"));
  assert.equal(picker.called("cleanup_run").length, 0);
  assert.equal(picker.elements.get("#cleanup").hidden, true, "Cancel closes the menu");

  picker.keydown(ctrlShiftD);
  await tick();
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("Enter"));
  assert.equal(picker.elements.get("#cleanup-title").textContent, "Clean up", "no duplicates: nothing happens");

  picker.keydown(key("ArrowUp"));
  picker.keydown(key("Enter"));
  picker.keydown(key("Escape"));
  assert.equal(picker.elements.get("#cleanup-title").textContent, "Clean up");
  picker.keydown(key("Escape"));
  assert.equal(picker.elements.get("#cleanup").hidden, true);
  assert.equal(picker.called("hide_window").length, 0, "Esc closed the menu, not clipy");
});
