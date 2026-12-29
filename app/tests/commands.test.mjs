// What "/" lists.
import assert from "node:assert/strict";
import test from "node:test";
import { commands } from "../src/lib/commands.ts";
import { commandId } from "../src/lib/recipient.ts";

test("/ alone shows what is used often, undo and clear first; the others are still there", () => {
  const often = commands().filter((c) => c.often).map((c) => c.id);
  assert.deepEqual(often, ["undo", "clear", "new", "diff", "notes", "use", "tasks", "cancel", "help"]);
  // Every command that works when typed is found by its first letters and with Ctrl+K.
  for (const id of ["limit", "budget", "rounds", "mode", "workers", "team", "config", "check", "setup", "picture", "permissions", "usage"]) {
    assert.ok(commands().some((c) => c.id === id && commandId(c.name) === id), id);
  }
  // One line each at the usual width.
  for (const c of commands().filter((c) => c.often)) assert.ok(c.help.length <= 70, c.help);
});
