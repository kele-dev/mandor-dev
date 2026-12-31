// Plain helpers for the task list and the "file berubah" card: a task's status in a few
// words, times, and a compact folder tree of changed files.
import { CLI_NAMES, type AcceptOutcome, type FileDiff, type ProvenanceReceipt, type Verification, type WorkerResult, type WriteOutcome } from "./api.ts";
import { date, t } from "./i18n.ts";

export type Tone = "work" | "ok" | "bad" | "warn" | "muted";

export interface Status {
  /** Short label for the sidebar and the task header. */
  label: string;
  tone: Tone;
  /** Groups the sidebar: active tasks stay on top, done ones fold away. */
  group: "needs_you" | "active" | "done";
}

/** The state of a task whose agent stopped with a question: it did not fail, it waits for an answer. */
export const ASKS = "asks";
/** The same, once somebody answered or let it be. */
export const ANSWERED = "answered";

/** The state of a finished task. */
export const endState = (result: Pick<WorkerResult, "status" | "error">): string => (result.error?.kind === "worker_asks" ? ASKS : result.status);

/**
 * A task's status, from its run state and the record of its changes. Changes that wait
 * for Apply or Discard count as "Waiting for you", whatever the run state.
 */
export function taskStatus(
  state: string | undefined,
  write: WriteOutcome | null,
  startedAt?: number,
  now = Date.now(),
  waitingApproval = false,
  /** An agent goes on with these changes right now. */
  reworked = false,
): Status {
  if (waitingApproval && state === "running") return { label: t("Needs permission", "Butuh izin"), tone: "warn", group: "needs_you" };
  if (reworked) return { label: t("Being changed", "Sedang diperbaiki"), tone: "muted", group: "active" };
  if (state === ASKS) return { label: t("Needs your answer", "Butuh jawabanmu"), tone: "warn", group: "needs_you" };
  if (write && (write.state === "pending" || write.state === "conflict")) {
    return { label: write.state === "conflict" ? t("Conflict", "Bentrok") : t("Waiting for you", "Menunggu kamu"), tone: "warn", group: "needs_you" };
  }
  switch (state) {
    case "running":
      const running = t("Running", "Berjalan");
      return { label: startedAt ? `${running} ${shortDuration(now - startedAt)}` : running, tone: "work", group: "active" };
    case "queued":
      return { label: t("Queued", "Antre"), tone: "muted", group: "active" };
    case "ok":
      return { label: t("Done", "Selesai"), tone: "ok", group: "done" };
    case ANSWERED:
      return { label: t("Asked a question", "Bertanya"), tone: "muted", group: "done" };
    case "cancelled":
      return { label: t("Stopped", "Dihentikan"), tone: "muted", group: "done" };
    case "failed":
    case "timeout":
    case "denied":
    case "unavailable":
      return { label: t("Failed", "Gagal"), tone: "bad", group: "done" };
    case "unstarted":
      return { label: t("Not started", "Belum dimulai"), tone: "muted", group: "done" };
    case "detached":
      return { label: t("Not followed", "Tidak diikuti"), tone: "muted", group: "done" };
    default:
      return { label: t("Unknown", "Tidak diketahui"), tone: "muted", group: "done" };
  }
}

export function stateBadge(state: string, partial = false): { label: string; tone: Tone } {
  switch (state) {
    case "no_changes":
      return { label: t("no files changed", "tidak ada file yang diubah"), tone: "muted" };
    case "pending":
      return { label: t("waiting for you", "menunggu kamu"), tone: "warn" };
    case "applied":
      return { label: partial ? t("applied in part", "diterapkan sebagian") : t("applied", "sudah diterapkan"), tone: "ok" };
    case "conflict":
      return { label: t("cannot be applied yet", "belum bisa diterapkan"), tone: "warn" };
    case "discarded":
      return { label: t("discarded", "dibuang"), tone: "muted" };
    case "undone":
      return { label: t("undone", "diurungkan"), tone: "muted" };
    default:
      return { label: state, tone: "muted" };
  }
}

