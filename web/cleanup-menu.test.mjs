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


test("Ctrl-Shift-D opens the menu and 'older than' asks for the days, then confirms", async () => {
  const picker = await loadPicker((command, args) => {
    if (command === "list_entries") return history;
    if (command === "cleanup_plan") return plan;
    if (command === "cleanup_run") return { count: args.days === 1 ? 2 : 0, undoable: true };
    return undefined;
  });
  const menu = picker.elements.get("#cleanup");
  picker.keydown(ctrlShiftD);
  await tick();
  assert.equal(menu.hidden, false);
  assert.equal(picker.called("delete_entries").length, 0, "Ctrl-Shift-D is not Ctrl-D");
  assert.deepEqual(rows(picker), ["Delete all history", "Delete entries older than…", "Delete duplicates"]);

  picker.keydown(key("ArrowDown"));
  picker.keydown(key("Enter"));
  assert.deepEqual(rows(picker), ["Older than 1 day", "Older than 7 days", "Older than 30 days", "Older than 90 days"]);
  picker.keydown(key("Enter"));
  assert.equal(picker.elements.get("#cleanup-title").textContent, "Delete entries older than 1 day?");
  assert.deepEqual(rows(picker), ["Cancel", "Delete 2 entries"]);
  assert.equal(picker.called("cleanup_run").length, 0, "nothing runs before confirming");

  picker.keydown(key("Enter"));
  await tick();
  await tick();
  assert.deepEqual(picker.called("cleanup_run").at(-1).args, { kind: "older", days: 1 });
  assert.equal(menu.hidden, true);
  const toast = picker.elements.get("#toast");
  assert.equal(toast.children[0].textContent, "Deleted 2 entries");
  assert.equal(toast.children[1].className, "toast-hint");
});
