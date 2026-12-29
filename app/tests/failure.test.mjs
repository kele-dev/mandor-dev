import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { failure } from "../src/lib/failure.ts";

const rust = readFileSync(new URL("../../crates/mandor-core/src/error.rs", import.meta.url), "utf8");
const kinds = [...rust.matchAll(/ErrorKind::\w+ => "([a-z_]+)"/g)].map((m) => m[1]);

test("every kind of error of the engine has its own sentence and a next step", () => {
  assert.ok(kinds.length >= 27, `${kinds.length} kinds`);
  // The card of the changes has the buttons for these; a limit comes back by itself.
  const elsewhere = ["accept_failed", "accept_broken", "out_of_scope", "limit_reached"];
  const unknown = failure("something_newer").text;
  const said = new Set();
  for (const kind of kinds) {
    const f = failure(kind);
    assert.notEqual(f.text, unknown, `${kind} has no sentence`);
    assert.ok(!said.has(f.text), `${kind} says the same as another`);
    said.add(f.text);
    assert.ok(f.page || f.retry || elsewhere.includes(kind), `${kind} leaves one without a step`);
  }
  assert.ok(failure("something_newer").own && failure("something_newer").retry);
});
