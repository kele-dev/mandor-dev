import { test } from "node:test";
import assert from "node:assert/strict";
import { splitKeys, splitPrograms } from "../src/lib/used.ts";

const team = (...agents) => ({ main: agents[0], helpers: agents.slice(1) });
const a = (cli, auth, provider) => ({ cli, auth, provider });
const w = (cli, installed, experimental = false, enabled = true) => ({ cli, installed, experimental, enabled });
const k = (name, used_by, more = {}) => ({ var: name, used_by, in_env: false, stored: false, ...more });
const KEYS = [k("ANTHROPIC_API_KEY", ["Claude Code", "OpenCode"]), k("CODEX_API_KEY", ["Codex"]), k("GEMINI_API_KEY", ["OpenCode"])];

test("programs of a team and those on this computer come first", () => {
  const all = [w("claude", true), w("codex", false), w("agy", false), w("omp", true, true, false)];
  const { first, rest } = splitPrograms(all, [team(a("claude", "subscription"), a("codex", "api_key"))]);
  assert.deepEqual([first.map((x) => x.cli), rest.map((x) => x.cli)], [["claude", "codex"], ["agy", "omp"]]);
  assert.equal(splitPrograms([w("codex", false), w("agy", false)], []).rest.length, 0);
});

test("a key comes first when it is there or an agent needs it", () => {
  const names = (s) => [s.first.map((x) => x.var), s.rest.map((x) => x.var)];
  const teams = [team(a("claude", "subscription"), a("codex", "api_key"))];
  assert.deepEqual(names(splitKeys(KEYS, teams)), [["CODEX_API_KEY"], ["ANTHROPIC_API_KEY", "GEMINI_API_KEY"]]);
  assert.deepEqual(names(splitKeys(KEYS, teams, "claude"))[0], ["ANTHROPIC_API_KEY", "CODEX_API_KEY"]);
  assert.deepEqual(names(splitKeys([...KEYS.slice(0, 2), { ...KEYS[2], stored: true }], []))[0], ["GEMINI_API_KEY"]);
  // Without a team and a key nothing is hidden; an own provider has its own key.
  assert.equal(splitKeys(KEYS, []).rest.length, 0);
  assert.equal(splitKeys(KEYS, [team(a("claude", "subscription"), a("codex", "api_key", "gw"))]).rest.length, 0);
});
