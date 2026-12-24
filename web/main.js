import { filterEntries, parseQuery } from "./search.mjs";
import { chooseMode, navigationDirection, quickPickIndex, QUICK_PICKS } from "./keyboard.mjs";
import { describeOrigin } from "./age.mjs";
import {
  confirmDefaultIndex, confirmOptions, daysOptions, deletedMessage, entriesText, mainOptions,
  stageNote, stageTitle,
} from "./cleanup.mjs";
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
const origin = document.querySelector("#origin");
const originTime = document.querySelector("#origin-time");
const originApp = document.querySelector("#origin-app");
const pasteBar = document.querySelector("#paste-bar");
const pasteTarget = document.querySelector("#paste-target");
const pasteKeys = document.querySelector("#paste-keys");
const error = document.querySelector("#error");
const configError = document.querySelector("#config-error");
const help = document.querySelector("#help");
const actionsMenu = document.querySelector("#actions");
const actionList = document.querySelector("#action-list");
const toast = document.querySelector("#toast");
const cleanupMenu = document.querySelector("#cleanup");
const cleanupTitle = document.querySelector("#cleanup-title");
const cleanupList = document.querySelector("#cleanup-list");
const cleanupNote = document.querySelector("#cleanup-note");
help.hidden = true;
actionsMenu.hidden = true;
cleanupMenu.hidden = true;
toast.hidden = true;
// The open Ctrl-K menu: { item, actions: [{ id, title }], index, rows }.
let menu = null;
// The open clean-up menu: { plan, stage, choice, options, rows, index }.
let cleanup = null;
// A deletion that Ctrl-Z can still undo is on offer while its toast shows.
let undoPending = false;
let toastTimer;
let toastLeaveTimer;
const TOAST_MS = 8000;
// Matches the toast-out animation in style.css.
const TOAST_LEAVE_MS = 160;
// History rows come from cliphist ({ line, label, kind }); pinned rows from
// pins.json ({ pin, label, kind }). `filtered` is what the list shows, pins first.
let history = [];
let pinned = [];
let filtered = [];
// The <li> of each filtered entry, by index. Section headers are not in here.
let rows = [];
// Entries marked with Tab, in the order they were marked. Kept while the
// search changes; cleared when the picker reopens.
let marked = [];
let pasteInfo = null;
let selected = 0;
let previewRequest = 0;
let previewTimer;
let highlighted = null;
const KIND_ICONS = { image: "▧", binary: "▣", url: "↗", code: "‹›", text: "≡" };
// Key repeat fires every ~30ms, so this only elapses once movement stops.
const PREVIEW_DELAY_MS = 120;

// Arguments that identify an entry to the backend commands.
function source(item) {
  return item.pin ? { pin: item.pin } : { line: item.line };
}

function identity(item) {
  return item.pin ? `pin:${item.pin}` : `line:${item.line}`;
}

// A confirmation (e.g. where an image was saved) in the error slot, not in red.
function showStatus(message) {
  error.className = "status";
  error.textContent = message;
}

function showError(reason) {
  const message = String(reason);
  error.className = "";
  // The entry was removed (from cliphist or pins.json) after the list was loaded.
  if (/(id \d+|pin \S+) not found/.test(message)) {
    refresh();
    return;
  }
  error.textContent = message;
}

function isMarked(item) {
  return marked.some((entry) => identity(entry) === identity(item));
}

function rowClass(item) {
  return [item.pin ? "pinned" : "", isMarked(item) ? "marked" : ""].filter(Boolean).join(" ");
}

function sectionHeader(title) {
  const header = document.createElement("li");
  header.className = "section";
  header.setAttribute("role", "presentation");
  header.textContent = title;
  return header;
}

// Building a row costs a few DOM nodes and listeners, so only the first
// RENDER_BATCH rows exist at first; more are added on scroll or selection.
const RENDER_BATCH = 100;
// How close (px) to the bottom of the list before the next batch is added.
const RENDER_MARGIN = 400;
// Rows kept built beyond the selected one, so keyboard movement never waits.
const RENDER_AHEAD = 20;
let pinCount = 0;

