// What Ctrl+K finds: the order of the places for what is typed.
// Pure functions: tests/palette.test.mjs.

export interface Place {
  label: string;
  /** Shown beside it, and found too, but after the labels. */
  hint?: string;
  /** Found, not shown: the name in the other language, an agent, a folder. */
  words?: string;
  /** Among the first ones, while nothing is typed. */
  start?: boolean;
}

/** 0 for the start of the label, 1 for the start of a word in it, 2 inside a word, 3 only elsewhere, null when missing. */
function rankOf(place: Place, word: string): number | null {
  const label = place.label.toLowerCase();
  const at = label.indexOf(word);
  if (at === 0) return 0;
  if (at > 0) {
    // Any later place counts: "tes" starts a word in "attest tes".
    for (let i = at; i >= 0; i = label.indexOf(word, i + 1)) if (!/[\p{L}\p{N}]/u.test(label[i - 1]!)) return 1;
    return 2;
  }
  return `${place.hint ?? ""} ${place.words ?? ""}`.toLowerCase().includes(word) ? 3 : null;
}

/** The places that hold every typed word, best first; the given order decides between equals. */
export function findPlaces<T extends Place>(places: T[], typed: string, limit = 50): T[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return places.filter((p) => p.start).slice(0, limit);
  const found: { place: T; rank: number }[] = [];
  for (const place of places) {
    let rank = 0;
    for (const word of words) {
      const r = rankOf(place, word);
      if (r === null) {
        rank = -1;
        break;
      }
      rank += r;
    }
    if (rank >= 0) found.push({ place, rank });
  }
  // sort() keeps the order of equals.
  return found.sort((a, b) => a.rank - b.rank).slice(0, limit).map((f) => f.place);
}

/** A line of an answer without its Markdown signs. */
export function plainLine(line: string): string {
  return line
    .replace(/^\s*(?:#{1,6}|[-*+>]|\d+[.)])\s+/, "")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/\*\*|`/g, "")
    .trim();
}
