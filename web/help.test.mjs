import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

test("? on an empty search and F1 toggle help; Esc closes it first", async () => {
  const entries = [{ line: "1", label: "one", kind: "text" }, { line: "2", label: "two", kind: "text" }];
  const picker = await loadPicker((command) => (command === "list_entries" ? entries : undefined));
  const help = picker.elements.get("#help");
  const query = picker.elements.get("#query");
  assert.equal(help.hidden, true);

  picker.keydown(key("?"));
  assert.equal(help.hidden, false, "? opens help");

  // While help is open, list keys do nothing and Esc only closes help.
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("Enter"));
  picker.keydown(key("Escape"));
  await tick();
  assert.equal(help.hidden, true);
  assert.equal(picker.called("choose_entry").length, 0);
  assert.equal(picker.called("hide_window").length, 0, "Esc did not hide clipy");
  assert.equal(picker.items.children[0].getAttribute("aria-selected"), "true");

  picker.keydown(key("F1"));
  assert.equal(help.hidden, false, "F1 opens help");
  picker.keydown(key("F1"));
  assert.equal(help.hidden, true, "F1 closes it again");

  // With text in the search, ? is just a character to search for.
  query.value = "what";
  picker.keydown(key("?"));
  assert.equal(help.hidden, true);

  // Reopening the picker never shows help left open.
  query.value = "";
  picker.keydown(key("?"));
  picker.events["clipy-opened"]();
  assert.equal(help.hidden, true);

  // Esc with help closed hides clipy as before.
  picker.keydown(key("Escape"));
  await tick();
  assert.equal(picker.called("hide_window").length, 1);
});
