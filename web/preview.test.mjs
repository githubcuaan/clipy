import assert from "node:assert/strict";
import test from "node:test";
import { renderPreview } from "./preview.mjs";

test("renders code as text nodes with syntax classes, not HTML", () => {
  globalThis.document = { createElement: (tag) => ({ tag }) };
  const container = { replaceChildren(...children) { this.children = children; } };
  const label = {};
  renderPreview(container, label, {
    kind: "code", language: "HTML",
    tokens: [{ text: "<script>alert(1)</script>", kind: "tag" }],
  });
  assert.equal(label.textContent, "HTML");
  assert.deepEqual(container.children, [{
    tag: "span", textContent: "<script>alert(1)</script>",
    className: "syntax-tag",
  }]);
});
