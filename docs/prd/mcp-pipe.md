# PRD: `mandor mcp` forwards tool calls to the running app (v0.4, part 1)

Branch: `feat/mcp-pipe`. Follow-up in its own branch: Windows notifications (not in this PRD).

## Goal

On Windows, when the Mandor app runs, tool calls made through `mandor mcp` run in the app: the
task shows live in the window, can be cancelled there, can ask for approval there, and follows
the folder's write mode. Without the app (or on macOS/Linux) `mandor mcp` works exactly as today.

## Non-goals

- `mandor run`, `mandor result`, `mandor cancel` stay in-process.
- No new MCP tools and no change to the existing tools' inputs or outputs.
- No Unix socket. No setting to turn forwarding off. No notifications.

## Design

- **Forwarding is per tool call, not per session.** `mandor mcp` keeps its own MCP session with
  the main CLI over stdio and, for each call, uses the app when it is reachable. Opening or
  quitting the app never breaks the main CLI's MCP session. (Rejected: a raw byte proxy, because
  quitting the app would kill the session.)
- **The app serves the same `MandorServer`** over the pipe, through a new `TaskHost` trait which
  lets the app supply its runner, apply the folder's rules and show the task.
- **Tasks in the app survive the client.** When `mandor mcp` disconnects, tasks it started in the
  app keep running. Tasks it ran itself are still cancelled, as today.

### Security rules (each needs a test)

- S1. `mandor mcp` never forwards when `runner.inside_worker()` is true (`MANDOR_DEPTH`), or when
  the host flag `CI` or `GITHUB_ACTIONS` is set. The app has neither variable, so forwarding
  would bypass the recursion guard and the no-subscription-in-CI rule.
- S2. The pipe name is random per app start: `\\.\pipe\mandor-` + 32 hex characters. The first
  instance is created with `first_pipe_instance(true)`, all with `reject_remote_clients(true)`.
- S3. The name and two independent 256-bit secrets are in `<data_dir>/app-pipe.json` (the user's
  own profile folder). Secrets come from `getrandom`, are never logged, and `Debug` redacts them.
- S4. Mutual authentication before any MCP byte: the client sends its secret first, the server
  checks it and only then answers with its own secret, which the client checks. Compare in
  constant time. A wrong or missing secret closes the connection without an answer.
- S5. A handshake line is at most 64 KiB and must arrive within 5 seconds, on both sides. At most
  32 connections are served at once; one more is closed at once without an answer, so that client
  runs its call locally.
