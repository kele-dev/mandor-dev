# Workers in terminals, and an effort per agent

## Goal

The owner asked on 2026-12-27 that a helper works in a real terminal like the main agent: the whole process is
visible and the user can type in it. The terminal is there from the start; until a task arrives it shows an
animated text that it waits. Every agent also gets its own effort next to its own model.

- **Part A, effort.** Each agent of a team, the main agent included, may set an effort. Tasks and terminals use it.
- **Part B, tasks in a terminal.** A helper with "Works in a terminal" gets its tasks in an interactive terminal of
  its CLI instead of a background run. Copy, scope check, `/check`, diff, undo and the answer to the main agent stay.

## Non-goals

- Mandor still never types into a terminal, never presses Enter and never reads the screen.
- No Claude subscription helper (denied by the policy table, unchanged).
- A terminal that the user opened with **+ Terminal** is never used for a task.
- `worker: auto` tasks, tasks without an agent name and tasks with a budget keep running in the background.

## Facts, checked on this computer with Codex 0.175.0

- `codex [OPTIONS] [PROMPT]` opens the interactive screen with a first task. `claude [prompt]` and
  `agy --prompt-interactive` do the same.
- Codex runs the program of the config key `notify` with one JSON argument at the end of each turn. The names
  `type` = `agent-turn-complete`, `thread-id`, `turn-id`, `cwd`, `input-messages` and `last-assistant-message` are in
  the program. The user has a `notify` of their own; `-c notify=...` replaces it for that session only.
- `-c check_for_update_on_startup=false` leaves the update question out, `-c model_reasoning_effort=low` works, and a
  folder that the config does not name opens without a trust question. A folder marked `untrusted` asks one. After the
  tests `config.toml` was unchanged.
- That holds for a folder without git only. In a git worktree Codex asks "Trust this folder?" for the root of the
  repository, unless the user has trusted it before; Codex saves the answer. It is the user's decision, so Mandor neither
  answers it nor passes a trust setting. The task waits, and the bar says that Codex may ask something.
- Proof with the real Codex (2026-12-27, effort low, test repository trusted for the session with `-c projects=...`): turn
  end after 38 s, countdown, change applied, no program left, `config.toml` unchanged.
- Effort flags: Claude Code `--effort low|medium|high|xhigh|max`; Antigravity `--effort` (these and `none`); omp
  `--thinking` (these and more); Codex `model_reasoning_effort` (these; some models also `ultra`). OpenCode has
  `--variant`, whose names depend on the provider.

## Part A: effort

