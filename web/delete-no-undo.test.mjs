import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

const history = [
  { line: "3\tc", label: "c", kind: "text" },
  { line: "2\tb", label: "b", kind: "text" },
  { line: "1\ta", label: "a", kind: "text" },
];


test("a deletion that cannot be undone says so and does not take Ctrl-Z", async () => {
  const picker = await loadPicker((command) => {
    if (command === "list_entries") return history;
    if (command === "delete_entries") return { count: 1, undoable: false };
    return undefined;
  });
  picker.keydown(key("d", { ctrlKey: true }));
  await tick();
  await tick();
  const toast = picker.elements.get("#toast");
  assert.equal(toast.children[0].textContent, "Deleted 1 entry");
  assert.equal(toast.children.length, 1, "no Ctrl-Z hint");
  picker.keydown(key("z", { ctrlKey: true }));
  await tick();
  assert.equal(picker.called("undo_delete").length, 0);
});
