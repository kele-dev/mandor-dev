// Typed wrappers around the commands in app/src-tauri/src/commands.rs.
import type { Lost } from "./lost";
import { Channel, invoke } from "@tauri-apps/api/core";
import { mentionLabel, t, type Lang } from "./i18n.ts";

export type CliId = "claude" | "codex" | "agy" | "opencode" | "omp";
export type AuthMode = "api_key" | "subscription";
/** In the order of the window and of `Role::ALL` in mandor-core; "custom" is one the user wrote. */
export type Role =
  | "planner"
  | "researcher"
  | "designer"
  | "coder"
  | "debugger"
  | "tester"
  | "reviewer"
  | "security"
  | "custom";

export const CLI_NAMES: Record<CliId, string> = {
  claude: "Claude Code",
  codex: "Codex",
  agy: "Antigravity",
  opencode: "OpenCode",
  omp: "omp",
};
export const ALL_CLIS: CliId[] = ["claude", "codex", "agy", "opencode", "omp"];

/** The built-in roles. The labels are getters: they follow the language. `mention` is the stored name. */
export const ROLES: {
  id: Exclude<Role, "custom">;
  readonly label: string;
  mention: string;
  writes: boolean;
}[] = [
  { id: "planner", get label() { return t("Planner", "Perencana"); }, mention: "perencana", writes: false },
  { id: "researcher", get label() { return t("Researcher", "Peneliti"); }, mention: "peneliti", writes: false },
  { id: "designer", get label() { return t("UI designer", "Desainer UI"); }, mention: "desainer", writes: true },
  { id: "coder", get label() { return t("Coder", "Penulis kode"); }, mention: "penulis", writes: true },
  { id: "debugger", label: "Debugger", mention: "debugger", writes: true },
  { id: "tester", get label() { return t("Tester", "Penguji"); }, mention: "penguji", writes: true },
  { id: "reviewer", label: "Reviewer", mention: "reviewer", writes: false },
  { id: "security", get label() { return t("Security auditor", "Auditor keamanan"); }, mention: "auditor", writes: false },
];
/** Roles that write run on Claude Code or Codex only. */
export const WRITE_CLIS: CliId[] = ["claude", "codex"];
/** The login a helper needs for its tasks to run in a terminal the user sees, or null for none (`CliId::terminal_auth`). */
export const terminalAuth = (cli: CliId): AuthMode | null =>
  cli === "codex" || cli === "agy" ? "subscription" : cli === "opencode" || cli === "omp" ? "api_key" : null;
export const helperWrites = (h: Pick<Helper, "role" | "custom">) =>
  h.role === "custom" ? !!h.custom?.writes : (ROLES.find((x) => x.id === h.role)?.writes ?? false);

/** Whether tasks can write in a folder; all but `ready` keep them from it. */
export type GitState =
  /** `branch` is what the next commit goes to; null while Git stands on none. */
  | { state: "ready"; branch: string | null }
  /** `gone`: the folder was moved, renamed or removed. */
  | { state: "gone" | "no_git" | "no_repo" | "no_commit" | "not_trusted" }
  | { state: "empty_branch"; branch: string }
  | { state: "other"; why: string };
/** Which commits GitHub has; `repo` is empty when the folder has no place there. */
export interface Sent { repo: string; sent: string[]; waiting: string[] }
/** What a push would send. */
export interface PushPlan {
  repo: string;
  branch: string;
  /** The branch on GitHub. */
  target: string;
  head: string;
  commits: { id: string; subject: string }[];
  count: number;
  /** GitHub has commits that are not here. */
  newer: boolean;
  /** The branch is new on GitHub. */
  first: boolean;
  secrets: string[];
}
/** The setup of the copy runs, then the program, and what both of its outputs say. */
export type TryEvent = { type: "setup" | "running" } | { type: "output"; line: string };
/** One window of a plan, such as five hours or a week. */
export interface LimitWindow { used_percent: number; minutes: number | null; resets_unix: number | null }
/** What "Set up Git" made. */
export interface FirstCommit { files: number; left_out: string[]; ignore_file: boolean }

