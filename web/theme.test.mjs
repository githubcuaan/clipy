import assert from "node:assert/strict";
import test from "node:test";
import { applyScheme } from "./theme.mjs";

function root() {
  const values = {};
  return { values, style: { setProperty: (name, value) => { values[name] = value; } } };
}

test("scheme colors become CSS variables", () => {
  const node = root();
  applyScheme(node, { surface: "0a0f0f", primary: "9bd0cf", error: "fa746f" });
  assert.equal(node.values["--bg"], "#0a0f0f");
  assert.equal(node.values["--accent"], "#9bd0cf");
  assert.equal(node.values["--accent-soft"], "rgba(155, 208, 207, 0.14)");
  assert.equal(node.values["--danger-soft"], "rgba(250, 116, 111, 0.12)");
  assert.equal(node.values["--text"], undefined);
});

test("invalid or missing schemes leave the defaults alone", () => {
  const node = root();
  applyScheme(node, { surface: "red; background: url(x)" });
  applyScheme(node, null);
  applyScheme(undefined, { surface: "000000" });
  assert.deepEqual(node.values, {});
});
