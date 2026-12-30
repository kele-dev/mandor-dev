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

function rank(f: Changed): number {
  if (!f.in_scope) return 0;
  if (isLockfile(f.path)) return 5;
  // A test that lost lines may have been made to pass.
  if (isTest(f.path)) return f.deletions ? 1 : 3;
  return DOCS.test(f.path) ? 4 : 2;
}

/** The place of each path; files of one kind keep the order they had. */
export function readingOrder(files: Changed[]): Map<string, number> {
  const list = files.map((f, i) => ({ path: f.path, rank: rank(f), i }));
  list.sort((a, b) => a.rank - b.rank || a.i - b.i);
  return new Map(list.map((f, i) => [f.path, i]));
}
