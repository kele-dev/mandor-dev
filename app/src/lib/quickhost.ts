// The main window's side of the box for a quick task: it says what can be chosen and sends what comes.
import { emitTo, listen } from "@tauri-apps/api/event";
import { errorText, folderName, helperWrites } from "./api";
import { lang, mentionLabel, t } from "./i18n";
import { DONE, HELLO, OPEN, SEND, STATE, readyToSend, type QuickDone, type QuickState, type QuickTask } from "./quick";
import { cliMentions, receiver } from "./recipient";
import { store } from "./store.svelte";

function teamOf(folder: string) {
  const project = store.projects.find((p) => p.path === folder);
  const team = store.teams.teams.find((x) => x.id === project?.team_id);
  return project && team ? { project, team, agents: store.mentionsOf(team.id) } : null;
}

function stateNow(): QuickState {
  const folders = [...store.projects].sort((a, b) => Number(b.path === store.current) - Number(a.path === store.current));
  return {
    lang: lang(),
    folders: folders.flatMap(({ path }) => {
      const found = teamOf(path);
      const entries = store.allEntries[path] ?? [];
      return found ? [{ path, name: folderName(path), agents: found.agents, last: receiver({ pick: null, entries, mark: 0, team: found.agents }) }] : [];
    }),
  };
}

async function send(task: QuickTask): Promise<string | null> {
  const found = teamOf(task.folder);
  if (!found) return t("This folder has no team any more.", "Folder ini sudah tidak punya Tim.");
  const { project, team, agents } = found;
  const writes = (agent: string) => {
    const helper = team.helpers[agents.indexOf(agent)];
    return !!helper && helperWrites(helper);
  };
  const ready = readyToSend(task, { agents, byCli: cliMentions(team.helpers, agents), writes, readOnly: project.write_mode === "read_only" });
  if ("problem" in ready) return ready.problem;
  try {
    await store.send(ready.agent, ready.goal, ready.scope, undefined, task.folder);
    return null;
  } catch (e) {
    return errorText(e);
  }
}

/** Listens for as long as the window lives. */
export async function hostQuickTasks(): Promise<() => void> {
  const stops = await Promise.all([
    listen(HELLO, () => void emitTo("quick", STATE, stateNow())),
    listen<QuickTask>(SEND, ({ payload }) => void send(payload).then((problem) => emitTo("quick", DONE, { problem } satisfies QuickDone))),
    listen<QuickTask | null>(OPEN, ({ payload }) => {
      if (!payload || !store.projects.some((p) => p.path === payload.folder)) return;
      // What was already written there stays.
      const before = store.drafts[payload.folder]?.trimEnd();
      const line = /^[@/]/.test(payload.text.trim()) || !payload.agent ? payload.text : `@${mentionLabel(payload.agent)} ${payload.text}`;
      if (payload.text.trim()) store.setDraft(payload.folder, before ? `${before}\n${line}` : line);
      store.centerTab = "chat";
      void store.selectProject(payload.folder);
    }),
  ]);
  return () => stops.forEach((stop) => stop());
}
