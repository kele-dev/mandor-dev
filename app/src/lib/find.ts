// Finding words in a text, as Ctrl+F does. Pure functions: tests/find.test.mjs.

/** Fewer letters are in every task. */
export const FIND_MIN = 2;

/** Where `words` stand in a text, whatever their case. */
export function places(text: string, words: string): { from: number; to: number }[] {
  const q = words.trim();
  if (q.length < FIND_MIN) return [];
  const escaped = q.replace(/[.*+?^${}()|[\]\\/-]/g, "\\$&").replace(/\s+/g, "\\s+");
  return [...text.matchAll(new RegExp(escaped, "gi"))].map((m) => ({ from: m.index, to: m.index + m[0].length }));
}

export const holds = (text: string, words: string): boolean => places(text, words).length > 0;
