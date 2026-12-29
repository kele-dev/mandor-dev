import { test } from "node:test";
import assert from "node:assert/strict";
import {
  appendStep,
  clampSizes,
  idleTiles,
  isActivePhase,
  linesOf,
  loginNeeded,
  moveDivider,
  openTiles,
  recentTasks,
  shownTiles,
  tileIsActive,
  tileLines,
  tileState,
  tilesOf,
  workerColumns,
} from "../src/lib/tiles.ts";
import { setReader } from "../src/lib/i18n.ts";
import { terminalAuth } from "../src/lib/api.ts";

// The expected texts are the Indonesian ones.
setReader(() => "id");

const helper = (role, cli) => ({ role, cli, auth: "subscription", model: null });
const win = (agent, kind = "edit") => ({ origin: "app", agent, cli: "codex", kind });
const mcp = (cli, kind) => ({ origin: "mcp", agent: cli, cli, kind });
const keys = (tiles) => tiles.map((t) => t.key);

const TEAM = [helper("coder", "codex"), helper("reviewer", "claude"), helper("tester", "codex")];
const NAMES = ["penulis", "reviewer", "penguji"];

test("a task from the window goes to its agent, else to Pekerja lain", () => {
  const [a, b] = [win("reviewer"), win("penulis")];
  const tiles = tilesOf(TEAM, NAMES, [a, b]);
  assert.deepStrictEqual(keys(tiles), ["penulis", "reviewer", "penguji"]);
  assert.deepStrictEqual(tiles[0].tasks, [b]);
  assert.deepStrictEqual(tiles[1].tasks, [a]);

  // The agent is no longer in the Tim.
  const gone = win("peneliti");
  const more = tilesOf(TEAM, NAMES, [gone]);
  assert.deepStrictEqual(keys(more), ["penulis", "reviewer", "penguji", ":other"]);
  assert.deepStrictEqual(more[3].tasks, [gone]);
});

test("a task from MCP: the fitting role, else the first helper of the CLI, else Pekerja lain", () => {
  const fits = mcp("codex", "test");
  const only = mcp("codex", "research");
  const none = mcp("omp", "edit");
  const tiles = tilesOf(TEAM, NAMES, [fits, only, none]);
  assert.deepStrictEqual(tiles[2].tasks, [fits]);
  assert.deepStrictEqual(tiles[0].tasks, [only]);
  assert.deepStrictEqual(tiles[3].tasks, [none]);
  const explore = mcp("claude", "explore");
  const two = [helper("reviewer", "claude"), helper("researcher", "claude")];
  assert.deepStrictEqual(tilesOf(two, ["reviewer", "peneliti"], [explore])[1].tasks, [explore]);
});

test("a task from MCP that names a team agent goes to its tile, also when a CLI repeats", () => {
  const pair = [helper("reviewer", "codex"), helper("reviewer", "codex")];
  const names = ["reviewer", "reviewer2"];
  const task = { origin: "mcp", agent: "reviewer2", cli: "codex", kind: "review" };
  const tiles = tilesOf(pair, names, [task]);
  assert.deepStrictEqual(tiles[0].tasks, []);
  assert.deepStrictEqual(tiles[1].tasks, [task]);
});

test("a task from MCP that names a CLI still goes by CLI and role", () => {
  const fits = mcp("codex", "test");
  assert.deepStrictEqual(tilesOf(TEAM, NAMES, [fits])[2].tasks, [fits]);
});

test("one tile per helper; other workers only when a task fits none", () => {
  assert.deepStrictEqual(keys(tilesOf([], [], [])), [":add"]);
  assert.deepStrictEqual(keys(tilesOf(TEAM.slice(0, 1), NAMES, [])), ["penulis"]);
  assert.deepStrictEqual(keys(tilesOf(TEAM.slice(0, 2), NAMES, [])), ["penulis", "reviewer"]);
  assert.deepStrictEqual(keys(tilesOf(TEAM, NAMES, [])), NAMES);
  const lost = tilesOf(TEAM, NAMES, [win("gone")]);
  assert.deepStrictEqual(keys(lost), [...NAMES, ":other"]);
});