/** The receipt is a snapshot; applying or undoing changes only updates the folder record. */
export function receiptFacts(receipt: ProvenanceReceipt | null | undefined, write: WriteOutcome | null): [string, string][] {
  if (!receipt) return [];
  const rows: [string, string | null | undefined][] = [
    [t("Program", "Program"), CLI_NAMES[receipt.cli]],
    [t("Model", "Model"), receipt.model],
    [t("Provider", "Penyedia"), receipt.provider],
    [t("Recorded check", "Hasil cek"), receipt.accept_passed == null ? null : receipt.accept_passed ? t("Passed", "Lulus") : t("Failed", "Gagal")],
    [t("At completion", "Saat tugas selesai"), receipt.apply_state && stateBadge(receipt.apply_state).label],
    [t("In folder now", "Di folder sekarang"), write && stateBadge(write.state, !!write.left_out?.length).label],
  ];
  return rows.filter((row): row is [string, string] => !!row[1]);
}

export function receiptIds(receipt: ProvenanceReceipt, write: WriteOutcome | null): [string, string][] {
  const rows: [string, string | null | undefined][] = [
    [t("Task", "Tugas"), receipt.task_id],
    ["Mandor", receipt.mandor_version],
    [t("Base commit", "Commit awal"), receipt.base_commit],
    [t("Task spec · SHA-256", "Spesifikasi tugas · SHA-256"), receipt.spec_sha256],
    [t("Changes · SHA-256", "Perubahan · SHA-256"), receipt.patch_sha256],
    [t("Commit at completion", "Commit saat tugas selesai"), receipt.committed_id],
    [t("Task commit", "Commit tugas"), write?.committed?.id],
  ];
  return rows.filter((row): row is [string, string] => !!row[1]);
}

/** The run ended badly by itself; a task the user stopped did not fail. */
export function isFailure(state: string | undefined): boolean {
  return ["failed", "timeout", "denied", "unavailable"].includes(state ?? "");
}

/** The most of a check's output that goes into the message for the agent. */
const FIX_OUTPUT = 1500;

/** What the agent is told when its changes did not pass the folder's check. */
export function fixMessage(accept: AcceptOutcome): string {
  const words = t(
    `The check \`${accept.command}\` failed on your changes. Find the cause and fix it, so that the check passes.`,
    `Cek \`${accept.command}\` gagal untuk perubahanmu. Cari penyebabnya dan perbaiki sampai ceknya lulus.`,
  );
  const tail = accept.output_tail.trim().slice(-FIX_OUTPUT);
  return tail ? `${words}\n\n${t("The end of its output:", "Akhir keluarannya:")}\n${tail}` : words;
}

/** What the agent is told when its changes no longer fit the folder; Mandor has merged them by then. */
export function adaptMessage(files: string[]): string {
  const list = files.map((f) => `- ${f}`).join("\n");
  return t(
    `The folder changed since you worked on it, in the same places as your changes:\n${list}\nYour changes are already in this copy, and where both sides changed the same lines Git left its conflict marks (<<<<<<< and >>>>>>>). Settle each of them so that both intentions stay, and leave no mark behind.`,
    `Foldernya berubah sejak kamu mengerjakannya, di tempat yang sama dengan perubahanmu:\n${list}\nPerubahanmu sudah ada di salinan ini, dan di baris yang diubah kedua pihak Git memberi tanda bentrok (<<<<<<< dan >>>>>>>). Selesaikan semuanya supaya maksud kedua pihak tetap ada, dan jangan tinggalkan tandanya.`,
  );
}

/**
 * What a list shows of a task: its words, without the @paths it starts with ("@src/checkout fix the
 * button" is "fix the button" in `src/checkout`). The whole text stays in the conversation and in tooltips.
 */
export function taskTitle(goal: string): { title: string; paths: string[] } {
  const line = goal.trim();
  const paths: string[] = [];
  let rest = line;
  for (let m; (m = /^@(?:read-only:)?(?:"([^"\r\n]*)"|([^\s"]\S*))\s+/i.exec(rest)); rest = rest.slice(m[0].length)) paths.push(m[1] ?? m[2]!);
  return rest ? { title: rest, paths } : { title: line, paths: [] };
}

/** What a conversation keeps of a task, as far as its title goes. */
export interface Titled {
  task_id: string;
  goal: string;
  /** Given by the user. */
  name?: string;
  replyTo?: string;
  verification?: Verification;
  /** The user's answer to the question that ended the earlier task. */
  answers?: boolean;
}

