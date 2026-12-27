# PRD: results you can trust (IC-087, IC-089, IC-088)

Three small features about one question: can I believe what came back?

- **T1, IC-087, said and done:** warn when a file that the worker says it changed is not in its patch.
- **T2, IC-089, fair verdict:** when the folder's check fails, find out whether it fails without the worker's
  changes too, before the worker is blamed and a stronger one is paid.
- **T3 + T4, IC-088, culprit:** find the applied task that broke the folder's check.
- **T5:** README and CHANGELOG.

One after another: T1 and T2 both change `safe.rs`, T3 uses it, T4 needs T3.

## Goal

- A user sees at once when a worker's story and its patch differ.
- A check that was red before the task starts no stronger worker and does not count against the worker.
- After several applied tasks, one button names the task that broke the check, so that only that one is undone.

## Non-goals

- Checking other claims ("the tests pass"), detecting flaky checks, a command `mandor culprit`, undoing the culprit by
  itself, searching commits, an answer when the lines of a task were changed again later.
- No new dependency, no new column in `state.db`, no new field in `TaskRequest`.

## Rules that stay

- Only the folder's own saved commands run (`/setup`, `/check`), with `build_check_env`, never a command from a worker,
  a repository or a task.
- Nothing here changes the user's folder, index or stash list. Every private copy is removed on every way out: result,
  error, cancel.
- Runner warnings and errors are English, texts of the window are `t(en, id)`.

## T1. Said and done (`crates/mandor-runner`)

Files: new `src/claims.rs`; `src/lib.rs` (`mod claims;`); `src/safe.rs`; `crates/mandor-testkit/tests/write.rs` (test).

The worker ends its answer with a block that has a line `files: a, b`. `parse_result_block` (`mandor_core::prompt`)
reads it. That list is free text, so a path that is written another way must never become an accusation: in doubt, say
nothing.

```rust
/// Warnings about files that the worker says it changed and that are not in its patch.
pub(crate) async fn warnings(answer: Option<&str>, wt: &Worktree, files: &[FileDiff]) -> Vec<String>
```

1. `path_of(entry: &str, root: &str) -> Option<String>` cleans one entry. `root` is `wt.path` with `/` between its parts.
   - Cut at `" ("` (a remark). Trim white space, quotes, backticks and `*`, and a leading `- `.
   - `\` becomes `/`. A leading `<root>/` goes (ASCII case does not count), then a leading `./` and a `/` at the end.
   - `None` when nothing is left, or it contains one of `* ? { } < > |` or `://`.