test("active workers open their tile, idle ones collapse to the strip unless pinned", () => {
  assert.equal(isActivePhase("queued"), true);
  assert.equal(isActivePhase("running"), true);
  assert.equal(isActivePhase("done"), false);
  const tiles = tilesOf(TEAM, NAMES, [win("penulis"), win("reviewer")]);
  const list = tiles.map((tile) => ({ ...tile, tasks: tile.tasks.map((task) => ({ ...task, phase: tile.key === "penulis" ? "running" : "done" })) }));
  assert.equal(tileIsActive(list[0], (task) => isActivePhase(task.phase)), true);
  assert.equal(tileIsActive(list[1], (task) => isActivePhase(task.phase)), false);
  assert.deepStrictEqual(openTiles(list, (task) => isActivePhase(task.phase), new Set()).map((x) => x.key), ["penulis"]);
  assert.deepStrictEqual(idleTiles(list, (task) => isActivePhase(task.phase), new Set()).map((x) => x.key), ["reviewer", "penguji"]);
  assert.deepStrictEqual(openTiles(list, (task) => isActivePhase(task.phase), new Set(["penguji"])).map((x) => x.key), ["penulis", "penguji"]);
  assert.deepStrictEqual(idleTiles(list, (task) => isActivePhase(task.phase), new Set(["penguji"])).map((x) => x.key), ["reviewer"]);
});

test("worker grid columns follow the number of open tiles and available width", () => {
  assert.equal(workerColumns(0, 1000), 0);
  assert.equal(workerColumns(1, 1000), 1);
  assert.equal(workerColumns(2, 1000), 1);
  assert.equal(workerColumns(3, 1000), 2);
  assert.equal(workerColumns(4, 1000), 2);
  assert.equal(workerColumns(3, 420), 1);
  assert.equal(workerColumns(4, 420), 1);
});

test("the newest five tasks, and a running one stays", () => {
  const t = (n, phase) => ({ n, phase });
  const list = [t(1, "running"), ...[2, 3, 4, 5, 6, 7].map((n) => t(n, "queued"))];
  assert.deepStrictEqual(recentTasks(list).map((x) => x.n), [1, 4, 5, 6, 7]);
  assert.deepStrictEqual(recentTasks(list.slice(1)).map((x) => x.n), [3, 4, 5, 6, 7]);
});

const call = (name, detail, call_id, diff) => ({ type: "tool_call", name, detail, call_id, diff });
const result = (ok, call_id, text, lines) => ({
  type: "tool_result",
  ok,
  call_id,
  output: text === undefined ? undefined : { text, lines: lines ?? text.split("\n").length },
});
const piece = (text, part_of) => ({ type: "message", text, part_of });
const fed = (events) => events.reduce(appendStep, []);
const texts = (steps, ...rest) => linesOf(steps, ...rest).map((l) => l.text);
const drawn = (steps) => linesOf(steps).map((l) => [l.kind, l.text]);

test("the lines of every event", () => {
  assert.deepStrictEqual(
    drawn([
      { type: "started", session_id: null, model: "m" },
      { type: "reasoning", text: "pikir" },
      { type: "message", text: "satu\ndua\n<mandor-result>{}</mandor-result>" },
      call("Edit", "a.rs", "1", "-lama\n+baru"),
      { type: "file_change", path: "b.rs", change: "modified", diff: "+x" },
      { type: "usage", usage: {}, cumulative: true },
      { type: "model_usage", models: [] },
      { type: "other", raw_type: "x" },
      { type: "approval_request", approval_id: "a", kind: "command", command: "rm x", cwd: null, reason: null },
      { type: "approval_resolved", approval_id: "a", decision: "decline" },
      { type: "next_run", number: 2, worker: "codex", cli: "codex", model: null, auth: "api_key", reason: "gagal" },
      { type: "error", message: "putus" },
      { type: "steered", text: "pakai yang lama", accepted: true, message: null },
    ]),
    [
      ["reasoning", "pikir"],
      ["text", "satu"],
      ["text", "dua"],
      ["tool", "Edit a.rs"],
      ["del", "-lama"],
      ["add", "+baru"],
      ["tool", "± modified b.rs"],
      ["add", "+x"],
      ["warn", "? minta izin: rm x"],
      ["note", "? izin: ditolak"],
      ["note", "↻ Percobaan 2: codex. gagal"],
      ["bad", "! putus"],
      ["goal", "> pakai yang lama"],
    ],
  );
});

