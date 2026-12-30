# Safe writes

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

## `mandor.json`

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
