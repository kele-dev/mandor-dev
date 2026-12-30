// The Terminal tab's worker tiles: which task goes where, what its lines say, how large the
// tiles are and which steps of a task are kept.
// Pure functions: no Svelte, no DOM, so node can test them (tests/tiles.test.mjs).
import { terminalAuth, type AgentEvent, type CliId, type Detection, type Helper, type Role } from "./api.ts";
import { counted, t } from "./i18n.ts";
import { ANSWERED, ASKS, taskStatus, type Tone } from "./tasks.ts";

export const MAIN_SHARE = 0.62;
export const TILE_MIN_W = 240;
export const TILE_MIN_H = 120;
/** A narrower middle column puts the main agent on top. */
export const NARROW_W = 720;
export const TILE_TASKS = 5;
export const TILE_LINES = 500;
/** Steps a task keeps, and how far past that it may go before one trim. */
export const MAX_STEPS = 2000;
export const STEP_SLACK = 200;
/** Only the newest steps keep their output and changed lines. */
export const FULL_STEPS = 300;
const OUTPUT_LINES = 12;
const DIFF_LINES = 20;

export interface TileTask {
  origin: "app" | "mcp";
  /** A helper's mention, or a CLI id for a task from MCP. */
  agent: string;
  cli: string;
  kind: string;
}

export interface Tile<T> {
  key: string;
  type: "helper" | "other" | "add";
  mention: string | null;
  helper: Helper | null;
  tasks: T[];
}

const FITS: Record<Exclude<Role, "custom">, string[]> = {
  planner: ["explore", "research"],
  researcher: ["research", "explore"],
  designer: ["edit"],
  coder: ["edit"],
  debugger: ["edit"],
  tester: ["test"],
  reviewer: ["review"],
  security: ["review"],
};

/** The task kinds that fit a helper's role; a custom one goes by whether it writes. */
function fits(h: Helper): string[] {
  if (h.role !== "custom") return FITS[h.role];
  return h.custom?.writes ? ["edit"] : ["explore", "research"];
}

/**
 * One tile per helper, in the order of the Tim. A task from the window goes to its agent;
 * one from MCP names only a CLI, so the role decides among the helpers of that CLI. What
 * fits nowhere goes to "Other workers".
 */
export function tilesOf<T extends TileTask>(helpers: Helper[], mentions: string[], tasks: T[]): Tile<T>[] {
  const tiles: Tile<T>[] = helpers.map((helper, i) => {
    const mention = mentions[i] ?? helper.role;
    return { key: mention, type: "helper", mention, helper, tasks: [] };
  });
  const other: T[] = [];
  for (const task of tasks) {
    let tile: Tile<T> | undefined;
    if (task.origin === "mcp") {
      // A task that names an agent of the team goes to its tile. Otherwise the CLI and the role decide.
      tile = tiles.find((t) => t.mention === task.agent);
      if (!tile) {
        const same = tiles.filter((t) => t.helper?.cli === task.agent);
        tile = same.find((t) => t.helper && fits(t.helper).includes(task.kind)) ?? same[0];
      }
    } else {
      tile = tiles.find((t) => t.mention === task.agent);
    }
    (tile ? tile.tasks : other).push(task);
  }
  // ":" cannot be in a mention, so these keys never meet a helper's.
  if (other.length) {
    tiles.push({ key: ":other", type: "other", mention: null, helper: null, tasks: other });
  }
  if (!helpers.length) tiles.push({ key: ":add", type: "add", mention: null, helper: null, tasks: [] });
  return tiles;
}

/** Active means queued, running or waiting for an approval (which keeps phase running). */
export function isActivePhase(phase: string | undefined): boolean {
  return phase === "queued" || phase === "running";
}

/** Whether any task of this tile is active now. */
export function tileIsActive<T>(tile: Tile<T>, isActive: (task: T) => boolean): boolean {
  return tile.tasks.some(isActive);
}

/**
 * The tiles that are open without a task: what the user opened and did not close, else the
 * first two helpers and those that work in a terminal. One with a terminal is always open.
 */
