const MINUTE = 60;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

// "just now", "2 min ago", "3 h ago", "5 d ago"; older than a week, a date.
export function formatAge(copiedAt, nowMs) {
  const seconds = Math.max(0, Math.floor(nowMs / 1000) - copiedAt);
  if (seconds < 45) return "just now";
  if (seconds < HOUR) return `${Math.max(1, Math.round(seconds / MINUTE))} min ago`;
  if (seconds < DAY) return `${Math.floor(seconds / HOUR)} h ago`;
  if (seconds < 7 * DAY) return `${Math.floor(seconds / DAY)} d ago`;
  const date = new Date(copiedAt * 1000);
  const year = date.getFullYear() === new Date(nowMs).getFullYear() ? "" : ` ${date.getFullYear()}`;
  return `${date.getDate()} ${MONTHS[date.getMonth()]}${year}`;
}

// What the preview shows about where an entry came from, or null when the
// watcher never saw the entry. `title` is the exact time, for a tooltip.
export function describeOrigin(item, nowMs = Date.now()) {
  if (!item || !Number.isFinite(item.copiedAt)) return null;
  return {
    time: formatAge(item.copiedAt, nowMs),
    title: new Date(item.copiedAt * 1000).toLocaleString(),
    app: item.app || "",
  };
}
