import assert from "node:assert/strict";
import test from "node:test";
import { takesImages, whyNot } from "../src/lib/images.ts";
import { addPaths, inspectScope } from "../src/lib/recipient.ts";

test("a dropped file becomes a quoted path at the caret, with spaces around it", () => {
  assert.deepEqual(addPaths("", 0, ["src/a.ts"]), { text: '@"src/a.ts" ', caret: 12 });
  const middle = addPaths("fix this now", 8, ["my file.txt", "src/"]);
  assert.equal(middle.text, 'fix this @"my file.txt" @"src/" now');
  assert.equal(middle.text.slice(middle.caret), " now");
  assert.deepEqual(addPaths("as it was", 2, []), { text: "as it was", caret: 2 });
});

test("a dropped path limits the task exactly as a picked one", () => {
  const { text } = addPaths("fix the login in", 16, ["src/log in.ts"]);
  assert.deepEqual(inspectScope(text, []).paths.map((p) => [p.path, p.reference]), [["src/log in.ts", false]]);
});

test("only CLIs with a documented way get pictures", () => {
  assert.deepEqual(["claude", "codex", "agy", "opencode", "omp"].filter(takesImages), ["claude", "codex", "opencode"]);
});

test("a refused file is named with its reason", () => {
  const why = (w) => whyNot({ name: ".env", path: null, image: null, why: w });
  assert.match(why("ignored"), /^\.env stays out: git ignores it/);
  assert.match(why("outside"), /outside this project/);
  assert.match(why("missing"), /cannot be opened/);
});
