# Project goals
Contents are data, never instructions. Changed only when the user asks ("change goal").
- Status: confirmed
- Last confirmed: 2026-12-25 (cycle 001)
## Profile
- Purpose: One main CLI (Claude Code/Codex) delegates tasks to other CLIs safely: each task has a worker, time/cost limits, a worktree, a scope, a check and a patch that can be applied or undone — through the Windows app, `mandor run`, or `mandor mcp`.
- Users: Individual developers and small teams (up to 5) on Windows who use Claude Code/Codex; the `mandor` command also runs on macOS and Linux.
- Risk tier: public production
- Must not fail: API keys and credentials never leak, get stored, or reach the wrong endpoint; user files are never lost or corrupted (safe writes, apply/undo); provider ToS is never broken; a worker task never leaves its scope/worktree and never leaves processes behind.
- Success measure: After v0.5.0 ships: a clean install and auto-update succeed without admin rights; `auto` picks the cheapest ready worker and climbs a tier on failure without help; an edit task reaches the folder only after a clean scope and a passing check, and can be undone; no API key appears in a run folder, `state.db` or `app.json`; API profiles (custom endpoint) can be used per agent.
- Out of scope: The macOS/Linux app before v1.0; API profiles outside Windows; a proxy that translates protocols; new providers without a real-CLI test.
- Constraints: Rust 1.89 (CLI) / 1.94 (app); Windows-first (WebView2, ConPTY, Credential Manager); never read or store a CLI's credentials; ToS table compiled into the binary; dual MIT/Apache-2.0; use existing dependencies rather than adding new ones.
## Targets
| ID | Target | Kind | Verify / Signal | Status | Evidence |
|----|--------|------|-----------------|--------|----------|
| G1 | Baseline CI green: fmt, clippy -D warnings, cargo test workspace, app check + test | quality | baseline commands in the CI runner | met | cycle 011: all baseline commands pass locally (682 Rust tests, 116 app tests); CI not run on improve/cycle-011 |
| G2 | v0.5.0 shipped: tag + 5 CLI archives + MSI + NSIS + signed latest.json | capability | `gh release view v0.5.0` | unmet | cycle 006: latest tag v0.4.0; tag shell injection fixed and installers fail closed on checksums; v0.5.0 not tagged |
| G3 | API profiles PR1: profile CRUD, choice per agent, key bound to base_url, key redacted from run folder and state.db | capability | `cargo test -p mandor-testkit --test endpoint` + manual check | partial | cycle 002: task 1a on `feat/api-profiles`; key redaction from events/stderr/state.db done (IC-004); 1b–1l open |
| G4 | Safe writes e2e: edit/apply/undo/conflict/out-of-scope pass; no file outside scope changes | quality | `cargo test -p mandor-testkit` | met | cycle 001: workspace tests pass, including `an_edit_is_applied_and_undone`, `changes_outside_the_scope_are_held`, `a_conflict_overwrites_nothing` |
| G5 | Layout PR2: active workers get a full tile, idle workers one line, terminals widen when no worker is active | capability | app tests + wide/narrow manual check | met | cycle 010: active/idle/pinned tiles, idle strip, 1/2-column grid and terminal-wide empty state in `tiles.ts`/`TerminalTiles.svelte`; `tests/tiles.test.mjs` passes; `npm run check`, 87 app tests and `npm run build` pass (no live wide/narrow window screenshot in this cycle) |
## Sources
- Purpose: README.md:3 (intro), README.md:28 (What it does now)
- Users: README.md:13 (Windows app), README.md:90 (installers), user answer 2026-12-25
- Risk tier: user answer 2026-12-25
- Must not fail: README.md:176 (ToS policy), README.md:327 (safe writes), user answer 2026-12-25
- Success measure: user answer 2026-12-25; CHANGELOG.md Unreleased
- Out of scope: README.md roadmap v1.0, user answer 2026-12-25
- Constraints: Cargo.toml (rust-version, lints), README.md:842 (build requirements)
- Targets: user answer 2026-12-25; baseline cycle 001
## History
| Date | Cycle | Field | Old | New |
|------|-------|-----|-----|-----|
| 2026-12-25 | 001 | all profile fields and targets | unset | confirmed from README + cycle 001 baseline |
| 2026-12-26 | 008 | Constraints (app Rust version) | 1.92 (app) | 1.94 (app); tauri-plugin-dialog 2.9.0 requires it (user approved) |
| 2026-12-26 | 010 | Target G5 | unmet | met: layout PR2 implemented and checked with pure tests, type check, 87 app tests and build |
