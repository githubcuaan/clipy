import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

test("Ctrl-K lists the entry's actions and runs the chosen one", async () => {
  const history = [
    { line: "1\thttps://a.com/?utm_source=x", label: "https://a.com/?utm_source=x", kind: "url" },
    { line: "2\t[[ binary data 1 KiB png 1x1 ]]", label: "[[ binary data 1 KiB png 1x1 ]]", kind: "image" },
    { line: "3\tplain", label: "plain", kind: "text" },
  ];
  const picker = await loadPicker((command, args) => {
    if (command === "list_entries") return history;
    if (command === "entry_actions") {
      if (args.line.startsWith("1")) {
        return [{ id: "open-url", title: "Open in browser" }, { id: "clean-url", title: "Remove tracking parameters" }];
      }
      if (args.line.startsWith("2")) return [{ id: "save-image", title: "Save to Pictures" }];
      return [];
    }
    if (command === "run_action" && args.action === "save-image") {
      return { kind: "saved", path: "/home/me/Pictures/clipy-1.png" };
    }
    if (command === "run_action") return { kind: "done" };
    return undefined;
  });
  const menu = picker.elements.get("#actions");
  const list = picker.elements.get("#action-list");

  picker.keydown(key("k", { ctrlKey: true }));
  await tick();
  assert.equal(menu.hidden, false);
  assert.deepEqual(picker.called("entry_actions").at(-1).args, { line: "1\thttps://a.com/?utm_source=x" });
  assert.deepEqual(list.children.map((row) => row.textContent), ["Open in browser", "Remove tracking parameters"]);

  // Arrows move inside the menu, not the list; Enter runs the action.
  picker.keydown(key("ArrowDown"));
  assert.equal(list.children[1].getAttribute("aria-selected"), "true");
  assert.equal(picker.items.children[0].getAttribute("aria-selected"), "true", "list selection unchanged");
  picker.keydown(key("Enter"));
  await tick();
  assert.equal(menu.hidden, true);
  assert.deepEqual(picker.called("run_action").at(-1).args, {
    line: "1\thttps://a.com/?utm_source=x", action: "clean-url", mode: "paste",
  });

  // Alt-Enter in the menu only copies; Esc closes the menu without hiding clipy.
  picker.keydown(key("k", { ctrlKey: true }));
  await tick();
  picker.keydown(key("Enter", { altKey: true }));
  await tick();
  assert.equal(picker.called("run_action").at(-1).args.mode, "copy");
  picker.keydown(key("k", { ctrlKey: true }));
  await tick();
  picker.keydown(key("Escape"));
  await tick();
  assert.equal(menu.hidden, true);
  assert.equal(picker.called("hide_window").length, 0);

  // Saving an image reports where it went.
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("k", { ctrlKey: true }));
  await tick();
  picker.keydown(key("Enter"));
  await tick();
  const status = picker.elements.get("#error");
  assert.equal(status.textContent, "Saved /home/me/Pictures/clipy-1.png");
  assert.equal(status.className, "status");

  // An entry without actions says so instead of opening an empty menu.
  picker.keydown(key("ArrowDown"));
  picker.keydown(key("k", { ctrlKey: true }));
  await tick();
  assert.equal(menu.hidden, true);
  assert.equal(status.textContent, "No actions for this entry.");
  assert.equal(status.className, "");
});