- S6. The folder's write mode holds for MCP tasks in the app (see "Folder rules"), whatever path
  spelling the caller uses: `..`, letter case, `\\?\`, UNC (`\\localhost\c$\...`), junctions, a
  subfolder or a parent folder. When Mandor cannot tell which folder a path is, a write is refused.
- S7. As today, a model never supplies a shell command. `accept` and `setup` come only from the
  folder's own settings, typed by the user.
- S8. A task that writes is refused when the repository root git reports is not the task's folder
  or an ancestor of it (a repository can set `core.worktree` elsewhere, and then every file would
  count as in scope). This check goes in `mandor-runner` (`worktree::locate`), for every caller.

Accepted residual risk: another process of the same user can read the file and use the pipe. A
worker with a shell could do this too and so get past the recursion guard; it could equally unset
`MANDOR_DEPTH`. The same user swapping a junction between the check and the start is accepted too.

### Folder rules (`admit` and `may_apply` in the app)

Compare canonicalized paths without the `\\?\` prefix, component by component, case-insensitively
on Windows. Never compare string prefixes (`C:\a` is not a parent of `C:\ab`). A project whose own
path cannot be canonicalized is compared as stored.

- `owner(path)` = the project whose path equals `path` or is its nearest ancestor.
- `mode(cwd)` = the strictest of the owner's mode and the mode of every project strictly beneath
  `cwd`. Order: `ReadOnly` > `Approve` > `Auto`. No owner and nothing beneath: `Auto`.
- When `cwd` is strictly beneath an owner that has `accept` or `setup`, those commands belong to
  the project root and are not run, so `mode` is at least `Approve`.
- `cwd` equals the owner: `accept` and `setup` come from the project.

`admit`, for kinds that write (`edit`, `test`); read-only kinds are never restricted:

1. `cwd` cannot be canonicalized, or it is a UNC path without an owner: refused.
2. The canonical path is written back to `req.cwd` (this also makes `fanout_conflict` compare
   real folders). For read-only kinds too, when it can be canonicalized.
3. `ReadOnly`: refused. `Approve`: `apply` becomes `Manual`. `Auto`: `apply` as requested.

`may_apply(task_id)` decides from `runner.write_record(task_id)`, not from `state.db`. It is
refused, with or without `force`, unless all of these hold:

1. There is a record, and `cwd` = `repo_root` + `prefix` has mode `Auto`.
2. Every changed file (and the old path of a rename) has the same owner as `cwd`: `force` must
   not write into another project folder.
3. `held` is not `AcceptFailed` or `WorkerFailed`: the user decides about those.

`mandor_discard` is not restricted. Refusals are English tool errors (a model reads them):

- `this folder is read-only in Mandor (Baca saja); ask the user to change its write mode in the Mandor window`
- `the user decides about these changes in the Mandor window (Terapkan or Buang); do not apply them yourself`
- `Mandor cannot tell which folder this is; use its normal local path`
- `there are no changes of this task to apply` (no record)

The rules are pure functions of the config and canonical paths, so they are tested without Tauri.

## Interfaces

### `crates/mandor-mcp/src/host.rs`

```rust
/// Runs the tasks of a `MandorServer` and is told about them.
pub trait TaskHost: Send + Sync + 'static {
    fn runner(&self) -> Arc<Runner>;
    /// Checks a request and may tighten it. `Err` is shown to the caller.
    fn admit(&self, _req: &mut TaskRequest) -> Result<(), String> { Ok(()) }
    fn may_apply(&self, _task_id: &str) -> Result<(), String> { Ok(()) }
    /// Prepared and waiting for a slot. The host may call `task.live_input()` here.
    fn queued(&self, _task: &mut Task, _cancel: watch::Sender<bool>) {}
    /// Resolves when the queue is not paused.
    fn may_start(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> { Box::pin(std::future::ready(())) }
    fn running(&self, _task_id: &str) {}
    fn event(&self, _task_id: &str, _event: &AgentEvent) {}
    fn done(&self, _task_id: &str, _finished: &Finished) {}
    /// Apply or discard changed the task's record.
    fn changed(&self, _task_id: &str, _write: &WriteOutcome) {}
}
```

`MandorServer` holds `host: Arc<dyn TaskHost>` in place of `runner`, and `default_cwd` moves from
`State` to the server itself. Public API:

- `new(runner: Runner, default_cwd: PathBuf)`: unchanged signature and behaviour (private `LocalHost`).
- `with_host(host: Arc<dyn TaskHost>, default_cwd: PathBuf)`.
- `for_cwd(&self, cwd: PathBuf) -> Self`: same tasks and limits, another default folder.
- `owns(&self, task_id: &str) -> bool`.

Behaviour:

- `admit` runs for every request of a call before any task starts, so a fan-out with one refused
  task starts none, and `fanout_conflict` runs after it. `admit` and `may_apply` do file I/O:
  call them in `spawn_blocking`.
- `start` takes `host.runner()` once and uses it for both `prepare` and `execute_observed` (the
  app replaces its runner when settings change).
- Waiting for a slot stays cancellable. Take the permits, then await `may_start`; while the queue
  is paused, no task starts, including one that was already waiting for a permit.
- A task with a `prep_error` still goes through `queued`, `running`, `done`.
- `host.done` is called exactly once per `queued`, before the server's own `done` channel is set.
  A drop guard does both when the task's future panics, with a failed result, so no task stays
  "running" for ever.
- No hook is called while the server holds one of its locks.
- The app lives long: before inserting a task, when the map holds 256 or more, drop the finished
  ones (their results stay on disk).

### `crates/mandor-mcp/src/pipe.rs`

```rust
pub const PIPE_FILE: &str = "app-pipe.json";
pub const PIPE_SCHEMA: &str = "mandor.pipe/v1";

