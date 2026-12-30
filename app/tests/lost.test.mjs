// Tasks that Mandor lost because it closed.
import assert from "node:assert/strict";
import test from "node:test";
import { failure } from "../src/lib/failure.ts";
import { lostResult, toResume } from "../src/lib/lost.ts";
import { isFailure, taskStatus } from "../src/lib/tasks.ts";

const lost = (began, scope = []) => ({ began, cli: "codex", auth: "api_key", model: null, scope });

test("one that ran has failed and says why; one that waited has not", () => {
  const ran = lostResult("a", lost(true));
  assert.equal(taskStatus(ran.status, null).label, "Failed");
  assert.match(failure(ran.error.kind).text, /Mandor was closed before this task ended/);
  const waited = lostResult("b", lost(false));
  assert.deepEqual(taskStatus(waited.status, null), { label: "Not started", tone: "muted", group: "done" });
  assert.equal(isFailure(waited.status), false);
  assert.ok(failure(waited.error.kind).retry && failure(ran.error.kind).retry);
});

test("only the user's own messages that never got a turn are offered, in their order", () => {
  const list = [
    { task_id: "ran" },
    { task_id: "first" },
    { task_id: "main", origin: "mcp" },
    { task_id: "check", verification: { review: {} } },
    { task_id: "away", cleared: true },
    { task_id: "taken", let_go: true },
    { task_id: "unknown" },
    { task_id: "second", origin: "app" },
    { task_id: "fine" },
  ];
  const known = Object.fromEntries(list.map((e) => [e.task_id, lost(false)]));
  known.ran = lost(true);
  // Nobody knows what it was allowed to change: it must not come back with the whole folder.
  known.unknown = lost(false, null);
  delete known.fine;
  assert.deepEqual(toResume(list, known).map((e) => e.task_id), ["first", "second"]);
});
