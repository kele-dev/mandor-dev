# PRD: which changes the check does not need (IC-092)

A passed check says little about the parts of a change that no test looks at. On a click, Mandor runs the folder's
check once per changed file, each time without that file's change, and names the files whose change the check does not
miss. The user reads those first.

## Goal

- One button in the Diff tab, for a change that waits or is applied, in a folder with a check (`/check`).
- The answer names the files without which the check still passes. They are not wrong; no check guards them.

## Non-goals

- Whole files only, not single hunks. No verdict on the change; nothing is blocked, applied or undone.
- Not automatic, not in the CLI or MCP, not saved: the answer lives in the window until the folder changes.
- No new dependency, no new column in `state.db`, no progress events.

## Rules that stay

- Only the folder's own saved check and setup run, without keys, in a private copy that is removed on every way out.
- The user's folder, index and stash list do not change.
- Runner errors are English. Texts of the window are `t(en, id)`.

## Behaviour

1. Private copy, setup, then the two trees `before` and `after` as for the pictures (IC-090).
2. The check runs at `after`. When it does not pass, the search ends there: without a passing check nothing can be said.
3. For each file of the task that is not a test file (`test_files::is_test_file`), at most 12: the copy is put at
   `after`, that one file is put back to `before` (an added file is removed), and the check runs.
   - passes: `unneeded`; fails with an exit code: `needed`; timed out, could not run or the file could not be put
     back: `unknown`. Files past the 12th are `unknown` too.
4. Test files are not tried: a check passes without a new test of course. When only test files changed: `Usage` error
   "only test files changed, so there is nothing to leave out".

A file that others import is `needed` because the build breaks; that says nothing about tests, so the window only
counts the needed files and does not call them tested. Two files can each be `unneeded` alone and needed together.

## T1. Runner

Files: new `crates/mandor-runner/src/proof.rs`; `culprit.rs`; `pictures.rs`; `lib.rs`;
`crates/mandor-testkit/tests/write.rs`.

```rust
/// What the check says about each changed file of a task.
#[derive(Debug, Serialize)]
pub struct ProofMap {
    /// The check with all changes. When it did not pass, no file was tried.
    pub check: AcceptOutcome,
    pub unneeded: Vec<String>,
    pub needed: Vec<String>,
    pub unknown: Vec<String>,
    pub warnings: Vec<String>,
}
impl Runner {
    pub async fn prove_changes(&self, cwd: &Path, id: &str, setup: Option<&str>, check: &str,
        cancel: impl Future<Output = ()>) -> Result<ProofMap, MandorError>;
}
```

- `culprit.rs`: `check_at` becomes `pub(super)`. The setup block that `find_culprit` and `make_pictures` both have
  moves to one `pub(super) async fn set_up_copy(..) -> Result<(), MandorError>` in `culprit.rs`; all three callers use
  it. A cancel gives `ErrorKind::Cancelled`, as now.
- `pictures.rs`: the block that makes the two trees becomes `pub(super) async fn both_trees(..)`, which gives the
  before tree, the after tree and the files of the task. Its two messages become neutral: "the same lines changed later,
  so this change cannot be taken out of the copy" and "{id} has no pending or applied changes".
- Putting one file back: git `--literal-pathspecs checkout <before> -- <path>`; for an added file
  `--literal-pathspecs rm -q -f -- <path>`; both in the private copy, then `write_tree` and `check_at` with that tree.
- Tests in `write.rs` (names start with `proof_`), with the helpers of the culprit and picture tests:
  1. a waiting change of `src/state.txt` (the check needs it), `src/one.txt` (it does not), a new file `src/new.txt` and
     `tests/a.txt`: one `needed`, two `unneeded`, and the test file in no list; folder, status, worktrees and
     `verification` untouched;
  2. the same for an applied change with a deleted file the check does not need;
  3. a check that fails with all changes: `check` not passed and three empty lists; the check ran once;
  4. only test files changed: `Usage`; a cancel during the second check: `Cancelled`, nothing left.

## T2. Window

Files: `app/src-tauri/src/commands.rs`, `app/src-tauri/src/lib.rs`, `app/src/lib/api.ts`,
`app/src/lib/verification.svelte.ts`, new `app/src/lib/Proof.svelte`. Main session: `DiffPanel.svelte`,
`VerificationPanel.svelte`.

- Command `prove_changes(project, task_id) -> ProofMap`, built like `find_culprit` (`folder_with_check`, `begin_check`,
  `end_check`).
- `VerificationRun`: stage `"proof"`; `proof` state with the task id and the answer; `prove(taskId)` like
  `findCulprit`; `cancel()` also stops it; `folderChanged()` clears the answer.
- `Proof.svelte` with `{ taskId, project }`, shown above the diff when the folder has a check and the change waits or is
  applied. Its look follows `Pictures.svelte` (one quiet line, small buttons, no new colour, no amber).

## T3. Docs

README (after "Find what broke the check"), CHANGELOG, BACKLOG IC-092 done.

## Acceptance

`cargo fmt --check`, clippy `-D warnings`, all Rust tests, `npm run check`, `npm test`; in the real window, en and id, at
1280 and 760: idle, running, answer with and without unneeded files, failed check, stop, click on a file name jumps to
it in the diff, answer gone after Undo.
