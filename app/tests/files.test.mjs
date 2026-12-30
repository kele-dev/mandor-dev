import assert from "node:assert/strict";
import test from "node:test";
import { fileAt } from "../src/lib/files.ts";

test("a file name in an answer is known with its line", () => {
  assert.deepEqual(fileAt("src/masuk.js:3"), { file: "src/masuk.js", line: 3 });
  assert.deepEqual(fileAt("src/masuk.js:3:14"), { file: "src/masuk.js", line: 3 });
  assert.deepEqual(fileAt("src/masuk.js:3-9"), { file: "src/masuk.js", line: 3 });
  assert.deepEqual(fileAt("./src\\a.ts"), { file: "src/a.ts", line: null });
  assert.deepEqual(fileAt("server.js"), { file: "server.js", line: null });
  assert.deepEqual(fileAt("src/routes/[id]/+page.svelte"), { file: "src/routes/[id]/+page.svelte", line: null });
});

test("code, commands, addresses and places outside the folder are no files", () => {
  for (const text of ["r.ok", "items.map", "total()", "npm test", "npm run a.js", "https://a.example/b.html", "../a.js", "src/../../a.js", "/etc/a.conf", "C:\\a.js", "src/", "a", "", "1.5", "-rf.js"]) {
    assert.equal(fileAt(text), null, text);
  }
});
