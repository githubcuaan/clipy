import assert from "node:assert/strict";
import test from "node:test";

test("a long history builds only the first rows, more as the selection or scroll reaches them", async () => {
  class Element {
    children = [];
    handlers = {};
    attributes = {};
    scrollTop = 0;
    value = "";
    textContent = "";
    addEventListener(name, handler) { this.handlers[name] = handler; }
    setAttribute(name, value) { this.attributes[name] = value; }
    getAttribute(name) { return this.attributes[name]; }
    replaceChildren(...children) { this.children = children; }
    append(...children) { this.children.push(...children); }
    focus() {}
    scrollIntoView() {}
  }

  const elements = new Map();
  for (const selector of [
    "#query", "#items", "#count", "#empty", "#preview-content",
    "#language", "#error", "#close", "#meta", "#paste-bar", "#paste-target",
    "#paste-keys", "#config-error", "#help", "#actions", "#action-list",
    "#origin", "#origin-time", "#origin-app",
    "#toast", "#cleanup", "#cleanup-title", "#cleanup-list", "#cleanup-note",
  ]) elements.set(selector, new Element());

  const documentHandlers = {};
  const previews = [];
  globalThis.document = {
    documentElement: { style: { setProperty() {} } },
    querySelector: (selector) => elements.get(selector),
    createElement: () => new Element(),
    addEventListener: (name, handler) => { documentHandlers[name] = handler; },
  };
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: async (command, args) => {
          if (command === "list_entries") {
            return Array.from({ length: 1000 }, (_, i) => String(i + 1)).map((line) => ({ line, label: `entry ${line}` }));
          }
          if (command === "paste_info") return { class: null, autopaste: false, keys: [] };
          if (command === "scheme_colors") return {};
          if (command === "preview_entry") previews.push(args.line);
          return { kind: "text", content: "preview", chars: 7, lines: 1 };
        },
      },
      event: { listen() {} },
    },
  };
  await import("./main.js");
  await new Promise(setImmediate);
  const items = elements.get("#items");
  assert.equal(items.children.length, 100, "only the first batch is built");

  const down = { key: "ArrowDown", ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, preventDefault() {} };
  for (let i = 0; i < 90; i++) documentHandlers.keydown(down);
  assert.equal(items.children.length, 111, "moving down builds rows ahead of the selection");
  assert.equal(items.children[90].getAttribute("aria-selected"), "true");

  items.scrollTop = 5000;
  items.clientHeight = 400;
  items.scrollHeight = 5400;
  items.handlers.scroll();
  assert.equal(items.children.length, 211, "scrolling to the bottom builds the next batch");
});
