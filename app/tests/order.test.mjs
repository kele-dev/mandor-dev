import assert from "node:assert/strict";
import test from "node:test";
import { isTest, readingOrder } from "../src/lib/diff/order.ts";

test("a diff begins with what may be wrong and ends with what follows from it", () => {
  const f = (path, deletions = 0, in_scope = true) => ({ path, deletions, in_scope });
  const files = [f("README.md", 3), f("package-lock.json", 40), f("src/a.js", 2), f("src/b.js"), f("test/a.test.js", 1), f("test/b.test.js"), f(".env", 0, false)];
  const order = readingOrder(files);
  assert.deepEqual([...order.keys()], [".env", "test/a.test.js", "src/a.js", "src/b.js", "test/b.test.js", "README.md", "package-lock.json"]);
  assert.deepEqual([...order.values()], [0, 1, 2, 3, 4, 5, 6]);
  // The ones that differ by themselves come before those that hold the same change.
  const same = new Map([["src/a.js", 0], ["test/b.test.js", null]]);
  assert.deepEqual([...readingOrder(files, same).keys()].slice(2, 4), ["src/b.js", "src/a.js"]);
  // A binary file has no lines to count.
  assert.deepEqual([...readingOrder([f("src/a.png", null), f("test/x.png", null)]).keys()], ["src/a.png", "test/x.png"]);
});

test("tests are known by their folder or name, and other names that sound like it are not", () => {
  for (const path of ["test/a.js", "src/__tests__/a.ts", "src/a.test.ts", "pkg/a_test.go", "app/test_views.py", "tests/a.rs"]) assert.ok(isTest(path), path);
  for (const path of ["src/latest.js", "src/contest/a.js", "src/testing-guide.js", "src/inspect.ts"]) assert.ok(!isTest(path), path);
});
