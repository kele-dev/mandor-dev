// What the window keeps of the conversations between two starts. Its storage has little room (about 5 million
// letters for all folders together), so long messages are kept short there: spec.json of the task has all of it.
// Pure functions: node tests them (tests/stored.test.mjs).

interface Kept {
  task_id: string;
  goal: string;
  agent: string;
  created: number;
  /** Only the start of the message was kept. */
  cut?: true;
}

/** The letters of a message that are kept with the conversation. */
export const GOAL_KEPT = 2000;
/** The letters of all lines together that the arrow up brings back after a start, per folder. */
export const HISTORY_KEPT = 50_000;
const HISTORY_LINES = 100;
/** Tasks that must stay may make the list longer than usual, but not without an end. */
const STAY_FACTOR = 5;

/** The saved entries that can be used, each task once. An older version or a damaged file may hold others. */
export function readable<E extends Kept>(saved: unknown): E[] {
  if (!Array.isArray(saved)) return [];
  const ids = new Set<string>();
  return saved.filter((e): e is E => {
    const ok = !!e && typeof e === "object" && [e.task_id, e.goal, e.agent].every((x) => typeof x === "string") && isTime(e.created) && !ids.has(e.task_id);
    if (ok) ids.add(e.task_id);
    return ok;
  });
}

const isTime = (ms: unknown) => typeof ms === "number" && !Number.isNaN(new Date(ms).getTime());

/** The entry as it is saved. */
export function toStore<E extends Kept>(e: E): E {
  return e.cut || e.goal.length <= GOAL_KEPT ? e : { ...e, goal: e.goal.slice(0, GOAL_KEPT), cut: true };
}

/** The newest `max` entries, and older ones that must `stay` because they are not over yet. */
export function keepNewest<E extends Kept>(list: E[], max: number, stay: (e: E) => boolean): E[] {
  if (list.length <= max) return list;
  const from = list.length - max;
  return list.filter((e, i) => i >= from || stay(e)).slice(-max * STAY_FACTOR);
}

/** The newest lines that fit; the very last one always stays. */
export function keepHistory(lines: string[]): string[] {
  let room = HISTORY_KEPT;
  const kept: string[] = [];
  for (const line of lines.slice(-HISTORY_LINES).reverse()) {
    if (kept.length && line.length > room) continue;
    room -= line.length;
    kept.push(line);
  }
  return kept.reverse();
}

/** Saves a value; false when there is no room for it. The window goes on without it. */
export function keep(key: string, value: string): boolean {
  try {
    localStorage.setItem(key, value);
    return true;
  } catch {
    return false;
  }
}

/** How the keys of well-known services begin, with the letters that follow at least: the list of redact.rs. */
const KEY_STARTS: [string, number][] = [
  ["sk-", 20],
  ["sk_live_", 16],
  ["rk_live_", 16],
  ["ghp_", 30],
  ["gho_", 30],
  ["ghu_", 30],
  ["ghs_", 30],
  ["github_pat_", 30],
  ["glpat-", 16],
  ["xoxb-", 16],
  ["xoxp-", 16],
  ["AIza", 30],
  ["AKIA", 16],
  ["ASIA", 16],
  ["hf_", 30],
  ["npm_", 30],
];

/** The text without what looks like a key, also when it is JSON, where a line break before the key is \\n. */
export function hideKeys(text: string): string {
  return text.replace(/(?<=\\[nrt])[A-Za-z0-9_-]{20,}|(?<!\\)[A-Za-z0-9_-]{20,}/g, (word) =>
    KEY_STARTS.some(([start, rest]) => word.startsWith(start) && word.length >= start.length + rest && /\d/.test(word.slice(start.length))) ? "[key]" : word,
  );
}

const KEYS_HIDDEN = "mandor.keys-hidden";
/** Earlier versions kept messages with the keys in them. Once per computer, before the lists are read. */
export function hideOldKeys(): void {
  try {
    if (localStorage.getItem(KEYS_HIDDEN)) return;
    for (const name of Object.keys(localStorage)) {
      if (!/^mandor\.(?:conversation|history)\./.test(name)) continue;
      const text = localStorage.getItem(name) ?? "";
      const clean = hideKeys(text);
      if (clean !== text) localStorage.setItem(name, clean);
    }
    localStorage.setItem(KEYS_HIDDEN, "1");
  } catch {
    // Tried again at the next start.
  }
}

/** Runs async tasks one after another; a failure never stalls later tasks. */
export function createSerialQueue() {
  let tail: Promise<void> = Promise.resolve();
  return <T>(fn: () => Promise<T>): Promise<T> => {
    const run = tail.then(fn);
    tail = run.then(
      () => undefined,
      () => undefined,
    );
    return run;
  };
}
