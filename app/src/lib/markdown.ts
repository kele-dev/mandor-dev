// Markdown answers become a list of typed blocks that Svelte draws (decision 12).
// Nothing here builds HTML, so the worker's text can never run as markup. Only types
// and plain functions: Node 22 strips the types when it reads this file.

export type Inline =
  | { type: "text"; text: string }
  | { type: "code"; text: string }
  | { type: "bold"; children: Inline[] }
  | { type: "italic"; children: Inline[] }
  | { type: "link"; children: Inline[]; href: string };

export type SubItem = {
  content: Inline[];
  /** The number it shows in a numbered list. */
  num: number;
};

export type SubList = { ordered: boolean; items: SubItem[] };

export type ListItem = SubItem & {
  /** Lists one level below, a new one where bullets and numbers change. Not nested further. */
  sub: SubList[];
  /** Where it stands in the text, counted from 0. */
  line: number;
};

export type Block =
  | { type: "heading"; level: number; content: Inline[] }
  | { type: "paragraph"; lines: Inline[][] }
  | { type: "code"; lang: string; text: string }
  | { type: "list"; ordered: boolean; start: number; items: ListItem[] }
  | { type: "quote"; lines: Inline[][] }
  | { type: "table"; header: Inline[][]; rows: Inline[][][] }
  | { type: "rule" };

type Fence = { marker: string; length: number; lang: string };

/** Lines are read one by one; each line's inline spans are scanned once, left to right. */
export function parse(text: string): Block[] {
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const t = lineAt(lines, i).trim();
    if (t === "") {
      i++;
      continue;
    }

    const fence = fenceOpen(t);
    if (fence) {
      // Without a closing line the code runs to the end of the text, as in CommonMark.
      const end = fenceClose(lines, i + 1, fence);
      const last = end >= 0 ? end : lines.length;
      blocks.push({ type: "code", lang: fence.lang, text: lines.slice(i + 1, last).join("\n") });
      i = last + 1;
      continue;
    }

    const level = headingLevel(t);
    if (level > 0) {
      blocks.push({ type: "heading", level, content: inlineSpans(t.slice(level).trim()) });
      i++;
      continue;
    }

    if (isRule(t)) {
      blocks.push({ type: "rule" });
      i++;
      continue;
    }

    if (t[0] === ">") {
      const quoted: Inline[][] = [];
      while (i < lines.length && lineAt(lines, i).trim()[0] === ">") {
        let body = lineAt(lines, i).trim().slice(1);
        if (body[0] === " ") body = body.slice(1);
        quoted.push(inlineSpans(body));
        i++;
      }
      blocks.push({ type: "quote", lines: quoted });
      continue;
    }

    if (isTableStart(lines, i)) {
      const header = splitRow(t).map((cell) => inlineSpans(cell));
      const rows: Inline[][][] = [];
      i += 2;
      while (i < lines.length && lineAt(lines, i).trim() !== "" && lineAt(lines, i).includes("|")) {
        rows.push(splitRow(lineAt(lines, i).trim()).map((cell) => inlineSpans(cell)));
        i++;
      }
      blocks.push({ type: "table", header, rows });
      continue;
    }

    const first = listItem(t);
    if (first) {
      const items: ListItem[] = [];
      while (i < lines.length) {
        const raw = lineAt(lines, i);
        const m = listItem(raw.trim());
        if (!m) break;
        const indent = raw.length - raw.trimStart().length;
        const last = items[items.length - 1];
        if (indent >= 2 && last) {
          let list = last.sub[last.sub.length - 1];
          if (!list || list.ordered !== m.ordered) {
            list = { ordered: m.ordered, items: [] };
            last.sub.push(list);
          }
          const num = nextNumber(list.items[list.items.length - 1], m.num);
          list.items.push({ content: inlineSpans(m.text), num });
        } else {
          if (m.ordered !== first.ordered) break;
          items.push({ content: inlineSpans(m.text), num: nextNumber(last, m.num), sub: [], line: i });
        }
        i++;
      }
      blocks.push({ type: "list", ordered: first.ordered, start: first.num, items });
      continue;
    }

    // A paragraph keeps its single line breaks; it ends at a blank line or at the next block.
    // Leading spaces stay: they can be the indentation of code without a fence.
    const para: Inline[][] = [inlineSpans(lineAt(lines, i).trimEnd())];
    i++;
    while (i < lines.length && lineAt(lines, i).trim() !== "" && !startsBlock(lines, i)) {
      para.push(inlineSpans(lineAt(lines, i).trimEnd()));
      i++;
    }
    blocks.push({ type: "paragraph", lines: para });
  }
  return blocks;
}

