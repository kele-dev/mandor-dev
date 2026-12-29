// The short titles of tasks in lists.
import assert from "node:assert/strict";
import test from "node:test";
import { leaf, taskTitle } from "../src/lib/tasks.ts";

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