/**
 * The warnings of a result that the window shows. That the changes clash with the folder stands on their own
 * card, with the files; the engine says it in the result too, for the agent that asked.
 */
export function shownWarnings(result: { warnings: string[]; write?: WriteOutcome | null }): string[] {
  const all = [...new Set(result.warnings)];
  return result.write?.conflicts?.length ? all.filter((w) => !CLASH.test(w)) : all;
}
const CLASH = /^(?:the changes could not be applied because your folder changed in the same places|perubahannya tidak bisa diterapkan karena foldermu berubah di tempat yang sama)/;

/** Who worded a message that Mandor wrote on a press: what the button asked for. */
export type Asked = "adapt" | "fix" | "comments";

/** A message that Mandor wrote, in one line; null for one of the user's own words. `who` is its agent. */
export function requestLine(e: { by?: Asked; verification?: Verification }, who: string): string | null {
  if (e.by === "adapt") return t(`You asked ${who} to fit the changes to your folder`, `Kamu minta ${who} menyesuaikan perubahannya dengan foldermu`);
  if (e.by === "fix") return t(`You asked ${who} to get the check to pass`, `Kamu minta ${who} memperbaiki sampai ceknya lulus`);
  if (e.by === "comments") return t(`You sent ${who} your comments on the changes`, `Kamu mengirim komentarmu di perubahannya ke ${who}`);
  if (e.verification && "review" in e.verification) return t(`You asked ${who} to review the waiting changes`, `Kamu minta ${who} memeriksa perubahan yang menunggu`);
  return null;
}

/** The task whose changes this one goes on with. */
export function earlierOf(e: Titled): string | undefined {
  return e.replyTo ?? (e.verification && "revise" in e.verification ? e.verification.revise.task_id : undefined);
}

/**
 * The title of a task. One that goes on with the changes of another starts with words for the agent
 * ("The check failed on…"), so it has the title of the first one: "Fix: discounts", then "Fix 2: discounts".
 */
export function titleOf(e: Titled, byId: (id: string) => Titled | undefined): { title: string; paths: string[] } {
  if (e.name) return { title: e.name, paths: taskTitle(e.goal).paths };
  const v = e.verification;
  if (v && "review" in v) {
    const first = v.review.tasks.length === 1 ? byId(v.review.tasks[0]!) : undefined;
    if (!first || first === e) return taskTitle(e.goal);
    const { title, paths } = titleOf(first, byId);
    return { title: t(`Review: ${title}`, `Pemeriksaan: ${title}`), paths };
  }
  // The first line tells the agent that it works without seeing the other one.
  if (v && "blind" in v) return taskTitle(e.goal.split("\n").slice(1).join(" ") || e.goal);
  let first = e;
  let times = 0;
  for (const seen = new Set([e.task_id]); ; times++) {
    const id = earlierOf(first);
    const next = id && !seen.has(id) ? byId(id) : undefined;
    if (!next) break;
    seen.add(next.task_id);
    first = next;
    if (first.name) {
      times++;
      break;
    }
  }
  if (!times) return taskTitle(e.goal);
  const { title, paths } = first.name ? { title: first.name, paths: taskTitle(first.goal).paths } : taskTitle(first.goal);
  if (e.answers) return { title: t(`Answer: ${title}`, `Jawaban: ${title}`), paths };
  const nth = times > 1 ? ` ${times}` : "";
  return { title: t(`Fix${nth}: ${title}`, `Perbaikan${nth}: ${title}`), paths };
}

/** The last part of a path, as the short name of a folder or file. */
export const leaf = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/).at(-1) ?? path;

/** The one after `current` in a list that goes round; the first when `current` is not in it. */
export function nextAfter(ids: string[], current: string | null): string | null {
  return ids[(ids.indexOf(current ?? "") + 1) % ids.length] ?? null;
}

/** What was saved of the marks "not seen yet": only tasks that still exist, each once. */
export function savedUnseen(saved: unknown, ids: Set<string>): string[] {
  return Array.isArray(saved) ? [...new Set(saved.filter((id): id is string => typeof id === "string" && ids.has(id)))] : [];
}