2. `same_file(entry: &str, changed: &str) -> bool`, both lowercased:
   - equal, or one ends with `/` + the other (the entry may be relative to the task's folder, or absolute), or
   - the entry is a folder around the file: `changed` starts with `entry/` or contains `/entry/`.
3. An entry that matches no file of the patch is only reported when it is surely a path: it exists in the copy
   (`wt.worker_cwd().join(entry)` or `wt.path.join(entry)`), or it has no white space and its extension is 1 to 10 ASCII
   letters or digits with at least one letter. So `n/a`, `none.`, `the tests` and `v1.2` say nothing.
4. For each of those, `git check-ignore -q -- <path>` in `wt.path` through `wt.git.run_os`, with the path that exists or
   else the one below `worker_cwd()`. Exit code 0: git ignores it. Everything else, an error included: not ignored.
5. At most two warnings, with `safe::list` (make it `pub(crate)`; at most five names), each name once:
   - `the worker says it changed {names}, but the patch has no change there`
   - `the worker says it changed {names}, but git ignores that, so the change is not in the patch`

Call it in `safe::check`, where `w.files` has just been set (the patch was collected and saved, before the accept command
runs), only when `worker_ok`: `result.warnings.extend(claims::warnings(result.final_text.as_deref(), wt, &w.files).await)`.
An empty patch counts too: a worker that says it changed a file and changed nothing gets the warning.

Tests:

- In `claims.rs` a table for `path_of` (remark, quotes, backticks, bullet, backslashes, absolute path in the copy, `./`,
  folder with `/`, glob, URL, empty) and one for `same_file` (equal, other case, relative to a subfolder, absolute, folder,
  `b.rs` is not `ab.rs`, `src/a` is not a folder around `src/ab/c.rs`).
- `write.rs`, `a_claim_that_is_not_in_the_patch_is_named`: a repository whose `.gitignore` has `dist/`. The fake Claude
  changes `src/a.txt` and `dist/out.js` and answers `files: src/a.txt (edited), ./src/missing.txt, dist/out.js, n/a`
  (own fixture, as in `a_role_warns_when_the_answer_skips_steps_or_does_not_say` in `e2e.rs`). Exactly the two warnings, one
  with `src/missing.txt`, one with `dist/out.js`; the edit is applied as always.

Check: `cargo test -p mandor-runner claim`, `cargo test -p mandor-testkit --test write claim`, then all of both packages.

## T2. Fair verdict (`crates/mandor-core`, `crates/mandor-runner`, one line in the window)

Files: `mandor-core/src/error.rs`, `mandor-core/src/ladder.rs`, `mandor-runner/src/safe.rs`, `mandor-runner/src/lib.rs`,
`mandor-runner/src/verify.rs`, `app/src/lib/TaskBlock.svelte`, `crates/mandor-testkit/tests/e2e.rs` (tests).

**Which check.** The folder's own check (`/check`) should be green before a task. A command that was given for one task
(`mandor run --accept`) is often red on purpose before the work ("make this test pass"). Tasks of the window and of MCP
always use the folder's check, `mandor run` only has its own command, so: `folder_check = req.origin != Origin::Run`, kept
in a new private field of `Task`.

1. `ErrorKind::AcceptBroken`, `"accept_broken"`: "A task that writes: the folder's check failed, and it fails without the
   worker's changes too, so its changes were held." In `ALL`, exit code 1, `RunStatus::Failed`, `counts_against_worker` is
   false.
2. `ladder::next_step`: `AcceptBroken` is `Again` for the worker's first run, then `Stop`, never `Above`: the same worker may
   have been asked to repair that check, but a stronger one costs more and is the user's choice. `other_cli_first` is false.
   `AFTER_RUN` becomes 25 minutes, because the check can run twice; the edges of its test move by 600 seconds.
3. `safe.rs`:

   ```rust
   /// What the folder's own check says about the copy without the worker's changes. Asked at most once per task.
   #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
   pub(crate) enum Untouched {
       /// Never asked: a command given for this one task is often red on purpose before the work.
       #[default]
       Skip,
       Unknown,
       Passes,
       Fails,
   }
   ```

   `WriteSlot` gets `untouched: Untouched`. It starts as `Unknown` when `task.folder_check`, else `Skip`. `check()` gets
   `untouched: &mut Untouched`. After an accept check that failed, when `*untouched == Unknown`, no cancel has fired, no file
   is out of scope and `keep_worktree` is false (else the copy is the only place that has the changes, so it must not be
   reset):
   - no changed files: `Fails` without another run, the check has just run on the untouched copy;
   - else `worktree::reset(wt, &wt.diff_base)`, then `run_command` with the logs `accept-base.log` and
     `accept-base.stderr.log`: `Passes` or `Fails`. A cancel during it leaves `Unknown`, and the task ends as cancelled in the
     existing way. A reset that fails gives `Skip`: Mandor cannot say, so nothing changes for this task.

   The copy stays reset: `tree` was written before, and `hand_over` always resets the copy before another run.
4. The error of a failed check: with `Fails`, kind `AcceptBroken` and the message
   ``the accept check `{a}` failed, and it fails without the worker's changes too; the changes wait for you`` (the end is what
   `hand_over` cuts off). Otherwise as today. `HoldReason` stays `AcceptFailed`: MCP may not apply such a change by itself.
5. `verify.rs`, the test for finished blind workers: accept `"accept_broken"` as well as `"accept_failed"`.
6. `TaskBlock.svelte`, `plainError`, after `accept_failed`: `t("The check failed, but it also fails without these changes. They are
   held. See its output below.", "Cek gagal, tetapi tanpa perubahan ini pun cek itu gagal. Perubahannya ditahan. Lihat keluaran ceknya di
   bawah.")`.

The new files in the run folder belong to the task, not to one run, so they are not in `RUN_FILES`.

Tests in `e2e.rs`, with `request()` and `origin: Origin::Mcp`, `ladder_env(LADDER)`:

- `a_check_that_was_broken_before_blames_nobody`: `mcheck` always exits 1. Attempts: `claude-cheap` twice with
  `accept_broken`; Codex never starts; `mcheck` starts three times (run 1, the untouched copy, run 2);
  `accept-base.log` exists; `write.held` is `accept_failed`; `worker_history` is empty; `a.txt` is unchanged; no worktree
  is left.
- `a_check_that_passes_without_the_changes_still_climbs`: the check is `git grep -q one -- a.txt`, the cheap worker writes
  `two`, the strong one writes `one more`. Attempts: `accept_failed`, `accept_failed`, ok with Codex. This proves that the
  second check saw the untouched file: it still says `one` there.
