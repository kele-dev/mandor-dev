# The orphan sweep stops only Mandor's own workers

## Problem

`Runner::sweep_orphans` (`crates/mandor-runner/src/lib.rs`) runs at every start of Mandor. For a task whose owner died, or
that ran 12 hours past its limit, it calls `mandor_proc::kill_tree` with the worker's process id from `state.db`. The worker is
often gone by then, and the system gives its id to a new process. Then Mandor stops a program of the user, with its children
(`taskkill /T /F` on Windows, `SIGKILL` to the group on Unix). On Windows this is the normal case after a crash: the Job Object
has already ended the worker together with its owner, and process ids come back quickly there.

No release has this sweep yet (v0.1.0 to v0.4.0 store no worker id), so no user has met the fault.

## Goal

The sweep stops a process only when it is the worker that the task started.

Not a goal: the same check for the id of the *owner* (a reused id only delays the mark, see `ORPHAN_GRACE_SECS`), a new way to
stop processes, any change of what counts as an orphan.

## Decisions

- **D1. A process is named by its id and its start time.** The system never gives the same pair twice (after a restart of a
  Linux computer the count begins again; id and count would both have to match). Other ways are weaker: the program name or the
  environment does not tell two workers apart, and comparing the clock with `updated_at` fails when the clock is set.
- **D2. `mandor_proc::process_started(pid) -> Option<i64>`** returns the start time as the system counts it, never converted, so
  that the same process always gives the same number:
  - Windows: `GetProcessTimes`, creation time as 64-bit `FILETIME` (`OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION`, the
    handle closed, as in `process_alive`).
  - Linux: field 22 of `/proc/<pid>/stat`. The program name in field 2 may hold spaces, parentheses and bytes that are not UTF-8:
    read bytes, convert lossily, take the text after the *last* `)`, then the 20th field (`nth(19)`).
  - macOS: `libc::proc_pidinfo(pid, PROC_PIDTBSDINFO, 1, …)`; `pbi_start_tvsec * 1_000_000 + pbi_start_tvusec`. The third
    argument 1 also finds a process that has ended and was not waited for, as Linux does. A result shorter than the structure is
    `None`.
  - Everything else: `None`.
- **D3. `mandor_proc::kill_left_worker(pid, started: Option<i64>) -> bool`** decides and stops:
  `started.is_some() && process_started(pid) == started && kill_tree(pid)`.
  Without a recorded start time (it could not be read, or a development build wrote the row) nothing is stopped: leaving a
  worker is the smaller harm.
- **D4. The number is kept in a new column `tasks.worker_started INTEGER`**, added by the mechanism that already added
  `worker_pid` (`TASK_ADDED_COLUMNS` in `crates/mandor-store/src/lib.rs`); `MIGRATION_1` and the schema version stay as they are.
  Released versions name their columns, so they keep working on the file.
- **D5.** `Store::set_worker_pid(&self, task_id, worker_pid: Option<u32>, started: Option<i64>)` writes both columns in one
  statement. `Orphan` gets `worker_started: Option<i64>`. The two statements that set `worker_pid = NULL` stay: the start time
  means nothing without the id.

## Task

Files: `crates/mandor-proc/src/lib.rs`, `crates/mandor-store/src/lib.rs`, `crates/mandor-runner/src/lib.rs`, `CHANGELOG.md`.

1. `mandor-proc`: `process_started` (`cfg` variants, next to `process_alive`) and `kill_left_worker` (next to `kill_tree`), each
   with a doc comment that says why. No new dependency; the features of `windows-sys` already cover the calls.
2. `mandor-store`: D4 and D5; the sweep's `SELECT`, `ActiveRow` and `Orphan` carry the number.
3. `mandor-runner`: the `started` closure passes `mandor_proc::process_started(pid)`; the call after the run passes `None, None`;
   `sweep_orphans` calls `kill_left_worker(pid, orphan.worker_started)`.
4. `CHANGELOG.md`, "Unreleased" → "Fixed", the existing sentence "Orphaned worker trees and worktrees left by a crash are cleaned
   up." gets: *A process is stopped only when it is still that worker, not when another program has its old id.*

## Tests

- `mandor-runner`, one test on all systems, `the_sweep_stops_the_worker_it_recorded_and_no_other_process`: a real child (`ping -n 30
  127.0.0.1` on Windows, `sleep 30` in its own process group on Unix); for each recorded start time `None`, `Some(real - 1)`,
  `Some(real)` a running task with a dead owner and the child's id, inserted after `Runner::new` (which sweeps too); after
  `sweep_orphans` every task is marked failed, and the child still runs after the first two and has ended after the third
  (`wait`).
- `mandor-proc`, Unix only, `a_group_without_its_leader_is_left_alone`: `sh -c 'sleep 30 &'` in its own group; the start time is
  read before the leader is waited for; then `kill_left_worker(pid, started)` is `false`, and `kill_tree(pid)` is `true`, which
  proves that the group was still there and ends it.
- `mandor-store`: `orphans_are_marked` also checks `worker_started`; `old_file_gets_the_run_columns_once_and_v0_4_inserts_still_work`
  also checks that `missing_task_columns` is empty after the first open.

## Acceptance

1. `cargo fmt --all --check`, `cargo clippy --workspace --exclude mandor-dev --all-targets --locked -- -D warnings`, the tests of the
   three crates and of `mandor-testkit` pass on Windows and Linux; clippy for `mandor-proc` passes for `x86_64-apple-darwin`. The
   tests themselves run on macOS only in CI.
2. With the old call (`kill_tree(pid)`) the new runner test fails.

## Risks

- On Unix, children of a worker that has itself ended are not stopped any more: nothing proves that the group is still the
  worker's.
- Between the check and the stop the id could still change hands; the time is a few milliseconds.