function makeRow(item, index) {
  const row = document.createElement("li");
  row.className = rowClass(item);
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
  remove.setAttribute("aria-label", `${item.pin ? "Unpin" : "Delete"} ${item.label}`);
  remove.addEventListener("click", () => deleteEntries([item]));
  row.append(button, remove);
  return row;
}

// Make sure rows 0 … count-1 of `filtered` exist, with section headers where
// the pinned and history groups start.
function renderTo(count) {
  const end = Math.min(count, filtered.length);
  const fresh = [];
  for (let index = rows.length; index < end; index++) {
    if (pinCount > 0 && index === 0) fresh.push(sectionHeader("Pinned"));
    if (pinCount > 0 && index === pinCount) fresh.push(sectionHeader("History"));
    const row = makeRow(filtered[index], index);
    rows.push(row);
    fresh.push(row);
  }
  if (fresh.length) items.append(...fresh);
}

items.addEventListener("scroll", () => {
  if (rows.length < filtered.length
    && items.scrollTop + items.clientHeight >= items.scrollHeight - RENDER_MARGIN) {
    renderTo(rows.length + RENDER_BATCH);
  }
});

// `keep` is the identity of an entry to keep selected if it is still listed.
function draw(keep = null) {
  const pinMatches = filterEntries(pinned, query.value);
  filtered = [...pinMatches, ...filterEntries(history, query.value)];
  const kept = keep ? filtered.findIndex((item) => identity(item) === keep) : -1;
  if (kept >= 0) selected = kept;
  selected = Math.min(selected, Math.max(0, filtered.length - 1));
  // Marks on entries that no longer exist (deleted, unpinned) are dropped.
  const listed = new Set([...pinned, ...history].map(identity));
  marked = marked.filter((item) => listed.has(identity(item)));
  showCount();
  empty.hidden = filtered.length !== 0;
  highlighted = null;
  rows = [];
  pinCount = pinMatches.length;
  items.replaceChildren();
  renderTo(RENDER_BATCH);
  updateSelection();
}

// Delete entries (unpin pins) in one go, then offer to undo it.
async function deleteEntries(items) {
  if (!items.length) return;
  try {
    const outcome = await invoke("delete_entries", { entries: items.map(source) });
    await refresh();
    showToast(deletedMessage(outcome), outcome.undoable);
  } catch (reason) {
    showError(reason);
  }
}

function showToast(message, undoable = false) {
  clearTimeout(toastTimer);
  clearTimeout(toastLeaveTimer);
  undoPending = undoable;
  const text = document.createElement("span");
  text.className = "toast-text";
  text.textContent = message;
  toast.className = undoable ? "toast undoable" : "toast";
  toast.replaceChildren(text);
  if (undoable) {
    const hint = document.createElement("span");
    hint.className = "toast-hint";
    const undo = document.createElement("span");
    undo.textContent = "to undo";
    hint.append(key("Ctrl"), key("Z"), undo);
    toast.append(hint);
  }
  toast.hidden = false;
  toastTimer = setTimeout(hideToast, TOAST_MS);
}

// Once the toast is gone the deletion can no longer be undone, and the
// backend can let go of the deleted content. The toast fades out first,
// unless `immediately` (the picker was hidden meanwhile).
function hideToast(immediately = false) {
  clearTimeout(toastTimer);
  clearTimeout(toastLeaveTimer);
  if (undoPending) {
    undoPending = false;
    invoke("discard_undo").catch(() => {});
  }
  if (immediately || toast.hidden) {
    toast.hidden = true;
    return;
  }
  toast.className = `${toast.className} leaving`;
  toastLeaveTimer = setTimeout(() => {
    toast.hidden = true;
  }, TOAST_LEAVE_MS);
}

async function undoDelete() {
  undoPending = false;
  clearTimeout(toastTimer);
  clearTimeout(toastLeaveTimer);
  toast.hidden = true;
  try {
    const restored = await invoke("undo_delete");
    await refresh(true);
    showToast(`Restored ${entriesText(restored)}`);
  } catch (reason) {
    showError(reason);
  }
}

// Ctrl-S: pin a history entry (or unpin it if already pinned); unpin a pin.
async function togglePin(item) {
  if (!item) return;
  try {
    await invoke("toggle_pin", source(item));
    await refresh(false, item.pin ? null : identity(item));
  } catch (reason) {
    showError(reason);
  }
}

