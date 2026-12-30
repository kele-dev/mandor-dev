// Tasks that Mandor lost because it closed while they ran or still waited. They have no result; what the
// window says about them, and which can be sent again. Pure functions: node tests them (tests/lost.test.mjs).
import type { AuthMode, CliId, WorkerResult } from "./api";

/** What is known of a lost task (engine.rs). */
export interface Lost {
  /** The agent had started; otherwise the message still waited. */
  began: boolean;
  cli: string;
  auth: string;
  model: string | null;
  /** What it was allowed to change; null when nobody knows any more. */
  scope: string[] | null;
}

/** The state of a message that waited when Mandor closed: nothing happened, so nothing failed. */
export const UNSTARTED = "unstarted";

/** A result that says what became of it, so that it stands in the conversation like every other end. */
export function lostResult(taskId: string, lost: Lost): WorkerResult {
  return {
    task_id: taskId,
    cli: lost.cli as CliId,
    model: lost.model,
    auth_mode: lost.auth as AuthMode,
    status: lost.began ? "failed" : UNSTARTED,
    error: { kind: lost.began ? "orphaned" : "not_started", message: "" },
    summary: "",
    final_text: null,
    files_changed: [],
    warnings: [],
    usage: { input_tokens: null, output_tokens: null, cache_read_tokens: null, cache_write_tokens: null, reasoning_tokens: null, cost_usd: null, cost_source: "" },
    duration_ms: 0,
  };
}

interface Waited {
  task_id: string;
  origin?: "app" | "mcp";
  verification?: unknown;
  cleared?: boolean;
  /** The user has closed the question, or took the message over by hand. */
  let_go?: boolean;
  /** Only the start of the message is known. */
  cut?: true;
}

/**
 * The messages of a folder that never got their turn, oldest first. One whose allowed part or whole text
 * is not known is left to the user, and so are the steps of a verification, which belong together.
 */
export function toResume<E extends Waited>(entries: E[], lost: Record<string, Lost | undefined>): E[] {
  return entries.filter((e) => e.origin !== "mcp" && !e.verification && !e.cleared && !e.let_go && !e.cut && lost[e.task_id]?.began === false && !!lost[e.task_id]!.scope);
}
