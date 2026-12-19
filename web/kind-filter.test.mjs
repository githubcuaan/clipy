import assert from "node:assert/strict";
import test from "node:test";
import { loadPicker } from "./test-harness.mjs";

test("rows show their kind and a prefix narrows the list", async () => {
  const entries = [
    { line: "1", label: "const a = 1;", kind: "code" },
    { line: "2", label: "https://example.com", kind: "url" },
    { line: "3", label: "[[ binary data 1 KiB png 1x1 ]]", kind: "image" },
    { line: "4", label: "hello", kind: "text" },
  ];
  const picker = await loadPicker((command) => (command === "list_entries" ? entries : undefined));
  const icons = () => picker.items.children.map((row) => row.children[0].children[0].textContent);
  assert.deepEqual(icons(), ["‹›", "↗", "▧", "≡"]);

  const query = picker.elements.get("#query");
  query.value = "url:";
  query.handlers.input();
  assert.deepEqual(icons(), ["↗"]);
  assert.equal(picker.elements.get("#count").textContent, "1 / 4 · url");
});
