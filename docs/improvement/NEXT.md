# Next Tasks (Post-Cycle 013 Status)

Last updated: 2026-12-30
Base commit: `859e83f` (local `main`, ahead of `origin/main` with all 30 post-Cycle 013 handoff tasks completed and verified)

All **30 tasks** listed in the original post-Cycle 013 handoff have been implemented and verified on local `main` (`6773348`..`859e83f`). Authoritative tracking lives in [BACKLOG.md](BACKLOG.md), [DASHBOARD.md](DASHBOARD.md), and [GOALS.md](GOALS.md).

## Snapshot

- **Completed since Cycle 013 handoff (30):** `IC-093`, `IC-094`, `IC-130`, `IC-133`, `IC-136`–`IC-161` (plus `0b22e12` Clippy cleanup on `sha256.rs` and `859e83f` subscription decoy assertion update in `e2e.rs`)
- **Remaining open backlog (1):** `IC-162` (`P2`, `S`, `Code quality & tests`, `proposed`) — `app/src/lib/AgentTuning.svelte:64` logs Svelte's `assignment_value_stale` warning when loading model lists
- **Verification (Windows, 2026-12-30):**
  - `cargo fmt --all --check`: pass
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass (0 warnings; run with separate `CARGO_TARGET_DIR` while `mandor-dev.exe` was running)
  - `cargo test --workspace --locked --no-fail-fast`: 980/980 pass (804 CLI crates + 176 `mandor-dev`)
  - `cd app && npm run check`: 0 errors, 0 warnings
  - `cd app && npm test`: 275/275 pass
  - `cd app && npm run build`: pass (`dist/assets` 4.56 MB, 126 files; `App` chunk 271.61 kB / 86.60 kB gz, down from 573.19 kB)
  - `cd app && npm run notices:check`: up to date (74 npm packages, 559 Rust crates)
  - `./install/test-install.ps1`: 5/5 pass
- **Note on git:** `main` is ahead of `origin/main` and has not been pushed or tagged.

## Goal Targets (`2/5 met`)

| Goal | Status | Remaining to close |
|------|--------|--------------------|
| `G1` | `met` | Baseline CI & supply-chain green (`cargo-audit` not installed locally on this Windows machine) |
| `G2` | `partial` | `IC-140`, `IC-143`, `IC-144` done; tag `v0.1.1` and verify release workflows (`gh release view v0.1.1`) |
| `G3` | `met` | `IC-130`, `IC-133`, `IC-137`, `IC-138`, `IC-139`, `IC-142` done and verified; 0 open Security P0/P1 findings |
| `G4` | `partial` | `IC-141` (14-day pre-expiry ToS warning) and `IC-136`/`IC-145`/`IC-155` done; manual Windows WebView2/ConPTY/`herdr-core`/Credential Manager smoke checklist and real-CLI conformance remain |
| `G5` | `partial` | `IC-154` provenance receipt (`receipt.json`, `WorkerResult`, `api.ts`) and `IC-093` decoy secret trap done and tested; app UI display for the receipt remains |

## Open Backlog Item (1)

- [ ] **IC-162** (`P2`, `S`, `Code quality & tests`, `proposed`) — `app/src/lib/AgentTuning.svelte:64`: Wrap the assignment to `modelLists[cli]` in braces so the arrow callback does not return the assignment value and trigger Svelte's `assignment_value_stale` warning.

## Remaining Non-Backlog Steps

- Push `main` to `origin/main` when ready.
- **G2:** Tag `v0.1.1` and confirm the release workflows produce the 5 CLI archives, MSI, NSIS setup, and signed `latest.json`.
- **G4:** Run the manual Windows WebView2/ConPTY/`herdr-core`/Credential Manager smoke checklist and real-CLI conformance suite.
- **G5:** Add app UI display for the provenance receipt recorded in `receipt.json` / `WorkerResult`.