/** What tasks that write may do in a folder (Shift+Tab). */
export type WriteMode = "read_only" | "approve" | "auto";
/** `short` stands in a bar, where the label of the list has no room. */
export const WRITE_MODES: { id: WriteMode; readonly label: string; readonly short?: string; readonly help: string }[] = [
  {
    id: "auto",
    get label() { return t("write automatically, you can undo", "tulis otomatis, bisa diurungkan"); },
    get short() { return t("write automatically", "tulis otomatis"); },
    get help() {
      return t(
        "Changes are applied when only allowed files changed and the check passes; you can undo them",
        "Perubahan diterapkan kalau hanya file yang diizinkan yang berubah dan cek lulus; bisa kamu urungkan",
      );
    },
  },
  {
    id: "approve",
    get label() { return t("write with approval", "tulis dengan persetujuan"); },
    get help() { return t("Changes wait until you press Apply or Discard", "Perubahan menunggu kamu menekan Terapkan atau Buang"); },
  },
  {
    id: "read_only",
    get label() { return t("read only", "baca saja"); },
    get help() { return t("Tasks for roles that write files are not sent", "Tugas untuk peran yang menulis file tidak dikirim"); },
  },
];
export const writeModeLabel = (m: WriteMode) => WRITE_MODES.find((x) => x.id === m)?.label ?? m;
export const helperLabel = (h: Pick<Helper, "role" | "custom">) =>
  h.role === "custom"
    ? h.custom?.name.trim() || t("Custom", "Kustom")
    : (ROLES.find((x) => x.id === h.role)?.label ?? h.role);
/** `provider` is the name of a custom provider; it replaces the login. */
export const authLabel = (m: AuthMode | string, provider?: string | null) =>
  provider || (m === "api_key" ? "API key" : t("Subscription", "Langganan"));

export type ProviderApi = "anthropic" | "openai_responses" | "openai_chat";
export const PROVIDER_APIS: { id: ProviderApi; label: string; readonly hint: string; example: string }[] = [
  {
    id: "anthropic",
    label: "Anthropic Messages",
    get hint() { return t("For Claude Code and omp. Without /v1 at the end.", "Untuk Claude Code dan omp. Tanpa /v1 di akhir."); },
    example: "https://api.example.com/anthropic",
  },
  {
    id: "openai_responses",
    label: "OpenAI Responses",
    get hint() { return t("For Codex and omp. Usually ends with /v1.", "Untuk Codex dan omp. Biasanya diakhiri /v1."); },
    example: "https://api.example.com/v1",
  },
  {
    id: "openai_chat",
    label: "OpenAI Chat Completions",
    get hint() {
      return t("For omp only, which only reads. Usually ends with /v1.", "Hanya untuk omp, yang hanya membaca. Biasanya diakhiri /v1.");
    },
    example: "https://api.example.com/v1",
  },
];

export interface Provider {
  id: string;
  name: string;
  api: ProviderApi;
  base_url: string;
}
/** A provider as the window sees it: never with its key. */
export interface ProviderView extends Provider {
  key_var: string;
  local: boolean;
  in_env: boolean;
  stored: boolean;
  clis: CliId[];
  /** Names of the teams that use it. */
  teams: string[];
}

export interface Settings {
  first_run_done: boolean;
  keep_in_tray: boolean;
  experimental: CliId[];
  codex_app_server: boolean;
  mute_notifications: boolean;
  hide_notification_text: boolean;
  language: Lang;
  /** The editor that files open in; the first one found without it. */
  editor?: string | null;
  /** The shortcut that opens the box for a quick task over any program; off without it. */
  quick_task?: string | null;
}

/** An editor on this computer that Mandor can open a file in, at a line. */
export interface FoundEditor {
  id: string;
  name: string;
}

export interface AppInfo {
  version: string;
  data_dir: string | null;
  policy_checked_on: string;
  policy_expires_in_days?: number;
  warnings: string[];
  settings: Settings;
  key_store: boolean;
}

export interface ModeInfo {
  auth: AuthMode;
  usable: boolean;
  reason: string | null;
}

export interface WorkerInfo {
  cli: CliId;
  name: string;
  program: string | null;
  installed: boolean;
  path: string | null;
  supported: boolean;
  experimental: boolean;
  enabled: boolean;
  modes: ModeInfo[];
  active: number;
  tokens_today: {
    runs: number;
    input_tokens: number | null;
    output_tokens: number | null;
    cost_usd: number | null;
  } | null;
}

export interface WorkersReport {
  schema: string;
  version: string;
  policy_checked_on: string;
  in_ci: boolean;
  inside_worker: boolean;
  workers: WorkerInfo[];
}

