# Development

How the code is laid out, how to build and test it, and how a release is made.

## Workspace

| Crate | Role |
| --- | --- |
| `mandor-core` | Task spec, events, result, error kinds and exit codes, ToS policy, prompt template. No IO. |
| `mandor-adapters` | One adapter per CLI (Claude Code, Codex, Antigravity, OpenCode, omp): build the command, decode the JSONL. No IO. |
| `mandor-proc` | Spawn, watch, time limits, stop the process tree. |
| `mandor-store` | `state.db`: task index, run log, token use. |
| `mandor-runner` | The flow of one task, shared by `mandor run`, the MCP server and the app, including worktrees, the accept check, apply and undo. |
| `mandor-mcp` | The MCP server (rmcp). |
| `mandor-term` | The terminal panel: Claude Code or Codex in a pseudo-terminal (ConPTY on Windows), in Mandor's own herdr-core session or in the app's process, with the session's environment. |
| `mandor-cli` | The `mandor` binary. |
| `mandor-testkit` | Test worker and fake CLIs. |
| `mandor-dev` (`app/src-tauri`) | The desktop app (`mandor-dev.exe`): Tauri 2 window, tray and the commands the window calls, and its helper `mandor-terminal.exe`, which starts the CLI inside a terminal. The window itself is Svelte 5 + TypeScript in `app/src`. |

None of the crates is published to crates.io (the name `mandor` there belongs to another
project); Mandor ships as release binaries.

The command needs Rust 1.89 or newer (rusqlite 0.44); the desktop app needs Rust 1.94
(tauri-plugin-dialog 2.9) and Node.js 22.12 or 24 or newer (Node 23 is not supported; Vite 8 and
rolldown need 22.12, and the window tests import TypeScript with
`--experimental-strip-types`).

### Building the desktop app

```sh
cd app
npm ci
npm run terminal-runtime                  # once, Windows x64: fetches herdr-core for the terminals
cargo build -p mandor-dev                 # the terminals' helper; `tauri dev` builds the app only
npm run tauri dev                         # window with live reload
npm run tauri build -- --bundles nsis -- --locked     # Windows: target/release/bundle/nsis/Mandor_<version>_x64-setup.exe
```

Without `terminal-runtime` and `cargo build` the app works too, but its terminals end with Mandor.
`terminal-runtime` checks the download against SHA-256 values in the script; `tauri build` runs
it by itself.

On Linux the app also needs the WebKitGTK packages that Tauri lists
(`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`).

## Testing

```sh
cargo test --workspace --exclude mandor-dev
```

CI runs format, clippy and tests on Windows and Linux, plus a Rust 1.89 MSRV check for the
CLI crates. On macOS, clippy and the tests run once a day and when the CI workflow is started
by hand, not on every push. The window checks run on Node 22.12.0 (the floor in `app/package.json`)
and Node 24, and the installers have their own offline tests on Linux and Windows. The
Windows app job pins Node 22.12.0 and a separate Windows job checks the app crate on Rust
1.94. The app job also runs clippy on the app and builds the NSIS setup program, which it
keeps as the `mandor-dev-windows-installer` workflow artifact for 14 days. Tests use
fake worker binaries, so they need no API key. On Windows, one test runs against the real
herdr-core in a session of its own, when `npm run terminal-runtime` has fetched it. The MCP
tests drive the server through an in-memory transport: Claude Code and Codex ask each other for
a review against the fakes. Decoder fixtures in `fixtures/` are mostly synthetic (built from the
official docs); see `fixtures/README.md`.

To test against the real CLIs, add the repository secrets `ANTHROPIC_API_KEY` and
`CODEX_API_KEY` and run the **Conformance (real CLIs)** workflow by hand. It spends a little
API credit per run.

## Process supervision

No process of a worker's tree outlives its task. On Unix the worker leads a new process
group; on Windows it runs in a Job Object that kills everything when it closes. A stop
sends SIGINT (Unix) or CTRL_BREAK (Windows) to the group first, then kills the whole tree
after the grace period. Prompts go on stdin, never in arguments, so user text never meets
the Windows `.cmd` argument rules (CVE-2024-24576).

On Windows the computer does not go to sleep on its own while a worker, setup command or check
runs. The screen may still turn off, and the computer may sleep while a worker waits for your
approval.

## Release binaries

[dist](https://github.com/axodotdev/cargo-dist) (`dist-workspace.toml`,
`.github/workflows/release.yml`) builds `mandor` for Linux (x86_64, arm64), macOS (Intel,
Apple silicon) and Windows (x86_64), plus a Windows MSI. The one-line installers live in
`install/` and download from the GitHub Release.

- Every pull request builds all five binaries and keeps them as workflow artifacts; no
  GitHub Release is made.
- Pushing a 0.1.x version tag (for example `v0.1.1`, matching the version in `Cargo.toml`) builds them again
  and publishes a GitHub Release with the archives, checksums and installers. The release
  notes come from the matching section of `CHANGELOG.md`.
- `install/install.sh` and `install/install.ps1` read the release from the GitHub API and
  download the `mandor-cli-<target>` archive. `gh release download <tag> -R
  kele-dev/mandor-dev` also works.
- The Windows desktop app is built by its own workflow, **App release**
  (`.github/workflows/app-release.yml`), on the same version tag. It builds the per-user
  NSIS setup program on a Windows runner, names it `mandor-dev_<version>_x64-setup.exe`,
  and adds it with a `.sha256` file to the GitHub Release that dist creates. dist keeps
  building the `mandor` command for every platform. The tag must match the version in
  `Cargo.toml`, or the app workflow stops.
- **Update notices.** When the repository has the secret `TAURI_SIGNING_PRIVATE_KEY`
  (plus `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has a password) and
  `plugins > updater > pubkey` in `app/src-tauri/tauri.conf.json` holds the matching public
  key, App release signs the setup program and adds `mandor-dev_<version>_x64-setup.exe.sig`
  and `latest.json` to the release. Installed copies read
  `releases/latest/download/latest.json`, and the updater accepts only a setup program
  signed with that key for exactly the version announced. Without the secret or the public
  key, the setup program is still added to the release, but the run fails so the missing
  update files are noticed; re-run it after adding the secret. Make the key pair once with
  `npx tauri signer generate -w <file>` (in `app/`); keep the
  private key and its password out of the repository.

## Third-party licenses

Mandor also includes third-party Rust crates in its binaries and third-party npm packages
in the desktop window, under their own licenses (MIT, Apache-2.0, ISC, BSD-3-Clause and
others); their texts are in
[app/public/THIRD_PARTY_NOTICES.txt](../app/public/THIRD_PARTY_NOTICES.txt), which `npm run
notices` in `app/` writes; CI runs `npm run notices:check` to catch drift. The layout of the window takes ideas from T3 Code
(github.com/pingdotgg/t3code, MIT); no code, name or artwork of it is used.

The Windows setup program also installs two unchanged programs of other projects for the
terminals: herdr-core (Apache-2.0) and Microsoft's ConPTY (MIT). Their license texts are in the
`licenses` folder of the installation.