- `a_cancel_during_the_check_of_the_untouched_copy_ends_the_task`: status `cancelled`, no worktree left, no second run.
  (`mcheck` with `runs`: exit code 1, then `hang`.)
- The tests of today stay as they are: `mandor run` and `Origin::Run` never run the second check.

Check: `cargo test -p mandor-core`, `cargo test -p mandor-runner`, `cargo test -p mandor-testkit --test e2e broken`, then all tests
of the testkit.

## T3. Culprit, the search (`crates/mandor-runner`)

Files: new `src/culprit.rs`; `src/lib.rs` (`mod culprit;`, `pub use culprit::CulpritSearch;`); `crates/mandor-testkit/tests/write.rs`
(tests).

```rust
/// The most tasks one search takes out.
const MAX_TASKS: usize = 8;

/// What the search for the task that broke the folder's check found.
#[derive(Debug, Serialize)]
pub struct CulpritSearch {
    /// The task the check started to fail with: it passes before this task's changes and fails with them. `None` when it
    /// passes now, or fails also without all of `tried`.
    pub culprit: Option<String>,
    /// The applied tasks that were taken out, newest first. Empty when the check passes.
    pub tried: Vec<String>,
    /// Applied tasks whose changes no longer come out, because the same lines changed later.
    pub stuck: Vec<String>,
    /// The check in the folder as it is now.
    pub check: AcceptOutcome,
    pub warnings: Vec<String>,
}

impl Runner {
    pub async fn find_culprit(
        &self,
        cwd: &Path,
        setup: Option<&str>,
        check: &str,
        cancel: impl Future<Output = ()>,
    ) -> Result<CulpritSearch, MandorError>
}
```

`rehearse` in `verify.rs` is the model for the guard (`inside_worker`), the validation of the commands, the copy, the
setup, the cancel and the removal of the copy on every way out. Differences:

1. No write gate. It reads the list of tasks after it made the copy: a task that is applied in between is then not in the
   copy, does not come out and lands in `stuck`. It never blames the wrong task.
2. The tasks: `recent_writes(usize::MAX)` with state `Applied`, files, and `repo_root` equal to the copy's, sorted by
   `(updated_at, id)` with the newest first (`updated_at` is when it was applied), the first eight. None: the error
   `no applied changes to search` (`ErrorKind::Usage`), before the setup and the check cost any time.
3. Run the check on the copy as it is (`wt.diff_base`). Passed: the answer is a `CulpritSearch` with empty lists.
4. `trees[0]` is `wt.diff_base`. Reset the copy to it, then for every task, newest first: when each of its files passes
   `safe::no_link_in_path(&wt.path, ..)` and `git apply --index --reverse --whitespace=nowarn -- <changes.patch>` in
   `wt.path` succeeds, push `write_tree` to `trees` and the id to `tried`; else push the id to `stuck` and go on with the next
   (git changes nothing when a patch does not fit).
5. `run(k)` resets the copy to `trees[k]` and runs the check. The last tree red, or no tree but the first: `culprit` is `None`.
   Else halve: `red = 0`, `green = tried.len()`; while `green - red > 1`, run the middle one. The culprit is
   `tried[green - 1]`. That is at most five checks for eight tasks.
6. The logs of the checks go to `verification/<new id>/`, which is removed at the end; `check` has the end of the output.

Tests in `write.rs`, each with real applied tasks. `src/state.txt` holds `ok` and is committed; the check is
`git grep -q -e "^ok$" -- src/state.txt` ("broken" has an "ok" in it):

- `culprit_is_the_applied_task_that_broke_the_check`: three edits are applied, the second one writes `broken` into
  `state.txt`. `culprit` is the second, `tried` has all three with the newest first, `stuck` is empty, `check.passed` is false,
  and the folder is as before: `state.txt` still says `broken`, `git status --porcelain` is the same, no worktree and no folder
  in `verification/` is left.
- `culprit_is_not_guessed`: after the same three edits the user changes `state.txt` by hand (`broken by hand`). `culprit` is
  `None`, `stuck` has the second task, `tried` the other two. A check that always fails (`accept_exit(1)`) also gives `None`.
- `culprit_search_ends_early`: a passing check gives empty lists and `check.passed`; a cancel (`std::future::ready(())`) gives
  `ErrorKind::Cancelled` and leaves no worktree; a folder without applied tasks gives the usage error.

Check: `cargo test -p mandor-testkit --test write culprit`, then all tests of the testkit.

## T4. Culprit, the window

Files: `app/src-tauri/src/commands.rs`, `app/src-tauri/src/lib.rs`, `app/src/lib/api.ts`, `app/src/lib/verification.svelte.ts`,
`app/src/lib/UndoList.svelte`, `app/src/lib/VerificationPanel.svelte`.

