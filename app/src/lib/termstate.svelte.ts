// What the window shows about the terminal panel, without loading the terminal itself
// (xterm.js loads the first time a terminal opens).
import { urgentReport, type AgentReport } from "./agentstatus";
import type { TrackedTerminal } from "./taskterm";

export type TermState = "starting" | "running" | "exited" | "failed";

export interface TermStatus {
  project: string;
  /** The stored name of the team's agent: "utama" or a helper's mention. */
  agent: string;
  state: TermState;
  cliName: string | null;
  auth: string | null;
  /** Why it could not start. */
  message: string | null;
  /** How it ended: its exit code, null when unknown. */
  code: number | null;
  /** What the program says about itself. */
  report: AgentReport | null;
  /** It goes on when Mandor is closed. */
  survives: boolean;
  /** Why it does not, when something went wrong. */
  note: string | null;
}

/** Shown state per terminal, by a key of this window. */
export const termStatus: Record<number, TermStatus> = $state({});

/** The terminals that tasks run in, by terminal number; apart from the user's own. */
export const taskTerms: Record<number, TrackedTerminal> = $state({});

/** The keys of the folder's terminals, oldest first. */
export function termKeys(project: string): number[] {
  return Object.keys(termStatus)
    .map(Number)
    .filter((key) => termStatus[key]?.project === project)
    .sort((a, b) => a - b);
}

const isLive = (s: TermStatus) => s.state === "starting" || s.state === "running";

function live(project: string): TermStatus[] {
  return termKeys(project)
    .map((key) => termStatus[key]!)
    .filter(isLive);
}

/** Every folder's terminals that start or run. */
export function openTerminals(): TermStatus[] {
  return Object.values(termStatus).filter(isLive);
}

/** True while one of the folder's programs starts or runs. */
export function termRunning(project: string | null): boolean {
  return !!project && live(project).length > 0;
}

/** The report of the folder's running terminals that needs the user most. */
export function termReport(project: string | null): AgentReport | null {
  return project ? urgentReport(live(project).map((s) => s.report)) : null;
}

/** True when a key event comes from inside a terminal, so the window's shortcuts leave it alone. */
export function fromTerminal(e: Event): boolean {
  const t = e.target;
  return t instanceof Element && !!t.closest(".xterm");
}
