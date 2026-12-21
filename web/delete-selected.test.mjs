import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

const history = [
  { line: "3\tc", label: "c", kind: "text" },
  { line: "2\tb", label: "b", kind: "text" },
  { line: "1\ta", label: "a", kind: "text" },
];


test("without marks Ctrl-D deletes the selected entry only", async () => {
  const picker = await loadPicker((command) => (command === "list_entries" ? history : undefined));
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("d", { ctrlKey: true }));
  await tick();
  assert.deepEqual(picker.called("delete_entries").at(-1).args, { entries: [{ line: "2\tb" }] });
});
