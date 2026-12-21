import assert from "node:assert/strict";
import test from "node:test";

test("moving the selection is immediate; the preview waits until movement stops", async () => {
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
            return ["1", "2", "3", "4", "5"].map((line) => ({ line, label: `entry ${line}` }));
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
  assert.deepEqual(previews, ["1"], "the first entry is previewed on load");
  previews.length = 0;

  const down = { key: "ArrowDown", ctrlKey: false, altKey: false, metaKey: false, shiftKey: false, preventDefault() {} };
  for (let i = 0; i < 3; i++) documentHandlers.keydown(down);

  const rows = elements.get("#items").children;
  const selectedRows = () => rows.filter((row) => row.getAttribute("aria-selected") === "true");
  assert.deepEqual(selectedRows(), [rows[3]], "selection moved three rows at once");
  assert.deepEqual(previews, [], "no preview while the key is held");

  documentHandlers.keyup(down);
  await new Promise(setImmediate);
  assert.deepEqual(previews, ["4"], "releasing the key previews the row where it stopped");

  // Without a keyup (e.g. mouse movement), the preview still follows after a pause.
  previews.length = 0;
  rows[1].handlers.pointermove();
  assert.deepEqual(selectedRows(), [rows[1]]);
  assert.deepEqual(previews, []);
  await new Promise((resolve) => setTimeout(resolve, 200));
  assert.deepEqual(previews, ["2"]);
});