- **A1.** `mandor_core`: `enum Effort { Low, Medium, High, Xhigh, Max }`, stored as `low|medium|high|xhigh|max`.
  `AgentSpec.effort: Option<Effort>` (`default`, skipped when `None`); `None` is the CLI's own default. The same field
  in `TaskSpec` and `TaskRequest`. Old files load unchanged. An effort for OpenCode is an error in `check_team` ("OpenCode
  names its efforts per model, so Mandor cannot set one" / "OpenCode menamai effort per model, jadi Mandor tidak bisa
  mengaturnya").
- **A2.** Adapters pass it: Claude `--effort X`; Codex `-c model_reasoning_effort='X'` for `codex exec` and
  `codex app-server`; Antigravity `--effort X`; omp `--thinking X`. No effort, no argument. OpenCode with an effort is a
  usage error.
- **A3.** Terminals: `TermAgent.effort`, the option `--effort` of `mandor-terminal run` and `plan` (Claude `--effort`,
  Codex `-c model_reasoning_effort='X'`). A terminal found again after a restart does not need it.
- **A4.** Window: a select "Effort" beside the model of each agent in the team editor: "Default effort" / "Effort bawaan",
  low, medium, high, xhigh, max. Hidden for OpenCode, and cleared when the CLI changes to OpenCode. Agent rows and task
  heads that show a model show the effort after it when it is set.
- **A5.** A task of a team agent (from the conversation and through MCP) uses the agent's effort. `auto` sets none.

## Part B: tasks in a terminal

### Decisions (reviewed on 2026-12-27; the points marked [Codex] are checked in B0 before code relies on them)

- **B-D1 Option per helper.** `Helper.in_terminal: bool` (`default`, skipped when false). Allowed only for Codex with the
  subscription login and no custom provider; anything else is an error in `check_team`. An API key is refused because the
  interactive screen may use the saved login instead [Codex]. Label: "Works in a terminal" / "Bekerja di terminal".
- **B-D2 One seam.** The runner keeps everything before and after the worker process: policy, claims, subscription lock,
  private copy, setup, prompt, collecting, scope, check, rounds, apply. `Task::use_terminal(Arc<dyn TerminalStage>)`
  replaces only the process step:
  ```rust
  pub struct StageRun { pub task_id: String, pub cwd: PathBuf, pub prompt: String, pub writes: bool,
      pub model: Option<String>, pub effort: Option<Effort>, pub turn_file: PathBuf, pub total: Duration }
  pub enum StageEnd { Turn { message: String, thread_id: String }, NoTurn { code: Option<i32> }, Cancelled, TimedOut,
      StillRunning }
  pub trait TerminalStage: Send + Sync {
      /// Err: it could not start, and nothing of it runs. `started` gets the pid once.
      fn run<'a>(&'a self, run: StageRun, started: Box<dyn FnOnce(u32) + Send + 'a>,
          cancel: Pin<&'a mut (dyn Future<Output = ()> + Send)>) -> BoxFuture<'a, Result<StageEnd, StageError>>;
  }
  ```
  `Turn` becomes `Stop::Exited`, code 0 and a final text; `NoTurn` the error `worker_exit`; the others as today. The branch
  also records the pid and clears it, fills `meter`, sends the final event through `on_event` and writes it redacted to
  `events.jsonl`, makes an empty `stderr.log`, keeps the git status before and after for tasks that read, drops
  `live_input` so that steering is refused at once, and holds the sleep block.
- **B-D3 The terminal dies with Mandor.** Task terminals run in the in-process engine `mandor_term::Terminal`, not in the
  core: arguments and environment stay in memory, no other program outlives a crash, and `sweep_orphans` knows the pid. The
  process sits in a kill-on-close Job Object (reuse `mandor-proc`). The engine keeps the newest 256 KiB of output, so
  that a window that attaches late or reloads sees the screen again. Default size 120 x 30.
- **B-D4 The result is a message, not the screen.** `notify` runs `mandor-terminal turn-ended --file <turn_file>` with
  Codex's JSON as the last argument. It accepts only `agent-turn-complete`, keeps `thread-id`, `turn-id`,
  `last-assistant-message` and whether `input-messages` holds the prompt, and writes through a temporary file. The name of
  `turn_file` is random per run, so a second round never sees an old turn. The stage binds to the thread whose
  input holds the prompt and ignores others (subagents, `/new`). After an exit it waits up to 1 s for the file. The runner
  redacts the message and deletes the file. An approved command could forge the file; the message is untrusted anyway.
- **B-D5 Length.** The JSON is one argument and Windows allows 32,767 units. A prompt over 16,000 UTF-16 units after both
  escapings runs in the background with a warning. If Codex ends a turn whose answer is too long for the argument, no turn
  arrives: **Send the result** then ends the task without a message, says so, and its changes wait for the user.
- **B-D6 When a task ends.** One locked state: `working`, `counting`, `held`, `sending`; the first change wins. A turn end
  starts `counting` (10 s) only when the user pressed no key and pasted nothing in this terminal since the task started or
  since the last turn end; else it is `held`. `counting` offers **Send now** and **Keep talking**. `held` ends only with
  **Send the result**. The window reports keys and pastes itself (`task_terminal_hold`), because xterm's own answers
  travel the same way as typing. In `sending`, input is refused. When the program ends by itself, the newest turn is the
  result.
- **B-D7 Collect only when it is gone.** The end means that the job is empty. After 15 s without that the task fails, nothing
  is collected and the copy stays.
- **B-D8 Limits.** Total: `timeout_secs` of the request, else the folder's limit, else 2 hours; no idle limit. At the limit a
  finished turn is sent, else the task fails. A task that falls back gets the normal limits. A held terminal keeps the
  subscription queue waiting; the tile says so. When a turn ends in `held` and the window is not in front, the user gets a
  system notification.
- **B-D9 Cancel and quit.** Quitting cancels tasks before it ends terminals, and any end while closing counts as cancelled, so
  a countdown can never apply changes on the way out. Task terminals are not in the quit question's count, not in the 4
  terminals per folder, not in the list of the user's terminals, and have no Restart or Close; Rust refuses
  `terminal_close` for them. `TermInfo.task: Option<String>` tells them apart.
- **B-D10 Safe start.** `--ask-for-approval on-request --sandbox workspace-write` for tasks that write;
  `--ask-for-approval never --sandbox read-only` for tasks that read, because they run in the user's own folder. Always
  `sandbox_workspace_write.writable_roots=[]`, `sandbox_workspace_write.network_access=false`, `model_provider='openai'`,
  `windows.sandbox='unelevated'`, `check_for_update_on_startup=false` and `mcp_servers.mandor` complete with
  `enabled=false`, so that a worker cannot hand out tasks even when the user added Mandor to Codex. Environment: the
  adapter's allow list plus the terminal variables. The prompt comes after `--`. When `codex` is a `.cmd` or `.bat` file,
  the task runs in the background, because cmd.exe would read the prompt as commands.
- **B-D11 Waiting.** No program runs while the agent waits, so it costs no memory and no usage. The tile shows a text that is
  typed letter by letter. The owner asked for this motion; it is the one exception to MOTION 1 in DESIGN.md. It has a pause
  button, stands still with `prefers-reduced-motion`, and screen readers get one still sentence.
- **B-D12 Usage.** The interactive screen reports no tokens: usage says "unknown" for these tasks, never 0.

### Contract between B5 (Rust) and B6 (window)

- `TaskTerminal = { task_id: string, terminal: number, project: string, agent: string, cols: number, rows: number,
  state: "working" | "counting" | "held" | "sending" | "ended", seconds: number | null }`. `agent` is the
  stored name of the helper. `seconds` is what is left of the countdown when the event is sent, else null; the window counts
  down by itself.
- Event `mandor://task-terminal` with one `TaskTerminal` at each change; `ended` is the last one for a terminal.
- Command `task_terminals()` returns those that run, for a window that starts or reloads.
- `terminal_attach { id, colors, onEvent }`, `terminal_input { id, data }` and `terminal_resize { id, cols, rows }` take the
  `terminal` number too; the numbers are shared with the user's terminals. `terminal_list` does not name task terminals, and
  `terminal_close` refuses them. Attaching gives the kept output first and may be repeated.
- `task_terminal_hold { taskId }`: the user pressed a key or pasted, or chose **Keep talking**. `task_terminal_send { taskId }`:
  **Send now**, **Send the result** and, while Codex works, **End and send**: a task whose turn end never arrives can still be
  ended. Both return nothing, and an error text when the task has no terminal.
- **ConPTY's first questions are answered in Rust.** It starts the program only after an answer to `ESC[6n`, and a newer one
  waits up to 3 seconds for an answer to `ESC[c`. Without a window on the Terminal tab nobody would answer, and the task
  would hang. `spawn_task` answers the first of each and leaves it out of the output, so a later replay does not ask
  again. It is a protocol answer, not typing.

### Tasks

Every task: `cargo fmt`, clippy with `-D warnings`, the tests of the named crates, `npm run check` and `npm test` when the
window changed.

- **B0 Real Codex, no code.** One short task with the arguments of B-D10 in a scratch folder: `notify` arrives with the
  prompt and the message; an entry `mcp_servers.mandor` with `enabled=false` starts nothing; read-only refuses a write.
- **B1** `crates/mandor-core/src/team.rs`: `in_terminal`, `check_team`.
- **B2** `crates/mandor-runner/src/{lib,ladder}.rs`, new `stage.rs`: the contract above. Tests with a stand-in stage.
- **B3** `crates/mandor-term/src/{lib,plan}.rs`: job object, replay buffer, `plan_job`. Tests of the exact arguments, of a
  prompt that starts with `-` or holds quotes and new lines, and of the environment.
- **B4** `app/src-tauri/src/agent.rs`: `turn-ended`. Tests with wrong, huge and partial JSON.
- **B5** `app/src-tauri/src/{terminal,engine,mcp,lib,commands}.rs`, new `stage.rs`: the stage, its state, commands
  `task_terminal_send(task_id)` and `task_terminal_hold(task_id)`, event `mandor://task-terminal`
  `{ task_id, terminal, state, seconds }`, both ways to start a task, quit order.
- **B6** `app/src/lib/{TeamEditor,TerminalTiles,WorkerTile,TerminalView,Terminals}.svelte`, `terminal.svelte.ts`: option,
  terminal in the tile, end bar.
- **B7** new `app/src/lib/Waiting.svelte`: the waiting text.
- **B8** `crates/mandor-mcp/src/lib.rs`, own commit: the instructions say to use the kind that `mandor_workers` lists for an
  agent, so that a review does not go to `@coder` first.
- **B9** README, CHANGELOG, DESIGN.md; real window with a stand-in, then one short task with the real Codex.

### Acceptance

1. "Ask @coder ..." in the main terminal opens Codex in the tile of `@coder`, in the private copy, with the task given.
2. The user can type in it. When it is done the main agent gets the last message, and diff, check and undo work.
3. An idle `@coder` shows the waiting text and no Codex process exists.
4. A crash with Codex running: no process at once; after the next start no copy, and the task is marked as orphaned.
5. Programs that Codex started are gone before the copy is read; an end that fails collects nothing.
6. Round 2 ignores the turn of round 1; a turn of another thread is ignored.
7. Any exit after a turn succeeds; without a turn it fails.
8. A queued message is not cut off; clicking into the tile does not hold; a key at the last moment has one winner.
9. Quitting during the countdown applies nothing. The total limit after a finished turn sends it.
10. Reloading the window during a task shows the screen again. **+ Terminal** for the same agent touches neither.
11. With a `mandor` MCP server in the user's Codex config the worker cannot hand out tasks.
12. A helper without the option works exactly as before.

## Risks

- `notify` may go away in a later Codex. Then a task ends only with **Send the result** or when the user leaves Codex.
- A turn also ends when Codex asks a question in words. The countdown gives the user 10 seconds to answer; else the main
  agent gets the question as the result and can ask again.
- An interactive session is saved in the user's Codex history, unlike a background run.
- It loads the user's Codex config: hooks and other MCP servers of the user run in it, as in the user's own terminal.

## Part C: three role terminals from the start

The owner asked on 2026-12-27 for role terminals that are there from the start, a login in each of them, and Mandor as
the link between them. Windows first, without WSL; other systems follow with their own terminal.

- **C-D1 No shell in between.** A terminal runs the agent's CLI directly in the system's own pseudo-terminal: ConPTY on
  Windows, a pty on macOS and Linux. PowerShell is not started, so no profile script runs, nothing has to be quoted for
  a shell, and the same code serves every system. The commands an agent runs use the shell that its CLI picks.
- **C-D2 Boxes from the start.** The Terminal tab shows the main agent and the tiles of the first two helpers as soon as
  the folder opens. Waiting tiles show the text of B-D11, also for helpers that work in the background. More helpers stay
  in the strip until they work. The user can close a waiting tile, and the window remembers it.
- **C-D3 Login in the box.** A subscription agent whose CLI reports no saved login shows **Sign in** instead of the
  waiting text. It opens the CLI's own sign-in in that tile (`codex login`; for others the CLI itself). Mandor never sees
  a password or a token, and checks again when that program ends. "Not known" is not "not signed in": then the tile only
  offers it.
- **C-D4 One login per CLI.** Agents of the same CLI share the login of that CLI, as today. A separate account per agent is
  not part of this: several personal accounts at one provider can count as going around its limits, and the terms were
  not checked for that.
- **C-D5** New teams made from a template set `in_terminal` for their Codex helpers. Saved teams stay as they are.

Tasks: **C1** tiles from the start, **C2** sign in, **C3** templates, **C4** real-window test in both languages at 1280 and
760 px. They come after Part B, because they use its tile and its waiting text.

### Contract of Part C between Rust and the window

- **Sign-in terminal.** `terminal_open` takes `login: Option<bool>`. With `true` it runs the CLI's own sign-in command:
  `codex login`, or `claude auth login --claudeai`. The environment is the one of a subscription session (`plan` without
  model, effort and MCP link), only the arguments differ. It always runs in the window's own engine, never in the terminal
  core, because it must end with Mandor. Refused: an agent that does not use its subscription, and a second sign-in of
  the same CLI while one runs (both would wait on the same local port). It does not count for the 4 terminals of a folder.
- `TermInfo.login: bool`, so that a reloaded window puts it back in its tile.
- **Window.** The left column leaves sign-in terminals out. A helper tile with one shows it with `TerminalView`. When the
  program ends the window runs `detect` again: with a saved login the terminal closes and the tile waits again, else it
  stays with its last lines and "Run again".
- **Button.** Shown when the helper uses its subscription, has no provider, no task and no terminal, and
  `saved_login === false`. While another tile signs in to the same CLI, the tile says so instead of offering a second one.
  The main agent needs no button: its terminal is open, and its CLI asks by itself.
- **Tiles.** Open from the start: the first two helpers and every `in_terminal` helper, unless the user closed them. Closed
  and opened tiles are kept per folder in the window's storage and go away with the folder. The waiting text also shows for a
  background helper that has no task yet; after its first task the tile keeps its log.
- **Template** `three-terminals`, first in the list: Claude Code main, Codex coder and Codex reviewer, all on their
  subscription, both helpers `in_terminal`. The other templates use API keys and stay. `bestTemplate` counts one missing
  login, key or program once per CLI, not once per agent, so that this one wins a tie on a new computer.

## Working model (the rules the three parts follow)

1. **One lead, narrow tasks.** The user talks to the main agent; it hands out tasks. Helpers do not hand out tasks and do
   not message each other. Each task names one role, a goal and, for writes, its files.
2. **A new session per task, the same box per role.** No old context leaks into the next task. The previous result is
   passed on by Mandor as text when the main agent refers to it.
3. **One writer per copy.** A task that writes has its own git worktree. The user's folder changes only after scope,
   `/check` and the folder's write mode allow it. Overlapping writes wait or are refused, as today.
4. **Events, not the screen.** Start, question and end come from what the CLI reports. Nothing is typed into a terminal: an
   Enter that meets a permission question would answer it.
5. **The user is the last word.** Permission questions stay in the terminal of the agent that asks. The dot on the tab and
   the tile's badge show who waits.
6. **Finished means checked.** A task that writes and has a `/check` is done when the check passes in its copy, not when the
   agent says so.
7. **Three boxes at first.** Main agent, one writer, one reader. More agents cost usage and attention, so they are added on
   purpose.
8. **Every failure has a visible next step:** not signed in, limit reached (with the time it resets), check failed, stopped.
   A limit offers another agent of the team; Mandor never switches by itself for a named agent.

First run: choose a folder; Mandor suggests a team from the CLIs that are installed and signed in; the three boxes appear;
a box that is not signed in shows **Sign in**; the waiting text of the first helper shows one example the user can say to
the main agent.

## Part D: one contract for every CLI

The owner on 2026-12-27: the link between the terminals must run smoothly, because a user may have omp, OpenCode or another
CLI in one of them.

- **D-D1 Terminals never talk to each other.** Each one talks only to Mandor, in one form: a task goes in, a turn end comes
  out, the result goes to whoever asked. With five CLIs that is five connectors, not twenty pairs.
- **D-D2 A connector answers four questions:** how the CLI opens with a first task, how it reports the end of a turn, how it
  gets Mandor's MCP server (main agent only), how the user signs in. Everything after that (queue, copy, check, diff, undo,
  result) does not know which CLI ran. The turn file and `StageEnd` of Part B carry no Codex field for this reason.
