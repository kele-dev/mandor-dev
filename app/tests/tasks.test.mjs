// The short titles of tasks in lists.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { ANSWERED, ASKS, adaptMessage, backLine, canCommit, clockOf, dayLabel, earlierOf, endState, firstLines, isOld, fileTree, fixMessage, isFailure, leaf, nextAfter, receiptFacts, receiptIds, requestLine, savedUnseen, shownWarnings, taskStatus, taskTitle, titleOf } from "../src/lib/tasks.ts";

test("a receipt keeps the original check and state after a partial apply and an undo", () => {
  const receipt = { task_id: "T1", cli: "codex", mandor_version: "0.1.1", patch_sha256: "ab".repeat(32), apply_state: "pending", accept_passed: false };
  const applied = Object.fromEntries(receiptFacts(receipt, { state: "applied", left_out: [{ path: "b" }] }));
  assert.equal(applied["In folder now"], "applied in part");
  const write = { state: "undone", committed: { id: "abc123" } };
  const undone = Object.fromEntries(receiptFacts(receipt, write));
  assert.equal(undone["At completion"], "waiting for you");
  assert.equal(undone["In folder now"], "undone");
  assert.equal(undone["Recorded check"], "Failed");
  assert.equal(undone["Changes · SHA-256"], undefined);
  const ids = Object.fromEntries(receiptIds(receipt, write));
  assert.equal(ids["Changes · SHA-256"], receipt.patch_sha256);
  assert.equal(ids["Task commit"], "abc123");
  assert.equal(ids["Commit at completion"], undefined);
});

test("old tasks have no receipt and a missing check never becomes a pass", () => {
  assert.deepEqual(receiptFacts(undefined, null), []);
  const receipt = { task_id: "T2", cli: "claude", mandor_version: "0.1.1", accept_passed: null };
  assert.deepEqual(receiptFacts(receipt, null), [["Program", "Claude Code"]]);
  assert.deepEqual(receiptIds(receipt, null), [["Task", "T2"], ["Mandor", "0.1.1"]]);
});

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