// Units: "45s 3m 2h 4d" in English, "45 dtk", "3 mnt", "2 jam", "4 hari" in Indonesian, where "1h" would read as an hour.
const seconds = (n: number) => t(`${n}s`, `${n} dtk`);
const minutes = (n: number) => t(`${n}m`, `${n} mnt`);
const hours = (n: number) => t(`${n}h`, `${n} jam`);
const days = (n: number) => t(`${n}d`, `${n} hari`);

/** "45s", "3m", "2h", "4d": a duration in its largest whole unit. */
export function shortDuration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return seconds(s);
  const m = Math.floor(s / 60);
  if (m < 60) return minutes(m);
  const h = Math.floor(m / 60);
  if (h < 24) return hours(h);
  return days(Math.floor(h / 24));
}

/** "45s", "2m 14s", "1h 5m": a duration in its two largest units. */
export function clockDuration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return seconds(s);
  const m = Math.floor(s / 60);
  if (m < 60) return s % 60 ? `${minutes(m)} ${seconds(s % 60)}` : minutes(m);
  const h = Math.floor(m / 60);
  return m % 60 ? `${hours(h)} ${minutes(m % 60)}` : hours(h);
}

/** "just now", "5m ago", "2h ago", "3d ago". */
export function ago(at: number, now = Date.now()): string {
  const ms = now - at;
  if (ms < 60_000) return t("just now", "baru saja");
  const d = shortDuration(ms);
  return t(`${d} ago`, `${d} lalu`);
}

/** "now", "5m", "2h", "3d": how long ago, for a narrow place. */
export function since(at: number, now = Date.now()): string {
  const ms = now - at;
  return ms < 60_000 ? t("now", "baru") : shortDuration(ms);
}

/** "14:05" */
export function clockOf(ms: number): string {
  const at = new Date(ms);
  return `${at.getHours()}:${String(at.getMinutes()).padStart(2, "0")}`;
}

/** "14:05" on the same local day as `now`, else "27 Dec 14:05": when a limit resets. */
export function resetTime(unix: number, now = Date.now()): string {
  const at = new Date(unix * 1000);
  const clock = clockOf(at.getTime());
  if (at.toDateString() === new Date(now).toDateString()) return clock;
  return `${date(at, { day: "numeric", month: "short" })} ${clock}`;
}

/** The start of the day of a moment, on this computer's clock. */
export const dayOf = (at: number): number => new Date(at).setHours(0, 0, 0, 0);

/** The words over the tasks of a day. */
export function dayLabel(at: number, now = Date.now()): string {
  // Rounded: a day with a change of the clock has 23 or 25 hours.
  const days = Math.round((dayOf(now) - dayOf(at)) / 86_400_000);
  if (days <= 0) return t("Today", "Hari ini");
  if (days === 1) return t("Yesterday", "Kemarin");
  const then = new Date(at);
  return date(then, { weekday: "long", day: "numeric", month: "long", ...(then.getFullYear() === new Date(now).getFullYear() ? {} : { year: "numeric" }) });
}

/** A finished task of an earlier day, or an `early` one of a long day, is one line; what runs or waits for the user is not. */
export const isOld = (created: number, status: Status, now = Date.now(), early = false): boolean =>
  (early || dayOf(created) < dayOf(now)) && status.group === "done";

/** A message of more lines than this shows its first lines only. */
const LONG_LINES = 12;
const HEAD_LINES = 7;
/** About as many letters stand in one line of a message. */
const LINE_LETTERS = 80;

/** The start of a long message, and what is behind it; `lines` counts what is hidden. Null when it is short. */
export function firstLines(text: string): { head: string; rest: string; lines: number } | null {
  const all = text.split("\n");
  const rows = (line: string) => Math.max(1, Math.ceil(line.length / LINE_LETTERS));
  if (all.reduce((n, line) => n + rows(line), 0) <= LONG_LINES) return null;
  let room = HEAD_LINES;
  let n = 0;
  while (n < all.length && rows(all[n]!) <= room) room -= rows(all[n++]!);
  if (n) return { head: all.slice(0, n).join("\n"), rest: all.slice(n).join("\n"), lines: all.length - n };
  // One long line, such as a paragraph or a minified file: cut between two words when there are any.
  const most = HEAD_LINES * LINE_LETTERS;
  const space = text.lastIndexOf(" ", most);
  const at = space > most / 2 ? space : most;
  return { head: text.slice(0, at).trimEnd(), rest: text.slice(at).trimStart(), lines: 0 };
}

