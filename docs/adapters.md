# Codex app server and experimental adapters

Two parts of Mandor that are off until you turn them on.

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
- Subscription mode (opt-in, 1 task at a time, see [ToS policy](tos-policy.md)): no login call; Codex uses its own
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
