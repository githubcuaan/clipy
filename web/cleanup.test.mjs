import assert from "node:assert/strict";
import test from "node:test";
import { deletedMessage } from "./cleanup.mjs";

test("the toast message names what was deleted", () => {
  assert.equal(deletedMessage({ count: 3, undoable: true }), "Deleted 3 entries");
  assert.equal(deletedMessage({ count: 1, undoable: false }), "Deleted 1 entry");
});
