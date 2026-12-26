# Custom providers with their own base URL

## Goal

The user adds a provider Mandor does not know (a company gateway, LiteLLM, DeepSeek, a local server) in
**Settings**: a name, an API format, a base URL and a key. A helper of a team can then use it. The key goes
to that address only, and Mandor passes no other key or saved login to the worker (see Risks for what a provider can still ask for).

Non-goals: the main agent in the Terminal tab (decision 7), `mandor run`, the worker catalog
(`config.toml`), OpenCode (not installed here, so nothing could be checked), prices per provider, a
connection test, custom headers, Bearer login for Claude Code gateways.

## Checked on this computer (2026-12-26, fake server on 127.0.0.1, fake keys)

- Claude Code 2.1.358 `--bare -p` with `ANTHROPIC_BASE_URL=http://127.0.0.1:8799/gw` posts to
  `/gw/v1/messages?beta=true` with `x-api-key`. It reports a made-up `total_cost_usd` for unknown models.
- Codex 0.180.0 `exec` with `-c model_providers.mandor.*` posts to `<base_url>/responses` with
  `Authorization: Bearer <env_key value>`, also when `CODEX_HOME/auth.json` holds another login.
  `wire_api = "chat"` is refused by Codex.
- omp 19.8.14 with `models.yml` (JSON text is valid YAML) works for `openai-completions`,
  `openai-responses` and `anthropic-messages`. `apiKey` names an environment variable. It reports cost 0.
- With an empty `CODEX_HOME` on Windows, `codex exec --sandbox workspace-write --ignore-user-config` refuses every shell
  command ("approval request failed"). With `-c windows.sandbox='unelevated'` the command runs in the sandbox and writes.
- All three CLIs send a loopback request, key included, to `HTTP_PROXY`/`HTTPS_PROXY` unless `NO_PROXY` names the host.
- A `settings.json` in `CLAUDE_CONFIG_DIR` overrides `ANTHROPIC_BASE_URL`; with `CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST=1` it does not.
- omp 19.8.14 refuses `--tools read,grep,find` ("Built-in tool unavailable in this session: find"): the
  file-name search is called `glob` now. The omp adapter is broken today for every provider.

### Found while testing the finished code