- **D-D3 Three ways to report the end, best first.** (1) The CLI's own event: Codex `notify`, hooks of Claude Code, a plugin
  event of OpenCode. (2) An MCP tool `mandor_done(summary)` that the task text asks the agent to call. (3) The button **Send
  the result**, which always works, with the text the user gives or without one. A CLI with only (3) is still usable.
- **D-D4 Say which one is used.** The tile shows "reports by itself" or "you send the result", so that nobody waits for a
  report that never comes.
- **D-D5 The same tests for each connector:** task arrives whole (quotes, new lines, leading `-`), end reported once, the
  message complete, a question to the user does not end the task, exit without an end, cancel leaves nothing. First with a
  stand-in, then once with the real CLI. A connector that has not passed runs its tasks in the background, as today.
- **D-D6 A version check.** The connector knows the CLI versions it was tested with. With another version it works, and the
  first missing report falls back to (3) with a note instead of waiting in silence.
- **D-D7 Not ACP for terminals.** The Agent Client Protocol gives structured messages but replaces the CLI's own screen, which
  is what the owner wants to see. It stays an option for background runs.

What the installed CLIs offer (from `--help`, 2026-12-27): omp 19.8 takes messages as arguments; Antigravity 1.6 has
`--prompt-interactive`, `mcp` and `plugin`; OpenCode 1.18 has `mcp`, plugins and `serve`/`attach`; Claude Code takes a
prompt, `--mcp-config` and `--settings`. Their end events are not tested yet.

