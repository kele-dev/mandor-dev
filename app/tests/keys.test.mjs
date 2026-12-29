import { test } from "node:test";
import assert from "node:assert/strict";
import { jump, types } from "../src/lib/keys.ts";

const key = (k, more = {}) => ({ key: k, ctrlKey: false, altKey: false, metaKey: false, isComposing: false, ...more });

test("a letter, a digit and a sign are typed; keys with a name and the space are not", () => {
  for (const k of ["a", "Z", "7", "/", "@", "é", "字"]) assert.equal(types(key(k)), true, k);
  for (const k of ["Enter", "Tab", "F8", "ArrowUp", "Escape", "Backspace", "Dead", "Process", " "]) assert.equal(types(key(k)), false, k);
});

test("a shortcut is not typed, but a sign that needs AltGr is", () => {
  assert.equal(types(key("k", { ctrlKey: true })), false);
  assert.equal(types(key("a", { altKey: true })), false);
  assert.equal(types(key("a", { metaKey: true })), false);
  assert.equal(types(key("@", { ctrlKey: true, altKey: true, altGraph: true })), true);
  assert.equal(types(key("a", { isComposing: true })), false);
});

test("up goes to the message before the one at the top, and to its start when you are inside it", () => {
  assert.equal(jump([-900, -400, 0, 500], "up"), 1);
  assert.equal(jump([-900, -400, 200], "up"), 1);
  assert.equal(jump([0, 500], "up"), null);
});

test("down goes to the next message, and after the last one there is none", () => {
  assert.equal(jump([-900, 0, 500, 900], "down"), 2);
  assert.equal(jump([-900, -400], "down"), null);
  assert.equal(jump([], "down"), null);
});
