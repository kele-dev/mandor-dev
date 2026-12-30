// The main window's side of the box for a quick task: it says what can be chosen and sends what comes.
import { emitTo, listen } from "@tauri-apps/api/event";
import { errorText, folderName, helperWrites } from "./api";
import { lang } from "./i18n";
import {
  DONE,
  HELLO,
  OPEN,
  SEND,
  STATE,
  buildQuickState,
  openQuickTask,
  sendQuickTask,
  type QuickDone,
  type QuickState,
  type QuickTask,
} from "./quick";
import { cliMentions, receiver } from "./recipient";
import { store } from "./store.svelte";

function teamOf(folder: string) {
  const project = store.projects.find((p) => p.path === folder);
  const team = store.teams.teams.find((x) => x.id === project?.team_id);
  return project && team ? { project, team, agents: store.mentionsOf(team.id) } : null;
}

function stateNow(): QuickState {
  return buildQuickState({
    lang: lang(),
    current: store.current,
    folders: store.projects.flatMap(({ path }) => {
      const found = teamOf(path);
      const entries = store.allEntries[path] ?? [];
      return found ? [{ path, name: folderName(path), agents: found.agents, last: receiver({ pick: null, entries, mark: 0, team: found.agents }) }] : [];
    }),
  });
}

async function send(task: QuickTask): Promise<string | null> {
  return sendQuickTask(
    task,
    (folder) => {
      const found = teamOf(folder);
      if (!found) return null;
      const { project, team, agents } = found;
      const writes = (agent: string) => {
        const helper = team.helpers[agents.indexOf(agent)];
        return !!helper && helperWrites(helper);
      };
      return { agents, byCli: cliMentions(team.helpers, agents), writes, readOnly: project.write_mode === "read_only" };
    },
    (ready, folder) => store.send(ready.agent, ready.goal, ready.scope, undefined, folder).then(() => undefined),
    errorText,
  );
}

/** Listens for as long as the window lives. */
export async function hostQuickTasks(): Promise<() => void> {
  const stops = await Promise.all([
    listen(HELLO, () => void emitTo("quick", STATE, stateNow())),
    listen<QuickTask>(SEND, ({ payload }) => void send(payload).then((problem) => emitTo("quick", DONE, { problem } satisfies QuickDone))),
    listen<QuickTask | null>(OPEN, ({ payload }) => {
      openQuickTask(payload, {
        hasFolder: (folder) => store.projects.some((p) => p.path === folder),
        getDraft: (folder) => store.drafts[folder],
        pushHistory: (folder, line) => store.pushHistory(folder, line),
        setDraft: (folder, text) => store.setDraft(folder, text),
        focusFolder: (folder) => {
          store.centerTab = "chat";
          void store.selectProject(folder);
        },
      });
    }),
  ]);
  return () => stops.forEach((stop) => stop());
}
