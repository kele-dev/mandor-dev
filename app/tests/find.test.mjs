import { test } from "node:test";
import assert from "node:assert/strict";
import { holds, places } from "../src/lib/find.ts";

test("words are found whatever their case, and signs mean themselves", () => {
  assert.deepEqual(places("Fix the FIX", "fix"), [{ from: 0, to: 3 }, { from: 8, to: 11 }]);
  assert.deepEqual(places("a.b(c) aXb(c)", "a.b(c)"), [{ from: 0, to: 6 }]);
  assert.ok(holds("two\n  lines", "two lines"));
  assert.ok(holds("npm run-dev [x] /a/b", "run-dev [x] /a"));
});

test("one letter and an empty field find nothing", () => {
  assert.deepEqual(places("aaa", "a"), []);
  assert.deepEqual(places("a b", "  "), []);
});
