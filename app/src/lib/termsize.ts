// The size of the letters in the terminals, in px, and of everything in the window, in percent.
// Pure functions: tests/termsize.test.mjs.
export const TERM_SIZES = [10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24] as const;
export const TERM_SIZE = 13;

/** A saved size, or the usual one when it is not one of the list. */
export function savedSize(saved: unknown): number {
  return TERM_SIZES.find((size) => size === saved) ?? TERM_SIZE;
}

/** The next larger (1) or smaller (-1) size; the same one at the end of the list. */
export function stepSize(size: number, step: 1 | -1): number {
  return TERM_SIZES[(TERM_SIZES as readonly number[]).indexOf(savedSize(size)) + step] ?? size;
}

/**
 * Adds up the turns of a wheel: a mouse gives about 100 a notch, a touchpad many small ones. Gives
 * the steps that are full and what is left of the turn. Turning up makes larger.
 */
export function wheelSteps(left: number, delta: number, notch = 80): { step: 1 | -1 | 0; left: number } {
  // The other way starts again.
  const sum = Math.sign(left) === -Math.sign(delta) ? delta : left + delta;
  if (Math.abs(sum) < notch) return { step: 0, left: sum };
  return { step: sum < 0 ? 1 : -1, left: 0 };
}

export const WINDOW_SIZES = [90, 100, 110, 125] as const;
export const WINDOW_SIZE = 100;

/** A saved size of the window, or the usual one when it is not one of the list. */
export function savedWindowSize(saved: unknown): number {
  return WINDOW_SIZES.find((size) => size === saved) ?? WINDOW_SIZE;
}

/** The size after a key held with Ctrl: + and - as in a browser, 0 for the usual one. Null for another key. */
export function keySize(size: number, key: string): number | null {
  if (key === "0") return WINDOW_SIZE;
  const step = key === "+" || key === "=" ? 1 : key === "-" || key === "_" ? -1 : 0;
  if (!step) return null;
  return WINDOW_SIZES[(WINDOW_SIZES as readonly number[]).indexOf(savedWindowSize(size)) + step] ?? size;
}
