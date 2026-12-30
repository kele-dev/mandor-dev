<p align="center">
  <img src="app/public/logo.svg" width="96" height="96" alt="The logo of Mandor: a yellow hard hat above the letter M">
</p>

<h1 align="center">Mandor</h1>

<p align="center">
  One coding CLI gives the orders, the others do the work, each within its provider's terms.<br>
  <sub>App for Windows · Command for Windows, macOS and Linux · MIT or Apache-2.0</sub>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#tos-policy">ToS policy</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<!-- The window of the app with sample data. Two letters stand in for the logos of other programs (DESIGN.md, "Marks of the agents"). -->
<p align="center">
  <img src="docs/images/window.png" alt="The Mandor window: folders and tasks on the left, a conversation with @reviewer and @coder in the middle, and the changes of a task on the right with the buttons Apply, Pick files, Verify and Discard">
</p>

Mandor is a Windows app and a command, `mandor`, for the coding CLIs you already use: Claude Code,
Codex, Antigravity, OpenCode and omp. You write a task for an agent, Mandor runs it
in that agent's CLI and brings the result back. A *mandor* is a site foreman in Indonesian.

## What it does

- **A team for each project.** One main agent and up to three helpers, each with its own CLI, model and
  role, such as reviewer, coder or tester.
- **Changes you can take back.** An agent that writes works in a separate copy of your project. Its changes
  reach your folder as a patch, by themselves or after you press Apply, and you can undo them.
- **Your own check first.** Mandor runs your test command on the changes before they are applied.
- **Costs in view.** See the tokens per day and model, set a budget for a task, or have Mandor ask before it
  uses a paid API key.
- **From anywhere you work.** Use the window, `mandor run` in a terminal, or `mandor mcp` from your main CLI.

## Status

Mandor is in early development. This page describes the code on `main`, version **0.1.1**, which is not
published yet. The [latest release](https://github.com/kele-dev/mandor-dev/releases/latest) is older and
does not have everything shown here. See [Status and roadmap](docs/roadmap.md).

## Install

### Windows app

1. Download `mandor-dev_<version>_x64-setup.exe` from the
   [latest release](https://github.com/kele-dev/mandor-dev/releases/latest), under **Assets**.
2. Run it. It needs no admin rights. It is not code-signed yet, so SmartScreen warns the first time: choose
   **More info**, then **Run anyway**.
3. Open **Mandor** from the Start menu and choose a project folder.

Mandor works with the CLIs on your computer and does not bring its own.

### The `mandor` command

For Windows, macOS and Linux. Until 0.1.1 is published, name the release that you want:

```sh
# macOS, Linux
curl -fsSL https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.sh | MANDOR_VERSION=v0.3.1 sh
```

```powershell
# Windows, PowerShell
$env:MANDOR_VERSION = "v0.3.1"
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.ps1 | iex"
```

Other ways to install, building from source and moving from an older version are in
[Install](docs/install.md).

## Quick start

**In the app:** open a folder, pick a team and write a task to one of its agents:

```text
@reviewer review the last commit
```

**In a terminal:** let Codex make a change in `src/auth`, checked with your own test command.

```sh
export CODEX_API_KEY=...
mandor run --cli codex --kind edit --scope src/auth --accept "cargo test -p auth" \
  "Handle an expired token in login()"
mandor undo <task_id>      # take it back out
```

**From your main CLI:** add Mandor as an MCP server, then ask for a review by another CLI.

```sh
claude mcp add mandor -- mandor mcp     # Claude Code
codex mcp add mandor -- mandor mcp      # Codex
```

## ToS policy

**Rule number one: Mandor never breaks a provider's terms of service.** It never reads, copies, stores or
proxies the login of a CLI, and it uses a subscription only where the provider's terms allow it. No setting
loosens this.

| CLI | API key | Subscription when Mandor starts it |
| --- | --- | --- |
| Claude Code | Yes | No. Use it in your own interactive session |
| Codex | Yes | Opt-in, personal use, 1 task at a time |
| Antigravity (experimental) | No | Opt-in, personal use, 1 task at a time |
| OpenCode (experimental) | Yes | No |
| omp (experimental) | Yes | No |

This is a reading of each provider's public terms, not legal advice. The details are in
[ToS policy](docs/tos-policy.md).

## Documentation

| Page | What is in it |
| --- | --- |
| [Install](docs/install.md) | Every way to install, updates, moving from 0.2 to 0.4, Dalang or Sasori |
| [Desktop app](docs/desktop-app.md) | The window, teams, terminals, language, verification |
| [The `mandor` command](docs/cli.md) | `mandor run`, its flags, other commands, exit codes |
| [Main CLI (MCP)](docs/mcp.md) | The MCP tools, and forwarding to the app |
| [Safe writes](docs/safe-writes.md) | How changes are made, checked, applied and undone, `mandor.json` |
| [Workers, retries and budgets](docs/routing.md) | The worker catalog, retries, Spending Guard, budgets |
| [ToS policy](docs/tos-policy.md) | Which login is allowed for which CLI, and why |
| [Adapters](docs/adapters.md) | The Codex app server, and the experimental CLIs |
| [Development](docs/development.md) | The crates, building, testing, releases |
| [Status and roadmap](docs/roadmap.md) | Versions, what is next, earlier names |

## Contributing

Bug reports and ideas are welcome in [Issues](https://github.com/kele-dev/mandor-dev/issues). Before you
send a change, read [CONTRIBUTING.md](CONTRIBUTING.md). Report a security problem privately, as
[SECURITY.md](SECURITY.md) says.

## License

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at
your option. The licenses of the programs and packages that come with Mandor are listed in
[Third-party licenses](docs/development.md#third-party-licenses).

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by
you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or
conditions.
