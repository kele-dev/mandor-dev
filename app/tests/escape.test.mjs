import assert from "node:assert/strict";
import test from "node:test";
import { escapeStep } from "../src/lib/escape.ts";

const quiet = { searching: false, list: false, editing: false, undo: false, verify: false, inBox: true, task: "a", asked: null };

test("Esc stops a task only on the second press in the message box", () => {
  assert.equal(escapeStep(quiet), "ask");
  assert.equal(escapeStep({ ...quiet, asked: "a" }), "stop");
  assert.equal(escapeStep({ ...quiet, asked: "a", inBox: false }), null);
  assert.equal(escapeStep({ ...quiet, inBox: false }), null);
  assert.equal(escapeStep({ ...quiet, task: null }), null);
});

test("the question is asked again when another task is meant by now", () => {
  assert.equal(escapeStep({ ...quiet, task: "b", asked: "a" }), "ask");
});

test("what is open closes first, one thing for each press, wherever the focus is", () => {
  const all = { ...quiet, searching: true, list: true, editing: true, undo: true, verify: true, asked: "a", inBox: false };
  assert.equal(escapeStep(all), "search");
  assert.equal(escapeStep({ ...all, searching: false }), "list");
  assert.equal(escapeStep({ ...all, searching: false, list: false }), "edit");
  assert.equal(escapeStep({ ...all, searching: false, list: false, editing: false }), "undo");
  assert.equal(escapeStep({ ...all, searching: false, list: false, editing: false, undo: false }), "verify");
});