1. Command `find_culprit(app, state, project) -> Result<mandor_runner::CulpritSearch, String>`, next to `rehearse`. Both need the
   folder, not read only, and its check: move those lines to one helper that both use. `begin_check` and `end_check` as in
   `rehearse`, so `cancel_rehearsal` stops it too and only one of them runs per folder. Register it in `lib.rs`.
2. `api.ts`: `CulpritSearch { culprit: string | null; tried: string[]; stuck: string[]; check: AcceptOutcome; warnings: string[] }`
   and `findCulprit(project)`.
3. `VerificationRun`: stage `"culprit"`, `search = $state<CulpritSearch | null>(null)`, and
   `findCulprit() { return this.run(async () => { this.stage = "culprit"; this.search = await api.findCulprit(this.project); }) }`.
   `run()` also clears `search`. `cancel()` stops the check in both stages, `"checking"` and `"culprit"`. The state lives in the
   store, so closing the list (Esc) does not end or lose a search.
4. `UndoList.svelte`: when the list has items, the folder has a check and is not read only, a row between the head and the list
   (the head has no room for it at 760 px) with a small button `t("Find what broke the check", "Cari yang merusak cek")` and, muted
   beside it, what it does: `t("Runs", "Menjalankan")` `<code>{check}</code>` `t("in a private copy, without the newest changes.",
   "di salinan terpisah, tanpa perubahan terbaru.")`. The button is disabled while a verification of this folder runs.
   - While it runs the row says, as `role="status"`, `t("Searching. The check may run up to 5 times.", "Mencari. Cek bisa berjalan sampai
     5 kali.")`, with a small button `t("Cancel the search", "Batalkan pencarian")`.
   - Found: the row of the task gets `<span class="tag bad">{t("check fails since", "cek gagal sejak")}</span>` beside its Undo
     button, and the line above the list says `t("The check started to fail with this task: {goal}.", "Cek mulai gagal sejak tugas
     ini: {goal}.")` (the id for a task that is not in the conversation). Not "without it, it passes": a newer task may break the
     check too, and only another search shows that.
   - The check passes: `t("The check passes in this folder now.", "Cek di folder ini sekarang lulus.")`.
   - None of them: `t("The check fails without the last {n} changes too, so they did not break it.", "Tanpa {n} perubahan terakhir pun cek
     tetap gagal, jadi bukan itu yang merusaknya.")`; not said when `tried` is empty.
   - With `stuck`, one more sentence: `t("{n} could not be tested, because the same lines changed later.", "{n} tidak bisa diuji, karena
     baris yang sama sudah berubah lagi.")`.
   - The end of the check's output in `<details>`, as in `VerificationPanel`.
   - The result goes when a change of the folder is applied or undone, from anywhere in the window or by a task: it is about the folder as it was. When that happens during a search, the answer is "The folder changed during the search. Search again."
   - A search leaves the result of the last verification alone.
5. `VerificationPanel.svelte`: while the stage is `"culprit"`, its line says that the check runs, not that it waits for workers.

DESIGN.md holds: no new color, amber only for "your turn", an outcome is `ok`, `bad` or plain text with a word.

Check: `npm run check`, `npm test`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, then by hand in the real window at
760 x 520 and at the normal size, with the keyboard only, in both languages: found, passes, none, cancel, Esc during a search.

## T5. README and CHANGELOG

- "When a run does not pass": `accept_broken`. "Safe writes": the second check in step 5, the claims in step 4, the file
  `accept-base.log` in the table. "Exit codes": the new kind. "Verify before applying": the search.
- CHANGELOG, Unreleased, Added: one entry per feature, in the style of its neighbors.

## Risks

| Risk | Answer |
|---|---|
| A path written another way looks like a lie | generous matching; only sure paths are reported; the words are neutral |
| The second check costs up to ten minutes | once per task, only after a failure, never for `mandor run --accept` |
| A task that repairs a red check no longer climbs by itself | the same worker gets its second run; the message says why it ends |
| Files that git ignores survive the reset, so the untouched copy is not fully untouched | as for every run after the first; the build tools compare times or contents |
| A flaky check points at the wrong task | the texts say what was seen (fails, passes), and undo is the user's choice and can be taken back |
| Two heavy checks at once | not new: tasks in one folder can already do that |

## Assumptions

- `git apply --index` works in the copy after `mark_setup` or a reset, because index and files are equal then
  (`stage_patches` already relies on it).
- `updated_at` of an applied record is the time of the apply. A failed undo moves it, which only changes the order of the
  search, not what it proves.
