# Terminals that report, sit side by side and outlive the window

## Goal

On Windows x64, the **Terminal** tab

- **B4** shows what each agent is doing (working, waiting for the user, done), from the agent's own report;
- **B6** holds up to four terminals per folder, opened with `+` for the team's Claude Code and Codex agents;
- **B5** keeps the agents running when Mandor is closed, crashes or is updated, and shows them again at the
  next start. A private herdr-core session (`hc`, Apache-2.0, 0.1.23) owns the terminals.

They are built in the order B4, B6, B5: the list of terminals per folder from B6 is what B5 brings back.

## Non-goals

- The user's own herdr session. Mandor never lists, reads or changes it, and does not show its own there.
- Workers. They stay in Mandor's runner (limits, price, undo).
- Terminals after signing out or restarting Windows, and terminals that ended while Mandor was closed.
- Notifications for terminals, a state per folder in the sidebar, a settings switch, macOS and Linux engines.
- Moving or renaming tiles.

## Decisions

Assumptions the user has seen as recommendations but not answered: **D1** and **D2**.

- **D1. A private session.** Own pipe name, state and config under `<data>/terminal`, `HC_SESSION=mandor`. Pipe names
  can be listed by other accounts of the computer, so every new core gets a new random name: a successful stop
  deletes the name. After a crash it stays, because herdr-core's holder process is found by it.
- **D2. Quit asks.** With a running terminal, Quit offers: do not quit, leave them running, end them. Closing
  the window still hides Mandor to the tray while something runs.
- **D3. The rules of the panel stay.** Mandor types nothing, presses no Enter and does not read the screen.
  The one thing it reads is the status report (OSC 7501) that a program sends about itself. herdr-core keeps
  the screen of a running terminal in memory so that a new window can draw it. When a program ends, the core writes the
  last screen to `terminal/state` and deletes it at once; its registry there holds the title, folder, arguments and
  status messages of running terminals.
  Only these methods of herdr-core are called: `hello`, `terminal.run`, `terminal.attach`, `terminal.list`,
  `terminal.kill`; never `send`, `keys` or a screen read. Its config has `notes = false` (it then types
  nothing on its own), and every terminal is started with `rm`, `no_parent` and `no_notify`.
- **D4. The in-process terminal stays as the fallback**: runtime files missing, core or helper cannot start,
  another system. Such a terminal ends with Mandor, and its bar says so with the reason.
- **D5. Supply.** `app/scripts/terminal-runtime.mjs` downloads the official herdr-core build, checks pinned
  SHA-256 values and lays the files out under `app/src-tauri/runtime/` (not in git) exactly as in the install
  folder. `bundle.resources` maps that folder, so `cargo build` on a fresh clone works without the download
  (only the committed notice is there) and an installer build fetches it first.
- **D6. Microsoft's ConPTY beside `mandor-dev.exe`.** portable-pty 0.9 loads `conpty.dll` by bare name before
  the one of Windows. Beside the exe it wins over any file planted on PATH, and it passes the answer to the
  status query, which Windows' own ConPTY swallows. herdr-core gets a copy of the same two files.
- **D7. A helper program, `mandor-terminal.exe`** (console subsystem; the GUI program cannot sit in a
  pseudo-console). `run` builds the environment and starts the CLI, `mcp` serves the MCP tools, `remove`
  cleans up at uninstall. It exists because herdr-core writes a terminal's `env` to a file in plain text and
  refreshes the environment from the registry for every program, so neither can carry or remove a key.
- **D8. Running copies.** Programs that outlive Mandor run from `<data>/terminal/bin-<key>/`, never from the
  install folder, because an installer cannot overwrite a running program. The installer only closes
  `mandor-dev.exe`.
- **D9. Keys.** A terminal gets the stored key of its own CLI and only with the API key login. Today every
  stored key goes into every terminal; that is fixed for both engines. No key is ever in an argument, in
  `terminal.run`, in a file or in the environment of the core.
- **D10. Limits, checked in Rust.** At most 4 running terminals per folder. Until 2026-12-27 a second running
  terminal with the Codex subscription was refused too. The owner dropped that: the Codex docs forbid sharing one
  `auth.json` between concurrent jobs on their CI/CD page only, and say nothing against several normal sessions on
  one computer. Tasks that Mandor starts itself still run one at a time per subscription login.
- **D11. Agents.** The main agent (more than once) and helpers whose CLI is Claude Code or Codex and that use
  no custom provider. The terminal passes the agent's login and model (`--model`), not its role. Only the
  main agent's terminal gets the MCP link.
- **D12. No tasks past the folder rules.** Only the app knows a folder's write mode ("Read only", "the user decides") and
  its team. `mandor mcp` runs a task by itself when it cannot reach the app; for an agent whose terminal outlives Mandor that
  would be a way around those rules. So `mandor-terminal mcp` works through the app only: while Mandor is closed it still
  answers `mandor_workers`, `mandor_result` and `mandor_cancel`, and refuses the rest with the reason. The next call after a
  new start of Mandor reaches it by itself.
- **D13. Look.** The user chose the direction of T3 Code (neutral black, thin lines, one accent) with Mandor's amber, and the
  antislop rules from the start. This change uses the tokens of `app.css` and adds none. The new colors for every
  screen, with a `DESIGN.md`, are a change of their own after this one.

This replaces decision 7 of PR 3 in `api-profiles-terminals-layout.md` ("not restored after a restart") and
the second half of its acceptance 2 ("quitting the app ends all of them"); the rest of PR 3 holds.

## Facts about herdr-core 0.1.23 (checked with a private session)

- Protocol: connect to the pipe, send
  `{"jsonrpc":"2.0","id":1,"method":"hello","params":{"framed":true,"generation":1}}\n`, read one JSON line
  whose `result` has `version` and `generation`. After that both sides send frames:
  `[channel u32 LE][kind u8][length u32 LE][payload]`, payload at most 16 MiB.
  Kinds: 0 DATA, 1 CREDIT (u32 LE, bytes consumed), 2 CLOSE (JSON), 3 RESIZE (u16 LE cols, u16 LE rows).
  Unknown kinds are ignored. Channel 0 DATA is one JSON-RPC message; other channels carry a terminal.
- A stream starts with 256 KiB of credit; the viewer must send CREDIT for every DATA it took. Input DATA
  needs no credit. A pipe opened for synchronous I/O deadlocks: use tokio's pipe client.
- An error is `{"code":…,"message":…,"data":{"kind":"not_found","hint":…}}`.
- `terminal.run` params: `argv`, `cwd`, `env{}`, `labels{}`, `size{cols,rows}`, `display{fg,bg,cursor,cell}`
  (`#rrggbb`, `cell` null), `no_parent`, `no_notify`, `rm`. `env` overrides the refreshed environment, any
  case of `PATH` included. The result is a record: `address` ("t7"), `state` ("live"), `cols`, `rows`,
  `labels`, `created_ms`, `cwd`, `pid`, … Label keys may not be empty or contain `=`.
