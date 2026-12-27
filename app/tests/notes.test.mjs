import { test } from "node:test";
import assert from "node:assert/strict";
import { setReader } from "../src/lib/i18n.ts";
import { alongLine, excerpt, noteIssue, usedChars } from "../src/lib/notes.ts";

const note = (id, length) => ({ id, text: "a".repeat(length) });

test("the limits of one note and of all notes", () => {
  assert.equal(noteIssue("a".repeat(1000), []), null);
  assert.match(noteIssue("a".repeat(1001), []), /1,001/);
  assert.equal(noteIssue(`  ${"a".repeat(1000)}\n`, []), null);
  assert.equal(noteIssue("\u{1F600}".repeat(1000), []), null);
  const full = [note(1, 1000), note(2, 1000), note(3, 1000), note(4, 990)];
  assert.equal(usedChars(full), 3990);
  assert.equal(noteIssue("a".repeat(10), full), null);
  assert.match(noteIssue("a".repeat(11), full), /4,001/);
  // An edit replaces its own note.
  assert.equal(noteIssue("a".repeat(1000), full, 4), null);
});

test("a long note is cut for a line", () => {
  assert.equal(excerpt("short"), "short");
  assert.equal(excerpt("a".repeat(121)), `${"a".repeat(120)}…`);
});

test("the line under the message box", () => {
  setReader(() => "en");
  assert.equal(alongLine(0, 0, "new"), "");
  assert.equal(alongLine(2, 3, "new"), "takes 2 earlier tasks and 3 notes along, /new for a new topic");
  assert.equal(alongLine(1, 0, "new"), "takes 1 earlier task along, /new for a new topic");
  assert.equal(alongLine(0, 1, "new"), "takes 1 note along");
  setReader(() => "id");
  assert.equal(alongLine(2, 3, "baru"), "membawa 2 tugas sebelumnya dan 3 catatan, /baru untuk topik baru");
  assert.equal(alongLine(0, 3, "baru"), "membawa 3 catatan");
  setReader(() => "en");
});
