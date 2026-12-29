// Plain helpers for the task list and the "file berubah" card: a task's status in a few
// words, times, and a compact folder tree of changed files.
import type { AcceptOutcome, FileDiff, WriteOutcome } from "./api";
import { date, t } from "./i18n.ts";

export type Tone = "work" | "ok" | "bad" | "warn" | "muted";

export interface Status {
  /** Short label for the sidebar and the task header. */
  label: string;
  tone: Tone;
  /** Groups the sidebar: active tasks stay on top, done ones fold away. */
  group: "needs_you" | "active" | "done";
}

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
): Status {
  if (waitingApproval && state === "running") return { label: t("Needs permission", "Butuh izin"), tone: "warn", group: "needs_you" };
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
    case "cancelled":
      return { label: t("Stopped", "Dihentikan"), tone: "muted", group: "done" };
    case "failed":
    case "timeout":
    case "denied":
    case "unavailable":
      return { label: t("Failed", "Gagal"), tone: "bad", group: "done" };
    case "detached":
      return { label: t("Not followed", "Tidak diikuti"), tone: "muted", group: "done" };
    default:
      return { label: t("Unknown", "Tidak diketahui"), tone: "muted", group: "done" };
  }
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

/** "14:05" on the same local day as `now`, else "27 Dec 14:05": when a limit resets. */
export function resetTime(unix: number, now = Date.now()): string {
  const at = new Date(unix * 1000);
  const clock = `${at.getHours()}:${String(at.getMinutes()).padStart(2, "0")}`;
  if (at.toDateString() === new Date(now).toDateString()) return clock;
  return `${date(at, { day: "numeric", month: "short" })} ${clock}`;
}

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
  /** The name shown: a folder path ("src/lib") or a file name. */
  name: string;
  depth: number;
}

/**
 * Changed files as a compact tree: folders that hold only one folder are joined
 * ("src/lib"), folders come before files, and both are sorted by name.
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
      rows.push({ file: null, name: label, depth });
      walk(child, depth + 1);
    }
    for (const f of [...node.files].sort((a, b) => a.path.localeCompare(b.path))) {
      rows.push({ file: f, name: f.path.split("/").pop() ?? f.path, depth });
    }
  };
  walk(root, 0);
  return rows;
}