- `terminal.attach` params: `terminal`, `cols`, `rows`, `history` (lines), `display`; the result has
  `channel`. The first paint brings back the screen, the history and the last status report. The program is
  resized to the viewer's size. Without a viewer it gets the core's headless size, 200 columns by 120 rows
  (one value for the whole session), so a program that Mandor left behind redraws when its tab is opened again.
- `terminal.list` params `{}`; the result has `terminals`, a list of such records.
- `terminal.kill` on a terminal with `rm` ends it and may answer with the error kind `not_found`: success.
- `display` may be left out but not be null, in `run` and in `attach`.
- When the core process dies, its holder process keeps the programs and starts the core again after 3 s, on the same
  pipe name. With the core down, `server stop` says that no core runs and leaves the programs alone.
- `terminal.run` may take 25 s when the core has to start its holder; a client that gives up does not cancel it.
- CLOSE from the core: `{"exit_code":7,"finished_ms":…,"reason":"exited","signal":null}`. A viewer that
  closes its connection only detaches.
- With `rm: true` the record and the screen are gone right after the exit, so a program that ends before
  the attach is lost with its output.
- `herdr-core.exe server start|stop` return in 0.1 s; `stop` ends every program of that session. Both need
  the variables of the session. The core leaves the job of its caller.
- A program in a terminal gets `HC_*`, `OSC7577_TOKEN`, `TERM_PROGRAM*`, `PWD` and the core's `XDG_*`.
- The core answers the status query and removes it from the stream; the window sees only reports.

## Layout

Install folder (and `target/<profile>`), with the source under `app/src-tauri/runtime/` for all but the
first two:

| File | From |
| --- | --- |
| `mandor-dev.exe` | the app |
| `mandor-terminal.exe` | second binary of the app crate |
| `conpty.dll`, `x64/OpenConsole.exe` | herdr-core zip, `conpty/` (Microsoft, MIT) |
| `runtime/herdr-core.exe` | herdr-core zip (Apache-2.0) |
| `licenses/README.txt` | committed: what these programs are, versions, sources, licenses |
| `licenses/herdr-core/{LICENSE,THIRD-PARTY-NOTICES.txt}`, `licenses/conpty/{LICENSE.txt,NOTICE.md}` | herdr-core zip |

Data folder:

| Path | Content |
| --- | --- |
| `terminal/pipe` | the pipe name, `\\.\pipe\mandor-terminal-<32 hex>`, made for each new core and deleted after a successful stop |
| `terminal/bin-<16 hex>/` | `herdr-core.exe`, `conpty/conpty.dll`, `conpty/x64/OpenConsole.exe`, `mandor-terminal.exe` |
| `terminal/config/herdr-core/config.toml` | `notes = false` |
| `terminal/state/` | written by herdr-core |
| `terminal/mcp.json` | the `--mcp-config` file whose command is the copy of `mandor-terminal.exe` |

## Tasks

Each task lists all files it may touch. Texts in the window need `t("English", "Indonesia")`, texts in Rust
`tr!`/`tr`. Comments say why, not what. No new dependency beyond those named. No task commits.