Order: Codex (Part B), Antigravity (the owner's team uses it), OpenCode, omp, Claude Code with an API key.

### Facts for Antigravity (read 2026-12-27; `agy` 1.6.4 installed)

- **Terms** (https://antigravity.google/terms, section 6, revised in November 2026). Permitted: running the unmodified harness
  through its supported interfaces, "such as wrapping it with a third-party user interface (e.g., via agent client protocol)",
  "calling it as a tool or subagent from another harness", "using the Antigravity CLI in headless mode", and configuring it
  through MCP servers, rules, hooks and plugins. Forbidden: its credentials inside third-party software, changing or bypassing
  the runtime, a raw model proxy, sharing entitlements across users. An embedded terminal is not named, neither as allowed
  nor as forbidden; the first prompt as an argument is the CLI's own `--prompt-interactive`. Mandor never reads the login.
- **End of a turn.** Hook event `Stop` gives `terminationReason` (`NO_TOOL_CALL`, `USER_CANCELED`, `ERROR`, ...), `fullyIdle`,
  `cwd`, `conversationId` and `transcriptPath`, but not the final message; the format of the transcript is not documented. Whether
  it fires after each turn in the terminal is not stated, and users reported hooks on Windows that never ran. To be tested.
- **Where a hook may live.** `.agents/hooks.json` of a workspace folder, `~/.gemini/config/hooks.json`, or a plugin. Not in
  `--settings`. To be tested: `--add-dir <Mandor's folder of the run>` with its own `.agents/hooks.json`. Mandor does not write into
  the project or the user's global config without a click.
- **Read-only.** `--mode plan` is only an instruction. `permissions.deny` with `write_file(*)` and `command(*)` is a rule, and deny
  wins; whether `--settings` carries it for one session and whether it covers `edit_file` is to be tested. Until then a
  read-only task in a terminal is not offered.
- **Trust.** The CLI asks at the first start in a folder and saves the answer. A private copy is a new folder each time, so
  it may ask each time. Mandor does not answer it.
- **Rules files.** Loads `AGENTS.md` and `GEMINI.md`; `CLAUDE.md` is not mentioned. The sentence of E4 covers it.
- **Sign-in.** `agy login`.

### Contract of Antigravity in a terminal

Tested with the real `agy` 1.6.4 on Windows, 2026-12-27: a `Stop` hook in a folder given with `--add-dir` runs once per turn,
headless and in the terminal, without a trust question for that folder and also with spaces in the path; the transcript holds
the whole answer by then; `permissions.deny` in `--settings` stopped the file tool and the shell although the user's own
settings allow more; the user's config files did not change. Esc ends a turn without an event. The trust question comes for a
new working folder, and the terminal then shows "needs your permission".

- **Scope: tasks that read** (reviewer, planner, researcher, ...), as for Antigravity in the background. Tasks that write
  need a private copy, which is a new folder with a trust question each time; not offered. The main agent stays Claude Code
  or Codex.
- **One rule for who works in a terminal**: `CliId::works_in_terminal()` in `mandor-core` (Codex, Antigravity), with the
  subscription login and no provider; `team.rs`, the runner, the app and the window use it instead of naming Codex.
- **Start** (`plan_job` gets the CLI): `agy --no-server --settings <json> --add-dir <hook folder> [--model M] [--effort E]
  --prompt-interactive=<prompt>`. The settings deny `write_file(*)`, `command(*)` and `mcp(*)`; deny wins in every mode. The
  price: no `git diff` in a terminal task, so the reviewer reads files only. A script instead of a program is refused, as for
  Codex. The environment is the one of the adapter: no API key.
- **Hook folder**: `<run folder>/agy-hook/.agents/hooks.json`, new for every run, with the one `Stop` hook
  `"<mandor-terminal>" turn-ended --agy --file "<turn file>"`. A path with `%` or `"` is refused (cmd.exe would change it), and the
  task runs in the background. Nothing is written into the project or the user's config.
- **End of a turn**: `turn-ended --agy` reads the event from standard input (at most 256 KB), prints `{}` and exits 0 whatever
  happens, because its output could keep the agent going. It takes only `fullyIdle` ends of the root conversation without an
  `error` and not `USER_CANCELED` or `ERROR`. The message is the `content` of the last `MODEL`/`PLANNER_RESPONSE` line after
  the last `USER_INPUT` line of `transcriptPath` (its last 8 MB); `step_index` of that line is the turn's id, because
  `executionNum` stays 0. The prompt is looked for in `lastUserInput`. No answer found: no turn, and the user sends by hand.
  The transcript format is not documented, so this is the part that a new version may break.
- **Sign-in**: `agy login` in the tile. Whether the user is signed in comes from `agy login --status` (exit 0 or 1, anything
  else unknown), asked together with the version; it reads no file of the login.
- **Window**: "Works in a terminal" and the sign-in button for Antigravity too; the texts name both CLIs.

### Contract of OpenCode and omp in a terminal

Tested with the real OpenCode 1.18.11 and omp 19.8.14 on Windows, 2026-12-27, in their own screens against a fake model on
this computer with a fake key: the prompt argument is sent by itself, every turn is reported, the key is in no file, the
project's MCP servers do not start, and the tools that write or run commands are not offered to the model.

- **Login:** API key only, as in the background (their row in the ToS table). `CliId::works_in_terminal` becomes
  `terminal_auth() -> Option<AuthMode>`: subscription for Codex and Antigravity, API key for OpenCode and omp, none for Claude
  Code. omp may use a custom provider, because its adapter does. Tasks that read only. Budget, route and verification stay in
  the background. The cost of a turn is not known to Mandor in a terminal; the hint in the team editor says so.
- **Environment, key and folders come from the adapter.** The runner calls the adapter's `build` a second time with
  `<run folder>/cli` as the data folder and puts its environment, files and folders into `StageRun`; nothing else
  handles a key. The `Debug` of `StageRun` and `JobPlan` must not print values. The folder is new for every run and is removed at
  the end, so a sign-in that the user does inside such a screen can never be used by a background task (ToS). Only
  `XDG_CACHE_HOME` of OpenCode is the shared one, because it downloads a program there. Removal is retried for 3 s, because
  Windows holds omp's database files for a moment after its end, and an old folder is removed before a new run.
- **The home folder is the run's too** (`HOME`, `USERPROFILE`). OpenCode always reads `~/.opencode`, and an `agent.plan.permission`
  there wins over the denies of the connector (seen with the real program).
- **A Spending Guard that needs a known cost** keeps the task in the background, as a budget does.
- **Arguments.** OpenCode: `--agent plan --model M --prompt=<prompt>`. omp: `--no-session --no-extensions --no-skills --no-lsp
  --no-title --offline --only-mcp=none --tools read,grep,glob --approval-mode always-ask --config <yml> --model M
  [--thinking E] --hook <js> -- <prompt>` (test how it takes a prompt that starts with `-` or `@`).
- **Files of the connector**, small sources in the crate (`include_str!`):
  - OpenCode: `plugins/mandor.js` and `opencode.json` in `OPENCODE_CONFIG_DIR`; the config denies `edit`, `bash` and `webfetch`, and turns
    sharing and updates off. In that folder and in `<XDG_CONFIG_HOME>/opencode`: an empty `node_modules` and a `package-lock.json` that names
    `@opencode-ai/plugin`. Without them OpenCode first installs that package from the internet (minutes); the plugin does not
    need it. If a later version ignores this, the start is slow but right.
  - omp: the hook and a config file for the run that turns off the setup wizard, the update check, the automatic issue reports
    (`dev.autoqa`) and the telemetry export.
- **End of a turn, one form for every plugin:** `turn-ended --json --file F` with
  `{"thread","turn","message","inputs":[...]}` on standard input; the rules of `record_agy_turn` for size and for the task's thread hold.
  The plugin finds the program and the file in `MANDOR_TERMINAL` and `MANDOR_TURN_FILE`, starts it without a window, and never throws.
  omp: event `session_stop` (`session_id`, `turn_id`, the text of the last assistant message; not after an error or abort). OpenCode: event
  `session.idle` for a session without a parent; last assistant message without an error; its id is the turn's id.
- **No sign-in button:** a missing key is said by the team check, as in the background.

## Part E: every agent shares one context

The owner's philosophy, 2026-12-27: many AI subscriptions, each used in its role, and above all every agent shares the same
context, so that nothing has to be explained again. This ranks above the number of supported CLIs (Part D).

Facts (read in the code on 2026-12-27):
- A task from the conversation takes the earlier tasks of the topic along: at most 5 tasks and 12,000 characters of answers
  (`mandor-core/src/context.rs`, `contextRefs` in `recipient.ts`), oldest first, marked as data.
- A task from `@main` takes nothing along: `context: vec![]` in `crates/mandor-mcp/src/lib.rs`.
- The MCP server has no tool that tells `@main` about tasks it did not start itself.
- Mandor's code never mentions AGENTS.md or CLAUDE.md. Which CLI loads which file by itself in a task is not tested.
- What the user types into a terminal is known only to that CLI. Mandor does not read the screen, and this stays so.

Decisions:
- **E-D1 One topic per folder, whoever starts the task.** Tasks from the conversation and from `@main` belong to the same topic
  and get the same earlier tasks. `/new` starts a new topic for both. The host chooses the tasks, not the calling agent.
- **E-D2 `@main` can ask.** A read-only MCP tool `mandor_context` returns the notes (E-D3) and the earlier tasks of the topic.
  The server instructions tell `@main` to call it at the start and to put decisions of the chat into the goal of a task.
- **E-D3 Notes for what tasks do not show:** goal, decisions, limits. At most 4,000 characters per folder, in Mandor's data
  folder, not in the repo. The user reads and edits them in the window. An agent adds one with an MCP tool `mandor_note`; the
  window shows who added it, and one click removes it. Every task gets the notes, marked as data.
- **E-D4 Bounded, not a full transcript.** Each subscription pays for the context it reads, and long prompts hide the point.
  The limits of `context.rs` stay; the answer block of a task already carries a summary.
- **E-D5 The same project rules.** Test which CLI loads AGENTS.md or CLAUDE.md in a task. For one that does not, the task text
  names the file that exists and asks the agent to read it. Mandor does not copy or write these files.
- **E-D6 Context crosses providers.** An answer of one provider is sent to another. The line under the message box already
  says how many tasks go along; the task head says it too. Secrets are redacted as in the stored results.

Tasks: E1 same earlier tasks for `@main`'s tasks (E-D1); E2 `mandor_context` and the instructions, together with B8 (E-D2);
E3 notes (E-D3); E4 test and close the gap of the rules files (E-D5).

How E1 and E2 fit in (read on 2026-12-27):
- `TaskHost::admit(&mut TaskRequest)` runs for each task of the MCP server and the app implements it: it fills `context`
  there. `mandor run` and `mandor mcp` without the app keep an empty context. No new parameter for the calling agent.
- `contextRefs` in `recipient.ts` leaves out tasks of the main agent (`origin !== "mcp"`); that filter goes. `receiver` keeps
  its own, because a message without `@` must not go to an agent that the user did not talk to.
- The start of a topic is in the window's localStorage (`mandor.mark.<path>`), where Rust cannot read it. It moves into the
  folder's settings in `app.json`; the window hands over its old value once. `/new` then counts for both.
- One Rust function picks the earlier tasks (after the start of the topic, the newest 10, oldest first) from `state.db` and is
  used by `admit`, `mandor_context` and the conversation, so the three cannot differ. The window then sends no list.
- Tasks of one `mandor_fanout` run side by side and do not wait for each other: only ended tasks count, as today.
- `mandor_context` goes through a new `TaskHost` method with an empty default, like `team`.

### Contract of E3 and E4 between Rust and the window

Facts (from the installed CLIs, 2026-12-27): Claude Code workers run with `--bare`, which skips `CLAUDE.md`; omp loads
`AGENTS.md` and `CLAUDE.md`; Codex loads `AGENTS.md` only (known from its documentation, not tested here); Antigravity and
OpenCode were not tested. One sentence in the task text covers all of them, so there is no table per CLI.

- **Rules files (E4).** Just before the prompt is built, the runner looks for `AGENTS.md` and `CLAUDE.md` directly in the
  folder the worker runs in (its private copy for a task that writes) and names those that are regular files:
  "This project has rules in AGENTS.md and CLAUDE.md. Read them before you start, unless you already have them, and follow
  them; the rules of this message win." Kept in the worker's spec only. Every task gets the sentence, a verification too.
- **Notes (E3).** `Project.notes: Vec<Note>`, `Note { id: u32, text: String, by: "user" | "main", at_unix: i64 }`, oldest
  first, left out of the file when empty. A note is trimmed, 1 to 1,000 characters; all notes of a folder together at most
  4,000 characters, else the new one is refused with the numbers in the message. Nothing is cut or dropped silently.
- **Commands.** `add_note { project, text } -> Project`, `edit_note { project, id, text } -> Project` (the author becomes
  "user"), `remove_note { project, id } -> Project`.
- **Into a task.** `Task::set_notes(Vec<String>)` writes `spec.notes` like `set_agent`. The app calls it in `submit` and in
  `queued`, not for a blind check or a review of the verification (they judge on their own), but for a revision. The prompt
  gets its own section before the earlier tasks, between markers, escaped, called data that the user and the main agent
  wrote down: goals, decisions and limits to respect. A terminal task gets 6,000 characters of answers less the notes.
- **MCP.** `mandor_note { text }` adds a note with `by: "main"` through `TaskHost::add_note(&self, cwd, text) ->
  Result<(), String>`; the default says that notes need the app. Keys that Mandor knows are redacted first. It never edits
  or removes. `mandor_context` starts with the notes. The instructions tell the main agent to note only what the user
  decided and later tasks must know, one fact each, and to say so in the chat.
- **Event** `mandor://notes` (payload: the changed `Project`) after an add through MCP.
- **Window.** A third tab in the right panel, "Notes" / "Catatan", with the count: the list (text, "you" or "@main", time;
  Edit and Remove per note), a box to add one, how many of the 4,000 characters are used, and one sentence that every task
  gets them, also at other providers. Empty state: what to write, with one example. `/notes` / `/catatan` opens the tab, and with
  a text adds it. The line under the message box names the notes with the earlier tasks. A note that `@main` added while the tab
  is closed shows as a mark on the tab, and as a line in the conversation, so that it is never unseen.
- `/new` keeps the notes; forgetting the folder deletes them. `mandor run` and `mandor mcp` without the app have none.

### Contract of E1 and E2 between Rust and the window

- **Agent name.** `TaskSpec.agent: Option<String>` (skipped when `None`), the stored mention such as `penulis2`. A method of
  `Task` sets it and writes `spec.json` again; the app calls it in `submit` and in `queued`. A task without a name, or from
  before this change, is told by its CLI id.
- **Topic.** `Project.topic_unix: Option<i64>`, seconds. Command `set_project_topic { path, atUnix } -> Project` keeps the
  later of the old and the new value. `/new` and `/clear` send the current second. The window hands over
  `mandor.mark.<path>` (milliseconds) once per folder and then removes the key.
- **Selection.** `Runner::topic(cwd, since_unix) -> Vec<ContextRef>`: rows of `state.db` with this `cwd`, origin `app` or
  `mcp`, `created_unix > since_unix`, the newest 10, oldest first; goal and agent from `spec.json`. A task that still runs is
  in the list, because it may have ended when the new one starts; the reading leaves out what has not ended, as today.
- `submit` calls it unless the task is a verification, `AppHost::admit` after `rules::admit`. A revise takes only the
  review it answers (`revise: { task_id, review }`). `start_task` has no `context`
  parameter any more.
- **What the user sees.** Command `topic_tasks { project } -> number`: how many earlier tasks with an answer would go along
  now, from the same reading (at most 5), for the line under the message box. `TaskInfo.earlier: number`, the same count when
  the task was sent, for the task head (E-D6).
- **`mandor_context`**, read-only, no input: `TaskHost::context(&self, cwd) -> Result<Vec<PastTask>, String>` with an empty
  default. The answer is the text of the prompt section, marked as data, or one line that there is nothing yet.
- **Terminals.** The context may take 12,000 characters, but a terminal took a prompt of 8,000 units only, so most tasks of a
  long topic would run in the background. A task that has a terminal gets at most 6,000 characters of answers (`bounded` puts
  the summary in place of an answer that does not fit), and the limit of the prompt becomes 16,000 units. That leaves about
  16,000 for the answer in the same command line.

Acceptance: a decision made in a conversation task is in the prompt of the next task of another CLI, started by `@main`; the
other way round too; after `/new` neither has it; a note added by one agent reaches the next one and can be removed; the
prompt stays within its limits; no key appears in a prompt, note or log.

Order: Part B, E1 and E2, Part C, E3 and E4, Part D.
