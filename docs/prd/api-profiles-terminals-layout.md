# Custom API endpoints, several terminals and a layout that follows the work

Status: PR 1 reviewed twice; the findings of both reviews are in. Three pull requests, in this order. Each one is useful alone.

| PR | What | Depends on |
| --- | --- | --- |
| 1 | API profiles: a name, an endpoint and a key, chosen per agent | nothing |
| 2 | The Terminal tab gives room to the workers that work | nothing |
| 3 | Several terminals the user can type in, per folder | 1 and 2 |

## Problem

- Mandor stores one API key per provider variable and has no setting for an endpoint. A gateway, a
  company proxy or a compatible provider cannot be used.
- The Terminal tab has one terminal, for the main agent. A second agent cannot be typed in.
- Every helper always has a tile, stacked in one column, also when it has nothing to do.

## What the user chose (2026-12-25)

1. API: profiles in Settings, chosen per agent in the team. A key goes only to its own endpoint.
2. Terminals: several terminals that can be typed in, in one folder, next to the worker tiles.
3. Layout: workers with a task get a full tile in a grid that fits their number; idle ones shrink to
   one line; with no active worker the terminals take nearly the whole width.
4. `http://` to a private address in the local network is allowed.
5. `/budget` is refused for an agent with a profile.
6. This work starts before v0.5.0 is released.

## Tested on this machine (2026-12-25)

Fake HTTP servers on 127.0.0.1, fake keys, a temporary home with a planted fake login, and a proxy that
refused every connection to the internet. Claude Code 2.1.358 and Codex 0.175.0.

| Case | Where the requests went, and with what |
| --- | --- |
| Claude worker (`--bare -p`), saved login in its home | the profile's endpoint, `x-api-key` with the profile's key |
| The same without a key | no request; the saved login is not used |
| Claude worker, the project's `.claude/settings.json` sets `env.ANTHROPIC_BASE_URL` | **the project's server, with the profile's key** |
| The same with `--setting-sources user` | the profile's endpoint |
| Claude terminal without `--bare`, the user refuses the key | **the project's server, with the saved claude.ai login** |
| Claude terminal with `--bare --setting-sources user` | the profile's endpoint, also when the user refuses the key |
| The same without a key | no request, "Not logged in", although a login is saved |
| Claude terminal, key in `ANTHROPIC_API_KEY` | `.claude.json` keeps the last 20 characters of the key, also when it is refused |
| Claude terminal, `apiKeyHelper` through `--settings` | the profile's endpoint; no key prompt, nothing of the key on disk |
| Codex worker and terminal, saved login in `CODEX_HOME` | the profile's endpoint, `Authorization: Bearer` with the profile's key |
| The same without a key | no request to the endpoint; "Missing environment variable" |

- `--model my-model` is passed on as it is by both.
- With `HTTPS_PROXY` set, Claude Code sends an `http://` request through the proxy too, with the key in
  clear text. With the host in `NO_PROXY` it goes directly.
- `apiKeyHelper` runs in `cmd` on Windows and its output is sent in both `x-api-key` and `Authorization`.
- Codex refuses `wire_api='chat'` when it starts. An endpoint that has only Chat Completions does not work.
- With a ChatGPT login in its home, Codex also calls chatgpt.com, never the endpoint, with that login.

- A project's `.codex/config.toml` with `openai_base_url`, `chatgpt_base_url` and another `model_provider` did
  not change where Codex workers sent requests: `exec` and `app-server`, API key and subscription, with the
  project trusted in `CODEX_HOME`. It was not proven that Codex read that file, and the subscription runs
  stopped before the first model request.

Not tested: OpenCode, omp, a profile with `codex app-server`, a Codex terminal in a trusted project with its own
`.codex/config.toml`, and whether `--add-dir` loads the project's CLAUDE.md under `--bare`.

## Not in this plan

- The catalog for `auto` (`config.toml`), `mandor run` and the escalation ladder do not know profiles.
- Antigravity: its worker has no API key mode.
- A list of ready-made providers, a proxy that translates protocols, and a higher limit than 3 helpers.
- Profiles outside Windows, because Mandor stores keys only in Credential Manager.
- Hiding values in the `Debug` output of `HostEnv`, `SpawnSpec`, `ProcSpec` and `TermSpec`: they hold keys
  today and nothing prints them.

## PR 1: API profiles

### Decisions

1. **A profile** is `{ id, name, protocol, base_url }` in the app's config. `protocol` is `anthropic`
   (Claude Code) or `openai_responses` (Codex). The app makes the id (`[a-z0-9-]`, at most 40 characters)
   and checks it when it loads the config. Credential Manager holds `{ base_url, key }` as one entry under
   the user `profile:<id>`, so an id can never name a provider's key. The window never gets the key back.
