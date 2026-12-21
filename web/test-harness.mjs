// Minimal DOM and Tauri stand-ins for loading main.js under node --test.
// Each test file runs in its own process and main.js is cached after the first
// import, so call loadPicker() once per file.

export class Element {
  children = [];
  handlers = {};
  attributes = {};
  className = "";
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

const SELECTORS = [
  "#query", "#items", "#count", "#empty", "#preview-content", "#language",
  "#error", "#close", "#meta", "#paste-bar", "#paste-target", "#paste-keys",
  "#config-error", "#help", "#actions", "#action-list",
  "#origin", "#origin-time", "#origin-app",
    "#toast", "#cleanup", "#cleanup-title", "#cleanup-list", "#cleanup-note",
];

export const tick = () => new Promise(setImmediate);

export function key(name, modifiers = {}) {
  return {
    key: name,
    code: modifiers.code ?? name,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    shiftKey: false,
    preventDefault() {},
    ...modifiers,
  };
}

// `respond(command, args)` answers invoke(); return undefined to use the defaults.
export async function loadPicker(respond = () => undefined) {
  const elements = new Map(SELECTORS.map((selector) => [selector, new Element()]));
  const documentHandlers = {};
  const events = {};
  const calls = [];
  globalThis.document = {
    documentElement: { style: { setProperty() {} } },
    querySelector: (selector) => elements.get(selector),
    createElement: (tag) => Object.assign(new Element(), { tag }),
    addEventListener: (name, handler) => { documentHandlers[name] = handler; },
  };
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: async (command, args) => {
          calls.push({ command, args });
          const answer = await respond(command, args);
          if (answer !== undefined) return answer;
          if (command === "list_entries") return [];
          if (command === "paste_info") return { class: null, autopaste: false, keys: [] };
          if (command === "scheme_colors") return {};
          if (command === "config_errors") return [];
          if (command === "delete_entries") return { count: args.entries.length, undoable: true };
          if (command === "preview_entry") return { kind: "text", content: "x", chars: 1, lines: 1 };
          return null;
        },
      },
      event: { listen: (name, handler) => { events[name] = handler; } },
    },
  };
  await import("./main.js");
  await tick();
  const items = elements.get("#items");
  return {
    elements,
    events,
    calls,
    items,
    keydown: (event) => documentHandlers.keydown(event),
    keyup: (event) => documentHandlers.keyup(event),
    called: (command) => calls.filter((call) => call.command === command),
  };
}

// Text of every element below `node`, depth first.
export function textOf(node) {
  return [node.textContent ?? "", ...(node.children ?? []).map(textOf)].join("");
}
