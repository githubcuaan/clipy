import { filterEntries } from "./search.mjs";
import { navigationDirection } from "./keyboard.mjs";
import { renderPreview } from "./preview.mjs";
import { applyScheme } from "./theme.mjs";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const query = document.querySelector("#query");
const items = document.querySelector("#items");
const count = document.querySelector("#count");
const empty = document.querySelector("#empty");
const preview = document.querySelector("#preview-content");
const language = document.querySelector("#language");
const meta = document.querySelector("#meta");
const pasteBar = document.querySelector("#paste-bar");
const pasteTarget = document.querySelector("#paste-target");
const pasteKeys = document.querySelector("#paste-keys");
const error = document.querySelector("#error");
let entries = [];
let filtered = [];
let selected = 0;
let previewRequest = 0;

function showError(reason) {
  const message = String(reason);
  // The entry was removed from cliphist after our list was loaded.
  if (/id \d+ not found/.test(message)) {
    refresh();
    return;
  }
  error.textContent = message;
}

function draw() {
  filtered = filterEntries(entries, query.value);
  selected = Math.min(selected, Math.max(0, filtered.length - 1));
  count.textContent = `${filtered.length} / ${entries.length}`;
  empty.hidden = filtered.length !== 0;
  items.replaceChildren(...filtered.map((item, index) => {
    const row = document.createElement("li");
    row.setAttribute("role", "option");
    row.setAttribute("aria-selected", String(index === selected));
    const button = document.createElement("button");
    button.className = "entry";
    const icon = document.createElement("span");
    icon.className = "entry-icon";
    icon.textContent = item.label.startsWith("[[ binary data") ? "▧" : "≡";
    const label = document.createElement("span");
    label.textContent = item.label;
    button.append(icon, label);
    button.addEventListener("click", () => choose(item));
    row.addEventListener("pointermove", () => {
      if (selected === index) return;
      selected = index;
      updateSelection();
    });
    const remove = document.createElement("button");
    remove.className = "delete";
    remove.textContent = "×";
    remove.setAttribute("aria-label", `Delete ${item.label}`);
    remove.addEventListener("click", async () => {
      try {
        await invoke("delete_entry", { line: item.line });
        await refresh();
      } catch (reason) {
        showError(reason);
      }
    });
    row.append(button, remove);
    return row;
  }));
  updateSelection();
}

function updateSelection() {
  for (const [index, row] of [...items.children].entries()) {
    row.setAttribute("aria-selected", String(index === selected));
  }
  const item = filtered[selected];
  const request = ++previewRequest;
  preview.replaceChildren();
  language.textContent = "";
  meta.textContent = "";
  if (!item) {
    preview.textContent = "No entry selected.";
    return;
  }
  invoke("preview_entry", { line: item.line }).then((result) => {
    if (request !== previewRequest) return;
    renderPreview(preview, language, result, meta);
  }).catch((reason) => {
    if (request === previewRequest) showError(reason);
  });
}

function key(label) {
  const node = document.createElement("kbd");
  node.textContent = label;
  return node;
}

async function refreshScheme() {
  try {
    applyScheme(document.documentElement, await invoke("scheme_colors"));
  } catch {
    // Keep the built-in colors when no scheme is available.
  }
}

async function refreshPasteInfo() {
  try {
    const info = await invoke("paste_info");
    const armed = Boolean(info.class) && info.autopaste;
    pasteBar.className = armed ? "paste-bar armed" : "paste-bar";
    pasteTarget.textContent = armed ? `Paste into ${info.class}` : "Copy to clipboard";
    pasteKeys.replaceChildren(...(armed ? info.keys : []).map(key));
  } catch (reason) {
    showError(reason);
  }
}

async function refresh(resetScroll = false) {
  error.textContent = "";
  try {
    entries = await invoke("list_entries");
    draw();
    if (resetScroll) items.scrollTop = 0;
  } catch (reason) {
    showError(reason);
  }
}

async function choose(item) {
  if (!item) return;
  try {
    await invoke("choose_entry", { line: item.line });
  } catch (reason) {
    showError(reason);
  }
}

query.addEventListener("input", () => {
  selected = 0;
  draw();
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    invoke("hide_window").catch(showError);
  } else if (navigationDirection(event) !== 0) {
    event.preventDefault();
    selected = Math.max(0, Math.min(filtered.length - 1, selected + navigationDirection(event)));
    updateSelection();
    items.children[selected]?.scrollIntoView({ block: "nearest" });
  } else if (event.key === "Enter") {
    event.preventDefault();
    choose(filtered[selected]);
  } else if (event.ctrlKey && event.key.toLowerCase() === "d") {
    event.preventDefault();
    const item = filtered[selected];
    if (item) invoke("delete_entry", { line: item.line }).then(refresh).catch(showError);
  }
});
document.querySelector("#close").addEventListener("click", () => invoke("hide_window").catch(showError));
listen("clipy-opened", () => {
  query.value = "";
  selected = 0;
  items.scrollTop = 0;
  updateSelection();
  query.focus();
  refresh(true);
  refreshPasteInfo();
  refreshScheme();
});
refresh();
refreshPasteInfo();
refreshScheme();
