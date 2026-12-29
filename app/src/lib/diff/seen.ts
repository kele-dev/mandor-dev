// Which files of a diff have been looked at. A mark belongs to what the file's change was: when a later
// version changes that file in another way, it is gone. Pure functions: tests/seen.test.mjs.

/** Per folder, each file with the print of the change that was looked at; the newest marks last. */
export type Seen = Record<string, Record<string, string>>;

/** Marks kept per folder. */
const KEEP = 500;

/** A short print of a file's change (FNV-1a over two halves, so that two changes do not share one). */
export function printOf(f: { prevName?: string; type: string; deletionLines: string[]; additionLines: string[] }): string {
  const text = JSON.stringify([f.prevName ?? "", f.type, f.deletionLines, f.additionLines]);
  let a = 0x811c9dc5;
  let b = 0x01000193;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    a = Math.imul(a ^ c, 0x01000193);
    b = Math.imul(b ^ (c + i), 0x85ebca6b);
  }
  return `${(a >>> 0).toString(36)}-${(b >>> 0).toString(36)}-${text.length.toString(36)}`;
}

/** The marks of a folder with one more, or without the one of this file. */
export function marked(seen: Record<string, string> | undefined, path: string, print: string | null): Record<string, string> {
  const rest = Object.entries(seen ?? {}).filter(([p]) => p !== path);
  if (print) rest.push([path, print]);
  return Object.fromEntries(rest.slice(-KEEP));
}

/** What was saved, without what is no mark. */
export function savedSeen(saved: unknown): Seen {
  if (!saved || typeof saved !== "object" || Array.isArray(saved)) return {};
  return Object.fromEntries(
    Object.entries(saved).flatMap(([folder, files]) => {
      if (!files || typeof files !== "object") return [];
      const good = Object.entries(files).filter((e): e is [string, string] => typeof e[1] === "string");
      return good.length ? [[folder, Object.fromEntries(good.slice(-KEEP))]] : [];
    }),
  );
}
