import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

const label = (row) => row.children[0].children[1].textContent;

test("pins are listed first under their own header and act like entries", async () => {
  let pins = [{ id: "p1", label: "me@example.com", kind: "text" }];
  const history = [
    { line: "1\thello", label: "hello", kind: "text" },
    { line: "2\tls -la", label: "ls -la", kind: "code" },
  ];
  const picker = await loadPicker((command, args) => {
    if (command === "list_entries") return history;
    if (command === "list_pins") return pins;
    if (command === "toggle_pin") {
      pins = [{ id: "p2", label: "ls -la", kind: "code" }, ...pins];
      return true;
    }
    return undefined;
  });

  const children = picker.items.children;
  assert.deepEqual(children.map((child) => child.className === "section" ? `# ${child.textContent}` : label(child)),
    ["# Pinned", "me@example.com", "# History", "hello", "ls -la"]);
  assert.equal(picker.elements.get("#count").textContent, "3 / 3");
  // The pin is row 0: selected, previewed and numbered 1, headers skipped.
  assert.equal(children[1].getAttribute("aria-selected"), "true");
  assert.deepEqual(picker.called("preview_entry").at(-1).args, { pin: "p1" });
  assert.equal(children[1].children[0].children[2].textContent, "1");
  assert.equal(children[3].children[0].children[2].textContent, "2");

  // Enter on a pin sends its id instead of a history line.
  picker.keydown(key("Enter"));
  await tick();
  assert.deepEqual(picker.called("choose_entry").at(-1).args, { pin: "p1", mode: "paste" });

  // Ctrl-S on a history entry pins it and keeps that history entry selected.
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("s", { ctrlKey: true }));
  await tick();
  await tick();
  assert.deepEqual(picker.called("toggle_pin").at(-1).args, { line: "2\tls -la" });
  const rows = picker.items.children.filter((child) => child.className !== "section");
  assert.deepEqual(rows.map(label), ["ls -la", "me@example.com", "hello", "ls -la"]);
  assert.equal(rows[3].getAttribute("aria-selected"), "true");

  // Ctrl-D on a pin unpins it through delete_entries.
  picker.keydown(key("ArrowUp"));
  picker.keydown(key("ArrowUp"));
  picker.keydown(key("d", { ctrlKey: true }));
  await tick();
  assert.deepEqual(picker.called("delete_entries").at(-1).args, { entries: [{ pin: "p1" }] });
});
