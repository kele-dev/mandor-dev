import { test } from "node:test";
import assert from "node:assert/strict";
import { pathParts, stepLine, toolKind, withoutResult } from "../src/lib/steps.ts";
import { setReader } from "../src/lib/i18n.ts";

test("tools of every CLI get the kind of what they do", () => {
  const names = {
    read: ["Read", "read", "view_file", "read_file"],
    search: ["Grep", "Glob", "list_dir", "find_by_name", "grep_search"],
    edit: ["Edit", "MultiEdit", "Write", "apply_patch", "write_to_file"],
    run: ["shell", "Bash", "run_command", "run_shell_command"],
    web: ["web_search", "WebFetch", "search_web"],
    tool: ["TodoWrite", "github/read", "constructor", ""],
  };
  for (const [kind, list] of Object.entries(names)) for (const name of list) assert.equal(toolKind(name), kind, name);
});

test("a step says what was done and to what", () => {
  assert.deepEqual(stepLine({ type: "tool_call", name: "read_file", detail: "src/a.ts" }), { kind: "read", verb: "Read", text: "src/a.ts", code: true, full: false });
  assert.deepEqual(stepLine({ type: "tool_call", name: "github/issues", detail: "#12" }), { kind: "tool", verb: "github/issues", text: "#12", code: true, full: false });
  assert.deepEqual(stepLine({ type: "tool_call", name: "Bash", detail: null }), { kind: "run", verb: "", text: "Bash", code: true, full: false });
  assert.equal(stepLine({ type: "file_change", path: "a.ts", change: "add" }).verb, "Add");
  assert.equal(stepLine({ type: "file_change", path: "a.ts", change: "delete" }).verb, "Delete");
  assert.equal(stepLine({ type: "file_change", path: "a.ts", change: "update" }).verb, "Edit");
});

test("what says nothing to the user has no line, and the agent's own words are only in the full list", () => {
  assert.equal(stepLine({ type: "tool_result", ok: true }), null);
  assert.equal(stepLine({ type: "started", session_id: "x", model: null }), null);
  assert.equal(stepLine({ type: "message", text: "<mandor-result>{}</mandor-result>" }), null);
  assert.equal(stepLine({ type: "reasoning", text: "  " }), null);
  assert.equal(stepLine({ type: "message", text: "Done." }).full, true);
  assert.equal(withoutResult("Done.\n<mandor-result>{}</mandor-result>\n"), "Done.");
});

test("the words of a step follow the language", () => {
  setReader(() => "id");
  try {
    assert.equal(stepLine({ type: "tool_call", name: "shell", detail: "npm test" }).verb, "Jalankan");
    assert.equal(stepLine({ type: "approval_request", approval_id: "1", kind: "file_change", command: null, cwd: null, reason: null }).text, "Minta izin menulis file");
  } finally {
    setReader(() => "en");
  }
});

test("only a plain path is split into folder and name", () => {
  assert.deepEqual(pathParts("src/lib/api.ts"), { folder: "src/lib/", name: "api.ts" });
  assert.deepEqual(pathParts("src\\lib\\api.ts"), { folder: "src\\lib\\", name: "api.ts" });
  assert.deepEqual(pathParts("api.ts"), { folder: "", name: "api.ts" });
  assert.deepEqual(pathParts("src/lib/"), { folder: "", name: "src/lib/" });
  assert.deepEqual(pathParts("two words/api.ts"), { folder: "", name: "two words/api.ts" });
});