/** A model a CLI takes: `id` goes to the CLI, `name` is what the list shows. */
export interface ModelChoice {
  id: string;
  name: string;
}

export interface Detection {
  report: WorkersReport;
  clis: {
    cli: CliId;
    version: string | null;
    saved_login: boolean | null;
    modes: { auth: AuthMode; usable: boolean; text: string | null }[];
  }[];
  /** The CLIs that Mandor can install, each with its maker's own command. */
  installers: { cli: CliId; command: string; page: string }[];
}

export const EFFORTS = ["low", "medium", "high", "xhigh", "max"] as const;
export type Effort = (typeof EFFORTS)[number];

export interface AgentSpec {
  cli: CliId;
  auth: AuthMode;
  model: string | null;
  /** Missing and null mean the CLI's own default. */
  effort?: Effort | null;
  /** The id of a custom provider; missing and null mean none. */
  provider?: string | null;
}
/** The model and effort of one task; null is the CLI's own default. */
export interface Tune {
  model: string | null;
  effort: Effort | null;
}
/** A role the user wrote; it lives in its helper. `procedure` has one step per line. */
export interface CustomRole {
  name: string;
  writes: boolean;
  procedure: string;
}
export interface Helper extends AgentSpec {
  role: Role;
  /** Only for the role "custom". */
  custom?: CustomRole | null;
  /** Its tasks run in a terminal the user sees, with the login of `terminalAuth`; a custom provider only for omp. Missing means no. */
  in_terminal?: boolean;
}
export interface Team {
  schema: string;
  id: string;
  name: string;
  main: AgentSpec;
  helpers: Helper[];
}
export interface Template {
  id: string;
  name: string;
  description: string;
  team: Team;
}
export type Slot = { kind: "team" } | { kind: "main" } | { kind: "helper"; index: number };
export interface TeamIssue {
  slot: Slot;
  severity: "error" | "note";
  message: string;
  suggestion: string | null;
}
/** A program with a login that can fill one place of a new team. */
export interface Choice {
  cli: CliId;
  auth: AuthMode;
  in_terminal: boolean;
}
/** Only what the providers' terms allow; Rust decides it. */
export interface Choices {
  main: Choice[];
  writer: Choice[];
  checker: Choice[];
}
export interface TeamsView {
  teams: Team[];
  templates: Template[];
  choices: Choices;
  mentions: [string, string[]][];
  /** The procedure of each built-in role, in the chosen language. */
  roles: { id: Role; steps: string[] }[];
}

export type SpendingMode = "automatic" | "subscription_only" | "known_cost_only" | "ask_before_paid";

export interface Note {
  id: number;
  text: string;
  by: "user" | "main";
  at_unix: number;
}

export interface Project {
  path: string;
  /** Oldest first. */
  notes?: Note[];
  team_id: string | null;
  last_opened_unix: number;
  write_mode: WriteMode;
  spending: SpendingMode;
  /** When the folder's topic began, in seconds; tasks before it are not taken along. */
  topic_unix?: number | null;
  accept: string | null;
  setup?: string | null;
  /** The command that makes a picture of the program, for before and after. */
  picture?: string | null;
  /** The command that starts the program, to see a change work before deciding. */
  try_out?: string | null;
  mandor_json_seen?: string | null;
  limit_minutes?: number | null;
  budget_usd?: number | null;
  rounds?: number | null;
}

/** What a folder's mandor.json suggests; nothing in it is used until the user agrees. */
export interface ProjectFileSuggestion {
  setup: string | null;
  check: string | null;
  mode: WriteMode | null;
  error: string | null;
  fingerprint: string;
}

/** The check that the project's own files name; it only runs once the user takes it. */
export interface CheckIdea {
  check: string;
  /** Installs what the check needs in the separate copy. */
  setup: string | null;
  /** The script behind it. */
  about: string | null;
  /** Lifecycle scripts that will also run (e.g. pretest, postinstall). */
  hooks: string[];
}

export type ApplyState = "no_changes" | "pending" | "applied" | "conflict" | "discarded" | "undone";
export type HoldReason = "manual_mode" | "test_task" | "worker_failed" | "accept_failed" | "out_of_scope";

export interface FileDiff {
  path: string;
  change: "added" | "modified" | "deleted";
  in_scope: boolean;
  additions: number | null;
  deletions: number | null;
}

