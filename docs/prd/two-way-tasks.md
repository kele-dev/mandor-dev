# Two-way tasks

The owner on 2026-12-28: agents must not guess, so a task must be specific; and of the three ideas (a plan file only for
large work, going on in the same session, an agent that can ask) use one, the strongest.

## Goal

`@main` sends a complete task. An agent that misses a decision ends with a question instead of guessing. `@main` answers with
`mandor_reply`, and the agent goes on in the same session with its earlier work. Fixes after a review go the same way.

## Not in this version

- Going on in the same session with another CLI than Codex. `mandor_reply` works for them with a new session that gets the
  earlier answer and the waiting changes.
- Replies from the Conversation tab. Free chat between agents (D-D1 of `workers-in-terminals.md` stays).
- A worker that waits while it runs: the question ends the turn, as today.

## Facts (real Codex 0.180.0, 2026-12-28)

- `codex exec resume <id>` works in the folder of the OLD session, whatever the current directory is. With `-C <dir>` before
  `resume` it works in `<dir>`.
- App server: `thread/resume` with `threadId`, `cwd`, `sandbox`, `approvalPolicy` works in `cwd`; a write to the old folder
  is refused. A thread started with `ephemeral: true` cannot be resumed.
- `codex exec` WITHOUT `-c approval_policy='never'` can leave its sandbox: a command that is refused is run again "with
  elevated permission", in a new session too. With `approval_policy='never'` the write outside is refused, new and resumed.
- `codex resume` (the interactive one) takes `-C`, `--sandbox` and `--ask-for-approval`.
- A resumed session reports the token totals of the whole session, in `exec` and in the app server. After
  `thread/resume` the app server repeats the old total with the old turn id; `excludeTurns: true` leaves out the turns.
- `input-messages` of `notify` holds every user message of the session.

## Design

A reply is a new task: own id, private copy, scope, check, diff, undo and write mode. Nothing of a gate is skipped. Two
things differ from any other task: it resumes the Codex session of the task it replies to, and when that task's changes still
wait, they are staged in the new copy first (the mechanism of `PatchInputs`). The new patch then holds both, so the old one
is discarded.

The new changes wait for the user when the old ones were settled during the run, or when the check of the earlier task
does not run for the reply (a saved command is never run). A reply to waiting changes with files outside the scope is
refused. Usage of a resumed run: the steps of its own turn in the app server, unknown in `exec`. For the length limit of
a terminal the earlier prompts of the session count too (`earlier-prompts.txt`).

## Tasks

### Batch A

**A1 (separate commit, security).** `crates/mandor-adapters/src/codex.rs`, `build`: always add `-c approval_policy='never'`.
Test: present for a read-only and for a write kind.

**A2 `mandor-core`.** `TaskSpec.resume: Option<String>` (`serde(default, skip_serializing_if)`): the session of the CLI that
this task goes on in. `validate`: 1 to 64 characters, ASCII letters, digits and `-`, not starting with `-`; else a usage
error (it goes on a command line). `prompt::render`:
- `spec.agent` is some: the second line is `Do this one task, then stop. Nobody answers while you work; a question goes in your final reply.`
  and the rule `If you cannot finish, ...` becomes `- Do not guess. When the goal leaves open something you need and the files
  do not answer it, stop there, end with status: blocked and write your question in the summary, with the options you see.
  The answer comes to you as a new message.` (one line in the prompt).
- `spec.resume` is some: after the second line, `This message continues your earlier work in this session. The working
  directory below is new: work only there, not in the folder you used before. It has your earlier changes only when they were
  kept, so read files again before you change them.` (one line).
- Both none: the prompt stays the same byte for byte (existing tests).

**A3 `mandor-adapters`.** `codex.rs` exec: with `resume`, the arguments end in `-C <spec.cwd> resume <id> -` instead of `-`.
`codex_app.rs`: `ephemeral` is `spec.agent.is_none()`; with `resume` send `thread/resume` with `threadId`, `cwd`, `sandbox`,
`approvalPolicy` and `model` when set, under the same request id, and take the answer as for `thread/start`. An error names
`thread/resume`.

**A4 terminal.** `StageRun.resume` and `JobPlan.resume` (`Option`), passed on from `spec.resume` in `run_worker` and in the
app's `stage.rs`. `codex_job_args`: with `resume`, `resume` is the first argument, all options stay as they are, `-C <cwd>` is
added before `--`, and after `--` come the id and then the prompt. Other CLIs ignore it (the runner never sets it for them).

### Batch B

**B1 runner.** `Runner::reply(&self, task: &mut Task, id: &str)`, called after `prepare`; does nothing when there is a
`prep_error`. Reads `spec.json` and `result.json` of `id`.
- Usage errors as `prep_error`: no such finished task; another folder or kind; a `user-decision` file in its run folder.
- It goes on in the session when the CLI is Codex, CLI, auth and provider id are the same, the old spec names an agent, and
  the result has a valid `session_id`: sets `spec.resume` and drops the context refs up to and including `id` (the session
  knows them).
- Else the context keeps or gets `id`, and the task gets the warning: `<CLI name> started a new session for this reply; it
  got the earlier answer` with an Indonesian pair.
- A task that writes and whose old record is `Pending` with files: `patches = PatchInputs { tasks: [id], expected_tree: None }`
  (set directly; `use_patches` is for the window) and the field `supersedes = Some(id)`.
- Writes `spec.json` again.
After `settle`: when `supersedes` is set, the new record has files and is `Applied` or `Pending`, the task was not cancelled,
and its error is none, `AcceptFailed` or `WorkerBlocked`, the old changes are discarded. Otherwise they stay.

**B2 MCP.** Tool `mandor_reply { task_id, message, wait_secs? }`: the answer to an agent's question, or what it must correct.
Builds the request from the old spec (agent, or CLI, model and auth without one; kind, cwd, scope, apply, budget) through
`request_from` and `admit_all`, so the folder's rules hold as for a new task. Refuses a task that still runs. `start` gets the
id and calls `Runner::reply`; when the old record became `Discarded`, `host.changed(old)` is called after the end. A result
with `worker_blocked` says `Answer it with mandor_reply and this task_id.` The tool is not in `RUN_LOCALLY`.

**B3 texts.** `INSTRUCTIONS` and `LEAD` (given), README tool table and the paragraph on the main agent, CHANGELOG, the tool
lists in `mandor-cli/src/lib.rs`, the head of `mandor-mcp/src/lib.rs` and `tests/mcp.rs`.

## Acceptance tests

1. A blocked edit with a half-finished file, then a reply: the second run resumes the session id of the first, its copy has the
   half-finished file, the changes of both are applied, the old record is `Discarded`.
2. A reply to applied changes: resumed, no patch staged, applied.
3. A reply whose check fails: nothing is applied, the new record waits, the old one is discarded.
4. A cancelled reply leaves the old changes waiting.
5. A reply to a Claude Code task: no resume, the earlier answer is in the prompt, the warning is there.
6. A read-only folder refuses a reply to an edit; a folder in approve mode keeps the changes waiting.
7. A reply to a running or unknown task is a tool error and starts nothing.
8. Real Codex: a question, the answer, the file in the folder; in the background and in the terminal.

## Risks

- The session was deleted by the user or was made by an older Mandor: Codex refuses, the task fails with its message, and
  `@main` sends the task again.
- Sessions of agents' background tasks are now kept in Codex's own history, as those in terminals already are.
