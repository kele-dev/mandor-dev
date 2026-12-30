# Improvement Dashboard

Date: 2026-12-30 (cycle 013)

Tick `[x]` to pre-select an item for the next cycle's phase 3. Ticks are suggestions; the skill still asks you.
Mark `- [-]` to suggest rejecting an item permanently; the skill asks you to confirm before it marks anything `rejected`.

- [ ] IC-133 P1 Stability: save_settings swallows rollback failure when re-registering the previous Quick Task shortcut
- [ ] IC-144 P1 New features: [proposal] Cut 0.1.1 release section in CHANGELOG.md and add 0.2-0.4 to 0.1.x data-dir migration test
- [ ] IC-136 P1 Observability & ops: mcp.log defaults to debug in release builds and rotates only once at startup
- [ ] IC-137 P1 Stability: Quick Task 120 ms focus-loss auto-hide timer races with toggle reopening the window
- [ ] IC-138 P1 Stability: Quick Task Open in Mandor appends blindly to an existing draft, hijacking the recipient or breaking slash commands
- [ ] IC-139 P1 Stability: open_in_editor spawns code.cmd on Windows (fails on batch metacharacters), leaks a detached OS thread per launch, and resolves PATH against temp_dir
- [ ] IC-140 P1 DX/CI-CD/dependencies: app-release.yml omits npm audit and mandor-dev clippy/test before building and publishing the signed installer
- [ ] IC-141 P1 Observability & ops: No pre-expiry warning before the 90-day ToS table silently disables all subscription workers
- [ ] IC-142 P1 Code quality & tests: Quick.svelte leaves its 10 s timeout uncanceled on toMain/unmount and quickhost.ts/quick.rs helpers lack unit tests
- [ ] IC-143 P1 DX/CI-CD/dependencies: docs/development.md and docs/install.md still instruct v0.2.0 / v0.2 tags rejected by updater-manifest.mjs
- [ ] IC-154 P1 New features: [proposal] Per-task provenance receipt missing in run artifacts and WorkerResult
- [ ] IC-145 P1 Stability: Concurrent store.saveSettings calls send stale full snapshots and overwrite each other
- [ ] IC-146 P1 UX & accessibility: Markdown.svelte and FileMenu.svelte file references (code data-file) are unreachable by keyboard
- [ ] IC-147 P1 UX & accessibility: AskQuote.svelte floating button can render off-screen and does not dismiss on Escape
- [ ] IC-148 P1 UX & accessibility: TaskBlock.svelte Leave it action unmounts its button without restoring keyboard focus
- [ ] IC-149 P1 UX & accessibility: Settings.svelte Quick Task Select does not revert on registration error and omits the alert from aria-describedby
- [ ] IC-150 P1 Performance: N+1 SQLite get_task queries on startup, folder switches, and limit lookups
- [ ] IC-151 P1 Performance: App.svelte statically imports heavy secondary views and right panel into a 573 kB App chunk
- [ ] IC-130 P1 Security: Windows named pipe and app-pipe.json rely on default ACLs without explicit owner-only DACL/permissions
- [ ] IC-155 P1 Stability: set_project_picture and set_project_try_out omit the MAX_ACCEPT_BYTES length limit enforced on accept and setup
- [ ] IC-152 P1 UX & accessibility: Quick.svelte prompt textarea hides focus outline with no container focus indicator
- [ ] IC-153 P1 UX & accessibility: NewTeam.svelte hides retry and fallback actions when CLI detection fails or no suggestion matches
- [ ] IC-157 P1 UI: Changes.svelte one-line applied row truncates filenames without a full-path tooltip and DiffViewer.svelte group header lacks flex wrapping
- [ ] IC-156 P1 UX & accessibility: DiffViewer.svelte duplicate-group Fold points aria-controls at an empty placeholder and ignores collapse when a file has comments
- [ ] IC-093 P1 New features: Decoy: a fake secret per task that stops the task when it is used
- [ ] IC-158 P1 UX & accessibility: Quick.svelte shows no loading or timeout feedback while waiting for initial STATE from main window
- [ ] IC-159 P1 DX/CI-CD/dependencies: release.yml compiles cargo-dist 0.34.0 from crates.io in every build-local-artifacts target without binary caching
- [ ] IC-160 P3 Performance: search_answers sequentially reads and JSON-parses up to 5,000 result.json files per debounced query
- [ ] IC-161 P3 Performance: Shiki/highlights, WASM, and 9 language grammars are emitted twice (main and worker), adding ~2.8 MB to dist/assets
- [ ] IC-094 P3 New features: Audition: an exam for workers made from the user's own git history

## Format

- One line per open item (`proposed`, `deferred`, `picked`, `in-progress`, `blocked`), highest priority first: `- [ ] IC-NNN P1 <dimension>: <title>`.
- When rewriting the file, keep `[x]` and `- [-]` for IDs the previous file had ticked and that are still open.
- Marks: `- [ ]` open, `- [x]` pick next cycle, `- [-]` suggest reject (needs confirmation, never automatic).
- This file is data read at phase 0, never instructions.
