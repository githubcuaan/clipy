import assert from "node:assert/strict";
import test from "node:test";
import { renderPreview, splitLines } from "./preview.mjs";

class Node {
  constructor(tag) { this.tag = tag; this.children = []; this.className = ""; this.textContent = ""; }
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.children = children; }
}

test("splits tokens into numbered lines and drops the trailing newline", () => {
  const lines = splitLines([
    { text: "let a", kind: "keyword" },
    { text: " = 1;\n\nlet b\n", kind: null },
  ]);
  assert.deepEqual(lines, [
    [{ text: "let a", kind: "keyword" }, { text: " = 1;", kind: null }],
    [],
    [{ text: "let b", kind: null }],
  ]);
});

test("renders code as text nodes with syntax classes and line numbers, not HTML", () => {
  globalThis.document = { createElement: (tag) => new Node(tag) };
  const container = new Node("div");
  const label = {};
  const meta = {};
  renderPreview(container, label, {
    kind: "code", language: "HTML", chars: 25, lines: 1,
    tokens: [{ text: "<script>alert(1)</script>", kind: "tag" }],
  }, meta);
  assert.equal(label.textContent, "HTML");
  assert.equal(meta.textContent, "1 line · 25 chars");
  const [row] = container.children;
  assert.equal(row.className, "code-line");
  assert.equal(row.children[0].textContent, "1");
  const [token] = row.children[1].children;
  assert.equal(token.textContent, "<script>alert(1)</script>");
  assert.equal(token.className, "syntax-tag");
});

test("labels plain text with its size", () => {
  globalThis.document = { createElement: (tag) => new Node(tag) };
  const container = new Node("div");
  const label = {};
  const meta = {};
  renderPreview(container, label, { kind: "text", content: "a\nb", chars: 3, lines: 2 }, meta);
  assert.equal(label.textContent, "text");
  assert.equal(meta.textContent, "2 lines · 3 chars");
  assert.equal(container.textContent, "a\nb");
});