test("output: the last 12 lines of a shell, a count for other tools, and a failure", () => {
  const out = Array.from({ length: 20 }, (_, i) => `baris ${i + 1}`).join("\n");
  const shell = texts([call("Bash", "npm test", "1"), result(false, "1", out, 90)]);
  assert.deepStrictEqual([shell[0], shell[1], shell.at(-2), shell.at(-1)], ["$ npm test", "baris 9", "baris 20", "gagal"]);
  assert.equal(shell.length, 14);
  assert.deepStrictEqual(texts([call("Read", "a.rs", "1"), result(true, "1", "x", 90)]), ["Read a.rs", "90 baris"]);
});

test("parallel calls: by id in any order, and without one the oldest open call", () => {
  const calls = (a, b) => [call("shell", "a", a), call("shell", "b", b)];
  assert.deepStrictEqual(
    texts([...calls("1", "2"), result(true, "2", "dua"), result(true, "1", "satu")]),
    ["$ a", "satu", "$ b", "dua"],
  );
  assert.deepStrictEqual(texts([...calls(), result(true, undefined, "satu"), result(true, undefined, "dua")]), [
    "$ a",
    "satu",
    "$ b",
    "dua",
  ]);
  // The call of "0" was trimmed: its result takes no other call.
  assert.deepStrictEqual(texts([call("shell", "a", "1"), result(true, "0", "x"), result(true, "1", "y")]), [
    "$ a",
    "y",
    "1 baris",
  ]);
});

test("a final that repeats the last message is not drawn twice", () => {
  const final = (text, is_error = false) => ({ type: "final", text, is_error });
  assert.deepStrictEqual(texts([{ type: "message", text: "beres" }, final("beres\n")]), ["beres"]);
  assert.deepStrictEqual(texts([final("sendirian")]), ["sendirian"]);
  assert.deepStrictEqual(texts(fed([piece("be", "1"), piece("res", "1"), final("beres")])), ["beres"]);
  const around = [
    piece("satu ", "1"),
    call("tool", null, "1"),
    piece("du", "2"),
    { type: "usage", usage: {}, cumulative: true },
    piece("a", "2"),
    final("satu dua"),
  ];
  assert.deepStrictEqual(texts(fed(around)), ["satu", "tool", "dua"]);
});

test("pieces of one message make one step, also past steps that draw nothing", () => {
  const usage = { type: "usage", usage: {}, cumulative: false };
  const other = { type: "other", raw_type: "x" };
  let steps = fed([piece("sa", "1"), usage, other, piece("tu\ndu", "1")]);
  assert.deepStrictEqual(steps, [piece("satu\ndu", "1"), usage, other]);
  const key = linesOf(steps)[0].key;
  steps = appendStep(steps, piece("a", "1"));
  assert.deepStrictEqual(linesOf(steps).map((l) => l.text), ["satu", "dua"]);
  assert.equal(linesOf(steps)[0].key, key);
  // Another id, no id, or a line drawn in between: a step of its own.
  assert.equal(fed([piece("a", "1"), piece("b", "2")]).length, 2);
  assert.equal(fed([piece("a"), piece("b")]).length, 2);
  assert.equal(fed([piece("a", "1"), call("shell", "x", "c"), piece("b", "1")]).length, 3);
});

test("an error final that repeats the last error is not drawn twice", () => {
  const long = "x".repeat(300);
  const failed = (message, text) => [{ type: "error", message }, { type: "final", text, is_error: true }];
  assert.deepStrictEqual(texts(failed("putus", "putus\n")), ["! putus"]);
  assert.deepStrictEqual(texts(failed(`${long.slice(0, 200)}...`, long)), [`! ${long.slice(0, 200)}...`]);
  assert.deepStrictEqual(texts(failed("putus", "putus karena kuota")), ["! putus", "putus karena kuota"]);
});