pub struct Descriptor { schema, pipe, client_secret, server_secret: String, pid: u32 } // serde
impl Descriptor {
    pub fn generate() -> io::Result<Self>;
    pub fn write(&self, data_dir: &Path) -> io::Result<()>;       // temp file + rename
    pub fn read(data_dir: &Path) -> Option<Self>;                 // None: missing, broken, other schema
    pub fn remove(&self, data_dir: &Path);                        // only if the file is still ours (same pipe)
}
// Handshake, one JSON line each way, generic so tests use tokio::io::duplex:
// client -> {"schema":"mandor.pipe/v1","secret":"<client>","cwd":"C:\\repo"}
// server -> {"schema":"mandor.pipe/v1","secret":"<server>"}
pub async fn accept_hello<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, d: &Descriptor) -> io::Result<PathBuf>;
pub async fn send_hello<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, d: &Descriptor, cwd: &Path) -> io::Result<()>;

#[cfg(windows)] pub async fn connect(data_dir: &Path, cwd: &Path) -> io::Result<NamedPipeClient>; // incl. send_hello
#[cfg(windows)] pub struct Listener;                                                              // Debug without secrets
#[cfg(windows)] pub fn bind(d: Descriptor) -> io::Result<Listener>;   // makes the first instance; needs a Tokio runtime
#[cfg(windows)] pub async fn serve(listener: Listener, server: MandorServer);                     // accept loop, never returns
```

- Read the line byte by byte so no MCP byte after it is swallowed.
- `accept_hello` refuses a `cwd` that is not absolute or not a folder.
- `connect` retries `ERROR_PIPE_BUSY` (231) every 50 ms for at most 2 seconds.
- `serve`: create the next pipe instance before handing off the connected one, so there is always
  one listening. An error on one connection never ends the loop. Each connection is a task:
  `accept_hello`, then `server.for_cwd(cwd).serve(stream)`, then `waiting()`.

### `crates/mandor-mcp/src/forward.rs`

`ForwardServer` implements `ServerHandler`: `get_info`, `list_tools` and `get_tool` come from the
local `MandorServer`; `call_tool` decides:

1. The arguments have a `task_id` that `local.owns()`: run locally.
2. Reuse the open app connection, or connect when there is none or it is closed. "Closed" is
   `peer().is_transport_closed()`; `RunningService::is_closed()` stays false after the app dies.
   Failing to connect: run locally. Connect anew for each call without a connection (the file is
   missing or the pipe does not exist, so this is fast). One limit of 5 seconds covers connecting,
   the hello and MCP `initialize` together. Connecting is single-flight; no lock is held during
   the call itself, so calls run in parallel.
3. Forward. `ServiceError::McpError(e)` returns `Err(e)`. Only `TransportClosed` and
   `TransportSend` drop the connection; any other `ServiceError` becomes a tool error and keeps
   it, so parallel calls live on. After a dropped connection:
   `mandor_workers`, `mandor_result`, `mandor_cancel` run locally;
   `mandor_delegate`, `mandor_fanout`, `mandor_apply`, `mandor_discard` return a tool error and are
   **never run again**, because the app may already have started them:
   `the Mandor app closed during this call, so it may or may not have taken effect; ask the user before trying again`.

The connector is injected (a boxed async closure returning a boxed stream) so tests use duplex.
`serve_stdio(runner)` keeps its signature and picks `ForwardServer` on Windows when S1 allows it
and there is a data folder; otherwise it serves `MandorServer` directly. It still ends with
`local.shutdown()`. Forwarding and falling back are logged with `tracing::debug!`, never stdout.

### App

- `rules.rs` (new): the folder rules. `folder_rules(projects: &[Project], cwd: &Path) -> FolderRules { project: Option<String>, mode: WriteMode, accept: Option<String>, setup: Option<String> }`,
  `admit(projects, &mut TaskRequest) -> Result<FolderRules, String>` and
  `may_apply(projects, Option<&WriteOutcome>) -> Result<(), String>`. No Tauri types.
- Locks: clone the project list, drop the config guard, then canonicalize. Never emit an event,
  update the tray or call a hook while the config or live lock is held (the tray waits for the
  main thread, and the window-close handler takes the config lock there).
- `engine.rs`: `TaskInfo` gets `origin: &'static str` (`"app"` or `"mcp"`). Extract from `submit`
  the shared steps `begin`, `mark_running`, `step`, `finish`, and `wait_unpaused`, and use them in
  both paths so counts, the tray, cancel, approvals and quitting cover MCP tasks. `submit` keeps
  its behaviour.