export interface AcceptOutcome {
  command: string;
  passed: boolean;
  exit_code: number | null;
  timed_out: boolean;
  duration_ms: number;
  output_tail: string;
}

export interface WriteOutcome {
  apply_mode: "auto" | "manual";
  state: ApplyState;
  held?: HoldReason | null;
  scope: string[];
  base: string;
  repo_root: string;
  prefix: string;
  /** All of them while the changes wait, the applied ones after that. */
  files: FileDiff[];
  /** The files the user left out when applying the rest. */
  left_out?: FileDiff[];
  accept?: AcceptOutcome | null;
  setup?: AcceptOutcome | null;
  updated_at?: string | null;
  note?: string | null;
  /** The files that kept the last apply or undo from going through. */
  conflicts?: string[];
  /** The commit that holds the changes, once they were saved there. An undo leaves it. */
  committed?: { id: string; files: string[] } | null;
}

/** What a commit of a task's changes would hold. */
export interface CommitPlan {
  branch: string;
  files: string[];
  /** Those that also hold changes of someone else. */
  mixed: string[];
  /** Left out: they look like secrets. */
  secrets: string[];
  /** Git knows no name on this computer. */
  nobody: boolean;
}

export type Verification =
  | { blind: { other_scope: string[] } }
  | { review: { tasks: string[]; expected_tree: string | null } }
  | { revise: { task_id: string; review: string | null } };

export interface Rehearsal {
  tasks: string[];
  before: AcceptOutcome | null;
  after: AcceptOutcome | null;
  tree: string | null;
  warnings: string[];
}

/** What the search for the change that broke the folder's check found. */
export interface CulpritSearch {
  culprit: string | null;
  tried: string[];
  stuck: string[];
  check: AcceptOutcome;
  warnings: string[];
}

/** Which files of one change the check does not need. */
export interface ProofMap {
  check: AcceptOutcome;
  unneeded: string[];
  needed: string[];
  unknown: string[];
  warnings: string[];
}

export interface ChangesView {
  task_id: string;
  write: WriteOutcome;
  patch: string;
  patch_cut: boolean;
}

export type ChangeAction = "apply" | "apply_force" | "undo" | "discard" | "restore";

export interface Usage {
  input_tokens: number | null;
  output_tokens: number | null;
  cache_read_tokens: number | null;
  cache_write_tokens: number | null;
  reasoning_tokens: number | null;
  cost_usd: number | null;
  cost_source: string;
}

export interface ModelUsage {
  model: string;
  usage: Usage;
}

/** What one row of the usage report adds up to. Unknown stays null. */
export interface UsageSum {
  runs: number;
  runs_without_tokens: number;
  total_tokens: number | null;
  input_tokens: number | null;
  cache_read_tokens: number | null;
  cache_write_tokens: number | null;
  output_tokens: number | null;
  reasoning_tokens: number | null;
  cost_usd: number | null;
  runs_without_cost: number;
}

export interface UsageReport {
  schema: string;
  /** The first local day covered, null for all of it. */
  since: string | null;
  until: string;
  total: UsageSum;
  models: (UsageSum & { cli: CliId; name: string; model: string | null; auth_mode: string })[];
  scorecard: {
    cli: CliId;
    models: string[];
    auth_mode: string;
    tasks: number;
    succeeded: number;
    write_tasks: number;
    missing_records: number;
    patches: number;
    accepted: number;
    auto_applied: number;
    undone: number;
    discarded: number;
    pending: number;
    write_cost_usd: number | null;
    cost_per_accepted_usd: number | null;
  }[];
  clis: (UsageSum & { cli: CliId; name: string; auth_mode: string })[];
  days: (UsageSum & { day: string; clis: { cli: CliId; total_tokens: number | null }[] })[];
  tasks: (UsageSum & {
    task_id: string;
    cli: CliId;
    name: string;
    models: string[];
    auth_mode: string;
    day: string;
    kind: string;
    goal: string;
    cwd: string;
    state: string;
  })[];
}

/** "unstarted" is only the window's: a message that waited when Mandor closed (lost.ts). */
export type RunStatus = "ok" | "failed" | "timeout" | "cancelled" | "denied" | "unavailable" | "unstarted";

