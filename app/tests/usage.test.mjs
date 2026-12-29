import { test } from "node:test";
import assert from "node:assert/strict";
import { setReader } from "../src/lib/i18n.ts";
import { addTokens, buckets, nearlyFull, windowName } from "../src/lib/usage.ts";

setReader(() => "en");

test("addTokens keeps unknown separate from zero", () => {
  assert.equal(addTokens(null, null), null);
  assert.equal(addTokens(null, 5), 5);
  assert.equal(addTokens(5, null), 5);
  assert.equal(addTokens(3, 4), 7);
  assert.equal(addTokens(0, 0), 0);
});

const day = (d, runs, total, clis = []) => ({ day: d, runs, total_tokens: total, clis });

test("daily buckets include empty days and keep unknown tokens unknown", () => {
  const { size, list } = buckets({
    until: "2026-01-03",
    since: "2026-01-01",
    days: [
      day("2026-01-01", 2, 100, [
        { cli: "codex", total_tokens: 40 },
        { cli: "claude", total_tokens: null },
      ]),
      day("2026-01-02", 1, null, [{ cli: "codex", total_tokens: null }]),
      // The clock was ahead when recorded: it belongs to the last column.
      day("2026-01-04", 1, 7, [{ cli: "codex", total_tokens: 7 }]),
    ],
  });
  assert.equal(size, 1);
  assert.deepEqual(list.map((b) => [b.from, b.to]), [
    ["2026-01-01", "2026-01-01"],
    ["2026-01-02", "2026-01-02"],
    ["2026-01-03", "2026-01-03"],
  ]);
  assert.deepEqual(list[0], { from: "2026-01-01", to: "2026-01-01", runs: 2, total: 100, clis: { codex: 40 } });
  assert.equal(list[1].total, null);
  assert.equal(list[2].runs, 1);
  assert.equal(list[2].total, 7);
  assert.equal(list[2].clis.codex, 7);
});

test("weekly and 28-day buckets group days back from until", () => {
  const weekly = buckets({ until: "2026-03-10", since: "2026-01-01", days: [] });
  assert.equal(weekly.size, 7);
  assert.equal(weekly.list.length, 10);
  assert.equal(weekly.list[0].from, "2026-01-01");
  assert.equal(weekly.list[0].to, "2026-01-06");
  assert.deepEqual(weekly.list.at(-1), {
    from: "2026-03-04",
    to: "2026-03-10",
    runs: 0,
    total: null,
    clis: {},
  });

  const monthly = buckets({ until: "2026-01-01", since: "2024-01-01", days: [] });
  assert.equal(monthly.size, 28);
  assert.equal(monthly.list[0].from, "2024-01-01");
  assert.equal(monthly.list.at(-1).to, "2026-01-01");
});

test("a report without days or since still has one usable column", () => {
  const { size, list } = buckets({ until: "2026-01-03", since: null, days: [] });
  assert.equal(size, 1);
  assert.deepEqual(list, [{ from: "2026-01-03", to: "2026-01-03", runs: 0, total: null, clis: {} }]);
});

test("the windows of a plan have the names one knows", () => {
  assert.equal(windowName(300), "5 hours");
  assert.equal(windowName(10080), "1 week");
  assert.equal(windowName(43200), "30 days");
  assert.equal(windowName(null), "Now");
});

test("only a window that is above 80 percent and still runs is worth a word", () => {
  const w = (used_percent, resets_unix = null) => ({ used_percent, minutes: 300, resets_unix });
  assert.equal(nearlyFull([w(80), w(12)], 0), null);
  assert.equal(nearlyFull([w(81), w(95)], 0).used_percent, 95);
  // It has started again since Codex said so.
  assert.equal(nearlyFull([w(99, 10)], 11_000), null);
  assert.equal(nearlyFull([w(99, 12)], 11_000).used_percent, 99);
});
