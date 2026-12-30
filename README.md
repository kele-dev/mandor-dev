# Mandor Dev

**Mandor** (a *mandor* is a site foreman in Indonesian) lets one coding CLI hand tasks to
other coding CLIs: Claude Code, Codex CLI, Antigravity CLI, OpenCode and omp. You, or your
main CLI, give the orders; the other CLIs do the work, each within its provider's terms.

Mandor is a **Windows desktop app** (from v0.2) and a command, `mandor`, with an MCP
server (`mandor mcp`), both running tasks on the same Rust core. Tasks that change files
run in their own git worktree and reach your folder only as a patch you can undo (see
[Safe writes](#safe-writes)). The
repository, packages and installers are called `mandor-dev`; the app and the command are
called Mandor and `mandor`.

**Rule number one: Mandor never breaks a provider's terms of service.** It never reads,
copies, stores or proxies any CLI's credentials, and it only uses a subscription login
where the provider's terms allow it (see [ToS policy](#tos-policy)).

## Status

| | |
| --- | --- |
| Development | **0.1.1**, not published yet. While Mandor matures, releases stay on **0.1.x** and increment only the last number. |
| Earlier releases | v0.4.0 (embedded terminal), v0.3.x (safe writes and updates), v0.2.x (first Windows app), v0.1.0 (Dalang CLI). These tags keep their original numbers. |
| In this build | [Verification](#verify-before-applying), reference-only paths, [spending controls](#spending-guard), the local scorecard, worker catalog, escalation, team roles, custom providers, notifications and MCP forwarding. |

This project was called **Dalang CLI** up to v0.1.0, then briefly **Sasori CLI** (never
released). See [Moving from Dalang or Sasori](#moving-from-dalang-or-sasori).

## Install

**Moving from 0.2–0.4:** Version 0.1.1 sorts below those versions. Once published, run the
new Windows app setup manually once; an old updater will not offer it. For an MSI-installed
CLI, uninstall the old MSI first. Keep your data folder; do not launch an older build on
newer teams or provider settings. The new updater accepts newer signed 0.1.x builds only.
Until a 0.1.x build is published, build from source or explicitly pin the existing release
with `MANDOR_VERSION`; the default install scripts refuse a legacy Latest.

### Desktop app (Windows)

Download `mandor-dev_<version>_x64-setup.exe` from the
[latest release](https://github.com/kele-dev/mandor-dev/releases/latest) (under **Assets**)
and run it. The `mandor-cli-*.msi` file there is the `mandor` command for the terminal, not
the app. It
installs Mandor for your Windows user only, so it needs no admin rights and no Rust. It is
not code-signed yet, so SmartScreen warns the first time: choose **More info**, then
**Run anyway**. Afterwards, open **Mandor** from the Start menu or from the desktop
shortcut. The app itself is `%LOCALAPPDATA%\Mandor\mandor-dev.exe`. Mandor uses the coding CLIs on your computer. Setup brings none along; when Claude Code,
Codex or Antigravity is missing, **Install** shows its maker's own command and runs it after your click, in a terminal you see. It
asks for no admin rights, gives the installer no API key, and leaves the login to you, in the CLI itself. OpenCode and omp you
install yourself.

Once installed, Mandor tells you when a newer version is out: it looks at the latest GitHub
Release when it starts and every six hours, and shows **Mandor x.y.z is available** with
**Update now** and **Later**. **Update now** downloads the new setup program, checks its
signature, installs it with a progress bar and opens Mandor again; your shortcuts, Team and
settings stay. The last section of **Settings** checks on demand and shows what changed in the version you have.
Update notices start with 0.3.1: 0.3.0 and older must be updated by hand once, by installing
`mandor-dev_0.3.1_x64-setup.exe` or newer.

### The `mandor` command

One line, no Rust or build tools needed. The installer picks the build for your system,
checks its SHA-256 (and refuses a release without a checksum file), puts `mandor` on your
`PATH` and needs no admin rights.

```sh
# macOS, Linux
curl -fsSL https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.sh | sh
```

```powershell
# Windows, PowerShell
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.ps1 | iex"
```

```bat
:: Windows, cmd
curl.exe -fsSL https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.ps1 -o "%TEMP%\mandor-install.ps1" && powershell -NoProfile -ExecutionPolicy Bypass -File "%TEMP%\mandor-install.ps1"
```

What it prints:

```text
     .---.      mandor installer
   _/_____\_    one CLI gives the orders, the others do the work
     (o o)      github.com/kele-dev/mandor-dev
    /|_-_|\

> detected macOS (aarch64-apple-darwin)
> latest release: v0.1.1
> downloading mandor-cli-aarch64-apple-darwin.tar.xz
> checksum verified
> installed ~/.local/bin/mandor
> added ~/.local/bin to PATH in ~/.zshrc
! open a new terminal, or run: . ~/.zshrc

ready. run 'mandor' to get started.
```

| Variable | Default | Meaning |
| --- | --- | --- |
| `MANDOR_VERSION` | latest 0.1.x release marked Latest | Explicit tag to install, for example `v0.1.1` |
| `MANDOR_INSTALL_DIR` | `~/.local/bin`, or `%LOCALAPPDATA%\Programs\mandor\bin` on Windows | Where the binary goes |
| `MANDOR_NO_MODIFY_PATH` | unset | Leave your shell profile or user `PATH` alone |
| `GITHUB_TOKEN` / `GH_TOKEN` | `gh auth token` if `gh` is signed in | Optional; only helps when the GitHub API rate limit is hit |

Other ways:

- **Windows MSI:** download `mandor-cli-x86_64-pc-windows-msvc.msi` from the
  [latest release](https://github.com/kele-dev/mandor-dev/releases/latest) and run it. It
  installs `mandor.exe` and adds it to `PATH`.
- **By hand:** download the `.zip` (Windows) or `.tar.xz` (macOS, Linux) for your system from
  the release, unpack it and put `mandor` on your `PATH`. On macOS, run
  `xattr -d com.apple.quarantine mandor` once, because a browser download of an unsigned
  binary is blocked.

The binaries are not code-signed yet, so Windows SmartScreen may warn the first time the MSI
runs ("More info", then "Run anyway").

To build from source instead (Rust 1.89 or newer; on Windows also the Visual Studio C++
Build Tools):

```sh
git clone https://github.com/kele-dev/mandor-dev
cd mandor-dev
cargo install --locked --path crates/mandor-cli
```

## Moving from Dalang or Sasori

If you installed Dalang CLI v0.1.0 (`dalang`) or built Sasori CLI (`sasori`) from source:

1. **Install `mandor`** as above. On Windows the `mandor-cli` MSI uses the same upgrade
   code as the Dalang and Sasori MSIs, so installing it removes the old MSI install and its
   `PATH` entry.
2. **Remove the old binary** if you used a one-line installer or `cargo install`:
   `rm ~/.local/bin/dalang` (or `sasori`) on macOS and Linux, or delete
   `%LOCALAPPDATA%\Programs\dalang` (or `sasori`) and its entry in your user `PATH` on
   Windows. After `cargo install`, run `cargo uninstall dalang-cli` (or `sasori-cli`).
3. **Register the MCP server again** under the new name:

   ```sh
   claude mcp remove dalang   # or: claude mcp remove sasori
   claude mcp add mandor -- mandor mcp
   codex mcp remove dalang    # or: codex mcp remove sasori
   codex mcp add mandor -- mandor mcp
   ```

4. **Rename your environment variables** from `DALANG_*` or `SASORI_*` to `MANDOR_*` (for
   example `SASORI_EXPERIMENTAL` becomes `MANDOR_EXPERIMENTAL`). The old names are not read.
5. **Your task history moves by itself.** The first time `mandor` runs without
   `MANDOR_DATA_DIR`, it moves the Sasori data folder, or the Dalang one if there is no
   Sasori folder, to the Mandor data folder. It only does this while the Mandor folder does
   not exist yet, and if the move fails it leaves the old folder where it is.

   | System | Old folders | New folder |
   | --- | --- | --- |
   | Windows | `%LOCALAPPDATA%\kele\sasori\data`, `%LOCALAPPDATA%\kele\dalang\data` | `%LOCALAPPDATA%\kele\mandor\data` |
   | macOS | `~/Library/Application Support/dev.kele.sasori`, `.../dev.kele.dalang` | `~/Library/Application Support/dev.kele.mandor` |
   | Linux | `~/.local/share/sasori`, `~/.local/share/dalang` | `~/.local/share/mandor` |

6. **When the desktop app arrives (v0.2)** it comes as a per-user setup program
   (`mandor-dev_<version>_x64-setup.exe`), not an MSI. If an old Dalang, Sasori or Mandor
   CLI MSI is still installed, remove it first in **Settings > Apps > Installed apps**
   (look for `dalang-cli`, `sasori-cli` or `mandor-cli`, then **Uninstall**), so two
   copies of the command are not on your `PATH`.

## What it does now

`mandor run` runs one task on a worker CLI, supervises the process tree, and returns a
normalized result. Read-only tasks (explore, review, research) run in your folder; tasks
that write (edit, test) run in a git worktree first (see [Safe writes](#safe-writes)). `mandor mcp` offers the same
as MCP tools, so a main CLI (Claude Code, Codex or any MCP client) can hand a review to
another CLI. Every task is recorded in `state.db`.

```sh
# No --cli: Mandor picks the cheapest ready worker (see Worker catalog)
mandor run "Explain how auth works in this repo"

export ANTHROPIC_API_KEY=...          # Anthropic Console key, for Claude Code workers
mandor run --cli claude --kind review "Explain how auth works in this repo"

export CODEX_API_KEY=...              # or OPENAI_API_KEY
mandor run --cli codex --json "List the public functions in src/auth.rs" > result.json

# Codex with your ChatGPT login (opt-in, personal use, 1 task at a time)
mandor run --cli codex --auth subscription "Summarize the README"

# An edit, limited to src/auth, checked with your own test command, applied with undo
mandor run --cli codex --kind edit --scope src/auth --accept "cargo test -p auth" \
  "Handle an expired token in login()"
mandor undo <task_id>      # take it back out
```

| Flag | Default | Meaning |
| --- | --- | --- |
| `--cli` | `auto` | `auto` picks the cheapest ready worker of the [catalog](#worker-catalog); `claude` or `codex` (`agy`, `opencode`, `omp` are experimental) |
| `--kind` | `explore` | `explore`, `review` or `research` (read-only), or `edit` and `test` (write, Claude Code and Codex only) |
| `--scope` | whole folder | Paths an `edit` or `test` task may change, relative to `-C` (`src/auth`, `src/**/*.rs`); repeat for more |
| `--accept` | none | Your shell command that checks an `edit` or `test` task, run in its worktree (`"cargo test"`) |
| `--rounds` | none | With `--accept` and a named `--cli`: the same worker goes on with its changes until the check passes, at most N runs (2 to 20) |
| `--apply` | `auto` | `auto`: an edit's changes reach your folder when the scope is clean and the check passes; `manual`: they wait for `mandor apply` |
| `--model` | CLI default | Model name passed to the CLI |
| `--auth` | `api_key` | `api_key` or `subscription`. Not allowed with `--cli auto`: the catalog sets the login |
| `-C, --cwd` | current folder | Working directory of the worker |
| `--json` | off | Print `result.json` instead of the summary |
| `--experimental` | off | Allow an experimental adapter for this run |
| `--timeout` | `900`, or `3600` for `edit` and `test` | Total limit in seconds |
| `--idle-timeout` | `300`, or `600` for `edit` and `test` | Seconds without output before the worker is stopped |
| `--grace` | `10` | Seconds between the soft stop and the hard kill |
| `--budget` | none | USD this task may cost, for `auto` and named workers (see [Budget](#budget)) |
| `--spending` | `automatic` | `subscription-only`, `ask-before-paid`, `known-cost-only` or `automatic` (see [Spending Guard](#spending-guard)) |

The goal can also come from stdin (`echo "..." | mandor run --cli codex`).

### Other commands

| Command | What it does |
| --- | --- |
| `mandor mcp` | MCP server on stdio with `mandor_workers`, `mandor_context`, `mandor_note`, `mandor_delegate`, `mandor_fanout`, `mandor_reply`, `mandor_result`, `mandor_cancel`, `mandor_apply`, `mandor_discard` |
| `mandor diff <task_id>` | The changes of a task that wrote, as a git diff |
| `mandor apply <task_id> [--force]` | Applies changes that wait (manual mode, a test task, a failed check, a conflict). `--force` for files outside the scope |
| `mandor undo <task_id>` | Takes applied changes back out of your folder |
| `mandor discard <task_id>` | Throws away changes that wait |
| `mandor result <task_id> [--json]` | Status and result of a task, from any Mandor process |
| `mandor cancel <task_id>` | Asks the process that owns a task to stop it (checked every second) |
| `mandor workers [--json]` | Installed worker CLIs, allowed login modes, tokens today (the computer's local day). Never shows key values |
| `mandor usage [--by model\|cli\|day\|task] [--since today\|7d\|all\|YYYY-MM-DD] [--json]` | Tokens and each CLI's cost estimate; default per model, last 7 days |
| `mandor config check [--json]` | The worker catalog in use, from `config.toml` or the built-in list, and where each value comes from |

### Worker catalog

`auto` is the default choice of worker. Leave out `--cli`, or pass `--cli auto`, and Mandor
picks the cheapest worker of the catalog that is ready and fits the kind of task. A named
worker (`--cli codex`, `worker: "codex"` in MCP) always wins and is used as it is; the catalog
is only read afterwards, for the price of the run. With `auto`, the model and the login come
from the catalog.

The catalog is in `config.toml`. The file is optional. Mandor reads it from:

- Windows: `%APPDATA%\kele\mandor\config\config.toml`
- macOS: `~/Library/Application Support/dev.kele.mandor/config.toml`
- Linux: `~/.config/mandor/config.toml`
- When `MANDOR_DATA_DIR` is set: `config.toml` in that folder.

```toml
# Optional: the most runs one task may make (1 to 6, default 6; 1 turns the ladder off).
[router]
max_runs = 6

# Optional: the lowest tier per kind of task.
[router.min_tier]
review = 1

[[workers]]
id = "codex-chatgpt"
cli = "codex"
tier = 1                     # 1 cheap, 2 middle, 3 expensive
auth = "subscription"        # default: api_key
good_at = ["explore", "edit", "test"]

[[workers]]
id = "codex-api"
cli = "codex"
model = "gpt-5"
tier = 2
good_at = ["review", "research"]
price = { input = 1.25, output = 10.0, cached_input = 0.125 }   # USD per 1M tokens
```

Without the file, this built-in list is used, in this order:

| id | cli | model | tier | auth | good_at |
| --- | --- | --- | --- | --- | --- |
| `claude-haiku` | claude | `haiku` | 1 | api_key | explore, test, edit |
| `claude-sonnet` | claude | `sonnet` | 2 | api_key | all five kinds |
| `codex` | codex | CLI default | 2 | api_key | all five kinds |
| `claude-opus` | claude | `opus` | 3 | api_key | all five kinds |

A `[[workers]]` list in the file replaces this whole list. `[router.min_tier]` changes only the
kinds it names.

`auto` chooses in this order:

1. Keep the workers that are good at the kind of task, whose tier is at least the lowest tier
   for that kind (explore, test and edit: 1; review and research: 2), and that are ready. A
   worker is ready when its login is allowed, its program is installed, its key is set and,
   for agy, opencode and omp, the experimental switch is on.
2. Leave out workers that keep failing: five or more finished tasks of this kind in the last
   14 days, and less than about 45% of them passed. If that leaves nobody, this step is skipped.
3. Keep only the lowest tier that is left.
4. Prefer the best pass rate for this kind, in steps of 10 points. A worker with fewer than
   five finished tasks of this kind counts as 100%.
5. Prefer a subscription login. Then, only when every worker left has a known cost, prefer the
   lowest average cost per task.
6. Take the first one in the list.

The terms of service still decide. A subscription login is allowed only where the table in
[ToS policy](#tos-policy) allows it. An `auth = "subscription"` line in the file is the opt-in
for that, as `--auth subscription` is. A worker the table never allows is a config error.

A broken `config.toml` stops `auto` with the file, line and reason (exit code 2). Mandor does
not fall back to the built-in list then. A run with a named worker still works. When nobody
is ready, `auto` stops with `no_worker` (exit code 4) and names every worker and why it was
left out.

Mandor ships no prices. A `price` line in a worker turns the tokens of a run into USD, for a
CLI that reports no cost (Codex). Prices are USD per 1M tokens: `input`, `output` and
`cached_input` (optional). A cost the CLI reports always wins. Tokens read from the cache cost
`cached_input`, or the `input` price when it is missing. Tokens written to the cache cost the
`input` price, which can be too low.

`mandor config check` shows the catalog in use and where each value comes from. `--json`
prints the same for scripts.

### When a run does not pass

Only a task that `auto` routed tries again by itself. A named worker (`--cli codex`) gets one
run, as before. After a failed run, the next one depends on the error:

- `accept_failed` or `out_of_scope`: the same worker once more. If that fails too, the next
  worker is one tier higher.
- `accept_broken`: the folder's own check failed, and it fails without the worker's changes
  too. The same worker gets one more run, to repair it. Then the task ends: no stronger worker
  is tried, and the failure does not count against the worker in the router's history.
- `worker_error`, `worker_exit`, `empty_output`, `worker_blocked` or `timeout_idle`: the next
  worker is one tier higher.
- `subscription_busy`, `limit_reached`, `cli_not_found`, `auth_missing`, `spawn_failed`,
  `adapter_disabled` or `tos_denied`: the next worker is on the same tier or a higher one, because
  the failure says nothing about how well the failed one works.
- Any other error, `timeout_total` and `budget_exceeded` included: the task ends.

A worker that already ran in the task is not chosen again. When no worker is left, the task
ends with the error of its last run.

After `worker_error`, `worker_exit`, `empty_output` or `limit_reached`, workers on another CLI are
tried first. The same CLI gets its turn only when none of them qualifies. A bad key or an outage
on one CLI does not use up the other CLIs.

`limit_reached` means that the login or key of the CLI reached a usage or rate limit. The message
says when it resets, if the CLI knows; the result's `error` then has `resets_unix` (seconds since
1970). It does not count against the worker in the router's history. Mandor does not start the task
again by itself; the window's reminder tells you when a known reset has come. It recognizes the
limits of Claude Code, Codex and OpenCode 2. OpenCode waits by itself after a rate limit; when that
takes longer than the idle limit, the task ends with `limit_reached` too.

The next worker is told what went wrong: the error message and, for a failed check, the last
lines of its output, marked as data. When the same worker runs again, it keeps the files it
changed. Another worker starts from the clean worktree; what the setup command made stays.

When a run passes after a failed check and has changed or deleted a test file that was there
before, a warning says so, as with rounds: see [Work until the check passes](#work-until-the-check-passes).

To tell `accept_broken` from `accept_failed`, Mandor runs the folder's check again on the copy
without the worker's changes, at most once per task. That needs a check set in the app.
`mandor run --accept` never asks this, because such a command is often red on purpose before
the work.

Nothing is applied between runs. Only the last run's changes can be applied, and only after it
passed. The time limit (`--timeout`) is for the whole task, not for each run. No run starts
with less than 30 seconds left.

`[router] max_runs` in `config.toml` is the most runs one task may make: a number from 1 to 6,
default 6. `max_runs = 1` turns the ladder off.

In the router's history, a task counts once for each worker that ran in it. When one worker fails
and the next one passes, the first has a failure and the second a pass. Several runs of one worker
in a task count as one, and the last run decides. A worker that needed more than 2 runs (with
`--rounds`) counts as failed, because `auto` gives a worker at most 2. A later run that runs out
of time is not counted, because it got only what was left of the task's time.

### Work until the check passes

A named worker (`--cli codex`) normally gets one run and stops at the first failed check. With
`/rounds 8` in a folder, or `mandor run --rounds 8` with `--accept` and a named `--cli`, it goes on
instead, keeping its changes, for at most 8 runs (2 to 20). Mandor's own run of the check decides
whether it passed, never the worker's word. It also starts when the check was already red before
the task. The task ends when:

- the check passes;
- the number of runs is used up;
- 3 runs in a row make no progress: the same files change, or the check prints the same output as
  an earlier run, apart from times and line numbers. No other run is started;
- the time limit is over. It covers all runs and checks together, not each run;
- the budget is used up. An unknown cost ends it after that run. A subscription login costs 0,
  so a budget does not limit it; only the runs and the time do;
- any other error happens.

Approvals and added messages work in the first run only. Rounds are not used for `auto`, for
tasks that only read, for revisions or for tasks through MCP. A worker can make a check pass by
weakening it, for example by deleting a test. When a task with rounds passes and has changed or
deleted a test file that was there before, a warning on the task names the file. Mandor then runs
the check once more in the private copy with the old tests back, at most 10 minutes on top of the
time limit, and the warning says whether it still passes. A failure there is not proof of cheating:
a change can need new tests. Mandor goes by the file's name (`tests/`, `foo.test.ts`,
`test_foo.py`), so it does not see tests inside a source file, as in Rust, or a changed test
setup. It only warns: look at the diff.

### Spending Guard

With `automatic`, a busy subscription can lead to a paid API worker in the catalog. Choose a
stricter policy for a folder in its settings in the window, or for a run, for example:

```sh
mandor run --spending subscription-only "Review the login flow"
```

- `subscription-only` excludes API keys, including paid fallback. A subscription must already be
  allowed and configured. This does not enable any login or change the provider rules.
- `ask-before-paid` requires your permission before using an API key. If there is no way to ask
  a human, the paid run is refused. A model cannot grant permission.
- `known-cost-only` excludes workers without a usable price or supported cost reporting,
  including custom providers. It does not predict the final amount or guarantee a hard cap.

MCP uses `spending` on each task with underscores instead of hyphens. These policies are in
addition to the USD budget and apply to retries too. They do not meter your interactive terminal.

### Budget

`mandor run --budget <USD>` and `budget_usd` over MCP limit what one task may cost. They apply
to `auto` and to a named worker. All runs of a task share the one budget.

Mandor applies it like this:

- Claude Code gets what is left as `--max-budget-usd`, so the CLI stops itself.
- For the other CLIs, Mandor adds up the cost of the usage the CLI reports while it runs, and
  stops the worker once the total is over the budget. When a CLI reports no cost, the tokens
  are priced with the `price` of the worker in `config.toml`.
- A run that has given its final answer is never stopped or failed for its cost, even when it
  is above the budget.
- Between runs, no new run starts when nothing is left, or when the cost of a run is unknown.
- A run on a subscription costs 0. So does a run whose worker never started.

When the budget stops a worker, the task ends with `budget_exceeded` (exit code 1). The changes
made before the stop are held, like those of any failed worker.

The budget cannot do everything:

- The cost is seen only after a step is paid for, so a task can end above its budget.
- `codex exec` and Antigravity report usage only at the end. There the budget only decides
  whether another run starts.
- A worker with no known cost is not stopped while it runs, and no other run follows it. The
  built-in catalog has no prices, so a Codex run with an API key and no `price` line is such a
  worker.

## Use it from your main CLI (MCP)

```sh
# Claude Code as the main CLI
claude mcp add mandor -- mandor mcp

# Codex as the main CLI
codex mcp add mandor -- mandor mcp
```

Without the app, the server needs the worker keys in its own environment (for example
`CODEX_API_KEY` when Claude Code delegates to Codex, `ANTHROPIC_API_KEY` when Codex delegates
to Claude Code). Check how your main CLI passes environment variables to MCP servers. Keys are
never sent through MCP and never shown by `mandor_workers`. A task forwarded to the app (see
[Forwarding to the app](#forwarding-to-the-app-windows)) uses the app's environment instead.

| Tool | Input | Notes |
| --- | --- | --- |
| `mandor_workers` | none | Call once per session; with the app it also lists the folder's team |
| `mandor_context` | none | Read-only: the notes and the earlier tasks of the folder's topic in the app; without the app there are none |
| `mandor_note` | `text` | Adds a shared note to the folder in the app; it cannot edit or remove one. Needs the app |
| `mandor_delegate` | `goal`, `kind`, optional `worker` (default `auto`), optional `agent` (an agent of the folder's team in the app, such as `reviewer2`; then leave `worker`, `model` and `auth` out), optional `model`, `auth`, `cwd`, `wait_secs` (default 120), `timeout_secs` (default 900, or 3600 for `edit` and `test`), `idle_timeout_secs` (default 300, or 600 for `edit` and `test`), `budget_usd`, and for `edit`/`test` `scope` and `apply` | Returns the result, or a task id when it takes longer than `wait_secs` |
| `mandor_fanout` | `tasks` (2 to 4 `mandor_delegate` inputs), optional `wait_secs` | Starts them together; tasks that write in one folder must have scopes that do not overlap |
| `mandor_reply` | `task_id`, `message`, optional `spending`, `wait_secs` | Answers an agent's question or says what it must correct: a new task with the same agent, kind, folder and scope that takes along the changes that wait. An agent on Codex goes on in the same session |
| `mandor_apply` | `task_id`, optional `force` | Applies changes that wait |
| `mandor_discard` | `task_id` | Throws away changes that wait |
| `mandor_result` | `task_id`, optional `wait_secs` | Works for tasks of other Mandor processes too |
| `mandor_cancel` | `task_id` | Soft stop, then the whole process tree is killed |

With `auto`, a task can run more than once (see [When a run does not pass](#when-a-run-does-not-pass)).
The result lists every run in `attempts`, so the main CLI should not send the same task again at
once.

At most 4 tasks run at once per server, 2 per CLI with an API key and 1 per CLI with a
subscription; the rest wait as `queued`. The worker's summary comes back fenced and marked
as data, because a worker can read files or pages that contain prompt injection. When the
server is started from inside a worker (`MANDOR_DEPTH` set), it refuses to delegate.

Tasks from MCP never get an `accept` command from the model, so a model never picks a shell
command for Mandor to run; give checks with `mandor run --accept`, or in the app, where the
folder's own settings supply them (see below). Undo is yours too (`mandor undo` or the app),
never a tool.

### Forwarding to the app (Windows)

On Windows, while the Mandor app runs, `mandor mcp` forwards each tool call to the app over a
local named pipe. The choice is made per call: with the app reachable the task runs in the
app, otherwise in `mandor mcp` as before. Opening or closing the app does not end the main
CLI's MCP session. There is no setup and no setting.

- A forwarded task shows live in the window as `<cli> from the main agent` when its folder is in the
  app's folder list; from another folder it stands at the bottom of the sidebar, where it can be stopped. Codex
  through the app server can ask for approval there (see
  [Codex through `codex app-server`](#codex-through-codex-app-server-opt-in)). It keeps running
  when the main CLI closes; tasks that `mandor mcp` ran itself still stop with it.
- `agent` names an agent of the team that the folder has in the app, for example `reviewer2`.
  The CLI, the model and the login come from the team, and the role holds: a reviewer takes no
  `edit` task. The task shows in that agent's tile. Without the app, `agent` is refused.
- The folder's `/limit` and `/budget` hold too: the main CLI may ask for less, never for more.
- The folder's write mode holds. **Read only** refuses tasks that write. **Write with
  approval** keeps the changes for you and refuses `mandor_apply`. **Write automatically**
  applies as requested. The folder's own check and setup commands run for a task in the
  project folder itself; a task in a subfolder of a project with such commands waits for you
  instead. A model still never supplies a shell command. When Mandor cannot tell which folder
  a path is (some network paths), a task that writes is refused. Without the app,
  `mandor mcp` does not know the folder's mode, so the mode protects a folder from MCP tasks
  only while the app is reachable. The terminals that outlive Mandor are the exception: without
  the app, their agents cannot start or apply a task. The mode is read when the task is accepted:
  changing it later does not affect a task that already waits or runs. At most 32 main CLI
  sessions use the app at once; further ones run as without the app.
- When the app closes during a call that starts or applies something, the tool answers that
  it may or may not have taken effect, and it never runs it a second time by itself.
- A forwarded task uses the app's environment: its API keys (environment or Credential
  Manager), experimental adapters and Codex transport, not those of the process that started
  `mandor mcp`.
- Security: the pipe name is random on each start, and remote clients are refused. The name
  and two secrets are in `app-pipe.json` in your data folder, and both sides check the
  secrets before any MCP byte. Forwarding never happens inside a worker or in CI. Known limit:
  another process of the same Windows user can read that file and use the
  pipe.

### Safe writes

A task that writes (`edit` for the Coder, UI designer, Debugger and custom roles that write,
`test` for the Tester) never
touches your folder while it runs:

1. Mandor makes a git worktree in its data folder (`wt/<id>`) from your current work:
   `HEAD`, or a snapshot of your uncommitted changes, with the new files git does not track
   yet. The snapshot leaves your folder, index and stash list alone. Not in the copy: ignored
   files, names that look like secrets (`.env`, `.env.*` except `.example`, `.sample`,
   `.template` and `.dist`, `*.pem`, `*.key`, `*.pfx`, `*.p12`, `id_rsa*`, `id_ed25519*`),
   links, repositories inside the repository, files over 10 MB, and whatever passes 2,000 new
   files or 200 MB in all (files in the task's folder go first). Apart from the ignored files,
   a warning on the task names what was left out. Your folder must be in a git repository
   with at least one commit.
   The repository's root must be the folder or one of its parents: a repository that keeps its
   files elsewhere (`core.worktree`) is refused, for every task that writes, from the app, the
   CLI or MCP.
2. With `--setup <command>` (or `/setup` in the app), the command runs first in the
   worktree, with the same environment and limits as the accept check below, for example
   `npm install` because a worktree starts without installed packages. What it makes or changes
   is not counted as the worker's changes. A failed setup stops the task before the worker
   (`setup_failed`, exit code 1). Before the command runs, a task that writes gets the
   `node_modules` of an earlier task of the same project, when `package.json` and the lock
   file are the same. `npm ci` deletes them and installs again, so `npm install` or no setup
   command is better.
3. The worker runs there: Claude Code with `--permission-mode acceptEdits` (edits in the
   worktree only; shell commands are refused because nobody is there to approve them),
   Codex with `--sandbox workspace-write`. Agy, OpenCode and omp stay read-only.
4. Mandor collects the changes as a patch (`changes.patch`) and checks every file against
   the scope. A file outside the scope holds the patch (`out_of_scope`, exit code 1).
   A change behind a link (junction or symlink) to another folder is held and cannot be
   applied, also not with force. A file that the worker says it changed but that is not in
   the patch is named in a warning on the task.
5. Your `accept` command runs in the worktree, with your environment minus anything that
   looks like a key, token or password, and `MANDOR_DEPTH=1`. A failing check holds the
   patch (`accept_failed`, exit code 1). It may run 10 minutes. When the folder's check from
   the app fails, it runs once more without the worker's changes. If it fails there too, the
   error is `accept_broken`.
6. The worktree is removed (no branch is ever made in your repository). A `node_modules`
   that git ignores is kept for a later task, unless the task was cancelled or failed (a
   blocked worker and a failed accept check do not count) or it holds links, as with pnpm and
   npm workspaces on Windows. At most 3 are kept, in `wt/keep-*` in the data folder (see
   below); deleting those is always safe. The risk you accept: what a worker changed inside
   `node_modules` reaches later tasks of the same project.
7. An `edit` in `auto` mode is applied to your files (never to the git index) with
   `git apply`, after a check that it fits. When you changed the same lines meanwhile,
   nothing is overwritten: the patch waits as a `conflict`. `mandor undo` applies it in
   reverse, again only when it still fits; of changes that were applied in part it takes back only that part. Changes from a `test` task are never applied
   by themselves.

Two tasks that write in the same repository run side by side only when their scopes are
clearly apart (`src/auth` and `docs`); otherwise the second waits until the first is done,
so it starts from the first one's changes. This holds within one Mandor process (the app,
or one MCP server).

Git runs with hooks and fsmonitor turned off, so a repository's settings cannot make
Mandor run a program. Line endings follow your git settings, as with any `git apply`. With
`core.autocrlf` set to `true`, a new file with LF endings has CRLF endings after an apply
and an undo, as tracked files do.

For read-only tasks in a git repository, Mandor compares `git status` before and after the
run and adds a warning to the result when files changed. It only detects; it never undoes.

Every task gets a folder in the data directory (`MANDOR_DATA_DIR`, or the OS data folder:
`%LOCALAPPDATA%\kele\mandor\data` on Windows, `~/Library/Application Support/dev.kele.mandor`
on macOS, `~/.local/share/mandor` on Linux):

| File in `runs/<task_id>/` | Contents |
| --- | --- |
| `spec.json` | The task spec (`mandor.spec/v0`) |
| `prompt.txt` | The prompt sent on stdin (`mandor.prompt/v0`) |
| `events.jsonl` | The CLI's stdout as is |
| `stderr.log` | The CLI's stderr |
| `result.json` | The normalized result (`mandor.result/v0`). With several runs, `attempts` has one entry per run, and `total_cost_usd` is the sum, present only when every run's cost is known |
| `changes.patch` | Tasks that write: the worker's changes as a binary git patch |
| `write.json` | Tasks that write: changed files, scope check, accept check, and whether the changes are applied, waiting, undone or discarded (`mandor.write/v0`) |
| `accept.log`, `accept.stderr.log` | Output of the accept command |
| `accept-base.log`, `accept-base.stderr.log` | Output of the folder's check without the worker's changes, when Mandor ran it to tell whether the check was broken before |
| `accept-old-tests.log`, `accept-old-tests.stderr.log` | Output of the check with the old tests back, when a task with `--rounds`, or a run of `auto` after a failed check, passed after changing them |
| `run-<n>/` | Tasks with several runs: `spec.json`, `prompt.txt`, `events.jsonl`, `stderr.log`, `changes.patch`, `accept.log` and `accept.stderr.log` of run `<n>`, kept when the next run starts |

`state.db` (SQLite, in the same data folder) indexes every task (`tasks`), its worker run
(`runs`) and its tokens (`usage`, one row per model when the CLI reports it, Claude Code,
otherwise one per run). It is a helper: if it cannot be opened, `mandor run` still works. A task
whose owner process died is marked `orphaned` the next time Mandor starts.

### `mandor.json`

A folder can keep its suggestions for tasks that write in a `mandor.json` at its root, so
everyone on a team starts the same way:

```json
{ "setup": "npm ci", "check": "npm test", "mode": "approve" }
```

All three are optional: `setup` runs before the worker (step 2 above), `check` is the
accept command, and `mode` is `read_only`, `approve` or `auto`. Other fields are ignored.
The commands come from the repository, so the app only shows them, with **Use** and
**Ignore**, and uses them after you press Use. When the file changes, the app asks again.
`mandor run` never reads it; pass `--setup` and `--accept` yourself.

When the setup command changes a file that the worker then changes too (a lock file, for
example), the patch may not fit your folder and waits as a `conflict`.

### Exit codes

| Code | Meaning | `error.kind` |
| --- | --- | --- |
| 0 | Done | |
| 1 | The worker ran but failed, or its changes were held | `worker_error`, `worker_exit`, `empty_output`, `worker_blocked`, `accept_failed`, `accept_broken`, `out_of_scope`, `setup_failed`, `budget_exceeded` |
| 2 | Bad flags, input or config | `usage`, `config` |
| 3 | Refused by a Mandor rule | `tos_denied`, `subscription_busy`, `recursion`, `spending_denied` |
| 4 | Worker not available | `cli_not_found`, `auth_missing`, `spawn_failed`, `adapter_disabled`, `no_worker`, `limit_reached` |
| 5 | Mandor internal error | `io`, `internal`, `orphaned` |
| 124 | Time limit | `timeout_total`, `timeout_idle` |
| 130 | Ctrl+C | `cancelled` |

With `--json`, `result.json` is printed even on failure (except flag errors from the parser).
When `auto` cannot choose a worker (`no_worker`, `config`, `recursion`, or `--model` or `--auth`
with `auto`), no `result.json` is printed, because no task was made.

## Desktop app

The desktop app, **Mandor** (`mandor-dev.exe`), is being built for v0.2. CI builds its
Windows setup program on every pull request (see Testing). The design in short:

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
  [Forwarding to the app](#forwarding-to-the-app-windows)). Without the app (macOS, Linux) it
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

### Terminals that outlive Mandor (Windows x64)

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

### Language

The app is in English by default, with Indonesian as a choice (unreleased). Pick it under
`Language / Bahasa`, the first item in **Settings**, or in the first-run window. It changes at
once, and a running terminal or task is not touched. The `mandor` command and `mandor mcp`
are English only. This README uses the English names. Both sets of agent names and commands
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

### What the app does in v0.2

- **First run.** The window says what Mandor does and which CLIs it finds on PATH, with their
  versions and whether Codex and Claude Code are signed in, then opens the folder picker. Every
  CLI and login mode, allowed or refused by the ToS table, is under *Login modes and rules*.
  For API key mode Mandor only checks that a key is set; for Codex and Claude Code it only
  checks that the CLI's own login file exists. It never opens a credential.
- **Team.** One main agent (Claude Code or Codex) and up to three helper agents, each with a CLI,
  login mode, model, effort and role: Planner, Researcher, Reviewer and Security auditor read; UI
  designer, Coder, Debugger and Tester write, on Claude Code or Codex only, through [safe
  writes](#safe-writes). The effort (low to max) is passed to the CLI; without one the CLI uses its
  own default, and OpenCode has none to set. The model is picked from the list that the CLI gives
  (Claude Code gives none, so Mandor shows its aliases) or typed with **Other name…**; the button in
  the head of a helper's terminal changes both from the next task on. Ready-made templates help: a
  folder without a team
  suggests the one that needs the least setup on this computer and says what is missing, and a
  folder opened with the picker gets your team by itself when there is only one. There are also
  templates for a new feature, a bug fix and the check before a release. The ToS table is checked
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
  with its status: *Waiting for you* (changes wait for Apply or Discard), *Running 2m*,
  *Queued*, *Done*, *Failed*. Tasks that wait for you or run stay on top; finished ones
  are one grey line, the older ones fold under *Done*, and after 7 days they move to *Archived*. An archived task only leaves the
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
  of them to the agent that wrote the changes in one message; **Seen** at a file folds it until an agent changes that file again; a lock file such as `package-lock.json` is folded from the start) and **Notes**; drag its edge to resize it. Ctrl+K, or **Search** at the top of the sidebar, opens one field that goes to any task
  (by its goal and agent and, from 3 characters, by the words of its answer), folder, agent, page or command (in a terminal the key belongs to the program there). Ctrl+B hides the sidebar, Ctrl+J the right panel,
  Ctrl+Shift+D opens Diff. Ctrl+Up and Ctrl+Down go from one of your messages to the next, Page Up and Page Down scroll from the message box, and
  what you type after a click elsewhere in the conversation goes to that box. Ctrl+/ shows all keys. F8, or the amber words at the bottom, goes to the next task that
  waits for you, in any folder; after F8 the next Tab is on its first button. A message that still waits in the queue has **Edit**: the changed one keeps its place. A task that finished while you looked elsewhere has a dot and a bright title until you open its folder.
  Ctrl with + or - makes everything in the window larger or smaller (90 to 125 percent, also in Settings), Ctrl+0 puts it back.
- **Usage.** With the Codex subscription in a team, the first line says how much of the plan is used and when it starts again. Codex
  itself answers that through `codex app-server` when you open the page and after a task with that login; it uses nothing of the plan, and the message box says it above 80 percent. The page shows tokens for the period you pick (today, 7
  or 30 days, all): per day by CLI and per model; the largest tasks and the scorecard are
  folded below. USD is the CLI's estimate, or the price in `config.toml` (see
  [Worker catalog](#worker-catalog)), not a bill. The Terminal tab is not counted.
  **Agent Scorecard** (also `mandor usage --json`) groups completed tasks by final CLI, login
  and models. It separates task success from current patch status: explicit and automatic
  apply, pending, discarded or undone. Cost per explicit acceptance includes failed writing
  tasks and retries in the period. A column without a value in any row is left out of the page. Incomplete costs stay unknown. These are local figures,
  not a rating, and do not affect the router.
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
  step. A message for a busy agent waits in its queue.
  Drag files onto the window to add them: what lies in the folder becomes an `@path` and passes the filter of the
  `@` list (git knows the file or would add it, so an ignored `.env` stays out). Pictures go along themselves, also
  from elsewhere or with Ctrl+V: `--image` for Codex (`localImage` through the app server), `--file` for OpenCode, a
  path plus `--add-dir` for Claude Code, as their makers document. The task keeps its own copy in its run folder; a
  picture that was never sent is removed after 7 days. Antigravity and omp take none.
  An agent whose program has no login has **Sign in** in the setup of the team: it runs that program's own sign-in in a
  small terminal where you type, and Mandor never sees your password. **Settings** starts with the programs of this
  computer, right above their API keys.
  The answer of a command stands above the box, one at a time, until you close it or send the next message.
  `/` alone lists the commands used often; a letter after it, or Ctrl+K, finds all of them: `/help`, `/use <role>`, `/mode`, `/tasks`, `/cancel`, `/workers`, `/usage`,
  `/team`, `/config`, `/new`, `/limit`, `/budget`, `/rounds`, `/clear`, `/undo`, `/diff`,
  `/check`, `/setup`, `/picture`, `/permissions`, `/notes`. The main agent is in the **Terminal** tab,
  with the workers in tiles beside it.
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
  this folder (1 to 600), `/budget 2` the most USD per task (see [Budget](#budget)); without
  a value they show what is set, `remove` clears it. Without `/limit`, the limits per kind of
  task hold (see the option table above). A task from MCP is held to both limits too while it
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
  it runs the project's own commit hooks and pushes nothing. **Not saved in Git** at the bottom does that for several tasks at once, one commit each; what you committed yourself does not count. Beside it stands the branch the commits go to. When the folder has a place on
  GitHub, **Send to GitHub** on a saved card shows the repo, the branch and every commit that would go, and sends exactly those after your press, with Git's own login: no tags, never by force. Newer commits there are taken in first; when they
  clash, your folder stays as it was. **Try it** runs the command that you wrote under *Try* in the folder settings, such as `npm run dev`, in a separate copy with the waiting changes, until you stop it. **Pick files** applies only the files you tick, with one box for all of them and one per folder; the card keeps the list of the others, **Apply the rest**
  takes them later, and it says that the check ran on all of them together. **Open diff**, or a file in the tree, opens the diff in the right
  panel, with syntax colors, one or two columns and collapsed unchanged lines (drawn by
  [@pierre/diffs](https://diffs.com), Apache-2.0; loaded only when a diff opens). While the panel shows them, the card is one line and the buttons are in the
  panel. Each folder has a write
  mode, switched with Ctrl+Shift+M or `/permissions`: *write automatically, you can undo* (default:
  an edit is applied when its scope is clean and the check passes), *write with approval*
  (changes wait for Apply) or *read only* (tasks for the writing roles are not sent; the box says so and has the way out).
  They need Git with a first commit. In a folder without them a line above the message box offers **Set up Git**: after your
  yes, Mandor makes the repository and a first commit of what is there. Files that look like secrets and installed packages
  stay out, a `.gitignore` is made only where there is none, and nothing is pushed.
  When a folder was moved or renamed, the same line has **Show where it is**: its conversation, team, settings and waiting
  changes go to the new place, and the files stay as they are. It asks once more when Git there knows none of the commits.
  `/check npm test` sets the folder's check command, which Mandor runs in the worktree without your API
  keys; `/setup npm ci` sets the command run before the agent writes. A folder with a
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

### Verify before applying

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
  in selection order. To retry with a revision, select the test first, then the new fix and
  enable the before/after comparison. Conflicts stop the check. No rehearsal changes patch
  states or applies anything. Inspect the output and use the existing Apply or Discard buttons.

Only use trusted `/setup`, `/check`, `/picture` and *Try* commands. They run in temporary worktrees
with the same limits as other checks. A worktree is not an OS sandbox. Verification logs and
reports are under `verification/` in the data folder; a review or revision records its input
task IDs and Git tree in `patch-input.json` in its own run folder.

## Roadmap

| Version | What |
| --- | --- |
| v0.2 | Rename to Mandor Dev (this change) and the Windows app: read-only tasks from the window, first-run CLI detection, teams with read-only roles, project folders, tray, unsigned NSIS setup |
| v0.3 | Safe writes: worktrees, path scope, accept or apply with undo, fan-out, write modes, diffs in the conversation, three-column window, approval cards, `mandor.json`, update notices |
| v0.4 | Main CLI inside Mandor: the team's main agent in the window, an embedded terminal for Claude Code and Codex (0.4.0), several terminals that outlive the app on Windows (unreleased), `mandor mcp` forwarding to the app on Windows (unreleased), notifications (unreleased) |
| 0.1.x | Patch-only development: worker catalog, routing, usage, budgets, scope, verification and review. |
| Later | Signed setup program, winget, auto-start, MCP Tasks and documentation. The CLI stays cross-platform. |

## Release binaries

[dist](https://github.com/axodotdev/cargo-dist) (`dist-workspace.toml`,
`.github/workflows/release.yml`) builds `mandor` for Linux (x86_64, arm64), macOS (Intel,
Apple silicon) and Windows (x86_64), plus a Windows MSI. The one-line installers live in
`install/` and download from the GitHub Release.

- Every pull request builds all five binaries and keeps them as workflow artifacts; no
  GitHub Release is made.
- Pushing a version tag (for example `v0.2.0`, matching the version in `Cargo.toml`) builds them again
  and publishes a GitHub Release with the archives, checksums and installers. The release
  notes come from the matching section of `CHANGELOG.md`.
- `install/install.sh` and `install/install.ps1` read the release from the GitHub API and
  download the `mandor-cli-<target>` archive. `gh release download <tag> -R
  kele-dev/mandor-dev` also works.
- The Windows desktop app is built by its own workflow, **App release**
  (`.github/workflows/app-release.yml`), on the same version tag. It builds the per-user
  NSIS setup program on a Windows runner, names it `mandor-dev_<version>_x64-setup.exe`,
  and adds it with a `.sha256` file to the GitHub Release that dist creates. dist keeps
  building the `mandor` command for every platform. The tag must match the version in
  `Cargo.toml`, or the app workflow stops.
- **Update notices.** When the repository has the secret `TAURI_SIGNING_PRIVATE_KEY`
  (plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has a password) and
  `plugins > updater > pubkey` in `app/src-tauri/tauri.conf.json` holds the matching public
  key, App release signs the setup program and adds `mandor-dev_<version>_x64-setup.exe.sig`
  and `latest.json` to the release. Installed copies read
  `releases/latest/download/latest.json`, and the updater accepts only a setup program
  signed with that key for exactly the version announced. Without the secret or the public
  key, the setup program is still added to the release, but the run fails so the missing
  update files are noticed; re-run it after adding the secret. Make the key pair once with
  `npx tauri signer generate -w <file>` (in `app/`); keep the
  private key and its password out of the repository.

## ToS policy

The policy table is compiled into the binary (`crates/mandor-core/src/policy.rs`) and only
changes with a release. Terms were last read on 2026-12-21. This is a reading of each
provider's public terms, not legal advice.

| CLI | API key | Subscription when Mandor starts it |
| --- | --- | --- |
| Claude Code | Yes, always `--bare` + `ANTHROPIC_API_KEY` | No. Use your subscription in your own interactive Claude Code session instead |
| Codex CLI | Yes (`CODEX_API_KEY`) | Opt-in, personal use, 1 task at a time |
| Antigravity CLI | No: its headless docs describe only its own login | Opt-in, personal use, 1 task at a time (the only mode); a helper can also work in a terminal for tasks that read |
| OpenCode | Yes, the key of the model's provider | No |
| omp | Yes, the key of the model's provider | No |

- The login mode is decided by Mandor, never guessed: `api_key` unless you pass
  `--auth subscription` or a catalog worker sets `auth = "subscription"`. A missing key is an
  error (`auth_missing`); Mandor never falls back to a subscription login.
- In subscription mode Mandor passes no key and the CLI uses its own saved login. Mandor
  cannot see which login that is, so the run is always treated as a subscription run.
- Subscription mode is refused when the table is more than 90 days old, and when `CI` or
  `GITHUB_ACTIONS` is set.
- A custom provider counts as API key mode. Its own terms are between you and that provider.
- Workers start from an empty environment. `CLAUDE_CODE_OAUTH_TOKEN`,
  `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_OAUTH_TOKEN` and other CLIs' keys are never passed on.
- A Claude Code worker reads only your own Claude Code settings, not the project's
  `.claude/settings.json`, which could send the key to another server.
- There is no flag or config to loosen any of this.

## Codex through `codex app-server` (opt-in)

With `MANDOR_CODEX_APP_SERVER=1` (or **Settings > Codex** in the window), Codex workers
run as `codex app-server`, a JSON-RPC session over stdio, instead of `codex exec --json`.
The same session is what steering a running worker and a clean interrupt will build on.
Helpers with a custom provider always run through `codex exec`, so they show no permission cards.

- **Tasks from the window** run with approval policy `on-request`: when Codex wants to go
  past its sandbox (a command that needs the network, a write outside the worktree), the
  task shows a card, *Needs permission to run a command* (or *to write a file*), with
  **Allow once**, **Allow for this task** and **Deny**. The task waits for your answer; the idle limit is held while it waits, the total
  limit is not. The sidebar marks the task *Needs permission*. A request still open when the turn
  ends is withdrawn.
- **Messages to a running task:** in the window, Ctrl+Enter adds your message to the agent's
  running turn (`turn/steer`), for example "use the existing table". Enter still sends a
  new task, which waits in the agent's queue. The conversation shows the message under the
  task as *added* (or *refused* with Codex's reason). Other workers cannot take one, and
  the window says so.
- **`mandor run` and `mandor mcp`** run with approval policy `never` when the task does not
  run in the app: nobody is there to answer, so Codex stays in the sandbox and asks for
  nothing; any request it still sends is declined. A task that `mandor mcp` forwards to the
  app asks for approval there, like a task from the window.

- API key mode: Mandor starts Codex with an empty, Mandor-owned `CODEX_HOME`
  (`isolated/codex` in the data folder) and `cli_auth_credentials_store="ephemeral"`, then
  logs in with `account/login/start` over stdin. The key lives only in that Codex process's
  memory: it is not in the environment, the command line, `auth.json`, or the run folder,
  and your own Codex login and config are never read or written.
- Subscription mode (opt-in, 1 task at a time, as above): no login call; Codex uses its own
  saved login in your `CODEX_HOME`, which Mandor never reads.
- Needs a Codex with `codex app-server`; the protocol was checked with Codex 0.180.0.

## Experimental adapters

Antigravity (`agy`), OpenCode and omp are in, but off by default: their interfaces were
read from docs and source code and have not run for real yet. Turn them on with
`MANDOR_EXPERIMENTAL=agy,opencode,omp` (or `all`) in the environment of `mandor mcp`, or
`--experimental` on `mandor run`.

| CLI | Command | How Mandor keeps it within the rules |
| --- | --- | --- |
| Antigravity | `agy --input-format stream-json --output-format stream-json --sandbox`, prompt as one stdin event | Runs only with `--auth subscription` (its own login, never read by Mandor), 1 at a time, off in CI. No `--dangerously-skip-permissions`; headless mode refuses actions your settings do not allow. In a terminal, `--settings` deny writing files, shell commands and MCP tools |
| OpenCode | `opencode run --format json --agent plan --model provider/model`, prompt on stdin | API key of the model's provider only (`anthropic`, `openai`, `google`, `openrouter`). `OPENCODE_DB=:memory:` and empty Mandor-owned config and XDG folders, so no saved login or login plugin is found. Never `--auto` |
| omp | `omp --mode rpc --no-session --no-ui --no-tools --tools read,grep,glob --approval-mode always-ask --model provider/model` | API key of the model's provider only. `PI_CODING_AGENT_DIR` and XDG folders point to empty Mandor-owned folders (omp keeps logins in agent.db there). Stdin stays open until omp's `prompt_result`. A custom provider is written to `models.yml` in a Mandor-owned folder, without the key |

## Process supervision

No process of a worker's tree outlives its task. On Unix the worker leads a new process
group; on Windows it runs in a Job Object that kills everything when it closes. A stop
sends SIGINT (Unix) or CTRL_BREAK (Windows) to the group first, then kills the whole tree
after the grace period. Prompts go on stdin, never in arguments, so user text never meets
the Windows `.cmd` argument rules (CVE-2024-24576).

On Windows the computer does not go to sleep on its own while a worker, setup command or check
runs. The screen may still turn off, and the computer may sleep while a worker waits for your
approval.

## Workspace

| Crate | Role |
| --- | --- |
| `mandor-core` | Task spec, events, result, error kinds and exit codes, ToS policy, prompt template. No IO. |
| `mandor-adapters` | One adapter per CLI (Claude Code, Codex, Antigravity, OpenCode, omp): build the command, decode the JSONL. No IO. |
| `mandor-proc` | Spawn, watch, time limits, stop the process tree. |
| `mandor-store` | `state.db`: task index, run log, token use. |
| `mandor-runner` | The flow of one task, shared by `mandor run`, the MCP server and the app, including worktrees, the accept check, apply and undo. |
| `mandor-mcp` | The MCP server (rmcp). |
| `mandor-term` | The terminal panel: Claude Code or Codex in a pseudo-terminal (ConPTY on Windows), in Mandor's own herdr-core session or in the app's process, with the session's environment. |
| `mandor-cli` | The `mandor` binary. |
| `mandor-testkit` | Test worker and fake CLIs. |
| `mandor-dev` (`app/src-tauri`) | The desktop app (`mandor-dev.exe`): Tauri 2 window, tray and the commands the window calls, and its helper `mandor-terminal.exe`, which starts the CLI inside a terminal. The window itself is Svelte 5 + TypeScript in `app/src`. |

None of the crates is published to crates.io (the name `mandor` there belongs to another
project); Mandor ships as release binaries.

The command needs Rust 1.89 or newer (rusqlite 0.44); the desktop app needs Rust 1.94
(tauri-plugin-dialog 2.9) and Node.js 22.12 or 24 or newer (Node 23 is not supported; Vite 8 and
rolldown need 22.12, and the window tests import TypeScript with
`--experimental-strip-types`).

### Building the desktop app

```sh
cd app
npm ci
npm run terminal-runtime                  # once, Windows x64: fetches herdr-core for the terminals
cargo build -p mandor-dev                 # the terminals' helper; `tauri dev` builds the app only
npm run tauri dev                         # window with live reload
npm run tauri build -- --bundles nsis -- --locked     # Windows: target/release/bundle/nsis/Mandor_<version>_x64-setup.exe
```

Without `terminal-runtime` and `cargo build` the app works too, but its terminals end with Mandor.
`terminal-runtime` checks the download against SHA-256 values in the script; `tauri build` runs
it by itself.

On Linux the app also needs the WebKitGTK packages that Tauri lists
(`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`).

## Testing

```sh
cargo test --workspace --exclude mandor-dev
```

CI runs format, clippy and tests on Windows and Linux, plus a Rust 1.89 MSRV check for the
CLI crates. On macOS, clippy and the tests run once a day and when the CI workflow is started
by hand, not on every push. The window checks run on Node 22.12.0 (the floor in `app/package.json`)
and Node 24, and the installers have their own offline tests on Linux and Windows. The
Windows app job pins Node 22.12.0 and a separate Windows job checks the app crate on Rust
1.94. The app job also runs clippy on the app and builds the NSIS setup program, which it
keeps as the `mandor-dev-windows-installer` workflow artifact for 14 days. Tests use
fake worker binaries, so they need no API key. On Windows, one test runs against the real
herdr-core in a session of its own, when `npm run terminal-runtime` has fetched it. The MCP
tests drive the server through an in-memory transport: Claude Code and Codex ask each other for
a review against the fakes. Decoder fixtures in `fixtures/` are mostly synthetic (built from the
official docs); see `fixtures/README.md`.

To test against the real CLIs, add the repository secrets `ANTHROPIC_API_KEY` and
`CODEX_API_KEY` and run the **Conformance (real CLIs)** workflow by hand. It spends a little
API credit per run.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Mandor also includes third-party Rust crates in its binaries and third-party npm packages
in the desktop window, under their own licenses (MIT, Apache-2.0, ISC, BSD-3-Clause and
others); their texts are in
[app/public/THIRD_PARTY_NOTICES.txt](app/public/THIRD_PARTY_NOTICES.txt), which `npm run
notices` in `app/` writes; CI runs `npm run notices:check` to catch drift. The layout of the window takes ideas from T3 Code
(github.com/pingdotgg/t3code, MIT); no code, name or artwork of it is used.

The Windows setup program also installs two unchanged programs of other projects for the
terminals: herdr-core (Apache-2.0) and Microsoft's ConPTY (MIT). Their license texts are in the
`licenses` folder of the installation.

Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed
as above, without any additional terms or conditions.
