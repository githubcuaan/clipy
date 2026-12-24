export function navigationDirection(event) {
  if (event.key === "ArrowDown") return 1;
  if (event.key === "ArrowUp") return -1;
  if (!event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return 0;
  if (event.key.toLowerCase() === "n") return 1;
  if (event.key.toLowerCase() === "p") return -1;
  return 0;
}

// Tab marks and moves down; Shift-Tab marks and moves up. GTK/WebKit may
// report Shift-Tab as ISO_Left_Tab, or only identify the physical Tab key in
// `code`, so accept both in addition to the usual key/shiftKey combination.
export function markDirection(event) {
  if (event.ctrlKey || event.altKey || event.metaKey) return 0;
  if (event.key === "ISO_Left_Tab") return -1;
  if (event.key !== "Tab" && event.code !== "Tab") return 0;
  return event.shiftKey ? -1 : 1;
}

// Number of rows reachable with Alt-1 … Alt-9.
export const QUICK_PICKS = 9;

// Alt-1 … Alt-9 → row 0 … 8, otherwise -1. Uses the physical key so layouts
// where Alt+digit produces another character still work.
export function quickPickIndex(event) {
  if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return -1;
  const match = /^Digit([1-9])$/.exec(event.code ?? "");
  return match ? Number(match[1]) - 1 : -1;
}

// Enter pastes, Shift-Enter pastes without HTML markup, Alt-Enter only copies.
export function chooseMode(event) {
  if (event.ctrlKey || event.metaKey) return null;
  if (event.shiftKey && event.altKey) return null;
  if (event.shiftKey) return "plain";
  if (event.altKey) return "copy";
  return "paste";
}