function showCount() {
  const total = pinned.length + history.length;
  const { kind } = parseQuery(query.value);
  count.textContent = `${filtered.length} / ${total}${kind ? ` · ${kind}` : ""}`
    + (marked.length ? ` · ${marked.length} marked` : "");
}

// Tab: mark or unmark the selected entry, then move on like fzf.
function toggleMark(step) {
  const item = filtered[selected];
  if (!item) return;
  marked = isMarked(item)
    ? marked.filter((entry) => identity(entry) !== identity(item))
    : [...marked, item];
  rows[selected].className = rowClass(item);
  showCount();
  showPasteBar();
  const next = Math.max(0, Math.min(filtered.length - 1, selected + step));
  if (next !== selected) {
    moveSelection(next);
    highlighted?.scrollIntoView({ block: "nearest" });
  }
}

// Light: mark the selected row, touching only the old and new rows.
function highlightSelection() {
  renderTo(selected + 1 + RENDER_AHEAD);
  const row = rows[selected] ?? null;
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

// When, and from which app, the entry was copied. Entries stored before
// `clipy --watch` ran have no record, and show nothing.
function showOrigin(item) {
  const info = describeOrigin(item);
  origin.hidden = !info;
  if (!info) return;
  originTime.textContent = info.time;
  originApp.textContent = info.app;
  originApp.hidden = !info.app;
  origin.title = info.title;
}

// Heavy: decode, highlight and render the selected entry.
function loadPreview() {
  clearTimeout(previewTimer);
  const item = filtered[selected];
  const request = ++previewRequest;
  preview.replaceChildren();
  language.textContent = "";
  meta.textContent = "";
  showOrigin(item);
  if (!item) {
    preview.textContent = "No entry selected.";
    return;
  }
  invoke("preview_entry", source(item)).then((result) => {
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

function showPasteBar() {
  if (!pasteInfo) return;
  const armed = Boolean(pasteInfo.class) && pasteInfo.autopaste;
  const hasImage = marked.some((item) => item.kind === "image");
  const copiesOnlyFirst = hasImage && marked.length > 1 && !armed;
  const what = marked.length
    ? copiesOnlyFirst
      ? `first of ${marked.length} entries`
      : `${marked.length} ${marked.length === 1 ? "entry" : "entries"}`
    : "";
  pasteBar.className = armed ? "paste-bar armed" : "paste-bar";
  pasteTarget.textContent = armed
    ? `Paste ${what ? `${what} ` : ""}into ${pasteInfo.class}`
    : `Copy ${what ? `${what} ` : ""}to clipboard`;
  pasteKeys.replaceChildren(...(armed ? pasteInfo.keys : []).map(key));
}

async function refreshPasteInfo() {
  try {
    pasteInfo = await invoke("paste_info");
    showPasteBar();
  } catch (reason) {
    showError(reason);
  }
}

async function refresh(resetScroll = false, keep = null) {
  error.textContent = "";
  // A broken pins.json must not hide the history, and the other way round.
  const [historyResult, pinsResult] = await Promise.allSettled([
    invoke("list_entries"),
    invoke("list_pins"),
  ]);
  history = historyResult.status === "fulfilled" ? historyResult.value : [];
  const pins = pinsResult.status === "fulfilled" ? pinsResult.value : [];
  pinned = (Array.isArray(pins) ? pins : [])
    .map(({ id, label, kind }) => ({ pin: id, label, kind }));
  draw(keep);
  if (resetScroll) items.scrollTop = 0;
  if (historyResult.status === "rejected") showError(historyResult.reason);
  if (pinsResult.status === "rejected") showError(pinsResult.reason);
}

async function choose(item, mode = "paste") {
  if (!item) return;
  try {
    await invoke("choose_entry", { ...source(item), mode });
  } catch (reason) {
    showError(reason);
  }
}

// Enter with marked entries: copy them joined line by line, in marking order.
async function chooseMarked(mode) {
  try {
    await invoke("choose_entries", { entries: marked.map(source), mode });
    marked = [];
    draw();
  } catch (reason) {
    showError(reason);
  }
}

query.addEventListener("input", () => {
  selected = 0;
  draw();
});
async function openActions(item) {
  if (!item) return;
  let actions;
  try {
    actions = await invoke("entry_actions", source(item));
  } catch (reason) {
    showError(reason);
    return;
  }
  if (!Array.isArray(actions) || actions.length === 0) {
    showError("No actions for this entry.");
    return;
  }
  const rows = actions.map((action, index) => {
    const row = document.createElement("li");
    row.setAttribute("role", "option");
    row.setAttribute("aria-selected", String(index === 0));
    row.textContent = action.title;
    row.addEventListener("click", () => runAction(index, "paste"));
    return row;
  });
  actionList.replaceChildren(...rows);
  menu = { item, actions, index: 0, rows };
  actionsMenu.hidden = false;
}

function closeActions() {
  menu = null;
  actionsMenu.hidden = true;
  query.focus();
}

function moveInMenu(step) {
  const next = Math.max(0, Math.min(menu.actions.length - 1, menu.index + step));
  menu.rows[menu.index].setAttribute("aria-selected", "false");
  menu.rows[next].setAttribute("aria-selected", "true");
  menu.index = next;
}

async function runAction(index, mode) {
  if (!menu) return;
  const { item, actions } = menu;
  closeActions();
  try {
    const outcome = await invoke("run_action", { ...source(item), action: actions[index].id, mode });
    if (outcome?.kind === "saved") showStatus(`Saved ${outcome.path}`);
  } catch (reason) {
    showError(reason);
  }
}

// Keys while the Ctrl-K menu is open; none reach the list.
function menuKeydown(event) {
  event.preventDefault();
  if (event.key === "Escape") closeActions();
  else if (navigationDirection(event) !== 0) moveInMenu(navigationDirection(event));
  else if (event.key === "Enter" && chooseMode(event)) {
    runAction(menu.index, chooseMode(event) === "copy" ? "copy" : "paste");
  }
}

async function openCleanup() {
  let plan;
  try {
    plan = await invoke("cleanup_plan");
  } catch (reason) {
    showError(reason);
    return;
  }
  cleanup = { plan, stage: "main", choice: null, options: [], rows: [], index: 0 };
  showCleanupStage("main");
  cleanupMenu.hidden = false;
}

function showCleanupStage(stage, choice = null) {
  const { plan } = cleanup;
  const options = stage === "main" ? mainOptions(plan)
    : stage === "days" ? daysOptions(plan)
      : confirmOptions(choice);
  const rows = options.map((option, index) => {
    const row = document.createElement("li");
    row.setAttribute("role", "option");
    row.setAttribute("aria-disabled", String(Boolean(option.disabled)));
    const label = document.createElement("span");
    label.textContent = option.label;
    row.append(label);
    if (option.detail) {
      const detail = document.createElement("span");
      detail.className = "action-detail";
      detail.textContent = option.detail;
      row.append(detail);
    }
    row.addEventListener("click", () => {
      cleanup.index = index;
      cleanupEnter();
    });
    return row;
  });
  const index = stage === "confirm" ? confirmDefaultIndex(choice) : 0;
  rows.forEach((row, at) => row.setAttribute("aria-selected", String(at === index)));
  cleanup = { ...cleanup, stage, choice, options, rows, index };
  cleanupTitle.textContent = stageTitle(stage, choice);
  cleanupNote.textContent = stageNote(stage, choice);
  cleanupList.replaceChildren(...rows);
}

function closeCleanup() {
  cleanup = null;
  cleanupMenu.hidden = true;
  query.focus();
}

function moveInCleanup(step) {
  const next = Math.max(0, Math.min(cleanup.options.length - 1, cleanup.index + step));
  cleanup.rows[cleanup.index].setAttribute("aria-selected", "false");
  cleanup.rows[next].setAttribute("aria-selected", "true");
  cleanup.index = next;
}

function cleanupEnter() {
  const option = cleanup.options[cleanup.index];
  if (!option || option.disabled) return;
  if (option.cancel) closeCleanup();
  else if (option.run) runCleanup(option);
  else showCleanupStage(option.next, option);
}

async function runCleanup({ kind, days }) {
  closeCleanup();
  try {
    const outcome = await invoke("cleanup_run", { kind, days: days ?? null });
    marked = [];
    await refresh(true);
    showToast(deletedMessage(outcome), outcome.undoable);
  } catch (reason) {
    showError(reason);
  }
}

// Keys while the clean-up menu is open; none reach the list.
function cleanupKeydown(event) {
  event.preventDefault();
  if (event.key === "Escape") {
    if (cleanup.stage === "main") closeCleanup();
    else showCleanupStage("main");
  } else if (navigationDirection(event) !== 0) moveInCleanup(navigationDirection(event));
  else if (event.key === "Enter") cleanupEnter();
}

// "?" types into the search when there is one, so it only opens help on an
// empty search. F1 always works.
function isHelpKey(event) {
  if (event.ctrlKey || event.altKey || event.metaKey) return false;
  return event.key === "F1" || (event.key === "?" && query.value === "");
}

function setHelp(open) {
  help.hidden = !open;
  if (!open) query.focus();
}

document.addEventListener("keydown", (event) => {
  if (menu) {
    menuKeydown(event);
    return;
  }
  if (cleanup) {
    cleanupKeydown(event);
    return;
  }
  if (!help.hidden) {
    // While help is open, keys only close it; nothing reaches the list.
    event.preventDefault();
    if (event.key === "Escape" || isHelpKey(event)) setHelp(false);
    return;
  }
  if (isHelpKey(event)) {
    event.preventDefault();
    setHelp(true);
  } else if (event.key === "Escape") {
    event.preventDefault();
    invoke("hide_window").catch(showError);
  } else if (navigationDirection(event) !== 0) {
    event.preventDefault();
    moveSelection(Math.max(0, Math.min(filtered.length - 1, selected + navigationDirection(event))));
    highlighted?.scrollIntoView({ block: "nearest" });
  } else if (quickPickIndex(event) >= 0) {
    event.preventDefault();
    choose(filtered[quickPickIndex(event)]);
  } else if (event.key === "Tab" && !event.ctrlKey && !event.altKey && !event.metaKey) {
    event.preventDefault();
    toggleMark(event.shiftKey ? -1 : 1);
  } else if (event.key === "Enter" && chooseMode(event)) {
    event.preventDefault();
    if (marked.length) chooseMarked(chooseMode(event));
    else choose(filtered[selected], chooseMode(event));
  } else if (event.ctrlKey && event.shiftKey && !event.altKey && event.key.toLowerCase() === "d") {
    event.preventDefault();
    openCleanup();
  } else if (event.ctrlKey && !event.shiftKey && event.key.toLowerCase() === "d") {
    event.preventDefault();
    // Marked entries go together; with none marked, the selected one.
    deleteEntries(marked.length ? marked : filtered[selected] ? [filtered[selected]] : []);
  } else if (undoPending && event.ctrlKey && !event.shiftKey && !event.altKey
    && event.key.toLowerCase() === "z") {
    // Only while a deletion can be undone; otherwise Ctrl-Z edits the search.
    event.preventDefault();
    undoDelete();
  } else if (event.ctrlKey && !event.altKey && event.key.toLowerCase() === "s") {
    event.preventDefault();
    togglePin(filtered[selected]);
  } else if (event.ctrlKey && !event.altKey && event.key.toLowerCase() === "k") {
    event.preventDefault();
    openActions(filtered[selected]);
  }
});
// Releasing the navigation key means movement stopped: preview without waiting.
document.addEventListener("keyup", (event) => {
  if (!menu && navigationDirection(event) !== 0) loadPreview();
});
document.querySelector("#close").addEventListener("click", () => invoke("hide_window").catch(showError));
// OCR results arrive one image at a time after the list is shown.
listen("ocr-updated", ({ payload }) => {
  if (payload?.kind === "error") {
    refreshConfigErrors();
    return;
  }
  const item = history.find((entry) => entry.line === payload?.line);
  if (!item) return;
  item.ocr = payload.text;
  // Only a search can change; keep the selected entry where it is.
  if (parseQuery(query.value).text.trim()) draw(filtered[selected] ? identity(filtered[selected]) : null);
});
help.addEventListener("click", () => setHelp(false));
actionsMenu.addEventListener("click", (event) => {
  if (event?.target === actionsMenu) closeActions();
});
listen("clipy-opened", () => {
  hideToast(true);
  cleanup = null;
  cleanupMenu.hidden = true;
  help.hidden = true;
  menu = null;
  actionsMenu.hidden = true;
  marked = [];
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