export interface WorkerResult {
  task_id: string;
  cli: CliId;
  model: string | null;
  auth_mode: AuthMode;
  /** The custom provider's name; left out without one. */
  provider?: string | null;
  status: RunStatus;
  /** `resets_unix` is seconds since 1970, only for `limit_reached` when the CLI gives the time. */
  error: { kind: string; message: string; resets_unix?: number | null } | null;
  summary: string;
  final_text: string | null;
  files_changed: string[];
  warnings: string[];
  usage: Usage;
  /** Left out when the CLI does not report usage per model. */
  usage_by_model?: ModelUsage[];
  duration_ms: number;
  write?: WriteOutcome | null;
  /** One entry per run when the router tried more than once. */
  attempts?: RunAttempt[];
  /** Left out, or null, when the cost of some run is unknown. */
  total_cost_usd?: number | null;
  /** Verifiable provenance receipt matching `receipt.json`. */
  receipt?: ProvenanceReceipt | null;
}

export interface ProvenanceReceipt {
  schema: string;
  task_id: string;
  mandor_version: string;
  cli: CliId;
  base_commit?: string | null;
  spec_sha256?: string | null;
  patch_sha256?: string | null;
  accept_passed?: boolean | null;
  model?: string | null;
  provider?: string | null;
  apply_state?: string | null;
  committed_id?: string | null;
}

export interface RunAttempt {
  number: number;
  worker: string;
  tier: number;
  cli: CliId;
  model: string | null;
  auth_mode: AuthMode;
  /** `resets_unix` is seconds since 1970, only for `limit_reached` when the CLI gives the time. */
  error: { kind: string; message: string; resets_unix?: number | null } | null;
  usage: Usage;
  duration_ms: number;
}

export type AgentEvent =
  | { type: "started"; session_id: string | null; model: string | null }
  /** The pieces of one streamed message have the same `part_of`. */
  | { type: "message"; text: string; part_of?: string }
  | { type: "reasoning"; text: string }
  | { type: "tool_call"; name: string; detail: string | null; call_id?: string; diff?: string }
  /** `output` holds the end of a tool's output; `lines` counts all of it. */
  | { type: "tool_result"; ok: boolean; call_id?: string; output?: { text: string; lines: number } }
  | { type: "file_change"; path: string; change: string; diff?: string }
  | { type: "usage"; usage: Usage; cumulative: boolean }
  | { type: "model_usage"; models: ModelUsage[] }
  | { type: "final"; text: string; is_error: boolean }
  | { type: "error"; message: string }
  | {
      type: "approval_request";
      approval_id: string;
      kind: ApprovalKind;
      command: string | null;
      cwd: string | null;
      reason: string | null;
    }
  | {
      type: "next_run";
      number: number;
      worker: string;
      cli: CliId;
      model: string | null;
      auth: AuthMode;
      reason: string;
    }
  | { type: "approval_resolved"; approval_id: string; decision: ApprovalDecision | null }
  | { type: "steered"; text: string; accepted: boolean; message: string | null }
  | { type: "other"; raw_type: string };

/** "paid_run": Mandor itself asks, before a run that costs money. */
export type ApprovalKind = "command" | "file_change" | "paid_run";
export type ApprovalDecision = "accept" | "accept_for_session" | "decline";
export type ApprovalRequest = Extract<AgentEvent, { type: "approval_request" }>;

export type Phase = "queued" | "running" | "done";

export interface TaskInfo {
  task_id: string;
  /** "mcp": a main CLI started the task through MCP; it may name an agent of the team. team_id is "" only when it does not. */
  origin: "app" | "mcp";
  project: string;
  team_id: string;
  agent: string;
  cli: CliId;
  cli_name: string;
  auth: AuthMode;
  model: string | null;
  /** Missing for a task of an earlier session. */
  effort?: Effort | null;
  /** The custom provider's name. */
  provider: string | null;
  kind: string;
  goal: string;
  scope?: string[];
  apply?: "auto" | "manual" | null;
  accept?: string | null;
  phase: Phase;
  result: WorkerResult | null;
  /** How many earlier tasks went along with it. */
  earlier?: number;
  /** When it is stopped, counted from its start. Missing for a task of an earlier session. */
  limit_ms?: number;
  /** The question of the Spending Guard that waits for an answer. */
  ask?: ApprovalRequest | null;
}

export interface Counts {
  running: number;
  queued: number;
  paused: boolean;
}

