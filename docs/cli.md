# The mandor command

Running tasks from a terminal, every flag, and the exit codes.

## What it does now

`mandor run` runs one task on a worker CLI, supervises the process tree, and returns a
normalized result. Read-only tasks (explore, review, research) run in your folder; tasks
that write (edit, test) run in a git worktree first (see [Safe writes](safe-writes.md)). `mandor mcp` offers the same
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
| `--cli` | `auto` | `auto` picks the cheapest ready worker of the [catalog](routing.md#worker-catalog); `claude` or `codex` (`agy`, `opencode`, `omp` are experimental) |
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
| `--budget` | none | USD this task may cost, for `auto` and named workers (see [Budget](routing.md#budget)) |
| `--spending` | `automatic` | `subscription-only`, `ask-before-paid`, `known-cost-only` or `automatic` (see [Spending Guard](routing.md#spending-guard)) |

The goal can also come from stdin (`echo "..." | mandor run --cli codex`).

## Other commands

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

## Exit codes

| Code | Meaning | `error.kind` |
| --- | --- | --- |
| 0 | Done | |
| 1 | The worker ran but failed, or its changes were held | `worker_error`, `worker_exit`, `empty_output`, `worker_asks`, `worker_blocked`, `accept_failed`, `accept_broken`, `out_of_scope`, `setup_failed`, `budget_exceeded` |
| 2 | Bad flags, input or config | `usage`, `config` |
| 3 | Refused by a Mandor rule | `tos_denied`, `subscription_busy`, `recursion`, `spending_denied` |
| 4 | Worker not available | `cli_not_found`, `auth_missing`, `spawn_failed`, `adapter_disabled`, `no_worker`, `limit_reached` |
| 5 | Mandor internal error | `io`, `internal`, `orphaned` |
| 124 | Time limit | `timeout_total`, `timeout_idle` |
| 130 | Ctrl+C | `cancelled` |

With `--json`, `result.json` is printed even on failure (except flag errors from the parser).
When `auto` cannot choose a worker (`no_worker`, `config`, `recursion`, or `--model` or `--auth`
with `auto`), no `result.json` is printed, because no task was made.
