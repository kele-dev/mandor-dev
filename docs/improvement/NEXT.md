# Next Tasks (Post-Cycle 013 Handoff)

Last updated: 2026-12-30
Base commit: `52386e2` (local `main`, after merging `improve/cycle-013` at `71fd930`)

This file collects the **30 remaining open tasks** after Improvement Cycle 013 so work can resume cleanly from another machine. Authoritative tracking lives in [BACKLOG.md](BACKLOG.md), [DASHBOARD.md](DASHBOARD.md), and [GOALS.md](GOALS.md). Full Cycle 013 details are in [cycles/013-2026-12-30.md](cycles/013-2026-12-30.md).

## Snapshot

- **Completed in Cycle 013 (8):** `IC-126`, `IC-127`, `IC-128`, `IC-129`, `IC-131`, `IC-132`, `IC-134`, `IC-135`
- **Remaining open (30):** **0 P0**, **27 P1**, **0 P2**, **3 P3** (`26 proposed`, `4 deferred`: `IC-093`, `IC-094`, `IC-133`, `IC-144`)
- **Note on git:** `main` is ahead of `origin/main`; push `main` before switching machines if you need to pull from home.

## Open Goal Targets (`1/5 met`)

| Goal | Status | Remaining to close |
|------|--------|--------------------|
| `G1` | `met` | Baseline CI & supply-chain green (`cargo-audit` not installed locally on this Windows machine) |
| `G2` | `unmet` | Cut `CHANGELOG.md` `0.1.1` + migration test (`IC-144`), update release docs (`IC-143`), add release workflow gates (`IC-140`), tag `v0.1.1` |
| `G3` | `partial` | Named-pipe DACL & `app-pipe.json` permissions (`IC-130`) plus Quick Task/editor hardening (`IC-133`, `IC-137`, `IC-138`, `IC-139`, `IC-142`) |
| `G4` | `partial` | Pre-expiry 90-day ToS warning (`IC-141`), Windows WebView2/ConPTY/`herdr-core`/Credential Manager smoke check, and real-CLI conformance |
| `G5` | `unmet` | Per-task provenance receipt (`IC-154`) and decoy/canary secret trap (`IC-093`) |

---

## Group 1 — `G3` Zero-Trust, Quick Task & Editor Hardening (6)

- [ ] **IC-133** (`P1`, `S`, `Stability`, *deferred*) — `app/src-tauri/src/commands.rs:133,146-148`: Return or log rollback failure when re-registering the previous Quick Task shortcut via `quick::change` fails after a `state.save` error instead of discarding it with `let _ =`.
- [ ] **IC-137** (`P1`, `S`, `Stability`) — `app/src-tauri/src/quick.rs:84-98,101-122`: Replace `FOCUS: AtomicBool` with a generation counter plus flag so a pending 120 ms focus-loss auto-hide timer cannot race with `toggle` reopening the window.
- [ ] **IC-138** (`P1`, `S`, `Stability`) — `app/src/lib/quickhost.ts:53-59`: Stop blindly concatenating `before + "\n" + line` onto non-empty `store.drafts`, which lets an existing `@other` recipient or leading `/cmd` hijack or break the quick task.
- [ ] **IC-139** (`P1`, `S`, `Stability`) — `app/src-tauri/src/editor.rs:37,81,137-138,156`: Prefer direct `Code.exe` over `code.cmd` on Windows (avoids batch metacharacter `InvalidInput`), remove unbounded detached `thread::spawn` per launch, stop passing `temp_dir()` as cwd to `resolve_program`, and add unit tests.
- [ ] **IC-142** (`P1`, `S`, `Code quality & tests`) — `app/src/lib/Quick.svelte:29,55,66-70,77,83-88`, `app/src/lib/quickhost.ts:1-61`, `app/src-tauri/src/quick.rs:144-209`: Clear the 10 s `waiting` timeout and reset `sending = false` on `toMain` and unmount; add unit tests for `quickhost.ts` and `quick.rs` helpers (`place`/`height`).
- [ ] **IC-130** (`P1`, `M`, `Security`) — `crates/mandor-mcp/src/pipe.rs:92-102,260-265`: Set an explicit owner-only DACL on the Windows named pipe (beyond `reject_remote_clients`) and owner-only file permissions when writing `app-pipe.json` (`client_secret`/`server_secret`).

## Group 2 — `G2` `v0.1.1` Release Readiness (3)

