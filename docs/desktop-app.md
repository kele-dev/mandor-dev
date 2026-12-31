# Desktop app

![The team editor of Mandor with sample data: a main agent on Claude Code and three helpers, a coder on Codex, a reviewer on OpenCode and a researcher on Antigravity](images/team.png)

The desktop app, **Mandor** (`mandor-dev.exe`), is a Windows app since v0.2. CI builds its
setup program on every pull request (see [Testing](development.md#testing)). To install it, see
[Install](install.md#desktop-app-windows). The design in short:

- **Tauri 2** with a **Svelte 5 + TypeScript** interface in WebView2. The Rust crates in
  this workspace (`mandor-runner`, `mandor-proc`, `mandor-adapters`, `mandor-store`) are its
  engine, so the app holds the queue, the parallel limits, the process trees and `state.db`.
- **Windows first.** A per-user NSIS setup program that needs no admin rights. The first
  builds are not code-signed, so SmartScreen will warn; signing through SignPath Foundation
  comes later.
- **A real terminal for the main agent (v0.4.0).** The **Terminal** tab next to **Conversation**
  (or Ctrl+`) runs the main agent of the folder's Team, Claude Code or Codex, in a
  pseudo-terminal (ConPTY) in the folder, and you type in it yourself. It is the CLI's own
  program with its own login: with a subscription login Mandor removes that CLI's API key
  variables from the session, with an API key login it passes the key from your environment or
  Credential Manager, and it adds no flags that change the login. Mandor never types into it,
  never presses Enter for you, never reads its screen for results and never offers a "sign in
  with Claude" button. The only thing sent to the program is what you type or paste (and the
  terminal's standard replies to the program's own queries, as in any terminal). Ctrl+C copies
  when text is selected, Ctrl+V pastes. Closing the window while a terminal runs hides Mandor to
  the tray; quitting asks first. On Windows the session is also connected to Mandor by
  itself (unreleased): Claude Code gets `--mcp-config` and Codex gets `-c
  mcp_servers.mandor...`, for this session only, and none of your settings files change. So you
  can write "ask @reviewer to review the last commit" in the terminal. The server is a program
  that comes with the app (`mandor-terminal.exe mcp`, or `mandor-dev.exe mcp` in a terminal that
  ends with Mandor), so the `mandor` command is not needed for it.
- **Several terminals that outlive Mandor (unreleased, Windows x64).** **+ Terminal** opens
  another terminal beside the first one, and the terminals go on when Mandor is closed, crashes
  or updates itself. See [below](#terminals-that-outlive-mandor-windows-x64).
- **Worker tiles beside it (unreleased).** The **Terminal** tab shows the main agent in a large tile
  on the left and the workers that are working beside it: queued or running helpers and tasks
  waiting for approval get a full tile. The first two helpers, and each helper that works in a
  terminal, have their tile from the start; other idle helpers wait as one line each in a strip
  under the tiles. Clicking a line opens its tile, and a waiting tile can be closed; the folder
  remembers both. When a helper's subscription CLI (Claude Code or Codex) has no saved login, its
  waiting tile offers **Sign in**: it runs the CLI's own sign-in in the tile, and Mandor never
  sees your password. The first ready-made team gives three terminals on your subscriptions:
  Claude Code as the main agent, and a Codex coder and reviewer that work in terminals.
  Three or four open tiles use two columns when the worker area is wide enough, else one; with no open tile the terminal takes the
  whole width. A tile reads like a terminal and shows the newest 5 tasks of its agent from this
  session: the goal, the worker's messages and reasoning, each tool call (a shell command with the
  end of its output, other tools with the count of output lines), the changed lines in red and
  green, and how the task ended and how long it took. Codex over `exec` shows only the path of a
  changed file; the diff is on the task's card when it ends. Except for a helper that works in a
  terminal (below), the tiles are read only: tasks come from the conversation or from the main
  agent. An approval request can be answered in the tile, and **Stop** in its head stops the
  running task. A tile follows the newest line until you scroll up; **To the bottom** goes back. The
  dividers can be dragged, or focused and moved with the arrow keys, and the sizes are kept. When
  the middle column is narrower than 720 px, the main agent is on top and the workers are side by
  side below it. A task from the main agent goes to the tile of the agent it names; one that names
  only a CLI goes to the helper with that CLI whose role fits, else to the first one with that CLI,
  else to a tile **Other workers** when such a task exists. A tile shows what a command prints,
  secrets included, as a terminal would. Mandor sends no tool output and no changed lines to the
  main CLI, which still gets the worker's summary, and stores nothing new.
- **Helpers that work in a terminal (unreleased).** A Codex or Antigravity helper with the subscription
  login can have the option **Works in a terminal**: its tasks run in that CLI's own screen in the
  helper's tile, and you can type in it. Codex's own questions wait for your answer there: whether to trust a
  folder that you have not used with Codex yet, and approvals. When Codex is done, the result goes
  out after 10 seconds. **Keep talking**, a key or a paste holds the task until you press **Send the
  result**, and **End and send** ends it while Codex still works. Such a task loads your own Codex
  config with its hooks and MCP servers, which a background task does not; Mandor's own MCP server
  is off in it. The session is saved in Codex's history. Its limit is 2 hours unless the folder or
  the task sets one, and its token use is unknown. A very long task text, a budget or a verification
  runs in the background instead.
- **Antigravity in a terminal (unreleased).** An Antigravity helper in a terminal only reads: it may
  read files, but the settings of that run deny it writing files, shell commands (such as
  `git diff`) and MCP tools. Antigravity asks once per folder whether you trust it, and you answer
  in the tile. Pressing Esc ends a turn without a report to Mandor, so send the result yourself; a
  result that you send right after Esc may have no message, so ask it to go on first.
  Sign in with the button in the tile, which runs `agy login`.
- **OpenCode and omp in a terminal (unreleased).** A helper with an API key can work in a terminal for
  a task that reads: OpenCode or omp runs in its own screen in the tile, and the model reads files only.
  The key goes only into that program's environment. Each run gets a new, empty folder for its settings
  and logins, removed at the end, so a sign-in made there does not last. Mandor does not count what such
  a turn costs, so a task with a budget, or with a Spending Guard that needs a known cost, runs in the
  background. So does a task when `opencode` or `omp` on PATH is a script (except the one from npm).
- **The `mandor` command and `mandor mcp` stay.** Not released yet: on Windows, `mandor mcp`
  forwards tool calls to the running app over a local named pipe (see
  [Forwarding to the app](mcp.md#forwarding-to-the-app-windows)). Without the app (macOS, Linux) it
  runs tasks itself, as it does today.

**The main agent divides the work (unreleased).** In a folder with a Team you give orders only to
the main agent and name no agent. For an order that changes files or needs research, a review or
tests, Mandor's instructions tell it to decide which agent does which task, send the tasks, have the
changes reviewed when the Team has a reviewer, and report to you. The task itself holds the complete
specification; there is no plan file unless you ask for one. An agent that misses a decision asks
instead of guessing, and the main agent answers with `mandor_reply`; on Codex the agent goes on in
the same session. Questions and changes of a few lines it handles itself. These are instructions to a
model, so it may sometimes do otherwise; a folder's own rules or plugins of your CLI can also tell it
something else.

## Terminals that outlive Mandor (Windows x64)

Not released yet. **+ Terminal** in the bar of the first terminal opens another one in the same
folder: for the main agent again, or for a helper that runs Claude Code or Codex without a
custom provider. At most 4 run per folder. They work in the folder itself, not in a copy, so two
agents can change the same file.

The bar of a terminal shows what its agent reports: working, waiting for you, done, or stopped
with an error. The **Terminal** tab has a dot in the same color. The report is a message that the
program sends about itself (OSC 7501), not something Mandor reads from the screen. A program that
sends none shows no status.

The terminals run in [herdr-core](https://github.com/herdrdev/herdr-core) 0.1.23, which comes
with the setup program, in a session of Mandor's own. An installed herdr and its terminals are
not touched. When Mandor is closed, crashes or updates itself, the agents go on, and the next
start shows the terminals again with their screen. **Quit** asks whether to leave them running or
to end them. When herdr-core cannot run, a terminal runs inside Mandor as before, and its bar
says that it ends with Mandor.

Good to know:

- While Mandor is closed, an agent in a terminal cannot give tasks to workers or apply their
  changes, because only the app knows the folder's write mode. It can again once Mandor is open.
- Signing out of Windows ends the terminals. Removing Mandor ends them too, and so does a newer
  setup program that you run by hand, because it removes the old version first. Mandor's own
  update keeps them.
- A terminal starts with the variables of your Windows account, as in Windows Terminal. One that
  is set only in the shell that started Mandor does not reach it, except `PATH`,
  `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `MANDOR_DATA_DIR`.
- An agent with the API key login gets the key of its own CLI only. The key is in no file and in
  no command line.
- herdr-core keeps up to 5 MB of output per running terminal in memory. When the last terminal
  ends while Mandor is closed, it stays idle until Mandor quits the next time or you sign out.
- A worker with the Codex subscription does not wait for a terminal that uses the same one.
- Several terminals may use the same subscription login. If Codex asks you to sign in again in one
  of them, another one renewed that login.
- After a sign-out, the name of the pipe to herdr-core is kept until the terminals are ended
  from Mandor. The name is random, but another account of the same computer that saw it could
  answer on it.

## Language

The app is in English by default, with Indonesian as a choice (unreleased). Pick it under
`Language / Bahasa`, the first item in **Settings**, or in the first-run window. It changes at
once, and a running terminal or task is not touched. The `mandor` command and `mandor mcp`
are English only. This documentation uses the English names. Both sets of agent names and commands
work in both languages:

| English | Indonesian |
| --- | --- |
| `@researcher` | `@peneliti` |
| `@reviewer` | `@reviewer` |
| `@tester` | `@penguji` |
| `@planner` | `@perencana` |
| `@designer` | `@desainer` |
| `@debugger` | `@debugger` |
| `@auditor` | `@auditor` |
| `@coder`, `@coder2` | `@penulis`, `@penulis2` |
| `@main` | `@utama` |
| `/use` | `/pakai` |
| `/new` | `/baru` |
| `/limit` | `/batas` |
| `/budget` | `/anggaran` |
| `/rounds` | `/putaran` |
| `/team` | `/tim` |
| `/check` | `/cek` |
| `/picture` | `/gambar` |
| `/permissions` | `/izin` |
| `/tasks` | `/tugas` |
| `/cancel` | `/hentikan` |
| `/workers` | `/program` |
| `/config` | `/pengaturan` |
| `/clear` | `/kosongkan` |
| `/undo` | `/urungkan` |
| `/setup` | `/persiapan` |
| `/usage` | `/pemakaian` |
| `/notes` | `/catatan` |
| `/help` | `/bantuan` |

The other commands have one name. `remove` and `hapus` both clear a setting.

## What the app does

- **First run.** The window says what Mandor does and which CLIs it finds on PATH, with their
  versions and whether Codex and Claude Code are signed in, then opens the folder picker. Every
  CLI and login mode, allowed or refused by the ToS table, is under *Login modes and rules*.
  For API key mode Mandor only checks that a key is set; for Codex and Claude Code it only
  checks that the CLI's own login file exists. It never opens a credential.
- **Team.** One main agent (Claude Code or Codex) and up to three helper agents, each with a CLI,
  login mode, model, effort and role: Planner, Researcher, Reviewer and Security auditor read; UI
  designer, Coder, Debugger and Tester write, on Claude Code or Codex only, through [safe
  writes](safe-writes.md). The effort (low to max) is passed to the CLI; without one the CLI uses its
  own default, and OpenCode has none to set. The model is picked from the list that the CLI gives
  (Claude Code gives none, so Mandor shows its aliases) or typed with **Other name…**; the button in
  the head of a helper's terminal changes both from the next task on. A new team is
  three choices: the main agent, who writes and who checks. They start with what needs the least
  setup on this computer, and say what is missing. **Set up in detail** has the rest, and **Start from an
  example** has nine teams, also for a new feature, a bug fix and the check before a release. A
  folder opened with the picker gets your team by itself when there is only one. The ToS table is checked
  while you put the Team together, and a Team that breaks a rule cannot be saved:
  - a Claude subscription only as the main agent, which you use yourself in the real Claude
    Code (v0.4); never as a helper Mandor starts (use an API key, or Claude Code's own
    subagents);
  - several agents may use the Codex subscription; their tasks run one at a time;
  - OpenCode and omp with an API key only; Antigravity with its own login only (opt-in);
  - no subscription mode when the table is older than 90 days or `CI` is set.
- **Roles with a procedure (unreleased).** Each role has a procedure of six steps, shown in the
  team editor under *How the Reviewer works*. The worker gets it in its prompt and must follow it
  in order. A task outside the role is left out or ends as blocked. The worker must say which
  steps it skipped, and Mandor shows that as a warning. *Custom role…* or *Make my own version*
  makes your own: a name (it is called with `@release-manager`), access (reads only or writes
  files) and one step per line (at most 20). Mandor enforces reading and writing; the procedure
  is an instruction, and the warning relies on the worker's own report. Tasks from
  `mandor run`, and MCP tasks that name no agent, have no role.
- **Project folders.** Each folder remembers the Team it used last. Teams and folders are kept
  in `app.json` in Mandor's data folder, never in the repository.
- **Three columns.** The left sidebar lists your folders with their tasks, newest first, each
  with its status: *Waiting for you* (changes wait for Apply or Discard), *Needs your answer*, *Running 2m*,
  *Queued*, *Failed*. Only tasks that wait for you, run, or ended while you did not look stand there; the others
  fold under *History*, and after 7 days they move to *Archived* in it. An archived task only leaves the
  list: it stays in the conversation and the search finds it. Settings changes the days or turns
  it off, and the right mouse button archives a task, brings it back or gives it another name (also F2). A task that goes on
  with the changes of another is called after that one, such as *Fix: discounts*. Click a task to jump to
  it in its conversation. Drag its edge to make it wider (220 to 400 px; a double click puts it back). Team, Usage
  and Settings sit at the bottom of the sidebar. The end of Settings says what Mandor is, which
  version you have, the five newest things in it with all changes folded below, and whether a newer one is out. The × on a folder
  forgets it: its local history goes, your files stay. The middle column is the conversation; a finished task of an earlier day
  is one line there until you press it, and says so when no commit holds its changes yet. A folder opens at its last message, and so does a click on its newest task; an older task is a place in the
  conversation. Ctrl+F finds words in the conversation, also in folded tasks; Enter goes on to the next place. A long message of yours shows its first lines. Conversation and Terminal at its top right switch the view. The right panel has two tabs,
  **Diff** (the changes of the picked task; the + beside a line writes a comment, Enter keeps it, and Ctrl+Enter sends all
  of them to the agent that wrote the changes in one message; **Seen** at a file folds it until an agent changes that file again; a lock file such as `package-lock.json` is folded from the start; what may be wrong comes first, and the same change in three files or more is shown once) and **Notes**; drag its edge to resize it. Ctrl+K, or **Search** at the top of the sidebar, opens one field that goes to any task
  (by its goal and agent and, from 3 characters, by the words of its answer), folder, agent, page or command (in a terminal the key belongs to the program there). Ctrl+B hides the sidebar, Ctrl+J the right panel,
  Ctrl+Shift+D opens Diff. Ctrl+Up and Ctrl+Down go from one of your messages to the next, Page Up and Page Down scroll from the message box, and
  what you type after a click elsewhere in the conversation goes to that box. Ctrl+/ shows all keys. F8, or the amber words at the bottom, goes to the next task that
  waits for you, in any folder; after F8 the next Tab is on its first button. A message that still waits in the queue has **Edit**: the changed one keeps its place. A task that finished while you looked elsewhere has a dot and a bright title until you open its folder.
  Ctrl with + or - makes everything in the window larger or smaller (90 to 125 percent, also in Settings), Ctrl+0 puts it back.
- **Usage.** With the Codex subscription in a team, the first line says how much of the plan is used and when it starts again. Codex
  itself answers that through `codex app-server` when you open the page and after a task with that login; it uses nothing of the plan, and the message box says it above 80 percent. The page shows tokens for the period you pick (today, 7
  or 30 days, all): per day by CLI and per model; the largest tasks and the scorecard are
  folded below. USD is the CLI's estimate, or the price in `config.toml` (see
  [Worker catalog](routing.md#worker-catalog)), not a bill. The Terminal tab is not counted.
  **Agent Scorecard** (also `mandor usage --json`) groups completed tasks by final CLI, login
  and models. It separates task success from current patch status: explicit and automatic
  apply, pending, discarded or undone. Cost per explicit acceptance includes failed writing
  tasks and retries in the period. A column without a value in any row is left out of the page. Incomplete costs stay unknown. These are local figures,
  not a rating, and do not affect the router.
- **Quick task (unreleased).** Off until you pick a shortcut in **Settings**. It then opens a small box over any program: the task, the
  folder and agent of the last one, Enter, and the box is gone. It works while Mandor is open or beside the clock. The box only hands
  the words to the window, which sends them with the same rules, limits and queue as a message typed there; a message that needs a
  question first opens in Mandor. Folders with the same name show enough of their parent path to tell them apart.
  It uses the official Tauri plugin for shortcuts.
- **The conversation.** One conversation per folder, in the style of a terminal coding
  agent: write `@reviewer review the auth changes` and the task goes to that helper. A
  message without `@` goes to the agent picked with `/use`, else to the agent of the newest
  task sent from the window since `/new`, else to the only helper of the Team; the box always
  names the receiver, and its tooltip says when it writes files. A click on it picks a model and effort for the next message only,
  or for the team with a button of its own. A first `@word` that is
  neither an agent of the Team nor a path is not sent. `@` anywhere in the text completes
  agents (at the start) and paths of the folder. Answers are drawn from Markdown
  (headings, lists, tables, code) with a **Copy** button for each code block and for the
  whole answer; HTML in an answer is shown as text. A click on a web address shows all of it, with **Copy** and
  **Open in the browser**: nothing opens without that second click, and only http and https. Enter sends,
  Shift+Enter adds a line, `/` completes, Up and Ctrl+R search the history,
  Esc closes what is open and does nothing else; twice within 3 seconds in the message box it stops the newest
  running task (the whole process tree stops), Ctrl+O shows every
  step. A message for a busy agent waits in its queue. While an agent writes in the folder, **Send when it is done** makes the
  message wait for that task, and it does not start when that task fails or is stopped.
  When an agent stops with a question, the task says *Needs your answer*; what you type next answers it. The numbered points of
  a review have a box each, and **Ask @coder to fix 2** puts the picked ones in the message box. Selected words of an answer go
  there as a quote with **Ask about this**. A right click on a file name in an answer, a card or a diff, or a click with Ctrl, opens the
  file at that line in VS Code, Cursor, Windsurf, Zed, Sublime Text or Notepad++, only when it is in the folder.
  Drag files onto the window to add them: what lies in the folder becomes an `@path` and passes the filter of the
  `@` list (git knows the file or would add it, so an ignored `.env` stays out). Pictures go along themselves, also
  from elsewhere or with Ctrl+V: `--image` for Codex (`localImage` through the app server), `--file` for OpenCode, a
  path plus `--add-dir` for Claude Code, as their makers document. The task keeps its own copy in its run folder; a
  picture that was never sent is removed after 7 days. Antigravity and omp take none.
  An agent whose program has no login has **Sign in** in the setup of the team: it runs that program's own sign-in in a
  small terminal where you type, and Mandor never sees your password. **Settings** starts with the programs and
  the API keys that you use; the others are one press away.
  The answer of a command stands above the box, one at a time, until you close it or send the next message.
  `/` alone lists the commands used often; a letter after it, or Ctrl+K, finds all of them: `/help`, `/use <role>`, `/mode`, `/tasks`, `/cancel`, `/workers`, `/usage`,
  `/team`, `/config`, `/new`, `/limit`, `/budget`, `/rounds`, `/clear`, `/undo`, `/diff`,
  `/check`, `/setup`, `/picture`, `/permissions`, `/notes`. The main agent is in the **Terminal** tab,
  with the workers in tiles beside it.
- **Task receipt.** Open **Details and steps** on a finished task to see the program, model, provider
  and recorded check result when available. **At completion** is what the agent left. **In folder now**
  reflects later actions such as applying some files or undoing them. Expand **Task ID, commits and hashes**
  for the base commit and SHA-256 values. **Task commit** is the commit that saved this task, not necessarily
  the tip of your branch. The receipt is a record, not a signature. Older tasks may not have one.
- **Earlier tasks go along (unreleased).** A task from the window or from the main agent tells its
  worker about the last tasks of the folder's topic (at most 5): the goal, how each ended, the
  answer, the changed files and whether they are in your folder, about 12,000 characters of answers
  in all, 6,000 for a task that works in a terminal. The worker gets it as data, not as
  instructions, and an answer of one provider can so be sent to another. The line under the box says
  how many go along, and so does the head of the task. `/new` starts a new topic for both and keeps
  the conversation on the screen; `/clear` starts one too and, after a question, moves the finished tasks to **Archived**; what runs,
  waits for you or failed unseen stays. The main
  agent can read the earlier tasks with `mandor_context`. The output of a failed check goes
  along too: Mandor removes its own keys from it, not a secret that your tests print. Only tasks of
  exactly that folder count, not of a folder inside it. A verification takes none (a review that the
  main agent asks for does), and neither does a task of `mandor run` or of `mandor mcp` without the app.
- **Shared notes (unreleased).** For what tasks do not show, such as the goal, decisions and
  limits: at most 1,000 characters a note and 4,000 per folder, kept in Mandor's data folder, not
  in the repo. You add, edit and remove them in the **Notes** tab of the right panel or add one
  with `/notes <text>`; the main agent adds one with `mandor_note`, and the window says so. Every
  task of the folder gets them as data, so they go to every provider in use, except to the
  window's blind checks and reviews. `/new` keeps them. Every task is also told to read the
  `AGENTS.md` and `CLAUDE.md` of the folder.
- **Folder settings (unreleased).** Click the folder's name at the top, or use the right mouse button on the
  folder in the sidebar: how changes to files are applied, what tasks may cost, the check, setup and picture
  commands, and the time, budget and rounds of each task. A field is kept when you leave it; an empty one takes
  the setting away, and one that cannot be kept is red with the reason below it. Every one also has a command.
- **Limits per folder (unreleased).** `/limit 90` sets the most minutes a task may take in
  this folder (1 to 600), `/budget 2` the most USD per task (see [Budget](routing.md#budget)); without
  a value they show what is set, `remove` clears it. Without `/limit`, the limits per kind of
  task hold (see the option table in [The mandor command](cli.md#what-it-does-now)). A task from MCP is held to both limits too while it
  runs in the app; the main CLI may ask for less, never for more.
- **Safe writes in the window (v0.3).** `@coder @src/auth handle expired tokens` sends an
  edit limited to `src/auth`. **Smart Scope** lets you mark a mentioned path as a reference
  instead of an edit target, for example `@coder follow @read-only:"docs/design.md" and change @src/login.ts`.
  Use quotes for paths with spaces. A reference cannot overlap an editable path; choose at
  least one edit target when using references. Without a path the whole folder may change, and the
  line below the box says so. Mandor asks first only when a path can mean two things, such as a name with a space.
  Scope controls which changes qualify for Apply, not what a worker can read.
  The task's changes show under its answer as a card ("3 files changed +71 −2") with a
  compact folder tree, the check's output and the buttons **Apply**, **Pick files**, **Discard** (with **Bring back**) and
  **Undo**. **Save to Git** then puts the files of that task, and no others, into a commit on your branch, with a message you can change;
  it runs the project's own commit hooks and pushes nothing. **Not saved in Git** at the bottom does that for several tasks at once.
  A shared file goes into the last selected task that changed it. Check the warnings before saving: other edits in those files go into the commit too.
  What you committed yourself does not count. Beside it stands the branch the commits go to. When the folder has a place on
  GitHub, **Send to GitHub** on a saved card shows the repo, the branch and every commit that would go, and sends exactly those after your press, with Git's own login: no tags, never by force. Newer commits there are taken in first; when they
  clash, your folder stays as it was. **Try it** runs the command that you wrote under *Try* in the folder settings, such as `npm run dev`, in a separate copy with the waiting changes, until you stop it. **Pick files** applies only the files you tick, with one box for all of them and one per folder; the card keeps the list of the others, **Apply the rest**
  takes them later, and it says that the check ran on all of them together. **Open diff**, or a file in the tree, opens the diff in the right
  panel, with syntax colors, one or two columns and collapsed unchanged lines (drawn by
  [@pierre/diffs](https://diffs.com), Apache-2.0; loaded only when a diff opens). While the panel shows them, the card is one line and the buttons are in the
  panel. If the preview stops at 512 KB, **Pick files** still lists every file. Use `mandor diff <task_id>` for the full diff.
  Each folder has a write
  mode, switched with Ctrl+Shift+M or `/permissions`: *write automatically, you can undo* (default:
  an edit is applied when its scope is clean and the check passes), *write with approval*
  (changes wait for Apply) or *read only* (tasks for the writing roles are not sent; the box says so and has the way out).
  They need Git with a first commit. In a folder without them a line above the message box offers **Set up Git**: after your
  yes, Mandor makes the repository and a first commit of what is there. Files that look like secrets and installed packages
  stay out, a `.gitignore` is made only where there is none, and nothing is pushed.
  When a folder was moved or renamed, the same line has **Show where it is**: its conversation, team, settings and waiting
  changes go to the new place, and the files stay as they are. It asks once more when Git there knows none of the commits.
  `/check npm test` sets the folder's check command, which Mandor runs in the worktree without your API
  keys, and after the first change in a folder Mandor offers the one that the project names itself; `/setup npm ci` sets the command run before the agent writes. A folder with a
  `mandor.json` gets a question to use its suggestions. `/undo` lists the applied changes of the conversation, newest first.
  When your folder changed in the same places, the card names those files. **Ask @coder to adapt it** sends
  the agent back: Mandor merges its changes into a new copy of your folder, Git marks the lines that both
  sides changed, and the agent settles them. Its new changes wait for you and take the place of the old ones.
  While an agent changes them, after this, **Ask for a fix** or your comments, the card says so and no longer waits for you;
  it does again when that task fails or is stopped. Apply the old version meanwhile, and the new changes hold only what came after it.
  **Find what broke the check** in that list looks for the change with which the folder's check
  started to fail. Mandor takes the newest applied changes (at most 8) out of a private copy and
  runs the check there, at most 5 times. Your files stay as they are, and undoing the change is
  up to you.

  **Find changes the check does not need**, in the **⋯** menu of the Diff tab, runs the folder's check in a private copy, once with
  all changes and once without each changed file (at most 12 files), and names the files without which the check
  still passes. No check guards those changes, so read them first; they are not wrong. It works for changes that
  wait for you and for applied ones, only when you press it. Test files are not tried. Each run may take as long
  as the check itself. It tries whole files, one at a time: two files that can each be left out may still be
  needed together.

  `/picture npm run shot` sets a command that makes a picture of your program. The Diff tab
  then has **Make pictures**: Mandor runs the command in a private copy without the task's
  changes and again with them, and shows both pictures side by side. It works for changes
  that wait for you and for applied ones. The command gets a path in `MANDOR_PICTURE`, must
  save a PNG there (at most 8 MB) and exit with 0; it starts what it needs, for example a dev
  server, and everything it started is stopped when it ends. Like `/check` it runs without
  your API keys, for at most 10 minutes each time. A picture shows the change, not that the
  change is right.

  Example, a `package.json` script line:

  ```json
  "shot": "node scripts/shot.mjs"
  ```

  `scripts/shot.mjs` reads `process.env.MANDOR_PICTURE` and saves the PNG at that path.
- **API keys** can be stored in Windows Credential Manager (service `dev.kele.mandor`, one
  entry per variable). A variable already set in the environment wins. The window never
  shows a stored key.
- **Custom providers (unreleased).** Add one under **Settings > Custom providers** with a name,
  an API format, a base URL and a key. Then pick it as the login of a helper agent, and enter
  the model's name at that provider.

  | API format | CLI |
  | --- | --- |
  | Anthropic Messages | Claude Code, omp |
  | OpenAI Responses | Codex, omp |
  | OpenAI Chat Completions | omp (reads only, experimental) |

  OpenCode, Antigravity and the main agent cannot use one. The address must be https, except on
  this computer (`localhost`, `127.x.x.x`, `[::1]`), where the key is optional. The key is stored
  in Credential Manager with the address's scheme, host and port, so a changed server needs the
  key again. `MANDOR_PROVIDER_<ID>_KEY` in the environment wins (example:
  `MANDOR_PROVIDER_MY_GATEWAY_KEY` for "My Gateway"). The worker starts with an empty CLI config
  folder of Mandor and Mandor does not pass it your official keys or logins. Add only providers
  you trust: the provider steers the helper. A Codex or omp helper can read any file your account
  can read, saved logins included, and what it reads goes to the provider; Claude Code refuses to
  read outside the folder. A task that already waits or runs keeps the address and key it started
  with. Cost is shown as unknown, and
  `/budget` cannot be checked. Such a task is never moved to another worker. Claude Code sends
  the key as `x-api-key`, so a gateway that only takes `Authorization: Bearer` does not work
  with it. Anthropic does not support Claude Code with models of other companies. On Windows,
  every Codex worker runs with its `unelevated` sandbox. It protects folders with normal Windows
  permissions, but not folders that Everyone may write to, as on some second drives: there Codex
  can change files outside its task, also in a task that only reads. `icacls <folder>` shows the
  permissions. The CLIs may still contact their maker's own servers, for example for updates; your
  key is not meant for those and Mandor does not configure them.
- **Tray.** Closing the window hides it to the tray while tasks or terminals run, so that they
  are not killed (a notification says so the first time); otherwise the app quits unless "keep in tray" is on. A task that was
  cut off when Mandor ended all the same says that, and messages that still waited are sent again with **Go on** above the message box. The tray menu shows how
  many tasks run, pauses the queue, and asks before quitting while tasks or terminals run.
- **Notifications (Windows).** When the window is not in front, Mandor shows a Windows
  notification for a task that needs you: an approval request, changes that wait for your
  Apply or Discard, or a task that ends (not one you cancelled). Tasks from MCP notify only
  when they need you. A click opens the task in the window, through a `mandor://` link the
  installer registers. The command of an approval request is never in the notification; answer
  it in the window. Turn it off under **Settings > Window and tray**. Windows' Focus Assist
  can hide the notification.
  Settings can hide the task and folder in notifications, for a shared screen.
  A task that stopped at a usage limit with a known reset time gets one reminder per login when the
  limit resets; a task that succeeds with that login first removes it. The reminder also shows while
  the window is in front, survives a restart, and comes only while Mandor is open or in the tray.
  Muting notifications mutes it, and it hides the task and folder like the other notifications.

## Verify before applying

**Verify** on a card and in Ctrl+K is there only when this folder's team and settings can use
them. The panel opens with the simplest way; the others are under **Other ways**.

- **Verify** on a pending patch sends a Reviewer the actual changes staged in a
  separate copy. Review again, or request a revision from a writing helper. The revision
  includes the previous patch, keeps its original scope and waits for approval. Choose one
  version to apply; the other is still pending. A review belongs to its input task IDs and
  snapshot, not to later edits. The reviewer is advisory, never the person approving Apply.
- **Verify > Prove a bug fix** needs a Tester, an agent that writes code and a Reviewer.
  Set `/check` to your own test command. Enter the bug, separate test and code paths, and
  distinctive failure text (such as the failing assertion) expected near the end of the output.
  The two workers get the same bug description without chat history or each other's patches.
  Mandor checks the test patch alone, then the same test with the fix in a fresh copy.
  Only a nonzero exit with that text followed by a pass leads to independent review of the
  checked tree. A timeout, unrelated error, already passing test or changed baseline is not
  proof. Each worker is a separate task with its own time and spending limits.
- **Verify > Test several changes together** tests two to four pending, in-scope patches together
  in selection order. The result lists the changes actually tested, even if you change your selection.
  To compare before and after, select just the test and then the fix, and enter the expected failure text.
  A comparison requires a Reviewer; an ordinary group check does not. Conflicts stop the check. No rehearsal changes patch
  states or applies anything. Inspect the output and use the existing Apply or Discard buttons.

Only use trusted `/setup`, `/check`, `/picture` and *Try* commands. They run in temporary worktrees
with the same limits as other checks. A worktree is not an OS sandbox. Verification logs and
reports are under `verification/` in the data folder; a review or revision records its input
task IDs and Git tree in `patch-input.json` in its own run folder.
