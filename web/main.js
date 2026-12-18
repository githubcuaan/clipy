import { filterEntries, parseQuery } from "./search.mjs";
import { chooseMode, navigationDirection, quickPickIndex, QUICK_PICKS } from "./keyboard.mjs";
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
const configError = document.querySelector("#config-error");
let entries = [];
let filtered = [];
let selected = 0;
let previewRequest = 0;
let previewTimer;
let highlighted = null;
const KIND_ICONS = { image: "▧", binary: "▣", url: "↗", code: "‹›", text: "≡" };
// Key repeat fires every ~30ms, so this only elapses once movement stops.
const PREVIEW_DELAY_MS = 120;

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
  const { kind } = parseQuery(query.value);
  count.textContent = `${filtered.length} / ${entries.length}${kind ? ` · ${kind}` : ""}`;
  empty.hidden = filtered.length !== 0;
  highlighted = null;
  items.replaceChildren(...filtered.map((item, index) => {
    const row = document.createElement("li");
    row.setAttribute("role", "option");
    row.setAttribute("aria-selected", "false");
    const button = document.createElement("button");
    button.className = "entry";
    const icon = document.createElement("span");
    icon.className = "entry-icon";
    icon.textContent = KIND_ICONS[item.kind] ?? KIND_ICONS.text;
    const label = document.createElement("span");
    label.className = "entry-label";
    label.textContent = item.label;
    button.append(icon, label);
    if (index < QUICK_PICKS) {
      const shortcut = document.createElement("kbd");
      shortcut.className = "entry-index";
      shortcut.textContent = String(index + 1);
      shortcut.setAttribute("aria-label", `Alt ${index + 1}`);
      button.append(shortcut);
    }
    button.addEventListener("click", () => choose(item));
    row.addEventListener("pointermove", () => {
      if (selected !== index) moveSelection(index);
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

// Light: mark the selected row, touching only the old and new rows.
function highlightSelection() {
  const row = items.children[selected] ?? null;
  if (row === highlighted) return;
  highlighted?.setAttribute("aria-selected", "false");
  row?.setAttribute("aria-selected", "true");
  highlighted = row;
}

// Select and preview at once (list rebuilt, picker reopened).
function updateSelection() {
  highlightSelection();
  loadPreview();
}

// Select now, preview once movement stops. The old preview stays on screen
// meanwhile, and a preview still in flight is discarded when it returns.
function moveSelection(index) {
  selected = index;
  highlightSelection();
  previewRequest++;
  clearTimeout(previewTimer);
  previewTimer = setTimeout(loadPreview, PREVIEW_DELAY_MS);
}

// Heavy: decode, highlight and render the selected entry.
function loadPreview() {
  clearTimeout(previewTimer);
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

// Problems in config.toml stay visible until the file is fixed; the picker
// keeps working with the defaults meanwhile.
async function refreshConfigErrors() {
  let errors = [];
  try {
    errors = await invoke("config_errors");
  } catch (reason) {
    errors = [String(reason)];
  }
  const list = Array.isArray(errors) ? errors : [];
  configError.textContent = list.join("\n");
  configError.hidden = list.length === 0;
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

async function choose(item, mode = "paste") {
  if (!item) return;
  try {
    await invoke("choose_entry", { line: item.line, mode });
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
    moveSelection(Math.max(0, Math.min(filtered.length - 1, selected + navigationDirection(event))));
    highlighted?.scrollIntoView({ block: "nearest" });
  } else if (quickPickIndex(event) >= 0) {
    event.preventDefault();
    choose(filtered[quickPickIndex(event)]);
  } else if (event.key === "Enter" && chooseMode(event)) {
    event.preventDefault();
    choose(filtered[selected], chooseMode(event));
  } else if (event.ctrlKey && event.key.toLowerCase() === "d") {
    event.preventDefault();
    const item = filtered[selected];
    if (item) invoke("delete_entry", { line: item.line }).then(refresh).catch(showError);
  }
});
// Releasing the navigation key means movement stopped: preview without waiting.
document.addEventListener("keyup", (event) => {
  if (navigationDirection(event) !== 0) loadPreview();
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
  refreshConfigErrors();
});
refresh();
refreshPasteInfo();
refreshScheme();
refreshConfigErrors();
