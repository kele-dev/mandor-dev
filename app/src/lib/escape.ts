// What one press of Esc does in the conversation: it closes one open thing, and stops a task only on
// a second press in the message box. Pure: tests/escape.test.mjs.

export interface EscapeState {
  repeat: boolean;
  /** The search in the history (Ctrl+R) is open. */
  searching: boolean;
  /** The list of suggestions is open. */
  list: boolean;
  /** A message that waits in the queue is being changed in the box. */
  editing: boolean;
  /** A panel above the message box is open. */
  undo: boolean;
  verify: boolean;
  /** The message box has the focus. */
  inBox: boolean;
  /** The task that Esc would stop. */
  task: string | null;
  /** The task a first press asked about, while that question stands. */
  asked: string | null;
}

export type EscapeStep = "search" | "list" | "edit" | "undo" | "verify" | "ask" | "stop" | null;

export function escapeStep(s: EscapeState): EscapeStep {
  if (s.repeat) return null;
  if (s.searching) return "search";
  if (s.list) return "list";
  if (s.editing) return "edit";
  if (s.undo) return "undo";
  if (s.verify) return "verify";
  if (!s.inBox || !s.task) return null;
  return s.asked === s.task ? "stop" : "ask";
}

/** How long the second press counts. */
export const STOP_MS = 3000;
