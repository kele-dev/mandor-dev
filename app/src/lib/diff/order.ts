// In which order the files of a diff are read: first what may be wrong, then the code, last what follows
// from it. Pure functions: tests/order.test.mjs.
import { isLockfile } from "./lockfiles.ts";

const TEST = /(^|\/)(tests?|specs?|__tests__|e2e)\/|[._-](test|spec)s?\.\w+$|(^|\/)test_[^/]+$/i;
const DOCS = /(^|\/)docs?\/|\.(md|mdx|rst|adoc|txt)$/i;

export const isTest = (path: string): boolean => TEST.test(path);

interface Changed {
  path: string;
  in_scope: boolean;
  deletions: number | null;
}

/** How soon a file is read; one number for each kind. */
export function rankOf(f: Changed): number {
  if (!f.in_scope) return 0;
  if (isLockfile(f.path)) return 5;
  // A test that lost lines may have been made to pass.
  if (isTest(f.path)) return f.deletions ? 1 : 3;
  return DOCS.test(f.path) ? 4 : 2;
}

/**
 * The place of each path; files of one kind keep the order they had. Of those that hold the same change
 * (`groups`, by path) the ones that differ by themselves come first, then each group in one piece.
 */
export function readingOrder(files: Changed[], groups?: Map<string, number | null>): Map<string, number> {
  const list = files.map((f, i) => ({ path: f.path, rank: rankOf(f), group: groups?.get(f.path) ?? -1, i }));
  list.sort((a, b) => a.rank - b.rank || a.group - b.group || a.i - b.i);
  return new Map(list.map((f, i) => [f.path, i]));
}