test("at most 500 lines, and only the newest steps are read", () => {
  const steps = Array.from({ length: 1000 }, (_, i) => ({ type: "message", text: `p${i}` }));
  Object.defineProperty(steps, 0, { get: () => assert.fail("read an old step") });
  const lines = texts(steps);
  assert.equal(lines.length, 500);
  assert.deepStrictEqual([lines[0], lines.at(-1)], ["p500", "p999"]);
  assert.equal(linesOf([{ type: "message", text: "x\n".repeat(900) }]).length, 500);
});

test("a tile: goal, lines and how each task ended", () => {
  const task = (id, phase, status, steps = [], durationMs = null) => ({
    id,
    goal: `tugas ${id}`,
    phase,
    status,
    steps,
    durationMs,
  });
  const clock = (ms) => `${ms / 1000}d`;
  const tasks = [
    task("a", "done", "ok", [{ type: "message", text: "ya" }], 3000),
    task("b", "running", "running"),
    task("c", "queued", "queued"),
  ];
  assert.deepStrictEqual(
    tileLines(tasks, clock).map((l) => l.text),
    ["> tugas a", "ya", "Selesai · 3d", "> tugas b", "Menunggu keluaran pertama…", "> tugas c", "Antre, menunggu giliran…"],
  );
  assert.deepStrictEqual(
    tileLines(tasks, clock, 3).map((l) => l.text),
    ["Menunggu keluaran pertama…", "> tugas c", "Antre, menunggu giliran…"],
  );
});

test("sizes hold the minimums and add up to one", () => {
  assert.deepStrictEqual(clampSizes([1, 1], 1000, 240), [0.5, 0.5]);
  assert.deepStrictEqual(clampSizes([0.9, 0.1], 1000, 240), [0.76, 0.24]);
  // No room for every minimum, or a saved value that is no size: equal shares.
  assert.deepStrictEqual(clampSizes([0.8, 0.2], 200, 120), [0.5, 0.5]);
  assert.deepStrictEqual(clampSizes([Number.NaN, 1], 1000, 120), [0.5, 0.5]);
  assert.deepStrictEqual(moveDivider([0.5, 0.25, 0.25], 0, 1, 1000, 120), [0.63, 0.12, 0.25]);
  assert.deepStrictEqual(moveDivider([0.5, 0.5], 0, -1, 1000, 250), [0.25, 0.75]);
});

test("a long task keeps its newest steps, approvals and the user's messages", () => {
  const ask = { type: "approval_request", approval_id: "a" };
  const said = { type: "steered", text: "x" };
  let steps = [ask, said];
  for (let i = 0; i < 2198; i++) steps = appendStep(steps, result(true, `${i}`, "keluaran"));
  // A little over 2,000 waits for the next trim.
  assert.equal(steps.length, 2200);
  steps = appendStep(steps, call("Edit", "a", "z", "+x"));
  assert.equal(steps.length, 2000);
  assert.deepStrictEqual(steps.slice(0, 2), [ask, said]);
  assert.equal(steps.at(-1).call_id, "z");
});

test("steps older than the newest 300 lose output and changed lines", () => {
  let steps = [call("Edit", "a", "1", "+x"), result(true, "1", "keluaran"), { type: "file_change", path: "a", change: "added", diff: "+y" }];
  for (let i = 0; i < 300; i++) steps = appendStep(steps, { type: "message", text: "m" });
  assert.equal(steps[0].diff, undefined);
  assert.equal(steps[1].output, undefined);
  assert.equal(steps[2].diff, undefined);
  // The step is a copy without the field, and it stays the same row.
  const first = call("Edit", "a", "1", "+x");
  let aging = [first];
  const key = linesOf(aging)[0].key;
  for (let i = 0; i < 300; i++) aging = appendStep(aging, { type: "message", text: "m" });
  assert.notEqual(aging[0], first);
  assert.equal(linesOf(aging, 1000)[0].key, key);
  steps = appendStep([], result(true, "2", "baru"));
  assert.equal(steps[0].output.text, "baru");
});

