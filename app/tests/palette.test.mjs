import { test } from "node:test";
import assert from "node:assert/strict";
import { findPlaces } from "../src/lib/palette.ts";

const places = [
  { label: "fix the pay button", hint: "shop", words: "coder", start: true },
  { label: "Payments", hint: "Folder" },
  { label: "repay a loan", hint: "bank" },
  { label: "Settings", words: "pengaturan", start: true },
  { label: "@coder", hint: "Write a task" },
];
const labels = (typed, limit) => findPlaces(places, typed, limit).map((p) => p.label);

test("nothing typed shows only the first ones, in their order", () => {
  assert.deepEqual(labels(""), ["fix the pay button", "Settings"]);
  assert.deepEqual(labels("   "), ["fix the pay button", "Settings"]);
});

test("the start of a label goes before the start of a word, and that before the middle of one", () => {
  assert.deepEqual(labels("pay"), ["Payments", "fix the pay button", "repay a loan"]);
});

test("a hint and the hidden words are found after the labels", () => {
  assert.deepEqual(labels("coder"), ["@coder", "fix the pay button"]);
  assert.deepEqual(labels("PENGATURAN"), ["Settings"]);
});

test("every word must be there, in any order", () => {
  assert.deepEqual(labels("button shop"), ["fix the pay button"]);
  assert.deepEqual(labels("button bank"), []);
});

test("signs in what is typed are only signs", () => {
  assert.deepEqual(labels("(.*"), []);
  assert.deepEqual(labels("@"), ["@coder"]);
});

test("at most `limit` of them, the best ones", () => {
  assert.deepEqual(labels("pay", 1), ["Payments"]);
});
