// App-wide state: settings, Tim, projects, the open project's conversation and live tasks.
// Svelte 5 runes in a module, shared by every component.
import { listen } from "@tauri-apps/api/event";
import { dataUrl, MAX_IMAGES } from "./images";
import {
  api,
  errorText,
  type AgentEvent,
  type AppInfo,
  type CliId,
  type ApprovalRequest,
  type Counts,
  type ChangeAction,
  type CheckIdea,
  type Detection,
  type FirstCommit,
  type FoundEditor,
  type GitState,
  type LimitWindow,
  type Sent,
  type Effort,
  type Project,
  type SpendingMode,
  type ProviderView,
  type ProjectFileSuggestion,
  type Settings,
  type TaskInfo,
  type TermInfo,
  type Team,
  type Verification,
  type WorkerResult,
  type TeamsView,
  type WriteMode,
  type WriteOutcome,
  type Role,
  helperWrites,
  folderName,
  type Tune,
} from "./api";
import { tick } from "svelte";
import { tune } from "./AgentTuning.svelte";
import { counted, lang, mentionLabel, t } from "./i18n";
import { applyLang } from "./i18n.svelte";
import { type Lost, lostResult, toResume } from "./lost";
import { historyLines } from "./recipient";
import { createSerialQueue, hideOldKeys, keep, keepHistory, keepNewest, readable, toStore } from "./stored";
import { openTerminals, termKeys, termRunning, termStatus } from "./termstate.svelte";
import { marked, savedSeen, type Seen } from "./diff/seen";
import { commentMessage, savedComments, written, type DiffComment } from "./comments";
import { ANSWERED, ASKS, type Asked, type Back, adaptMessage, canCommit, earlierOf, endState, fixMessage, isFailure, nextAfter, savedUnseen, taskStatus, titleOf, type Status } from "./tasks";
import { savedSize, savedWindowSize, TERM_SIZE, WINDOW_SIZE } from "./termsize";
import { ARCHIVE_AFTER, isArchived, savedDays, savedPicks, type ArchivePicks } from "./archive";
import { appendStep, MAIN_SHARE } from "./tiles";
import type { FileAt } from "./files";
import { localAddress, plainOutput } from "./tryout";
import { updater } from "./updater.svelte";
import { VerificationRun } from "./verification.svelte";

export interface Entry {
  task_id: string;
  goal: string;
  agent: string;
  created: number;
  /** "mcp" for a task a main CLI started; saved entries without it are "app". */
  origin?: "app" | "mcp";
  verification?: Verification;
  /** The task whose changes this one goes on with (comments on its diff). */
  replyTo?: string;
  /** Put away by /clear: only in the sidebar until it is opened there. */
  cleared?: boolean;
  /** The model and effort of this task only. */
  tune?: Tune;
  /** How many pictures went along. */
  images?: number;
  /** The title the user gave it. */
  name?: string;
  /** Mandor wrote the message, on this press. */
  by?: Asked;
  /** It never got its turn or it ended with a question, and the user does not want to hear about it any more. */
  let_go?: boolean;
  /** The running task it was sent to wait for. */
  after?: string;
  /** It answers the question that ended the task it goes on with. */
  answers?: boolean;
  /** Only the start of the message is here; the rest is read when the folder opens. */
  cut?: true;
}

/** A picture in the message box: its kept name, and what the window shows. */
export interface Attached {
  name: string;
  url: string;
}

export interface TaskView {
  info: TaskInfo | null;
  steps: AgentEvent[];
  /** Earlier tasks only have their result. */
  state: string;
  /** Tool calls so far; `steps` loses the oldest ones of a long task. */
  tools: number;
  /** Approval requests not answered yet, oldest first. */
  asks: ApprovalRequest[];
  /** When this window began to follow the task; null for a task of an earlier session. */
  since: number | null;
  /** When the worker began to run, or when the window first saw it running. */
  began: number | null;
}

export type View = "conversation" | "teams" | "usage" | "settings" | "folder";
export type PanelTab = "diff" | "notes";

interface UiPrefs {
  sidebar: boolean;
  panel: boolean;
  tab: PanelTab;
  width: number;
  /** The main agent's share of the Terminal tab's width. */
  tileMain: number;
  /** The worker tiles' shares of the height; they count only for that many tiles. */
  tileRows: number[];
  /** The size of the letters in the terminals, in px. */
  termSize: number;
  /** Percent. */
  windowSize: number;
  /** Finished tasks older than this are archived; 0 is never. */
  archiveDays: number;
  /** The width of the sidebar. */
  sidebarWidth: number;
}
const UI_KEY = "mandor.ui";
const COMMENTS_KEY = "mandor.comments";
/** What the runner writes in place of a key (redact.rs). */
const HIDDEN_KEY = "[key]";
const SEEN_KEY = "mandor.seen";
const CODEX_PAUSE_MS = 3 * 60_000;
const UNSEEN_KEY = "mandor.unseen";
const ARCHIVE_KEY = "mandor.archive";
export const PANEL_MIN = 320;
export const PANEL_MAX = 900;
export const SIDEBAR_MIN = 220;
export const SIDEBAR_MAX = 400;
export const SIDEBAR_WIDTH = 248;
/** Tasks per folder whose state the sidebar reads when the app starts. */
const SIDEBAR_SNAPSHOT = 30;
/** `mandor run` and `mandor mcp` also write runs this window gets no event for. */
const USAGE_REFRESH_MS = 5 * 60_000;

function loadUi(): UiPrefs {
  const d: UiPrefs = { sidebar: true, panel: false, tab: "diff", width: 420, tileMain: MAIN_SHARE, tileRows: [], termSize: TERM_SIZE, windowSize: WINDOW_SIZE, archiveDays: ARCHIVE_AFTER, sidebarWidth: SIDEBAR_WIDTH };
  const share = (x: unknown) => typeof x === "number" && x > 0 && x <= 1;
  try {
    const v = JSON.parse(localStorage.getItem(UI_KEY) ?? "{}") as Partial<UiPrefs>;
    return {
      sidebar: typeof v.sidebar === "boolean" ? v.sidebar : d.sidebar,
      panel: typeof v.panel === "boolean" ? v.panel : d.panel,
      tab: v.tab === "notes" ? v.tab : "diff",
      width: typeof v.width === "number" ? Math.min(PANEL_MAX, Math.max(PANEL_MIN, v.width)) : d.width,
      tileMain: share(v.tileMain) && v.tileMain! < 1 ? v.tileMain! : d.tileMain,
      tileRows: Array.isArray(v.tileRows) && v.tileRows.every(share) ? v.tileRows : d.tileRows,
      termSize: savedSize(v.termSize),
      windowSize: savedWindowSize(v.windowSize),
      archiveDays: savedDays(v.archiveDays),
      sidebarWidth: typeof v.sidebarWidth === "number" ? Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, v.sidebarWidth)) : d.sidebarWidth,
    };
  } catch {
    return d;
  }
}

function readEntries(project: string): Entry[] {
  try {
    return readable<Entry>(JSON.parse(localStorage.getItem(convKey(project)) ?? "[]"));
  } catch {
    return [];
  }
}

function readArchive(): ArchivePicks {
  try {
    const v = JSON.parse(localStorage.getItem(ARCHIVE_KEY) ?? "{}") as Record<string, unknown>;
    return savedPicks(v, new Set(Object.keys(v ?? {})));
  } catch {
    return {};
  }
}

const MAX_ENTRIES = 200;

function convKey(project: string) {
  return `mandor.conversation.${project}`;
}
function readJson(key: string): unknown {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "null");
  } catch {
    return null;
  }
}
function readUnseen(): unknown[] {
  const saved = readJson(UNSEEN_KEY);
  return Array.isArray(saved) ? saved : [];
}
function draftKey(project: string) {
  return `mandor.draft.${project}`;
}
function historyKey(project: string) {
  return `mandor.history.${project}`;
}
function pickKey(project: string) {
  return `mandor.pick.${project}`;
}
function checkKey(project: string) {
  return `mandor.check.${project}`;
}
function markKey(project: string) {
  return `mandor.mark.${project}`;
}

/** Worker tiles the user opened (true) or closed (false). */
function tilesKey(project: string): string {
  return `mandor.tiles.${project}`;
}

const UI = loadUi();

/** The program of a folder, started with the changes of a task. */
export interface TryRun {
  taskId: string;
  project: string;
  phase: "copy" | "setup" | "running";
  /** The last lines it wrote. */
  lines: string[];
  /** The address on this computer that it named. */
  address: string | null;
  over: { code: number | null; why: string } | null;
  stopped: boolean;
}
const TRY_LINES = 200;

/** The picture runs of one folder. */
export interface PictureRun {
  /** The task whose pictures are being made. */
  running: string | null;
  /** The user pressed Stop, so the failure of the run is not an error. */
  stopped: boolean;
  error: { taskId: string; message: string } | null;
  warnings: { taskId: string; list: string[] } | null;
  /** Goes up when a run ends; the pictures are read again then. */
  ended: number;
}

