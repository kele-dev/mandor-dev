# ToS policy

The policy table is compiled into the binary (`crates/mandor-core/src/policy.rs`) and only
changes with a release. Terms were last read on 2026-12-21. This is a reading of each
provider's public terms, not legal advice.

| CLI | API key | Subscription when Mandor starts it |
| --- | --- | --- |
| Claude Code | Yes, always `--bare` + `ANTHROPIC_API_KEY` | No. Use your subscription in your own interactive Claude Code session instead |
| Codex CLI | Yes (`CODEX_API_KEY`) | Opt-in, personal use, 1 task at a time |
| Antigravity CLI | No: its headless docs describe only its own login | Opt-in, personal use, 1 task at a time (the only mode); a helper can also work in a terminal for tasks that read |
| OpenCode | Yes, the key of the model's provider | No |
| omp | Yes, the key of the model's provider | No |

- The login mode is decided by Mandor, never guessed: `api_key` unless you pass
  `--auth subscription` or a catalog worker sets `auth = "subscription"`. A missing key is an
  error (`auth_missing`); Mandor never falls back to a subscription login.
- In subscription mode Mandor passes no key and the CLI uses its own saved login. Mandor
  cannot see which login that is, so the run is always treated as a subscription run.
- Subscription mode is refused when the table is more than 90 days old, and when `CI` or
  `GITHUB_ACTIONS` is set.
- A custom provider counts as API key mode. Its own terms are between you and that provider.
- Workers start from an empty environment. `CLAUDE_CODE_OAUTH_TOKEN`,
  `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_OAUTH_TOKEN` and other CLIs' keys are never passed on.
- A Claude Code worker reads only your own Claude Code settings, not the project's
  `.claude/settings.json`, which could send the key to another server.
- There is no flag or config to loosen any of this.
