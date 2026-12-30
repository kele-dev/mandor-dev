// The three choices that make a new team: the main agent, who writes, who checks.
// Pure functions: no Svelte, so node can test them (tests/newteam.test.mjs).
import { authLabel, CLI_NAMES, type AgentSpec, type AuthMode, type Choice, type Choices, type Detection, type Helper, type Team, type Template } from "./api.ts";
import { t } from "./i18n.ts";
import { agentState, bestTemplate } from "./ready.ts";

export type Part = "main" | "writer" | "checker";
export interface Picked {
  main: Choice;
  writer: Choice | null;
  checker: Choice | null;
}

export const NOBODY = "none";
export const keyOf = (c: Choice | null) => (c ? `${c.cli} ${c.auth}${c.in_terminal ? " terminal" : ""}` : NOBODY);
export const choiceLabel = (c: Choice) =>
  `${CLI_NAMES[c.cli]} · ${authLabel(c.auth)}${c.in_terminal ? t(", in a terminal", ", di terminal") : ""}`;

const spec = (c: Choice): AgentSpec => ({ cli: c.cli, auth: c.auth, model: null });
const helper = (role: "coder" | "reviewer", c: Choice): Helper => ({ role, ...spec(c), ...(c.in_terminal && { in_terminal: true }) });

/** The team of the three choices, named after its programs; `taken` are the names there are. */
export function teamOf(p: Picked, taken: string[] = []): Team {
  const programs = [...new Set([p.main, p.writer, p.checker].flatMap((c) => (c ? [CLI_NAMES[c.cli]] : [])))].join(" + ");
  let name = programs;
  for (let n = 2; taken.includes(name); n++) name = `${programs} ${n}`;
  return {
    schema: "mandor.team/v0",
    id: "",
    name,
    main: spec(p.main),
    helpers: [...(p.writer ? [helper("coder", p.writer)] : []), ...(p.checker ? [helper("reviewer", p.checker)] : [])],
  };
}

/** The three choices of a team, or null when it holds more than those. */
export function pickedOf({ main, helpers }: Team): Picked | null {
  if ([main, ...helpers].some((a) => a.model || a.effort || a.provider)) return null;
  const picked: Picked = { main: { cli: main.cli, auth: main.auth, in_terminal: false }, writer: null, checker: null };
  for (const h of helpers) {
    const part = h.role === "coder" ? "writer" : h.role === "reviewer" ? "checker" : null;
    if (!part || picked[part]) return null;
    picked[part] = { cli: h.cli, auth: h.auth, in_terminal: h.in_terminal ?? false };
  }
  return picked;
}

/** What a new team starts with: the example that needs the least on this computer and holds nothing but the three. */
export function suggested(templates: Template[], choices: Choices, d: Detection | null): Picked | null {
  const fits = templates.filter((x) => pickedOf(x.team));
  const main = choices.main.find((c) => c.auth === "api_key"), other = (c: Choice) => c.auth === "api_key" && c.cli !== main?.cli;
  const writer = choices.writer.find(other) ?? null, checker = choices.checker.find(other);
  // Every example has a subscription in it; who has keys only is not left with those.
  if (main && checker) fits.push({ id: "", name: "", description: "", team: teamOf({ main, writer, checker }) });
  const best = bestTemplate(fits, d);
  return best && pickedOf(best.team);
}

/** The choices for one place, those that can start now first. Nobody is one as long as another agent is left. */
export function optionsFor(part: Part, picked: Picked, choices: Choices, d: Detection | null) {
  const all = choices[part];
  const now = picked[part];
  // One that the rules no longer allow is still shown, so that it can be left.
  const list = now && !all.some((c) => keyOf(c) === keyOf(now)) ? [now, ...all] : all;
  const ready = (c: Choice) => agentState(spec(c), d, part === "main")?.need === "ready";
  const option = (c: Choice) => ({ value: keyOf(c), label: choiceLabel(c) });
  const groups = [
    { label: t("Ready on this computer", "Siap di komputer ini"), options: list.filter(ready).map(option) },
    { label: t("Needs a step first", "Perlu disiapkan dulu"), options: list.filter((c) => !ready(c)).map(option) },
  ].filter((g) => g.options.length);
  const other = part === "writer" ? picked.checker : picked.writer;
  return part !== "main" && other ? [{ value: NOBODY, label: t("Nobody", "Tidak ada") }, ...groups] : groups;
}

export function choose(picked: Picked, part: Part, value: string, choices: Choices): Picked {
  const next = value === NOBODY ? null : (choices[part].find((c) => keyOf(c) === value) ?? picked[part]);
  return part === "main" && !next ? picked : ({ ...picked, [part]: next } as Picked);
}

/** The same place with another login, for the button "Use my Codex login". */
export const withLogin = (picked: Picked, index: number, auth: AuthMode): Picked => {
  const part = index === 0 && picked.writer ? "writer" : "checker";
  return { ...picked, [part]: { ...picked[part]!, auth, in_terminal: false } };
};