export interface KeyStatus {
  var: string;
  used_by: string[];
  in_env: boolean;
  stored: boolean;
}

/** The terminal a task runs in; `ended` is the last state Rust reports for one. */
export interface TaskTerminal {
  task_id: string;
  /** The number `terminal_attach` and the others take, shared with the user's terminals. */
  terminal: number;
  project: string;
  /** The stored name of the helper. */
  agent: string;
  cols: number;
  rows: number;
  state: "working" | "counting" | "held" | "sending" | "ended";
  /** What was left of the countdown when this was sent. */
  seconds: number | null;
}

export interface Snapshot {
  task_id: string;
  state: string;
  result: WorkerResult | null;
  /** Mandor closed before it ended. */
  lost: Lost | null;
}

export interface AnswerHit {
  task_id: string;
  line: string;
}

/** A file dropped on the window. */
export interface Dropped {
  name: string;
  /** Relative to the project folder; a folder ends with "/". */
  path: string | null;
  /** The name of the kept copy of a picture. */
  image: string | null;
  why: "missing" | "outside" | "ignored" | "secret" | "name" | null;
}

export const api = {
  /** Everything in the window larger or smaller, 1 as usual. */
  zoom: (value: number) => invoke<void>("plugin:webview|set_webview_zoom", { value }),
  appInfo: () => invoke<AppInfo>("app_info"),
  workersReport: () => invoke<WorkersReport>("workers_report"),
  /** The last `days` local days, today included; null is all time. */
  /** How much of the Codex plan is used, asked of Codex itself; null when no team uses that login. */
  codexLimits: () => invoke<LimitWindow[] | null>("codex_limits"),
  usageReport: (days: number | null) => invoke<UsageReport>("usage_report", { days }),
  detect: () => invoke<Detection>("detect"),
  listModels: (cli: CliId) => invoke<ModelChoice[]>("list_models", { cli }),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  listTeams: () => invoke<TeamsView>("list_teams"),
  checkTeam: (team: Team) => invoke<TeamIssue[]>("check_team", { team }),
  saveTeam: (team: Team) => invoke<Team>("save_team", { team }),
  deleteTeam: (id: string) => invoke<void>("delete_team", { id }),
  listProjects: () => invoke<Project[]>("list_projects"),
  openProject: (path: string) => invoke<Project>("open_project", { path }),
  setProjectTeam: (path: string, teamId: string | null) =>
    invoke<void>("set_project_team", { path, teamId }),
  /** Null when no task of the folder says. */
  sameProject: (path: string, to: string) => invoke<boolean | null>("same_project", { path, to }),
  moveProject: (path: string, to: string) => invoke<Project>("move_project", { path, to }),
  forgetProject: (path: string) => invoke<void>("forget_project", { path }),
  /** What files dropped on the window are for a message about the folder. */
  attachFiles: (project: string, paths: string[]) => invoke<Dropped[]>("attach_files", { project, paths }),
  /** Keeps a pasted picture until its message is sent, and returns its name. */
  attachImage: (bytes: Uint8Array) => invoke<string>("attach_image", bytes),
  attachedImage: (name: string) => invoke<ArrayBuffer>("attached_image", { name }),
  taskImage: (taskId: string, index: number) => invoke<ArrayBuffer>("task_image", { taskId, index }),
  /** Keeps the pictures of a sent message again, for the message box. */
  attachImagesOf: (taskId: string) => invoke<string[]>("attach_images_of", { taskId }),
  startTask: (project: string, mention: string, goal: string, scope: string[], more: { verification?: Verification; replaces?: string; replyTo?: string; images?: string[]; tune?: Tune; after?: string } = {}) =>
    invoke<TaskInfo>("start_task", { project, mention, goal, scope, ...more }),
  /** Rust keeps the later of the old and the new time. */
  setProjectTopic: (path: string, atUnix: number) => invoke<Project>("set_project_topic", { path, atUnix }),
  addNote: (project: string, text: string) => invoke<Project>("add_note", { project, text }),
  editNote: (project: string, id: number, text: string) => invoke<Project>("edit_note", { project, id, text }),
  removeNote: (project: string, id: number) => invoke<Project>("remove_note", { project, id }),
  /** How many earlier tasks would go along with the next one. */
  topicTasks: (project: string) => invoke<number>("topic_tasks", { project }),
  rehearse: (project: string, taskIds: string[], expectedFailure: string | null) =>
    invoke<Rehearsal>("rehearse", { project, taskIds, expectedFailure }),
  cancelRehearsal: (project: string) => invoke<boolean>("cancel_rehearsal", { project }),
  findCulprit: (project: string) => invoke<CulpritSearch>("find_culprit", { project }),
  proveChanges: (project: string, taskId: string) => invoke<ProofMap>("prove_changes", { project, taskId }),
  setProjectSpending: (path: string, spending: SpendingMode) =>
    invoke<Project>("set_project_spending", { path, spending }),
  setProjectLimits: (path: string, limitMinutes: number | null, budgetUsd: number | null) =>
    invoke<Project>("set_project_limits", { path, limitMinutes, budgetUsd }),
  setProjectRounds: (path: string, rounds: number | null) =>
    invoke<Project>("set_project_rounds", { path, rounds }),
  gitState: (project: string) => invoke<GitState>("git_state", { project }),
  /** Only on the user's press: a repository and a first commit in the folder. */
  prepareGit: (project: string) => invoke<FirstCommit>("prepare_git", { project }),
  /** Only on the user's press: git works in a folder that belongs to another account. */
  trustGit: (project: string) => invoke<void>("trust_git", { project }),
  projectFiles: (project: string, query: string) => invoke<string[]>("project_files", { project, query }),
  setProjectWrite: (path: string, mode: WriteMode, accept: string | null) =>
    invoke<Project>("set_project_write", { path, mode, accept }),
  setProjectSetup: (path: string, setup: string | null) =>
    invoke<Project>("set_project_setup", { path, setup }),
  setProjectPicture: (path: string, picture: string | null) =>
    invoke<Project>("set_project_picture", { path, picture }),
  /** Returns the warnings of the run. `cancelRehearsal` stops it. */
  setProjectTryOut: (path: string, tryOut: string | null) =>
    invoke<Project>("set_project_try_out", { path, tryOut }),
  /** Runs the program in a private copy with a task's changes; resolves with its exit code, or null when it was stopped. */
  tryOut: (project: string, taskId: string, onEvent: (e: TryEvent) => void) => {
    const channel = new Channel<TryEvent>();
    channel.onmessage = onEvent;
    return invoke<number | null>("try_out", { project, taskId, onEvent: channel });
  },
  stopTryOut: () => invoke<boolean>("stop_try_out"),
  makePictures: (project: string, taskId: string) => invoke<string[]>("make_pictures", { project, taskId }),
  /** The bytes of the saved PNG, empty when there is none. */
  taskPicture: (taskId: string, after: boolean) => invoke<ArrayBuffer>("task_picture", { taskId, after }),
  editors: () => invoke<FoundEditor[]>("editors"),
  openInEditor: (project: string, file: string, line: number | null, editor: string) => invoke<void>("open_in_editor", { project, file, line, editor }),
  checkIdea: (path: string) => invoke<CheckIdea | null>("check_idea", { path }),
  projectFileSuggestion: (path: string) =>
    invoke<ProjectFileSuggestion | null>("project_file_suggestion", { path }),
  answerProjectFile: (path: string, fingerprint: string, useIt: boolean) =>
    invoke<Project>("answer_project_file", { path, fingerprint, useIt }),
  taskChanges: (taskId: string) => invoke<ChangesView | null>("task_changes", { taskId }),
  changesFor: (taskIds: string[]) => invoke<[string, WriteOutcome][]>("changes_for", { taskIds }),
  /** With `files`, an apply takes only those. */
  changeAction: (taskId: string, action: ChangeAction, files?: string[]) =>
    invoke<WriteOutcome>("change_action", { taskId, action, files }),
  /** Which of these commits GitHub has, as far as git knows. */
  sentCommits: (project: string, ids: string[]) => invoke<Sent>("sent_commits", { project, ids }),
  /** Asks GitHub what it has; sends nothing. */
  pushPlan: (project: string) => invoke<PushPlan>("push_plan", { project }),
  /** Only on the user's press in SendDialog: exactly the commits that it showed. */
  pushCommits: (project: string, head: string, target: string, repo: string) => invoke<void>("push_commits", { project, head, target, repo }),
  takeNewer: (project: string) => invoke<void>("take_newer", { project }),
  /** Which of these tasks wrote something that no commit holds yet. */
  unsavedChanges: (ids: string[]) => invoke<[string[], [string, WriteOutcome][]]>("unsaved_changes", { ids }),
  commitPlan: (taskId: string) => invoke<CommitPlan>("commit_plan", { taskId }),
  /** `leave`: files that a later task changed too; its commit takes them. */
  commitChanges: (taskId: string, message: string, leave: string[] = []) => invoke<WriteOutcome>("commit_changes", { taskId, message, leave }),
  cancelTask: (taskId: string) => invoke<boolean>("cancel_task", { taskId }),
  answerApproval: (taskId: string, approvalId: string, decision: ApprovalDecision) =>
    invoke<boolean>("answer_approval", { taskId, approvalId, decision }),
  steerTask: (taskId: string, text: string) => invoke<boolean>("steer_task", { taskId, text }),
  liveTasks: () => invoke<TaskInfo[]>("live_tasks"),
  counts: () => invoke<Counts>("counts"),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  taskSnapshots: (taskIds: string[]) => invoke<Snapshot[]>("task_snapshots", { taskIds }),
  /** The whole messages of tasks, as (id, message); a task whose folder is gone is left out. */
  taskGoals: (taskIds: string[]) => invoke<[string, string][]>("task_goals", { taskIds }),
  searchAnswers: (taskIds: string[], query: string) => invoke<AnswerHit[]>("search_answers", { taskIds, query }),
  quitApp: (endTerminals: boolean) => invoke<void>("quit_app", { endTerminals }),
  terminalList: () => invoke<TermInfo[]>("terminal_list"),
  taskTerminals: () => invoke<TaskTerminal[]>("task_terminals"),
  taskTerminalHold: (taskId: string) => invoke<void>("task_terminal_hold", { taskId }),
  taskTerminalSend: (taskId: string) => invoke<void>("task_terminal_send", { taskId }),
  /** The shortcuts to choose from, and whether the chosen one works. */
  quickKeys: () => invoke<{ keys: string[]; works: boolean }>("quick_keys"),
  keyStatuses: () => invoke<KeyStatus[]>("key_statuses"),
  saveKey: (v: string, key: string) => invoke<void>("save_key", { var: v, key }),
  deleteKey: (v: string) => invoke<void>("delete_key", { var: v }),
  /** Opens a web address in the browser of the user. Only ui/OpenAddress calls it. */
  openAddress: (address: string) => invoke<void>("open_address", { address }),
  experimentalClis: () => invoke<[CliId, string][]>("experimental_clis"),
  listProviders: () => invoke<ProviderView[]>("list_providers"),
  saveProvider: (id: string | null, name: string, api: ProviderApi, baseUrl: string, key: string | null) =>
    invoke<ProviderView>("save_provider", { id, name, api, baseUrl, key }),
  deleteProvider: (id: string) => invoke<void>("delete_provider", { id }),
  deleteProviderKey: (id: string) => invoke<void>("delete_provider_key", { id }),
};

