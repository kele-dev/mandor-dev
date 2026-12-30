// Which files of a patch hold the same change, so that it is read once. Pure functions: tests/same.test.mjs.

/** From this many files on, one stands for the others. */
export const MANY = 3;

/**
 * What a file's part of a patch changes: the removed and added lines to the letter, in their order, with a
 * mark where other lines stand between them. Null when there is more to it than changed lines (a new,
 * deleted or renamed file, other rights, a binary) or when the part is not complete.
 */
export function changeOf(part: string): string | null {
  const lines = part.split("\n");
  if (lines.at(-1) === "") lines.pop();
  const at = lines.findIndex((l) => l.startsWith("@@ "));
  if (at < 0 || !lines.slice(0, at).every((l) => /^(diff --git |index [\da-f]+\.\.[\da-f]+( |$)|--- |\+\+\+ )/.test(l))) return null;
  const change: string[] = [];
  let before = 0, after = 0;
  for (const l of lines.slice(at)) {
    const head = before + after ? null : /^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/.exec(l);
    if (head) {
      before = Number(head[1] ?? 1);
      after = Number(head[2] ?? 1);
      change.push("@");
      continue;
    }
    const sign = l[0] ?? " ";
    if (sign === "-") before--;
    else if (sign === "+") after--;
    else if (sign === " ") {
      before--;
      after--;
    } else if (sign !== "\\") return null;
    if (sign !== " ") change.push(l);
    else if (change.at(-1) !== "@") change.push("@");
    if (before < 0 || after < 0) return null;
  }
  return before || after || !change.some((l) => l !== "@") ? null : change.filter((l, i) => l !== "@" || change[i + 1]?.[0] !== "@").join("\n");
}

/** The parts of a patch, one for each file, in its order. */
export const partsOf = (patch: string): string[] => patch.split(/^(?=diff --git )/m).filter((p) => p.startsWith("diff --git "));

/**
 * For each file of a list the number of the group it is in, or null for one that differs by itself.
 * `kind` keeps files apart that are not read as one, such as a test and the code.
 */
export function groupsOf(files: { change: string | null; kind: unknown }[]): (number | null)[] {
  const keys = files.map((f) => (f.change === null ? null : `${String(f.kind)}\n${f.change}`));
  const count = new Map<string, number>();
  for (const k of keys) if (k !== null) count.set(k, (count.get(k) ?? 0) + 1);
  const numbers = new Map<string, number>();
  for (const [k, n] of count) if (n >= MANY) numbers.set(k, numbers.size);
  return keys.map((k) => (k === null ? null : (numbers.get(k) ?? null)));
}
