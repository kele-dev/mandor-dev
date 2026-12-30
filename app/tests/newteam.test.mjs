import { test } from "node:test";
import assert from "node:assert/strict";
import { NOBODY, choose, keyOf, optionsFor, pickedOf, suggested, teamOf, withLogin } from "../src/lib/newteam.ts";

const c = (cli, auth, in_terminal = false) => ({ cli, auth, in_terminal });
const CHOICES = {
  main: [c("claude", "api_key"), c("claude", "subscription"), c("codex", "api_key"), c("codex", "subscription")],
  writer: [c("claude", "api_key"), c("codex", "api_key"), c("codex", "subscription"), c("codex", "subscription", true)],
  checker: [c("claude", "api_key"), c("codex", "api_key"), c("codex", "subscription"), c("codex", "subscription", true), c("agy", "subscription")],
};
const detection = (clis) => ({
  report: { workers: Object.keys(clis).map((cli) => ({ cli, installed: true })) },
  clis: Object.entries(clis).map(([cli, x]) => ({ cli, version: null, saved_login: x.login ?? null, modes: [{ auth: "api_key", usable: !!x.key, text: "" }, { auth: "subscription", usable: !!x.sub, text: "" }] })),
});
const three = { main: c("claude", "subscription"), writer: c("codex", "subscription", true), checker: c("codex", "api_key") };
const template = (picked, extra) => ({ id: "x", name: "", description: "", team: { ...teamOf(picked), ...extra } });

test("three choices make a team and are read back from it", () => {
  const team = teamOf(three, ["Claude Code + Codex"]);
  assert.equal(team.name, "Claude Code + Codex 2");
  assert.deepEqual(team.helpers.map((h) => [h.role, h.in_terminal ?? false]), [["coder", true], ["reviewer", false]]);
  assert.deepEqual(pickedOf(team), three);
  assert.equal(pickedOf({ ...team, helpers: [...team.helpers, team.helpers[1]] }), null);
  assert.equal(pickedOf({ ...team, helpers: [{ ...team.helpers[0], role: "tester" }] }), null);
  assert.equal(pickedOf({ ...team, main: { ...team.main, model: "m" } }), null);
});

test("who can start now comes first, and somebody stays", () => {
  const d = detection({ claude: { login: true }, codex: { key: true } });
  const writer = optionsFor("writer", three, CHOICES, d);
  assert.deepEqual(writer[0].value, NOBODY);
  assert.deepEqual(writer[1].options.map((o) => o.value), ["codex api_key"]);
  assert.equal(writer[2].options.length, 3);
  const alone = choose(three, "writer", NOBODY, CHOICES);
  assert.equal(alone.writer, null);
  assert.ok(!optionsFor("checker", alone, CHOICES, d).some((o) => o.value === NOBODY));
  assert.ok(!optionsFor("main", three, CHOICES, d).some((o) => o.value === NOBODY));
  assert.equal(keyOf(choose(three, "checker", "agy subscription", CHOICES).checker), "agy subscription");
});

test("only a login that Rust offers can be chosen", () => {
  assert.deepEqual(choose(three, "writer", "claude subscription", CHOICES), three);
});

test("the start is an example of these three, or keys alone when only keys are there", () => {
  const examples = [template(three), template({ ...three, writer: null }), template(three, { helpers: [{ role: "tester", cli: "codex", auth: "api_key", model: null }] })];
  assert.deepEqual(suggested(examples, CHOICES, detection({ claude: { login: true }, codex: { login: true, key: true, sub: true } })), three);
  const keys = suggested(examples, CHOICES, detection({ claude: { login: false, key: true }, codex: { login: false, key: true } }));
  assert.deepEqual([keyOf(keys.main), keyOf(keys.writer), keyOf(keys.checker)], ["claude api_key", "codex api_key", "codex api_key"]);
  assert.equal(suggested([], { main: [], writer: [], checker: [] }, null), null);
});

test("a helper takes the login that was pressed for it", () => {
  assert.equal(keyOf(withLogin({ ...three, writer: null }, 0, "subscription").checker), "codex subscription");
  assert.equal(keyOf(withLogin(three, 1, "subscription").checker), "codex subscription");
});