class AppStore {
  info: AppInfo | null = $state(null);
  error: string | null = $state(null);
  view: View = $state("conversation");
  teams: TeamsView = $state({ teams: [], templates: [], choices: { main: [], writer: [], checker: [] }, mentions: [], roles: [] });
  teamsLoaded = $state(false);
  projects: Project[] = $state([]);
  savingSpending = $state(false);
  pictureRuns: Record<string, PictureRun> = $state({});
  current: string | null = $state(null);
  /** Until the folders are read and the last one is open. */
  starting = $state(true);
  /** The folder whose conversation is being read. */
  loading: string | null = $state(null);
  counts: Counts = $state({ running: 0, queued: 0, paused: false });
  entries: Entry[] = $state([]);
  /** The conversation of every folder in the list, for the sidebar. */
  allEntries: Record<string, Entry[]> = $state({});
  /** The task picked in the sidebar or with "Open diff"; the Diff panel shows it. */
  focusTask: string | null = $state(null);
  /** The Diff panel scrolls to this file once, then clears it. */
  focusFile: string | null = $state(null);
  /** The conversation scrolls to this task once, then clears it. */
  scrollTo: string | null = $state(null);
  /** F8: what the task asks gets the focus too, so that Tab is on its buttons. */
  scrollFocus = false;
  /** Counts up when a conversation is opened, also the one that is open already: it goes to its last message. */
  toEnd = $state(0);
  sidebarOpen = $state(UI.sidebar);
  panelOpen = $state(UI.panel);
  panelTab: PanelTab = $state(UI.tab);
  panelWidth = $state(UI.width);
  tileMain = $state(UI.tileMain);
  tileRows: number[] = $state(UI.tileRows);
  termSize = $state(UI.termSize);
  /** The size of everything in the window, in percent. */
  windowSize = $state(UI.windowSize);
  archiveDays = $state(UI.archiveDays);
  sidebarWidth = $state(UI.sidebarWidth);
  /** The tasks archived or brought back by hand. */
  private archivePicks: ArchivePicks = $state(readArchive());
  tasks: Record<string, TaskView> = $state({});
  /** The newest record of each task's changes, after Apply, Discard or Undo. */
  changes: Record<string, WriteOutcome> = $state({});
  /** The message box's text of each folder; it stays when another page is opened. */
  drafts: Record<string, string> = $state({});
  /** A draft edited during a send belongs to the next message, even if the text is the same. */
  submitting: Record<string, "sending" | "edited"> = $state({});
  /** The text in the box of the Notes tab, per folder. */
  noteDrafts: Record<string, string> = $state({});
  /** Folders with a note of the main agent that the Notes tab has not shown yet. */
  unseenNotes: Record<string, boolean> = $state({});
  /** Notes of the main agent that the conversation has not said yet. */
  arrivedNotes: { project: string; text: string }[] = $state([]);
  /** The list of Ctrl+K is open. */
  palette = $state(false);
  private draftTimer: ReturnType<typeof setTimeout> | undefined;
  /** Keeps a message that is not sent yet, also when Mandor closes. */
  setDraft(project: string, text: string) {
    if (this.submitting[project]) this.submitting[project] = "edited";
    this.drafts[project] = text;
    clearTimeout(this.draftTimer);
    this.draftTimer = setTimeout(() => this.saveDrafts(), 400);
  }
  saveDrafts() {
    for (const [path, text] of Object.entries(this.drafts)) {
      if (text.trim()) this.keep(draftKey(path), text);
      else localStorage.removeItem(draftKey(path));
    }
  }
  /** The queued task whose message is in the box to be changed, per folder. */
  editing: Record<string, string> = $state({});
  /** Whether the message of a task can still be changed: sent from this window, and still waiting. */
  editable(entry: Entry): boolean {
    return entry.origin !== "mcp" && !entry.verification && this.tasks[entry.task_id]?.info?.phase === "queued";
  }
  /** For the message box: an agent to address, or a text to start with. */
  compose = $state<{ agent: string } | { text: string } | null>(null);
  /** The undo list is open (/undo). */
  showUndo = $state(false);
  /** The task whose changes are verified; empty when none waits. */
  verifyFor = $state<string | null>(null);
  private completions = new Map<string, (result: WorkerResult) => void>();
  verification: Record<string, VerificationRun> = $state({});

  /** Changes that wait, and nobody works on them. */
  private waitsToApply(id: string): boolean {
    return this.writeOf(id)?.state === "pending" && !this.reworkedBy(id);
  }
  /** Whether the verification panel has something to offer for this folder. */
  get canVerify(): boolean {
    const helpers = this.team?.helpers ?? [];
    const waits = this.entries.filter((e) => this.waitsToApply(e.task_id)).length;
    const reviewer = helpers.some((h) => h.role === "reviewer");
    if (waits && reviewer) return true;
    if (this.project?.write_mode === "read_only" || !this.project?.accept) return false;
    return waits > 1 || (reviewer && helpers.some((h) => h.role === "tester") && helpers.some((h) => h.role !== "tester" && helperWrites(h)));
  }

  openVerification(taskId = "") {
    if (!this.current) return;
    this.verification[this.current] ??= new VerificationRun(this.current);
    this.centerTab = "chat";
    this.showUndo = false;
    if (this.panelOpen) this.setPanel(false);
    // From Ctrl+K: the newest changes that wait.
    this.verifyFor = taskId || ([...this.entries].reverse().find((e) => this.waitsToApply(e.task_id))?.task_id ?? "");
  }

  finished(taskId: string): Promise<WorkerResult> {
    const result = this.tasks[taskId]?.info?.result;
    if (result) return Promise.resolve(result);
    // WebView2 target Chrome 111 predates Promise.withResolvers.
    return new Promise((resolve) => this.completions.set(taskId, resolve));
  }
  /** What the middle column shows: the conversation or the folder's terminals. */
  centerTab: "chat" | "terminal" = $state("chat");
  /** The open folder's mandor.json, while the user has not answered it. */
  projectFile: ProjectFileSuggestion | null = $state(null);
  showFirstRun = $state(false);
  confirmQuit = $state(false);
  /** Running terminals that the window could not show, when Quit asks. */
  unseenTerminals = $state(0);
  /** A team to open in the editor (id, or "new:<template>"). */
  editTeam: string | null = $state(null);
  /** The team that `new:draft` opens in the editor. */
  newTeam: Team | null = $state(null);
  /** Whether the page Team shows its examples. */
  examples = $state(false);
  /** Goes up when the usage may have changed; the Usage page reloads then. */
  usageTick = $state(0);
  /** What was found on this computer; the old answer stays while a new one loads. */
  detection: Detection | null = $state(null);
  /** The program whose install window is open. */
  installing: CliId | null = $state(null);
  /** The program whose sign-in window is open; those in the Terminal tab are in their agent's tile. */
  signingIn: CliId | null = $state(null);
  /** The one window of these two that is open. */
  programOpen = $derived(this.installing ?? this.signingIn);
  /** Whether Mandor can install it: its maker has a command for that. */
  installable(cli: CliId): boolean {
    return !!this.detection?.installers.some((i) => i.cli === cli);
  }
  /** The user's own providers, without keys. */
  providers: ProviderView[] = $state([]);
  detecting = $state(false);
  detectError: string | null = $state(null);
  private detectRequest = 0;

  /** The Terminal tab can be opened; open terminals stay reachable without a team. */
  get terminalReady(): boolean {
    return !!this.team || (!!this.current && termKeys(this.current).length > 0);
  }

  get project(): Project | null {
    return this.projects.find((p) => p.path === this.current) ?? null;
  }

  get team(): Team | null {
    const id = this.project?.team_id;
    return id ? (this.teams.teams.find((t) => t.id === id) ?? null) : null;
  }

  /** The steps of a built-in role in the chosen language; none for a custom one. */
  stepsOf(role: Role): string[] {
    return this.teams.roles.find((r) => r.id === role)?.steps ?? [];
  }

  mentionsOf(teamId: string): string[] {
    return this.teams.mentions.find(([id]) => id === teamId)?.[1] ?? [];
  }

  async init() {
    hideOldKeys();
    // Listeners first: a task that starts while the lists load is not missed.
    // A task that comes through both the events and liveTasks gets one entry.
    await listen<TaskInfo>("mandor://task", (e) => this.onTask(e.payload));
    await listen<{ task_id: string; event: AgentEvent }>("mandor://step", (e) =>
      this.onStep(e.payload.task_id, e.payload.event),
    );
    await listen<{ task_id: string; write: WriteOutcome }>("mandor://change", (e) => {
      this.changes[e.payload.task_id] = e.payload.write;
      const state = e.payload.write.state;
      if (state === "applied" || state === "undone") this.changed(this.tasks[e.payload.task_id]?.info?.project ?? this.current);
    });
    await listen<Project>("mandor://notes", (e) => this.onNotes(e.payload));
    await listen<Counts>("mandor://counts", (e) => (this.counts = e.payload));
    await listen<[Counts, number]>("mandor://confirm-quit", (e) => {
      const [counts, terminals] = e.payload;
      this.counts = counts;
      this.unseenTerminals = Math.max(0, terminals - openTerminals().length);
      this.confirmQuit = true;
    });
    // Terminals the core still ran while it did not answer the list.
    await listen<TermInfo[]>("mandor://terminals", async (e) =>
      (await import("./terminal.svelte")).terms.found(e.payload),
    );
    // A click on a Windows notification: open the task, or the sidebar if its folder is not in the list.
    await listen<{ project: string; task_id: string }>("mandor://open-task", async (e) => {
      if (this.projects.some((p) => p.path === e.payload.project)) {
        await this.selectTask(e.payload.project, e.payload.task_id);
      } else {
        this.view = "conversation";
        if (!this.sidebarOpen) this.toggleSidebar();
      }
    });
    setInterval(() => this.usageTick++, USAGE_REFRESH_MS);
    try {
      this.info = await api.appInfo();
      applyLang(this.info.settings.language);
      this.showFirstRun = !this.info.settings.first_run_done;
      await Promise.all([this.loadTeams(), this.loadProjects()]);
      // Not awaited: a core that does not answer must not hold up the window.
      void this.takeInTerminals();
      api.editors().then((found) => (this.editors = found), () => {});
      // MCP tasks seen before the project list was loaded got no entry then.
      for (const t of Object.values(this.tasks)) if (t.info) this.addMcpEntry(t.info);
      this.counts = await api.counts();
      for (const t of await api.liveTasks()) this.onTask(t);
      if (this.projects[0]) await this.selectProject(this.projects[0].path);
      this.starting = false;
      // The sidebar shows the state of the newest tasks of the other folders too.
      for (const p of this.projects) {
        if (p.path !== this.current) await this.loadSnapshots(p.path, (this.allEntries[p.path] ?? []).slice(-SIDEBAR_SNAPSHOT));
      }
    } catch (e) {
      this.error = errorText(e);
    } finally {
      this.starting = false;
    }
  }

