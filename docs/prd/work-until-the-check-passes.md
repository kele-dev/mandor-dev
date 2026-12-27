# PRD: work until the check passes (IC-095)

The user sets how many rounds a task may take in a folder. When the folder's own check fails after a round, the same
worker goes on with its changes until the check passes, the rounds are used up, or nothing gets better any more.

Today only a worker that `auto` chose runs again. A helper the user named in the team stops at the first failed check.

Reviewed on 2026-12-27; the findings are worked in below.

## Goal

- `/rounds 8` in a folder, and a task of a named helper goes on by itself until `/check` passes.
- The judge is Mandor's own run of the check command, never the word of the worker.
- It cannot run away: rounds, time limit, budget and "no progress" each end it, and the task says which one did.

## Non-goals

- No rounds for a worker that `auto` chose: it has the ladder. `mandor run --rounds` without a named CLI is refused.
- No judge that is a model. No rounds for read-only tasks or for a folder without a check.
- No rounds for revisions and blind verification (`patches`), and none through MCP or `mandor.json`: only the user in the
  window, or `mandor run --rounds`, can turn it on.
- No change for a folder without the setting: every new path tests `rounds.is_some()`.
- No new column in `state.db`, no new field in `TaskRequest` or `result.json`.

## Rules

`rounds` is 2 to 20 and is the most runs of the task. The catalog's `max_runs` does not apply.

After a run that ended with `accept_failed` or `accept_broken` the same worker runs again and its changes stay.
`accept_broken` (the check was red before the task) goes on too: repairing a red check is the main use. Every other error
ends the task, `out_of_scope` included. These also end it, tested in this order, each with a warning:

1. Three runs in a row without progress: "3 runs in a row made no progress; no other run was started".
2. The limit of runs (existing text).
3. The time limit. With rounds it covers the whole task from the start of its first run, **checks included**, so 20
   rounds with a slow check cannot take hours more than the user allowed. The orphan rule of `time_left` stays.
4. The budget (existing rules). An unknown cost ends the task after that run. A subscription login costs 0, so a budget
   does not limit it: only rounds and time do. `/rounds` says so.

A missing tree ends the task with the existing warning of `hand_over`. A cancel between runs ends it as today.

### No progress

A run made no progress when one of these holds, compared with **any** earlier run of the task:

- its file tree is the same, or the first run changed no file;
- its check output is the same. For the first run it is compared with the output of the untouched copy
  (`accept-base.log`), when that exists.

The full logs are compared (`accept.log` and `accept.stderr.log`), never `output_tail`, which keeps 30 lines only: with 100
lint errors, repairing 40 of them leaves the same tail. Before the comparison these are taken out, and the lines are
sorted, because parallel tests print in another order each time: durations (`1.23s`, `45 ms`, `1m 02s`), clock times
(`10:11:12`), thread ids (`ThreadId(12)`), and line and column numbers after a file name (`file.rs:120:5`). Other numbers
stay: "3 failed" to "2 failed" is progress. An output that is empty after that is not compared; only the tree decides.
Only a hash is kept for each run. A log over 4 MB is not compared either.

### Later rounds are not like the first one

- The lock of a subscription login is free while the check runs, so another helper can take it. In a later round a busy
  lock is tried again every second until a cancel or the end of the round's time; the wait counts as time of the task.
  This cannot deadlock: the write gate is taken before the lock.
- Approvals and added messages work in round 1 only, as with the ladder today. README says so.
- Ask-before-paid asks for every round. No answer ends the task as `spending_denied`, as today.

## T1. Rules (`crates/mandor-core/src/ladder.rs`, `src/result.rs`)

```rust
pub const ROUNDS: RangeInclusive<u8> = 2..=20;
pub const MAX_STALLS: u32 = 3;
/// Whether a named worker with rounds may go on after this error.
pub fn another_round(error: ErrorKind) -> bool; // exhaustive match, like `next_step`
/// The check's output reduced to what two runs can be compared by; `None` when nothing is left.
pub fn comparable(output: &str) -> Option<String>;
```

No regex dependency: words are looked at one by one. Unit tests, one for each: every `ErrorKind`; each kind of time and
number above in lines as cargo, vitest and pytest print them; another order of lines is equal; another count is not; `v2s`
and `10 sets` stay; an empty output is `None`. The comment on `Attempt.worker` says that a named worker has its CLI's name.

