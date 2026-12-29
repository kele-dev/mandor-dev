// The short titles of tasks in lists.
import assert from "node:assert/strict";
import test from "node:test";
import { adaptMessage, earlierOf, fileTree, fixMessage, isFailure, leaf, nextAfter, savedUnseen, taskStatus, taskTitle, titleOf } from "../src/lib/tasks.ts";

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

test("a task that goes on with another has its title", () => {
  const all = [
    { task_id: "a", goal: "@src/cart fix the discount" },
    { task_id: "b", goal: "The check `npm test` failed on your changes.", replyTo: "a" },
    { task_id: "c", goal: "Change this in your changes:", verification: { revise: { task_id: "b", review: null } } },
    { task_id: "d", goal: "Review the waiting changes", verification: { review: { tasks: ["a"], expected_tree: null } } },
    { task_id: "e", goal: "Review the waiting changes", verification: { review: { tasks: ["a", "b"], expected_tree: null } } },
    { task_id: "f", goal: "Change this", replyTo: "gone" },
    { task_id: "g", goal: "Write a failing test. Do not fix it.\nthe login loops", verification: { blind: { other_scope: [] } } },
  ];
  const title = (id, list = all) => titleOf(list.find((e) => e.task_id === id), (x) => list.find((e) => e.task_id === x)).title;
  assert.deepEqual(["a", "b", "c", "d", "g"].map((id) => title(id)), ["fix the discount", "Fix: fix the discount", "Fix 2: fix the discount", "Review: fix the discount", "the login loops"]);
  assert.deepEqual(titleOf(all[1], (id) => all.find((e) => e.task_id === id)).paths, ["src/cart"]);
  // Of more than one, or of one that is gone, its own words say more.
  assert.equal(title("e"), "Review the waiting changes");
  assert.equal(title("f"), "Change this");
  // A name of the user counts for the task and for what follows it.
  const named = all.map((e) => (e.task_id === "a" ? { ...e, name: "Discounts" } : e));
  assert.deepEqual(["a", "b", "c"].map((id) => title(id, named)), ["Discounts", "Fix: Discounts", "Fix 2: Discounts"]);
  // Two that name each other end somewhere.
  const round = [{ task_id: "x", goal: "one", replyTo: "y" }, { task_id: "y", goal: "two", replyTo: "x" }];
  assert.equal(title("x", round), "Fix: two");
  assert.deepEqual(all.map(earlierOf), [undefined, "a", "b", undefined, undefined, "gone", undefined]);
});

test("changes that an agent works on again wait for nobody", () => {
  for (const state of ["pending", "conflict"]) {
    assert.equal(taskStatus("ok", { state, files: [] }).group, "needs_you");
    assert.deepEqual(taskStatus("ok", { state, files: [] }, undefined, undefined, false, true), { label: "Being changed", tone: "muted", group: "active" });
  }
});

test("a folder of the file tree knows the files under it", () => {
  const file = (path) => ({ path, change: "modified", additions: 1, deletions: 0, in_scope: true });
  const rows = fileTree(["src/a/x.ts", "src/a/y.ts", "src/b.ts", "README.md"].map(file));
  assert.deepEqual(
    rows.map((r) => [r.name, r.under.map((f) => f.path)]),
    [["src", ["src/a/x.ts", "src/a/y.ts", "src/b.ts"]], ["a", ["src/a/x.ts", "src/a/y.ts"]], ["x.ts", []], ["y.ts", []], ["b.ts", []], ["README.md", []]],
  );
});
