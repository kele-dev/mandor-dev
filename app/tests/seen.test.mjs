// The marks "seen" of the files in a diff.
import assert from "node:assert/strict";
import test from "node:test";
import { marked, printOf, savedSeen } from "../src/lib/diff/seen.ts";

const file = (additionLines, deletionLines = ["a\n"], type = "change") => ({ type, additionLines, deletionLines });

test("a mark goes when the change of the file is another one", () => {
  const first = printOf(file(["b\n"]));
  assert.equal(printOf(file(["b\n"])), first);
  for (const other of [file(["c\n"]), file(["b\n"], ["b\n"]), file(["b\n"], [], "new"), file(["b", "\n"]), { ...file(["b\n"]), prevName: "old.ts" }]) {
    assert.notEqual(printOf(other), first);
  }
});

test("one mark per file, the oldest go first", () => {
  assert.deepEqual(marked(undefined, "a", "1"), { a: "1" });
  assert.deepEqual(marked({ a: "1", b: "2" }, "a", "3"), { b: "2", a: "3" });
  assert.deepEqual(marked({ a: "1", b: "2" }, "a", null), { b: "2" });
  const many = Object.fromEntries(Array.from({ length: 500 }, (_, i) => [`f${i}`, "x"]));
  const next = marked(many, "new", "y");
  assert.equal(Object.keys(next).length, 500);
  assert.ok(!("f0" in next) && next.new === "y");
});

test("what was saved is read without what is no mark", () => {
  assert.deepEqual(savedSeen({ "C:/x": { a: "1", b: 2 }, y: null, z: {} }), { "C:/x": { a: "1" } });
  for (const bad of [null, "x", [1], 3]) assert.deepEqual(savedSeen(bad), {});
});