test("a task from MCP by CLI and kind: debugger, security auditor and both kinds of custom role", () => {
  const custom = (writes, cli) => ({ ...helper("custom", cli), custom: { name: "Rilis", writes, procedure: "Cek" } });
  // The reviewer is first, so a task reaches a later helper only when its role fits.
  const team = [helper("reviewer", "codex"), helper("debugger", "codex"), custom(false, "codex")];
  const [edit, explore, research, review] = ["edit", "explore", "research", "review"].map((k) => mcp("codex", k));
  const tiles = tilesOf(team, ["reviewer", "debugger", "rilis"], [edit, explore, research, review]);
  assert.deepStrictEqual(tiles[0].tasks, [review]);
  assert.deepStrictEqual(tiles[1].tasks, [edit]);
  assert.deepStrictEqual(tiles[2].tasks, [explore, research]);

  const others = [helper("coder", "claude"), helper("security", "claude"), custom(true, "codex")];
  const audit = mcp("claude", "review");
  const write = mcp("codex", "edit");
  const more = tilesOf([...others, helper("planner", "codex")], ["penulis", "auditor", "rilis", "perencana"], [audit, write, mcp("codex", "explore")]);
  assert.deepStrictEqual(more[1].tasks, [audit]);
  assert.deepStrictEqual(more[2].tasks, [write]);
  assert.equal(more[3].tasks.length, 1);
});

test("open from the start: the first two helpers and those in a terminal, unless closed", () => {
  const team = [...TEAM, { ...helper("designer", "codex"), in_terminal: true }];
  const tiles = tilesOf(team, [...NAMES, "desainer"], []);
  const none = () => false;
  assert.deepStrictEqual([...shownTiles(tiles, {}, none)], ["penulis", "reviewer", "desainer"]);
  assert.deepStrictEqual([...shownTiles(tiles, { penulis: false, desainer: false, penguji: true }, none)], ["reviewer", "penguji"]);
  const terminal = (tile) => tile.key === "penulis";
  assert.ok(shownTiles(tiles, { penulis: false }, terminal).has("penulis"));
  assert.deepStrictEqual([...shownTiles(tilesOf([], [], []), {}, none)], []);
});

test("the login each CLI needs for a helper in a terminal", () => {
  assert.deepStrictEqual(["claude", "codex", "agy", "opencode", "omp"].map(terminalAuth), [null, "subscription", "subscription", "api_key", "api_key"]);
});

test("a worker's state has a word and the tone of its dot", () => {
  const all = { approval: true, running: true, queued: true, login: "needed", last: "failed" };
  assert.deepStrictEqual(tileState(all), { tone: "warn", word: "butuh izin" });
  assert.deepStrictEqual(tileState({ ...all, approval: false }), { tone: "work", word: "berjalan" });
  assert.deepStrictEqual(tileState({ queued: true, login: "needed" }), { tone: "muted", word: "antre" });
  assert.deepStrictEqual(tileState({ login: "needed", last: "ok" }), { tone: "warn", word: "belum masuk" });
  assert.deepStrictEqual(tileState({ login: "signing" }), { tone: "warn", word: "sedang masuk" });
  assert.deepStrictEqual(tileState({ last: "ok" }), { tone: "ok", word: "selesai" });
  assert.deepStrictEqual(tileState({ last: "timeout" }), { tone: "bad", word: "melewati batas waktu" });
  assert.deepStrictEqual(tileState({ last: "cancelled" }), { tone: "muted", word: "dihentikan" });
  assert.deepStrictEqual(tileState({}), { tone: "ok", word: "siap" });
});

test("only a helper whose login is known to be missing needs one", () => {
  const detection = { clis: [{ cli: "codex", saved_login: false }, { cli: "claude", saved_login: null }] };
  assert.strictEqual(loginNeeded(helper("coder", "codex"), detection), "codex");
  assert.strictEqual(loginNeeded({ ...helper("coder", "codex"), auth: "api_key" }, detection), null);
  assert.strictEqual(loginNeeded(helper("reviewer", "claude"), detection), null);
  assert.strictEqual(loginNeeded(helper("coder", "codex"), null), null);
});