Every task ends with its checks, all green. Rust: `cargo fmt --all --check`, then for each crate it touched
`cargo clippy -j 3 -p <crate> --all-targets --locked -- -D warnings` and `cargo test -j 3 -p <crate> --locked` with
`CARGO_INCREMENTAL=0` (`--locked` only when `Cargo.lock` is not in the task's list). Window, in `app/`:
`npm run check`, `npm test`. Existing tests change only where a signature or a named text changes.

### Batch 1: files, status words, keys

**T1. Fetch script.** Files: `app/scripts/terminal-runtime.mjs` (new), `app/src-tauri/runtime/licenses/README.txt`
(new), `.gitignore`, `app/package.json`, `app/src-tauri/tauri.conf.json`.

- Constants: version `0.1.23`; URL `https://releases.herdr.dev/core/0.1.23/herdr-core-windows-x86_64.zip`;
  zip SHA-256 `453e31fdb4827b087ae0e8e596e73882fe66be0d6c9e9d27afe4a90f8b31d723`; files, zip path → path
  under `runtime/`, SHA-256:

  | Zip | Target | SHA-256 |
  | --- | --- | --- |
  | `herdr-core.exe` | `runtime/herdr-core.exe` | `8694237ae5e205e4c625aa1dbb8d3eb232f4d14e8b718ef7015f276c53d0a50a` |
  | `conpty/conpty.dll` | `conpty.dll` | `39fba2713e2495117b1591ae8c32a3b904bea7aa66069cf7815e2844c76d75d8` |
  | `conpty/x64/OpenConsole.exe` | `x64/OpenConsole.exe` | `b7fd936c2668b87b9ecf7b3366dc6568afc1c6f981874cba3e955a1c35cf8160` |
  | `LICENSE` | `licenses/herdr-core/LICENSE` | `1eb85fc97224598dad1852b5d6483bbcf0aa8608790dcc657a5a2a761ae9c8c6` |
  | `THIRD-PARTY-NOTICES/herdr-core.txt` | `licenses/herdr-core/THIRD-PARTY-NOTICES.txt` | `1a4339a63739a1f8711dfd23b9744f7e6e892edb9d59addeeca8cd8ac2ce40b0` |
  | `THIRD-PARTY-NOTICES/Microsoft.Windows.Console.ConPTY-LICENSE.txt` | `licenses/conpty/LICENSE.txt` | `5d177f23ecfeb0ea8e050b6a5a16355e1ae9a0b286436ca8f83ed08b3795be6b` |
  | `THIRD-PARTY-NOTICES/Microsoft.Windows.Console.ConPTY-NOTICE.md` | `licenses/conpty/NOTICE.md` | `e7fbaadee6ab20c28b87730a510ee5f5815d8fb4bd88d1d54d282dc2a74c0726` |

- Steps: not Windows x64 → say so, exit 0. All targets present with the right hash → say so, exit 0, no
  network. Else download with `fetch` (120 s limit), check the zip's hash, extract into a fresh
  `mkdtemp` folder with `%SystemRoot%\System32\tar.exe -xf`, check every file's hash, copy into place,
  delete the temporary folder in `finally`. Any mismatch or failure → message, exit 1, nothing copied.
- `package.json`: `"terminal-runtime": "node scripts/terminal-runtime.mjs"`. `tauri.conf.json`:
  `beforeBuildCommand` = `npm run terminal-runtime && npm run build`, and in `bundle`:
  `"resources": { "runtime/": "./" }`.
- `.gitignore`: everything under `app/src-tauri/runtime/` except `licenses/README.txt`.
- Verify: run `npm run terminal-runtime` twice in `app/` (the second says the files are there);
  `git status --porcelain` lists no file of the runtime but the notice; `cargo build -p mandor-dev` puts
  `conpty.dll`, `x64/OpenConsole.exe` and `runtime/herdr-core.exe` into `target/debug`.

**T2. Status reports.** Files: `app/src/lib/agentstatus.ts` (new), `app/tests/agentstatus.test.mjs` (new).
Pure functions, imports with `.ts` as in `tiles.ts`.

```ts
export type AgentState = "idle" | "working" | "done" | "blocked" | "error";
export type BlockedKind = "permission" | "question" | "auth";
export interface AgentReport { state: AgentState; kind: BlockedKind | null }
/** Reports by id; the program's own record has the id "". */
export type AgentReports = ReadonlyMap<string, AgentReport>;
export const STATUS_ANSWER: string; // ESC ]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth ESC \
export function isStatusQuery(data: string): boolean;          // data === "?"
export function applyReport(reports: AgentReports, data: string): AgentReports;
export function activeReport(reports: AgentReports): AgentReport | null;
export function urgentReport(reports: (AgentReport | null)[]): AgentReport | null;
export function reportWords(r: AgentReport): string;
export function reportTone(r: AgentReport): Tone;               // Tone from tasks.ts
```

- `data` is the text after `7501;`: `key=value` parts joined by `:`; split each at its first `=`, ignore
  parts without `=` and unknown keys. Valid only when `state` is one of the five words or `clear`; else
  return the same map. `kind` counts only for `blocked` and only with a known word, else `null`.
- A report replaces the record with its `id` (default `""`). `clear` without an id empties the map, with
  one it removes that id and every id that starts with `<id>/`. At most 256 records: the oldest goes.
- `activeReport`: the record `""`, else the first `blocked` one, else `null`.
- `urgentReport`: the first in the order blocked, error, working, done, idle; `null` for none.
- Words (en / id) and tone: working "Working"/"Bekerja" accent; blocked+permission "Needs your
  permission"/"Butuh izinmu", blocked+question "Has a question for you"/"Bertanya kepadamu", blocked+auth "Needs
  you to sign in"/"Perlu kamu login", blocked "Waiting for you"/"Menunggumu", all warn; done
  "Done"/"Selesai" ok; idle "Ready"/"Siap" muted; error "Stopped with an error"/"Berhenti karena galat" bad.
- Tests cover each rule above with literal strings, one test in Indonesian.

**T3. The agent of a terminal.** Files: `crates/mandor-term/src/{plan.rs,lib.rs}`,
`crates/mandor-term/tests/indonesian.rs`, `app/src-tauri/src/terminal.rs`.

- `pub struct TermAgent { pub cli: CliId, pub auth: AuthMode, pub model: Option<String> }` (Debug, Clone,
  PartialEq, Eq), exported. `plan(agent: &TermAgent, host, cwd, cols, rows, mcp)` replaces the `cli` and
  `auth` arguments. A model that is not empty after trimming is checked with
  `mandor_core::spec::validate_model` and added last as `--model <name>`; an invalid one is the error
  `"Invalid model name: {}"` / `"Nama model tidak valid: {}"`.
- `plan` also removes the variables another terminal program left: names that start with `HC_`,
  `OSC7577_TOKEN`, `TERM_PROGRAM`, `TERM_PROGRAM_VERSION`.
- New texts, because helpers use it too: `"The terminal can only run Claude Code and Codex, not {}"` /
  `"Terminal baru bisa menjalankan Claude Code dan Codex, bukan {}"`; `"This agent uses an API key, but {} is
  not set. Save it in Settings > API key"` / `"Agen ini memakai API key, tapi {} belum ada. Simpan di
  Pengaturan > API key"`.
- `terminal.rs` passes the main agent's `cli`, `auth` and `model`. The doc comment of the crate says that
  the window reads the status report and nothing else (D3).
- Tests: existing ones adapted to the signature only; new: model added for both CLIs, invalid model refused,
  the four variable names removed.

**T4. Keys per CLI.** Files: `app/src-tauri/src/{keys.rs,engine.rs,terminal.rs}`.

- `keys.rs`: `pub(crate) fn apply_cli(host: &mut HostEnv, cli: CliId)`, which sets the stored keys of
  `adapter_for(cli).api_key_vars()` where the environment has none; the inner function takes `&dyn KeyStore`
  and shares its loop with `apply_from`.
- `engine.rs`: `pub(crate) fn session_env(cli: CliId, auth: AuthMode) -> HostEnv` = `HostEnv::from_process()`,
  plus `apply_cli` only for `AuthMode::ApiKey`.
- Test in `keys.rs` with the in-memory store holding a key for every variable: Claude Code gets only its own,
  a variable set in the environment wins.

### Batch 2: several terminals, with their status

**T5. Many terminals in Rust.** Files: `app/src-tauri/src/{terminal.rs,indonesian.rs}`.

- `terminal_open(state, project, agent: String, cols, rows, on_event)`. `agent` is the stored name: `utama`
  or a helper's mention, resolved with `team::resolve_mention`. Unknown → `"The team has no agent {name}"` /
  `"Tim tidak punya agen {name}"`. Custom provider → `"An agent with a custom provider cannot run in the
  terminal"` / `"Agen dengan provider kustom belum bisa jalan di terminal"`.
- The hub keeps `Session { project, agent: String, who: TermAgent, terminal }` per id.
- `fn admit<'a>(running: impl Iterator<Item = (&'a str, &'a TermAgent)>, project: &str, who: &TermAgent) ->
  Result<(), String>` applies D10 to the sessions that have not exited. Texts: `"This folder already has 4
  terminals. Close one first."` / `"Folder ini sudah punya 4 terminal. Tutup salah satu dulu."`; `"A terminal
  in {folder} already uses the Codex subscription, and that login serves one at a time. Close it or use an
  API key."` / `"Terminal di {folder} sudah memakai langganan Codex, dan login itu hanya untuk satu
  sekaligus. Tutup dulu atau pakai API key."`
- The MCP link goes only to the agent `utama`.
- `TermInfo { id, project, agent, cli, cli_name, auth, cols, rows, survives: bool, note: Option<String> }`; in this
  batch `survives` is false and `note` is `None`.
- Unit tests for `admit` (fourth allowed, fifth refused, other folder allowed, second Codex subscription
  refused across folders, Codex with an API key allowed) and for resolving agents.

**T6a. Rules of the terminal list.** Files: `app/src/lib/terminals.ts` (new), `app/tests/terminals.test.mjs` (new). Pure
functions, imports with `.ts` as in `tiles.ts`:

- `MAX_TERMINALS = 4`; `terminalAgents(team: Team | null, mentions: string[])` → `{agent, cli}[]`, the main agent
  (`utama`) first, then the helpers by their mention, only `claude` and `codex` without a provider;
  `terminalNames(agents: string[]): string[]` → `@main`, `@main 2`, `@reviewer` with `mentionLabel`;
  `terminalColumns(count, width): 1 | 2` → 2 when `count > 1` and `width >= 760`. Tests for each.

**T6b. The window** (one task, the files depend on each other). Files: `app/src/lib/Terminals.svelte` (new),
`app/src/lib/{termstate.svelte.ts,terminal.svelte.ts,TerminalView.svelte,TerminalTiles.svelte,Conversation.svelte,store.svelte.ts}`,
`app/src/App.svelte`.

- `termstate.svelte.ts`: `termStatus: Record<number, TermStatus>` by a key of this window (a counter);
  `TermStatus` gains `project`, `agent`, `report: AgentReport | null`, `survives`, `note`. Helpers
  `termKeys(project)` (ascending), `termRunning(project)` (one of them starts or runs), `termReport(project)`
  (`urgentReport` of its running terminals).
- `terminal.svelte.ts`: `open(project, agent): number` makes the session, `show(key, host)` puts it in the page: the first
  time it opens xterm, fits it and starts the program with that size; later the tile's ResizeObserver fits it, so that coming
  back to the tab does not resize a program. Further `fit(key)`, `focus(key)`, `last(project)`
  (the key that had the focus last, else the first), `restart(key, host)` (same key, the tile keeps its place),
  `close(key)`, `dropFailed()`. Only `focus` moves the focus: a program that starts or ends does not take it. `onData` is
  registered when the session is made; what comes before the id is known is queued and sent in order.
  `term.parser.registerOscHandler(7501, …)` answers a query with `term.input(STATUS_ANSWER, false)` and applies a report;
  the reports are gone when the program ends or restarts. The module comment names this one thing the window reads (D3).
- `Terminals.svelte` (`{project}`): starts `utama` when it appears and the folder has none, then focuses `last(project)`. A
  grid with `terminalColumns` of its own width, where an odd last tile spans both columns, tiles at least 160 px high, with
  a line between them as in `TerminalTiles.svelte`. With none open: `"No terminal is open."` / `"Belum ada terminal yang
  terbuka."` and one button per agent of `terminalAgents` ("@reviewer · Codex"), or, when the team has none, `"This team has no
  agent that can run in a terminal (Claude Code or Codex)."` / `"Tim ini tidak punya agen yang bisa jalan di terminal (Claude Code atau
  Codex)."`. Loaded by `TerminalTiles.svelte` in the place of `TerminalView`; there only the divider's label changes, to
  `"Width of the terminals"` / `"Lebar terminal"`.
- `+` is a native `<select>` with the label `"Open another terminal"` / `"Buka terminal lain"` in the bar of the first tile: the
  placeholder `+ Terminal`, then the agents. Left out without agents, disabled with four tiles and then titled with the text of
  T5. Choosing one opens and focuses it and puts the placeholder back. A closed select takes arrows and letters as a
  choice at once, which would start an agent by accident: arrows only open the list (`showPicker?.()`), letters do nothing.
- `TerminalView.svelte` (`{termKey, name, alone, extra?: Snippet}`): a bar with the name, CLI and login, a `Badge` with the report
  (dot while working), the exit text, a muted `"ends with Mandor"` / `"berakhir bersama Mandor"` with the note as title when `note` is set,
  `extra`, restart, and close (an icon button, label `"End and close {name}"` / `"Akhiri dan tutup {name}"`). The bar is one line and keeps its height
  when the report changes, because the terminal below is fit to the rest: texts shrink with an ellipsis and have their full text as
  title; name, badge and buttons keep their size. Alone, it shows today's hint; with more, one line above the grid says `"Same folder: two agents can change
  the same file."` / `"Foldernya sama: dua agen bisa mengubah file yang sama."`. The bar of the tile with the focus has an accent border
  (`:focus-within`).
- `store.svelte.ts`: a getter `terminalReady` (a team, or the open folder has terminals) for the tab, its keys, its panel and Ctrl+`. `dropFailed` as before.
  `forgetProject` is refused while `termRunning(path)` (`"Close this folder's terminals first."` / `"Tutup dulu terminal folder ini."`) and
  closes the ended ones after the folder is forgotten.
- `Conversation.svelte`: the dot on the tab takes the tone of `termReport` (ok when there is none), the title and the screen-reader text say its
  words. The title is `"This folder's agents in terminals, you do the typing (Ctrl+`)"` / `"Agen folder ini di terminal, kamu yang mengetik (Ctrl+`)"`. When
  `terminalReady` turns false, `centerTab` goes back to `chat`.
- Verify also with `npm run build`.

### Batch 3: the engine, not connected yet

**T7. Protocol client.** Files: `crates/mandor-term/src/{link.rs (new),lib.rs}`, `crates/mandor-term/Cargo.toml`,
`crates/mandor-term/tests/link.rs` (new), `Cargo.lock`.

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError { pub kind: String, pub message: String } // "io", "timeout", "generation", else the core's kind
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Colors { pub fg: String, pub bg: String, pub cursor: String }
#[derive(Debug, Clone)]
pub struct CoreRun { pub argv: Vec<String>, pub cwd: PathBuf, pub env: BTreeMap<String, String>,
                     pub labels: BTreeMap<String, String>, pub cols: u16, pub rows: u16, pub colors: Option<Colors> }
#[derive(Debug, Clone, Deserialize)]
pub struct CoreTerminal { pub address: String, pub state: String, pub cols: u16, pub rows: u16,
                          #[serde(default)] pub labels: BTreeMap<String, String>, #[serde(default)] pub created_ms: i64 }
pub struct Link { /* stream, next id, frames that came early */ pub version: String }
impl Link {
    pub async fn connect(name: &str) -> Result<Link, CoreError>;
    pub async fn run(&mut self, run: &CoreRun) -> Result<CoreTerminal, CoreError>;
    pub async fn live(&mut self) -> Result<Vec<CoreTerminal>, CoreError>; // state == "live"
    pub async fn kill(&mut self, address: &str) -> Result<(), CoreError>; // kind "not_found" is Ok
    pub async fn attach<O, X>(self, address: &str, cols: u16, rows: u16, colors: Option<&Colors>,
                              on_output: O, on_end: X) -> Result<CoreView, CoreError>
        where O: FnMut(String) + Send + 'static, X: FnOnce(ViewEnd) + Send + 'static;
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewEnd { Exited(Option<u32>), Lost } // Lost: the connection ended, the program may still run
pub struct CoreView { /* sender, two tasks */ } // Drop aborts the tasks: the program runs on
impl CoreView { pub fn write_input(&self, &[u8]) -> Result<(), String>; pub fn resize(&self, u16, u16) -> Result<(), String>; }
```

- The stream is tokio's `NamedPipeClient` on Windows and `UnixStream` elsewhere, chosen in one `open`
  function, so that nothing else needs `cfg`. `ERROR_PIPE_BUSY` (231) is retried for 2 s. The hello line has 3 s and
  at most 1 MiB, a call 15 s, `run` 40 s. A generation other than 1 is the error `generation`.
- `run` always sends `rm: true, no_parent: true, no_notify: true`. Without colors, `run` and `attach` leave `display` out.
- `call` keeps frames of other channels that arrive before its answer; `attach` hands them to the reader
  first. `history` is 5000. The reader task: DATA → queue CREDIT, `Utf8Carry` → `on_output`; CLOSE → rest of the
  carry, exited flag, `on_end(Exited(exit_code))` (a negative code as its 32-bit pattern, null as `None`; the core sends CLOSE only
  when the program has ended); an ended pipe or a broken frame → `on_end(Lost)`, the exited flag stays false. `on_end` is called once.
  A writer task takes frames from an unbounded channel. A frame over 16 MiB is an error.
- `write_input` and `resize` keep the limits and texts of `Terminal` (`MAX_INPUT_BYTES`, `clamp_size`).
- Dependencies: `tokio` (`net`, `io-util`, `rt`, `sync`, `time`), `serde`, `serde_json`; dev: `tokio` with
  `macros`, `rt-multi-thread`.
- Tests against a fake core in the same process (named pipe server on Windows, `UnixListener` elsewhere): the
  request of `run` with its three flags, attach, output split inside a character, credit equal to the bytes sent, input and resize frames
  byte for byte, exit code, error kind, `not_found` on kill, wrong generation, an ended pipe, dropping the view.

**T8. The private core.** Files: `crates/mandor-term/src/{home.rs (new),lib.rs}`, `crates/mandor-term/Cargo.toml`,
`crates/mandor-term/tests/core.rs` (new), `Cargo.lock`.

```rust
/// The version `app/scripts/terminal-runtime.mjs` fetches.
pub const CORE_VERSION: &str = "0.1.23";
#[derive(Debug)] pub struct CoreHome { dir: PathBuf, install: PathBuf, starting: tokio::sync::Mutex<()> }
impl CoreHome {
    pub fn new(data_dir: &Path, install: &Path) -> Self;    // dir = <data>/terminal
    pub fn dir(&self) -> &Path;
    pub fn available(&self) -> bool;                         // the four source files exist
    pub fn programs(&self) -> io::Result<PathBuf>;           // bin-<key>, made when missing
    pub async fn running(&self) -> Option<Link>;             // never starts a core
    pub async fn ensure(&self) -> Result<Link, String>;      // starts one when needed
    pub async fn stop_if_idle(&self) -> Result<(), String>;
    pub async fn stop(&self) -> Result<(), String>;          // ends every terminal of the session
}
```

- `<key>`: 16 hex digits over the size and modification time of the four source files. `programs` copies
  into `bin-<key>.<pid>.tmp` and renames; when the target appeared meanwhile, that one is used. An existing folder is
  used only when all four files are there with the size of their source (antivirus may have taken one); else it is
  filled again.
- `ensure`, `stop` and `stop_if_idle` share the lock `starting`, so that they never overlap. `ensure`: a core that answers is used when its version is `CORE_VERSION` or it has live
  terminals; an idle one of another version is stopped first. To start: `programs()`, clean up, write the
  config, use the name in `terminal/pipe` or write a new random one (`getrandom`, already in the workspace), run
  `<bin>/herdr-core.exe server start`, connect (tried again for 3 s).
- Clean up before a start: remove another `bin-*` folder (and `*.tmp` ones) only when every `.exe` in it can be opened
  for writing. A running program refuses that; renaming the folder would not tell, Windows allows it.
- `stop`: no pipe file → nothing to do. Nobody answers on the name → `server start` from `programs()` first, because a holder may
  still keep programs, then `server stop`. A call that fails gives its stderr as the error. After a successful stop `terminal/pipe` is deleted. `stop_if_idle` does nothing
  when nobody answers or a terminal is live, else it is `stop`.
- Every `herdr-core.exe` call: 15 s limit, no console window (`CREATE_NO_WINDOW`), `env_clear`, then from
  Mandor's environment only `SystemRoot, windir, SystemDrive, ComSpec, PATHEXT, PATH, TEMP, TMP, USERPROFILE,
  LOCALAPPDATA, APPDATA, USERNAME, ProgramData, ProgramFiles, NUMBER_OF_PROCESSORS, PROCESSOR_ARCHITECTURE, OS`, plus
  `HC_SESSION=mandor`, `HC_SOCKET`, `XDG_STATE_HOME=<dir>/state`, `XDG_CONFIG_HOME=<dir>/config`. `server stop` uses the
  `herdr-core.exe` of the install folder. One function builds every command and sets those four variables; a call without them would
  reach the user's own herdr session, so a unit test checks the built commands.
- `running` returns `None` when the pipe file is missing, without touching anything. A name in the file counts only when it is
  one of ours (`\\.\pipe\mandor-terminal-` and 32 hex digits): a damaged file would block every start, and a foreign name would
  reach a session that is not Mandor's.
- `server stop` answers some milliseconds before the process of the core has ended (measured: 6 ms), so whoever deletes or
  overwrites `bin-<key>` right after `stop` tries for a few seconds.
- Tests: `programs` (copies once, a changed source gives another folder, an old one goes at the next start), the
  environment list holds no key variable, the script names the same version (`include_str!`). With the
  real core when `app/src-tauri/runtime/runtime/herdr-core.exe` exists, else print that it was skipped. The install folder of
  the test is a temporary one with copies of the runtime files and a dummy `mandor-terminal.exe`. Start; run `cmd.exe` with
  a marker; input; detach; attach again and see the marker; the program does not see `CARGO_MANIFEST_DIR`, which cargo sets
  for the test; `PATH` from `env` comes first; no file under `state` holds the marker while it runs or 1 s after the end;
  exit code; `stop` deletes the pipe file and leaves no process of the folder. A guard stops the core also when a check
  fails.

**T9. The helper program.** Files: `crates/mandor-term/src/{here.rs (new),lib.rs}`, `crates/mandor-term/Cargo.toml`,
`app/src-tauri/src/agent.rs` (new), `app/src-tauri/src/bin/mandor-terminal.rs` (new), `app/src-tauri/src/lib.rs`,
`app/src-tauri/Cargo.toml` (`default-run = "mandor-dev"`), `app/src-tauri/tests/helper.rs` (new), `Cargo.lock`.

- `here.rs`: `pub fn run_here(spec: &TermSpec) -> Result<i32, String>`: `std::process::Command` with the
  spec's program, arguments, folder and whole environment, stdio inherited; it waits and returns the code. On
  Windows listeners from `tokio::signal::windows::{ctrl_c, ctrl_break}` live as long as the child, so Ctrl+C reaches the CLI
  without ending the helper (feature `signal`).
- `mandor-terminal run --data-dir D --cli claude|codex --auth subscription|api_key --lang en|id [--model M] [--mcp]`:
  `engine::session_env` (the environment of the process, with the stored key for the API key login); remove `XDG_STATE_HOME` and
  `XDG_CONFIG_HOME` when they lie under `D/terminal`, and `PWD`; `plan` in the current folder, with the link `{command: this program,
  data_dir: D, config_file: D/terminal/mcp.json}` for `--mcp`; `run_here`. An error goes to stderr as `Mandor: …`, code 1. It never ends
  sooner than 1 s after its start, so that the window has attached and shows the last lines.
- `agent.rs` also has `pub(crate) fn run_argv(helper: &Path, data_dir: &Path, who: &TermAgent, lang: Lang, mcp: bool) ->
  Vec<String>`, the one place that writes this command line; a unit test parses its result back.
- `mandor-terminal mcp` = `serve_mcp()`. `mandor-terminal remove`: `CoreHome` of `mandor_runner::data_dir` (made absolute; a
  `Runner` would also open the store) and this program's folder: `stop()`, and only after its success delete `<data>/terminal`, trying
  locked files again for 5 s; the rest of the data folder stays. No `terminal` folder → nothing, code 0. A failure: `Mandor: …` on
  stderr, code 1. Anything else than these three commands: usage on stderr, code 2.
- Test (Windows) with `CARGO_BIN_EXE_mandor-terminal` and a fake `claude.cmd` on PATH that prints its arguments and
  `set`, exit 7: code 7; `HC_*`, `XDG_*` under D and, with the subscription login, `ANTHROPIC_API_KEY` are gone;
  `--mcp-config` and `--model` arrive; unknown arguments give code 2. `remove` deletes only the `terminal` folder. The tests clear
  the environment, always set `MANDOR_DATA_DIR` to a temporary folder, and use only the subscription login: with the other one the
  fake CLI would print a real key from Credential Manager.

**T9c. The MCP tools work through the app only (D12).** Files: `crates/mandor-mcp/src/{forward.rs,lib.rs}`,
`crates/mandor-cli/src/tasks.rs`, `app/src-tauri/src/{lib.rs,agent.rs}`.

- `ForwardServer` gets `app_only: bool` (`new(local, connector)` stays; `pub fn app_only(self) -> Self` sets it). In `call_tool`,
  when there is no connection and the tool is not in `RUN_LOCALLY`, it gives the tool error `APP_CLOSED`: `"the Mandor app
  cannot be reached, and only it knows the rules of this folder; ask the user to open Mandor, then try again"`.
- `serve_stdio(runner, app_only: bool)`: `mandor mcp` and `mandor-dev mcp` pass `false` and work as today, `mandor-terminal mcp`
  passes `true`. When forwarding is not allowed at all (CI, inside a worker) `app_only` is an error at the start.
- Tests in `forward.rs`: with the app down `mandor_delegate` gives `APP_CLOSED`, nothing is queued locally and `mandor_workers`
  answers; when the app is up again the next `mandor_delegate` is forwarded.

### Batch 4: connected

**T10. App.** Files: `app/src-tauri/src/{terminal.rs,agent.rs,lib.rs,mcp.rs,commands.rs,updater.rs,indonesian.rs}`.

```rust
struct TermHub {
    next: AtomicU32,
    sessions: std::sync::Mutex<HashMap<u32, Session>>, // never held across an await
    /// Held by terminal_open, terminal_list, quit_app and update_install, one at a time.
    opening: tokio::sync::Mutex<()>,
    home: Option<CoreHome>, // None without a data folder (made absolute) or the folder of the exe
}
struct Session { project: String, agent: String, who: TermAgent, cols: u16, rows: u16, run: Run }
enum Run {
    Window(Arc<Terminal>),
    /// `view` is None before the attach and while the core is gone.
    Core { address: String, view: Option<Arc<CoreView>>, ended: bool },
}
```

- **`terminal_open`** (async, `app: AppHandle`, new argument `colors: Colors`), under `opening`, in this order:
  1. `engine.is_closing()` → `"Mandor is closing."` / `"Mandor sedang ditutup."`; a color that is not `#rrggbb` → error.
  2. Folder, team, `agent_of`, `session_env`, `plan`: errors read as today. The core does not use the plan.
  3. With `home.available()`: `ensure`, `live`, `adopt`. A failure is the `note`; the window engine takes over. What `adopt`
     adds here ran unseen, because the core did not answer `terminal_list`: the window gets it with the event
     `mandor://terminals` (`TermInfo[]`), whatever becomes of this call.
  4. `admit` over the running sessions. Its refusal is the answer, in both engines.
  5. Core: `programs()` gives the helper; for `utama`, when `state.pipe.link()` is there, `mcp::write_link` for
     `terminal/mcp.json`; `run` with `agent::run_argv`, the labels and the variables below; the session goes into the hub without a view;
     `attach`. A failure → the session goes out of the hub, what was started is ended, and the window engine takes over with
     `note` = the reason. To end it: on a new link, `kill` every live terminal of this folder and agent that the hub does not
     know. Step 3 took in all older ones and `opening` is held, so it can only be this call's; a second failure is ignored.
  6. Window engine: as today, `survives: false`. Not with the Codex subscription while `home.terminals_run()` (D10): `"A terminal
     that still runs may use the Codex subscription, and that login serves one at a time. Try again in a moment, or use an API
     key."` / `"Terminal yang masih jalan mungkin memakai langganan Codex, dan login itu hanya untuk satu sekaligus. Coba lagi
     sebentar lagi, atau pakai API key."`
- Labels: `mandor.folder`, `mandor.agent`, `mandor.cli`, `mandor.auth`. Variables: `PATH`, `XDG_STATE_HOME`, `XDG_CONFIG_HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME`, `MANDOR_DATA_DIR` as far as they
  are set in Mandor's environment and nothing else; a unit test pins this list. No key ever goes there.
- `adopt(live)`: every terminal with readable labels whose address no running session has becomes a session with a new id
  and no view, oldest first. Unknown labels are ignored.
- **`attach(app, id, colors, on_event)`**, used by `terminal_open`, `terminal_attach` and the loop below: `home.running()`, attach with the
  size of the session, keep the view unless the session has ended meanwhile (a program may end before the view is stored).
  - End `Exited(code)`: `ended`, no view, event `Exit`.
  - End `Lost`: the core is gone, not the program. No view (input is then refused with `"The terminal is connecting again."` /
    `"Terminal sedang menyambung lagi."`); for 10 s, every second: stop when the session is closed or has a view again (the window
    attached); when the core answers and lists the address, send `\x1bc` as output and attach with the same channel; when it
    answers without the address, or after 10 s, `ended` and `Exit { code: None }`. The recursion needs one boxed future.
- **`terminal_list() -> Result<Vec<TermInfo>, String>`** (async, under `opening`): ends the sessions of the window engine (their window is
  gone), `home.running()`, `live`, `adopt`, forgets core sessions that are not live, and returns the rest, oldest first. Nobody
  answers → an empty list; a core that answers and then fails → an error.
- **`terminal_attach(id, colors, on_event) -> Result<(), String>`** (async): `attach`; an earlier view is replaced.
- `terminal_resize` also keeps the size in the session. `terminal_close(id) -> Result<(), String>` (async): window engine as today; core: a
  running program is ended with `kill` and the session goes only after its success; nobody answers → an error, the session stays.
- `live()` counts running sessions with or without a view; `window_live()` those of the window engine; `busy()` is `live() > 0` or
  `opening` held, so that a terminal that is being started counts too. The window hides instead of closing, and `request_quit` asks
  instead of leaving, while a task runs or the hub is `busy()`. The question goes out as `[Counts, live()]`.
- **`quit_app(end_terminals: bool) -> Result<(), String>`**: under `opening`, `engine.set_closing(true)`, with `end_terminals` and a
  running terminal of the core `home.stop()`; its failure takes the flag back and is returned, which the dialog shows. Then as today. `RunEvent::Exit`: end the window engine's terminals, drop the views, `stop_if_idle` with a limit of 3 s.
- `update_install` refuses while a terminal of the window engine runs, before the download and again after it, then under `opening`
  together with the closing flag: `"A terminal is open that ends with Mandor. Close it first, then update."` / `"Ada terminal
  yang berakhir bersama Mandor. Tutup dulu, lalu perbarui."`
- `mcp.rs`: `write_link(command: &Path, data_dir: &Path, file: &Path) -> io::Result<McpLink>` for both engines.
- Unit tests: `adopt` (order, a second call adds nothing, foreign labels), the variables, the labels read back, the color
  check, `live()` with a core session without a view and with an ended one.

**T11. Window.** Files: `app/src/lib/{terminal.svelte.ts,termstate.svelte.ts,store.svelte.ts,ConfirmQuit.svelte,Terminals.svelte,TerminalView.svelte,api.ts}`.

*Sessions, `terminal.svelte.ts`.*

- `TermInfo` gets `project`, `agent`, `cols` and `rows`. One function gives `{fg: --text, bg: --bg, cursor: --accent}` as
  `#rrggbb`: for the theme of xterm and as `colors` of `terminal_open` and `terminal_attach`.
- `ready(): Promise<void>`: the promise is kept; a failure forgets it, so that the next call tries again. It asks
  `terminal_list`, and for each terminal in that order: `create`, `s.id`, `term.resize(cols, rows)`, the status from the info
  (`running`, `cliName`, `auth`, `survives`, `note`), the `onResize` that `start` sets, then `terminal_attach` with a channel. `start`
  and `ready` share the code for the channel, the status and `onResize`. All or nothing: when one call fails, the
  sessions made so far leave the window without `terminal_close` (their programs go on) and the error is thrown.
- `found(infos)`, on the event `mandor://terminals`: a tile for each, as in `ready`. One that cannot be attached stays as a failed
  tile with the reason; "Try again" there attaches again, because ending the program would lose its work.
- `show` opens a session that has its id, starts nothing and does not fit it: the tile may still have the layout of one
  column, and the tile's ResizeObserver fits it once, in the final layout.
- `close(key)` and `restart(key, host)` await `terminal_close` first. Only when it worked does the old screen go
  (`dispose`, `remove`), and then the tile, or a new session takes its place. When it fails they change nothing and throw. The field
  `Session.ready` goes: a new program starts only after the old one ended.

*Tab, `Terminals.svelte`.* Waits for `terms.ready()` before it starts `utama` or offers agents; when the component is gone by
then, nothing starts. Meanwhile a muted line: `"Reading the running terminals…"` / `"Membaca terminal yang masih jalan…"`. An error,
`role="alert"`: `"The running terminals cannot be read: {error}"` / `"Terminal yang masih jalan tidak bisa dibaca: {error}"` and a small
primary button "Try again" / "Coba lagi". A running agent is never hidden behind a second one.

*Tile, `TerminalView.svelte`.* One action at a time: while it runs, Restart is hidden as it is while a program starts, and
Close is disabled. An error goes to `store.error`; the tile and its program stay. Restart puts the focus in the terminal at once, as
today, and again when the new one is there; Close moves the focus only when the tile is gone. "ends with Mandor" shows
for every running program that does not survive; its title is the note when there is one.

*Start, `store.svelte.ts`.* After the teams and the projects are loaded, `init` calls without awaiting it: when `api.terminalList()` is
not empty, load `terminal.svelte` and call `ready()`. Not awaited, because a core that does not answer must not hold up the window. An
error is ignored there: the tab reads the list again and shows it. xterm.js is not loaded when nothing runs.

*Quit, `ConfirmQuit.svelte`*, with `api.quitApp(endTerminals: boolean)` and `openTerminals()` in `termstate.svelte.ts` (every folder's
terminals that start or run; the private `live` uses the same condition). `staying` = those with `survives`, `folders` =
`folderName` of each project once, joined by `", "`. The dialog is `min(560px, calc(100vw - 48px))` wide.

- Tasks run or wait: today's paragraph. Terminals, `staying` = 0: `"2 terminals are open (web, api) and will end."` / `"2 terminal terbuka
  (web, api) dan akan berakhir."`. `staying` > 0: `"2 terminals are open (web, api). What runs there can go on without Mandor, but can give
  tasks to workers again only once Mandor is open."` / `"2 terminal terbuka (web, api). Program di dalamnya bisa tetap jalan tanpa
  Mandor, tetapi baru bisa memberi tugas ke pekerja lagi setelah Mandor dibuka."`, and when others end anyway `" 1 terminal ends with
  Mandor either way."` / `" 1 terminal tetap berakhir bersama Mandor."` Neither: no paragraph.
- Buttons in this order, in a row that wraps: "Do not quit" (focus, as today); the danger button with `quitApp(true)`, named
  after what it ends: tasks and terminals "End everything and quit" / "Akhiri semuanya dan keluar", terminals "End terminals and
  quit" / "Akhiri terminal dan keluar", tasks today's text, nothing "Quit" / "Keluar"; Rust knows whether the core has anything to end, also when a terminal was still
  starting; with `staying` > 0 the primary button "Leave
  terminals running and quit" / "Biarkan terminal jalan dan keluar" with `quitApp(false)`.
- `store.unseenTerminals` = what Rust counts minus `openTerminals()`, not below 0, set when the question comes. They count as open and as
  staying; without any folder name the brackets go.
- While it quits every button is disabled, the pressed one reads "Quitting…" / "Sedang keluar…", and Escape does nothing. An
  error of `quitApp` shows above the buttons, `role="alert"`: `"Mandor did not quit: {error}"` / `"Mandor belum keluar: {error}"`, and
  the buttons work again.

*Look (D13).* Only the tokens and classes that exist; one primary button per view; no new color, icon, shadow or motion.

**T12. Installer, CI, documents.** Files: `app/src-tauri/windows/installer-hooks.nsh`, `.github/workflows/{ci.yml,app-release.yml}`,
`README.md`, `CHANGELOG.md`, `docs/prd/api-profiles-terminals-layout.md` (one line at PR 3 that points here).

- `NSIS_HOOK_PREUNINSTALL`: unless `$UpdateMode` is 1, first `!insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe"
  "${PRODUCTNAME}"` (the hook runs before the installer's own check, and an open Mandor could start the core again), then
  `nsExec::Exec '"$INSTDIR\mandor-terminal.exe" remove'`. Any result but `0` (also `error`) shows a message box in the
  installer's language, silent with `/SD IDOK`: the terminals could not be ended, sign out of Windows, delete the folder.
- `app-release.yml` clears `beforeBuildCommand`, so it gets its own step `npm run terminal-runtime` before the setup program
  is built. After that build both workflows look for the four programs in the generated
  `target/release/nsis/x64/installer.nsi` and fail when one is missing. `ci.yml`: the Windows job of `test` runs
  `node app/scripts/terminal-runtime.mjs` before the tests, so that the test against the real core runs there.
- README: the terminal section, the crate table, the build section (`npm run terminal-runtime`), the licenses of the programs
  that ship, the limits below.

**T13. After the final review.** The behavior is described in D10, T10, T11 and T12 above.

*a) `crates/mandor-term/{src/home.rs,src/link.rs,tests/link.rs}`.*

- `CoreHome::terminals_run(&self) -> bool`: `mandor-terminal.exe` in one of the `bin-*` folders exists and cannot be opened for
  writing (`OpenOptions::new().write(true)`, never truncated). The helper starts every program of a terminal and stays until it
  ends, so this also tells when no core answers. No folder → false.
- Test on Windows: a home whose helper is a copy of `%ComSpec%`; `programs()`; false; start the copy in `bin-<key>` with a piped
  stdin (it waits); true; kill and wait; false within 5 s.
- `CoreView::has_exited` and its flag go: only tests read them, and `ViewEnd` tells the same.

*b) `app/src-tauri/src/{terminal.rs,lib.rs,commands.rs,indonesian.rs}`.*

