// The notes of one version, read from CHANGELOG.md for the About page. Only types and plain
// functions: Node 22 strips the types when a test reads this file.

export type Notes = {
  /** The day of the release, null for "Unreleased". */
  date: string | null;
  /** Markdown, with the wrapped lines of the file joined. */
  text: string;
};

type Section = { name: string; date: string | null; lines: string[] };

function sectionsOf(changelog: string): Section[] {
  const out: Section[] = [];
  let cur: Section | undefined;
  for (const line of changelog.split(/\r?\n/)) {
    const head = /^## (.+?)(?: - (\d{4}-\d{2}-\d{2}))?[ \t]*$/.exec(line);
    if (head) {
      const section: Section = { name: head[1] ?? "", date: head[2] ?? null, lines: [] };
      out.push(section);
      cur = section;
    } else if (cur) {
      cur.lines.push(line);
    }
  }
  return out;
}

/** A line that starts a new block, so it is never joined to the line before it. */
function startsBlock(line: string): boolean {
  return /^[ \t]*(?:[-*+] |#|$)/.test(line);
}

/** The notes of `version`, or of "Unreleased" (a build from source) when there is no such section. */
export function notesOf(changelog: string, version: string): Notes | null {
  const sections = sectionsOf(changelog);
  const section = sections.find((s) => s.name === version) ?? sections.find((s) => s.name === "Unreleased");
  if (!section) return null;

  // The download lines only make sense on the release page.
  const kept = section.lines.filter((l) => !/^Unduh app Windows:|^File `mandor-cli-/.test(l));

  const joined: string[] = [];
  for (const line of kept) {
    const prev = joined[joined.length - 1];
    const wrapped =
      prev !== undefined && prev.trim() !== "" && !/^[ \t]*#/.test(prev) && !startsBlock(line);
    if (wrapped) joined[joined.length - 1] = `${prev} ${line.replace(/^[ \t]+/, "")}`;
    else joined.push(line);
  }

  const text = joined.join("\n").trim();
  if (!text) return null;
  return { date: section.date, text };
}

/** The first `count` things of the notes, what was added before the rest, each in its first sentence. */
export function newest(text: string, count: number): string {
  const added: string[] = [];
  const rest: string[] = [];
  let into = rest;
  for (const line of text.split("\n")) {
    const head = /^#+ (.+)/.exec(line);
    if (head) into = /^Added\b/.test(head[1] ?? "") ? added : rest;
    else if (/^[-*+] /.test(line)) into.push(line.replace(/^([-*+] .*?[^.\s][.!?])\s+(?=[A-Z*`]).*$/, "$1"));
  }
  return [...added, ...rest].slice(0, count).join("\n");
}
