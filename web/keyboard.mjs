export function navigationDirection(event) {
  if (event.key === "ArrowDown") return 1;
  if (event.key === "ArrowUp") return -1;
  if (!event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return 0;
  if (event.key.toLowerCase() === "n") return 1;
  if (event.key.toLowerCase() === "p") return -1;
  return 0;
}
