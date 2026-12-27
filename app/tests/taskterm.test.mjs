import { test } from "node:test";
import assert from "node:assert/strict";
import { barView, secondsLeft, takeTerminal, terminalFor, tileTerminal, withOtherTile } from "../src/lib/taskterm.ts";
import { setReader } from "../src/lib/i18n.ts";

const term = (over = {}) => ({
  task_id: "t1",
  terminal: 7,
  project: "C:\\shop",
  agent: "coder",
  cols: 120,
  rows: 30,
  state: "working",
  seconds: null,
  ...over,
});

const buttons = (view) => view.buttons.map((b) => [b.id, b.label]);

test("the bar in English", () => {
  setReader(() => "en");
  const working = barView(term(), 0, "Codex");
  assert.equal(working.text, "Codex is working. If it asks something, answer above.");
  assert.deepEqual(working.buttons.map((b) => [b.id, b.label, b.primary]), [["send", "End and send", false]]);
  const counting = barView(term({ state: "counting" }), 8, "Codex");
  assert.equal(counting.text, "Done. The result goes out in 8 s.");
  assert.deepEqual(buttons(counting), [["send", "Send now"], ["hold", "Keep talking"]]);
  const held = barView(term({ state: "held" }), 0, "Codex");
  assert.equal(held.text, "You are talking to it. Other Codex tasks wait until you send the result.");
  assert.deepEqual(buttons(held), [["send", "Send the result"]]);
  assert.match(working.buttons[0].title, /may have no message/);
  assert.deepEqual(barView(term({ state: "sending" }), 0, "Codex"), { text: "Sending the result…", buttons: [] });
  const antigravity = barView(term(), 0, "Antigravity");
  assert.equal(antigravity.text, "Antigravity is working. If it asks something, answer above.");
  assert.match(antigravity.buttons[0].title, /even if Antigravity is not done/);
});

test("the bar in Indonesian", () => {
  setReader(() => "id");
  assert.equal(barView(term(), 0, "Codex").text, "Codex sedang bekerja. Kalau ia bertanya, jawab di atas.");
  const counting = barView(term({ state: "counting" }), 3, "Codex");
  assert.equal(counting.text, "Selesai. Hasil dikirim dalam 3 dtk.");
  assert.deepEqual(buttons(counting), [["send", "Kirim sekarang"], ["hold", "Lanjut ngobrol"]]);
  const held = barView(term({ state: "held" }), 0, "Codex");
  assert.equal(held.text, "Kamu sedang mengobrol. Tugas Codex lain menunggu sampai kamu mengirim hasilnya.");
  assert.deepEqual(buttons(held), [["send", "Kirim hasil"]]);
  assert.equal(barView(term({ state: "sending" }), 0, "Codex").text, "Mengirim hasil…");
  setReader(() => "en");
});

test("the countdown at the start, in the middle and past its end", () => {
  assert.equal(secondsLeft(10, 1000, 1000), 10);
  assert.equal(secondsLeft(10, 1000, 5500), 6);
  assert.equal(secondsLeft(10, 1000, 11000), 0);
  assert.equal(secondsLeft(10, 1000, 60000), 0);
  assert.equal(secondsLeft(null, 1000, 2000), 0);
});

test("a tile takes the newest running terminal of its folder and agent", () => {
  const all = [
    term({ terminal: 1, project: "C:\\other" }),
    term({ terminal: 2, agent: "reviewer" }),
    term({ terminal: 3 }),
    term({ terminal: 4 }),
    term({ terminal: 5, state: "ended" }),
  ];
  assert.equal(terminalFor(all, "C:\\shop", "coder").terminal, 4);
  assert.equal(terminalFor(all, "C:\\shop", "reviewer").terminal, 2);
  assert.equal(terminalFor(all, "C:\\shop", "tester"), undefined);
  assert.equal(terminalFor([term({ state: "ended" })], "C:\\shop", "coder"), undefined);
});

test("Other workers takes the terminal that no helper tile matches", () => {
  const helper = { key: "coder", type: "helper", mention: "coder", helper: null, tasks: [] };
  const other = { key: ":other", type: "other", mention: null, helper: null, tasks: [] };
  const all = [term({ terminal: 1 }), term({ terminal: 2, agent: "renamed" }), term({ terminal: 3, agent: "x", project: "C:\\other" })];
  assert.equal(tileTerminal(all, "C:\\shop", [helper], helper).terminal, 1);
  assert.equal(tileTerminal(all, "C:\\shop", [helper], other).terminal, 2);
  assert.deepEqual(withOtherTile([helper], all, "C:\\shop").map((t) => t.key), ["coder", ":other"]);
  assert.deepEqual(withOtherTile([helper, other], all, "C:\\shop").length, 2);
  assert.deepEqual(withOtherTile([helper], [term()], "C:\\shop").length, 1);
});

test("a late list does not bring an ended terminal back", () => {
  const all = {};
  const ended = new Set();
  assert.equal(takeTerminal(all, ended, term({ state: "ended" }), 1), "ended");
  assert.equal(takeTerminal(all, ended, term(), 2, true), "ignored");
  assert.equal(takeTerminal(all, ended, term(), 3), "ignored");
  assert.deepEqual(all, {});
  // The next round of the same task has its own terminal.
  assert.equal(takeTerminal(all, ended, term({ terminal: 8 }), 4), "new");
});

test("a list after an event neither makes a second terminal nor replaces the state", () => {
  const all = {};
  const ended = new Set();
  assert.equal(takeTerminal(all, ended, term({ state: "counting", seconds: 10 }), 100), "new");
  assert.equal(takeTerminal(all, ended, term(), 200, true), "ignored");
  assert.equal(all[7].state, "counting");
  assert.equal(all[7].at, 100);
  assert.equal(takeTerminal(all, ended, term({ state: "held" }), 300), "changed");
  assert.equal(all[7].state, "held");
  assert.equal(Object.keys(all).length, 1);
});