export function shownTiles<T>(
  tiles: Tile<T>[],
  pinned: Readonly<Record<string, boolean>>,
  hasTerminal: (tile: Tile<T>) => boolean,
): Set<string> {
  const first = new Set(tiles.filter((t) => t.type === "helper").slice(0, 2).map((t) => t.key));
  const shown = tiles.filter((t) => hasTerminal(t) || (pinned[t.key] ?? (first.has(t.key) || !!t.helper?.in_terminal)));
  return new Set(shown.map((t) => t.key));
}

/** Open tiles are those of active workers and the tiles the user opened and kept open. */
export function openTiles<T>(tiles: Tile<T>[], isActive: (task: T) => boolean, pinned: ReadonlySet<string>): Tile<T>[] {
  return tiles.filter((tile) => pinned.has(tile.key) || tileIsActive(tile, isActive));
}

/** Idle tiles that are not open make up the one-line strip under the tiles. */
export function idleTiles<T>(tiles: Tile<T>[], isActive: (task: T) => boolean, pinned: ReadonlySet<string>): Tile<T>[] {
  return tiles.filter((tile) => !pinned.has(tile.key) && !tileIsActive(tile, isActive));
}

/**
 * Columns of the worker grid: none when no tile is open, one for one or two tiles (or
 * when two minimum tiles do not fit), two for three or four tiles on a wide enough area.
 */
export function workerColumns(open: number, width: number): 0 | 1 | 2 {
  if (open <= 0) return 0;
  if (open > 4) return 2;
  if (open <= 2) return 1;
  return width >= TILE_MIN_W * 2 ? 2 : 1;
}

/**
 * The tasks a tile writes out: the newest ones, oldest first. A running task stays even
 * when more tasks than fit were queued behind it.
 */
export function recentTasks<T extends { phase: string }>(tasks: T[], max = TILE_TASKS): T[] {
  let spare = max - Math.min(max, tasks.filter((t) => t.phase === "running").length);
  let running = max - spare;
  const out: T[] = [];
  for (let i = tasks.length - 1; i >= 0 && (spare > 0 || running > 0); i--) {
    const t = tasks[i]!;
    if (t.phase === "running" && running > 0) {
      running--;
      out.push(t);
    } else if (t.phase !== "running" && spare > 0) {
      spare--;
      out.push(t);
    }
  }
  return out.reverse();
}

export type LineKind =
  | "goal"
  | "text"
  | "reasoning"
  | "tool"
  | "output"
  | "add"
  | "del"
  | "note"
  | "ok"
  | "warn"
  | "bad";

export interface Line {
  /** Stays the same while older lines fall off, so that only new rows are drawn. */
  key: string;
  kind: LineKind;
  text: string;
}

const SHELLS = new Set(["shell", "bash", "powershell", "run_command", "run_shell_command"]);
/** The answer to an approval request; null when there was none. */
export function decisionWords(decision: "accept" | "accept_for_session" | "decline" | null): string | null {
  switch (decision) {
    case "accept":
      return t("allowed once", "diizinkan sekali");
    case "accept_for_session":
      return t("allowed for this task", "diizinkan untuk tugas ini");
    case "decline":
      return t("denied", "ditolak");
    default:
      return null;
  }
}

const stepIds = new WeakMap<object, number>();
let lastStepId = 0;
function stepId(e: object): number {
  let id = stepIds.get(e);
  if (id === undefined) {
    id = ++lastStepId;
    stepIds.set(e, id);
  }
  return id;
}

function plain(text: string): string {
  return text.replace(/<mandor-result>[\s\S]*?<\/mandor-result>/g, "").trim();
}

function split(text: string): string[] {
  return text.replace(/\r\n/g, "\n").replace(/\n+$/, "").split("\n");
}

/** Whether the last of the messages, together, say `text`: a final that repeats them. */
function endsIn(messages: string[], text: string): boolean {
  let tail = "";
  for (let i = messages.length - 1; i >= 0; i--) {
    tail = messages[i] + tail;
    if (tail.length < text.length) continue;
    const said = plain(tail);
    if (said === text) return true;
    if (said.length > text.length) break;
  }
  return false;
}

/** Whether `text` is the error again; the error's own text may be cut. */
function repeats(text: string, error: string): boolean {
  const cut = error.replace(/\.\.\.$/, "");
  return cut === error ? text === error : text.startsWith(cut);
}

