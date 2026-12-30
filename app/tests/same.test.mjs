import assert from "node:assert/strict";
import test from "node:test";
import { changeOf, groupsOf, partsOf } from "../src/lib/diff/same.ts";
import { rankOf } from "../src/lib/diff/order.ts";

const part = (path, body, head = "") => `diff --git a/${path} b/${path}\n${head}index 1a2b..3c4d 100644\n--- a/${path}\n+++ b/${path}\n${body}`;
const color = (path, at = 3, context = "a") => part(path, `@@ -${at},3 +${at},3 @@ x\n ${context}\n-color: red;\n+color: blue;\n ${context}\n`);

test("the same lines at another place, between other lines, are the same change", () => {
  const [a, b] = partsOf(color("a.css") + color("b.css", 40, "other"));
  assert.ok(changeOf(a));
  assert.equal(changeOf(a), changeOf(b));
});

test("any other letter, space, line or order is another change", () => {
  const first = changeOf(color("a.css"));
  for (const body of [
    "@@ -3,3 +3,3 @@\n a\n-color: red;\n+color:  blue;\n a\n",
    "@@ -3,3 +3,4 @@\n a\n-color: red;\n+color: blue;\n+x\n a\n",
    "@@ -3,3 +3,2 @@\n a\n-color: red;\n a\n",
    "@@ -3,4 +3,4 @@\n a\n-color: red;\n b\n+color: blue;\n a\n",
    "@@ -3,3 +3,3 @@\n a\n-color: red;\n+color: blue;\n\\ No newline at end of file\n a\n",
    "@@ -3,1 +3,1 @@\n-color: red;\n+color: blue;\n@@ -9,1 +9,1 @@\n-color: red;\n+color: blue;\n",
  ]) assert.notEqual(changeOf(part("b.css", body)), first, body);
});

test("what is more than changed lines, or cut off, is never the same", () => {
  assert.equal(changeOf(part("a", "@@ -0,0 +1 @@\n+x\n", "new file mode 100644\n")), null);
  assert.equal(changeOf(part("a", "@@ -1 +1 @@\n-x\n+y\n", "old mode 100644\nnew mode 100755\n")), null);
  assert.equal(changeOf("diff --git a/a b/b\nsimilarity index 100%\nrename from a\nrename to b\n"), null);
  assert.equal(changeOf("diff --git a/a b/a\nindex 1..2 100644\nBinary files a/a and b/a differ\n"), null);
  assert.equal(changeOf(color("a.css").split("\n").slice(0, 7).join("\n")), null);
});

test("a changed line that looks like a header stays a line", () => {
  const body = "@@ -1,2 +1,2 @@\n--- a\n+++ b\n c\n";
  assert.match(changeOf(part("a", body)), /--- a\n\+\+\+ b/);
  assert.equal(partsOf(part("a", "@@ -1 +1 @@\n-diff --git a b\n+x\n")).length, 1);
});

test("three files of one kind are a group, two are not", () => {
  const f = (path) => ({ change: "x", kind: rankOf({ path, in_scope: true, deletions: 1 }) });
  assert.deepEqual(groupsOf([f("a.css"), f("b.css")]), [null, null]);
  assert.deepEqual(groupsOf([f("a.css"), { change: null, kind: 2 }, f("b.css"), f("test/a.css"), f("c.css"), { change: "y", kind: 2 }]), [0, null, 0, null, 0, null]);
});
