# PRD: picture before and after a change (IC-090)

A change of a window, a page or a chart is hard to judge from a diff. The user gives a folder one command that makes a
picture. Mandor runs it in a private copy without the task's changes and again with them, and shows both pictures.

## Goal

- One click in the Diff tab shows how the program looked before and looks after a task's changes.
- It works for changes that wait for the user and for changes that are already applied.

## Non-goals

- No comparison of pixels, no verdict: a picture shows a change, not that it is right.
- No start of dev servers by Mandor: the command does what it needs, and its process tree ends with it.
- Not in `mandor.json` (a new field there would ask every team again), not in the CLI or MCP, not automatic after a task.
- No new dependency, no new column in `state.db`, no new field in `TaskRequest`.

## Rules that stay

- Only the folder's own saved command runs (`/picture`), with `build_check_env` (no keys), never a command from a
  worker, a task or a repository.
- The user's folder, index and stash list do not change. The private copy is removed on every way out.
- Runner errors are English. Texts of the window are `t(en, id)`.

## The command

Mandor sets `MANDOR_PICTURE` to a path that ends with `.png`, outside the copy. The command must write a PNG there and
exit with 0. Example on Windows: `npm run shot -- %MANDOR_PICTURE%`. It has the same limit as the check (10 minutes).

## T1. Runner (`crates/mandor-runner`, `crates/mandor-testkit/tests/write.rs`)

Files: new `src/pictures.rs`; `src/lib.rs` (module, export); `src/safe.rs`; `src/culprit.rs`; the test file.

- `safe.rs`: `run_command` takes one more argument, `extra: &[(&str, &str)]`, added to the environment last.
  `run_accept` and `run_setup` pass `&[]`. New `run_picture(host, cmd, cwd, run_dir, target: &Path, cancel)` with the
  logs `picture.log` and `picture.err.log`, setting `MANDOR_PICTURE`.
- `culprit.rs`: `take_out` becomes `pub(super)`. Nothing else changes there.
- `pictures.rs`:

```rust
pub enum Side { Before, After }           // file names before.png, after.png in the task's run folder

impl Runner {
    /// Makes both pictures of a task's changes and keeps them in its run folder.
    pub async fn make_pictures(&self, cwd: &Path, id: &str, setup: Option<&str>, command: &str,
        cancel: impl Future<Output = ()>) -> Result<Vec<String> /* warnings */, MandorError>;
    /// The saved picture, `None` when there is none.
    pub fn picture(&self, id: &str, side: Side) -> Option<Vec<u8>>;
}
```

- Order in `make_pictures`: refuse inside a worker; `valid_task_id`; `validate_accept(command)`, `validate_setup`;
  `locate`, `create_until`; setup and `mark_setup` as in `find_culprit`; then two trees:
  - `Pending`: before = the copy as it is; after = `stage_patches(&wt, &[id])`.
  - `Applied`: after = the copy as it is; before = the copy after `take_out`. When it does not come out:
    `ErrorKind::Usage`, "the same lines changed later, so there is no picture without this change". The record must
    belong to the same `repo_root` and have files.
  - Every other state: `ErrorKind::Usage`.
- `worktree::reset(&wt, tree)` goes before each run, so files that the first run left do not reach the second one.
- Both pictures are written to the verification folder first. Only when both are good they replace the old pair in the
  run folder, so a failed run never leaves half a pair.
- Good: exit code 0, a regular file (`symlink_metadata`, no link), at most 8 MB, and the 8 bytes of the PNG signature.
  Otherwise `ErrorKind::AcceptFailed` is wrong (it counts against a worker): use `ErrorKind::Usage`, and say which side,
  why, and the last lines of the output (`output_tail`).
- `picture` reads the file with the same size and signature test and never follows a link.

Tests in `write.rs` (one repository, a command that copies a file of the repository to `MANDOR_PICTURE`; the PNG content
is the signature plus a letter):

1. A waiting change: before has the old letter, after the new one; the user's file and `git status` are unchanged; no
   copy is left in the worktree folder.
2. The same task applied: the same pair again.
3. A command that writes no PNG: an error that names the side, and the earlier pair is still there.

Verify: `cargo test -p mandor-testkit --test write picture -j 2`, then `cargo clippy -p mandor-runner --all-targets
--locked -j 2 -- -D warnings`.

## T2. App backend (`app/src-tauri/src/config.rs`, `commands.rs`, `lib.rs`)

- `Project.picture: Option<String>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`;
  `set_project_picture` next to `set_project_setup`, same rules. A test: an old config without the field loads, a value
  is trimmed, an empty one clears it.
- Commands `set_project_picture(path, picture)`, `make_pictures(project, task_id) -> Vec<String>` (uses `begin_check` and
  `end_check` like `find_culprit`, so `cancel_rehearsal` stops it; refuses a read-only folder like
  `folder_with_check`), and `task_picture(task_id, after: bool) -> tauri::ipc::Response` with the raw bytes, empty when
  there is no picture.

Verify: `cargo test -p mandor-dev -j 2 picture`.

## T3. Window (`api.ts`, `store.svelte.ts`, `Conversation.svelte`, `i18n` command names, `DiffPanel.svelte`, new `Pictures.svelte`)

- `/picture <command>` (`/gambar` in Indonesian): the same three answers as `/setup` (show, set, remove). The answer
  after setting names `MANDOR_PICTURE`.
- `Pictures.svelte`, at the top of the body of the Diff tab, only when the folder has a picture command and the change is
  `pending` or `applied`. The Diff tab shows one task, so the pictures are read only for that one.
  - None yet: one line and the button "Make pictures" / "Buat gambar".
  - Working: "Making the pictures…" / "Membuat gambar…" with "Stop" / "Hentikan", `aria-live="polite"`.
  - Both: "Before" / "Sebelum" and "After" / "Sesudah" side by side, stacked when the panel is narrow (container query),
    each a `<figure>` with a caption, `alt` text, width and height set after decoding, and a button that opens it at its
    real size inside the panel. Then "Make again" / "Buat ulang".
  - Error: the message of the runner with `role="alert"`; an earlier pair stays visible.
- Bytes to a picture: `Blob`, then `FileReader.readAsDataURL`, because the content policy allows `data:` and not `blob:`.
- An answer for a task that is no longer shown is dropped.

Verify: `npm run check` and `npm test` in `app/`, then the real window in both languages and themes at 760×520.

## T4. Texts

README: the `/picture` command next to `/check`, one short part with an example. CHANGELOG: one entry. BACKLOG: IC-090
`done` with the guard `cargo test -p mandor-testkit --test write picture`.

## Risks

- A picture command starts the program of a worker's change. The check does the same today, in the same private copy and
  without keys.
- A program that shows a clock or random data gives two different pictures. That is why there is no verdict.
