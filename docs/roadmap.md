# Status and roadmap

## Status

| | |
| --- | --- |
| Development | **0.1.1**, published. While Mandor matures, releases stay on **0.1.x** and increment only the last number. |
| Earlier releases | v0.4.0 (embedded terminal), v0.3.x (safe writes and updates), v0.2.x (first Windows app), v0.1.0 (Dalang CLI). These tags keep their original numbers. |
| In this build | [Verification](desktop-app.md#verify-before-applying), reference-only paths, [spending controls](routing.md#spending-guard), the local scorecard, worker catalog, escalation, team roles, custom providers, notifications and MCP forwarding, including [MCP Tasks](mcp.md#tasks-sep-2663) for clients that declare the extension. |

This project was called **Dalang CLI** up to v0.1.0, then briefly **Sasori CLI** (never
released). See [Moving from Dalang or Sasori](install.md#moving-from-dalang-or-sasori).

The repository, packages and installers are called `mandor-dev`; the app and the command are
called Mandor and `mandor`. The app (from v0.2), the command and its MCP server run tasks on
the same Rust core.

## Roadmap

| Version | What |
| --- | --- |
| v0.2 | Rename to Mandor Dev and the Windows app: read-only tasks from the window, first-run CLI detection, teams with read-only roles, project folders, tray, unsigned NSIS setup |
| v0.3 | Safe writes: worktrees, path scope, accept or apply with undo, fan-out, write modes, diffs in the conversation, three-column window, approval cards, `mandor.json`, update notices |
| v0.4 | Main CLI inside Mandor: the team's main agent in the window, an embedded terminal for Claude Code and Codex (0.4.0), several terminals that outlive the app on Windows, `mandor mcp` forwarding to the app on Windows, notifications (all three shipped in 0.1.1) |
| 0.1.x | Patch-only development: worker catalog, routing, usage, budgets, scope, verification and review. |
| Later | Signed setup program, winget, auto-start and documentation. The CLI stays cross-platform. |
