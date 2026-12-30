// The steps of a task as short lines: what kind of step it is, a word for it, and what it was about.
// Pure functions: no Svelte, no DOM, so node can test them (tests/steps.test.mjs).
import type { AgentEvent } from "./api";
import { t } from "./i18n.ts";
import { decisionWords } from "./tiles.ts";

export type StepKind =
  | "read"
  | "search"
  | "edit"
  | "run"
  | "web"
  | "tool"
  | "message"
  | "thought"
  | "permission"
  | "retry"
  | "start"
  | "error";

export interface StepLine {
  kind: StepKind;
  /** What was done: "Read", "Run". Empty when the text says it. */
  verb: string;
  text: string;
  /** The text is a path, a command or a query: something for a machine. */
  code: boolean;
  /** Only in the full list: the agent's own words. */
  full: boolean;
}

// Every CLI names its tools in its own way; the names are compared in lowercase, without "_" and "-".
const TOOLS: [StepKind, string[]][] = [
  ["read", ["read", "readfile", "readmanyfiles", "view", "viewfile", "cat", "notebookread"]],
  ["search", ["grep", "glob", "search", "find", "ls", "list", "listdir", "listdirectory", "grepsearch", "findbyname", "searchfilecontent", "codebasesearch", "astgrep"]],
  ["edit", ["edit", "multiedit", "write", "writefile", "writetofile", "replace", "replacefilecontent", "multireplacefilecontent", "strreplace", "patch", "applypatch", "createfile", "notebookedit", "astedit"]],
  ["run", ["shell", "bash", "powershell", "exec", "runcommand", "runshellcommand", "commandexecution", "python"]],
  ["web", ["websearch", "webfetch", "searchweb", "fetch", "readurlcontent", "googlewebsearch", "browser"]],
];
const KINDS = new Map(TOOLS.flatMap(([kind, names]) => names.map((name): [string, StepKind] => [name, kind])));

/** What a tool does, by its name. An MCP tool (`server/tool`) is a tool like any other. */
export function toolKind(name: string): StepKind {
  return KINDS.get(name.toLowerCase().replace(/[_-]/g, "")) ?? "tool";
}

function verb(kind: StepKind): string {
  switch (kind) {
    case "read":
      return t("Read", "Baca");
    case "search":
      return t("Search", "Cari");
    case "edit":
      return t("Edit", "Ubah");
    case "run":
      return t("Run", "Jalankan");
    case "web":
      return t("Web", "Web");
    default:
      return "";
  }
}

/** The answer without the closing <mandor-result> block, which is for Mandor and not for people. */
export function withoutResult(text: string): string {
  return text.replace(/<mandor-result>[\s\S]*?<\/mandor-result>/g, "").trim();
}

/** One line per event; null for one that says nothing to the user. */
export function stepLine(e: AgentEvent): StepLine | null {
  switch (e.type) {
    case "tool_call": {
      const kind = toolKind(e.name);
      // A tool that Mandor does not know keeps its own name.
      if (kind === "tool" || !e.detail) return { kind, verb: e.detail ? e.name : "", text: e.detail || e.name, code: true, full: false };
      return { kind, verb: verb(kind), text: e.detail, code: true, full: false };
    }
    case "file_change": {
      const word =
        e.change === "add" ? t("Add", "Tambah") : e.change === "delete" ? t("Delete", "Hapus") : verb("edit");
      return { kind: "edit", verb: word, text: e.path, code: true, full: false };
    }
    case "message": {
      const text = withoutResult(e.text);
      return text ? { kind: "message", verb: "", text, code: false, full: true } : null;
    }
    case "reasoning":
      return e.text.trim() ? { kind: "thought", verb: "", text: e.text, code: false, full: true } : null;
    case "error":
      return { kind: "error", verb: "", text: e.message, code: false, full: false };
    case "approval_request": {
      const asks = t("Asks permission", "Minta izin");
      if (e.kind === "paid_run") return { kind: "permission", verb: asks, text: t(`to use a paid API: ${e.reason ?? ""}`, `memakai API berbayar: ${e.reason ?? ""}`), code: false, full: false };
      if (e.command) return { kind: "permission", verb: asks, text: e.command, code: true, full: false };
      const what = e.kind === "file_change" ? t("to write a file", "menulis file") : t("to run a command", "menjalankan perintah");
      return { kind: "permission", verb: "", text: `${asks} ${what}`, code: false, full: false };
    }
    case "approval_resolved":
      return {
        kind: "permission",
        verb: t("Permission", "Izin"),
        text: decisionWords(e.decision) ?? t("not answered before the task ended", "tidak dijawab sebelum tugas selesai"),
        code: false,
        full: false,
      };
    case "next_run":
      return { kind: "retry", verb: `${t("Attempt", "Percobaan")} ${e.number}`, text: `${e.worker}. ${e.reason}`, code: false, full: false };
    case "started":
      return e.model ? { kind: "start", verb: t("Started with", "Mulai dengan"), text: e.model, code: false, full: false } : null;
    default:
      return null;
  }
}

/**
 * A path in two parts, so that the file's name can stand out: "src/lib/" and "api.ts". What is not
 * plainly one path stays whole.
 */
export function pathParts(text: string): { folder: string; name: string } {
  if (/\s/.test(text)) return { folder: "", name: text };
  const at = Math.max(text.lastIndexOf("/"), text.lastIndexOf("\\"));
  if (at < 0 || at === text.length - 1) return { folder: "", name: text };
  return { folder: text.slice(0, at + 1), name: text.slice(at + 1) };
}