test("a question of an agent waits for the user until it is answered, and is no failure", () => {
  const asked = endState({ status: "failed", error: { kind: "worker_asks", message: "" } });
  assert.equal(asked, ASKS);
  assert.equal(endState({ status: "failed", error: { kind: "worker_blocked", message: "" } }), "failed");
  assert.equal(endState({ status: "ok", error: null }), "ok");
  assert.ok(!isFailure(asked) && !isFailure(ANSWERED));
  assert.deepEqual(taskStatus(asked, null), { label: "Needs your answer", tone: "warn", group: "needs_you" });
  assert.equal(taskStatus(asked, { state: "pending" }).label, "Needs your answer");
  assert.equal(taskStatus(ANSWERED, null).group, "done");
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
  // An answer to its question is no fix.
  const answer = { task_id: "h", goal: "Ten percent", replyTo: "a", answers: true };
  assert.equal(title("h", [...all, answer]), "Answer: fix the discount");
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

test("a folder with a single file takes one line with it", () => {
  const file = (path) => ({ path, change: "modified", additions: 1, deletions: 0, in_scope: true });
  const rows = fileTree(["src/keranjang.js", "test/unit/keranjang.test.js", "docs/a.md", "docs/b/c.md", "x.js"].map(file));
  assert.deepEqual(
    rows.map((r) => [r.name, r.depth, !!r.file]),
    [["docs", 0, false], ["b/c.md", 1, true], ["a.md", 1, true], ["src/keranjang.js", 0, true], ["test/unit/keranjang.test.js", 0, true], ["x.js", 0, true]],
  );
});

const at = (day, hour = 12) => new Date(2027, 2, day, hour).getTime();

test("a day is named from today: by its word, and further back by its date", () => {
  assert.equal(dayLabel(at(10, 0), at(10, 23)), "Today");
  assert.equal(dayLabel(at(9, 23), at(10, 0)), "Yesterday");
  assert.match(dayLabel(at(3), at(10)), /^Wednesday,? .*3/);
  assert.match(dayLabel(new Date(2026, 11, 31, 9).getTime(), at(10)), /2026/);
});

test("only what is finished well or stopped on an earlier day folds", () => {
  const now = at(10);
  assert.equal(isOld(at(9), taskStatus("ok", null), now), true);
  assert.equal(isOld(at(9), taskStatus("cancelled", null), now), true);
  assert.equal(isOld(at(10, 0), taskStatus("ok", null), now), false);
  assert.equal(isOld(at(2), taskStatus("failed", null), now), true);
  assert.equal(isOld(at(2), taskStatus("ok", { state: "pending" }), now), false);
  assert.equal(isOld(at(2), taskStatus("running", null), now), false);
  // The first ones of a long day fold too, but never one that runs or waits.
  assert.equal(isOld(at(10, 0), taskStatus("ok", null), now, true), true);
  assert.equal(isOld(at(10, 0), taskStatus("running", null), now, true), false);
  assert.equal(isOld(at(10, 0), taskStatus("ok", { state: "pending" }), now, true), false);
});

test("a long message shows its first lines and counts the rest", () => {
  const log = Array.from({ length: 120 }, (_, i) => `line ${i + 1}`).join("\n");
  const cut = firstLines(log);
  assert.equal(cut.head.split("\n").length, 7);
  assert.equal(cut.lines, 113);
  assert.equal(`${cut.head}\n${cut.rest}`, log);
  assert.equal(firstLines("fix the button"), null);
  assert.equal(firstLines(Array(12).fill("x").join("\n")), null);
  // One line without an end, with and without words.
  const words = firstLines("word ".repeat(400));
  assert.ok(words.head.length <= 560 && words.head.endsWith("word") && words.lines === 0);
  const solid = "x".repeat(3000);
  assert.equal(firstLines(solid).head + firstLines(solid).rest, solid);
  // The question before a long line stays whole.
  assert.equal(firstLines(`why?\n${solid}`).head, "why?");
});

test("the line after being away names only what happened", () => {
  assert.equal(backLine({ done: 3, failed: 1, waiting: 1 }), "While you were away: 3 done, 1 failed, 1 waiting");
  assert.equal(backLine({ done: 1, failed: 0, waiting: 0 }), "While you were away: 1 done");
  assert.equal(backLine({ done: 0, failed: 0, waiting: 0 }), null);
});

test("a clock has two digits for the minutes", () => {
  assert.equal(clockOf(new Date(2027, 2, 1, 9, 5).getTime()), "9:05");
});

test("a commit is offered for applied files that none holds, and for undone ones that one does", () => {
  const files = [{ path: "a" }, { path: "b" }];
  const held = (...f) => ({ id: "abc1234", files: f });
  assert.equal(canCommit({ state: "applied", files }), true);
  assert.equal(canCommit({ state: "applied", files, committed: held("a", "b") }), false);
  // The rest was applied later.
  assert.equal(canCommit({ state: "applied", files, committed: held("a") }), true);
  assert.equal(canCommit({ state: "undone", files, committed: held("a", "b") }), true);
  assert.equal(canCommit({ state: "undone", files }), false);
  assert.equal(canCommit({ state: "pending", files, committed: held("a") }), false);
});

test("a message that Mandor wrote is one line, and one of the user stays", () => {
  assert.match(requestLine({ by: "adapt" }, "@coder"), /^You asked @coder to fit/);
  assert.match(requestLine({ by: "fix" }, "@coder"), /check to pass$/);
  assert.match(requestLine({ by: "comments" }, "@coder"), /comments/);
  assert.match(requestLine({ verification: { review: { tasks: ["a"], expected_tree: null } } }, "@reviewer"), /review/);
  assert.equal(requestLine({}, "@coder"), null);
  // What the user typed stands in it, so it shows.
  assert.equal(requestLine({ verification: { revise: { task_id: "a", review: null } } }, "@coder"), null);
});

test("a clash is told on its card, and not in a warning over it", () => {
  const rust = readFileSync(new URL("../../crates/mandor-runner/src/safe.rs", import.meta.url), "utf8");
  const said = [...rust.matchAll(/"((?:the changes could not be applied because|perubahannya tidak bisa diterapkan karena)[^"]*)"/g)].map((m) => m[1]);
  assert.equal(said.length, 2);
  const result = (conflicts) => ({ warnings: [...said, "another"], write: { conflicts } });
  assert.deepEqual(shownWarnings(result(["a.txt"])), ["another"]);
  assert.equal(shownWarnings(result([])).length, 3);
  assert.deepEqual(shownWarnings({ warnings: ["x"] }), ["x"]);
});
