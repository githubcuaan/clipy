import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

test("Tab marks entries and Enter pastes them together in marking order", async () => {
  const history = ["a", "b", "c", "d"].map((label, i) => ({ line: `${i}\t${label}`, label, kind: "text" }));
  const pins = [{ id: "p1", label: "pinned", kind: "text" }];
  const picker = await loadPicker((command) => {
    if (command === "list_entries") return history;
    if (command === "list_pins") return pins;
    if (command === "paste_info") return { class: "kitty", autopaste: true, keys: ["Ctrl", "Shift", "V"] };
    return undefined;
  });
  const rows = () => picker.items.children.filter((child) => child.className !== "section");
  const marked = () => rows().filter((row) => row.className.includes("marked"));
  const count = picker.elements.get("#count");

  // Rows: pinned, a, b, c, d (selected: pinned).
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("Tab")); // mark b, move to c
  assert.equal(rows()[3].getAttribute("aria-selected"), "true", "Tab moves down after marking");
  picker.keydown(key("Unidentified", { shiftKey: true, code: "Tab" })); // mark c, move up to b
  assert.equal(rows()[2].getAttribute("aria-selected"), "true", "Shift-Tab moves up");
  assert.equal(marked().length, 2);
  picker.keydown(key("ArrowUp"));
  picker.keydown(key("ArrowUp"));
  picker.keydown(key("Tab")); // mark the pin
  assert.equal(count.textContent, "5 / 5 · 3 marked");

  // Tab on a marked entry unmarks it.
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("Tab")); // unmark b
  assert.equal(count.textContent, "5 / 5 · 2 marked");
  assert.deepEqual(marked().map((row) => row.children[0].children[1].textContent), ["pinned", "c"]);
  assert.equal(picker.elements.get("#paste-target").textContent, "Paste 2 entries into kitty");

  // Marks survive a search that hides them.
  const query = picker.elements.get("#query");
  query.value = "a";
  query.handlers.input();
  assert.equal(count.textContent, "1 / 5 · 2 marked");

  picker.keydown(key("Enter", { shiftKey: true }));
  await tick();
  assert.deepEqual(picker.called("choose_entries").at(-1).args, {
    entries: [{ line: "2\tc" }, { pin: "p1" }],
    mode: "plain",
  });
  assert.equal(picker.called("choose_entry").length, 0, "nothing is pasted alone");
  assert.equal(count.textContent, "1 / 5", "marks are cleared after pasting");

  // Without marks, Enter pastes the selected entry as before.
  picker.keydown(key("Enter"));
  await tick();
  assert.deepEqual(picker.called("choose_entry").at(-1).args, { line: "0\ta", mode: "paste" });
});
