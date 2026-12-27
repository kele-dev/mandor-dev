# Fixtures

Recorded stdout of each CLI, one JSON event per line, used by the decoder tests in
`crates/mandor-adapters/tests/fixtures.rs` and by the fake CLIs in `crates/mandor-testkit`.

`claude/real_invalid_key.jsonl` is a real recording: Claude Code 2.1.353 started by
`dalang run` (the earlier name of `mandor run`) with `--bare` and an invalid `ANTHROPIC_API_KEY` (2026-12-21). Only the init
line was trimmed to its main fields and its model name replaced.

The other v0.0 files are **synthetic**: they follow the event shapes in the official docs
(Claude Code headless and stream-json output, Codex non-interactive mode, read
2026-12-21) but were not captured from a real run, because no API key was available when
they were written. The conformance workflow (`.github/workflows/conformance.yml`) records
real output; replace these files with real recordings once it has run.

The v0.1 files for Antigravity (`agy/`), OpenCode (`opencode/`) and omp (`omp/`) are
**synthetic** too. `agy/` follows the Antigravity CLI headless docs; `opencode/` follows the
`opencode run --format json` source (version 2.6.6, commit fc2a107), because the docs do not
describe the JSON events; `omp/` follows `docs/rpc.md` in the oh-my-pi repository (commit
db511cf). All read 2026-12-21. None of the three CLIs has been run through Mandor yet.

`codex/app_server_ok.jsonl` holds the notifications of one `codex app-server` turn, which
the fake `codex` prints after `turn/start` (`stdin_mode: codex_app_server`). It is
**synthetic**, written from the protocol schema in the Codex sources
(`codex-rs/app-server-protocol`, read 2026-12-23); the handshake, the API key login with
`cli_auth_credentials_store="ephemeral"`, `thread/start` and `turn/start` were checked
against a real Codex 0.180.0 the same day (the turn itself could not reach the model).

`claude/model_usage_ok.jsonl` is **synthetic**: `read_only_ok.jsonl` with a `modelUsage` for a second, subagent model, following the Agent SDK cost docs (code.claude.com/docs/en/agent-sdk/cost-tracking, read 2026-12-25).

## Recording a reached limit

`fixtures/record-limit.mjs` records what a CLI prints when a made-up local server refuses it with a usage limit. Run it as `node fixtures/record-limit.mjs <case> <path to the CLI> <output file>`, with the cases `claude-plan`, `claude-key`, `codex-exec`, `codex-app-server`, `opencode-quota` and `opencode-rate`. It uses no real account or key, and the CLI gets only a small list of environment variables and an empty home folder.

`claude/limit_reached.jsonl`, `codex/limit_reached.jsonl`, `codex/app_server_limit_reached.jsonl`, `opencode/quota_reached.jsonl` and `opencode/rate_limit_retry.jsonl` were recorded this way on 2026-12-27 (OpenCode 2.6.7). Some of them were trimmed, so if a fresh recording differs, the fresh one is the reference. Run the script again when a new CLI version changes its messages.
