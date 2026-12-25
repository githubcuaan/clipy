import assert from "node:assert/strict";
import test from "node:test";
import { filterEntries, parseQuery, score } from "./search.mjs";

test("matches fuzzy subsequences case-insensitively", () => {
  assert.notEqual(score("Clipboard", "cbd"), null);
  assert.equal(score("Clipboard", "xyz"), null);
  assert.ok(score("clipboard", "clip") > score("c-l-i-p", "clip"));
});

test("preserves history order for equal matches", () => {
  const entries = [{ label: "first" }, { label: "second" }];
  assert.deepEqual(filterEntries(entries, ""), entries);
});

test("a kind prefix filters by type before the fuzzy match", () => {
  const entries = [
    { label: "const a = 1;", kind: "code" },
    { label: "https://example.com/const", kind: "url" },
    { label: "[[ binary data 1 KiB png 1x1 ]]", kind: "image" },
    { label: "constant reminder", kind: "text" },
  ];
  const labels = (query) => filterEntries(entries, query).map((entry) => entry.label);
  assert.deepEqual(labels("code:"), ["const a = 1;"]);
  assert.deepEqual(labels("CODE: const"), ["const a = 1;"]);
  assert.deepEqual(labels("url:const"), ["https://example.com/const"]);
  assert.deepEqual(labels("link:"), ["https://example.com/const"]);
  assert.deepEqual(labels("img:"), ["[[ binary data 1 KiB png 1x1 ]]"]);
  assert.deepEqual(labels("text: const"), ["constant reminder"]);
  assert.deepEqual(labels("code: nothing"), []);
  // Unknown prefixes are ordinary search text.
  assert.deepEqual(parseQuery("note: x"), { kind: null, text: "note: x" });
  assert.equal(labels("const").length, 3);
});

test("images match the words OCR found in them, after label matches", () => {
  const entries = [
    { label: "[[ binary data 9 KiB png 800x600 ]]", kind: "image", ocr: "Build failed: cannot find module react-dom" },
    { label: "react notes", kind: "text" },
    { label: "[[ binary data 1 KiB png 10x10 ]]", kind: "image" },
  ];
  const labels = (query) => filterEntries(entries, query).map((entry) => entry.ocr ?? entry.label);
  assert.deepEqual(labels("react"), ["react notes", "Build failed: cannot find module react-dom"]);
  assert.deepEqual(labels("img: module react"), ["Build failed: cannot find module react-dom"]);
  assert.deepEqual(labels("Cannot Find"), ["Build failed: cannot find module react-dom"]);
  // Words must all appear; scattered letters are not enough.
  assert.deepEqual(labels("bfm"), []);
  assert.deepEqual(labels("react vue"), []);
});

test("equal matches are ordered by newest copy time", () => {
  const entries = [
    { label: "note", copiedAt: 300 },
    { label: "note", copiedAt: 100 },
    { label: "note" },
    { label: "note", copiedAt: 200 },
    { label: "notes", copiedAt: 50 },
  ];
  const times = (query) => filterEntries(entries, query).map((entry) => entry.copiedAt);
  assert.deepEqual(times("note"), [300, 200, 100, 50, undefined]);
});

test("without search text the list keeps history order", () => {
  const entries = [{ label: "a", copiedAt: 300 }, { label: "b", copiedAt: 100 }];
  assert.deepEqual(filterEntries(entries, ""), entries);
});
