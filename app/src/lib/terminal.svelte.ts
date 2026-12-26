// The terminal panel: one session per project folder, running the folder's main agent
// (Claude Code or Codex) in a pseudo-terminal. The user types in it.
//
// The only thing sent to a session is what xterm reports from the keyboard and from
// pasting (onData), which includes the terminal's standard replies to the program's own
// queries, as in any terminal. Mandor never writes a prompt, presses Enter or reads the
// output: the output is drawn and nothing else.
import { Channel, invoke } from "@tauri-apps/api/core";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { errorText } from "./api";
import { t } from "./i18n";
import { termStatus } from "./termstate.svelte";

interface TermInfo {
  id: number;
  cli: string;
  cli_name: string;
  auth: string;
}

type TermEvent = { type: "output"; data: string } | { type: "exit"; code: number | null };

interface Session {
  id: number | null;
  term: Terminal;
  fit: FitAddon;
  el: HTMLDivElement;
}

function cssVar(name: string, fallback: string): string {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return v || fallback;
}

class Terms {
  private status = termStatus;
  private sessions = new Map<string, Session>();

  /** Shows the folder's session in `host`, starting it the first time. */
  attach(project: string, host: HTMLElement) {
    let s = this.sessions.get(project);
    if (!s) {
      s = this.create(project);
      this.sessions.set(project, s);
      host.appendChild(s.el);
      s.term.open(s.el);
      this.fitNow(s);
      void this.start(project, s);
    } else {
      host.appendChild(s.el);
      this.fitNow(s);
    }
    s.term.focus();
  }

  /** Called when the panel's size changes. */
  fit(project: string) {
    const s = this.sessions.get(project);
    if (s) this.fitNow(s);
  }

  focus(project: string) {
    this.sessions.get(project)?.term.focus();
  }

  /** Ends the program and starts it again in a clean terminal. */
  async restart(project: string, host: HTMLElement) {
    await this.close(project);
    this.attach(project, host);
  }

  /** Forgets the sessions that could not start, so that the next visit tries again. */
  dropFailed() {
    for (const project of [...this.sessions.keys()]) {
      if (this.status[project]?.state === "failed") void this.close(project);
    }
  }

  /** Ends the program and forgets the session. */
  async close(project: string) {
    const s = this.sessions.get(project);
    if (!s) return;
    this.sessions.delete(project);
    delete this.status[project];
    if (s.id !== null) await invoke("terminal_close", { id: s.id }).catch(() => {});
    s.term.dispose();
    s.el.remove();
  }

  private fitNow(s: Session) {
    try {
      if (s.el.clientWidth > 0 && s.el.clientHeight > 0) s.fit.fit();
    } catch {
      // Not laid out yet; the next resize fits it.
    }
  }

  private create(project: string): Session {
    const el = document.createElement("div");
    el.className = "term-host";
    const reduceMotion =
      typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
    const term = new Terminal({
      cursorBlink: !reduceMotion,
      fontFamily: cssVar("--mono", "Consolas, monospace"),
      fontSize: 13,
      scrollback: 5000,
      allowProposedApi: false,
      theme: {
        background: cssVar("--bg", "#12151c"),
        foreground: cssVar("--text", "#e6e9ef"),
        cursor: cssVar("--accent", "#f2b233"),
        selectionBackground: "#3a4256",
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
    this.status[project] = { state: "starting", cliName: null, auth: null, message: null, code: null };
    return { id: null, term, fit, el };
  }

  private async start(project: string, s: Session) {
    const channel = new Channel<TermEvent>();
    channel.onmessage = (ev) => {
      if (this.sessions.get(project) !== s) return;
      if (ev.type === "output") {
        s.term.write(ev.data);
      } else {
        const st = this.status[project];
        if (st) {
          st.state = "exited";
          st.code = ev.code;
        }
        s.term.write(`\r\n\x1b[90m[${t("finished", "selesai")}]\x1b[0m\r\n`);
      }
    };
    // The size may change before the answer comes; it is compared then.
    const { cols: sentCols, rows: sentRows } = s.term;
    try {
      const info = await invoke<TermInfo>("terminal_open", {
        project,
        cols: sentCols,
        rows: sentRows,
        onEvent: channel,
      });
      if (this.sessions.get(project) !== s) {
        await invoke("terminal_close", { id: info.id }).catch(() => {});
        return;
      }
      s.id = info.id;
      const st = this.status[project];
      if (st) {
        st.cliName = info.cli_name;
        st.auth = info.auth;
        if (st.state === "starting") st.state = "running";
      }
      // Only what the user types or pastes reaches the program.
      s.term.onData((data) => {
        if (s.id !== null) void invoke("terminal_input", { id: s.id, data }).catch(() => {});
      });
      const resize = ({ cols, rows }: { cols: number; rows: number }) => {
        if (s.id !== null) void invoke("terminal_resize", { id: s.id, cols, rows }).catch(() => {});
      };
      s.term.onResize(resize);
      if (s.term.cols !== sentCols || s.term.rows !== sentRows) resize(s.term);
      this.fitNow(s);
      s.term.focus();
    } catch (e) {
      const st = this.status[project];
      if (st) {
        st.state = "failed";
        st.message = errorText(e);
      }
    }
  }
}

export const terms = new Terms();