- [ ] **IC-140** (`P1`, `S`, `DX/CI-CD/dependencies`) — `.github/workflows/app-release.yml:50-70,85-160`: Add `npm audit --audit-level=high` to `gate` and `cargo clippy/test -p mandor-dev` before building and publishing the signed installer (matching `ci.yml:200-213`).
- [ ] **IC-143** (`P1`, `S`, `DX/CI-CD/dependencies`) — `docs/development.md:90`, `docs/install.md:139`: Update stale `v0.2.0`/`v0.2` tag instructions to `v0.1.1`/`0.1.x` so they match `Cargo.toml:6-7` and `.github/scripts/updater-manifest.mjs:21-26` (`0.1.1`–`0.1.65535`).
- [ ] **IC-144** (`P1`, `S`, `New features`, *deferred*) — `CHANGELOG.md:3`, `app/src-tauri/src/config.rs:1068-1071`, `crates/mandor-store/src/lib.rs:1694-1728`: Cut a `## 0.1.1` section before tagging (so `latest.json` release notes are not empty) and add an end-to-end `0.2`–`0.4` → `0.1.x` data-dir migration fixture test.

## Group 3 — `G4` Windows/ToS & Ops Hardening (4)

- [ ] **IC-141** (`P1`, `S`, `Observability & ops`) — `crates/mandor-core/src/policy.rs:13-16,162`, `app/src-tauri/src/commands.rs:45-61`, `app/src/lib/About.svelte:59`, `crates/mandor-cli/src/tasks.rs:129`: Emit an advance warning when the 90-day ToS table is within `<= 14` days of expiry (currently checked `2026-12-21`, expires after `2027-03-21`).
- [ ] **IC-136** (`P1`, `S`, `Observability & ops`) — `app/src-tauri/src/lib.rs:131-148`: Default `mcp.log` level to `warn` or `info` in release builds (instead of `debug`, matching `mandor-cli/src/tasks.rs:206`) and enforce `MAX_MCP_LOG_BYTES` at runtime rather than only at startup.
- [ ] **IC-145** (`P1`, `S`, `Stability`) — `app/src/lib/store.svelte.ts:522-526`: Serialize `saveSettings` onto a promise chain (like `tuneChain` at `:1278`) so concurrent updates do not send stale full snapshots and overwrite each other.
- [ ] **IC-155** (`P1`, `S`, `Stability`) — `app/src-tauri/src/config.rs:460-505`: Apply the 4096-byte `MAX_ACCEPT_BYTES` limit (from `mandor-core/src/spec.rs:392-407`) to `set_project_picture` and `set_project_try_out`.

## Group 4 — UI / UX & Accessibility on New `0.1.1` Features (9)

- [ ] **IC-146** (`P1`, `S`, `UX & accessibility`) — `app/src/lib/Markdown.svelte:86`, `app/src/lib/FileMenu.svelte:28-44`: Make `<code data-file>` references keyboard-focusable (`tabindex=0`) and handle `Enter` (WCAG 2.2 SC 2.1.1).
- [ ] **IC-147** (`P1`, `S`, `UX & accessibility`) — `app/src/lib/AskQuote.svelte:21,32-33`: Clamp the floating popup inside the viewport and dismiss on `Escape` before `Conversation.svelte:1195-1217` arms task-stop confirmation.
- [ ] **IC-148** (`P1`, `S`, `UX & accessibility`) — `app/src/lib/TaskBlock.svelte:366-368`: Restore keyboard focus away from `document.body` after `store.letBe` (`:963-966`) unmounts the "Leave it" button.
- [ ] **IC-149** (`P1`, `S`, `UX & accessibility`) — `app/src/lib/Settings.svelte:116-124,260-265`: Revert `quickKey` when `save_settings` fails and wire the `role=alert` error span into `Select` `describedby`.
- [ ] **IC-152** (`P1`, `S`, `UX & accessibility`) — `app/src/lib/Quick.svelte:144-154`: Add a visible `:focus-within` / `:focus-visible` indicator on the prompt textarea or its container (matching `Conversation.svelte:1773`, WCAG 2.2 SC 2.4.7).
- [ ] **IC-153** (`P1`, `S`, `UX & accessibility`) — `app/src/lib/NewTeam.svelte:97-99`, `app/src/lib/TeamSetup.svelte:74-77`: Keep retry and fallback actions ("Check again", "Set up in detail", "Start from an example") visible when CLI detection fails or no suggestion matches.
- [ ] **IC-156** (`P1`, `M`, `UX & accessibility`) — `app/src/lib/diff/DiffViewer.svelte:155-156,398-405,419`: Fix duplicate-group `Fold` so `aria-controls` targets the actual `.file` nodes (not an empty placeholder) and collapse works even when follower files have comments (WCAG 2.2 SC 1.3.1).
- [ ] **IC-157** (`P1`, `S`, `UI`) — `app/src/lib/Changes.svelte:122-125,254`, `app/src/lib/diff/DiffViewer.svelte:385-388,414`: Add the full path to the one-line applied row tooltip and add `flex-wrap: wrap` to `.same` for `PANEL_MIN` (320 px).
- [ ] **IC-158** (`P1`, `S`, `UX & accessibility`) — `app/src/lib/Quick.svelte:24,41-68,115-138`: Show loading or timeout fallback feedback while waiting for initial `STATE` from the main window after sending `HELLO`.

