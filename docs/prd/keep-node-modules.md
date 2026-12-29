# Keep installed packages between tasks

Measured on 2026-12-29 in a real task of 6:57 minutes: `npm ci` twice (67 s, the first one refused by the Codex sandbox), a
131 MB browser that a package downloads into `node_modules`, and 10 s to delete the private copy. Every task that writes, and
every `mandor_reply`, pays this again, because its private copy starts without `node_modules`.

## Goal

A task that writes finds the `node_modules` of an earlier task of the same project, when the package files are the same.

## Not in this version

- Keeping the whole copy. Source files, git state and every other ignored file still start fresh, so nothing of an earlier
  task can leak into the next one except the packages.
- `target`, `.venv` and others: they hold absolute paths, so they do not survive the move to another folder.
- pnpm and npm workspaces on Windows: their `node_modules` holds junctions with absolute paths. They are recognised and not
  kept.
- Copies made for verification, pictures, proof and the culprit search. A setting. Skipping the setup command.

## Design

Everything is in `crates/mandor-runner/src/worktree.rs`, best effort: any failure means today's behaviour, never a failed
task and never a warning.

- Folder: `<data>/wt/keep-<hash>/node_modules`. `<hash>`: 16 hex digits over the canonical repository path, the path of the
  package folder in the repository, and name and content of these files in the package folder of the copy, where present:
  `package.json`, `package-lock.json`, `npm-shrinkwrap.json`, `yarn.lock`, `bun.lock`, `bun.lockb`. No `package.json` or no
  lock file: nothing is kept or taken. Use the FNV loop of `snapshot_file` as a shared function; mix in a separator and the
  length between the parts.
- Package folders: the worker's folder and its parents, up to the root of the copy.
- `keep_packages(wt)`, called by `safe::settle` right before `remove(wt)`, when the task was not cancelled and its error is
  none, `WorkerBlocked` or `AcceptFailed`. For each package folder with a real folder `node_modules` (no link):
  1. git ignores it (`check-ignore -q -- <path>/node_modules/`);
  2. no entry of `node_modules` or of a `node_modules/@*` folder is a link or junction;
  3. the hash is computed from the files as they are now, so it belongs to what is installed;
  4. when `keep-<hash>/node_modules` exists, stop: the other one stays;
  5. `create_dir_all(keep-<hash>)`, then `rename`. The rename is the only step that publishes it.
- `take_packages(wt)`, called by `prepare_write` right after `create_until`, before the setup command. For each package
  folder without a `node_modules`: compute the hash, check that git ignores it, `rename` it into the copy, remove the empty
  `keep-<hash>`. The rename is atomic, so two tasks at once never get the same one; the second starts without.
- `prune_orphans` leaves `keep-*` alone, except that only the 3 newest (by the time of the `keep-<hash>` folder) stay, and
  one without `node_modules` that is older than an hour goes. It must not count them in its result.

The user changes `package.json` or the lock file: another hash, so a fresh install. A task that changed them and whose
changes were discarded: its packages have the hash of the discarded files and are not taken.

## Accepted risk

A worker can change files inside `node_modules`, and a later task in the same project gets them. Today the check command
already runs what the worker of the same task left there; the new part is that it lasts longer. Packages of a cancelled or
failed task are not kept. README says so and names the folder to delete.

## Tests (in `worktree.rs`, except the last)

1. keep then take: the packages are in the second copy, the first copy and `keep-*` are gone, `collect` finds no change.
2. Another lock file content, another package folder: not taken.
3. `node_modules` not ignored by git: not kept; not taken when the new copy no longer ignores it.
4. A link inside `node_modules` (also below `@scope`): not kept. Use the helper for links that the crate's tests have.
5. Two takes: the second gets nothing. A second keep with the same hash leaves the first.
6. `prune_orphans` keeps the newest 3 of 4.
7. `crates/mandor-testkit/tests/write.rs`: a task whose worker writes `node_modules/x/index.js`, then a second task that finds
   it (`record_paths`); a cancelled task keeps nothing.
8. By hand: two tasks of the real Codex in one project; the second does not install and can write below `node_modules`.
