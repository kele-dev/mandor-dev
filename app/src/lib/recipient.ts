// Who gets a message, and the message box's text helpers.
// Pure functions: no Svelte, no DOM, so node can test them (tests/recipient.test.mjs).
// Typed names and commands, in either language, become the stored ones here.
import { isAgentName, mentionId, mentionLabel, t } from "./i18n.ts";

/** A slash command: the name the code uses (the English one), then the Indonesian one. */
const COMMAND_NAMES = [
  ["help", "bantuan"],
  ["use", "pakai"],
  ["new", "baru"],
  ["limit", "batas"],
  ["budget", "anggaran"],
  ["rounds", "putaran"],
  ["mode", "mode"],
  ["tasks", "tugas"],
  ["cancel", "hentikan"],
  ["workers", "program"],
  ["team", "tim"],
  ["config", "pengaturan"],
  ["clear", "kosongkan"],
  ["undo", "urungkan"],
  ["diff", "diff"],
  ["check", "cek"],
  ["setup", "persiapan"],
  ["picture", "gambar"],
  ["permissions", "izin"],
  ["usage", "pemakaian"],
  ["notes", "catatan"],
] as const;

export type CommandId = (typeof COMMAND_NAMES)[number][0];

/** The command a typed name means, in either language; null when unknown. */
export function commandId(name: string): CommandId | null {
  const n = name.toLowerCase();
  return COMMAND_NAMES.find(([en, id]) => en === n || id === n)?.[0] ?? null;
}

/** The name shown in the chosen language. */
export function commandName(command: CommandId): string {
  const names = COMMAND_NAMES.find(([en]) => en === command)!;
  return t(names[0], names[1]);
}

/** Both names as they are typed, so that a search finds the command in either language. */
export function typedNames(command: CommandId): string {
  return COMMAND_NAMES.find(([en]) => en === command)!.map((name) => `/${name}`).join(" ");
}

/** The argument that takes a setting away: "/limit remove", "/batas hapus". */
export function isRemoveWord(arg: string): boolean {
  return ["remove", "hapus"].includes(arg.toLowerCase());
}

export interface RecipEntry {
  task_id: string;
  agent: string;
  goal: string;
  created: number;
  origin?: "app" | "mcp";
}

export interface Word {
  start: number;
  end: number;
  /** Includes the "@". */
  text: string;
}

/**
 * CLI ids that exactly one helper uses, each with that helper's mention. `@codex` names
 * the helper this way, as `resolve_mention` in mandor-core does. `mentions` is in the
 * order of `helpers`.
 */
export function cliMentions(helpers: { cli: string }[], mentions: string[]): Map<string, string> {
  const out = new Map<string, string>();
  helpers.forEach((h, i) => {
    const mention = mentions[i];
    if (mention && helpers.filter((x) => x.cli === h.cli).length === 1) out.set(h.cli, mention);
  });
  return out;
}

/**
 * Splits a line into agent and goal. A first "@word" that is neither an agent nor a path
 * comes back as `unknown`, so that the message is not sent to another agent by itself.
 * Quotes make even a picked file named like an agent unambiguous in a saved line.
 */