/** The lines a step draws at least, to know how far back to read. */
function weight(e: AgentEvent): number {
  switch (e.type) {
    case "message":
      return e.text ? plain(e.text).split("\n").length : 0;
    case "reasoning":
      return e.text.trim() ? 1 : 0;
    case "tool_call":
    case "file_change":
    case "error":
    case "approval_request":
    case "approval_resolved":
    case "next_run":
    case "steered":
      return 1;
    case "tool_result":
      return e.output || !e.ok ? 1 : 0;
    default:
      return 0;
  }
}

interface Block {
  head: Line[];
  result: Line[];
  id?: string;
  shell: boolean;
  open: boolean;
}

/**
 * A task's steps as terminal lines, at most `limit`. Only the newest steps that fill the
 * limit are read. A result is written under its call: by `call_id`, and without one under
 * the oldest open call.
 */
export function linesOf(steps: AgentEvent[], limit = TILE_LINES): Line[] {
  if (limit <= 0) return [];
  let start = steps.length;
  for (let found = 0; start > 0 && found < limit; start--) found += weight(steps[start - 1]!);

  const blocks: Block[] = [];
  let open: Block[] = [];
  /** The messages of this run, and its last error: a final may repeat them. */
  let messages: string[] = [];
  let failed: string | null = null;

  for (let i = start; i < steps.length; i++) {
    const e = steps[i]!;
    const id = stepId(e);
    const lines = (kind: LineKind, text: string, first = "", rest = first): Line[] =>
      split(text).map((t, n) => ({ key: `${id}:${n}`, kind, text: (n ? rest : first) + t }));
    const add = (head: Line[]): Block => {
      const block: Block = { head, result: [], shell: false, open: false };
      blocks.push(block);
      return block;
    };
    const diff = (text: string | undefined): Line[] =>
      text
        ? split(text)
            .slice(0, DIFF_LINES)
            .map((t, n) => ({
              key: `${id}:d${n}`,
              kind: t.startsWith("+") ? "add" : t.startsWith("-") ? "del" : "output",
              text: t,
            }))
        : [];
    switch (e.type) {
      case "message": {
        messages.push(e.text);
        const text = plain(e.text);
        if (text) add(lines("text", text));
        break;
      }
      case "reasoning":
        if (e.text.trim()) add(lines("reasoning", e.text.trim()));
        break;
      case "tool_call": {
        const shell = SHELLS.has(e.name.toLowerCase());
        const command = shell ? e.detail || e.name : e.detail ? `${e.name} ${e.detail}` : e.name;
        const block = add([...lines("tool", command, shell ? "$ " : "", "  "), ...diff(e.diff)]);
        block.id = e.call_id;
        block.shell = shell;
        block.open = true;
        open.push(block);
        break;
      }
      case "tool_result": {
        // An id without a call here belongs to a call that was trimmed: it takes no other one.
        const at = e.call_id ? open.findIndex((b) => b.id === e.call_id) : open.findIndex((b) => b.open);
        const call = at >= 0 ? open.splice(at, 1)[0] : undefined;
        const out: Line[] = [];
        if (e.output) {
          if (call?.shell) out.push(...lines("output", split(e.output.text).slice(-OUTPUT_LINES).join("\n")));
          else out.push({ key: `${id}:n`, kind: "output", text: t(counted(e.output.lines, "line", "lines"), `${e.output.lines} baris`) });
        }
        if (!e.ok) out.push({ key: `${id}:bad`, kind: "bad", text: t("failed", "gagal") });
        if (call) {
          call.open = false;
          call.result = out;
        } else {
          add(out);
        }
        break;
      }
      case "file_change":
        add([...lines("tool", `± ${e.change} ${e.path}`), ...diff(e.diff)]);
        break;
      case "error":
        failed = e.message;
        add(lines("bad", e.message, "! ", "  "));
        break;
      case "approval_request":
        add(
          lines(
            "warn",
            e.command ?? (e.kind === "paid_run" ? t("use a paid API", "memakai API berbayar") : e.kind === "file_change" ? t("write a file", "menulis file") : t("command", "perintah")),
            t("? asks permission: ", "? minta izin: "),
            "  ",
          ),
        );
        break;
      case "approval_resolved":
        add(lines("note", decisionWords(e.decision) ?? t("not answered", "tidak dijawab"), t("? permission: ", "? izin: ")));
        break;
      case "next_run":
        // The calls of the run before never get a result.
        open = [];
        messages = [];
        failed = null;
        add(lines("note", `↻ ${t("Attempt", "Percobaan")} ${e.number}: ${e.worker}. ${e.reason}`));
        break;
      case "steered":
        add(lines(e.accepted ? "goal" : "bad", e.text, e.accepted ? "> " : t("> (refused) ", "> (ditolak) "), "  "));
        break;
      case "final": {
        const text = plain(e.text);
        if (!text || endsIn(messages, text)) break;
        if (e.is_error && failed !== null && repeats(text, failed)) break;
        add(lines(e.is_error ? "bad" : "text", text));
        break;
      }
    }
  }
  return blocks.flatMap((b) => [...b.head, ...b.result]).slice(-limit);
}