- `adopt(&self, live) -> Vec<TermInfo>` returns what it added, oldest first (`TermInfo` derives `Clone`). `reach(app: &AppHandle, home)`
  emits it when it is not empty. `terminal_list` does not need the result.
- `busy()`, `codex_unsure_error()`, the payload and the condition in `quit_app` as in T10.
- Tests: the first `adopt` returns two, the second none; `busy()` is false, and true while `opening` is held; the Indonesian text.

*c) `app/src/lib/{terminal.svelte.ts,store.svelte.ts,ConfirmQuit.svelte,terminals.ts}`, `app/tests/terminals.test.mjs`.*

- `terminal.svelte.ts`: `adopt(info): [number, Session]` is the first half of the loop in `takeIn` (up to `followSize`), `attach(key, s)`
  the second: it sets the state to `running` before the call, because the attach may report the end, and on an error to
  `failed` with the message, and throws. `takeIn` drops its tiles as before; `found` keeps them. `restart` calls only `attach` for a failed
  session that has an id. `dropFailed` leaves those alone and drops the others without a call.
- `store.svelte.ts`: `init` listens for `mandor://terminals` with the other listeners and loads `terminal.svelte` for it.
- `TerminalAgent.auth` goes: nothing reads it.

*d) `app/src/lib/ui/Badge.svelte`, `app/src-tauri/windows/installer-hooks.nsh`, `README.md`.*

