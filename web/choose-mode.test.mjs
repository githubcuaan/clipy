import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

test("Enter variants send the matching mode for the selected entry", async () => {
  const entries = [{ line: "1", label: "first" }, { line: "2", label: "second" }];
  const picker = await loadPicker((command) => (command === "list_entries" ? entries : undefined));

  picker.keydown(key("Enter"));
  picker.keydown(key("Enter", { shiftKey: true }));
  picker.keydown(key("Enter", { altKey: true }));
  picker.keydown(key("Enter", { ctrlKey: true }));
  await tick();
  assert.deepEqual(
    picker.called("choose_entry").map((call) => call.args),
    [
      { line: "1", mode: "paste" },
      { line: "1", mode: "plain" },
      { line: "1", mode: "copy" },
    ],
  );

  // Clicking a row pastes it.
  picker.items.children[1].children[0].handlers.click();
  await tick();
  assert.deepEqual(picker.called("choose_entry").at(-1).args, { line: "2", mode: "paste" });
});
