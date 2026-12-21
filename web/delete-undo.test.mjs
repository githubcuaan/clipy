import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

const history = [
  { line: "3\tc", label: "c", kind: "text" },
  { line: "2\tb", label: "b", kind: "text" },
  { line: "1\ta", label: "a", kind: "text" },
];


test("Ctrl-D deletes the marked entries together, then Ctrl-Z undoes it", async () => {
  let entries = history;
  const picker = await loadPicker((command, args) => {
    if (command === "list_entries") return entries;
    if (command === "delete_entries") {
      entries = entries.filter((entry) => !args.entries.some(({ line }) => line === entry.line));
      return { count: args.entries.length, undoable: true };
    }
    if (command === "undo_delete") {
      entries = history;
      return 2;
    }
    return undefined;
  });
  const toast = picker.elements.get("#toast");
  assert.equal(toast.hidden, true);

  // Mark "c" and "b" with Tab, then delete both.
  picker.keydown(key("Tab"));
  picker.keydown(key("Tab"));
  picker.keydown(key("d", { ctrlKey: true }));
  await tick();
  await tick();
  assert.deepEqual(picker.called("delete_entries").at(-1).args, {
    entries: [{ line: "3\tc" }, { line: "2\tb" }],
  });
  assert.equal(picker.items.children.length, 1);
  assert.equal(toast.hidden, false);
  assert.equal(toast.children[0].textContent, "Deleted 2 entries");
  const hint = toast.children[1];
  assert.deepEqual(hint.children.map((node) => node.textContent), ["Ctrl", "Z", "to undo"]);
  assert.equal(hint.children[0].tag, "kbd");

  picker.keydown(key("z", { ctrlKey: true }));
  await tick();
  await tick();
  assert.equal(picker.called("undo_delete").length, 1);
  assert.equal(picker.items.children.length, 3);
  assert.equal(toast.children[0].textContent, "Restored 2 entries");
  assert.equal(toast.children.length, 1);

  // Nothing left to undo: Ctrl-Z is left to the search box.
  let prevented = false;
  picker.keydown(key("z", { ctrlKey: true, preventDefault: () => { prevented = true; } }));
  await tick();
  assert.equal(prevented, false);
  assert.equal(picker.called("undo_delete").length, 1);
});