- The dot of a badge no longer pulses: motion without an end takes the eye from the work.
- README: the terminals that outlive Mandor are the exception to the folder's mode, not all terminals of the app; the tray
  keeps the window and asks while tasks or terminals run.

## Acceptance

Real window with a private `MANDOR_DATA_DIR`, a fake `claude` and `codex` on PATH that report states, then the real
Claude Code up to its prompt, without sending one.

1. The badge and the tab's dot follow working → needs permission → done, in the core and in the window engine.
2. Two terminals side by side: typing, paste and resize reach only the focused one; closing one leaves the other. A
   fifth terminal and a second Codex subscription are refused with the reason.
3. Mandor is killed hard and started again: every terminal is back with its screen, takes input and reports.
4. With terminals running, every file of a copy of the install folder can be overwritten after Mandor ends, and the
   new start shows them again (what an update does).
5. Quit asks; "leave" keeps them and they come back; "end" leaves no `herdr-core.exe`, `mandor-terminal.exe` or CLI of the
   private session; quitting without terminals leaves no core.
6. Without the runtime files the terminal works as today and says that it ends with Mandor.
7. No stored key is in `terminal/state`, in an argument or in the environment of a CLI it does not belong to.
8. The user's own herdr session has the same processes and terminals before and after.
9. The setup program holds the files of the layout table.

## Known limits (README)

- A terminal starts with the user's Windows environment, as in Windows Terminal. Variables set only in a shell that started
  Mandor do not reach it, except `PATH` and the folders named in T10.
- A core whose last terminal ended while Mandor was closed stays idle until Mandor's next exit or the sign-out.
- herdr-core keeps up to 5 MB of history per running terminal in memory.
- A terminal that the core still creates after the limit of 40 s runs unseen until the next terminal is opened or Mandor is
  opened again, which shows it.
- A Codex worker with the subscription login is not held back while a terminal uses it, as today.
- Mandor's own update keeps the terminals. A newer setup program that the user runs by hand removes the old version first
  by default, which ends them.
- After a sign-out the old pipe name stays until the next stop. Another account of the same computer could listen on it.

## Risks

- herdr-core is young. It is pinned by hash, isolated, and the window engine takes over when it does not start.
- A core crash: its holder process keeps the programs and starts the core again; the window attaches again within 10 s.
- Security software may stop programs that run from the data folder: the same fallback, with the reason in the bar.
- The setup program grows by about 4 MB.
