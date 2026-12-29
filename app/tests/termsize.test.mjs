import { test } from "node:test";
import assert from "node:assert/strict";
import { savedSize, stepSize, TERM_SIZE, TERM_SIZES, wheelSteps } from "../src/lib/termsize.ts";

test("only a size of the list is taken from what was saved", () => {
  assert.equal(savedSize(16), 16);
  for (const bad of [undefined, null, "16", 17, 0, 400, NaN]) assert.equal(savedSize(bad), TERM_SIZE);
});

test("a step goes to the next size and stops at the ends", () => {
  assert.equal(stepSize(16, 1), 18);
  assert.equal(stepSize(18, -1), 16);
  assert.equal(stepSize(TERM_SIZES[0], -1), TERM_SIZES[0]);
  assert.equal(stepSize(TERM_SIZES.at(-1), 1), TERM_SIZES.at(-1));
});

test("a notch of a mouse is one step, and a touchpad adds up", () => {
  assert.deepEqual(wheelSteps(0, -100), { step: 1, left: 0 });
  assert.deepEqual(wheelSteps(0, 120), { step: -1, left: 0 });
  assert.deepEqual(wheelSteps(0, -30), { step: 0, left: -30 });
  assert.deepEqual(wheelSteps(-60, -30), { step: 1, left: 0 });
  assert.deepEqual(wheelSteps(-60, 10), { step: 0, left: 10 });
});
