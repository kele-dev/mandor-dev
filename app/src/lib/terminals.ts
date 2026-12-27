// The Terminal tab's list of agent terminals: which agents get one, what each is called and
// how many columns the list takes.
// Pure functions: no Svelte, no DOM, so node can test them (tests/terminals.test.mjs).
import type { AgentSpec, CliId, Team } from "./api";
import { mentionLabel } from "./i18n.ts";

/** Rust checks the same limit (app/src-tauri/src/terminal.rs). */
export const MAX_TERMINALS = 4;
/** Two columns need this much width, so that each terminal keeps a readable line length. */
const TWO_COLUMN_W = 760;

export interface TerminalAgent {
  agent: string;
  cli: CliId;
}

/** The CLIs the terminal runs (`panel_supports` in crates/mandor-term) and no custom provider. */
function usable(spec: AgentSpec): boolean {
  return (spec.cli === "claude" || spec.cli === "codex") && !spec.provider;
}

/** The main agent first, then each helper that has a mention; the others get no terminal. */
export function terminalAgents(team: Team | null, mentions: string[]): TerminalAgent[] {
  if (!team) return [];
  const out: TerminalAgent[] = [];
  const add = (agent: string, spec: AgentSpec) => {
    if (usable(spec)) out.push({ agent, cli: spec.cli });
  };
  add("utama", team.main);
  team.helpers.forEach((helper, i) => {
    const mention = mentions[i];
    if (mention) add(mention, helper);
  });
  return out;
}

/** "@main", then "@main 2" for the second terminal of the same agent, and so on. */
export function terminalNames(agents: string[]): string[] {
  const seen = new Map<string, number>();
  return agents.map((agent) => {
    const n = (seen.get(agent) ?? 0) + 1;
    seen.set(agent, n);
    return `@${mentionLabel(agent)}${n > 1 ? ` ${n}` : ""}`;
  });
}

export function terminalColumns(count: number, width: number): 1 | 2 {
  return count > 1 && width >= TWO_COLUMN_W ? 2 : 1;
}
