// Keys that work without a click in the message box first. Pure functions: tests/keys.test.mjs.

type Key = Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "metaKey" | "isComposing"> & { altGraph?: boolean };

/** One character of a text. The space stays with what has the focus: it presses buttons and scrolls. */
export function types(e: Key): boolean {
  if (e.isComposing || e.key === " " || [...e.key].length !== 1) return false;
  return e.altGraph || (!e.ctrlKey && !e.altKey && !e.metaKey);
}

/**
 * The message to jump to, by the tops of all of them relative to the top of what is in sight. Null when
 * there is none that way. The one that already stands at the top does not count.
 */
export function jump(tops: number[], way: "up" | "down"): number | null {
  const NEAR = 12;
  if (way === "down") {
    const i = tops.findIndex((y) => y > NEAR);
    return i < 0 ? null : i;
  }
  const above = tops.filter((y) => y < -NEAR).length;
  return above ? above - 1 : null;
}
