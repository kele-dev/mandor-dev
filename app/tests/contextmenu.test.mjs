import { test } from "node:test";
import assert from "node:assert/strict";
import { keepsBrowserMenu } from "../src/lib/contextmenu.ts";

const click = (o = {}) => ({ dev: false, terminal: false, onSelection: false, target: { closest: () => null }, ...o });

test("an empty place has no browser menu", () => {
  assert.equal(keepsBrowserMenu(click()), false);
  assert.equal(keepsBrowserMenu(click({ target: null })), false);
});

test("a terminal, selected text and development keep it", () => {
  for (const o of [{ terminal: true }, { onSelection: true }, { dev: true }]) assert.equal(keepsBrowserMenu(click(o)), true);
});

test("a text field, an editable element and a link keep it", () => {
  let asked = "";
  assert.equal(keepsBrowserMenu(click({ target: { closest: (s) => (asked = s) } })), true);
  for (const part of ["textarea", "input:not(", "[contenteditable]", "a[href]"]) assert.ok(asked.includes(part), part);
});
