// What an agent still needs before it can work, from what detection found on this computer.
// Pure functions: no Svelte, so node can test them (tests/ready.test.mjs).
import type { AgentSpec, Detection, ProviderView, Team, Template } from "./api.ts";
import { t } from "./i18n.ts";

export type Need = "ready" | "install" | "login" | "mode";
export interface AgentState {
  need: Need;
  /** Rust's explanation of the login mode, in the window's language. */
  text: string | null;
}

/** null while nothing is known yet. */
export function agentState(
  a: AgentSpec,
  d: Detection | null,
  isMain = false,
  providers: ProviderView[] = [],
): AgentState | null {
  if (!d) return null;
  const worker = d.report.workers.find((w) => w.cli === a.cli);
  if (!worker?.installed) return { need: "install", text: null };
  // With a custom provider only its key counts, not the CLI's own logins.
  if (a.provider) {
    const provider = providers.find((p) => p.id === a.provider);
    if (!provider) return { need: "mode", text: t("This provider no longer exists", "Provider ini sudah tidak ada") };
    if (a.cli === "omp" && !worker.enabled) {
      return { need: "mode", text: t("omp is experimental and off: turn it on in Settings", "omp masih percobaan dan mati: nyalakan di Pengaturan") };
    }
    if (provider.stored || provider.in_env || provider.local) return { need: "ready", text: null };
    return { need: "mode", text: t("This provider has no key yet", "Provider ini belum punya key") };
  }
  const cli = d.clis.find((c) => c.cli === a.cli);
  if (a.auth === "subscription") {
    if (cli?.saved_login === false) return { need: "login", text: null };
    // The refusal in `modes` is about helpers; the user runs the main agent.
    if (isMain) return { need: "ready", text: null };
  }
  const mode = cli?.modes.find((m) => m.auth === a.auth);
  return { need: mode && !mode.usable ? "mode" : "ready", text: mode?.text ?? null };
}

const COST: Record<Need, number> = { install: 3, login: 1, mode: 1, ready: 0 };

/**
 * The template that needs the least extra setup; the first one of equals. Agents of one CLI
 * share its program and login, so the same need of a CLI counts once.
 */
export function bestTemplate(templates: Template[], d: Detection | null): Template | null {
  const cost = ({ team }: Template) => {
    const needs = new Map<string, number>();
    [team.main, ...team.helpers].forEach((a, i) => {
      const s = agentState(a, d, i === 0);
      if (s) needs.set(`${a.cli} ${s.need}`, COST[s.need]);
    });
    return [...needs.values()].reduce((sum, n) => sum + n, 0);
  };
  let best: Template | null = null;
  for (const tpl of templates) if (!best || cost(tpl) < cost(best)) best = tpl;
  return best;
}

/** Whether helper `index` may be offered the user's own Codex login instead of an API key. */
export function canUseLogin(team: Team, index: number, d: Detection | null): boolean {
  const h = team.helpers[index];
  if (!d || !h || h.provider || h.cli !== "codex" || h.auth !== "api_key" || agentState(h, d)?.need !== "mode") return false;
  const codex = d.clis.find((c) => c.cli === "codex");
  return codex?.saved_login === true && codex.modes.some((m) => m.auth === "subscription" && m.usable);
}
