export function navigationDirection(event) {
  if (event.key === "ArrowDown") return 1;
  if (event.key === "ArrowUp") return -1;
  if (!event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return 0;
  if (event.key.toLowerCase() === "n") return 1;
  if (event.key.toLowerCase() === "p") return -1;
  return 0;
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
