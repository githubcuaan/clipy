import assert from "node:assert/strict";
import test from "node:test";

test("config.toml problems are shown until they are fixed", async () => {
  class Element {
    children = [];
    handlers = {};
    attributes = {};
    hidden = false;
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

  const events = {};
  let configErrors = [
    "/home/me/.config/clipy/config.toml: TOML parse error at line 3, column 9: invalid string",
    "/home/me/.config/clipy/config.toml: paste.delay = 99: must be between 0 and 30",
  ];
  globalThis.document = {
    documentElement: { style: { setProperty() {} } },
    querySelector: (selector) => elements.get(selector),
    createElement: () => new Element(),
    addEventListener() {},
  };
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: async (command) => {
          if (command === "list_entries") return [{ line: "1", label: "entry" }];
          if (command === "paste_info") return { class: null, autopaste: false, keys: [] };
          if (command === "scheme_colors") return {};
          if (command === "config_errors") return configErrors;
          return { kind: "text", content: "preview", chars: 7, lines: 1 };
        },
      },
      event: { listen: (name, handler) => { events[name] = handler; } },
    },
  };
  await import("./main.js");
  await new Promise(setImmediate);

  const banner = elements.get("#config-error");
  assert.equal(banner.hidden, false);
  assert.equal(banner.textContent, configErrors.join("\n"));
  // Reloading the list must not wipe the config problem.
  assert.equal(elements.get("#count").textContent, "1 / 1");
  assert.equal(banner.textContent, configErrors.join("\n"));

  configErrors = [];
  events["clipy-opened"]();
  await new Promise(setImmediate);
  assert.equal(banner.hidden, true, "fixing the file and reopening hides the banner");
  assert.equal(banner.textContent, "");
});
