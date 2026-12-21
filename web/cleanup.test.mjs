import assert from "node:assert/strict";
import test from "node:test";
import {
  confirmDefaultIndex, confirmOptions, daysOptions, deletedMessage, mainOptions, stageNote, stageTitle,
} from "./cleanup.mjs";

const plan = {
  all: 312, duplicates: 0, undated: 28,
  older: [{ days: 1, count: 200 }, { days: 7, count: 120 }, { days: 30, count: 0 }, { days: 90, count: 0 }],
};

test("the main menu counts each choice and disables the empty ones", () => {
  const options = mainOptions(plan);
  assert.deepEqual(options.map((o) => o.label), [
    "Delete all history", "Delete entries older than…", "Delete duplicates",
  ]);
  assert.equal(options[0].detail, "312 entries");
  assert.equal(options[1].detail, "28 without a date are skipped");
  assert.deepEqual(options.map((o) => o.disabled), [false, false, true]);
  assert.equal(options[2].detail, "0 found");
});

test("each age limit shows its own count", () => {
  const options = daysOptions(plan);
  assert.deepEqual(options.map((o) => [o.label, o.detail, o.disabled]), [
    ["Older than 1 day", "200 entries", false],
    ["Older than 7 days", "120 entries", false],
    ["Older than 30 days", "0 entries", true],
    ["Older than 90 days", "0 entries", true],
  ]);
});

test("confirming names the count, and only 'all' defaults to Cancel", () => {
  const all = { kind: "all", count: 1 };
  assert.deepEqual(confirmOptions(all).map((o) => o.label), ["Cancel", "Delete 1 entry"]);
  assert.equal(confirmDefaultIndex(all), 0);
  const older = { kind: "older", days: 7, count: 120 };
  assert.equal(confirmDefaultIndex(older), 1);
  assert.deepEqual(confirmOptions(older)[1], { label: "Delete 120 entries", run: true, kind: "older", days: 7 });
  assert.equal(stageTitle("confirm", older), "Delete entries older than 7 days?");
  assert.match(stageNote("confirm", { kind: "duplicates" }), /newest copy stays/);
  assert.match(stageNote("main"), /Pinned entries are kept/);
});

test("the toast message names what was deleted", () => {
  assert.equal(deletedMessage({ count: 3, undoable: true }), "Deleted 3 entries");
  assert.equal(deletedMessage({ count: 1, undoable: false }), "Deleted 1 entry");
});