2. **A key belongs to one URL.** When the stored `base_url` differs from the config's, the key counts as
   missing. Changing the URL asks for the key again.
3. **`AgentSpec` gets `profile: Option<String>`** (the id) with `#[serde(default)]`, so stored teams still
   load. Without a profile nothing changes.
4. **The key and the endpoint travel together** in one type, `Endpoint { profile, protocol, base_url, key }`
   in `mandor-core`. Its `Debug` hides the key and it has no `Serialize`. With an endpoint the provider's
   own key variables are never read or passed, and a missing profile key is `auth_missing`. There is no
   fallback in either direction. `TeamAgent` carries only the id, with `#[serde(skip)]`; the host resolves it.
5. **A profile needs the login mode API key and a model name.** `check_team(team, profiles, ctx)` refuses a
   profile with a subscription, without a model, that no longer exists, or with a protocol that does not fit
   the CLI. `terminal_open` makes the same check for the main agent. The runner refuses an endpoint that
   does not fit the CLI, and an endpoint together with `auto`.
6. **The endpoint URL** must be `https://`. `http://` is accepted only for `localhost`, a loopback address
   and a literal private address: 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16 and fc00::/7. A host name with
   `http://` is refused, also `nas.local`, because it can resolve to any address; link-local addresses are
   refused too. The parsed host is checked, an IPv4 address inside IPv6 as IPv4. For a private address the
   window warns that the key and the code travel without encryption. A URL with a user name, a password, a
   query or a fragment is refused, and so is every character outside `A-Z a-z 0-9 - . _ ~ : / [ ] @ + = ,`,
   because the URL goes into command arguments. The normalized URL is stored and used, never the typed one.
7. **A direct connection for `http://`.** The endpoint's host is added to `NO_PROXY` and `no_proxy`.
8. **Every worker and terminal with a profile gets a home that Mandor owns**:
   `isolated/profiles/<id>/claude` as `CLAUDE_CONFIG_DIR` or `.../codex` as `CODEX_HOME`. Deleting the
   profile deletes this folder with its transcripts; the confirmation says so.
9. **Claude Code** always runs with `--bare --setting-sources user`: the first makes a saved login
   unusable, the second stops a project from changing the endpoint. A worker gets the key in
   `ANTHROPIC_API_KEY`. A terminal gets it in `MANDOR_ENDPOINT_KEY`, and the helper
   `mandor-dev endpoint-key` prints that variable. `--settings` gets the path of a file that names the
   helper, with its program path quoted, and holds no key; JSON text in an argument breaks when `claude` is
   a `.cmd` file. `terminal.rs` writes it through a temporary file, also when the MCP link is missing. So no prompt appears, no part of the key is
   stored, and a program started in the session finds no variable that it would send to Anthropic. A new
   home gets a `.claude.json` with `hasCompletedOnboarding`, so no login screen opens.
   The cost, which the window names: the user's settings, hooks, plugins, memory and the automatic
   CLAUDE.md do not load in that terminal.
10. **Codex** gets the provider with `-c model_provider='mandor'` and `-c model_providers.mandor.*`, and the
    key in `MANDOR_ENDPOINT_KEY`. It always runs through `codex exec`, also when the app-server setting is
    on. Live approvals are then not available; the team editor says so.
11. **The environment of a terminal with a profile** is the host's without the secret names that
    `build_check_env` drops, without `MANDOR_DEPTH`, `MANDOR_EXPERIMENTAL` and `MANDOR_CODEX_APP_SERVER`
    (`MANDOR_DEPTH` would switch the MCP link off), and without every `ANTHROPIC_*`, `CLAUDE_*`, `OPENAI_*` and `CODEX_*` variable except
    `CLAUDE_CODE_GIT_BASH_PATH`. `MANDOR_ENDPOINT_KEY`, the endpoint and the owned home are set after this
    filter. The window says that `GH_TOKEN`, `NPM_TOKEN` and similar are missing there. When the MCP server of that session cannot reach the app and runs a task
    itself, it finds no key and answers `auth_missing`.
12. **The key is never in an argument, a log, an error, `state.db` or a run folder.** The runner replaces the
    key that the worker got with `[key]` in stdout before it is decoded or stored, and in stderr, also when
    the key is split over two reads. This covers the provider keys of today too. A key shorter than 8
    characters is not replaced. The stored task keeps the profile's name.