export interface LineTask {
  id: string;
  goal: string;
  steps: AgentEvent[];
  phase: "queued" | "running" | "done";
  /** The run status once done, else the phase. */
  status: string;
  durationMs: number | null;
  /** Who did it, for a tile that does not say so itself. */
  who?: string;
}

/** A run state in words; an unknown state stays as it is. */
export function stateWords(state: string): string {
  switch (state) {
    case "queued":
      return t("queued", "antre");
    case "running":
      return t("running", "berjalan");
    case "ok":
      return t("done", "selesai");
    case "failed":
      return t("failed", "gagal");
    case "timeout":
      return t("timed out", "melewati batas waktu");
    case ASKS:
      return t("needs your answer", "butuh jawabanmu");
    case ANSWERED:
      return t("asked a question", "bertanya");
    case "cancelled":
      return t("stopped", "dihentikan");
    case "denied":
      return t("denied", "ditolak");
    case "unavailable":
      return t("could not run", "tidak bisa dijalankan");
    default:
      return state;
  }
}

/** The CLI to sign in to, when this helper needs its login and detection says none is saved. */
export function loginNeeded(helper: Helper | null, detection: Detection | null): CliId | null {
  const h = helper;
  if (!h || h.auth !== "subscription" || h.provider || (h.cli !== "claude" && terminalAuth(h.cli) !== "subscription")) return null;
  return detection?.clis.find((c) => c.cli === h.cli)?.saved_login === false ? h.cli : null;
}

/** A worker's state in a word, with the tone of its dot. */
export function tileState(s: {
  approval?: boolean;
  running?: boolean;
  queued?: boolean;
  login?: "needed" | "signing" | null;
  /** The state of its last task. */
  last?: string;
}): { tone: Tone; word: string } {
  if (s.approval) return { tone: "warn", word: t("needs permission", "butuh izin") };
  if (s.running) return { tone: "work", word: stateWords("running") };
  if (s.queued) return { tone: "muted", word: stateWords("queued") };
  if (s.login) {
    return { tone: "warn", word: s.login === "signing" ? t("signing in", "sedang masuk") : t("not signed in", "belum masuk") };
  }
  if (s.last) return { tone: taskStatus(s.last, null).tone, word: stateWords(s.last) };
  return { tone: "ok", word: t("ready", "siap") };
}

/** The tasks of one tile one after the other, the newest at the bottom, at most `limit` lines. */
export function tileLines(tasks: LineTask[], clock: (ms: number) => string, limit = TILE_LINES): Line[] {
  const parts: Line[][] = [];
  let left = limit;
  // Newest first, so that older tasks are not read once the tile is full.
  for (let i = tasks.length - 1; i >= 0 && left > 0; i--) {
    const task = tasks[i]!;
    const goal: Line[] = split(task.who ? `${task.goal}  (${task.who})` : task.goal).map((text, n) => ({
      key: `${task.id}:g${n}`,
      kind: "goal",
      text: (n ? "  " : "> ") + text,
    }));
    const body = linesOf(task.steps, left);
    const end = (kind: LineKind, text: string): Line => ({ key: `${task.id}:end`, kind, text });
    let last: Line | null = null;
    if (task.phase === "done") {
      const word = stateWords(task.status);
      const took = task.durationMs === null ? "" : ` · ${clock(task.durationMs)}`;
      const kind = task.status === "ok" ? "ok" : ["cancelled", ASKS, ANSWERED].includes(task.status) ? "note" : "bad";
      last = end(kind, word.charAt(0).toUpperCase() + word.slice(1) + took);
    } else if (task.phase === "queued") {
      last = end("note", t("Queued, waiting its turn…", "Antre, menunggu giliran…"));
    } else if (!body.length) {
      last = end("note", t("Waiting for the first output…", "Menunggu keluaran pertama…"));
    }
    const part = [...goal, ...body, ...(last ? [last] : [])];
    left -= part.length;
    parts.push(part);
  }
  return parts.reverse().flat().slice(-limit);
}

