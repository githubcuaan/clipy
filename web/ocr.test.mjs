import assert from "node:assert/strict";
import test from "node:test";
import { loadPicker, tick } from "./test-harness.mjs";

test("OCR text that arrives later makes a screenshot searchable", async () => {
  const screenshot = { line: "2\t[[ binary data 9 KiB png 800x600 ]]", label: "[[ binary data 9 KiB png 800x600 ]]", kind: "image" };
  let errors = [];
  const picker = await loadPicker((command) => {
    if (command === "list_entries") return [{ line: "1\tnotes", label: "notes", kind: "text" }, screenshot];
    if (command === "config_errors") return errors;
    return undefined;
  });
  const query = picker.elements.get("#query");
  query.value = "invoice total";
  query.handlers.input();
  assert.equal(picker.items.children.length, 0);

  picker.events["ocr-updated"]({ payload: { kind: "text", line: screenshot.line, text: "Invoice #42 total 99 EUR" } });
  assert.equal(picker.items.children.length, 1);
  assert.equal(picker.items.children[0].children[0].children[1].textContent, screenshot.label);

  // A setup problem (no tesseract) shows in the banner.
  errors = ["OCR is on, but tesseract is not installed."];
  picker.events["ocr-updated"]({ payload: { kind: "error", message: errors[0] } });
  await tick();
  const banner = picker.elements.get("#config-error");
  assert.equal(banner.hidden, false);
  assert.equal(banner.textContent, errors[0]);
});
