// The words between the box for a quick task and the main window, and what may be sent from it.
// Pure functions: no Svelte, no DOM, so node can test them (tests/quick.test.mjs).
import type { Lang } from "./i18n.ts";
import { mentionLabel, t } from "./i18n.ts";
import { asksFirst, inspectScope, parseLine, scopeOf } from "./recipient.ts";

/** The box asks for `STATE` each time it opens, and the main window answers what it can choose from. */
export const HELLO = "mandor://quick-hello";
export const STATE = "mandor://quick-state";
export const SEND = "mandor://quick-send";
export const DONE = "mandor://quick-done";
/** Goes on in the main window with what was written. */
export const OPEN = "mandor://quick-open";

export interface QuickFolder {
  path: string;
  name: string;
  agents: string[];
  /** Who got the last message there. */
  last: string | null;
}
export interface QuickState {
  lang: Lang;
  /** The folders with a team; the one that is open in the main window first. */
  folders: QuickFolder[];
}
export interface QuickTask {
  folder: string;
  agent: string;
  text: string;
}
export interface QuickDone {
  /** Null when it was sent. */
  problem: string | null;
}

/** What is known of the folder and its team in the main window. */
export interface QuickRules {
  agents: string[];
  byCli: ReadonlyMap<string, string>;
  writes: (agent: string) => boolean;
  readOnly: boolean;
}

/**
 * The message as the conversation would send it, or why it cannot go from here: whatever the
 * conversation asks a question about is asked there.
 */
export function readyToSend(task: Omit<QuickTask, "folder">, rules: QuickRules): { agent: string; goal: string; scope: string[] } | { problem: string } {
  const line = task.text.trim();
  if (line.startsWith("/")) return { problem: t("Commands work in the window of Mandor only.", "Perintah hanya bisa dipakai di jendela Mandor.") };
  const p = parseLine(line, rules.agents, rules.byCli);
  if (p.unknown !== null) {
    const names = rules.agents.map((m) => `@${mentionLabel(m)}`).join(", ");
    return { problem: t(`There is no agent @${p.unknown} in this team. Choices: ${names}.`, `Tidak ada agen @${p.unknown} di Tim ini. Pilihannya: ${names}.`) };
  }
  const agent = p.agent ?? task.agent;
  if (agent === "utama") return { problem: t("You type to the main agent yourself, in the Terminal tab.", "Kepada agen utama kamu mengetik sendiri, di tab Terminal.") };
  if (!rules.agents.includes(agent)) return { problem: t("Choose who should do it.", "Pilih siapa yang mengerjakan.") };
  if (!p.goal.trim()) return { problem: t("Write what should be done.", "Tulis apa yang dikerjakan.") };
  if (!rules.writes(agent)) return { agent, goal: p.goal, scope: [] };
  if (rules.readOnly) return { problem: t(`This folder is set to read only, and @${mentionLabel(agent)} changes files.`, `Folder ini diatur baca saja, sedangkan @${mentionLabel(agent)} mengubah file.`) };
  const scope = inspectScope(p.goal, rules.agents, rules.byCli);
  if (scope.issue) return { problem: scope.issue };
  if (asksFirst(scope)) return { problem: t("Mandor has to ask first which files may change. Open it in Mandor.", "Mandor perlu bertanya dulu file mana yang boleh diubah. Buka di Mandor.") };
  return { agent, goal: p.goal, scope: scopeOf(scope) };
}

/** Where a new quick task goes: where the last one went, else the folder and agent used last. */
export function startAt(state: QuickState, before: { folder: string; agent: string } | null): { folder: string; agent: string } | null {
  const folder = state.folders.find((f) => f.path === before?.folder) ?? state.folders[0];
  if (!folder) return null;
  const agent = [before?.folder === folder.path ? before.agent : null, folder.last, folder.agents[0]].find((a) => a && folder.agents.includes(a));
  return { folder: folder.path, agent: agent ?? "" };
}

/**
 * Builds the composer draft when handing a quick task to the main window.
 * Replaces any different existing draft so an earlier `@other` or `/cmd` cannot hijack it,
 * returning the replaced text so the caller can preserve it in composer history.
 */
export function draftForOpen(
  existing: string | undefined,
  task: Pick<QuickTask, "agent" | "text">,
): { draft: string; displaced: string | null } {
  const text = task.text.trim();
  const before = existing?.trim() ?? "";
  if (!text) return { draft: existing ?? "", displaced: null };
  const line = /^[@/]/.test(text) || !task.agent ? text : `@${mentionLabel(task.agent)} ${text}`;
  const displaced = before && before !== line ? before : null;
  return { draft: line, displaced };
}
