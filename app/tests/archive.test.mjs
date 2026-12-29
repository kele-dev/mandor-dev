import { test } from "node:test";
import assert from "node:assert/strict";
import { ARCHIVE_AFTER, isArchived, savedDays, savedPicks } from "../src/lib/archive.ts";

const DAY = 86_400_000;
const now = 1_000 * DAY;
const task = (age, finished = true) => ({ id: "a", created: now - age * DAY, finished });

test("a finished task is archived once it is older than the days", () => {
  assert.equal(isArchived(task(8), {}, 7, now), true);
  assert.equal(isArchived(task(7), {}, 7, now), false);
  assert.equal(isArchived(task(6), {}, 7, now), false);
  assert.equal(isArchived(task(400), {}, 0, now), false);
});

test("a task that is not finished is never archived, also not by hand", () => {
  assert.equal(isArchived(task(400, false), {}, 1, now), false);
  assert.equal(isArchived(task(400, false), { a: true }, 1, now), false);
});

test("a failure nobody has seen is not taken by the days, only by hand", () => {
  const unread = { ...task(400), unread: true };
  assert.equal(isArchived(unread, {}, 1, now), false);
  assert.equal(isArchived({ ...unread, unread: false }, {}, 1, now), true);
  assert.equal(isArchived(unread, { a: true }, 1, now), true);
});

test("what the user did by hand wins over the days", () => {
  assert.equal(isArchived(task(0), { a: true }, 0, now), true);
  assert.equal(isArchived(task(400), { a: false }, 1, now), false);
  assert.equal(isArchived({ ...task(0), id: "constructor" }, {}, 0, now), false);
});

test("what was saved is taken only when it makes sense", () => {
  assert.equal(savedDays(3), 3);
  assert.equal(savedDays(0), 0);
  for (const bad of [undefined, null, "3", 2, -1]) assert.equal(savedDays(bad), ARCHIVE_AFTER);
  assert.deepEqual(savedPicks({ a: true, b: false, gone: true, c: 1 }, new Set(["a", "b", "c"])), { a: true, b: false });
  for (const bad of [null, undefined, 1, "x"]) assert.deepEqual(savedPicks(bad, new Set(["a"])), {});
});
