// The Terminal tab's sessions: up to four per project folder, each running one agent of the
// folder's team (Claude Code or Codex) in a pseudo-terminal. The user types in it.
//
// The only thing sent to a session is what xterm reports from the keyboard and from
// pasting (onData), which includes the terminal's standard replies to the program's own
// queries, as in any terminal. Mandor never writes a prompt or presses Enter. The one thing
// it reads from the output is the status report a program sends about itself (OSC 7501,
// decision D3 of docs/prd/herdr-core-terminal.md): the screen is drawn and nothing else.
//
// A session can also run a CLI's own sign-in (Part C of docs/prd/workers-in-terminals.md): it
// shows in the helper's tile and is not one of the four.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { tick } from "svelte";
import { activeReport, applyReport, isStatusQuery, STATUS_ANSWER, type AgentReports } from "./agentstatus";
import { api, errorText, type CliId, type TaskTerminal, type TermInfo } from "./api";
import { t } from "./i18n";
import { store } from "./store.svelte";
import { takeTerminal } from "./taskterm";
import { panelKeys, taskTerms, termKeys, termStatus } from "./termstate.svelte";

type TermEvent = { type: "output"; data: string } | { type: "exit"; code: number | null };

interface Session {
  id: number | null;
  project: string;
  agent: string;
  /** The CLI whose sign-in it runs; null runs the agent. */
  login: CliId | null;
  /** The CLI whose installer or sign-in it runs in a dialog; it belongs to no folder. */
  program?: { cli: CliId; login: boolean };
  term: Terminal;
  fit: FitAddon;
  el: HTMLDivElement;
  reports: AgentReports;
  /** Asked to take the focus before it was in the page. */
  wantsFocus?: boolean;
  /** Typed or answered before the id was known. */
  queued: string;
  /** The task that runs in it; missing for the user's own terminals. */
  task?: string;
}

function cssVar(name: string, fallback: string): string {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return v || fallback;
}

