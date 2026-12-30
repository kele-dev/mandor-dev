// What the window keeps of the conversations between two starts.
import assert from "node:assert/strict";
import test from "node:test";
import { GOAL_KEPT, HISTORY_KEPT, keep, keepHistory, keepNewest, readable, toStore } from "../src/lib/stored.ts";

const entry = (n, more = {}) => ({ task_id: `T${n}`, goal: `goal ${n}`, agent: "coder", created: n, ...more });

test("entries that cannot be drawn are left out", () => {
  const good = entry(1, { name: "One" });
  assert.deepEqual(readable([null, 3, "x", {}, { ...entry(2), goal: null }, entry(1e300), good, { ...good, goal: "again" }]), [good]);
  assert.deepEqual(readable({ a: 1 }), []);
  assert.deepEqual(readable(null), []);
});

test("a long message is saved short, once", () => {
  assert.deepEqual(toStore(entry(1)), entry(1));
  const long = entry(2, { goal: "x".repeat(GOAL_KEPT * 50) });
  const saved = toStore(long);
  assert.equal(saved.goal.length, GOAL_KEPT);
  assert.equal(saved.cut, true);
  assert.equal(long.goal.length, GOAL_KEPT * 50);
  assert.deepEqual(toStore(saved), saved);
});

test("the oldest tasks leave the list, but not those that still wait", () => {
  const list = Array.from({ length: 12 }, (_, i) => entry(i));
  assert.deepEqual(keepNewest(list, 12, () => false), list);
  assert.deepEqual(keepNewest(list, 10, (e) => e.task_id === "T1").map((e) => e.created), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
  assert.equal(keepNewest(list, 2, () => true).length, 10, "there is an end");
});

test("the lines of the arrow up have an end, and the last one always stays", () => {
  assert.equal(keepHistory(Array.from({ length: 150 }, (_, i) => `${i}`)).length, 100);
  const big = "x".repeat(HISTORY_KEPT + 1);
  assert.deepEqual(keepHistory(["a", big]), [big]);
  assert.deepEqual(keepHistory(["a", big, "b"]), ["a", "b"]);
});

test("a full storage is no error", () => {
  globalThis.localStorage = { setItem() { throw new Error("The quota has been exceeded."); } };
  assert.equal(keep("a", "b"), false);
  globalThis.localStorage = { setItem() {} };
  assert.equal(keep("a", "b"), true);
  delete globalThis.localStorage;
});