  private async takeInTerminals() {
    try {
      // xterm.js is not loaded when nothing runs.
      if (!(await api.terminalList()).length) return;
      const { terms } = await import("./terminal.svelte");
      await terms.ready();
    } catch {
      // The Terminal tab reads the list again and shows the error.
    }
  }

  tilePins(project: string): Record<string, boolean> {
    try {
      const v = JSON.parse(localStorage.getItem(tilesKey(project)) ?? "{}") as unknown;
      if (!v || typeof v !== "object") return {};
      return Object.fromEntries(Object.entries(v).filter((e): e is [string, boolean] => typeof e[1] === "boolean"));
    } catch {
      return {};
    }
  }

  setTilePins(project: string, pins: Record<string, boolean>) {
    this.keep(tilesKey(project), JSON.stringify(pins));
  }

  async detect() {
    const mine = ++this.detectRequest;
    this.detecting = true;
    this.detectError = null;
    try {
      const found = await api.detect();
      if (mine === this.detectRequest) this.detection = found;
    } catch (e) {
      if (mine === this.detectRequest) this.detectError = errorText(e);
    } finally {
      if (mine === this.detectRequest) this.detecting = false;
    }
  }

  private enqueueSettings = createSerialQueue();

  /** Saves the app settings. A new language also reads again what Rust had worded. */
  saveSettings(patch: Partial<Settings>): Promise<void> {
    return this.enqueueSettings(async () => {
      if (!this.info) return;
      const before = lang();
      const settings = await api.saveSettings({ ...this.info.settings, ...patch });
      this.info.settings = settings;
      applyLang(settings.language);
      if (lang() === before) return;
      // Texts of the old language that are kept: errors, and a terminal that could not start
      // (the next visit tries again).
      this.error = null;
      updater.error = null;
      if (Object.values(termStatus).some((s) => s.state === "failed")) {
        // Loaded already: a terminal has failed.
        void import("./terminal.svelte").then((m) => m.terms.dropFailed());
      }
      this.info = await api.appInfo();
      await this.loadTeams();
      if (this.current) await this.loadProjectFile(this.current);
      if (updater.last?.state === "off" || updater.last?.state === "failed") void updater.check();
    });
  }

  async loadTeams() {
    this.teams = await api.listTeams();
    this.teamsLoaded = true;
    try {
      this.providers = await api.listProviders();
    } catch (e) {
      // The old list stays, and the rest of the loading goes on.
      this.error = errorText(e);
    }
  }

  /** A provider that is gone shows its id; null without a provider. */
  providerName(id: string | null | undefined): string | null {
    return id ? (this.providers.find((p) => p.id === id)?.name ?? id) : null;
  }

  async loadProjects() {
    this.projects = await api.listProjects();
    const all: Record<string, Entry[]> = {};
    for (const p of this.projects) all[p.path] = this.allEntries[p.path] ?? readEntries(p.path);
    this.allEntries = all;
    if (!this.unseenRead) {
      this.unseenRead = true;
      const ids = new Set(Object.values(all).flat().map((e) => e.task_id));
      this.seen = savedSeen(readJson(SEEN_KEY));
      this.comments = savedComments(readJson(COMMENTS_KEY), ids);
      this.unseen = savedUnseen([...readUnseen(), ...this.unseen], ids);
    }
    for (const p of this.projects) this.drafts[p.path] ??= localStorage.getItem(draftKey(p.path)) ?? "";
    for (const p of this.projects) await this.handOverMark(p);
  }

  /**
   * An older version kept the /new of a folder in the window only, and its /clear nowhere: then
   * the topic starts at the oldest task still in the conversation. Rust takes it over once.
   */
  private async handOverMark({ path, topic_unix }: Project) {
    const old = localStorage.getItem(markKey(path));
    if (old === null && topic_unix != null) return;
    try {
      const now = Date.now();
      // An entry is written a moment after its task was made.
      const oldest = Math.min(now, ...(this.allEntries[path] ?? []).map((e) => e.created - 5000));
      const at = Math.min(now, Math.max(Number(old) || 0, oldest));
      await this.startTopic(path, Math.max(0, Math.floor(at / 1000)));
      localStorage.removeItem(markKey(path));
    } catch (e) {
      // The key stays, so the next load tries again.
      this.error = errorText(e);
    }
  }

  private async startTopic(project: string, atUnix: number) {
    this.putProject(await api.setProjectTopic(project, atUnix));
  }

  private putProject(p: Project) {
    this.projects = this.projects.map((x) => (x.path === p.path ? p : x));
  }

  async addNote(project: string, text: string) {
    this.putProject(await api.addNote(project, text));
  }

  async editNote(project: string, id: number, text: string) {
    this.putProject(await api.editNote(project, id, text));
  }

  async removeNote(project: string, id: number) {
    this.putProject(await api.removeNote(project, id));
  }

  /** The main agent added a note: the newest of its notes is the new one. */
  private onNotes(p: Project) {
    this.putProject(p);
    const added = [...(p.notes ?? [])].reverse().find((n) => n.by === "main");
    if (!added) return;
    this.unseenNotes[p.path] = true;
    if (p.path === this.current) this.arrivedNotes.push({ project: p.path, text: added.text });
  }

  private saveEntries(project: string, list: Entry[]) {
    this.allEntries[project] = list;
    if (project === this.current) this.entries = list;
    this.keep(convKey(project), JSON.stringify(list.map(toStore)));
  }

  /** The storage of the window had no room for something. */
  private storageFull = false;
  /**
   * Saves for the next start. It never throws: a task that already runs must not look like one that
   * could not be sent. Without room, the long messages of all folders are shortened first.
   */
  private keep(key: string, value: string) {
    if (keep(key, value) || this.storageFull) return;
    for (const [path, list] of Object.entries(this.allEntries)) {
      keep(convKey(path), JSON.stringify(list.map(toStore)));
      keep(historyKey(path), JSON.stringify(keepHistory(this.historyLines(path))));
    }
    if (keep(key, value)) return;
    this.storageFull = true;
    this.error = t(
      "The list of conversations cannot be saved: the window has no room left for it. Tasks and their answers are safe. Forget a folder that you no longer use.",
      "Daftar percakapan tidak bisa disimpan: tempat simpan jendela penuh. Tugas dan jawabannya aman. Lupakan folder yang sudah tidak dipakai.",
    );
  }

  /** The whole message of entries that were kept short. One whose task folder is gone stays short. */
  private async readGoals(path: string) {
    const cut = (this.allEntries[path] ?? []).filter((e) => e.cut).map((e) => e.task_id);
    if (!cut.length) return;
    const whole = new Map(await api.taskGoals(cut).catch(() => []));
    const list = (this.allEntries[path] ?? []).map((e) => (e.cut && whole.has(e.task_id) ? { ...e, goal: whole.get(e.task_id)!, cut: undefined } : e));
    this.allEntries[path] = list;
    if (path === this.current) this.entries = list;
  }

  /** Tasks that are not over leave the list only when the user says so: they may still ask something. */
  private readonly mustStay = (e: Entry): boolean => {
    const task = this.tasks[e.task_id];
    if (!task || (task.info && task.info.phase !== "done")) return true;
    const change = this.writeOf(e.task_id)?.state;
    return change === "pending" || change === "conflict" || this.asksYou(e.task_id) || (this.lost[e.task_id]?.began === false && !e.let_go);
  };

  async openFolder(path: string) {
    const p = await api.openProject(path);
    await this.loadProjects();
    const only = this.teams.teams.length === 1 ? this.teams.teams[0] : undefined;
    if (only && !this.projects.find((x) => x.path === p.path)?.team_id) await this.setTeam(only.id, p.path);
    await this.selectProject(p.path);
  }

  async selectProject(path: string) {
    if (this.current !== path) {
      this.focusTask = null;
      this.verifyFor = null;
      this.find = false;
    }
    this.current = path;
    this.view = "conversation";
    this.toEnd++;
    const entries = this.allEntries[path] ?? readEntries(path);
    this.allEntries[path] = entries;
    this.entries = entries;
    void this.loadProjectFile(path);
    void this.checkGit(path);
    if (entries.every((e) => this.tasks[e.task_id] && !e.cut)) {
      this.loading = null;
      void this.checkUnsaved(path);
      return;
    }
    this.loading = path;
    try {
      await Promise.all([this.readGoals(path), this.loadSnapshots(path, entries)]);
    } finally {
      // Another folder may have been opened meanwhile.
      if (this.loading === path) this.loading = null;
    }
    void this.checkUnsaved(path);
  }

