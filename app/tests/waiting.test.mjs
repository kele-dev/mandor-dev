import { test } from "node:test";
import assert from "node:assert/strict";
import { roleExample, typed, waitingLines, waitingStyle } from "../src/lib/waiting.ts";
import { setReader } from "../src/lib/i18n.ts";

const lines = ["ab", "é😀c"];

test("typed starts with an empty first line", () => {
  assert.deepEqual(typed(lines, 0), { line: 0, text: "" });
});

test("typed adds one letter every 45 ms", () => {
  assert.deepEqual(typed(lines, 45), { line: 0, text: "a" });
  assert.deepEqual(typed(lines, 50), { line: 0, text: "a" });
  assert.deepEqual(typed(lines, 90), { line: 0, text: "ab" });
});

test("typed holds the full line for 2600 ms", () => {
  assert.deepEqual(typed(lines, 1000), { line: 0, text: "ab" });
  assert.deepEqual(typed(lines, 2689), { line: 0, text: "ab" });
});

test("typed moves to the second line after the hold", () => {
  assert.deepEqual(typed(lines, 2690), { line: 1, text: "" });
  assert.deepEqual(typed(lines, 2735), { line: 1, text: "é" });
  assert.deepEqual(typed(lines, 2780), { line: 1, text: "é😀" });
  assert.deepEqual(typed(lines, 2825), { line: 1, text: "é😀c" });
  assert.deepEqual(typed(lines, 5290), { line: 1, text: "é😀c" });
});

test("typed loops back to the first line", () => {
  assert.deepEqual(typed(lines, 5425), { line: 0, text: "" });
  assert.deepEqual(typed(lines, 5470), { line: 0, text: "a" });
});

test("typed with no lines is empty", () => {
  assert.deepEqual(typed([], 1000), { line: 0, text: "" });
});

test("waitingLines in English, with an example", () => {
  setReader(() => "en");
  assert.deepEqual(waitingLines("Ana", "fix the login"), [
    "Ana is ready. Waiting for a task…",
    'Tell @main, for example: "fix the login"',
    "No program runs until then.",
  ]);
});

test("waitingLines leaves out the example when there is none", () => {
  setReader(() => "en");
  assert.deepEqual(waitingLines("Ana", null), [
    "Ana is ready. Waiting for a task…",
    "No program runs until then.",
  ]);
});

test("waitingLines in Indonesian", () => {
  setReader(() => "id");
  assert.deepEqual(waitingLines("Ana", "perbaiki login"), [
    "Ana siap. Menunggu tugas…",
    'Bilang ke @utama, misalnya: "perbaiki login"',
    "Belum ada program yang berjalan sampai tugasnya datang.",
  ]);
});

test("every role has an example in both languages", () => {
  const roles = ["planner", "researcher", "designer", "coder", "debugger", "tester", "reviewer", "security", "custom"];
  for (const language of ["en", "id"]) {
    setReader(() => language);
    for (const role of roles) assert.ok(roleExample(role), `${role} in ${language}`);
  }
  setReader(() => "en");
});

test("every role waits in a way of its own kind, and all of them are used", () => {
  const roles = ["planner", "researcher", "designer", "coder", "debugger", "tester", "reviewer", "security", "custom"];
  const used = new Set(roles.map(waitingStyle));
  assert.deepEqual([...used].sort(), ["checks", "lens", "plan", "shapes", "signal", "typed"]);
});