Verify: `cargo test -p mandor-core ladder`.

## T2. Runner (`crates/mandor-runner/src/lib.rs`, `src/ladder.rs`, `src/safe.rs`, `crates/mandor-testkit/tests/e2e.rs`)

- `Task` gets `rounds: Option<u8>` and `pub fn work_until_check_passes(&mut self, rounds: u8)`, called after
  `use_patches`. It sets a `prep_error` (`Usage`) when the task is read-only, has no accept command, has patches, has a
  route, or `rounds` is out of range. An existing `prep_error` stays.
- `Ladder` keeps the trees and output hashes of the runs, the stalls in a row and the start of the first run.
- `follow_up`: a task with a route goes the way it goes today. A task without one goes on only when `rounds` is set and
  `another_round` is true; the only step is `Again`. `pinned` and custom providers do not matter there, since the worker
  never changes.
- `hand_over` and `report` take the worker's name and tier: from the route, or the CLI's name and tier 0. `task.route`
  stays `None`, so `result.json` never says that `auto` chose the worker.
- With rounds the task row is not written again (`next_worker` is skipped): the worker is the same, and the row holds
  `<provider>/<model>`, which the bare model name would destroy. The `NextRun` event gets `spec.model_label()`.
- The lock rule above, in `run_worker`.

E2e tests (fake CLI with a `runs` list), names starting with `rounds_`:

1. A named worker fails the check twice and passes on the third run: ok, three attempts, changes applied once.
2. `rounds` 8, the same files each time: ends after 3 stalls with the warning.
3. Another failure each time: ends at `rounds` with the warning about the limit of runs.
4. A budget used up after the second run ends it; an unknown cost ends it after the first.
5. Another error (`worker_exit`) ends it.
6. The check was red before the task and the worker repairs it in round 2: ok.
7. The lock is held by another process during the check: the round starts after it is free.
8. Two rounds on a custom provider leave one `worker_history` row under `<provider>/<model>`.
9. A cancel during the check of round 2 starts nothing and leaves no worktree.

Without rounds: `ladder_never_replaces_a_named_worker` exists.

Verify: `cargo test -p mandor-testkit --test e2e rounds_ -j 2`, then the same with `ladder`.

## T3. CLI (`crates/mandor-cli/src/lib.rs`, `src/run.rs`, `crates/mandor-testkit/tests/e2e.rs`)

`mandor run --rounds N`. Refused with a clear message for `auto`, a read-only kind, and without `--accept`. One e2e test
for a run with it, one for each refusal.

Verify: `cargo test -p mandor-testkit --test e2e rounds_cli -j 2`.

## T4. App backend (`app/src-tauri/src/{config,commands,engine,rules,mcp,indonesian}.rs`)

- `Project.rounds: Option<u8>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`, set through
  `set_project_limits` (one more argument, same style, both languages). The `Project` literals in `rules.rs` and `mcp.rs`
  and the caller in `indonesian.rs` follow.
- Only tasks started from the window use it, only when they write, the folder has a check, and the task is no
  verification. Requests over MCP ignore it.
- `take_next_run` clears the provider's name only when the worker changes.

Tests: an old config loads; 1 and 21 are refused; a window task gets the rounds and an MCP task does not.

Verify: `cargo test -p mandor-dev -j 2 rounds`.

## T5. Window (`Conversation.svelte`, command names, `api.ts`, `store.svelte.ts`)

`/rounds <number>` (`/putaran` in Indonesian) beside `/limit` and `/budget`, with show, set and remove. Setting it without
a check says that it needs `/check` first. The answer says that each round is a full run, that the time limit covers all
of them, and that a budget does not limit a subscription login. The attempts already show in the task.

Verify: `npm run check` and `npm test` in `app/`, then the real window.

## T6. Texts

README (ladder section, `/` commands, `mandor run` options), CHANGELOG, a BACKLOG row IC-095.

## Risks

- **Cost.** Each round is a full run. The setting is off by default and per folder.
- **A worker that weakens the check** (deletes a test) makes it pass. The changed files show in the diff as today; the
  scope is the guard. README says so.
- **Provider terms.** A round is part of a task the user started, on the same login and under the same lock as today.