/** A written number that jumps ahead is kept; otherwise the list counts on. */
function nextNumber(previous: SubItem | undefined, written: number): number {
  return previous && written <= previous.num + 1 ? previous.num + 1 : written;
}

function startsBlock(lines: string[], i: number): boolean {
  const t = lineAt(lines, i).trim();
  return (
    fenceOpen(t) !== null ||
    headingLevel(t) > 0 ||
    isRule(t) ||
    t[0] === ">" ||
    listItem(t) !== null ||
    isTableStart(lines, i)
  );
}

function fenceOpen(t: string): Fence | null {
  const marker = t[0];
  if (marker !== "`" && marker !== "~") return null;
  const length = runOf(t, 0);
  if (length < 3) return null;
  const info = t.slice(length).trim();
  // A backtick in the info string means this is inline code, not a fence.
  if (marker === "`" && info.includes("`")) return null;
  return { marker, length, lang: info };
}

function fenceClose(lines: string[], from: number, fence: Fence): number {
  for (let j = from; j < lines.length; j++) {
    const t = lineAt(lines, j).trim();
    const n = runOf(t, 0);
    if (t[0] === fence.marker && n >= fence.length && t.slice(n).trim() === "") return j;
  }
  return -1;
}

/** Length of the run of the same character that starts at `from`. */
function runOf(s: string, from: number): number {
  if (from >= s.length) return 0;
  let n = 0;
  while (s[from + n] === s[from]) n++;
  return n;
}

/** 1 to 6 for "# " to "###### ", else 0. "#tag" is not a heading, nor are "#" signs alone. */
function headingLevel(t: string): number {
  let n = 0;
  while (t[n] === "#") n++;
  if (n < 1 || n > 6) return 0;
  return t[n] === " " || t[n] === "\t" ? n : 0;
}

function isRule(t: string): boolean {
  const c = t[0];
  if (c !== "-" && c !== "*" && c !== "_") return false;
  let n = 0;
  for (const ch of t) {
    if (ch === c) n++;
    else if (ch !== " " && ch !== "\t") return false;
  }
  return n >= 3;
}

function listItem(t: string): { ordered: boolean; num: number; text: string } | null {
  const c = t[0];
  if ((c === "-" || c === "*" || c === "+") && (t[1] === " " || t[1] === "\t")) {
    return { ordered: false, num: 1, text: t.slice(2).trim() };
  }
  let n = 0;
  while (n < 9 && isDigit(t[n])) n++;
  if (n === 0 || (t[n] !== "." && t[n] !== ")") || (t[n + 1] !== " " && t[n + 1] !== "\t")) return null;
  return { ordered: true, num: Number(t.slice(0, n)), text: t.slice(n + 2).trim() };
}

function isTableStart(lines: string[], i: number): boolean {
  if (!lineAt(lines, i).includes("|")) return false;
  const next = lines[i + 1];
  if (next === undefined || !isSeparator(next.trim())) return false;
  return splitRow(lineAt(lines, i).trim()).length === splitRow(next.trim()).length;
}

/** A table divider such as `| --- | :-: |`: only pipes, dashes, colons and spaces. */
function isSeparator(t: string): boolean {
  if (!t.includes("-")) return false;
  for (const ch of t) {
    if (ch !== "|" && ch !== "-" && ch !== ":" && ch !== " " && ch !== "\t") return false;
  }
  return true;
}

/** Cells of a row. An escaped pipe (`\|`) is text inside its cell, not a border. */
function splitRow(t: string): string[] {
  let body = t;
  if (body.startsWith("|")) body = body.slice(1);
  if (body.endsWith("|") && !body.endsWith("\\|")) body = body.slice(0, -1);
  const cells: string[] = [];
  let cell = "";
  for (let k = 0; k < body.length; k++) {
    const ch = body[k];
    if (ch === "\\" && body[k + 1] === "|") {
      cell += "|";
      k++;
    } else if (ch === "|") {
      cells.push(cell.trim());
      cell = "";
    } else {
      cell += ch;
    }
  }
  cells.push(cell.trim());
  return cells;
}

/**
 * Remembers where the last search for a key ended. A search from a later position reuses the
 * answer, so a long line full of unmatched markers is scanned in about one pass, not one per marker.
 */
class Finder {
  readonly s: string;
  memo = new Map<string, { from: number; at: number }>();