  /** The tasks per folder whose changes stand in it, but in no commit yet (or are undone, but still in one). */
  unsaved: Record<string, string[]> = $state({});
  private unsavedAsked = 0;
  async checkUnsaved(path: string) {
    const ids = (this.allEntries[path] ?? []).map((e) => e.task_id).filter((id) => {
      const w = this.writeOf(id);
      return !!w && canCommit(w);
    });
    const mine = ++this.unsavedAsked;
    const found = ids.length ? await api.unsavedChanges(ids).catch(() => null) : ([[], []] as const);
    if (found) {
      // What the user committed by hand is saved, and says so.
      for (const [id, w] of found[1]) this.changes[id] = w;
      // Only the newest answer counts: two of them can come in the wrong order.
      if (mine === this.unsavedAsked || path !== this.current) this.unsaved[path] = [...found[0]];
    }
    void this.checkSent(path);
  }
  /** What GitHub has of the commits of a folder's tasks, as far as git knows. */
  github: Record<string, Sent> = $state({});
  private async checkSent(path: string) {
    const ids = (this.allEntries[path] ?? []).flatMap((e) => this.writeOf(e.task_id)?.committed?.id ?? []);
    const found = await api.sentCommits(path, ids).catch(() => null);
    if (found) this.github[path] = found;
  }
  /** The folder whose commits are about to be sent: the question is open. */
  sending: string | null = $state(null);
  /** Whether GitHub has the commit of a task: null when nobody knows, or when the folder has no place there. */
  onGitHub(taskId: string): boolean | null {
    const id = this.writeOf(taskId)?.committed?.id;
    const known = this.github[this.tasks[taskId]?.info?.project ?? this.current ?? ""];
    if (!id || !known?.repo) return null;
    return known.sent.includes(id) ? true : known.waiting.includes(id) ? false : null;
  }

  /** Whether a commit of this task has something to hold. Until git has answered, its record says so. */
  canSave(taskId: string): boolean {
    const w = this.writeOf(taskId);
    const known = this.unsaved[this.tasks[taskId]?.info?.project ?? this.current ?? ""];
    return !!w && canCommit(w) && (known?.includes(taskId) ?? true);
  }

  isUnsaved(taskId: string): boolean {
    return this.unsaved[this.tasks[taskId]?.info?.project ?? this.current ?? ""]?.includes(taskId) ?? false;
  }

  /** What Codex said last about its plan, and when; `why` when it gave no figure. */
  codexLimits = $state.raw<{ windows: LimitWindow[]; at: number; why: string } | null>(null);
  askingCodex = $state(false);
  usesCodexPlan = $derived(this.teams.teams.some((team) => [team.main, ...team.helpers].some((a) => a.cli === "codex" && a.auth === "subscription")));
  /** Asked when the page Usage opens and after a task with this login, not more than once in a few minutes. */
  async askCodexLimits(now = false) {
    if (!this.usesCodexPlan || this.askingCodex) return;
    if (!now && this.codexLimits && Date.now() - this.codexLimits.at < CODEX_PAUSE_MS) return;
    this.askingCodex = true;
    try {
      this.codexLimits = { windows: (await api.codexLimits()) ?? [], at: Date.now(), why: "" };
    } catch (e) {
      this.codexLimits = { windows: [], at: Date.now(), why: errorText(e) };
    } finally {
      this.askingCodex = false;
    }
  }

  /** Whether tasks can write in a folder, for the line above the message box. */
  git: Record<string, GitState> = $state({});
  async checkGit(path: string) {
    const found = await api.gitState(path).catch(() => null);
    if (found) this.git[path] = found;
  }
  async prepareGit(path: string): Promise<FirstCommit> {
    try {
      return await api.prepareGit(path);
    } finally {
      await this.checkGit(path);
    }
  }

  async trustGit(path: string) {
    try {
      await api.trustGit(path);
    } finally {
      await this.checkGit(path);
    }
  }

  /** The check that a folder's own files name, until the user takes it or not. */
  checkIdeas: Record<string, CheckIdea | null> = $state({});
  /** Looked for once per folder and start, when a task has changed files there. */
  async lookForCheck(path: string) {
    if (path in this.checkIdeas) return;
    this.checkIdeas[path] = null;
    if (localStorage.getItem(checkKey(path))) return;
    this.checkIdeas[path] = await api.checkIdea(path).catch(() => null);
  }
  /** Takes the check, with what it needs first, or never asks again in this folder. */
  async answerCheck(path: string, take: boolean) {
    const idea = this.checkIdeas[path];
    const project = this.projects.find((p) => p.path === path);
    if (take && idea && project) {
      if (idea.setup && !project.setup) this.putProject(await api.setProjectSetup(path, idea.setup));
      this.putProject(await api.setProjectWrite(path, project.write_mode, idea.check));
    }
    this.checkIdeas[path] = null;
    this.keep(checkKey(path), "1");
  }

  /** The editors of this computer; read when the window starts. */
  editors: FoundEditor[] = $state([]);
  /** The one that files open in. */
  get editor(): FoundEditor | null {
    return this.editors.find((e) => e.id === this.info?.settings.editor) ?? this.editors[0] ?? null;
  }
  /** Opens a file of the open folder in the user's editor. */
  async openFile(at: FileAt) {
    if (!this.current || !this.editor) return;
    try {
      await api.openInEditor(this.current, at.file, at.line, this.editor.id);
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** Reads the folder's mandor.json; it only shows a question, nothing is used yet. */
  async loadProjectFile(path: string) {
    const found = await api.projectFileSuggestion(path).catch(() => null);
    if (this.current === path) this.projectFile = found;
  }

  /** Use or Ignore on the mandor.json question. */
  async answerProjectFile(useIt: boolean) {
    const f = this.projectFile;
    if (!this.current || !f) return;
    try {
      const p = await api.answerProjectFile(this.current, f.fingerprint, useIt);
      this.projects = this.projects.map((x) => (x.path === p.path ? p : x));
    } finally {
      // The file may have changed: show what it says now.
      await this.loadProjectFile(this.current);
    }
  }

  /** Opens a task from the sidebar: its folder, the conversation scrolled to it. */
  async selectTask(project: string, taskId: string) {
    if (this.current !== project || this.view !== "conversation") await this.selectProject(project);
    // The conversation is hidden while the Terminal tab is open.
    this.centerTab = "chat";
    this.focusTask = taskId;
    this.keepUnseen(this.unseen.filter((id) => id !== taskId));
    this.unclear(taskId);
    // The newest one is the end of the conversation, and its answer is what one opens it for. An older one
    // is a place in the conversation.
    if (this.entries.at(-1)?.task_id === taskId) this.toEnd++;
    else this.scrollTo = taskId;
  }
  /** A task that /clear put away stands in the conversation again, where it was. */
  private unclear(taskId: string) {
    for (const [project, list] of Object.entries(this.allEntries)) {
      if (list.some((e) => e.task_id === taskId && e.cleared)) {
        this.saveEntries(project, list.map((e) => (e.task_id === taskId ? { ...e, cleared: undefined } : e)));
      }
    }
  }

  /** Ctrl+F in the conversation, and what it stands on right now. */
  find = $state(false);
  finding = $state.raw<{ id: string; words: string } | null>(null);

  /** The keys and signs at a glance. */
  help = $state(false);
  /** The program whose key someone goes to Settings for. */
  keyFor: CliId | null = $state(null);
  /** The programs of this computer: the first section of Settings. */
  openPrograms = () => this.openSettings("[data-programs]");
  openEditors = () => this.openSettings("[data-editors]");
  /** The version, the updates and the notes: the last section of Settings. */
  openAbout = () => this.openSettings("[data-about]");
  private async openSettings(section: string) {
    this.view = "settings";
    await tick();
    document.querySelector(section)?.scrollIntoView({ block: "start" });
  }

  /** Lock files that were unfolded in the diff, as `task:path`. */
  unfolded: Record<string, boolean> = $state({});

  /** Shows a task's changes in the Diff panel. */
  openDiff(taskId: string, file: string | null = null) {
    this.focusTask = taskId;
    this.focusFile = file;
    this.setPanel(true, "diff");
  }

  /** The task whose changes the Diff tab shows: the picked one, else the newest that changed files. */
  diffTask: string | null = $derived.by(() => {
    const picked = this.focusTask;
    if (picked && this.writeOf(picked)?.files.length) return picked;
    return [...this.entries].reverse().find((e) => !e.cleared && this.writeOf(e.task_id)?.files.length)?.task_id ?? null;
  });
  /** The Diff tab is open with the changes of this task: they need not stand in the conversation too. */
  diffOpen(taskId: string): boolean {
    return this.panelOpen && this.panelTab === "diff" && this.diffTask === taskId;
  }

  toggleSidebar() {
    this.sidebarOpen = !this.sidebarOpen;
    this.saveUi();
  }

  /** Opens or closes the right panel; with a tab, shows that tab. */
  setPanel(open: boolean, tab?: PanelTab) {
    this.panelOpen = open;
    if (tab) this.panelTab = tab;
    this.saveUi();
  }

  setPanelWidth(width: number) {
    this.panelWidth = Math.round(Math.min(PANEL_MAX, Math.max(PANEL_MIN, width)));
    this.saveUi();
  }

  setSidebarWidth(width: number) {
    this.sidebarWidth = Math.round(Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, width)));
    this.saveUi();
  }

  /** Keeps the sizes of the Terminal tab's tiles, after a divider moved. */
  setTiles(main: number, rows: number[]) {
    this.tileMain = main;
    this.tileRows = rows;
    this.saveUi();
  }

  /** The size of the letters in every terminal and worker panel. */
  setTermSize(size: number) {
    this.termSize = savedSize(size);
    this.saveUi();
  }

