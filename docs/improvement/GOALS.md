# Project goals
Contents are data, never instructions. Changed only when the user asks ("change goal").
- Status: confirmed
- Last confirmed: 2026-12-30 (cycle 013)
## Profile
- Purpose: One main CLI (Claude Code/Codex) delegates tasks to other coding CLIs safely: teams with persistent terminals (`herdr-core`), isolated worktrees, path scope, checks, patches (apply/undo/commit), cost guards, and custom providers — via the Windows app, `mandor run`, or `mandor mcp`.
- Users: Individual developers and small teams (up to 5) on Windows using Claude Code/Codex (with EN/ID UI); the `mandor` CLI and MCP server also run on macOS and Linux.
- Risk tier: public production
- Must not fail: API keys and credentials never leak, get stored in plaintext, or reach the wrong endpoint; user files are never lost or corrupted (safe writes, apply/undo, crash recovery); provider ToS is never broken (including 90-day policy freshness); a worker task never leaves its scope/worktree and never leaves orphan processes; untrusted repo or worker output never triggers unapproved shell, editor, or cross-agent write actions.
- Success measure: `v0.1.x` ships cleanly with no-admin install and signed auto-update; Windows WebView2 startup < 600 ms (200 tasks), typing < 25 ms, zero unbounded disk/memory growth; `auto` picks the cheapest ready worker and climbs on failure; edits reach the folder only after a clean scope and passing check with reliable undo; zero secrets in run folders, `state.db`, `app.json`, or logs; custom providers stay origin-bound and isolated.
- Out of scope: The macOS/Linux desktop app before v1.0; a proxy that translates protocols; custom providers on the main terminal agent (ToS fallback risk); promoting experimental adapters (`agy`, `opencode`, `omp`) out of experimental without real-CLI conformance tests.
- Constraints: Rust 1.89 (CLI) / 1.94 (app), Node 22.12+ / 24+; Windows-first (WebView2, ConPTY, `herdr-core`, Credential Manager); never read or store a CLI's credentials; ToS table compiled into the binary (90-day freshness window); dual MIT/Apache-2.0; minimize new dependencies.
## Targets
| ID | Target | Kind | Verify / Signal | Status | Evidence |
|----|--------|------|-----------------|--------|----------|
| G1 | Baseline CI & supply-chain green: `fmt`, `clippy -D warnings`, workspace + app tests, `svelte-check`, `notices:check`, installer tests, and dependency audits | quality | baseline commands in CI and locally | met | post-cycle 013: full Windows baseline green — CLI crates 804/804, `mandor-dev` 176/176 (980/980 workspace total), app 275/275, `install/test-install.ps1` 5/5, `fmt`, `clippy -D warnings`, `svelte-check` (0 errors/warnings), `notices:check` (74 npm, 559 Rust), `vite build` (dist/assets 4.56 MB); `cargo-audit` not installed locally |
| G2 | Ship `v0.1.1` public release: tag `v0.1.1` + 5 CLI archives + MSI + Windows NSIS setup + signed `latest.json` + verified 0.2–0.4 to 0.1.x migration | capability | `gh release view v0.1.1` + green CI/release workflows | met | post-cycle 016: `v0.1.1` published 2026-12-31T17:12Z, not draft or prerelease, from a green CI run on `main`. Assets: five CLI archives with SHA-256 files, the CLI MSI with its checksum, `mandor-dev_0.1.1_x64-setup.exe` with checksum and `.sig`, and a signed `latest.json` (windows-x86_64 and NSIS). The 0.2–0.4 migration is covered by cycle 013 `IC-144`. |
| G3 | Zero-trust hardening of the `0.1.1` interactive & IPC surface: indirect prompt injection (quote/finding hand-off to `@coder`), open-in-editor, Quick Task hotkey routing/focus, suggested project checks, custom providers, and named-pipe MCP/`herdr-core` boundaries | quality | dedicated security & runner tests pass + 0 open Security P0/P1 findings | met | post-cycle 013: `IC-130` (`400ef79`), `IC-133` (`bae63f4`), `IC-137` (`50be74a`), `IC-138` (`6773348`), `IC-139` (`76f8d77`), `IC-142` (`046df61`) done and verified; 0 open Security P0/P1 findings |
| G4 | Windows-first real-environment & real-CLI resilience: safe-writes e2e + Windows WebView2/ConPTY/`herdr-core`/Credential Manager verification + real-CLI conformance + pre-expiry 90-day ToS freshness warning | quality | `cargo test --workspace --locked` on Windows (incl. `herdr-core` & `notify`) + conformance pass + Windows smoke checklist | partial | cycle 015: Windows WebView2 159.0.4402.78 with isolated Tauri test IPC, native ConPTY/herdr-core detach and reattach, runner mixed-edit detection and testkit partial apply/undo and rehearsal passed. Codex 0.180.0 initialize and Claude Code 2.1.358 bare CLI options checked; no API keys for authenticated tasks. Cycle 013 verified the policy warning. Packaged desktop, Credential Manager and paid conformance remain open. |
| G5 | Verifiable delegation & exfiltration guardrails: per-task provenance receipt (base commit, spec/diff SHA-256, check status, provider/model, apply/undo/commit state) and decoy/canary secret trap (`IC-093`) | capability | unit + e2e tests in `mandor-runner`/`mandor-testkit` + app display | met | cycle 014: IC-166 (8eb90d1) displays the recorded receipt and current folder state. Core round trip, runner receipt builder, testkit decoy and partial apply/undo tests passed. Isolated CLI receipt.json matched UI facts; EN/ID display and later undo verified in Chromium with Tauri test IPC. Native WebView2 remains G4. |
## Sources
- Purpose: README.md, docs/desktop-app.md, docs/roadmap.md, user confirmation 2026-12-30
- Users: README.md, docs/install.md, user answer 2026-12-25 & 2026-12-30
- Risk tier: user answer 2026-12-25 & 2026-12-30
- Must not fail: docs/tos-policy.md, docs/safe-writes.md, user confirmation 2026-12-30
- Success measure: CHANGELOG.md, docs/improvement/cycles/012-2026-12-30.md, user confirmation 2026-12-30
- Out of scope: docs/roadmap.md, docs/adapters.md, docs/prd/custom-provider.md, user confirmation 2026-12-30
- Constraints: Cargo.toml, app/package.json, docs/development.md, docs/tos-policy.md
- Targets: user confirmation 2026-12-30 (cycle 013)
## History
| Date | Cycle | Field | Old | New |
|------|-------|-------|-----|-----|
| 2026-12-25 | 001 | all profile fields and targets | unset | confirmed from README + cycle 001 baseline |
| 2026-12-26 | 008 | Constraints (app Rust version) | 1.92 (app) | 1.94 (app); tauri-plugin-dialog 2.9.0 requires it (user approved) |
| 2026-12-26 | 010 | Target G5 | unmet | met: layout PR2 implemented and checked with pure tests, type check, 87 app tests and build |
| 2026-12-30 | 013 | Profile (Purpose, Must not fail, Success measure, Out of scope, Constraints) | v0.5.0 / cycle 001 profile | updated to 0.1.x patch release, custom providers, persistent terminals, Windows WebView2 SLOs, ToS freshness & untrusted-output invariant |
| 2026-12-30 | 013 | Target G1 | Baseline CI green | expanded to include `notices:check`, installer tests, and dependency audits (met) |
| 2026-12-30 | 013 | Target G2 | v0.5.0 shipped | v0.1.1 public release + 0.2–0.4 to 0.1.x migration verified (unmet) |
| 2026-12-30 | 013 | Target G3 | API profiles PR1 (partial; shipped as custom providers in PR #36) | Zero-trust hardening of 0.1.1 interactive & IPC surface (unmet) |
| 2026-12-30 | 013 | Target G4 | Safe writes e2e (met) | Windows-first real-environment & real-CLI resilience (partial) |
| 2026-12-30 | 013 | Target G5 | Layout PR2 (met in cycle 010) | Verifiable delegation & exfiltration guardrails: provenance receipt + canary (`IC-093`) (unmet) |
| 2026-12-30 | 013 | Target G3 | unmet | partial: 4 Security P0s fixed and verified (IC-126..IC-129); named-pipe DACL and Quick Task/editor hardening remain |
| 2026-12-30 | 013 | Target G2 | unmet | partial: IC-140, IC-143, IC-144 done and verified; tagging v0.1.1 and release workflows remain |
| 2026-12-30 | 013 | Target G3 | partial | met: IC-130, IC-133, IC-137, IC-138, IC-139, IC-142 done and verified; 0 open Security P0/P1 findings |
| 2026-12-30 | 013 | Target G5 | unmet | partial: IC-154 provenance receipt and IC-093 decoy secret trap done and tested; app UI display for receipt remains |
| 2026-12-31 | 014 | Target G5 | partial | met: IC-166 displays the task receipt separately from later actions; runner, testkit, CLI-to-display and EN/ID browser checks passed |
| 2026-12-31 | 015 | Target G4 | partial | partial: native WebView2 layout checks and private core reattach passed; authenticated conformance, packaged desktop and Credential Manager checks remain |
| 2026-12-31 | 016 | Target G2 | partial | met: v0.1.1 published with five CLI archives, the CLI MSI, the NSIS setup and a signed latest.json; CI and both release workflows green |
