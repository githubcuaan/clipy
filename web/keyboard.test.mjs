import assert from "node:assert/strict";
import test from "node:test";
import { chooseMode, markDirection, navigationDirection, quickPickIndex } from "./keyboard.mjs";

test("Ctrl-N and Ctrl-P navigate like the arrow keys", () => {
  const key = (name, ctrlKey = false) => ({
    key: name, ctrlKey, altKey: false, metaKey: false, shiftKey: false,
  });
  assert.equal(navigationDirection(key("n", true)), 1);
  assert.equal(navigationDirection(key("p", true)), -1);
  assert.equal(navigationDirection(key("ArrowDown")), 1);
  assert.equal(navigationDirection(key("ArrowUp")), -1);
  assert.equal(navigationDirection(key("n")), 0);
  assert.equal(navigationDirection({ ...key("p", true), shiftKey: true }), 0);
});

test("Tab marks down and Shift-Tab marks up, including GTK's ISO_Left_Tab", () => {
  const key = (name, extra = {}) => ({
    key: name, code: name, ctrlKey: false, altKey: false, metaKey: false, shiftKey: false,
    ...extra,
  });
  assert.equal(markDirection(key("Tab")), 1);
  assert.equal(markDirection(key("Tab", { shiftKey: true })), -1);
  assert.equal(markDirection(key("ISO_Left_Tab", { shiftKey: true })), -1);
  assert.equal(markDirection({ ...key("Unidentified", { shiftKey: true }), code: "Tab", keyCode: 9 }), -1);
  assert.equal(markDirection(key("Tab", { ctrlKey: true })), 0);
  assert.equal(markDirection(key("a")), 0);
});

test("Alt-1 … Alt-9 pick rows 0 … 8 by physical key", () => {
  const alt = (code, extra = {}) => ({
    key: "x", code, ctrlKey: false, altKey: true, metaKey: false, shiftKey: false, ...extra,
  });
  assert.equal(quickPickIndex(alt("Digit1")), 0);
  assert.equal(quickPickIndex(alt("Digit9")), 8);
  assert.equal(quickPickIndex(alt("Digit0")), -1);
  assert.equal(quickPickIndex(alt("KeyA")), -1);
  assert.equal(quickPickIndex(alt("Digit3", { altKey: false })), -1);
  assert.equal(quickPickIndex(alt("Digit3", { ctrlKey: true })), -1);
});

test("Enter, Shift-Enter and Alt-Enter choose paste, plain and copy", () => {
  const enter = (extra = {}) => ({
    key: "Enter", ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, ...extra,
  });
  assert.equal(chooseMode(enter()), "paste");
  assert.equal(chooseMode(enter({ shiftKey: true })), "plain");
  assert.equal(chooseMode(enter({ altKey: true })), "copy");
  assert.equal(chooseMode(enter({ ctrlKey: true })), null);
  assert.equal(chooseMode(enter({ shiftKey: true, altKey: true })), null);
});
