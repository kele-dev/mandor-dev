import { test } from "node:test";
import assert from "node:assert/strict";
import {
  STATUS_ANSWER,
  activeReport,
  applyReport,
  isStatusQuery,
  reportTone,
  reportWords,
  terminalSignal,
  terminalsSignal,
  urgentReport,
} from "../src/lib/agentstatus.ts";
import { setReader } from "../src/lib/i18n.ts";

// The expected texts are the English ones; the Indonesian test switches the language itself.
setReader(() => "en");

test("a report sets the root record", () => {
  const reports = applyReport(new Map(), "state=working");
  assert.deepStrictEqual(reports.get(""), { state: "working", kind: null });
});

test("a later report replaces the record with its id", () => {
  const first = applyReport(new Map(), "state=working");
  const second = applyReport(first, "state=done");
  assert.deepStrictEqual(second.get(""), { state: "done", kind: null });
  assert.strictEqual(second.size, 1);
});

test("kind counts only for blocked and only with a known word", () => {
  const working = applyReport(new Map(), "state=working:kind=permission");
  assert.deepStrictEqual(working.get(""), { state: "working", kind: null });
  const unknown = applyReport(new Map(), "state=blocked:kind=maybe");
  assert.deepStrictEqual(unknown.get(""), { state: "blocked", kind: null });
  const known = applyReport(new Map(), "state=blocked:kind=question");
  assert.deepStrictEqual(known.get(""), { state: "blocked", kind: "question" });
});

test("an unknown state, an empty text and text without = give back the same map", () => {
  const reports = applyReport(new Map(), "state=working");
  assert.strictEqual(applyReport(reports, "state=sleeping"), reports);
  assert.strictEqual(applyReport(reports, ""), reports);
  assert.strictEqual(applyReport(reports, "working"), reports);
});

test("a value with = inside is kept whole and the other keys still read", () => {
  const reports = applyReport(new Map(), "state=blocked:app=a=b:kind=auth:id=x");
  assert.deepStrictEqual(reports.get("x"), { state: "blocked", kind: "auth" });
});

test("clear without an id empties the map", () => {
  const reports = applyReport(applyReport(new Map(), "state=working"), "state=done:id=a");
  assert.strictEqual(applyReport(reports, "state=clear").size, 0);
});

test("clear with an id removes that id and its children, not a longer name", () => {
  let reports = new Map();
  for (const id of ["a", "a/b", "ab"]) reports = applyReport(reports, `state=working:id=${id}`);
  const cleared = applyReport(reports, "state=clear:id=a");
  assert.deepStrictEqual([...cleared.keys()], ["ab"]);
});

test("a blocked child shows when there is no root and does not when there is one", () => {
  const child = applyReport(new Map(), "state=blocked:kind=permission:id=a/b");
  assert.deepStrictEqual(activeReport(child), { state: "blocked", kind: "permission" });
  const withRoot = applyReport(child, "state=working");
  assert.deepStrictEqual(activeReport(withRoot), { state: "working", kind: null });
});

test("the 257th record drops the oldest", () => {
  let reports = new Map();
  for (let i = 0; i < 257; i++) reports = applyReport(reports, `state=working:id=r${i}`);
  assert.strictEqual(reports.size, 256);
  assert.strictEqual(reports.has("r0"), false);
  assert.strictEqual(reports.has("r1"), true);
  assert.strictEqual(reports.has("r256"), true);
});

test("urgentReport goes by state order and gives null for none", () => {
  const idle = { state: "idle", kind: null };
  const done = { state: "done", kind: null };
  const working = { state: "working", kind: null };
  const error = { state: "error", kind: null };
  const blocked = { state: "blocked", kind: "question" };
  assert.deepStrictEqual(urgentReport([idle, done, working, error, blocked]), blocked);
  assert.deepStrictEqual(urgentReport([null, idle, done, working]), working);
  assert.deepStrictEqual(urgentReport([null, idle]), idle);
  assert.strictEqual(urgentReport([null]), null);
});