/** Rust takes `#rrggbb` only; a minified style sheet may shorten a color. */
function color(name: string, fallback: string): string {
  const v = cssVar(name, fallback).replace(/^#([\da-f])([\da-f])([\da-f])$/i, "#$1$1$2$2$3$3");
  return /^#[\da-f]{6}$/i.test(v) ? v : fallback;
}

/** What xterm draws with, and what the program is told when it asks for the colors. */
function colors() {
  return {
    fg: color("--text", "#ededee"),
    bg: color("--ground", "#171718"),
    cursor: color("--accent", "#f2f2f3"),
  };
}

class Terms {
  private status = termStatus;
  private sessions = new Map<number, Session>();
  private lastKey = 0;
  private focused = new Map<string, number>();
  private taking: Promise<void> | null = null;
  private watching: Promise<void> | null = null;
  /** The key of each task terminal's session, by terminal number. */
  private taskKeys = new Map<number, number>();
  private ended = new Set<number>();
  /** The running terminals are in the window. */
  loaded = false;

  /**
   * Takes in the terminals that run without this window. Once it worked it is not asked again,
   * because listing ends the terminals that belong to the window.
   */
  ready(): Promise<void> {
    this.taking ??= this.takeIn().then(
      () => {
        this.loaded = true;
      },
      (e) => {
        this.taking = null;
        throw e;
      },
    );
    return this.taking;
  }

  /** Follows the terminals that tasks run in; once it worked it is not asked again. */
  watchTasks(): Promise<void> {
    this.watching ??= this.takeInTasks().catch((e) => {
      this.watching = null;
      throw e;
    });
    return this.watching;
  }

  /** The session key of a task's terminal, for `show`, `fit` and `focus`. */
  taskKey(terminal: number): number | undefined {
    return this.taskKeys.get(terminal);
  }

  /** Makes a session; its program starts when it is first shown. */
  open(project: string, agent: string, login: CliId | null = null): number {
    const key = ++this.lastKey;
    this.sessions.set(key, this.create(key, project, agent, undefined, login));
    return key;
  }

  /** A session that runs the installer of a CLI, or its own sign-in. The user pressed the button for it. */
  program(cli: CliId, login: boolean): number {
    const key = this.open("", cli, login ? cli : null);
    const s = this.sessions.get(key)!;
    s.program = { cli, login };
    // It lies in a dialog, which has the color of the other terminals.
    s.term.options.theme = { ...s.term.options.theme, background: color("--bg", "#0d0d0d") };
    return key;
  }

  /** Puts the session in `host`; the first time, starts the program with that size. */
  show(key: number, host: HTMLElement) {
    const s = this.sessions.get(key);
    if (!s) return;
    host.appendChild(s.el);
    // Shown again, or taken in while it runs, the tile may still have the layout of one column:
    // a fit now would resize the program twice. The tile's ResizeObserver fits it once the
    // layout is final.
    if (s.term.element) return;
    s.term.open(s.el);
    if (s.wantsFocus) {
      s.wantsFocus = false;
      s.term.focus();
    }
    if (s.id !== null) return;
    this.fitNow(s);
    void this.start(key, s);
  }

  /** Called when the tile's size changes. */
  fit(key: number) {
    const s = this.sessions.get(key);
    if (s) this.fitNow(s);
  }

  focus(key: number) {
    const s = this.sessions.get(key);
    if (!s) return;
    if (s.term.element) s.term.focus();
    else s.wantsFocus = true;
  }

  /** The folder's terminal that had the focus last, else its first one. */
  last(project: string): number | undefined {
    const keys = panelKeys(project);
    const key = this.focused.get(project);
    return key !== undefined && keys.includes(key) ? key : keys[0];
  }

  /** Ends the program and starts it again in a clean terminal, in the same tile. */
  async restart(key: number, host: HTMLElement) {
    const old = this.sessions.get(key);
    if (!old) return;
    // It runs and only could not be shown: ending it would lose its work. Its tile says why it fails.
    if (old.id !== null && this.status[key]?.state === "failed") return this.attach(key, old).catch(() => {});
    if (old.id !== null) await invoke("terminal_close", { id: old.id });
    if (this.sessions.get(key) !== old) return;
    // The tile may be a new one by now; the old screen is in the one that is shown.
    const at = old.el.parentElement ?? host;
    old.term.dispose();
    old.el.remove();
    this.sessions.set(key, this.create(key, old.project, old.agent, undefined, old.login));
    this.show(key, at);
  }

  /** Forgets the sessions that could not start, so that the next visit tries again. */
  dropFailed() {
    for (const [key, s] of [...this.sessions]) {
      // One that has an id runs.
      if (s.id === null && this.status[key]?.state === "failed") this.drop(key, s);
    }
  }

  /** Ends the program and forgets the session; when it cannot be ended, both stay. */
  async close(key: number) {
    const s = this.sessions.get(key);
    if (!s) return;
    if (s.id !== null) await invoke("terminal_close", { id: s.id });
    if (this.sessions.get(key) === s) this.drop(key, s);
  }

  /**
   * After a sign-in ended: looks again, and closes each ended sign-in whose login is saved now.
   * All of them, because of two checks at once only the later one is kept.
   */
  private async closeSignedIn() {
    await store.detect();
    for (const [key, s] of [...this.sessions]) {
      if (!s.login || this.status[key]?.state !== "exited") continue;
      if (store.detection?.clis.find((c) => c.cli === s.login)?.saved_login !== true) continue;
      const tile = s.el.closest<HTMLElement>(".tile");
      const inside = !!tile?.contains(document.activeElement);
      await this.close(key).catch((e) => (store.error = errorText(e)));
      if (!inside) continue;
      await tick();
      // The focus was in the terminal that is gone: it stays in the tile.
      if (!document.activeElement || document.activeElement === document.body) tile!.focus();
    }
  }

  /** Takes the session out of the window; its program is not touched. */
  private drop(key: number, s: Session) {
    this.sessions.delete(key);
    delete this.status[key];
    s.term.dispose();
    s.el.remove();
  }

  private async takeIn() {
    const made: [number, Session][] = [];
    try {
      for (const info of await api.terminalList()) {
        const tile = this.adopt(info);
        made.push(tile);
        await this.attach(...tile);
      }
    } catch (e) {
      for (const [key, s] of made) this.drop(key, s);
      throw e;
    }
  }

  private async takeInTasks() {
    // The listener first: a change while the list is on its way is not missed.
    const stop = await listen<TaskTerminal>("mandor://task-terminal", (e) => this.onTask(e.payload, false));
    try {
      for (const info of await api.taskTerminals()) this.onTask(info, true);
    } catch (e) {
      stop();
      throw e;
    }
  }

  private onTask(info: TaskTerminal, listed: boolean) {
    const took = takeTerminal(taskTerms, this.ended, info, Date.now(), listed);
    const known = this.taskKeys.get(info.terminal);
    if (took === "ended") {
      this.taskKeys.delete(info.terminal);
      const s = known === undefined ? undefined : this.sessions.get(known);
      if (s) this.drop(known!, s);
    } else if (took !== "ignored" && known === undefined) {
      const key = ++this.lastKey;
      const s = this.create(key, info.project, info.agent, info.task_id);
      this.sessions.set(key, s);
      this.taskKeys.set(info.terminal, key);
      s.id = info.terminal;
      s.term.resize(info.cols, info.rows);
      this.followSize(s);
      void this.attach(key, s).catch((e) => {
        if (this.sessions.get(key) === s) store.error = errorText(e);
      });
    }
  }

  /** A task's terminal takes no input once its result is on the way or it has ended. */
  private typable(terminal: number): boolean {
    const state = taskTerms[terminal]?.state;
    return state !== undefined && state !== "sending";
  }

  /** Shows terminals that ran without a tile; one that cannot be attached says why in its tile. */
  async found(infos: TermInfo[]) {
    for (const info of infos) await this.attach(...this.adopt(info)).catch(() => {});
  }

  /** A tile for a program that runs already. */
  private adopt(info: TermInfo): [number, Session] {
    const key = ++this.lastKey;
    const s = this.create(key, info.project, info.agent, undefined, info.login ? (info.cli as CliId) : null);
    this.sessions.set(key, s);
    s.id = info.id;
    s.term.resize(info.cols, info.rows);
    this.started(key, info);
    this.followSize(s);
    return [key, s];
  }

  private async attach(key: number, s: Session) {
    // A task's terminal has no status of this kind.
    const st = this.status[key];
    // Before the attach, which may report that the program has ended.
    if (st) st.state = "running";
    try {
      await invoke("terminal_attach", { id: s.id!, colors: colors(), onEvent: this.channel(key, s) });
    } catch (e) {
      if (st) {
        st.state = "failed";
        st.message = errorText(e);
      }
      throw e;
    }
  }

  private fitNow(s: Session) {
    if (s.term.options.fontSize !== store.termSize) s.term.options.fontSize = store.termSize;
    try {
      if (s.el.clientWidth > 0 && s.el.clientHeight > 0) s.fit.fit();
    } catch {
      // Not laid out yet; the next resize fits it.
    }
  }

  private create(key: number, project: string, agent: string, task?: string, login: CliId | null = null): Session {
    const el = document.createElement("div");
    el.className = "term-host";
    const reduceMotion =
      typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
    const { fg, bg, cursor } = colors();
    const term = new Terminal({
      cursorBlink: !reduceMotion,
      fontFamily: cssVar("--mono", "Consolas, monospace"),
      fontSize: store.termSize,
      fontWeight: 350,
      fontWeightBold: 600,
      scrollback: 5000,
      allowProposedApi: false,
      // The blue and red of the programs are too dark on our ground: xterm makes them lighter up to this.
      minimumContrastRatio: 4.5,
      theme: {
        background: bg,
        foreground: fg,
        cursor,
        selectionBackground: color("--line-strong", "#4a4a4a"),
      },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    // Ctrl+C copies when text is selected and Ctrl+V pastes (as in Windows Terminal);
    // returning false hands the key to the browser, whose copy and paste events xterm
    // turns into a copy of the selection or a paste typed by the user.
    term.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown" || !e.ctrlKey || e.altKey) return true;
      const k = e.key.toLowerCase();
      if (k === "c" && (e.shiftKey || term.hasSelection())) return false;
      if (k === "v") return false;
      return true;
    });
    const s: Session = {
      id: null,
      project,
      agent,
      login,
      term,
      fit,
      el,
      reports: new Map(),
      queued: "",
      task,
    };
    if (task === undefined) {
      el.addEventListener("focusin", () => {
        if (!login) this.focused.set(project, key);
      });
    } else {
      // The user's own typing and pasting keeps the task open. Not onData: xterm's replies go
      // that way too. These run before the data is sent; capture, as xterm stops the paste.
      const hold = () => {
        if (s.id !== null && this.typable(s.id)) void api.taskTerminalHold(task).catch(() => {});
      };
      term.onKey(hold);
      el.addEventListener("paste", hold, true);
      // Also composition, and text that comes without a key: emoji panel, voice, touch keyboard.
      el.addEventListener("beforeinput", hold, true);
    }
    // Only what the user types or pastes, and the terminal's replies, reach the program.
    term.onData((data) => {
      if (s.id === null) s.queued += data;
      else if (s.task === undefined || this.typable(s.id)) this.send(s.id, data);
    });
    term.parser.registerOscHandler(7501, (data) => {
      // Output of a replaced program can still be parsed: it must not report for the new one.
      if (this.sessions.get(key) !== s) return true;
      if (isStatusQuery(data)) {
        term.input(STATUS_ANSWER, false);
      } else {
        const st = this.status[key];
        // Output still being parsed after the end must not bring a report back.
        if (st && st.state !== "exited") {
          s.reports = applyReport(s.reports, data);
          st.report = activeReport(s.reports);
        }
      }
      return true;
    });
    // Not among the user's terminals: no tile, count or sidebar entry of their kind.
    if (task !== undefined) return s;
    this.status[key] = {
      project,
      agent,
      login,
      state: "starting",
      cliName: null,
      auth: null,
      message: null,
      code: null,
      report: null,
      survives: false,
      note: null,
    };
    return s;
  }

  private send(id: number, data: string) {
    void invoke("terminal_input", { id, data }).catch(() => {});
  }

  /** What the program prints and how it ends. */
  private channel(key: number, s: Session): Channel<TermEvent> {
    const channel = new Channel<TermEvent>();
    channel.onmessage = (ev) => {
      if (this.sessions.get(key) !== s) return;
      if (ev.type === "output") {
        s.term.write(ev.data);
      } else {
        const st = this.status[key];
        if (st) {
          st.state = "exited";
          st.code = ev.code;
          st.report = null;
        }
        s.reports = new Map();
        s.term.write(`\r\n\x1b[90m[${t("finished", "selesai")}]\x1b[0m\r\n`);
        if (s.login) void this.closeSignedIn();
      }
    };
    return channel;
  }

  private started(key: number, info: TermInfo) {
    const st = this.status[key];
    if (!st) return;
    st.cliName = info.cli_name;
    st.auth = info.auth;
    st.survives = info.survives;
    st.note = info.note;
    // The end may be known before this answer: an ended program stays ended.
    if (st.state === "starting") st.state = "running";
  }

  private followSize(s: Session) {
    s.term.onResize(({ cols, rows }) => {
      if (s.id !== null) void invoke("terminal_resize", { id: s.id, cols, rows }).catch(() => {});
    });
  }

  private async start(key: number, s: Session) {
    // The size may change before the answer comes; it is compared then.
    const { cols: sentCols, rows: sentRows } = s.term;
    try {
      const info = await invoke<TermInfo>(s.program ? "program_open" : "terminal_open", {
        ...(s.program ?? { project: s.project, agent: s.agent, login: s.login !== null }),
        cols: sentCols,
        rows: sentRows,
        colors: colors(),
        onEvent: this.channel(key, s),
      });
      if (this.sessions.get(key) !== s) {
        await invoke("terminal_close", { id: info.id }).catch(() => {});
        return;
      }
      s.id = info.id;
      this.started(key, info);
      if (s.queued) this.send(info.id, s.queued);
      s.queued = "";
      this.followSize(s);
      const { cols, rows } = s.term;
      if (cols !== sentCols || rows !== sentRows) {
        void invoke("terminal_resize", { id: info.id, cols, rows }).catch(() => {});
      }
      this.fitNow(s);
    } catch (e) {
      const st = this.status[key];
      if (st && this.sessions.get(key) === s) {
        st.state = "failed";
        st.message = errorText(e);
      }
    }
  }
}

export const terms = new Terms();