/** What happened while the user was away, as one line; null when nothing did. */
export interface Back {
  done: number;
  failed: number;
  waiting: number;
}
export function backLine(b: Back): string | null {
  const parts = [
    b.done && t(`${b.done} done`, `${b.done} selesai`),
    b.failed && t(`${b.failed} failed`, `${b.failed} gagal`),
    b.waiting && t(`${b.waiting} waiting`, `${b.waiting} menunggu`),
  ].filter(Boolean);
  return parts.length ? `${t("While you were away", "Selama kamu pergi")}: ${parts.join(", ")}` : null;
}

/** Whether a commit has something to do here: applied files that none holds, or undone ones that one does. */
export function canCommit(w: Pick<WriteOutcome, "state" | "files" | "committed">): boolean {
  const held = w.committed?.files ?? [];
  if (w.state === "applied") return w.files.some((f) => !held.includes(f.path));
  return w.state === "undone" && held.length > 0;
}

/** The message of a commit until the user writes another: the words of the task. */
export const commitWords = (title: string, undone: boolean): string =>
  undone ? t(`Take back: ${title}`, `Urungkan: ${title}`) : title.charAt(0).toUpperCase() + title.slice(1);

export interface DiffStat {
  files: number;
  additions: number;
  deletions: number;
  /** Files without line counts (binary). */
  binary: number;
}

export function diffStat(files: FileDiff[]): DiffStat {
  let additions = 0;
  let deletions = 0;
  let binary = 0;
  for (const f of files) {
    if (f.additions == null) binary += 1;
    additions += f.additions ?? 0;
    deletions += f.deletions ?? 0;
  }
  return { files: files.length, additions, deletions, binary };
}

export interface TreeRow {
  /** Folder rows have no file. */
  file: FileDiff | null;
  /** The name shown: a folder path ("src/lib"), a file name, or both ("src/lib/api.ts"). */
  name: string;
  depth: number;
  /** The files in a folder, also those of the folders in it. */
  under: FileDiff[];
}

/**
 * Changed files as a compact tree: folders that hold only one folder are joined
 * ("src/lib"), a folder that holds only one file is joined with it ("src/lib/api.ts"),
 * folders come before files, and both are sorted by name.
 */
export function fileTree(files: FileDiff[]): TreeRow[] {
  interface Node {
    dirs: Map<string, Node>;
    files: FileDiff[];
  }
  const root: Node = { dirs: new Map(), files: [] };
  for (const f of files) {
    const parts = f.path.split("/");
    parts.pop();
    let node = root;
    for (const p of parts) {
      let next = node.dirs.get(p);
      if (!next) {
        next = { dirs: new Map(), files: [] };
        node.dirs.set(p, next);
      }
      node = next;
    }
    node.files.push(f);
  }
  const rows: TreeRow[] = [];
  const walk = (node: Node, depth: number) => {
    for (const name of [...node.dirs.keys()].sort()) {
      let label = name;
      let child = node.dirs.get(name)!;
      while (child.files.length === 0 && child.dirs.size === 1) {
        const [only, next] = [...child.dirs.entries()][0]!;
        label = `${label}/${only}`;
        child = next;
      }
      const [only] = child.files;
      if (only && child.files.length === 1 && !child.dirs.size) {
        rows.push({ file: only, name: `${label}/${leaf(only.path)}`, depth, under: [] });
        continue;
      }
      const row: TreeRow = { file: null, name: label, depth, under: [] };
      rows.push(row);
      const from = rows.length;
      walk(child, depth + 1);
      row.under = rows.slice(from).flatMap((r) => (r.file ? [r.file] : []));
    }
    for (const f of [...node.files].sort((a, b) => a.path.localeCompare(b.path))) {
      rows.push({ file: f, name: leaf(f.path), depth, under: [] });
    }
  };
  walk(root, 0);
  return rows;
}