13. **Cost.** With an endpoint the runner clears the cost in `usage` and `usage_by_model` and does not apply
    the catalog's price, before anything is written; the Usage page then shows it as unknown. The runner
    refuses an endpoint together with a budget. That one place covers the window, MCP, the terminal and a
    folder budget that was set earlier. The other agents of the folder keep `/budget`.
14. **History.** `state.db` stores the profile's name in a new optional column, and tasks with a profile do
    not count in the history that `auto` uses.

### Tasks

Crate paths are under `crates/`, app paths under `app/src-tauri/src/`. The app refuses a
helper with a profile until 1h, and a main agent with one until 1i-2. After each Rust task also: `cargo clippy --workspace --all-targets --locked -- -D warnings`.

- **1a (done, 5d8ef44)** `mandor-core/{Cargo.toml,src/endpoint.rs,src/lib.rs}`, `Cargo.toml`, `Cargo.lock`: profile, protocol,
  URL check, `Endpoint`. Tests for every refused form. `cargo test -p mandor-core endpoint`
- **1b** `{config,keys,commands,lib}.rs`: store, list, save and delete profiles. `cargo test -p mandor-dev`
- **1c** `mandor-core/src/team.rs`, `mandor-core/tests/indonesian.rs`, `{commands,engine,mcp}.rs`:
  `AgentSpec.profile`, the new `check_team`; deleting a profile that a team uses is refused and names the
  team. `cargo test -p mandor-core -p mandor-dev`
- **1d** `mandor-adapters/src/{lib,claude,codex,env}.rs`: an optional endpoint in `BuildCtx`; decisions 7 to 10
  for workers, and the filter of decision 11 as a public function. `cargo test -p mandor-adapters`
- **1e** `mandor-core/src/{spec,prompt}.rs`, `mandor-runner/src/{lib,route}.rs`: `prepare_for(req, Option<Endpoint>)`,
  while `prepare(req)` stays; the refusals of decisions 5 and 13, and the cost.
  `cargo test -p mandor-core -p mandor-runner`
- **1f** `mandor-runner/src/{redact,lib}.rs`: decision 12, at the start of `on_line` and in a wrapper around
  the stderr log that writes its held-back end on `flush`. The keys come from the endpoint and from
  `api_key_vars()`, because the app-server key is not in the worker's environment. `cargo test -p mandor-runner`
- **1g** `mandor-store/src/lib.rs`, `mandor-runner/src/{lib,usage}.rs`, `mandor-testkit/tests/host.rs`:
  decision 14. `cargo test -p mandor-store -p mandor-runner -p mandor-testkit`
- **1h** `mandor-mcp/src/{host,lib}.rs`, `mandor-testkit/tests/host.rs`, `{engine,mcp}.rs`: resolve the
  endpoint for tasks from the window and from MCP. `cargo test -p mandor-mcp -p mandor-testkit -p mandor-dev`
- **1i-1** `{main,lib}.rs`: `mandor-dev endpoint-key`. `cargo test -p mandor-dev`
- **1i-2** `mandor-term/src/{plan,lib}.rs`, `mandor-term/tests/indonesian.rs`, `terminal.rs`: decisions 7 to 11
  for terminals. `cargo test -p mandor-term -p mandor-dev`. Test first, with the fake server:
  - the two terminal cases listed under "Not tested";
  - `--bare`, `--setting-sources`, `--settings <file>` and `--mcp-config <file>` together, with a call of
    `mandor_workers`;
  - the helper from a release build, which has no console, in a path with spaces;
  - whether Claude Code asks the endpoint for a second model in the background. If it does, its small-model
    variable gets the profile's model.
- **1j** `app/src/lib/{Settings,TeamEditor,Conversation}.svelte`, `app/src/lib/api.ts`: profiles, the choice
  per agent (`profile?: string | null`), the warnings; English and Indonesian. In `app/`: `npm run check && npm test`
- **1k** `mandor-testkit/tests/endpoint.rs` (new), `mandor-testkit/src/bin/fakecli.rs`: acceptance 1 to 3.
  `fakecli` records the URL and whether the key is the expected one, never the key.
  `cargo test -p mandor-testkit --test endpoint`
- **1l** README (keys, ToS policy, terminal), CHANGELOG.
- **Later, own PRD:** OpenCode and omp, after the same fake-server test. Until then the team check refuses a
  profile for them and the README says so.

### Acceptance

1. In CI with `fakecli`: a Claude Code worker and a Codex worker with two profiles run at the same time;
   each gets its own URL and key in its environment and arguments, and no other key.