- Codex on Windows without `windows.sandbox` refuses every shell command, reads included (`Get-Content`, `git --version`), and `apply_patch`.
- `unelevated` protects by Windows permissions: a write outside the worktree is refused in the user's profile, but works in a folder where
  Everyone has full control (here all of `D:\`), also with `--sandbox read-only`. `apply_patch` outside the worktree is refused everywhere.
  The `elevated` sandbox was not tested: it can ask for administrator rights.
- The provider writes the tool calls: a Codex helper (`read-only` limits writes, not reads) and an omp helper read a dummy file outside the
  project and sent it to the provider. Claude Code (`dontAsk`) refused.
- `NO_PROXY=localhost,127.0.0.1,::1` also covers `http://[::1]` in all three CLIs.
- omp asks a new model up to 7 short test questions (one per reasoning level) the first time, then keeps the answer in its folder.

## Decisions

1. **Three API formats:** `anthropic` (Messages), `openai_responses`, `openai_chat`.

   | CLI | Formats |
   | --- | --- |
   | Claude Code | `anthropic` |
   | Codex | `openai_responses` |
   | omp (reads only, experimental) | all three |
   | OpenCode, Antigravity | none |

2. **The key never enters a file, `spec.json`, `app.json`, a command line, an event or a log.** It is stored
   like the other keys (Credential Manager, service `dev.kele.mandor`), under the variable name
   `MANDOR_PROVIDER_<ID>_KEY` (id in capitals, `-` becomes `_`). That variable in the environment wins.
3. **Isolation.** A worker with a custom provider gets an empty Mandor-owned config folder of its CLI, so
   the user's CLI settings cannot change the address and no saved login can be found.
4. **The key is tied to the address.** The stored value is `<origin>\n<key>` (origin: scheme, host, port), and it is used only
   while that origin equals the provider's. After a change of the origin the user enters the key again. When the
   key comes from the environment, a change of the origin is refused and the message names the variable. A key has at least 8 characters
   (shorter ones cannot be redacted).
5. **https only**, except `http` to this computer (`localhost`, `127.0.0.0/8`, `[::1]`). For those local
   addresses the key is optional, and the worker gets the word `none` as key. For a local address the worker also gets
   `NO_PROXY` and `no_proxy`: the host's value, if any, plus `localhost,127.0.0.1,::1` and the provider's host.
6. **Cost is unknown** for a custom provider. What the CLI reports is dropped, because it is computed from
   another price list; the catalog price is not used either; `--max-budget-usd` is not passed. The existing
   warning about an unchecked budget then appears.
7. **Not for the main agent.** Claude Code in the terminal can fall back to the user's claude.ai login, which
   would then go to the custom address.
8. **A task never moves to or from a custom provider.** Tasks of a named helper have no route, so the ladder
   does not touch them. `follow_up` also returns `None` when the spec has a provider, and `prepare` refuses a request with
   both a route and a provider. Nothing ever clears the provider of a spec: that would run the task on the official one.
9. Models are recorded as `<provider id>/<model>` in `state.db` and in results, so they do not mix with the
   history of catalog workers.
10. With `MANDOR_CODEX_APP_SERVER=1`, a Codex worker with a custom provider still runs through `codex exec`
    (no permission cards).
11. `omp` gets `--tools read,grep,glob` for every provider (bug fix, its own commit, already in the working tree).
12. **Address and key come from one snapshot.** The `Runner` holds the provider list next to its `HostEnv`. Requests carry only
    the provider's id; `prepare` resolves it from the runner's own list. So a task never gets a new address with an old key.
13. **Codex keeps `unelevated` on Windows.** Without it a helper cannot even read. The limit is told to the user: a note in the team editor
    and a paragraph in the README.

## Part A: Rust (`crates/**`, `app/src-tauri/**`)

### `crates/mandor-core/src/provider.rs` (new, exported from lib.rs)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderApi { Anthropic, OpenaiResponses, OpenaiChat }

impl ProviderApi {
    pub fn runs_on(self, cli: CliId) -> bool;   // the table of decision 1
}

/// A provider the user added. It never holds the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// No deny_unknown_fields: an unknown field must not cost the user the whole app.json.
pub struct Provider { pub id: String, pub name: String, pub api: ProviderApi, pub base_url: String }

impl Provider {
    pub fn key_var(&self) -> String;            // "my-gw" -> "MANDOR_PROVIDER_MY_GW_KEY"
    pub fn is_local(&self) -> bool;             // decision 5
    pub fn origin(&self) -> Option<String>;     // "https://llm.example.com:8443", lower case, default port left out
    pub fn validate(&self) -> Result<(), MandorError>;  // ErrorKind::Usage
}
/// "My Gateway 2" -> "my-gateway-2": ASCII letters and digits, others become one hyphen.
pub fn provider_id(name: &str) -> String;
/// The same text as key_var for any id, and whether a variable is such a key.
pub fn is_provider_key_var(name: &str) -> bool; // ignores ASCII case; starts with MANDOR_PROVIDER_ and ends with _KEY
```

`validate`, in this order, each with its own message naming what is wrong:

- id: 1 to 32 characters, `a-z`, `0-9`, single `-`, starts with a letter; not one of `anthropic`, `openai`,
  `google`, `openrouter`, `mandor`.
- name: 1 to 40 characters after trimming, no control characters.
- base_url: at most 300 bytes; every character is ASCII alphanumeric or one of `. - _ ~ : / [ ]` (so no
  user name, query, fragment, percent sign, space, quote or shell character, because the URL becomes part
  of a command-line argument); scheme `https`, or `http` when local; a host that is not empty; a port of
  1 to 65535 when there is one; no `..` segment; `[`/`]` only around an IPv6 host. Parse by hand, without a new dependency.
  `localhost.evil.com`, `127.0.0.1.evil.com` and `http://127.1` are not local.
- the path must not end with an endpoint: `/messages`, `/chat/completions`, `/responses`; and for
  `anthropic` not with `/v1` (Claude Code and omp add `/v1/messages` themselves).
- A trailing `/` is removed by the caller before validating (`Provider::cleaned(self) -> Self`, which also
  trims name and URL).

### Spec and request

- `TaskSpec.provider: Option<Provider>` (serde default, skipped when none) and
  `TaskRequest.provider: Option<String>`, the id. `Runner::with_providers(host, Vec<Provider>)` and `Runner::providers()`; `Runner::new(host)` has
  none. An id the runner does not know is a `Usage` error of the task (kept in `prep_error`, like other problems). `TaskSpec::validate` with a provider: `provider.validate()`,
  `auth` is `ApiKey`, `api.runs_on(cli)`, and a model is present.
- `TaskSpec::model_label(&self) -> Option<String>`: `<provider id>/<model>` with a provider, else the model.
  Use it for the `tasks` row, the result's `model`, `Attempt.model`, `TaskInfo.model` and `Prepared.model` in mandor-mcp.
- `WorkerResult.provider: Option<String>`: the provider's name (serde default, skipped when none).
- `mandor run`, MCP tasks that name no agent, and probes pass `None`.

### Adapters

- `SpawnSpec.files: Vec<(PathBuf, Vec<u8>)>`, written by the runner after `create_dirs` through a temporary
  file and a rename (the temporary name contains the task id); a file that already has the same content is not written again.
  Empty for every existing case.
- A helper in `crates/mandor-adapters/src/provider.rs`:
  `custom_key(provider, host) -> Result<String, MandorError>`: the host's `key_var()`, else `"none"` when
  local, else `AuthMissing` ("the provider <name> has no key: save it in Settings, or set <VAR>").
- An adapter that gets a provider whose format it cannot run returns `ErrorKind::Usage`. This includes
  agy and OpenCode.
- **Claude Code:** the same flags, without `--max-budget-usd`. Environment: `ANTHROPIC_API_KEY` = the custom key,
  `ANTHROPIC_BASE_URL`, `CLAUDE_CONFIG_DIR` = `isolated/claude-provider`, `ANTHROPIC_DEFAULT_HAIKU_MODEL`,
  `ANTHROPIC_DEFAULT_SONNET_MODEL`, `ANTHROPIC_DEFAULT_OPUS_MODEL`, `ANTHROPIC_DEFAULT_FABLE_MODEL`, `CLAUDE_CODE_SUBAGENT_MODEL` =
  the model (background calls must not ask the gateway for another model), `CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST=1` (settings cannot change the address), `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`,
  `CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS=1`. The host's own `ANTHROPIC_API_KEY` is not read.
- **Codex:** `exec` as now plus these pairs, each after its own `-c`, with TOML literal strings (`'...'`; the
  validated characters contain no quote): `model_provider='mandor'`, `model_providers.mandor.name='mandor'`,
  `model_providers.mandor.base_url='<url>'`, `model_providers.mandor.env_key='MANDOR_PROVIDER_KEY'`,
  `model_providers.mandor.wire_api='responses'`, `model_providers.mandor.requires_openai_auth=false`, and on Windows
  `windows.sandbox='unelevated'` (see above; the sandbox stays on).
  Environment: `MANDOR_PROVIDER_KEY` = the custom key, `CODEX_HOME` = `isolated/codex-provider`; no
  `CODEX_API_KEY`. `build` and `session_decoder` both skip the app server when there is a provider.
- **omp:** folders `isolated/omp-provider/<id>-<16 hex digits>/{agent,config,data,state,cache}`; the digits are a
  stable hash (FNV-1a, 64 bits, written by hand) of API, URL and model, so tasks at the same time never share a different
  file. File `agent/models.yml`, JSON made with `serde_json`:
  `{"providers":{"mandor":{"baseUrl":URL,"apiKey":"MANDOR_PROVIDER_KEY","api":API,"models":[{"id":MODEL}]}}}`,
  API one of `anthropic-messages`, `openai-responses`, `openai-completions`. `--model mandor/<model>`.
  Environment `MANDOR_PROVIDER_KEY`; no other key.
- `redact::secrets` also gets the provider's host variable. The word `none` is too short to be redacted.

### Runner

- With a provider, every event is changed before `decoded.apply` and `on_event`
  (`AgentEvent::from_provider(&mut self, id: &str)` in mandor-core): costs become `None` / `CostSource::Unknown`
  in `Usage` and `ModelUsage`, and model names in `Started` and `ModelUsage` get the prefix `<id>/`.
  `events.jsonl` keeps the CLI's own lines.
- `price_of` returns `None` with a provider.
- `follow_up` and `prepare`: decision 8.
- The children that inherit Mandor's environment (`git.rs` status, `worktree.rs` `Git`, `detect.rs` `version_of`) lose every variable
  for which `is_provider_key_var` is true.

### Team

- `AgentSpec.provider: Option<String>` (the id; serde default, skipped when none).
- `check_team(team, providers: &[Provider], ctx)`. For a helper with a provider: unknown id is an error ("The provider
  <id> no longer exists", suggestion: choose another login or add it again in Settings); a format its CLI cannot run is an
  error that names the CLIs that can (suggestion); login must be an API key; a model is required, and for omp it needs no
  `provider/` prefix. A note for Claude Code: "Anthropic does not support Claude Code with models of
  other companies; they may work poorly" / "Anthropic tidak mendukung Claude Code dengan model perusahaan lain; hasilnya bisa
  kurang baik". For the main agent a provider is an error (decision 7).
- `mandor_mcp::TeamAgent.provider: Option<String>` (the id, `#[serde(skip)]`), passed into the request.

### App

- `AppConfig.providers: Vec<Provider>` (serde default). `host_env`, `Engine::new` and `Engine::reload` take
  `&AppConfig` instead of `&Settings` and build the runner with `with_providers`; `keys::apply_stored(host, providers)` also fills the provider
  variables (decision 4). `check_team` calls get `runner.providers()`.
- `save_provider`, `delete_provider`, `delete_provider_key`, `save_key`, `delete_key` and `save_settings` hold the config lock from their first read until
  `Engine::reload` returns, so a stale reload cannot replace a newer one (`reload` takes no config lock).
- **The terminal session and the acceptance check never get a provider key**: `mandor_term::plan` removes every variable for
  which `is_provider_key_var` is true (`build_check_env` already drops names ending in `_KEY`; add a test).
- Commands (register them in lib.rs):

```rust
pub(crate) struct ProviderView { #[serde(flatten)] provider: Provider, key_var: String, local: bool, in_env: bool, stored: bool, clis: Vec<CliId>, teams: Vec<String> /* names of teams that use it */ }
list_providers() -> Vec<ProviderView>
save_provider(id: Option<String>, name: String, api: ProviderApi, base_url: String, key: Option<String>) -> Result<ProviderView, String>
delete_provider(id: String) -> Result<(), String>
delete_provider_key(id: String) -> Result<(), String>
```

- `save_provider`: no id makes one from the name (`provider_id`; a taken or reserved one gets `-2`, `-3`…;
  a name without letters gives `provider`). The id never changes afterwards. The key passes the checks of `keys::save`
  (share them) and has at least 8 characters. When the origin changed and no key is given: if the new address is not local, refuse
  with "Enter the key again: the address changed" / "Isi key lagi: alamatnya berubah"; if it is local, the old stored key is simply not used and is
  deleted at the end. A new provider that is not local needs a key, or its variable in the environment. Where keys cannot be
  stored (not Windows), the message names the variable to set. Order: validate, write the credential (when a key is given), write
  `app.json`. When `app.json` fails, put back the previous credential value and the previous list, and return the error.
- `delete_provider`: refused while a team uses it (names them); removes the stored key first, then the entry.
- Each of these reloads the engine. A running task keeps what it started with.
- `TaskInfo.provider: Option<String>`: the provider's name.
- User-facing texts through `tr`/`tr!` in both languages, no em dash. Texts of crates that only speak English stay English.

### Tests (write these; do not weaken existing ones)

- provider.rs: valid and invalid URLs in a table (each rule above, IPv6 local, upper case host, look-alike local hosts,
  user:pass@, `%`, `"`, `&`, trailing endpoint), `origin`, `key_var`, `provider_id`, `runs_on`.
- Claude, Codex, omp adapters: exact environment and arguments with a provider; the host's
  `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `CODEX_API_KEY`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` values do not appear
  anywhere in the SpawnSpec; without a provider the SpawnSpec is the same as before; missing key is `AuthMissing`; local without key gives `none`;
  Codex with the app-server flag still uses `exec`; agy and OpenCode refuse.
- Runner e2e with the fake CLI: a provider task keeps no cost, records `<id>/<model>`, and the key is
  neither in `spec.json`, `events.jsonl`, `stderr.log`, `prompt.txt`, `result.json` nor `state.db`.
- Team: the cases above; an old `app.json` without `providers` loads. Terminal plan drops the provider keys.
- App: `save_provider` logic as a function with the key store passed in, so tests never touch the real
  Credential Manager: origin change without key refused, same origin keeps the key, a stored key of another origin is not used, a failing `app.json` write restores
  key and list, an environment key blocks an origin change, delete refused while used. An unknown field in a provider still loads the teams.
- `prepare` with a route and a provider is refused, an unknown id is refused, a failed provider task is never run again by another worker.
- `NO_PROXY` for a local provider, for each CLI, with and without a host value; not set for a remote one.

Verify: `cargo fmt --all --check`; `cargo clippy --workspace --exclude mandor-dev --all-targets --locked -- -D warnings`;
`cargo clippy -p mandor-dev --all-targets --locked -- -D warnings`; `cargo test --workspace --exclude mandor-dev --locked`;
`cargo test -p mandor-dev --locked`.

## Part B: window (`app/src/**`, `app/tests/**`)

- `api.ts`: `ProviderApi`, `Provider`, `ProviderView`, `AgentSpec.provider?: string | null`, `TaskInfo.provider: string | null`,
  the four calls (Tauri argument names are camelCase: `baseUrl`), and `PROVIDER_APIS` (id, label, hint, example):
  - `anthropic`: "Anthropic Messages" · "For Claude Code and omp. Without /v1 at the end." · `https://api.example.com/anthropic`
  - `openai_responses`: "OpenAI Responses" · "For Codex and omp. Usually ends with /v1." · `https://api.example.com/v1`
  - `openai_chat`: "OpenAI Chat Completions" · "For omp only, which only reads. Usually ends with /v1." · `https://api.example.com/v1`
- `store.svelte.ts`: `providers`, loaded with the teams and after each change; `providerName(id)`.
- New `Providers.svelte`, shown in Settings right after the API key table, heading "Custom providers" / "Provider kustom".
  Text: "Your own address, for example a company gateway or a local server. The key goes to this address only." It lists each provider
  (name, format, address, key state, the teams that use it) with **Edit** and **Delete** (confirm first, like deleting a key), and a form
  opened by **+ Add a provider**: Name, API format (select, with its hint), Address (base URL), API key (password field, `autocomplete="off"`).
  When editing, the key's placeholder is "Leave empty to keep the stored key". When the typed address has another origin than the saved one, a hint says
  the key must be entered again. The key field is emptied after saving and on cancel, and the key is never kept in the store.
  Errors in `role="alert"`, success in `role="status"`. Focus goes to the first field when the form opens and back to the button that opened it when it closes.
- `TeamEditor.svelte`, helpers only: the login select gets `<optgroup label="Custom provider">` with every provider whose `clis` contains the chosen CLI, plus the
  chosen one even when it does not fit (Rust explains why). Choosing one sets `auth = "api_key"` and `provider`; the other options clear
  `provider`. With a provider the model placeholder is "model name at this provider". When no provider fits the CLI and it is not agy or OpenCode, a small
  line says "Your own provider? Add it in Settings > Custom providers".
- `ready.ts`: `agentState` takes the providers; an agent with a provider keeps the install check first, and for omp `enabled` must be true too; then it is `ready` when that provider has a key (`stored || in_env || local`), else `mode` with the text
  "This provider has no key yet"; missing provider is `mode`. The CLI's own key state is not used then. `canUseLogin` is false with a provider.
- Where the login of an agent or a task is shown (`AgentRows`, `Teams`, `Conversation`, `WorkerTile`, `TaskBlock`…), show the provider's name instead of "API key". A task restored after a restart takes it from `WorkerResult.provider`.
- **Delete key** in the list for a stored key that is not needed (local address) or should go; where keys cannot be stored, the form shows `key_var` instead of the key field.
- Texts through `t(en, id)`. No em dash. svelte-check fails on warnings.
- Tests: `ready.test.mjs` for the provider cases; a test for the origin comparison (put it in a small `.ts` file without Svelte).

Verify: `npm --prefix app run check`; `npm --prefix app test`; `npm --prefix app run build -- --outDir <temp>`.

## Part C: documents

README (Settings/API keys, Team, ToS policy, experimental omp row, environment variable), CHANGELOG: Added (custom providers; an older
version ignores a helper's provider and would use the official address with your official key, so do not go back), Fixed (omp tools).

## Acceptance (main session)

1. All checks above, in parallel where the build lock allows.
2. Browser checks: new group `providers` (add, edit with another origin, delete refused, team choice, no key in what the window keeps).
3. The real Claude Code, Codex and omp through Mandor's own runner against the local fake server, with `HTTP_PROXY`/`HTTPS_PROXY` pointing to a recording proxy: the server
   gets only the fake key, the proxy never sees it in clear text, and every other host contacted is listed. A hostile `settings.json` in the isolated Claude folder
   does not change the address. One Codex `edit` task runs a shell command that writes a file; one that writes outside its worktree is refused
   in a folder with normal Windows permissions (see decision 13).
4. `opus-reviewer` on this PRD before the work and on the diff after it.

## Order of work

A1 `crates/**` (core, adapters, runner, term, mcp, cli, testkit) plus the mechanical literals in `app/src-tauri/**` that keep it compiling; then
A2 `app/src-tauri/**`. B runs beside A1 (no shared files). C at the end.

## Risks

- **A provider steers its helper.** With Codex and omp it can have any file of the user's account read and sent, saved logins included. Mandor
  does not pass logins, but cannot stop this; the team editor, Settings and the README say: only providers you trust.
- A waiting task keeps the address and key pair it was prepared with, also after the provider is changed or its key deleted.
- Managed (administrator) settings were not tested: Claude Code's need admin rights, and Codex's `managed_config.toml` ranks above `-c` and can choose another provider.

- A gateway that accepts only `Authorization: Bearer` does not work with Claude Code (`x-api-key` is sent).
- omp asks a few known paths of the address (`/v1/models`, `/version`…) with the key: same origin, so accepted.
- Workers can read their own environment, as they can today with the official keys.
- Going back to an older version: see Part C.
