import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

test("the preview shows when and from which app the selected entry was copied", async () => {
  const now = Math.floor(Date.now() / 1000);
  const entries = [
    { line: "3\tnew", label: "new", kind: "text", copiedAt: now - 130, app: "firefox" },
    { line: "2\tno app", label: "no app", kind: "text", copiedAt: now - 7200 },
    { line: "1\told", label: "old", kind: "text" },
  ];
  const picker = await loadPicker((command) => (command === "list_entries" ? entries : undefined));
  const origin = picker.elements.get("#origin");
  const time = picker.elements.get("#origin-time");
  const app = picker.elements.get("#origin-app");

  assert.equal(origin.hidden, false);
  assert.equal(time.textContent, "2 min ago");
  assert.equal(app.textContent, "firefox");
  assert.equal(app.hidden, false);

  picker.keydown(key("ArrowDown"));
  picker.keyup(key("ArrowDown"));
  await tick();
  assert.equal(time.textContent, "2 h ago");
  assert.equal(app.hidden, true);

  picker.keydown(key("ArrowDown"));
  picker.keyup(key("ArrowDown"));
  await tick();
  assert.equal(origin.hidden, true);
});