2. With the real CLIs and a fake server, as `#[ignore]` tests: a planted login and a project that sets another
   endpoint; every request goes to the profile's endpoint with the profile's key. For the terminal this is a
   written manual step, with and without the project's settings.
3. In CI `fakecli` prints the key (over 20 characters) on stdout and stderr; a search for the key and for its
   last 20 characters finds nothing in the run folder, `state.db` and the arguments. A unit test of 1b covers
   `app.json`. The tests of acceptance 2 answer 401 with the key in the message and also search `isolated/`.
4. A team and a `state.db` saved by the version before load and work without a change.
5. Every refusal of decisions 2, 5, 6 and 13 has a test, and nothing starts. With the app-server setting on,
   a Codex worker with a profile still runs `codex exec`.

## PR 2: the layout follows the work

### Decisions

1. **Active** means that a task of the worker is queued, running or waits for an approval. Active workers
   get a full tile.
2. **Idle** workers are one line in a strip under the tiles: the name, the CLI and how the last task ended.
   A click opens the tile and it stays open until the user closes it. A finished task shrinks its tile,
   and its result stays one click away.
3. **The grid.** One or two open tiles: one column. Three or four: two columns when each is at least
   `TILE_MIN_W` wide, else one. No open tile: only the strip, and the terminal takes the whole width.
   This replaces "at least two worker tiles" (decision 3 of `terminal-tiles.md`).
4. **The terminal keeps its place in the DOM**, as today; only CSS changes.
5. The divider beside the main agent stays, with its stored place. The heights of the tiles are kept per
   number of open tiles only while the tab is open.

### Tasks

- **2a** `app/src/lib/tiles.ts` with `app/tests/tiles.test.mjs`: pure functions for active or idle and for
  the columns of the grid.
- **2b** `TerminalTiles.svelte`, `WorkerTile.svelte`: the grid, the strip, keyboard and screen reader names.
- **2c** README, CHANGELOG.

### Acceptance

1. 0, 1, 2, 3 and 4 active workers give the layouts above, in a wide and in a narrow window.
2. A task that starts opens its tile, and one that ends shrinks it, without a restart of the terminal and
   without moving the keyboard focus out of it.
3. A tile the user opened stays open when its task ends.

## PR 3: several terminals

Built with [herdr-core-terminal.md](herdr-core-terminal.md), which replaces decision 7 and the second half of acceptance 2.

### Decisions

1. **A `+` button** opens another terminal for an agent of the team that runs Claude Code or Codex, with
   that agent's login, model and profile. The main agent can be opened more than once.
2. **At most 4 terminals per folder.**
3. **One Codex subscription, one job.** A second terminal with the Codex subscription is refused, like two
   such agents in a team.
4. **The rules of the panel stay**: Mandor types nothing, presses no Enter and does not read the screen.
5. **Terminals work directly in the folder**, not in a copy. The window says once that two agents can
   change the same file.
6. The terminals have their own column at the place of today's terminal, left of the divider; the worker
   tiles of PR 2 stay right of it. So no terminal moves in the DOM when a worker starts or ends.
7. The terminals of a folder are not restored after a restart of the app.
8. Only a terminal of the main agent gets the MCP link; one of a helper cannot start the team's workers.

### Tasks

- **3a** `app/src-tauri/src/terminal.rs`: `terminal_open` takes the agent's name; the limits of decisions 2
  and 3, checked in Rust.
- **3b** `app/src/lib/{terminal.svelte.ts,termstate.svelte.ts,store.svelte.ts}`: sessions by folder and
  number instead of by folder. Find every use of `termStatus[project]` and `terms.*(project` first.
- **3c** `TerminalTiles.svelte`, `TerminalView.svelte`: the tiles, `+`, close, restart and focus.
- **3d** README, CHANGELOG.

### Acceptance

1. Two terminals run side by side; typing, copy, paste and resize reach only the focused one.
2. Closing one leaves the other running; quitting the app ends all of them.
3. The fifth terminal and the second Codex subscription are refused with a clear reason.
4. Closing the window while any terminal runs still hides Mandor to the tray.

## Risks

- Decision 9 of PR 1 depends on `--bare`: "OAuth and keychain are never read". The ignored tests and the
  manual step of acceptance 2 are repeated before every release that raises the tested CLI version.
- The terms of each provider apply to its endpoint and Mandor cannot check them. Read what Anthropic and
  OpenAI say about custom endpoints for their CLIs before PR 1 is merged, and update the ToS part.
- The CLIs change. The fake-server tests stay in the testkit so that a change is seen.

## Assumptions to confirm

- A finished worker shrinks at once, with its result in the strip.
