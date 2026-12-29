// The short titles of tasks in lists.
import assert from "node:assert/strict";
import test from "node:test";
import { adaptMessage, fixMessage, isFailure, leaf, nextAfter, savedUnseen, taskTitle } from "../src/lib/tasks.ts";

test("a title leaves out the paths a task starts with", () => {
  assert.deepEqual(taskTitle("@src/checkout fix the button"), { title: "fix the button", paths: ["src/checkout"] });
  assert.deepEqual(taskTitle('@"my folder/a b" @read-only:docs explain it'), { title: "explain it", paths: ["my folder/a b", "docs"] });
  assert.deepEqual(taskTitle('@read-only:"docs/x y"\nexplain it'), { title: "explain it", paths: ["docs/x y"] });
});

test("a title keeps everything else", () => {
  assert.deepEqual(taskTitle("fix @src/app.ts first"), { title: "fix @src/app.ts first", paths: [] });
  assert.deepEqual(taskTitle("  @src/checkout  "), { title: "@src/checkout", paths: [] });
  assert.deepEqual(taskTitle('@"not closed fix it'), { title: '@"not closed fix it', paths: [] });
  assert.deepEqual(taskTitle(""), { title: "", paths: [] });
});

test("the last part of a path names it", () => {
  assert.equal(leaf("src/checkout/"), "checkout");
  assert.equal(leaf("C:\\work\\shop"), "shop");
  assert.equal(leaf("a.ts"), "a.ts");
});

test("the next one goes round, and starts at the first", () => {
  assert.equal(nextAfter(["a", "b", "c"], "a"), "b");
  assert.equal(nextAfter(["a", "b", "c"], "c"), "a");
  assert.equal(nextAfter(["a", "b"], null), "a");
  assert.equal(nextAfter(["a", "b"], "gone"), "a");
  assert.equal(nextAfter(["a"], "a"), "a");
  assert.equal(nextAfter([], "a"), null);
});

test("marks of tasks that are gone, and what is no mark, are dropped", () => {
  assert.deepEqual(savedUnseen(["a", "b", "a", 3], new Set(["a", "c"])), ["a"]);
  assert.deepEqual(savedUnseen({ a: true }, new Set(["a"])), []);
});

test("a task the user stopped did not fail", () => {
  assert.deepEqual(["ok", "failed", "timeout", "denied", "unavailable", "cancelled", "running", undefined].filter(isFailure), ["failed", "timeout", "denied", "unavailable"]);
});

test("the agent gets the check that failed with the end of what it said", () => {
  const accept = { command: "npm test", passed: false, exit_code: 1, timed_out: false, duration_ms: 1, output_tail: `${"x".repeat(5000)}1 failed\n` };
  const text = fixMessage(accept);
  assert.match(text, /^The check `npm test` failed on your changes\./);
  assert.ok(text.endsWith("1 failed") && text.length < 1800);
  assert.ok(!fixMessage({ ...accept, output_tail: "" }).includes("\n"));
});

test("the agent is told which files clash and what the marks are", () => {
  const text = adaptMessage(["src/a.ts", "src/b.ts"]);
  assert.match(text, /- src\/a\.ts\n- src\/b\.ts/);
  assert.match(text, /<<<<<<< and >>>>>>>/);
});
