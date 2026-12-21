import assert from "node:assert/strict";
import test from "node:test";

test("reopening selects and shows the newest entry", async () => {
  class Element {
    children = [];
    handlers = {};
    attributes = {};
    scrollTop = 0;
    value = "";
    textContent = "";
    addEventListener(name, handler) { this.handlers[name] = handler; }
    dispatch(name) { this.handlers[name]?.({}); }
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

  const events = {};
  globalThis.document = {
    querySelector: (selector) => elements.get(selector),
    createElement: () => new Element(),
    addEventListener() {},
  };
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: async (command) => {
          if (command === "list_entries") {
            return [{ line: "1", label: "newest" }, { line: "2", label: "older" }];
          }
          if (command === "paste_info") {
            return { class: "kitty", autopaste: true, keys: ["Ctrl", "Shift", "V"] };
          }
          return { kind: "text", content: "preview", chars: 7, lines: 1 };
        },
      },
      event: { listen: (name, handler) => { events[name] = handler; } },
    },
  };
  await import("./main.js");
  await new Promise(setImmediate);

  const items = elements.get("#items");
  assert.equal(elements.get("#count").textContent, "2 / 2");
  assert.equal(elements.get("#paste-target").textContent, "Paste into kitty");
  assert.equal(elements.get("#paste-keys").children.length, 3);
  assert.equal(elements.get("#meta").textContent, "1 line · 7 chars");
  items.children[1].dispatch("pointermove");
  assert.equal(items.children[1].getAttribute("aria-selected"), "true");
  items.scrollTop = 40;
  events["clipy-opened"]();
  await new Promise(setImmediate);
  // A stationary pointer can be above an old row when the list is rebuilt.
  items.children[1].dispatch("mouseenter");
  assert.equal(items.children[0].getAttribute("aria-selected"), "true");
  assert.equal(items.scrollTop, 0);
  items.children[1].dispatch("pointermove");
  assert.equal(items.children[1].getAttribute("aria-selected"), "true");
});