export function parseLine(
  line: string,
  team: string[],
  byCli: ReadonlyMap<string, string> = new Map(),
): { agent: string | null; goal: string; unknown: string | null } {
  const m = /^@(\S+)\s*([\s\S]*)$/.exec(line);
  if (!m) return { agent: null, goal: line, unknown: null };
  const raw = m[1] ?? "";
  const word = raw.replace(/[,;:!?.]+$/, "");
  const name = word.toLowerCase();
  const id = mentionId(name);
  const agent = id === "utama" || team.includes(id) ? id : byCli.get(name);
  if (agent) return { agent, goal: m[2] ?? "", unknown: null };
  // A path stays part of the goal.
  if (/[/\\.]/.test(word) || /^(?:read-only:)?"/i.test(raw)) return { agent: null, goal: line, unknown: null };
  return { agent: null, goal: line, unknown: word || raw };
}

/**
 * History lines (oldest first) with a leading agent name shown in the chosen language, then
 * without duplicates: the newest one stays. Paths and unknown words stay as they are.
 */
export function historyLines(lines: string[]): string[] {
  const shown = lines.map((line) =>
    line.replace(/^@([a-z]+\d*)(?=[,;:!?.]*(?:\s|$))/i, (whole, name: string) =>
      isAgentName(name) ? `@${mentionLabel(mentionId(name))}` : whole,
    ),
  );
  return shown.filter((line, i) => shown.lastIndexOf(line) === i);
}

/** The entries of the file list that hold `query`, so an old list never fits a newer word. */
export function matchingFiles(files: string[], query: string): string[] {
  const fold = (s: string) => s.toLowerCase().replaceAll("\\", "/");
  const q = fold(query);
  // A literal file pick must never become a pattern or close the quoted path.
  return files.filter((f) => fold(f).includes(q) && !/["*?\r\n]/.test(f));
}

/** Decision 11: the pick, else the newest window task after the mark, else the only helper. */
export function receiver(o: { pick: string | null; entries: RecipEntry[]; mark: number; team: string[] }): string | null {
  if (o.pick && o.team.includes(o.pick)) return o.pick;
  const last = [...o.entries]
    .reverse()
    .find((e) => e.created > o.mark && e.origin !== "mcp" && o.team.includes(e.agent));
  if (last) return last.agent;
  return o.team.length === 1 ? (o.team[0] ?? null) : null;
}

/** The "@word" under the caret, also in the middle of a text; null otherwise. */
export function wordAt(text: string, caret: number): Word | null {
  let start = caret;
  while (start > 0 && !/\s/.test(text.charAt(start - 1))) start--;
  if (text.charAt(start) !== "@" || /^@(?:read-only:)?"/i.test(text.slice(start))) return null;
  let end = caret;
  while (end < text.length && !/\s/.test(text.charAt(end))) end++;
  return { start, end, text: text.slice(start, end) };
}

/** Puts the pick in place of the word. A space follows unless the text already has one there. */
export function applyPick(text: string, w: Word, name: string, file = false): { text: string; caret: number } {
  const after = text.slice(w.end);
  const rep = (file ? `@"${name}"` : `@${name}`) + (after === "" || !/^\s/.test(after) ? " " : "");
  return { text: text.slice(0, w.start) + rep + after, caret: w.start + rep.length };
}

/** Puts paths of the project at the caret as `@"path"`, with a space on both sides. */
export function addPaths(text: string, caret: number, paths: string[]): { text: string; caret: number } {
  if (!paths.length) return { text, caret };
  const before = text.slice(0, caret);
  const after = text.slice(caret);
  const added = `${before === "" || /\s$/.test(before) ? "" : " "}${paths.map((p) => `@"${p}"`).join(" ")}${/^\s/.test(after) ? "" : " "}`;
  return { text: before + added + after, caret: before.length + added.length };
}

/** /limit: a whole number of minutes, 1 to 600. */
export function parseMinutes(s: string): number | null {
  const t = s.trim();
  if (!/^\d+$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= 600 ? n : null;
}

/** /rounds: a whole number of runs, 1 to 20. One run is no setting at all: the agent does not go on. */
export function parseRounds(s: string): number | null {
  const t = s.trim();
  if (!/^\d+$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= 20 ? n : null;
}

/**
 * /budget: USD above 0; a comma is read as a decimal point. A separator before exactly three
 * digits could also mean thousands ("1.000", "1,000"), so that is refused; "0.125" is not.
 */
export function parseBudget(s: string): number | null {
  if (/^\s*[1-9]\d*[.,]\d{3}(?!\d)/.test(s)) return null;
  const t = s.trim().replace(",", ".");
  if (!/^\d+(\.\d+)?$/.test(t)) return null;
  const n = Number(t);
  return n > 0 ? n : null;
}

interface ScopePath {
  path: string;
  reference: boolean;
  ranges: { start: number; end: number }[];
}

interface ScopePreview {
  paths: ScopePath[];
  issue: string | null;
  confirm: boolean;
}

const utf8 = new TextEncoder();

/** Match mandor-core scope normalization, refusing ambiguous Windows names as well. */
function normalizedPath(raw: string): string | null {
  if (!raw || /^[\\/]/.test(raw) || /[<>:"|\[\]{}\p{Cc}]/u.test(raw) || utf8.encode(raw).length > 512) return null;
  const parts = raw.split(/[\\/]/).filter((s) => s && s !== ".");
  if (parts.some((s) => s === ".." || s !== s.trim() || s.endsWith("."))) return null;
  return parts.join("/") || null;
}

/** As in core's overlap check, only disjoint folders before the first wildcard prove safety. */
function fixedFolder(path: string): string {
  const parts = path.toUpperCase().split("/");
  const wildcard = parts.findIndex((part) => /[*?]/.test(part));
  if (wildcard !== -1) parts.length = wildcard;
  return parts.length ? `${parts.join("/")}/` : "";
}

/** Replace quoted lines and fenced worker findings with same-length spaces so ranges stay exact. */
function maskUntrusted(goal: string): string {
  const blank = (text: string) => text.replace(/[^\r\n]/g, " ");
  return goal
    .replace(/<worker-findings\b[^>]*>[\s\S]*?(?:<\/worker-findings>|$)/gi, blank)
    .replace(/(^|\r?\n)([ \t]*>[^\r\n]*)/g, (_, br: string, line: string) => `${br}${blank(line)}`);
}

/** Quoted paths and @read-only:"…" survive folder changes, history and re-sending. */
export function inspectScope(goal: string, team: string[], byCli?: ReadonlyMap<string, string>): ScopePreview {
  const scan = maskUntrusted(goal);
  const paths: ScopePath[] = [];
  let invalid = /\S@(?:read-only:|")/i.test(scan);
  let confirm = false;
  const token = /(?:^|\s)@(?:(read-only:)?"([^"\r\n]*)"[,;:!?)\]'.]*(?=\s|$)|(\S*))/gi;
  for (const m of scan.matchAll(token)) {
    const start = m.index + m[0].indexOf("@");
    const reference = !!m[1];
    let raw = m[2];
    let end: number;
    if (raw !== undefined) {
      end = start + 3 + (m[1]?.length ?? 0) + raw.length;
    } else {
      const bare = m[3] ?? "";
      raw = bare.replace(/[,;:!?)\]"'.]+$/, "");
      const id = mentionId(raw);
      if (id === "utama" || team.includes(id) || byCli?.has(raw.toLowerCase())) continue;
      if (/^['"]|@|^read-only$/i.test(raw) || /(?:^|[\\/])\.{2,}[,;:!?)\]"']*$|^[a-z]:./i.test(bare)) invalid = true;
      end = start + 1 + raw.length;
      // A bare @My File could mean either prose or a space in a path. Show exactly what would be allowed.
      if (/^\s+[^\s@]/.test(scan.slice(start + 1 + bare.length))) confirm = true;
    }
    const path = normalizedPath(raw);
    if (!path) {
      invalid = true;
      continue;
    }
    let entry = paths.find((p) => p.path === path && p.reference === reference);
    if (!entry) {
      entry = { path, reference, ranges: [] };
      paths.push(entry);
    }
    entry.ranges.push({ start, end });
  }

  const writes = paths.filter((p) => !p.reference).map((p) => fixedFolder(p.path));
  const overlap = paths.find((p) => {
    if (!p.reference) return false;
    const ref = fixedFolder(p.path);
    return writes.some((w) => ref.startsWith(w) || w.startsWith(ref));
  });
  let issue = null;
  if (invalid) {
    issue = t('Use relative @paths. Quote spaces like @"my file.txt"; use @read-only:"file" for references.',
      'Gunakan @path relatif. Apit spasi seperti @"file saya.txt"; gunakan @read-only:"file" untuk referensi.');
  } else if (paths.length && !writes.length) {
    issue = t("Choose at least one editable path or a read-only agent.", "Pilih minimal satu path yang bisa diubah atau agen yang hanya membaca.");
  } else if (overlap) {
    issue = t(`An editable path could include ${overlap.path}. Choose separate paths.`,
      `Path yang bisa diubah mungkin mencakup ${overlap.path}. Pilih path yang terpisah.`);
  } else if (writes.length > 32) {
    issue = t("Choose at most 32 editable paths.", "Pilih maksimal 32 path yang bisa diubah.");
  }
  return { paths, issue, confirm: !paths.length || confirm || writes.includes("") };
}

/**
 * Whether Enter first asks which files may change: only for paths that may mean something else. Without
 * any @path it does not, since whatever is written waits for the user or can be undone as a whole.
 */
export function asksFirst(preview: ScopePreview): boolean {
  return preview.confirm && preview.paths.length > 0;
}

/** Keep punctuation, the leading recipient, and all text outside the selected mentions. */
export function toggleReference(text: string, goal: string, entry: ScopePath): string {
  const offset = text.trimEnd().length - goal.length;
  const replacement = entry.reference ? `@"${entry.path}"` : `@read-only:"${entry.path}"`;
  let out = "";
  let last = 0;
  for (const range of entry.ranges) {
    out += text.slice(last, offset + range.start) + replacement;
    last = offset + range.end;
  }
  return out + text.slice(last);
}

/** Only allowed edits reach the runner. An empty list grants the whole folder, never read-only. */
export function scopeOf(goal: string | ScopePreview, team: string[] = []): string[] {
  const preview = typeof goal === "string" ? inspectScope(goal, team) : goal;
  if (preview.issue) throw new Error(preview.issue);
  return preview.paths.filter((p) => !p.reference).map((p) => p.path);
}
