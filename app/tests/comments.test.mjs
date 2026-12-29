import { test } from "node:test";
import assert from "node:assert/strict";
import { codeAt, commentMessage, savedComments } from "../src/lib/comments.ts";

const PATCH = `diff --git a/src/a.ts b/src/a.ts
--- a/src/a.ts
+++ b/src/a.ts
@@ -10,4 +10,4 @@ function a() {
 one
--- gone
+++ here
 two
-old
+new
diff --git a/src/b.ts b/src/b.ts
new file mode 100644
--- /dev/null
+++ b/src/b.ts
@@ -0,0 +1,2 @@
+first
+second
\\ No newline at end of file
diff --git a/c.ts b/c.ts
deleted file mode 100644
--- a/c.ts
+++ /dev/null
@@ -1 +0,0 @@
-bye
`;

const c = (o) => ({ id: "1", file: "src/a.ts", side: "additions", from: 13, to: 13, text: "why?", ...o });

test("the code of a comment comes from its side of the patch", () => {
  assert.deepEqual(codeAt(PATCH, "src/a.ts", "additions", 10, 13), ["one", "++ here", "two", "new"]);
  assert.deepEqual(codeAt(PATCH, "src/a.ts", "deletions", 11, 13), ["-- gone", "two", "old"]);
  assert.deepEqual(codeAt(PATCH, "src/b.ts", "additions", 2, 9), ["second"]);
  assert.deepEqual(codeAt(PATCH, "c.ts", "deletions", 1, 1), ["bye"]);
  assert.deepEqual(codeAt(PATCH, "src/a.ts", "additions", 40, 41), []);
  assert.deepEqual(codeAt(PATCH, "other.ts", "additions", 1, 1), []);
});

test("the message names the place, quotes the code and leaves empty comments out", () => {
  const text = commentMessage([
    c({ id: "2", file: "src/b.ts", from: 1, to: 2, text: "one line\nis enough" }),
    c({}),
    c({ id: "3", text: "  " }),
    c({ id: "4", side: "deletions", from: 13, to: 13, text: "keep this" }),
    c({ id: "5", file: null, from: 0, to: 0, text: "Shorter, please" }),
  ], PATCH);
  assert.equal(text, `Change this in your changes:

1. Shorter, please

2. src/a.ts, line 13
   > new
   why?

3. src/a.ts, removed line 13
   > old
   keep this

4. src/b.ts, line 1-2
   > first
   > second
   one line
   is enough`);
});

test("only comments of tasks that still exist come back", () => {
  const good = c({});
  assert.deepEqual(savedComments({ a: [good, c({ text: "" }), { id: 3 }, null], gone: [good], b: "x" }, new Set(["a", "b"])), { a: [good] });
  assert.deepEqual(savedComments(null, new Set(["a"])), {});
});