/** A terminal as Rust knows it. */
export interface TermInfo {
  id: number;
  project: string;
  agent: string;
  cli: string;
  cli_name: string;
  auth: string;
  /** It runs the CLI's own sign-in, not the agent. */
  login: boolean;
  cols: number;
  rows: number;
  survives: boolean;
  note: string | null;
}

/** The last part of a folder path, for titles. */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/**
 * The shown name of an agent in a task: `@<agent>`, or `@<agent> via MCP` for a task a main CLI started
 * that names an agent of the team. One that names only a CLI (its id or name) is `<CLI> via MCP`.
 */
export function taskAgentLabel(x: { agent: string; origin?: "app" | "mcp" }): string {
  if (x.origin !== "mcp") return `@${mentionLabel(x.agent)}`;
  const cli = (ALL_CLIS as string[]).includes(x.agent) || Object.values(CLI_NAMES).includes(x.agent);
  const who = cli ? x.agent : `@${mentionLabel(x.agent)}`;
  return t(`${who} from the main agent`, `${who} dari agen utama`);
}

export function agentLabel(a: AgentSpec, provider?: string | null): string {
  return `${CLI_NAMES[a.cli]} · ${authLabel(a.auth, provider)}${a.model ? ` · ${a.model}` : ""}${a.effort ? ` · ${a.effort}` : ""}`;
}

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
