import assert from "node:assert/strict";
import test from "node:test";
import { draftForOpen, readyToSend, startAt } from "../src/lib/quick.ts";

const rules = { agents: ["penulis", "reviewer"], byCli: new Map([["claude", "reviewer"]]), writes: (a) => a === "penulis", readOnly: false };
const send = (text, agent = "penulis", more = {}) => readyToSend({ text, agent }, { ...rules, ...more });

test("a quick task goes to the chosen agent, or to the one that is named", () => {
  assert.deepEqual(send("  add a tax  "), { agent: "penulis", goal: "add a tax", scope: [] });
  assert.deepEqual(send("@reviewer look at it"), { agent: "reviewer", goal: "look at it", scope: [] });
  assert.deepEqual(send("@claude look at it").agent, "reviewer");
  assert.deepEqual(send('change @"src/a.js"').scope, ["src/a.js"]);
});

test("what needs a question, a command or the main agent does not go from the box", () => {
  for (const text of ["/clear", "@nobody do it", "@utama do it", "@reviewer", "", "change @src and more", "@../x fix"]) assert.ok("problem" in send(text), text);
  assert.ok("problem" in send("do it", "tester"));
  assert.ok("problem" in send("do it", "penulis", { readOnly: true }));
  assert.ok(!("problem" in send("look", "reviewer", { readOnly: true })));
});

test("it starts where the last one went, and else where one worked last", () => {
  const f = (path, last) => ({ path, name: path, agents: ["penulis", "reviewer"], last });
  const state = { lang: "id", folders: [f("a", "reviewer"), f("b", null)] };
  assert.deepEqual(startAt(state, null), { folder: "a", agent: "reviewer" });
  assert.deepEqual(startAt(state, { folder: "b", agent: "reviewer" }), { folder: "b", agent: "reviewer" });
  assert.deepEqual(startAt(state, { folder: "b", agent: "gone" }), { folder: "b", agent: "penulis" });
  assert.deepEqual(startAt(state, { folder: "gone", agent: "penulis" }), { folder: "a", agent: "reviewer" });
  assert.equal(startAt({ lang: "id", folders: [] }, null), null);
});

test("handing a quick task to the main window replaces conflicting drafts instead of concatenating", () => {
  assert.deepEqual(draftForOpen("", { agent: "coder", text: "fix bug" }), { draft: "@coder fix bug", displaced: null });
  assert.deepEqual(draftForOpen(undefined, { agent: "coder", text: "@reviewer check" }), { draft: "@reviewer check", displaced: null });
  assert.deepEqual(draftForOpen(undefined, { agent: "coder", text: "/diff" }), { draft: "/diff", displaced: null });
  assert.deepEqual(draftForOpen("@other old task", { agent: "coder", text: "fix bug" }), { draft: "@coder fix bug", displaced: "@other old task" });
  assert.deepEqual(draftForOpen("/clear", { agent: "coder", text: "fix bug" }), { draft: "@coder fix bug", displaced: "/clear" });
  assert.deepEqual(draftForOpen("plain draft", { agent: "coder", text: "/diff" }), { draft: "/diff", displaced: "plain draft" });
  assert.deepEqual(draftForOpen("@other old", { agent: "coder", text: "   " }), { draft: "@other old", displaced: null });
  assert.deepEqual(draftForOpen("@coder fix bug", { agent: "coder", text: "fix bug" }), { draft: "@coder fix bug", displaced: null });
});
