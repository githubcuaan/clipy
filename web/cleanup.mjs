// Text and choices of the clean-up menu (Ctrl-Shift-D). The backend counts
// what each choice would delete; nothing here decides what is deleted.

export function entriesText(count) {
  return `${count} ${count === 1 ? "entry" : "entries"}`;
}

// The toast after a deletion. Offering Ctrl-Z is up to the caller, which
// knows whether undo is possible.
export function deletedMessage({ count }) {
  return `Deleted ${entriesText(count)}`;
}

export function mainOptions(plan) {
  const older = Math.max(0, ...plan.older.map(({ count }) => count));
  return [
    { label: "Delete all history", detail: entriesText(plan.all), count: plan.all, kind: "all", next: "confirm" },
    { label: "Delete entries older than…", detail: plan.undated ? `${plan.undated} without a date are skipped` : "", count: older, next: "days" },
    { label: "Delete duplicates", detail: `${plan.duplicates} found`, count: plan.duplicates, kind: "duplicates", next: "confirm" },
  ].map((option) => ({ ...option, disabled: option.count === 0 }));
}

export function daysOptions(plan) {
  return plan.older.map(({ days, count }) => ({
    label: `Older than ${days === 1 ? "1 day" : `${days} days`}`,
    detail: entriesText(count),
    count,
    kind: "older",
    days,
    next: "confirm",
    disabled: count === 0,
  }));
}

// Cancel comes first and is the default for "all"; Enter twice must not wipe the history.
export function confirmOptions(choice) {
  return [
    { label: "Cancel", cancel: true },
    { label: `Delete ${entriesText(choice.count)}`, run: true, kind: choice.kind, days: choice.days },
  ];
}

export function confirmDefaultIndex(choice) {
  return choice.kind === "all" ? 0 : 1;
}

export function stageTitle(stage, choice) {
  if (stage === "days") return "Delete entries older than";
  if (stage === "confirm") {
    return choice.kind === "older"
      ? `Delete entries older than ${choice.days === 1 ? "1 day" : `${choice.days} days`}?`
      : choice.kind === "all" ? "Delete all history?" : "Delete duplicates?";
  }
  return "Clean up";
}

export function stageNote(stage, choice) {
  if (stage === "confirm") {
    const keeps = choice.kind === "duplicates"
      ? "Text equal apart from spaces at the ends counts as a duplicate; the newest copy stays. "
      : "";
    return `${keeps}Pinned entries are kept. Ctrl-Z undoes it.`;
  }
  return "Pinned entries are kept.";
}
