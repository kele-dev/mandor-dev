import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { cause, failure } from "../src/lib/failure.ts";

const rust = readFileSync(new URL("../../crates/mandor-core/src/error.rs", import.meta.url), "utf8");
const kinds = [...rust.matchAll(/ErrorKind::\w+ => "([a-z_]+)"/g)].map((m) => m[1]);

test("every kind of error of the engine has its own sentence and a next step", () => {
  assert.ok(kinds.length >= 28, `${kinds.length} kinds`);
  // The card of the changes has the buttons for these, a question has its own; a limit comes back by itself.
  const elsewhere = ["accept_failed", "accept_broken", "out_of_scope", "limit_reached", "worker_asks"];
  const unknown = failure("something_newer").text;
  const said = new Set();
  for (const kind of kinds) {
    const f = failure(kind);
    assert.notEqual(f.text, unknown, `${kind} has no sentence`);
    assert.ok(!said.has(f.text), `${kind} says the same as another`);
    said.add(f.text);
    assert.ok(f.page || f.retry || elsewhere.includes(kind), `${kind} leaves one without a step`);
  }
  assert.ok(failure("something_newer").own && failure("something_newer").retry);
});

test("the red box names the cause that only the program knows", () => {
  const own = failure("worker_error");
  assert.deepEqual(cause(own, " No model named x. \n"), { text: "No model named x.", more: "" });
  assert.deepEqual(cause(own, ""), { text: own.text, more: "" });
  const long = Array.from({ length: 9 }, (_, i) => `line ${i}`).join("\n");
  assert.deepEqual(cause(own, long), { text: "line 0\nline 1\nline 2", more: long });
  assert.ok(cause(own, "x".repeat(900)).text.length <= 301);
  // Where Mandor can say it better, the program's words stay behind a click.
  const login = failure("auth_missing");
  assert.deepEqual(cause(login, "401"), { text: login.text, more: "401" });
});

test("that the program stopped is not said where it gave a cause, also in older results", () => {
  const exit = failure("worker_exit");
  for (const start of ["the worker exited with code 1", "the worker was killed by signal 9", "programnya berhenti dengan kode -1073741510", "programnya berhenti tidak wajar"]) {
    assert.deepEqual(cause(exit, `${start}: No credits left`), { text: "No credits left", more: "" });
    assert.deepEqual(cause(exit, start), { text: exit.text, more: start });
  }
  // The words are those of the engine.
  const outcome = readFileSync(new URL("../../crates/mandor-core/src/outcome.rs", import.meta.url), "utf8");
  for (const words of ["the worker exited with code {c}", "programnya berhenti dengan kode {c}", "the worker was killed by signal {s}", "programnya dihentikan oleh sinyal {s}", "the worker exited abnormally", "programnya berhenti tidak wajar"]) {
    assert.ok(outcome.includes(words), words);
  }
});

test("a task that was stopped before its agent started has no output to keep", () => {
  const runner = readFileSync(new URL("../../crates/mandor-runner/src/lib.rs", import.meta.url), "utf8");
  const kept = failure("cancelled", "the worker was cancelled").text;
  assert.equal(failure("cancelled").text, kept);
  const messages = [...runner.matchAll(/"(cancelled (?:before|while)[^"]*)"/g)].map((m) => m[1]);
  assert.ok(messages.length >= 6, `${messages.length} messages`);
  for (const message of messages) {
    // The next worker of a task that already had one: what that one wrote is kept.
    const ran = message.includes("the next worker");
    assert.equal(failure("cancelled", message).text === kept, ran, message);
  }
});