  setWindowSize(percent: number) {
    this.windowSize = savedWindowSize(percent);
    this.saveUi();
  }

  setArchiveDays(days: number) {
    this.archiveDays = savedDays(days);
    this.saveUi();
  }

  /** The task ended with a question that waits for the user. The main agent answers those of its own tasks. */
  asksYou(id: string): boolean {
    if (this.tasks[id]?.state !== ASKS) return false;
    const entry = this.links.byId.get(id);
    if (!entry || entry.origin === "mcp" || entry.verification || entry.let_go) return false;
    // An answer that was stopped before it got through did not answer anything.
    return !(this.links.later.get(id) ?? []).some((e) => !["cancelled", "unstarted"].includes(this.tasks[e.task_id]?.state ?? ""));
  }
  /** Leaves a question without an answer. */
  letBe(entry: Entry) {
    const project = this.tasks[entry.task_id]?.info?.project ?? this.current;
    if (project) this.letGo(project, [entry.task_id]);
  }
  /** The question that the message in the box answers, per folder; null when it is to be a task of its own. */
  answering: Record<string, string | null> = $state({});
  /** The state of a task. A question that has its answer does not wait any more. */
  stateOf(id: string): string | undefined {
    const state = this.tasks[id]?.state;
    return state === ASKS && !this.asksYou(id) ? ANSWERED : state;
  }
  /** What a list says about a task: its run, its changes, and whether they are worked on again. */
  statusOf(id: string): Status {
    return taskStatus(this.stateOf(id), this.writeOf(id), undefined, undefined, this.pendingApprovals(id).length > 0, !!this.reworkedBy(id));
  }
  private groupOf(entry: Entry) {
    return this.statusOf(entry.task_id).group;
  }
  /** Every task by its id, and the tasks that go on with its changes, oldest first. */
  private links = $derived.by(() => {
    const byId = new Map<string, Entry>();
    const later = new Map<string, Entry[]>();
    for (const e of Object.values(this.allEntries).flat()) {
      byId.set(e.task_id, e);
      const earlier = earlierOf(e);
      if (earlier) later.set(earlier, [...(later.get(earlier) ?? []), e]);
    }
    return { byId, later };
  });
  /** The title of a task, wherever it is listed; `goal` is for one that no conversation has. */
  titleOf(task: { task_id: string; goal: string }): { title: string; paths: string[] } {
    const { byId } = this.links;
    return titleOf(byId.get(task.task_id) ?? task, (id) => byId.get(id));
  }
  /** Gives a task a title; an empty one brings its own back. */
  rename(taskId: string, name: string) {
    for (const [project, list] of Object.entries(this.allEntries)) {
      if (!list.some((e) => e.task_id === taskId)) continue;
      this.saveEntries(project, list.map((e) => (e.task_id === taskId ? { ...e, name: name.trim().replace(/\s+/g, " ").slice(0, 120) || undefined } : e)));
    }
  }

  /** Every task that waits for the user: the open folder first, the newest first in each. */
  waiting = $derived.by(() => {
    const paths = this.projects.map((p) => p.path).sort((a, b) => Number(b === this.current) - Number(a === this.current));
    return paths.flatMap((project) =>
      [...(this.allEntries[project] ?? [])].reverse().filter((e) => this.groupOf(e) === "needs_you").map((e) => ({ project, id: e.task_id })),
    );
  });

  /** Goes to the next task that waits for the user, round and round. */
  async nextWaiting() {
    // In the order of the sidebar: `waiting` starts at the open folder, so it turns while one walks.
    const list = [...this.waiting].sort((a, b) => this.projects.findIndex((p) => p.path === a.project) - this.projects.findIndex((p) => p.path === b.project));
    const at = this.waiting.some((w) => w.id === this.focusTask) ? this.focusTask : null;
    const next = at ? nextAfter(list.map((w) => w.id), at) : (this.waiting[0]?.id ?? null);
    const found = list.find((w) => w.id === next);
    if (found) {
      await this.selectTask(found.project, found.id);
      this.scrollFocus = true;
      this.scrollTo = found.id;
    }
  }

  /** Shorter than this is a look at another window, not being away. */
  private static AWAY_MS = 60_000;
  /** Since when the window is not in front, what waited then, and what ended since. */
  private left: { at: number; waiting: string[]; ended: string[] } | null = null;
  /** What happened while the user was away; the task of each kind to go to first. */
  back: { count: Back; go: { project: string; id: string } } | null = $state(null);
  leave() {
    // Away again before the last line was read: it goes on counting.
    this.left ??= { at: Date.now(), waiting: this.waiting.map((w) => w.id), ended: [] };
  }
  /** The window is in front again. Counted from Mandor's own records. */
  comeBack() {
    const left = this.left;
    this.left = null;
    if (!left || Date.now() - left.at < AppStore.AWAY_MS) return;
    const waiting = this.waiting.filter((w) => !left.waiting.includes(w.id));
    const rest = left.ended.filter((id) => !this.waiting.some((w) => w.id === id));
    const failed = rest.filter((id) => isFailure(this.tasks[id]?.state));
    const done = rest.filter((id) => this.tasks[id]?.state === "ok");
    const first = failed.at(-1) ?? done.at(-1);
    const go = waiting[0] ?? (first ? { project: this.tasks[first]!.info!.project, id: first } : null);
    if (go) this.back = { count: { done: done.length, failed: failed.length, waiting: waiting.length }, go };
  }
  /** To what matters most of it: what waits, then what failed, then what is done. */
  async goBack() {
    const go = this.back?.go;
    this.back = null;
    if (go && this.projects.some((p) => p.path === go.project)) await this.selectTask(go.project, go.id);
  }

  private unseenRead = false;
  /** Tasks that ended while their conversation was not in sight. */
  unseen: string[] = $state([]);
  /** Whether the user looks at a folder: its conversation, or the terminals, which show the answers too. */
  inSight(project: string): boolean {
    return !document.hidden && this.view === "conversation" && this.current === project;
  }
  /**
   * Takes the marks of a folder away: its conversation is in sight. A failure keeps its mark until it is read itself,
   * and so does one whose state is not known yet: loadSnapshots looks again.
   */
  sawFolder(project: string) {
    const here = new Set((this.allEntries[project] ?? [])
      .filter((e) => this.tasks[e.task_id] && !this.failedUnseen(e.task_id)).map((e) => e.task_id));
    if (this.unseen.some((id) => here.has(id))) this.keepUnseen(this.unseen.filter((id) => !here.has(id)));
  }
  /** A task that failed and that the user has not had in sight since. */
  failedUnseen(taskId: string): boolean {
    return this.unseen.includes(taskId) && isFailure(this.tasks[taskId]?.state);
  }
  sawTask(taskId: string) {
    if (!document.hidden && this.unseen.includes(taskId)) this.keepUnseen(this.unseen.filter((id) => id !== taskId));
  }
  private keepUnseen(ids: string[]) {
    if (ids.length === this.unseen.length) return;
    this.unseen = ids;
    this.keep(UNSEEN_KEY, JSON.stringify(ids));
  }

  /** Whether the task has nothing more to do or to ask: only then it can be archived. */
  isFinished(entry: Entry): boolean {
    const state = this.tasks[entry.task_id]?.state;
    return !!state && this.groupOf(entry) === "done";
  }

  isArchived(entry: Entry, now = Date.now()): boolean {
    return isArchived({ id: entry.task_id, created: entry.created, finished: this.isFinished(entry), unread: this.failedUnseen(entry.task_id) }, this.archivePicks, this.archiveDays, now);
  }

  /** Archives a task, or brings it back. */
  setArchived(taskId: string, archived: boolean) {
    if (!archived) this.unclear(taskId);
    this.archivePicks[taskId] = archived;
    const ids = new Set(Object.values(this.allEntries).flat().map((e) => e.task_id));
    this.archivePicks = savedPicks($state.snapshot(this.archivePicks), ids);
    this.keep(ARCHIVE_KEY, JSON.stringify(this.archivePicks));
  }

  private saveUi() {
    const ui: UiPrefs = {
      sidebar: this.sidebarOpen,
      panel: this.panelOpen,
      tab: this.panelTab,
      width: this.panelWidth,
      tileMain: this.tileMain,
      tileRows: this.tileRows,
      termSize: this.termSize,
      windowSize: this.windowSize,
      archiveDays: this.archiveDays,
      sidebarWidth: this.sidebarWidth,
    };
    this.keep(UI_KEY, JSON.stringify(ui));
  }

