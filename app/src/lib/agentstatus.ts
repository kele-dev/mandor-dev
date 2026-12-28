// The status reports a program sends about itself (OSC 7501): the only thing Mandor reads
// from a terminal, never the screen.
// Pure functions: no Svelte, no DOM, so node can test them (tests/agentstatus.test.mjs).
import { t } from "./i18n.ts";
import type { Tone } from "./tasks.ts";

export type AgentState = "idle" | "working" | "done" | "blocked" | "error";
export type BlockedKind = "permission" | "question" | "auth";
export interface AgentReport {
  state: AgentState;
  kind: BlockedKind | null;
}
/** Reports by id; the program's own record has the id "". */
export type AgentReports = ReadonlyMap<string, AgentReport>;

/** A program keeps at most this many records; the oldest goes first. */
const MAX_RECORDS = 256;
const STATES: readonly AgentState[] = ["idle", "working", "done", "blocked", "error"];
const KINDS: readonly BlockedKind[] = ["permission", "question", "auth"];
/** The answer to a query: the states and kinds this window knows. */
export const STATUS_ANSWER = "\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";

function isState(word: string | undefined): word is AgentState {
  return (STATES as readonly string[]).includes(word ?? "");
}

function isKind(word: string | undefined): word is BlockedKind {
  return (KINDS as readonly string[]).includes(word ?? "");
}

/** The `key=value` parts of a report; each splits at its first "=", the others are ignored. */
function fields(data: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const part of data.split(":")) {
    const at = part.indexOf("=");
    if (at >= 0) out.set(part.slice(0, at), part.slice(at + 1));
  }
  return out;
}

export function isStatusQuery(data: string): boolean {
  return data === "?";
}

/** Applies one report; a report that makes no sense gives back the same map. */
export function applyReport(reports: AgentReports, data: string): AgentReports {
  const f = fields(data);
  const state = f.get("state");
  const id = f.get("id") ?? "";
  if (state === "clear") {
    if (!id) return new Map();
    const next = new Map<string, AgentReport>();
    for (const [key, report] of reports) {
      if (key !== id && !key.startsWith(`${id}/`)) next.set(key, report);
    }
    return next;
  }
  if (!isState(state)) return reports;
  const word = f.get("kind");
  const kind: BlockedKind | null = state === "blocked" && isKind(word) ? word : null;
  // Delete first, so that a record that is reported again moves to the newest place.
  const next = new Map(reports);
  next.delete(id);
  next.set(id, { state, kind });
  const oldest = next.keys().next().value;
  if (next.size > MAX_RECORDS && oldest !== undefined) next.delete(oldest);
  return next;
}

/** What the window shows for the program: its own record, else the first blocked one. */
export function activeReport(reports: AgentReports): AgentReport | null {
  const own = reports.get("");
  if (own) return own;
  for (const report of reports.values()) {
    if (report.state === "blocked") return report;
  }
  return null;
}

/** The report that needs the user most, by state order; null when there is none. */
export function urgentReport(reports: (AgentReport | null)[]): AgentReport | null {
  for (const state of ["blocked", "error", "working", "done", "idle"] as const) {
    const found = reports.find((r) => r?.state === state);
    if (found) return found;
  }
  return null;
}

/** The words that say what a report is. */
export function reportWords(r: AgentReport): string {
  switch (r.state) {
    case "working":
      return t("Working", "Bekerja");
    case "blocked":
      switch (r.kind) {
        case "permission":
          return t("Needs your permission", "Butuh izinmu");
        case "question":
          return t("Has a question for you", "Bertanya kepadamu");
        case "auth":
          return t("Needs you to sign in", "Perlu kamu login");
        default:
          return t("Waiting for you", "Menunggumu");
      }
    case "done":
      return t("Done", "Selesai");
    case "idle":
      return t("Ready", "Siap");
    case "error":
      return t("Stopped with an error", "Berhenti karena galat");
  }
}

export function reportTone(r: AgentReport): Tone {
  switch (r.state) {
    case "working":
      return "work";
    case "blocked":
      return "warn";
    case "done":
      return "ok";
    case "idle":
      return "ok";
    case "error":
      return "bad";
  }
}

export interface TerminalInfo {
  state: "starting" | "running" | "exited" | "failed";
  /** The exit code, null when unknown. */
  code: number | null;
  report: AgentReport | null;
}

export interface Signal {
  tone: Tone;
  words: string;
}

/** What the bar of a terminal says. How it ended wins over an old report. */
export function terminalSignal({ state, code, report }: TerminalInfo): Signal {
  switch (state) {
    case "starting":
      return { tone: "muted", words: t("Starting…", "Menjalankan…") };
    case "running":
      return report
        ? { tone: reportTone(report), words: reportWords(report) }
        : { tone: "work", words: t("Running", "Berjalan") };
    case "exited":
      return { tone: code !== null && code !== 0 ? "bad" : "muted", words: t("Ended", "Berakhir") };
    case "failed":
      return { tone: "bad", words: t("Failed", "Gagal") };
  }
}

/**
 * The mark on the Terminal tab for a folder's terminals; null when none runs or is broken.
 * A sign-in counts only while it runs.
 */
export function terminalsSignal(terminals: (TerminalInfo & { login: unknown })[]): Signal | null {
  const live = terminals.filter((s) => s.state === "starting" || s.state === "running");
  const report = urgentReport(live.map((s) => s.report));
  if (report && (report.state === "blocked" || report.state === "error")) {
    return { tone: reportTone(report), words: reportWords(report) };
  }
  const broken = terminals.find((s) => !s.login && !live.includes(s) && terminalSignal(s).tone === "bad");
  if (broken) {
    const words =
      broken.state === "failed" ? t("failed", "gagal") : t("ended with an error", "berakhir dengan galat");
    return { tone: "bad", words };
  }
  if (!live.length) return null;
  return report
    ? { tone: reportTone(report), words: reportWords(report) }
    : { tone: "work", words: t("running", "berjalan") };
}
