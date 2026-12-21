import assert from "node:assert/strict";
import test from "node:test";
import { key, loadPicker, tick } from "./test-harness.mjs";

test("the toast fades out before it is hidden, and the undo is dropped", async () => {
  const timers = [];
  globalThis.setTimeout = (callback, delay) => {
    timers.push({ callback, delay });
    return timers.length;
  };
  globalThis.clearTimeout = () => {};
  const picker = await loadPicker((command) => {
    if (command === "list_entries") return [{ line: "1\ta", label: "a", kind: "text" }];
    return undefined;
  });
  const toast = picker.elements.get("#toast");
  picker.keydown(key("d", { ctrlKey: true }));
  await tick();
  await tick();
  assert.equal(toast.hidden, false);

  // The 8 s timer ends: the toast starts leaving but is still there.
  timers.findLast((timer) => timer.delay === 8000).callback();
  assert.match(toast.className, /\bleaving\b/);
  assert.equal(toast.hidden, false);
  assert.equal(picker.called("discard_undo").length, 1);

  // After the animation it is hidden.
  timers.findLast((timer) => timer.delay === 160).callback();
  assert.equal(toast.hidden, true);

  // Ctrl-Z no longer does anything.
  picker.keydown(key("z", { ctrlKey: true }));
  await tick();
  assert.equal(picker.called("undo_delete").length, 0);
});
