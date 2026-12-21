import assert from "node:assert/strict";
import test from "node:test";
import { describeOrigin, formatAge } from "./age.mjs";

const NOW = Date.UTC(2026, 5, 15, 12, 0, 0);
const ago = (seconds) => NOW / 1000 - seconds;

test("recent copies read as relative times", () => {
  assert.equal(formatAge(ago(0), NOW), "just now");
  assert.equal(formatAge(ago(44), NOW), "just now");
  assert.equal(formatAge(ago(60), NOW), "1 min ago");
  assert.equal(formatAge(ago(120), NOW), "2 min ago");
  assert.equal(formatAge(ago(59 * 60), NOW), "59 min ago");
  assert.equal(formatAge(ago(3600), NOW), "1 h ago");
  assert.equal(formatAge(ago(23 * 3600 + 59 * 60), NOW), "23 h ago");
  assert.equal(formatAge(ago(86400), NOW), "1 d ago");
  assert.equal(formatAge(ago(6 * 86400), NOW), "6 d ago");
});

test("older copies show a date, with the year only when it differs", () => {
  const eightDays = formatAge(ago(8 * 86400), NOW);
  assert.match(eightDays, /^\d{1,2} [A-Z][a-z]{2}$/);
  assert.match(formatAge(ago(400 * 86400), NOW), /^\d{1,2} [A-Z][a-z]{2} 20\d\d$/);
});

test("a time in the future (clock change) counts as just now", () => {
  assert.equal(formatAge(ago(-500), NOW), "just now");
});

test("entries without a record have no origin", () => {
  assert.equal(describeOrigin({ label: "x" }, NOW), null);
  assert.equal(describeOrigin(null, NOW), null);
  assert.equal(describeOrigin({ pin: "a", copiedAt: undefined }, NOW), null);
});

test("origin carries the age, the exact time and the app", () => {
  const origin = describeOrigin({ copiedAt: ago(130), app: "firefox" }, NOW);
  assert.equal(origin.time, "2 min ago");
  assert.equal(origin.app, "firefox");
  assert.ok(origin.title.length > 0);
  assert.equal(describeOrigin({ copiedAt: ago(5) }, NOW).app, "");
});