- `mcp.rs` (new): `AppHost { app: AppHandle, engine: Arc<Engine> }` implements `TaskHost`.
  `queued` calls `live_input()` and `begin`. `TaskInfo` for MCP: `team_id: ""`, `agent` = the
  CLI's id, `project` = the owner's path as stored in the config, else the `cwd`. `changed` emits
  `mandor://change` with `{ task_id, write }`. `start(app)`, called in `setup`, runs `bind`
  inside `tauri::async_runtime::block_on`, then writes the descriptor, then spawns `serve`; when
  a step fails the app runs on without the pipe and `app_info.warnings` gets one Indonesian line
  (known before the window reads it).
- Quitting: `quit_after_cancel` first sets a closing flag, on which `admit` refuses every task,
  and removes the descriptor; then it cancels and waits as today. `RunEvent::Exit` removes the
  descriptor too.
- Window: `TaskInfo.origin` in `api.ts`. In `store.svelte.ts`, `init` registers its listeners
  before it reads `liveTasks`, so no task is missed. `onTask` adds a conversation entry for an
  `origin === "mcp"` task when its folder is in the list and the folder has no entry with that id
  (not when `tasks[id]` is missing: `onStep` may have made it), with the same `MAX_ENTRIES`, and
  `mandor://change` updates `changes`. `Entry` gets an optional `origin`; the
  task block and sidebar show `<agent> lewat MCP` instead of `@<agent>` for those.

## Tasks

| # | Task | Files | Verify |
| --- | --- | --- | --- |
| 1 | `TaskHost`, `MandorServer` on top of it | `mandor-mcp/src/{host,lib}.rs` | `cargo test -p mandor-testkit --test mcp --locked` and clippy on `mandor-mcp` |
| 2 | Descriptor, handshake, Windows pipe | `mandor-mcp/{Cargo.toml,src/pipe.rs,src/lib.rs}`, root `Cargo.toml`, `Cargo.lock` | `cargo test -p mandor-mcp` |
| 3 | `ForwardServer`, `serve_stdio` | `mandor-mcp/src/{forward,lib}.rs`, `mandor-mcp/Cargo.toml` | `cargo test -p mandor-mcp -p mandor-cli` |
| 4a | S8 in the runner, with a test | `mandor-runner/src/worktree.rs` | `cargo test -p mandor-runner -p mandor-testkit` |
| 4b | Folder rules, pure, with tests | `app/src-tauri/src/{rules,lib,config}.rs` | `cargo test -p mandor-dev` |
| 4c | Engine steps, no behaviour change | `app/src-tauri/src/engine.rs` | clippy and tests on `mandor-dev` |
| 4d | `AppHost`, start, stop, closing flag | `app/src-tauri/{Cargo.toml,src/{mcp,lib,commands}.rs}` | clippy and tests on `mandor-dev` |
| 5 | Window | `app/src/lib/{api.ts,store.svelte.ts,TaskBlock.svelte,Sidebar.svelte,WorkersPanel.svelte}` | `npm run check`, `npm run build` |
| 6 | End-to-end tests | `mandor-testkit/tests/pipe.rs`, `mandor-cli/tests/mcp_stdio.rs` | the tests |
| 7 | README (roadmap, "What the app does", MCP section, status), CHANGELOG `Unreleased` | 2 files | read |