## Group 5 — Performance & CI Speed (5)

- [ ] **IC-150** (`P1`, `S`, `Performance`) — `app/src-tauri/src/commands.rs:1372-1385`, `app/src-tauri/src/engine.rs:1138-1139`, `crates/mandor-runner/src/lib.rs:1883-1908`: Add batched `Store::get_tasks(&[String])` to remove N+1 SQLite `get_task` queries on startup, folder switches, and limit lookups.
- [ ] **IC-151** (`P1`, `S`, `Performance`) — `app/src/App.svelte:7-22,298-334`: Lazy-`import()` heavy secondary views (`Settings`, `Usage`, `Teams`, `FolderSettings`, `RightPanel`) to shrink the ~574 kB `App` chunk.
- [ ] **IC-159** (`P1`, `S`, `DX/CI-CD/dependencies`) — `.github/workflows/release.yml:155-156`: Cache `~/.cargo/bin/dist` (`cargo-dist` 0.34.0) across the 5 `build-local-artifacts` runners (matching `ci.yml:76-85` for `cargo-audit`).
- [ ] **IC-160** (`P3`, `M`, `Performance`) — `app/src-tauri/src/commands.rs:1397-1424`, `app/src/lib/answers.svelte.ts:8,24-25`: Optimize or cancel the sequential `search_answers` scan (up to 5,000 `result.json` files per debounced query).
- [ ] **IC-161** (`P3`, `M`, `Performance`) — `app/src/lib/diff/DiffViewer.svelte:7-14,170,218,272`, `app/src/lib/diff/worker.ts:2`: Deduplicate Shiki/highlights, WASM, and 9 language grammars emitted twice across main and worker bundles (~2.8 MB in `dist/assets`).

## Group 6 — `G5` Verifiable Delegation & Carry-over Features (3)

- [ ] **IC-154** (`P1`, `M`, `New features`) — `crates/mandor-core/src/{result,write}.rs`, `crates/mandor-runner/src/lib.rs:651-800`: Record a per-task provenance receipt (`base_commit`, `spec_sha256`, `patch_sha256`, `accept_passed`, `mandor_version`) in run artifacts and `WorkerResult`.
- [ ] **IC-093** (`P1`, `M`, `New features`, *deferred*) — `crates/mandor-adapters/src/env.rs:152`, `crates/mandor-runner/src/redact.rs:59`: Add a decoy/canary fake secret per task that stops the task when used (spec in [cycles/011-2026-12-27.md](cycles/011-2026-12-27.md)).
- [ ] **IC-094** (`P3`, `L`, `New features`, *deferred*) — `crates/mandor-core/src/router.rs:17`, `crates/mandor-runner/src/worktree.rs:301`: Build Audition, an exam for workers generated from the user's own git history (spec in [cycles/011-2026-12-27.md](cycles/011-2026-12-27.md)).

---

## Quick Resume Notes

- **Tooling baseline:** Rust `1.89` (CLI) / `1.94` (app), Node `22.12+` / `24+`.
- **Verification commands:**
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --locked --no-fail-fast`
  - `cd app && npm run check && npm test && npm run build && npm run notices:check`
  - `./install/test-install.ps1` (Windows)
- **Windows tip:** If `target/debug/mandor-dev.exe` is already running, cargo will fail with `os error 32` when rebuilding `mandor-dev`. Pass a separate `CARGO_TARGET_DIR` (and a temp `MANDOR_DATA_DIR` when running `cargo test -p mandor-dev`) instead of stopping the running app.
- **To continue in another session:** Pull `main`, pick items from Groups 1–3 first (highest leverage for `G2`/`G3`/`G4`), or run the next improvement cycle and tick items in [DASHBOARD.md](DASHBOARD.md).
