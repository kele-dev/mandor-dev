// Comments on the lines of a diff, and the message they become.
// Pure functions: tests/comments.test.mjs.
import { t } from "./i18n.ts";

export type Side = "additions" | "deletions";

export interface DiffComment {
  id: string;
  /** Null for one about all changes. */
  file: string | null;
  side: Side;
  /** First and last line, counted in the new file ("additions") or the old one. */
  from: number;
  to: number;
  text: string;
}

/** Longer parts are cut: the agent has the file. */
const LINES = 6;
const WIDTH = 200;

/** The lines `from` to `to` of one side of a file, as the git patch has them; without those it does not show. */
export function codeAt(patch: string, file: string, side: Side, from: number, to: number): string[] {
  const own = side === "additions" ? "+" : "-";
  const found: string[] = [];
  let here = false;
  let at = 0;
  let left = { old: 0, new: 0 };
  for (const line of patch.split("\n")) {
    // Inside a hunk a line that starts with "---" is a removed "--": only the counts say where it ends.
    if (left.old <= 0 && left.new <= 0) {
      const hunk = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/.exec(line);
      if (hunk) {
        left = { old: Number(hunk[2] ?? 1), new: Number(hunk[4] ?? 1) };
        at = Number(side === "additions" ? hunk[3] : hunk[1]);
      } else if (line.startsWith("diff --git ")) here = false;
      else if (line.startsWith("--- a/") || line.startsWith("+++ b/")) here ||= line.slice(6).replace(/\t$/, "") === file;
      continue;
    }
    const sign = line[0] ?? " ";
    if (sign === "\\") continue;
    if (sign !== "+") left.old--;
    if (sign !== "-") left.new--;
    if (sign !== own && sign !== " " && line !== "") continue;
    if (here && at >= from && at <= to) found.push(line.slice(1));
    at++;
  }
  return found;
}

/** What was written; an empty one is no comment. */
export const written = (comments: DiffComment[]) => comments.filter((c) => c.text.trim());

function place(c: DiffComment): string {
  const lines = c.from === c.to ? `${c.from}` : `${c.from}-${c.to}`;
  const where = c.side === "additions" ? t(`line ${lines}`, `baris ${lines}`) : t(`removed line ${lines}`, `baris lama ${lines}`);
  return `${c.file}, ${where}`;
}

/** The message to the agent that made the changes. */
export function commentMessage(comments: DiffComment[], patch: string): string {
  const list = written(comments).sort((a, b) => Number(!!a.file) - Number(!!b.file) || (a.file ?? "").localeCompare(b.file ?? "") || a.from - b.from);
  const points = list.map((c, i) => {
    const text = c.text.trim().replace(/\n/g, "\n   ");
    if (!c.file) return `${i + 1}. ${text}`;
    const code = codeAt(patch, c.file, c.side, c.from, c.to);
    const shown = code.slice(0, LINES).map((l) => `   > ${l.length > WIDTH ? `${l.slice(0, WIDTH)}…` : l}`.trimEnd());
    if (code.length > LINES) shown.push("   > …");
    return [`${i + 1}. ${place(c)}`, ...shown, `   ${text}`].join("\n");
  });
  return [t("Change this in your changes:", "Perbaiki ini di perubahanmu:"), ...points].join("\n\n");
}

/** What was saved, per task, without the tasks that are gone and what is no comment. */
export function savedComments(saved: unknown, ids: Set<string>): Record<string, DiffComment[]> {
  if (!saved || typeof saved !== "object") return {};
  const good = (c: unknown): c is DiffComment => {
    const x = c as Partial<DiffComment> | null;
    return !!x && typeof x.id === "string" && typeof x.text === "string" && !!x.text.trim() && (x.file === null || typeof x.file === "string") &&
      (x.side === "additions" || x.side === "deletions") && Number.isInteger(x.from) && Number.isInteger(x.to);
  };
  return Object.fromEntries(
    Object.entries(saved)
      .map(([id, list]) => [id, Array.isArray(list) ? list.filter(good) : []] as const)
      .filter(([id, list]) => ids.has(id) && list.length),
  );
}
