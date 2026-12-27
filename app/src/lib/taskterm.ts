// The terminal a task runs in, seen in its helper's tile: which one belongs there, what the bar
// below it says, and how events and the list fit together.
// Pure functions: no Svelte, no DOM, so node can test them (tests/taskterm.test.mjs).
import type { TaskTerminal } from "./api";
import { t } from "./i18n.ts";
import type { Tile } from "./tiles";

/** A terminal and when the window heard of this state, which the countdown starts from. */
export type TrackedTerminal = TaskTerminal & { at: number };

/**
 * Puts what Rust said into `all`, by terminal number: a second round of a task has a new one.
 * `listed` marks an answer of `task_terminals`, which never replaces what an event said, as
 * every later change has its own event. An ended terminal stays in `ended` and never returns.
 */
export function takeTerminal(
  all: Record<number, TrackedTerminal>,
  ended: Set<number>,
  next: TaskTerminal,
  now: number,
  listed = false,
): "new" | "changed" | "ended" | "ignored" {
  const id = next.terminal;
  if (ended.has(id)) return "ignored";
  const known = all[id] !== undefined;
  if (next.state === "ended") {
    ended.add(id);
    delete all[id];
    return "ended";
  }
  if (listed && known) return "ignored";
  all[id] = { ...next, at: now };
  return known ? "changed" : "new";
}

/** The newest terminal that runs for this folder's helper. */
export function terminalFor<T extends TaskTerminal>(all: T[], project: string, agent: string): T | undefined {
  let found: T | undefined;
  for (const x of all) {
    if (x.project !== project || x.agent !== agent || x.state === "ended") continue;
    if (!found || x.terminal > found.terminal) found = x;
  }
  return found;
}

type Place = Pick<Tile<unknown>, "type" | "mention">;

/**
 * The terminal a tile shows. "Other workers" takes the one whose helper was renamed or removed
 * during its task: without it the user could not send the result.
 */
export function tileTerminal<T extends TaskTerminal>(all: T[], project: string, tiles: Place[], tile: Place): T | undefined {
  if (tile.type === "helper") return terminalFor(all, project, tile.mention ?? "");
  if (tile.type !== "other") return undefined;
  const orphans = all.filter((x) => !tiles.some((p) => p.type === "helper" && p.mention === x.agent));
  let found: T | undefined;
  for (const x of orphans) {
    if (x.project !== project || x.state === "ended") continue;
    if (!found || x.terminal > found.terminal) found = x;
  }
  return found;
}

/**
 * The tiles, with "Other workers" added when only a terminal needs it: the window may not know
 * the task, and a task from MCP can move to another helper's tile.
 */
export function withOtherTile<T>(tiles: Tile<T>[], all: TaskTerminal[], project: string): Tile<T>[] {
  const other: Tile<T> = { key: ":other", type: "other", mention: null, helper: null, tasks: [] };
  if (tiles.some((tile) => tile.type === "other") || !tileTerminal(all, project, tiles, other)) return tiles;
  return [...tiles, other];
}

/** What is left of a countdown of `seconds` that arrived at `at`, in whole seconds. */
export function secondsLeft(seconds: number | null, at: number, now: number): number {
  return seconds === null ? 0 : Math.max(0, Math.ceil(seconds - (now - at) / 1000));
}

export interface BarButton {
  /** "send" ends the task with the result, "hold" keeps the terminal open. */
  id: "send" | "hold";
  label: string;
  title?: string;
  /** The one that moves the work on. */
  primary: boolean;
}

/** The words and buttons of the bar; `left` is the countdown, only read while it counts. */
/** `name` is the shown name of the CLI of the terminal, such as "Codex" or "Antigravity". */
export function barView(x: Pick<TaskTerminal, "state">, left: number, name: string): { text: string; buttons: BarButton[] } {
  switch (x.state) {
    case "working":
      return {
        text: t(`${name} is working. If it asks something, answer above.`, `${name} sedang bekerja. Kalau ia bertanya, jawab di atas.`),
        buttons: [
          {
            id: "send",
            label: t("End and send", "Akhiri dan kirim"),
            title: t(
              `Ends the task now, even if ${name} is not done. The result may have no message.`,
              `Mengakhiri tugas sekarang, walau ${name} belum selesai. Hasilnya bisa tanpa pesan.`,
            ),
            primary: false,
          },
        ],
      };
    case "counting":
      return {
        text: t(`Done. The result goes out in ${left} s.`, `Selesai. Hasil dikirim dalam ${left} dtk.`),
        buttons: [
          { id: "send", label: t("Send now", "Kirim sekarang"), primary: true },
          { id: "hold", label: t("Keep talking", "Lanjut ngobrol"), primary: false },
        ],
      };
    case "held":
      return {
        text: t(
          `You are talking to it. Other ${name} tasks wait until you send the result.`,
          `Kamu sedang mengobrol. Tugas ${name} lain menunggu sampai kamu mengirim hasilnya.`,
        ),
        buttons: [{ id: "send", label: t("Send the result", "Kirim hasil"), primary: true }],
      };
    case "sending":
      return { text: t("Sending the result…", "Mengirim hasil…"), buttons: [] };
    case "ended":
      return { text: "", buttons: [] };
  }
}
