import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { compile } from "svelte/compiler";

// An assignment used as a value reads the stored property back, and Svelte warns
// (assignment_value_stale) when that value is a state proxy. The model list is only assigned.
test("the model list is assigned, not returned, so Svelte keeps no stale assignment value", () => {
  const source = readFileSync(new URL("../src/lib/AgentTuning.svelte", import.meta.url), "utf8");
  const { js } = compile(source, { filename: "AgentTuning.svelte", generate: "client", dev: true });
  assert.equal(js.code.includes("assign(modelLists"), false);
});