/**
 * Sizes as shares that add up to 1, none under `min` of `total` pixels. Equal shares when
 * the minimums do not fit (the column scrolls then) or a size is not a positive number.
 */
export function clampSizes(sizes: number[], total: number, min: number): number[] {
  const n = sizes.length;
  if (!n) return [];
  const equal = sizes.map(() => 1 / n);
  const floor = total > 0 ? min / total : 0;
  if (floor * n >= 1 || !sizes.every((s) => Number.isFinite(s) && s > 0)) return equal;
  const atFloor = new Set<number>();
  for (;;) {
    const weight = sizes.reduce((sum, s, i) => (atFloor.has(i) ? sum : sum + s), 0);
    const free = 1 - atFloor.size * floor;
    const out = sizes.map((s, i) => (atFloor.has(i) ? floor : (s / weight) * free));
    const before = atFloor.size;
    out.forEach((s, i) => s < floor - 1e-9 && atFloor.add(i));
    if (atFloor.size === before) return out;
  }
}

/** Divider `index` moved by `delta` (a share): only the two tiles beside it change. */
export function moveDivider(sizes: number[], index: number, delta: number, total: number, min: number): number[] {
  const pair = (sizes[index] ?? 0) + (sizes[index + 1] ?? 0);
  const floor = total > 0 ? min / total : 0;
  if (index < 0 || index + 1 >= sizes.length || pair < 2 * floor) return sizes;
  const first = Math.min(pair - floor, Math.max(floor, sizes[index]! + delta));
  return sizes.map((s, i) => (i === index ? first : i === index + 1 ? pair - first : s));
}

/** Approvals and the user's messages are never dropped, and neither is what closes them. */
const KEPT = new Set<AgentEvent["type"]>(["approval_request", "approval_resolved", "next_run", "steered"]);

/** Puts `changed` where the step at `at` was; a tile keeps its rows. */
function replace(steps: AgentEvent[], at: number, changed: AgentEvent) {
  const id = stepId(steps[at]!);
  steps[at] = changed;
  // Read it back: a Svelte state array hands out its own object for it.
  stepIds.set(steps[at]!, id);
}

/**
 * Appends a piece of a streamed message to the message it belongs to, when nothing that
 * draws a line came after that one. False when the piece starts a message of its own.
 */
function joinPiece(steps: AgentEvent[], piece: Extract<AgentEvent, { type: "message" }>): boolean {
  for (let i = steps.length - 1; i >= 0; i--) {
    const e = steps[i]!;
    if (e.type === "message") {
      if (e.part_of !== piece.part_of) return false;
      replace(steps, i, { ...e, text: e.text + piece.text });
      return true;
    }
    if (weight(e) > 0) return false;
  }
  return false;
}

/**
 * Adds a step to a task's steps; a piece of a streamed message goes into that message. The
 * step that just left the newest ones loses its output and changed lines; a list far over
 * the limit comes back as a new, shorter one, so that this happens once in a while and not
 * on every step.
 */
export function appendStep(steps: AgentEvent[], event: AgentEvent): AgentEvent[] {
  if (event.type === "message" && event.part_of != null && joinPiece(steps, event)) return steps;
  steps.push(event);
  // A copy without the field: deleting it from a state proxy keeps the text in memory.
  const at = steps.length - 1 - FULL_STEPS;
  const aged = steps[at];
  if (aged?.type === "tool_result" && aged.output) {
    const { output, ...rest } = aged;
    replace(steps, at, rest);
  } else if ((aged?.type === "tool_call" || aged?.type === "file_change") && aged.diff) {
    const { diff, ...rest } = aged;
    replace(steps, at, rest);
  }
  if (steps.length <= MAX_STEPS + STEP_SLACK) return steps;
  let drop = steps.length - MAX_STEPS;
  return steps.filter((e) => {
    if (drop <= 0 || KEPT.has(e.type)) return true;
    drop--;
    return false;
  });
}