  constructor(s: string) {
    this.s = s;
  }

  /** First index from `from` where `test` holds, or -1. */
  find(key: string, from: number, test: (j: number) => boolean): number {
    const m = this.memo.get(key);
    if (m && from >= m.from && (m.at === -1 || from <= m.at)) return m.at;
    let at = -1;
    for (let j = from; j < this.s.length; j++) {
      if (test(j)) {
        at = j;
        break;
      }
    }
    this.memo.set(key, { from, at });
    return at;
  }
}

/** Inline spans of one line. Depth caps nesting so that a pathological line cannot recurse deeply. */
function inlineSpans(s: string, depth = 0): Inline[] {
  const f = new Finder(s);
  const out: Inline[] = [];
  let textFrom = 0;
  let i = 0;
  const cut = (at: number) => {
    if (at > textFrom) out.push({ type: "text", text: s.slice(textFrom, at) });
  };

  while (i < s.length) {
    const c = s[i];

    if (c === "`") {
      const n = runOf(s, i);
      const close = f.find("`" + n, i + n, (j) => s[j] === "`" && s[j - 1] !== "`" && runOf(s, j) === n);
      if (close >= 0) {
        cut(i);
        out.push({ type: "code", text: trimCode(s.slice(i + n, close)) });
        i = close + n;
        textFrom = i;
      } else {
        // Unmatched backticks are text.
        i += n;
      }
      continue;
    }

    if (c === "*" || c === "_") {
      const d = s[i + 1] === c ? c + c : c;
      const after = s[i + d.length];
      // A marker inside a word or a path (my_file_name, src/**/x) is not emphasis.
      const opens = after !== undefined && !isSpace(after) && after !== c && after !== "/" && mayOpenAfter(s[i - 1]);
      if (opens && depth < 3) {
        const close = f.find(d, i + d.length, (j) => {
          if (!s.startsWith(d, j) || isSpace(s[j - 1])) return false;
          const next = s[j + d.length];
          // "__init__.py" and "**/" are names, not the end of emphasis.
          if (next === "/" || (next === "." && isLetter(s[j + d.length + 1]))) return false;
          if (c === "_") return !isWord(next);
          return next !== "*" && (d.length === 2 || !isWord(next));
        });
        if (close >= 0) {
          cut(i);
          const children = inlineSpans(s.slice(i + d.length, close), depth + 1);
          out.push(d.length === 2 ? { type: "bold", children } : { type: "italic", children });
          i = close + d.length;
          textFrom = i;
          continue;
        }
      }
      i += d.length;
      continue;
    }

    if (c === "[" && depth < 3) {
      const mid = f.find("](", i + 1, (j) => s[j] === "]" && s[j + 1] === "(");
      const end = mid >= 0 ? f.find(")", mid + 2, (j) => s[j] === ")") : -1;
      const label = mid >= 0 ? s.slice(i + 1, mid) : "";
      const href = end >= 0 ? s.slice(mid + 2, end) : "";
      // The address is shown next to the text and never opened.
      if (end >= 0 && label.trim() !== "" && href !== "" && !/\s/.test(href)) {
        cut(i);
        out.push({ type: "link", children: inlineSpans(label, depth + 1), href });
        i = end + 1;
        textFrom = i;
        continue;
      }
    }

    i++;
  }
  cut(s.length);
  return out;
}

/** One space at each end is a delimiter in Markdown, not part of the code. */
function trimCode(x: string): string {
  return x.length > 2 && x[0] === " " && x[x.length - 1] === " " && x.trim() !== "" ? x.slice(1, -1) : x;
}

function isDigit(ch: string | undefined): boolean {
  return ch !== undefined && ch >= "0" && ch <= "9";
}

function isWord(ch: string | undefined): boolean {
  return ch !== undefined && /[\p{L}\p{N}]/u.test(ch);
}

function isLetter(ch: string | undefined): boolean {
  return ch !== undefined && /\p{L}/u.test(ch);
}

/** The start of the text, white space, an opening bracket or an opening quote. */
function mayOpenAfter(ch: string | undefined): boolean {
  return isSpace(ch) || /[([{"'\u2018\u201a\u201c\u201e\u00ab\u2039]/.test(ch ?? "");
}

function isSpace(ch: string | undefined): boolean {
  return ch === undefined || /\s/.test(ch);
}

/** The line at `i`; the caller keeps `i` below `lines.length`. */
function lineAt(lines: string[], i: number): string {
  return lines[i] ?? "";
}