test("words and tone of every state in English", () => {
  const cases = [
    [{ state: "working", kind: null }, "Working", "work"],
    [{ state: "blocked", kind: "permission" }, "Needs your permission", "warn"],
    [{ state: "blocked", kind: "question" }, "Has a question for you", "warn"],
    [{ state: "blocked", kind: "auth" }, "Needs you to sign in", "warn"],
    [{ state: "blocked", kind: null }, "Waiting for you", "warn"],
    [{ state: "done", kind: null }, "Done", "ok"],
    [{ state: "idle", kind: null }, "Ready", "ok"],
    [{ state: "error", kind: null }, "Stopped with an error", "bad"],
  ];
  for (const [report, words, tone] of cases) {
    assert.strictEqual(reportWords(report), words);
    assert.strictEqual(reportTone(report), tone);
  }
});

test("words of the states in Indonesian", () => {
  setReader(() => "id");
  try {
    assert.strictEqual(reportWords({ state: "working", kind: null }), "Bekerja");
    assert.strictEqual(reportWords({ state: "blocked", kind: "permission" }), "Butuh izinmu");
    assert.strictEqual(reportWords({ state: "blocked", kind: "question" }), "Bertanya kepadamu");
    assert.strictEqual(reportWords({ state: "blocked", kind: "auth" }), "Perlu kamu login");
    assert.strictEqual(reportWords({ state: "blocked", kind: null }), "Menunggumu");
    assert.strictEqual(reportWords({ state: "done", kind: null }), "Selesai");
    assert.strictEqual(reportWords({ state: "idle", kind: null }), "Siap");
    assert.strictEqual(reportWords({ state: "error", kind: null }), "Berhenti karena galat");
  } finally {
    setReader(() => "en");
  }
});

test("a query is only the single character ?", () => {
  assert.strictEqual(isStatusQuery("?"), true);
  assert.strictEqual(isStatusQuery("??"), false);
  assert.strictEqual(isStatusQuery(""), false);
  assert.ok(STATUS_ANSWER.startsWith("\x1b]7501;?:"));
});

const term = (state, report = null, code = null, login = null) => ({ state, code, report, login });
const idle = { state: "idle", kind: null };
const blocked = { state: "blocked", kind: "question" };

test("the bar of a terminal says something in every state", () => {
  const signal = (...args) => terminalSignal(term(...args));
  assert.deepStrictEqual(signal("starting"), { tone: "muted", words: "Starting…" });
  assert.deepStrictEqual(signal("running"), { tone: "work", words: "Running" });
  assert.deepStrictEqual(signal("running", idle), { tone: "ok", words: "Ready" });
  assert.deepStrictEqual(signal("exited", blocked, 0), { tone: "muted", words: "Ended" });
  assert.deepStrictEqual(signal("exited", null, null), { tone: "muted", words: "Ended" });
  assert.deepStrictEqual(signal("exited", idle, 1), { tone: "bad", words: "Ended" });
  assert.deepStrictEqual(signal("failed", idle), { tone: "bad", words: "Failed" });
});

test("the mark of the Terminal tab shows what needs the user most", () => {
  const tone = (...terminals) => terminalsSignal(terminals)?.tone ?? null;
  assert.strictEqual(tone(), null);
  assert.strictEqual(tone(term("exited", null, 0)), null);
  assert.strictEqual(tone(term("running")), "work");
  assert.strictEqual(tone(term("running", idle)), "ok");
  assert.strictEqual(tone(term("failed"), term("running", blocked)), "warn");
  assert.strictEqual(tone(term("running", { state: "error", kind: null })), "bad");
  assert.strictEqual(tone(term("running", idle), term("exited", null, 2)), "bad");
  assert.deepStrictEqual(terminalsSignal([term("failed")]), { tone: "bad", words: "failed" });
  // A sign-in counts only while it runs.
  assert.strictEqual(tone(term("exited", null, 1, "codex")), null);
  assert.strictEqual(tone(term("running", null, null, "codex")), "work");
});
