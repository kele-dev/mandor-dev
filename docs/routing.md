# Workers, retries and budgets

How Mandor picks a worker, what happens when a run fails, and how to limit what a task costs.

## Worker catalog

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
[ToS policy](tos-policy.md) allows it. An `auth = "subscription"` line in the file is the opt-in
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

## When a run does not pass

Only a task that `auto` routed tries again by itself. A named worker (`--cli codex`) gets one
run, as before. After a failed run, the next one depends on the error:

- `accept_failed` or `out_of_scope`: the same worker once more. If that fails too, the next
  worker is one tier higher.
- `accept_broken`: the folder's own check failed, and it fails without the worker's changes
  too. The same worker gets one more run, to repair it. Then the task ends: no stronger worker
  is tried, and the failure does not count against the worker in the router's history.
- `worker_error`, `worker_exit`, `empty_output`, `worker_asks`, `worker_blocked` or
  `timeout_idle`: the next worker is one tier higher.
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

## Work until the check passes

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

## Spending Guard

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

## Budget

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
