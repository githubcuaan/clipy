// Text of the messages shown after deleting entries.

export function entriesText(count) {
  return `${count} ${count === 1 ? "entry" : "entries"}`;
}

// The toast after a deletion. Offering Ctrl-Z is up to the caller, which
// knows whether undo is possible.
export function deletedMessage({ count }) {
  return `Deleted ${entriesText(count)}`;
}
