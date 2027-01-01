# Use it from your main CLI (MCP)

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

With `auto`, a task can run more than once (see [When a run does not pass](routing.md#when-a-run-does-not-pass)).
The result lists every run in `attempts`, so the main CLI should not send the same task again at
once.

At most 4 tasks run at once per server, 2 per CLI with an API key and 1 per CLI with a
subscription; the rest wait as `queued`. The worker's summary comes back fenced and marked
as data, because a worker can read files or pages that contain prompt injection. When the
server is started from inside a worker (`MANDOR_DEPTH` set), it refuses to delegate.

Tasks from MCP never get an `accept` command from the model, so a model never picks a shell
command for Mandor to run; give checks with `mandor run --accept`, or in the app, where the
folder's own settings supply them (see [Forwarding to the app](#forwarding-to-the-app-windows)). Undo is yours too (`mandor undo` or the app),
never a tool.

## Tasks (SEP-2663)

A main CLI that declares the `io.modelcontextprotocol/tasks` extension gets a task from
`mandor_delegate`, `mandor_reply` and `mandor_fanout` instead of a waiting tool result. The
call returns `resultType: "task"` at once and `wait_secs` does not apply; poll `tasks/get`
for the status. When the task is `completed`, its result carries the same text and JSON the
tool returns without the extension (a fan-out returns `{"tasks": [...]}`). `tasks/cancel`
asks the app to stop the tasks of that call through `mandor_cancel`. The suggested poll
interval is 500 ms.

A task is retained for a week and an hour: longer than the longest Mandor task (one week),
so a running task is never dropped early. `mandor_result`, `mandor_cancel` and the other
tools are unchanged and take the task ids from the result. Without the extension the tools
behave as before.

## Forwarding to the app (Windows)

On Windows, while the Mandor app runs, `mandor mcp` forwards each tool call to the app over a
local named pipe. The choice is made per call: with the app reachable the task runs in the
app, otherwise in `mandor mcp` as before. Opening or closing the app does not end the main
CLI's MCP session. There is no setup and no setting.

- A forwarded task shows live in the window as `<cli> from the main agent` when its folder is in the
  app's folder list; from another folder it stands at the bottom of the sidebar, where it can be stopped. Codex
  through the app server can ask for approval there (see
  [Codex through `codex app-server`](adapters.md#codex-through-codex-app-server-opt-in)). It keeps running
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
