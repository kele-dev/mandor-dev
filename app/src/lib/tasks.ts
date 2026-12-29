// Plain helpers for the task list and the "file berubah" card: a task's status in a few
// words, times, and a compact folder tree of changed files.
import type { FileDiff, WriteOutcome } from "./api";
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
      const running = t("Running", "Jalan");
      return { label: startedAt ? `${running} ${shortDuration(now - startedAt)}` : running, tone: "work", group: "active" };
    case "queued":
      return { label: t("Queued", "Antre"), tone: "muted", group: "active" };
    case "ok":
      return { label: t("Done", "Selesai"), tone: "ok", group: "done" };
    case "cancelled":
      return { label: t("Cancelled", "Dibatalkan"), tone: "muted", group: "done" };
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

// Units: "45s 3m 2h 4d" in English, "45d 3m 2j 4h" in Indonesian.
const seconds = (n: number) => `${n}${t("s", "d")}`;
const hours = (n: number) => `${n}${t("h", "j")}`;
const days = (n: number) => `${n}${t("d", "h")}`;

/** "45s", "3m", "2h", "4d": a duration in its largest whole unit. */
export function shortDuration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return seconds(s);
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  if (h < 24) return hours(h);
  return days(Math.floor(h / 24));
}

/** "45s", "2m 14s", "1h 5m": a duration in its two largest units. */
export function clockDuration(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return seconds(s);
  const m = Math.floor(s / 60);
  if (m < 60) return s % 60 ? `${m}m ${seconds(s % 60)}` : `${m}m`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${hours(h)} ${m % 60}m` : hours(h);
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
