import { test } from "node:test";
import assert from "node:assert/strict";
import { MAX_TERMINALS, terminalAgents, terminalColumns, terminalNames } from "../src/lib/terminals.ts";
import { setReader } from "../src/lib/i18n.ts";

const spec = (cli, extra = {}) => ({ cli, auth: "subscription", model: null, ...extra });
const helper = (role, cli, extra = {}) => ({ role, ...spec(cli, extra) });

const TEAM = {
  schema: "1",
  id: "team",
  name: "Tim",
  main: spec("claude"),
  helpers: [
    helper("reviewer", "codex"),
    helper("researcher", "opencode"),
    helper("tester", "codex", { provider: "acme" }),
    helper("designer", "codex"),
  ],
};

test("the list has the main agent first, then the helpers with a mention that use Claude Code or Codex without a provider", () => {
  assert.equal(MAX_TERMINALS, 4);
  const mentions = ["reviewer", "peneliti", "penguji"];
  assert.deepStrictEqual(terminalAgents(TEAM, mentions), [
    { agent: "utama", cli: "claude" },
    { agent: "reviewer", cli: "codex" },
  ]);
});

test("no team gives no terminals", () => {
  assert.deepStrictEqual(terminalAgents(null, []), []);
});

test("names: the main agent is @main and a repeated agent gets its number", () => {
  setReader(() => "en");
  assert.deepStrictEqual(terminalNames(["utama", "reviewer", "utama"]), ["@main", "@reviewer", "@main 2"]);
  setReader(() => "id");
  assert.deepStrictEqual(terminalNames(["utama", "reviewer", "utama"]), ["@utama", "@reviewer", "@utama 2"]);
  setReader(() => "en");
});

test("columns: two only from two terminals and a width of 760", () => {
  assert.equal(terminalColumns(1, 1000), 1);
  assert.equal(terminalColumns(2, 759), 1);
  assert.equal(terminalColumns(2, 760), 2);
});