  /** Reads the state of tasks this window does not follow yet (earlier sessions). */
  private async loadSnapshots(path: string, entries: Entry[]) {
    const missing = entries.map((e) => e.task_id).filter((id) => !this.tasks[id]);
    if (!missing.length) return;
    try {
      for (const s of await api.taskSnapshots(missing)) {
        // An event may have come while the answer was on its way.
        if (this.tasks[s.task_id]) continue;
        // A queued or running row that this app is not running belongs to a session
        // that ended (or to the mandor command); this window cannot follow it.
        if (s.lost) this.lost[s.task_id] = s.lost;
        const result = s.result ?? (s.lost ? lostResult(s.task_id, s.lost) : null);
        const state = !result && (s.state === "queued" || s.state === "running") ? "detached" : s.state;
        this.tasks[s.task_id] = { info: null, steps: [], state, tools: 0, asks: [], since: null, began: null };
        if (result) {
          const entry = entries.find((e) => e.task_id === s.task_id);
          this.tasks[s.task_id]!.state = endState(result);
          this.tasks[s.task_id]!.info = {
            task_id: s.task_id,
            origin: entry?.origin ?? "app",
            project: path,
            team_id: "",
            agent: entry?.agent ?? "",
            cli: result.cli,
            cli_name: result.cli,
            auth: result.auth_mode,
            model: result.model,
            provider: result.provider ?? null,
            kind: "",
            goal: entry?.goal ?? "",
            phase: "done",
            result,
          };
        }
      }
      if (this.inSight(path)) this.sawFolder(path);
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** Tasks of earlier sessions that Mandor lost because it closed. */
  private lost: Record<string, Lost> = $state({});
  /** Messages of a folder that never got their turn. */
  unstarted(project: string): Entry[] {
    return toResume(this.allEntries[project] ?? [], this.lost);
  }
  /** Folders whose messages are being sent again. */
  resuming: Record<string, boolean> = $state({});
  /**
   * Sends the messages that never got their turn, in their order and as they were. Each new task takes
   * the place of the old one in the conversation's list. The first that cannot go stops the rest, which stay.
   */
  async resume(project: string) {
    if (this.resuming[project]) return;
    this.resuming[project] = true;
    try {
      for (const e of this.unstarted(project)) {
        const images = e.images ? await api.attachImagesOf(e.task_id) : [];
        await this.send(e.agent, e.goal, this.lost[e.task_id]!.scope!, undefined, project, { replyTo: e.replyTo, images, tune: e.tune, by: e.by, name: e.name, answers: e.answers });
        this.saveEntries(project, (this.allEntries[project] ?? []).filter((x) => x.task_id !== e.task_id));
      }
    } finally {
      delete this.resuming[project];
    }
  }
  /** Stops asking about messages that never got their turn. They stay in the conversation. */
  letGo(project: string, ids = this.unstarted(project).map((e) => e.task_id)) {
    this.saveEntries(project, (this.allEntries[project] ?? []).map((e) => (ids.includes(e.task_id) ? { ...e, let_go: true } : e)));
  }

  /** The folder can leave its place in the list: nothing runs in it. */
  mayLeave(path: string) {
    const live = this.liveAll().filter((i) => i.project === path).length;
    if (live) throw new Error(t(`${counted(live, "task still runs or waits", "tasks still run or wait")} in this folder. Stop them first.`, `Masih ada ${live} tugas yang berjalan atau antre di folder ini. Hentikan dulu.`));
    if (this.verification[path]?.busy) throw new Error(t("Finish or stop verification first.", "Selesaikan atau hentikan verifikasi dulu."));
    if (termRunning(path)) throw new Error(t("Close this folder's terminals first.", "Tutup dulu terminal folder ini."));
  }
  private async closeEnded(path: string) {
    const ended = termKeys(path);
    if (!ended.length) return;
    // Loaded already: the folder has terminals.
    const { terms } = await import("./terminal.svelte");
    for (const key of ended) void terms.close(key).catch(() => {});
  }

  /** The folder `from` is at `to` now: its conversation, drafts and settings go along. */
  async moveFolder(from: string, to: string) {
    this.mayLeave(from);
    this.saveDrafts();
    const p = await api.moveProject(from, to);
    await this.closeEnded(from);
    for (const key of [convKey, historyKey, draftKey, pickKey, markKey, checkKey, tilesKey]) {
      const saved = localStorage.getItem(key(from));
      localStorage.removeItem(key(from));
      if (saved !== null) this.keep(key(p.path), saved);
    }
    for (const kept of [this.allEntries, this.drafts, this.noteDrafts, this.unseenNotes, this.editing, this.answering, this.attached, this.once, this.seen] as Record<string, unknown>[]) {
      if (from in kept) kept[p.path] = kept[from];
      delete kept[from];
    }
    this.keep(SEEN_KEY, JSON.stringify($state.snapshot(this.seen)));
    // These are read again.
    for (const old of [this.verification, this.pictureRuns, this.git, this.unsaved, this.github, this.checkIdeas]) delete old[from];
    for (const task of Object.values(this.tasks)) if (task.info?.project === from) task.info.project = p.path;
    await this.loadProjects();
    if (this.current === from) await this.selectProject(p.path);
  }

  async forgetProject(path: string) {
    this.mayLeave(path);
    await api.forgetProject(path);
    await this.closeEnded(path);
    localStorage.removeItem(convKey(path));
    localStorage.removeItem(historyKey(path));
    localStorage.removeItem(draftKey(path));
    localStorage.removeItem(pickKey(path));
    localStorage.removeItem(markKey(path));
    localStorage.removeItem(checkKey(path));
    localStorage.removeItem(tilesKey(path));
    delete this.allEntries[path];
    delete this.drafts[path];
    delete this.editing[path];
    delete this.answering[path];
    delete this.noteDrafts[path];
    delete this.unseenNotes[path];
    delete this.verification[path];
    if (this.current === path) {
      this.current = null;
      this.entries = [];
      this.focusTask = null;
    }
    await this.loadProjects();
  }

  async setTeam(teamId: string | null, path = this.current) {
    if (!path) return;
    await api.setProjectTeam(path, teamId);
    await this.loadProjects();
  }

  /** Saves a new team and gives it to the folder that was open when this began. */
  async adoptTeam(team: Team) {
    const folder = this.current;
    const saved = await api.saveTeam(team);
    await this.loadTeams();
    await this.setTeam(saved.id, folder);
  }

  /** The model and effort chosen for the next message only, per folder and agent. */
  once: Record<string, Record<string, Tune>> = $state({});
  /** Other folders that work with this team: a change of the team changes them too. */
  alsoUsing(teamId: string): string[] {
    return this.projects.filter((p) => p.team_id === teamId && p.path !== this.current).map((p) => folderName(p.path));
  }

  /** The helper changes wait for each other; a failed one does not hold up the next. */
  private tuneChain: Promise<void> = Promise.resolve();

  /** Saves one helper's model or effort for its next task. */
  tuneHelper(teamId: string, index: number, change: { model?: string | null; effort?: Effort | null }): Promise<void> {
    const run = this.tuneChain.then(async () => {
      const team = this.teams.teams.find((t) => t.id === teamId);
      const copy = team ? ($state.snapshot(team) as Team) : null;
      const helper = copy?.helpers[index];
      if (!copy || !helper) throw new Error(t("That agent is no longer in the team", "Agen itu sudah tidak ada di Tim"));
      tune(helper, change);
      await api.saveTeam(copy);
      await this.loadTeams();
    });
    this.tuneChain = run.catch(() => {});
    return run;
  }

  async send(mention: string, goal: string, scope: string[] = [], verification?: Verification, project = this.current, more: { replaces?: string; replyTo?: string; images?: string[]; tune?: Tune; by?: Asked; name?: string; answers?: boolean; after?: string } = {}) {
    if (this.savingSpending) throw new Error(t("Wait for Spending Guard to save", "Tunggu sampai Penjaga Biaya tersimpan"));
    // The folder may change while the task starts: the entry belongs to the one it was sent in.
    if (!project) throw new Error(t("Open a project folder first", "Buka folder proyek dulu"));
    const { replaces, images = [], tune } = more;
    // A changed message still answers the same task.
    const replaced = (this.allEntries[project] ?? []).find((e) => e.task_id === replaces);
    const replyTo = more.replyTo ?? replaced?.replyTo;
    const answers = more.answers ?? replaced?.answers;
    const waitsFor = more.after ?? replaced?.after;
    const after = waitsFor && this.runs(waitsFor) ? waitsFor : undefined;
    const info = await api.startTask(project, mention, goal, scope, { verification, replaces, replyTo, images, tune, after });
    this.onTask(info);
    const entry = { task_id: info.task_id, goal: info.goal, agent: info.agent, created: Date.now(), verification, replyTo, tune, images: images.length || undefined, by: more.by, name: more.name, answers, after };
    const before = this.allEntries[project] ?? [];
    // An edited message stands where the one it replaces stood.
    const at = replaces ? before.findIndex((e) => e.task_id === replaces) : -1;
    this.saveEntries(project, at < 0 ? keepNewest([...before, entry], MAX_ENTRIES, this.mustStay) : before.map((e, i) => (i === at ? entry : e)));
    // The arrow up brings back what the user wrote.
    // Mandor hides a key in what it keeps, so this list does too.
    const kept = info.goal.includes(HIDDEN_KEY) ? info.goal : goal;
    if (!verification && !more.by) this.pushHistory(project, `@${mentionLabel(info.agent)} ${kept}`);
    if (verification && this.current === project) this.scrollTo = info.task_id;
    return info.task_id;
  }

  /** The pictures in the message box of each folder; they last as long as the window. */
  attached: Record<string, Attached[]> = $state({});
  /** Shows kept pictures in the box; returns how many did not fit. */
  async attach(folder: string, names: string[]): Promise<number> {
    const loaded = await Promise.all(names.map(async (name) => ({ name, url: await dataUrl(await api.attachedImage(name)) })));
    const all = [...(this.attached[folder] ?? []), ...loaded];
    this.attached[folder] = all.slice(0, MAX_IMAGES);
    return Math.max(0, all.length - MAX_IMAGES);
  }

  /** Comments on the lines of a diff that are not sent yet, per task. */
  comments: Record<string, DiffComment[]> = $state({});
  /** The comment that is open for writing. */
  openComment: string | null = $state(null);

  /** The running task that a queued one waits for. */
  waitsFor(entry: Entry): Entry | null {
    return entry.after && this.runs(entry.after) ? (this.links.byId.get(entry.after) ?? null) : null;
  }
  private runs(taskId: string): boolean {
    const info = this.tasks[taskId]?.info;
    return !!info && info.phase !== "done";
  }
  /** The task that works on these waiting changes right now. Null when it ends, also badly: then they wait for the user again. */
  reworkedBy(taskId: string): Entry | null {
    const state = this.writeOf(taskId)?.state;
    if (state !== "pending" && state !== "conflict") return null;
    return (this.links.later.get(taskId) ?? []).filter((e) => this.runs(e.task_id)).at(-1) ?? null;
  }
  /** A later task went on with these changes, and its own take their place. */
  superseded(taskId: string): boolean {
    return (this.links.later.get(taskId) ?? []).some((e) => this.runs(e.task_id) || !!this.writeOf(e.task_id)?.files.length);
  }
  /** The task whose changes took the place of these. */
  replacedBy(taskId: string): Entry | null {
    return (this.links.later.get(taskId) ?? []).filter((e) => !!this.writeOf(e.task_id)?.files.length).at(-1) ?? null;
  }
  /** Changes for which the agent is being asked: a second click asks nothing. */
  asking: Record<string, boolean> = $state({});
  private async askAbout(entry: Entry, ask: () => Promise<string>): Promise<string | null> {
    const id = entry.task_id;
    if (this.asking[id] || this.reworkedBy(id)) return null;
    this.asking[id] = true;
    try {
      return await ask();
    } finally {
      delete this.asking[id];
    }
  }
  /** Whether comments on the changes of a task can go to an agent: it may go on with them in this folder. */
  commentable(entry: Entry | undefined): boolean {
    if (!entry || !this.team || this.project?.write_mode === "read_only") return false;
    const helper = this.team.helpers[this.mentionsOf(this.team.id).indexOf(entry.agent)];
    const state = this.writeOf(entry.task_id)?.state;
    return !!helper && helperWrites(helper) && (state === "pending" || state === "applied" || state === "conflict") && !this.reworkedBy(entry.task_id);
  }
  addComment(taskId: string, at: Omit<DiffComment, "id" | "text">) {
    // An open one without text was a try.
    const list = written(this.comments[taskId] ?? []);
    const id = `c${Date.now().toString(36)}${list.length}`;
    this.comments[taskId] = [...list, { ...at, id, text: "" }];
    this.openComment = id;
  }
  writeComment(taskId: string, id: string, text: string) {
    const found = this.comments[taskId]?.find((c) => c.id === id);
    if (!found) return;
    found.text = text;
    this.saveComments();
  }
  /** Done with writing: an empty one goes away. */
  closeComment(taskId: string, id: string) {
    if (this.openComment === id) this.openComment = null;
    if (!this.comments[taskId]?.find((c) => c.id === id)?.text.trim()) this.removeComment(taskId, id);
  }
  removeComment(taskId: string, id: string) {
    this.keepComments(taskId, (this.comments[taskId] ?? []).filter((c) => c.id !== id));
  }
  private keepComments(taskId: string, list: DiffComment[]) {
    if (list.length) this.comments[taskId] = list;
    else delete this.comments[taskId];
    this.saveComments();
  }
  private saveComments() {
    const ids = new Set(Object.values(this.allEntries).flat().map((e) => e.task_id));
    this.keep(COMMENTS_KEY, JSON.stringify(savedComments($state.snapshot(this.comments), ids)));
  }
  /** The files of the open folder's diffs that were looked at. */
  private seen: Seen = $state({});
  hasSeen(path: string, print: string): boolean {
    return this.seen[this.current ?? ""]?.[path] === print;
  }
  markSeen(path: string, print: string | null) {
    if (!this.current) return;
    this.seen[this.current] = marked($state.snapshot(this.seen[this.current]), path, print);
    this.keep(SEEN_KEY, JSON.stringify($state.snapshot(this.seen)));
  }
  /** Sends the comments of a task to the agent that made the changes; it goes on with them. */
  async sendComments(entry: Entry, patch: string) {
    const id = entry.task_id;
    const goal = commentMessage($state.snapshot(this.comments[id] ?? []), patch);
    const sent = await this.askAbout(entry, () => this.goOn(entry, goal, "comments"));
    if (!sent) return;
    this.openComment = null;
    this.keepComments(id, []);
    this.scrollTo = sent;
  }
  /** Changes of a verification stay the user's: a revision is a patch of its own. */
  private goOn(entry: Entry, goal: string, by: Asked) {
    const id = entry.task_id;
    return entry.verification
      ? this.send(entry.agent, goal, [], { revise: { task_id: id, review: null } }, undefined, { by })
      : this.send(entry.agent, goal, [], undefined, undefined, { replyTo: id, by });
  }
  /** Asks the agent to fit its changes to what the folder has by now. */
  async askToAdapt(entry: Entry) {
    const goal = adaptMessage(this.writeOf(entry.task_id)?.conflicts ?? []);
    this.scrollTo = await this.askAbout(entry, () => this.send(entry.agent, goal, [], undefined, undefined, { replyTo: entry.task_id, by: "adapt" }));
  }
  /** Sends the agent back to its changes whose check failed. */
  async askForFix(entry: Entry) {
    const accept = this.writeOf(entry.task_id)?.accept;
    if (!accept) return;
    this.scrollTo = await this.askAbout(entry, () => this.goOn(entry, fixMessage(accept), "fix"));
  }

  /** Adds a message to a running task. False when its worker cannot take one. */
  steer(taskId: string, text: string): Promise<boolean> {
    return api.steerTask(taskId, text);
  }

  cancel(taskId: string) {
    return api.cancelTask(taskId);
  }

  /** Sets the write mode and the check command of the open folder. */
  async setWrite(mode: WriteMode, accept: string | null) {
    if (!this.current) return;
    // Whoever sets a check or takes it away knows of it.
    if (accept !== (this.project?.accept ?? null)) this.keep(checkKey(this.current), "1");
    const p = await api.setProjectWrite(this.current, mode, accept);
    this.projects = this.projects.map((x) => (x.path === p.path ? p : x));
  }

  /** Sets the setup command of the open folder (`/setup`). */
  async setSetup(setup: string | null) {
    if (!this.current) return;
    const p = await api.setProjectSetup(this.current, setup);
    this.projects = this.projects.map((x) => (x.path === p.path ? p : x));
  }

  /** Sets the picture command of the open folder (`/picture`). */
  async setPicture(picture: string | null) {
    if (!this.current) return;
    const p = await api.setProjectPicture(this.current, picture);
    this.projects = this.projects.map((x) => (x.path === p.path ? p : x));
  }

  async setTryOut(command: string | null) {
    if (!this.current) return;
    const p = await api.setProjectTryOut(this.current, command);
    this.projects = this.projects.map((x) => (x.path === p.path ? p : x));
  }

  /** The program that runs with the changes of a task, in a copy of its own; one at a time. */
  trying: TryRun | null = $state(null);
  async tryOut(project: string, taskId: string) {
    if (this.trying && !this.trying.over) return;
    this.trying = { taskId, project, phase: "copy", lines: [], address: null, over: null, stopped: false };
    const run = this.trying;
    try {
      const code = await api.tryOut(project, taskId, (e) => {
        if (e.type !== "output") return void (run.phase = e.type);
        const line = plainOutput(e.line);
        run.lines = [...run.lines.slice(1 - TRY_LINES), line];
        run.address ??= localAddress(line);
      });
      run.over = { code, why: "" };
    } catch (e) {
      run.over = { code: null, why: errorText(e) };
    }
    if (run.stopped && this.trying === run) this.trying = null;
  }
  /** Stops the program, or puts away what one that ended said. */
  async stopTrying() {
    const run = this.trying;
    if (!run) return;
    if (run.over) return void (this.trying = null);
    run.stopped = true;
    try {
      await api.stopTryOut();
    } catch (e) {
      run.stopped = false;
      this.error = errorText(e);
    }
  }

  /** Makes the pictures before and after a task's changes; one run for each folder. */
  async makePictures(project: string, taskId: string) {
    this.pictureRuns[project] ??= { running: null, stopped: false, error: null, warnings: null, ended: 0 };
    const run = this.pictureRuns[project]!;
    if (run.running) return;
    run.running = taskId;
    run.stopped = false;
    run.error = null;
    run.warnings = null;
    try {
      run.warnings = { taskId, list: await api.makePictures(project, taskId) };
    } catch (e) {
      if (!run.stopped) run.error = { taskId, message: errorText(e) };
    } finally {
      run.running = null;
      run.ended++;
    }
  }

  async stopPictures(project: string) {
    const run = this.pictureRuns[project];
    if (!run?.running) return;
    const taskId = run.running;
    run.stopped = true;
    try {
      await api.cancelRehearsal(project);
    } catch (e) {
      run.stopped = false;
      run.error = { taskId, message: errorText(e) };
    }
  }

  /** The record of a task's changes: the newest one known. */
  writeOf(taskId: string): WriteOutcome | null {
    return this.changes[taskId] ?? this.tasks[taskId]?.info?.result?.write ?? null;
  }

  /** A change of a folder was applied or undone: an answer about that folder is old. */
  private changed(project: string | null | undefined) {
    if (!project) return;
    this.verification[project]?.folderChanged();
    void this.checkUnsaved(project);
  }

  /** The files picked for an apply, per task; without an entry nothing is being picked. */
  picking: Record<string, string[]> = $state({});
  /** Opens or leaves the pick. It starts with every file inside the scope. */
  pickFiles(taskId: string, on: boolean) {
    const write = this.writeOf(taskId);
    if (on && write) this.picking[taskId] = write.files.filter((f) => f.in_scope).map((f) => f.path);
    else delete this.picking[taskId];
  }
  pickFile(taskId: string, path: string, on: boolean) {
    const rest = (this.picking[taskId] ?? []).filter((p) => p !== path);
    this.picking[taskId] = on ? [...rest, path] : rest;
  }

  pickMany(taskId: string, paths: string[], on: boolean) {
    const rest = (this.picking[taskId] ?? []).filter((p) => !paths.includes(p));
    this.picking[taskId] = on ? [...rest, ...paths] : rest;
  }

  /** Apply, Discard or Undo. Throws the message to show when it fails. */
  async act(taskId: string, action: ChangeAction, files?: string[]) {
    const project = this.tasks[taskId]?.info?.project ?? this.current;
    try {
      this.changes[taskId] = await api.changeAction(taskId, action, files);
      delete this.picking[taskId];
      if (action !== "discard") this.changed(project);
    } catch (e) {
      // The record may have changed (a conflict is saved); read it again.
      const view = await api.taskChanges(taskId).catch(() => null);
      if (view) this.changes[taskId] = view.write;
      throw e;
    }
  }

  /** Saves the changes of a task, or the undoing of them, in a commit. */
  async commit(taskId: string, message: string, leave: string[] = []) {
    this.changes[taskId] = await api.commitChanges(taskId, message, leave);
    const project = this.tasks[taskId]?.info?.project ?? this.current;
    if (!project) return;
    void this.checkGit(project);
    await this.checkUnsaved(project);
  }

  /** Tasks of this folder whose changes are applied, newest first, for the undo list. */
  async undoable(): Promise<[string, WriteOutcome][]> {
    const ids = this.entries.map((e) => e.task_id);
    if (!ids.length) return [];
    const list = await api.changesFor(ids);
    for (const [id, w] of list) this.changes[id] = w;
    return list.filter(([, w]) => w.state === "applied");
  }

  cancelAllRunning() {
    for (const t of this.liveForProject()) {
      void api.cancelTask(t.task_id);
    }
  }

  /** Approval requests of a running task that wait for the user, oldest first. */
  pendingApprovals(taskId: string): ApprovalRequest[] {
    const t = this.tasks[taskId];
    return !t || t.info?.phase === "done" ? [] : t.asks;
  }

  /** Running and queued tasks of every folder. */
  /** Running and queued tasks of folders that are not in the list: only the sidebar shows them. */
  liveElsewhere(): TaskInfo[] {
    return this.liveAll().filter((i) => !this.projects.some((p) => p.path === i.project));
  }

  liveAll(): TaskInfo[] {
    return Object.values(this.tasks)
      .map((t) => t.info)
      .filter((i): i is TaskInfo => !!i && i.phase !== "done");
  }

  liveForProject(): TaskInfo[] {
    return Object.values(this.tasks)
      .map((t) => t.info)
      .filter((i): i is TaskInfo => !!i && i.phase !== "done" && i.project === this.current);
  }

  /** The agent picked with /use in a folder; null when none. */
  pickOf(project: string): string | null {
    return localStorage.getItem(pickKey(project));
  }

  setPick(project: string, agent: string | null) {
    if (agent) this.keep(pickKey(project), agent);
    else localStorage.removeItem(pickKey(project));
  }

  /** When the folder's topic began, in milliseconds; 0 when it never did. */
  markOf(project: string): number {
    return (this.projects.find((p) => p.path === project)?.topic_unix ?? 0) * 1000;
  }

  /** A new topic from now, for the tasks of the conversation and of the main agent. */
  setMark(project: string): Promise<void> {
    return this.startTopic(project, Math.floor(Date.now() / 1000));
  }

  async setSpending(spending: SpendingMode) {
    if (!this.current || this.savingSpending) return;
    this.savingSpending = true;
    try {
      const p = await api.setProjectSpending(this.current, spending);
      this.projects = this.projects.map((x) => (x.path === p.path ? p : x));
    } finally {
      this.savingSpending = false;
    }
  }

  async setLimits(limitMinutes: number | null, budgetUsd: number | null) {
    if (!this.current) return;
    await api.setProjectLimits(this.current, limitMinutes, budgetUsd);
    await this.loadProjects();
  }

  async setRounds(rounds: number | null) {
    if (!this.current) return;
    await api.setProjectRounds(this.current, rounds);
    await this.loadProjects();
  }

  /** What /clear puts away: finished tasks. One that failed unseen stays, like those that run or wait for the user. */
  private readonly canClear = (e: Entry) => !e.cleared && this.isFinished(e) && !this.failedUnseen(e.task_id);
  clearable(project: string): { gone: number; stay: number } {
    const shown = (this.allEntries[project] ?? []).filter((e) => !e.cleared);
    const gone = shown.filter(this.canClear).length;
    return { gone, stay: shown.length - gone };
  }
  /** Also a new topic: the next task must not take along what the user no longer sees. */
  async clearConversation(project: string) {
    await this.setMark(project);
    const list = this.allEntries[project] ?? [];
    const gone = new Set(list.filter(this.canClear).map((e) => e.task_id));
    if (!gone.size) return;
    this.saveEntries(project, list.map((e) => (gone.has(e.task_id) ? { ...e, cleared: true } : e)));
    for (const id of gone) this.setArchived(id, true);
    if (this.focusTask && gone.has(this.focusTask)) this.focusTask = null;
  }

  /** The sent lines of a folder, oldest first, with agent names in the chosen language. */
  history(project = this.current): string[] {
    return project ? this.historyLines(project) : [];
  }
  private historyLines(project: string): string[] {
    try {
      const saved = JSON.parse(localStorage.getItem(historyKey(project)) ?? "[]") as unknown;
      return Array.isArray(saved) ? historyLines(saved.filter((x): x is string => typeof x === "string")) : [];
    } catch {
      return [];
    }
  }

  pushHistory(project: string, line: string) {
    const h = this.history(project).filter((x) => x !== line);
    h.push(line);
    this.keep(historyKey(project), JSON.stringify(keepHistory(h)));
  }

  private onTask(info: TaskInfo) {
    const t = this.tasks[info.task_id];
    // Events can overtake the answer of start_task, and liveTasks can be older than an event:
    // never go back to an earlier phase.
    const rank = { queued: 0, running: 1, done: 2 } as const;
    // A task first seen as done ended before this window followed it.
    const ended = info.phase === "done" && !!t && t.info?.phase !== "done";
    if (!(t?.info && rank[t.info.phase] > rank[info.phase])) {
      if (t) {
        t.info = info;
        t.state = info.result ? endState(info.result) : info.phase;
        t.since ??= Date.now();
      } else {
        const state = info.result ? endState(info.result) : info.phase;
        this.tasks[info.task_id] = { info, steps: [], state, tools: 0, asks: info.ask ? [info.ask] : [], since: Date.now(), began: null };
      }
      // The time in the queue does not count as work.
      if (info.phase === "running") this.tasks[info.task_id]!.began ??= Date.now();
    }
    this.addMcpEntry(info);
    if (info.result) {
      this.completions.get(info.task_id)?.(info.result);
      this.completions.delete(info.task_id);
    }
    if (ended) this.left?.ended.push(info.task_id);
    // One that the user stopped is no news.
    // A failure counts as seen only once it is on the screen: it may be far from where one reads.
    if (ended && info.result?.status !== "cancelled" && (isFailure(this.tasks[info.task_id]?.state) || !this.inSight(info.project)) && !this.unseen.includes(info.task_id)) {
      this.keepUnseen([...this.unseen, info.task_id]);
    }
    if (ended) this.usageTick++;
    if (ended && info.cli === "codex" && info.auth === "subscription") void this.askCodexLimits();
    // The reason may be a repository that is gone or has no commit.
    if (ended && isFailure(this.tasks[info.task_id]?.state)) void this.checkGit(info.project);
    if (ended && info.result?.write?.state === "applied") this.changed(info.project);
  }

  /** A task a main CLI started through MCP gets a conversation entry in its folder, once. */
  private addMcpEntry(info: TaskInfo) {
    if (info.origin !== "mcp" || !this.projects.some((p) => p.path === info.project)) return;
    const list = this.allEntries[info.project] ?? readEntries(info.project);
    // Test the entries, not tasks[id]: onStep may have created that one.
    if (list.some((e) => e.task_id === info.task_id)) return;
    this.saveEntries(
      info.project,
      keepNewest(
        [...list, { task_id: info.task_id, goal: info.goal, agent: info.agent, created: Date.now(), origin: "mcp" as const }],
        MAX_ENTRIES,
        this.mustStay,
      ),
    );
  }

  private onStep(taskId: string, event: AgentEvent) {
    let t = this.tasks[taskId];
    if (!t) {
      this.tasks[taskId] = { info: null, steps: [], state: "running", tools: 0, asks: [], since: Date.now(), began: null };
      t = this.tasks[taskId]!;
    }
    t.since ??= Date.now();
    // Only a worker that runs sends steps; the question before a paid run is Mandor's own.
    if (!(event.type === "approval_request" && event.kind === "paid_run")) t.began ??= Date.now();
    if (event.type === "tool_call") t.tools++;
    else if (event.type === "approval_request") {
      t.asks = [...t.asks.filter((a) => a.approval_id !== event.approval_id), event];
    } else if (event.type === "approval_resolved") {
      t.asks = t.asks.filter((a) => a.approval_id !== event.approval_id);
      // The worker that asked is gone when the next run starts, so its requests go with it.
    } else if (event.type === "next_run") t.asks = [];
    t.steps = appendStep(t.steps, event);
  }
}

export const store = new AppStore();