## Acceptance tests (fixed here; an executor may not weaken them)

- A1. All existing tests in `mandor-testkit/tests/mcp.rs` and `mandor-cli/tests/mcp_stdio.rs` pass unchanged.
- A2. Handshake over duplex: right secrets pass and return the `cwd`; a wrong client secret gets
  no answer bytes; a wrong server secret fails the client; a line over 64 KiB fails; a silent peer
  fails after the time limit (paused tokio time); bytes sent right after the hello are still readable.
- A3. `Descriptor`: write then read is equal; other schema or broken JSON reads as `None`; `remove`
  leaves a newer app's file; `Debug` output holds neither secret.
- A4. Forwarding over duplex: a delegate runs on the app's host, not locally; a connector that
  fails runs locally; after the app closes, the next call runs locally and the session lives.
- A5. The app dying during `mandor_delegate` returns the tool error and starts no local task.
- A6. A `task_id` owned locally is answered locally while the app is reachable.
- A7. (Windows, in `mandor-cli/tests`) With `serve` running on a real pipe in a temp data folder
  and a `TaskHost` that records calls, `mandor mcp` as a real process forwards `mandor_delegate`
  to it. The task needs no worker binary (an empty PATH: it ends with an error, and the host saw
  it). The child runs with `CI`, `GITHUB_ACTIONS` and `MANDOR_DEPTH` removed, because GitHub sets
  `CI`. With `MANDOR_DEPTH=1`, and separately with `CI=1`, the same setup does not reach the host.
- A8. `folder_rules`: exact folder, subfolder, parent of a read-only folder, `C:\a` against
  `C:\ab`, letter case, `..`, `\\?\`, a junction, unknown folder, subfolder of a folder with
  `accept`. `admit`: each row of the mode table; a UNC path without an owner and a missing folder
  are refused for `edit` and allowed for `review`; `accept` and `setup` come from the project.
- A9. `TaskHost::admit` refusing one fan-out task starts none. `may_apply` refusing leaves the
  changes pending.
- A10. `may_apply`: a file in another project folder is refused even with `force`; `AcceptFailed`,
  `WorkerFailed`, no record, `Approve` and `ReadOnly` are refused; `OutOfScope` in the same `Auto`
  folder passes (the runner still asks for `force`).
- A11. An idle connection whose app has died: the next `mandor_delegate` runs locally and does not
  return "may or may not have taken effect".
- A12. A task started over a connection keeps running and ends normally after the client leaves.
- A13. A host whose `may_start` is not ready keeps every task queued, including one that waited
  for a permit; cancelling it there works. A panicking host hook still ends the task and frees
  its slot.
- A14. S8: a repository with `core.worktree` pointing elsewhere is refused for `edit`.
- A15. (Windows) A second `bind` on the same pipe name fails. Connection 33 is closed and its
  client runs the call locally.

## Assumptions

- `getrandom` 0.4 is already in `Cargo.lock`; it becomes a direct dependency. `rmcp` gets the
  `client` feature and `tokio` gets `net` (Windows only) and `io-util` in `mandor-mcp`.
  `mandor-mcp` tests need tokio `test-util`.
- A forwarded task uses the app's environment: its API keys (environment or Credential Manager),
  experimental adapters and Codex transport, not those of the process that started `mandor mcp`.
  The README says so.
- MSRV of the CLI crates stays 1.89. `unsafe_code` stays denied; none is needed.
- A schema bump (`mandor.pipe/v2`) is how a future change of tool inputs avoids mixing an old
  command with a new app; an unknown schema falls back to running locally.
