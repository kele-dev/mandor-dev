//! What the panel starts: which CLI, from where, with which environment.

use std::path::{Path, PathBuf};

use mandor_adapters::codex::image_args;
use mandor_adapters::env::{EnvVars, build_env};
use mandor_adapters::{HostEnv, adapter_for};
use mandor_core::spec::validate_model;
use mandor_core::{AuthMode, CliId, Effort, is_provider_key_var, tr};

use crate::TermSpec;

/// Variables only Mandor's own workers read; the user's session does not get them.
const WORKER_ONLY_VARS: [&str; 3] = [
    "MANDOR_DEPTH",
    "MANDOR_EXPERIMENTAL",
    "MANDOR_CODEX_APP_SERVER",
];

/// Variables another terminal program sets for its own children; left in place, the CLI
/// would take this window for that program.
fn is_other_terminal_var(name: &str) -> bool {
    name.starts_with("HC_")
        || matches!(
            name,
            "OSC7577_TOKEN" | "TERM_PROGRAM" | "TERM_PROGRAM_VERSION"
        )
}

/// The CLIs the panel can run. Each one is the user's own interactive session, which is
/// the one place a subscription login of Claude Code may be used.
pub fn panel_supports(cli: CliId) -> bool {
    matches!(cli, CliId::Claude | CliId::Codex)
}

/// The agent of a terminal: which CLI, how it logs in, and which model it uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermAgent {
    pub cli: CliId,
    pub auth: AuthMode,
    /// Passed to the CLI as `--model`; blank or `None` uses the CLI's own default.
    pub model: Option<String>,
    /// `None` uses the CLI's own default.
    pub effort: Option<Effort>,
}

/// What a task terminal is started with.
#[derive(Debug, Clone, Copy)]
pub struct JobPlan<'a> {
    /// One for which [`CliId::terminal_auth`] is some.
    pub cli: CliId,
    pub prompt: &'a str,
    /// A task that reads runs in the user's own folder, so it may change nothing.
    pub writes: bool,
    pub model: Option<&'a str>,
    pub effort: Option<Effort>,
    /// The session the task goes on in; only Codex takes it.
    pub resume: Option<&'a str>,
    /// Pictures of the message; only Codex's screen starts with them.
    pub images: &'a [String],
    /// Where `turn-ended` writes the end of a turn.
    pub turn_file: &'a Path,
    /// `mandor-terminal`, which the CLI calls at the end of a turn.
    pub helper: &'a Path,
    /// For OpenCode and omp, the environment that their adapter builds for this run, with the
    /// API key and the folders of the run; empty for the others.
    pub env: &'a EnvVars,
}

/// The size of a task terminal before a window attaches.
const JOB_SIZE: (u16, u16) = (120, 30);

/// Builds the interactive CLI of one task, on the login of [`CliId::terminal_auth`]. Every
/// setting that decides what it may do is given here, in [`write_job_hook`] or in the
/// environment of [`JobPlan::env`], so the user's own config cannot widen it.
///
/// [`write_job_hook`] must run before the program starts.
pub fn plan_job(job: &JobPlan<'_>, host: &HostEnv, cwd: &Path) -> Result<TermSpec, String> {
    let (command, name) = match job.cli {
        CliId::Codex => ("codex", "Codex"),
        CliId::Agy => ("agy", "Antigravity"),
        CliId::Opencode => ("opencode", "OpenCode"),
        CliId::Omp => ("omp", "omp"),
        other => {
            return Err(tr!(
                "{} cannot work in a terminal",
                "{} tidak bisa bekerja di terminal",
                other.display_name()
            ));
        }
    };
    let mut program = mandor_proc::resolve_program(command, host.get("PATH"), cwd)
        .ok_or_else(|| tr!("{} is not on PATH", "{} tidak ditemukan di PATH", name))?;
    if job.cli == CliId::Opencode
        && let Some(exe) = npm_opencode(&program)
    {
        program = exe;
    }
    // cmd.exe would read the prompt as commands.
    if is_script(&program) {
        return Err(tr!(
            "{} is a script, which cannot take a task safely",
            "{} adalah skrip, yang tidak bisa menerima tugas dengan aman",
            program.display()
        ));
    }
    let (args, env) = match job.cli {
        CliId::Codex => (codex_job_args(job, cwd)?, task_env(host, &["CODEX_HOME"])),
        CliId::Agy => (agy_job_args(job)?, task_env(host, &[])),
        CliId::Opencode => (opencode_job_args(job)?, key_env(job)?),
        _ => (omp_job_args(job)?, key_env(job)?),
    };
    Ok(TermSpec {
        program,
        args,
        cwd: PathBuf::from(cwd),
        env,
        cols: JOB_SIZE.0,
        rows: JOB_SIZE.1,
    })
}

fn is_script(program: &Path) -> bool {
    program
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
}

/// npm installs OpenCode on Windows as `opencode.cmd` beside the folder of the package, which
/// holds the program that the script starts.
fn npm_opencode(script: &Path) -> Option<PathBuf> {
    let exe = script
        .parent()?
        .join("node_modules/opencode-ai/bin/opencode.exe");
    (is_script(script) && exe.is_file()).then_some(exe)
}

/// The environment of the adapter, for a program that draws in a terminal and whose connector
/// finds `mandor-terminal` and the turn file in it.
fn key_env(job: &JobPlan<'_>) -> Result<Vec<(String, String)>, String> {
    if job.env.0.is_empty() {
        return Err(no_environment());
    }
    let mut env = job.env.0.clone();
    for (name, value) in [
        ("TERM", "xterm-256color".to_string()),
        ("COLORTERM", "truecolor".to_string()),
        ("MANDOR_TERMINAL", job.helper.to_string_lossy().into_owned()),
        (
            "MANDOR_TURN_FILE",
            job.turn_file.to_string_lossy().into_owned(),
        ),
    ] {
        env.retain(|(k, _)| k != name);
        env.push((name.to_string(), value));
    }
    Ok(env)
}

fn no_environment() -> String {
    tr(
        "the environment of the terminal is missing",
        "environment terminal tidak ada",
    )
    .to_string()
}

/// A folder of the run that the environment of the adapter names.
fn env_dir(job: &JobPlan<'_>, name: &str) -> Result<PathBuf, String> {
    job.env
        .0
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| PathBuf::from(v))
        .ok_or_else(no_environment)
}

/// The environment of a worker's adapter, for a program that draws in a terminal.
pub(crate) fn task_env(host: &HostEnv, keys: &[&str]) -> Vec<(String, String)> {
    build_env(
        host,
        keys,
        vec![
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("COLORTERM".to_string(), "truecolor".to_string()),
        ],
    )
}

fn codex_job_args(job: &JobPlan<'_>, cwd: &Path) -> Result<Vec<String>, String> {
    let (approval, sandbox) = if job.writes {
        ("on-request", "workspace-write")
    } else {
        ("never", "read-only")
    };
    let helper = toml_literal(&job.helper.to_string_lossy());
    let settings = [
        "sandbox_workspace_write.writable_roots=[]".to_string(),
        "sandbox_workspace_write.network_access=false".to_string(),
        "model_provider='openai'".to_string(),
        "windows.sandbox='unelevated'".to_string(),
        "check_for_update_on_startup=false".to_string(),
        // Complete, so that it is valid without an entry of the user; off, so that a worker
        // cannot hand out tasks.
        format!("mcp_servers.mandor={{command={helper},args=['mcp'],enabled=false}}"),
        format!(
            "notify=[{helper},'turn-ended','--file',{}]",
            toml_literal(&job.turn_file.to_string_lossy())
        ),
    ];
    // First: the option takes every value up to the next one.
    let mut args = image_args(job.images).map_err(|e| e.message)?;
    args.extend(["--ask-for-approval", approval, "--sandbox", sandbox].map(String::from));
    args.extend(settings.into_iter().flat_map(|s| ["-c".to_string(), s]));
    push_model(&mut args, job.model)?;
    if let Some(effort) = job.effort.map(Effort::as_str) {
        args.extend([
            "-c".to_string(),
            format!("model_reasoning_effort='{effort}'"),
        ]);
    }
    if job.resume.is_some() {
        // Without `-C` a resumed session works in the folder of the old one.
        args.insert(0, "resume".to_string());
        args.extend(["-C".to_string(), cwd.to_string_lossy().into_owned()]);
    }
    // After `--`, a prompt that starts with `-` is still the prompt.
    args.push("--".to_string());
    args.extend(job.resume.map(String::from));
    args.push(job.prompt.to_string());
    Ok(args)
}

fn agy_job_args(job: &JobPlan<'_>) -> Result<Vec<String>, String> {
    // A task that writes needs a private copy, a new folder that Antigravity asks to trust.
    reads_only(job, "Antigravity")?;
    // A deny rule wins in every mode and over the user's own settings.
    let settings = serde_json::json!({
        "permissions": { "deny": ["write_file(*)", "command(*)", "mcp(*)"] }
    });
    let mut args = vec![
        "--no-server".to_string(),
        "--settings".to_string(),
        settings.to_string(),
        "--add-dir".to_string(),
        agy_hook_dir(job.turn_file).to_string_lossy().into_owned(),
    ];
    push_model(&mut args, job.model)?;
    if let Some(effort) = job.effort.map(Effort::as_str) {
        args.extend(["--effort".to_string(), effort.to_string()]);
    }
    // In one argument, a prompt that starts with `-` is still the prompt.
    args.push(format!("--prompt-interactive={}", job.prompt));
    Ok(args)
}

fn reads_only(job: &JobPlan<'_>, name: &str) -> Result<(), String> {
    if job.writes {
        return Err(tr!(
            "{} works in a terminal on tasks that only read",
            "{} bekerja di terminal hanya untuk tugas yang membaca saja",
            name
        ));
    }
    Ok(())
}

fn opencode_job_args(job: &JobPlan<'_>) -> Result<Vec<String>, String> {
    // The `plan` agent and the config of the connector both refuse changes.
    reads_only(job, "OpenCode")?;
    let mut args = vec!["--agent".to_string(), "plan".to_string()];
    push_model(&mut args, job.model)?;
    // In one argument, a prompt that starts with `-` is still the prompt.
    args.push(format!("--prompt={}", job.prompt));
    Ok(args)
}

/// The connector's hook and config of omp, in the agent folder of the run.
fn omp_files(job: &JobPlan<'_>) -> Result<(PathBuf, PathBuf), String> {
    let dir = env_dir(job, "PI_CODING_AGENT_DIR")?;
    Ok((dir.join("mandor.yml"), dir.join("mandor.js")))
}

fn omp_job_args(job: &JobPlan<'_>) -> Result<Vec<String>, String> {
    reads_only(job, "omp")?;
    let (config, hook) = omp_files(job)?;
    let mut args: Vec<String> = [
        "--no-session",
        "--no-extensions",
        "--no-skills",
        "--no-lsp",
        "--no-title",
        "--offline",
        "--only-mcp=none",
        "--tools",
        "read,grep,glob",
        "--approval-mode",
        "always-ask",
        "--config",
    ]
    .map(String::from)
    .into();
    args.push(config.to_string_lossy().into_owned());
    push_model(&mut args, job.model)?;
    if let Some(effort) = job.effort.map(Effort::as_str) {
        args.extend(["--thinking".to_string(), effort.to_string()]);
    }
    args.extend([
        "--hook".to_string(),
        hook.to_string_lossy().into_owned(),
        // After `--`, a prompt that starts with `-` is still the prompt.
        "--".to_string(),
        job.prompt.to_string(),
    ]);
    Ok(args)
}

/// Adds `--model`, unless the model is blank or `None`.
fn push_model(args: &mut Vec<String>, model: Option<&str>) -> Result<(), String> {
    if let Some(model) = model.map(str::trim).filter(|m| !m.is_empty()) {
        validate_model(model).map_err(|_| {
            tr!(
                "Invalid model name: {}",
                "Nama model tidak valid: {}",
                model
            )
        })?;
        args.extend(["--model".to_string(), model.to_string()]);
    }
    Ok(())
}

/// The folder of the run that Antigravity gets with `--add-dir`, for its hook.
fn agy_hook_dir(turn_file: &Path) -> PathBuf {
    turn_file.with_file_name("agy-hook")
}

/// Writes what the CLI of `job` needs on disk before it starts, to report the end of a turn:
/// the hook of Antigravity in a folder of the run, the connector of OpenCode or omp in the
/// folders of the adapter's environment. Nothing goes into the project or the user's config.
/// Codex gets everything as arguments.
pub fn write_job_hook(job: &JobPlan<'_>) -> Result<(), String> {
    match job.cli {
        CliId::Agy => write_agy_hook(job),
        CliId::Opencode => write_opencode_files(job),
        CliId::Omp => write_omp_files(job),
        _ => Ok(()),
    }
}

fn write_file(path: &Path, content: &str) -> Result<(), String> {
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(path, content))
        .map_err(|e| {
            tr!(
                "cannot write the hook of the terminal: {}",
                "hook terminal tidak bisa ditulis: {}",
                e
            )
        })
}

fn write_opencode_files(job: &JobPlan<'_>) -> Result<(), String> {
    let own = env_dir(job, "OPENCODE_CONFIG_DIR")?;
    let shared = env_dir(job, "XDG_CONFIG_HOME")?.join("opencode");
    // With these, OpenCode does not first install `@opencode-ai/plugin` from the internet.
    for dir in [&own, &shared] {
        write_file(
            &dir.join("package-lock.json"),
            include_str!("connectors/package-lock.json"),
        )?;
        std::fs::create_dir_all(dir.join("node_modules")).map_err(|e| {
            tr!(
                "cannot write the hook of the terminal: {}",
                "hook terminal tidak bisa ditulis: {}",
                e
            )
        })?;
    }
    let config = serde_json::json!({
        "$schema": "https://opencode.ai/config.json",
        "share": "disabled",
        "autoupdate": false,
        "permission": { "edit": "deny", "bash": "deny", "webfetch": "deny" }
    });
    write_file(&own.join("opencode.json"), &config.to_string())?;
    write_file(
        &own.join("plugins/mandor.js"),
        include_str!("connectors/opencode.js"),
    )
}

fn write_omp_files(job: &JobPlan<'_>) -> Result<(), String> {
    let (config, hook) = omp_files(job)?;
    // JSON is valid YAML.
    let settings = serde_json::json!({
        "startup": { "setupWizard": false, "checkUpdate": false },
        "dev": { "autoqa": false },
        "telemetry": { "otlpExportEnabled": false },
        "marketplace": { "autoUpdate": "off" }
    });
    write_file(&config, &settings.to_string())?;
    write_file(&hook, include_str!("connectors/omp.js"))
}

fn write_agy_hook(job: &JobPlan<'_>) -> Result<(), String> {
    // cmd.exe would change a `%`, and a `"` would end the quoted path.
    let quoted = |path: &Path| match path.to_str() {
        Some(text) if !text.contains(['%', '"']) => Ok(format!("\"{text}\"")),
        _ => Err(tr!(
            "the path {} cannot be used in a hook command",
            "path {} tidak bisa dipakai di perintah hook",
            path.display()
        )),
    };
    let command = format!(
        "{} turn-ended --agy --file {}",
        quoted(job.helper)?,
        quoted(job.turn_file)?
    );
    let hooks = serde_json::json!({
        "mandor-turn": {
            "Stop": [{ "type": "command", "command": command, "timeout": 20 }]
        }
    });
    let file = agy_hook_dir(job.turn_file).join(".agents/hooks.json");
    write_file(&file, &hooks.to_string())
}

/// What Claude Code as the main agent is told on top of the MCP server's instructions, which a
/// plugin with its own subagents can outweigh. ASCII without double quotes, `%` or line breaks,
/// because an npm install of Claude Code starts through a `.cmd` file.
const LEAD: &str = "You are @main, the main agent of the user's team in Mandor. The user gives orders only to you \
and names no agent. Start every order that changes files, or needs research, a review or tests, \
with mandor_context and mandor_workers of the mandor MCP server, and follow that server's \
instructions: you decide which agent of the team does what, send each one a complete task with \
mandor_delegate or mandor_fanout, and answer its questions with mandor_reply. The user chose \
this team for this terminal, so where a skill, plugin or hook tells you to hand work to a \
subagent, or to choose a path for it, hand it to an agent of the team instead. Only a question, \
or a change of a few lines in one file, you handle yourself.";

/// How the main agent reaches the MCP server of the app.
#[derive(Debug, Clone)]
pub struct McpLink {
    /// The app's own program; it serves MCP with the argument `mcp`.
    pub command: PathBuf,
    pub data_dir: PathBuf,
    /// The file for Claude Code's `--mcp-config`.
    pub config_file: PathBuf,
}

/// Builds the session for `agent` in `cwd`.
///
/// With a subscription login the CLI's API key variables are removed, so it uses its own
/// saved login and nothing is billed to a key by accident. With an API key login one of
/// those variables must be set (in the environment or Credential Manager); Mandor passes
/// it on and nothing else. No flag that changes how the CLI logs in is ever added.
pub fn plan(
    agent: &TermAgent,
    host: &HostEnv,
    cwd: &Path,
    cols: u16,
    rows: u16,
    mcp: Option<&McpLink>,
) -> Result<TermSpec, String> {
    let (cli, auth) = (agent.cli, agent.auth);
    if !panel_supports(cli) {
        return Err(tr!(
            "The terminal can only run Claude Code and Codex, not {}",
            "Terminal baru bisa menjalankan Claude Code dan Codex, bukan {}",
            cli.display_name()
        ));
    }
    let adapter = adapter_for(cli).map_err(|e| e.message)?;
    let mut env = host.clone();
    for v in WORKER_ONLY_VARS {
        env.remove(v);
    }
    // The key of a custom provider is for its workers only.
    let provider_keys: Vec<String> = host
        .vars()
        .into_iter()
        .filter(|(k, _)| is_provider_key_var(k))
        .map(|(k, _)| k.to_string())
        .collect();
    for v in &provider_keys {
        env.remove(v);
    }
    let other_terminal_vars: Vec<String> = host
        .vars()
        .into_iter()
        .filter(|(k, _)| is_other_terminal_var(k))
        .map(|(k, _)| k.to_string())
        .collect();
    for v in &other_terminal_vars {
        env.remove(v);
    }
    match auth {
        AuthMode::Subscription => {
            for v in adapter.api_key_vars() {
                env.remove(v);
            }
        }
        AuthMode::ApiKey => {
            if !adapter
                .api_key_vars()
                .iter()
                .any(|v| env.non_empty(v).is_some())
            {
                return Err(tr!(
                    "This agent uses an API key, but {} is not set. Save it in Settings > API key",
                    "Agen ini memakai API key, tapi {} belum ada. Simpan di Pengaturan > API key",
                    adapter.api_key_vars().join(tr(" or ", " atau "))
                ));
            }
        }
    }
    env.set("TERM", "xterm-256color");
    env.set("COLORTERM", "truecolor");
    let program = mandor_proc::resolve_program(adapter.program(), host.get("PATH"), cwd)
        .ok_or_else(|| {
            tr!(
                "{} is not on PATH. Install it, then open the terminal again",
                "{} tidak ditemukan di PATH. Pasang dulu, lalu buka terminal lagi",
                cli.display_name()
            )
        })?;
    let mut args = match (cli, mcp) {
        (CliId::Claude, Some(link)) => vec![
            "--mcp-config".to_string(),
            link.config_file.to_string_lossy().into_owned(),
            "--append-system-prompt".to_string(),
            LEAD.to_string(),
        ],
        (CliId::Codex, Some(link)) => codex_args(link),
        _ => vec![],
    };
    push_model(&mut args, agent.model.as_deref())?;
    if let Some(effort) = agent.effort.map(Effort::as_str) {
        args.extend(match cli {
            CliId::Codex => [
                "-c".to_string(),
                format!("model_reasoning_effort='{effort}'"),
            ],
            _ => ["--effort".to_string(), effort.to_string()],
        });
    }
    Ok(TermSpec {
        program,
        args,
        cwd: PathBuf::from(cwd),
        env: env
            .vars()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        cols,
        rows,
    })
}

/// The sign-in of a CLI on its subscription: the session of [`plan`] without model, effort and
/// MCP link, with the CLI's own login command as its arguments. The program and the
/// environment are those of `plan`; the panel does not run Antigravity, so its sign-in gets the
/// environment of its tasks, which holds no API key.
pub fn plan_login(
    cli: CliId,
    host: &HostEnv,
    cwd: &Path,
    cols: u16,
    rows: u16,
) -> Result<TermSpec, String> {
    if cli == CliId::Agy {
        let program =
            mandor_proc::resolve_program("agy", host.get("PATH"), cwd).ok_or_else(|| {
                tr!(
                    "{} is not on PATH. Install it, then open the terminal again",
                    "{} tidak ditemukan di PATH. Pasang dulu, lalu buka terminal lagi",
                    cli.display_name()
                )
            })?;
        return Ok(TermSpec {
            program,
            args: vec!["login".to_string()],
            cwd: PathBuf::from(cwd),
            env: task_env(host, &[]),
            cols,
            rows,
        });
    }
    let agent = TermAgent {
        cli,
        auth: AuthMode::Subscription,
        model: None,
        effort: None,
    };
    let mut spec = plan(&agent, host, cwd, cols, rows, None)?;
    spec.args = match cli {
        CliId::Codex => vec!["login".to_string()],
        _ => ["auth", "login", "--claudeai"].map(String::from).into(),
    };
    Ok(spec)
}

/// Codex takes the MCP server as `-c` settings, each pair after its own `-c`.
fn codex_args(link: &McpLink) -> Vec<String> {
    let pairs = [
        format!(
            "mcp_servers.mandor.command={}",
            toml_literal(&link.command.to_string_lossy())
        ),
        "mcp_servers.mandor.args=['mcp']".to_string(),
        format!(
            "mcp_servers.mandor.env.MANDOR_DATA_DIR={}",
            toml_literal(&link.data_dir.to_string_lossy())
        ),
        // Longer than the longest wait the app allows, so a wait is never cut by Codex.
        "mcp_servers.mandor.tool_timeout_sec=660".to_string(),
    ];
    pairs
        .into_iter()
        .flat_map(|p| ["-c".to_string(), p])
        .collect()
}

/// A TOML literal string: `'...'`, or `'''...'''` when the text has a single quote.
fn toml_literal(text: &str) -> String {
    if text.contains('\'') {
        format!("'''{text}'''")
    } else {
        format!("'{text}'")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(cli: CliId, auth: AuthMode) -> TermAgent {
        TermAgent {
            cli,
            auth,
            model: None,
            effort: None,
        }
    }

    fn host_with(bin: &Path, extra: &[(&str, &str)]) -> HostEnv {
        let mut pairs = vec![("PATH".to_string(), bin.to_string_lossy().into_owned())];
        pairs.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        HostEnv::from_pairs(pairs)
    }

    fn fake_cli(dir: &Path, name: &str) {
        let file = dir.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        });
        std::fs::write(&file, "").expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        }
    }

    fn var<'a>(spec: &'a TermSpec, name: &str) -> Option<&'a str> {
        spec.env
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn link(command: &str) -> McpLink {
        McpLink {
            command: PathBuf::from(command),
            data_dir: PathBuf::from(r"C:\Users\me\AppData\Roaming\Mandor"),
            config_file: PathBuf::from(r"C:\Users\me\AppData\Roaming\Mandor\mcp.json"),
        }
    }

    #[test]
    fn a_sign_in_runs_the_login_of_each_cli_without_a_key() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        fake_cli(bin.path(), "claude");
        fake_cli(bin.path(), "agy");
        let host = host_with(
            bin.path(),
            &[
                ("ANTHROPIC_API_KEY", "sk-a"),
                ("OPENAI_API_KEY", "sk-o"),
                ("HOME", "/h"),
            ],
        );
        let codex = plan_login(CliId::Codex, &host, bin.path(), 80, 24).expect("codex");
        assert_eq!(codex.args, ["login"]);
        assert!(codex.program.starts_with(bin.path()));
        let claude = plan_login(CliId::Claude, &host, bin.path(), 80, 24).expect("claude");
        assert_eq!(claude.args, ["auth", "login", "--claudeai"]);
        let agy = plan_login(CliId::Agy, &host, bin.path(), 80, 24).expect("agy");
        assert_eq!(agy.args, ["login"]);
        assert!(agy.env.iter().all(|(k, _)| !k.ends_with("_API_KEY")));
        // Each CLI loses its own key; the other key is left as `plan` leaves it.
        for (s, key, value) in [
            (&codex, "OPENAI_API_KEY", "sk-o"),
            (&claude, "ANTHROPIC_API_KEY", "sk-a"),
        ] {
            assert_eq!(var(s, key), None);
            assert!(s.env.iter().all(|(_, v)| v != value));
            assert_eq!(var(s, "HOME"), Some("/h"));
        }
    }

    #[test]
    fn a_subscription_session_gets_no_api_key() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "claude");
        let host = host_with(
            bin.path(),
            &[
                ("ANTHROPIC_API_KEY", "sk-test"),
                ("MANDOR_DEPTH", "1"),
                ("HOME", "/h"),
            ],
        );
        let s = plan(
            &agent(CliId::Claude, AuthMode::Subscription),
            &host,
            bin.path(),
            80,
            24,
            None,
        )
        .expect("plan");
        assert_eq!(var(&s, "ANTHROPIC_API_KEY"), None);
        assert_eq!(var(&s, "MANDOR_DEPTH"), None);
        assert_eq!(var(&s, "HOME"), Some("/h"));
        assert_eq!(var(&s, "TERM"), Some("xterm-256color"));
        assert!(s.args.is_empty(), "no flags are added: {:?}", s.args);
        assert!(s.program.starts_with(bin.path()));
    }

    #[test]
    fn an_api_key_session_needs_the_key_and_keeps_it() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        let none = host_with(bin.path(), &[]);
        let err = plan(
            &agent(CliId::Codex, AuthMode::ApiKey),
            &none,
            bin.path(),
            80,
            24,
            None,
        )
        .expect_err("no key");
        assert!(err.contains("API key"), "{err}");
        let with = host_with(bin.path(), &[("OPENAI_API_KEY", "sk-x")]);
        let s = plan(
            &agent(CliId::Codex, AuthMode::ApiKey),
            &with,
            bin.path(),
            80,
            24,
            None,
        )
        .expect("plan");
        assert_eq!(var(&s, "OPENAI_API_KEY"), Some("sk-x"));
    }

    #[test]
    fn other_clis_and_missing_programs_are_refused() {
        let bin = tempfile::tempdir().expect("tmp");
        let host = host_with(bin.path(), &[]);
        let err = plan(
            &agent(CliId::Opencode, AuthMode::ApiKey),
            &host,
            bin.path(),
            80,
            24,
            None,
        )
        .expect_err("opencode");
        assert!(err.contains("Claude Code and Codex"), "{err}");
        let err = plan(
            &agent(CliId::Claude, AuthMode::Subscription),
            &host,
            bin.path(),
            80,
            24,
            None,
        )
        .expect_err("missing");
        assert!(err.contains("not on PATH"), "{err}");
    }

    #[test]
    fn no_session_gets_the_key_of_a_custom_provider() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "claude");
        let host = host_with(
            bin.path(),
            &[
                ("ANTHROPIC_API_KEY", "sk-test"),
                ("MANDOR_PROVIDER_GW_KEY", "secret-key"),
            ],
        );
        for auth in [AuthMode::Subscription, AuthMode::ApiKey] {
            let s =
                plan(&agent(CliId::Claude, auth), &host, bin.path(), 80, 24, None).expect("plan");
            assert_eq!(var(&s, "MANDOR_PROVIDER_GW_KEY"), None);
            assert!(s.env.iter().all(|(_, v)| v != "secret-key"));
        }
    }

    #[test]
    fn claude_gets_the_mcp_config_file() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "claude");
        let host = host_with(bin.path(), &[]);
        let mcp = link(r"C:\Program Files\Mandor\mandor-dev.exe");
        let s = plan(
            &agent(CliId::Claude, AuthMode::Subscription),
            &host,
            bin.path(),
            80,
            24,
            Some(&mcp),
        )
        .expect("plan");
        assert_eq!(
            s.args,
            vec![
                "--mcp-config".to_string(),
                mcp.config_file.to_string_lossy().into_owned(),
                "--append-system-prompt".to_string(),
                LEAD.to_string(),
            ]
        );
        assert!(LEAD.is_ascii() && !LEAD.contains(['"', '%', '\n']));
    }

    #[test]
    fn codex_gets_the_mcp_settings_without_double_quotes() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        let host = host_with(bin.path(), &[]);
        let mcp = link(r"C:\Program Files\Mandor\mandor-dev.exe");
        let s = plan(
            &agent(CliId::Codex, AuthMode::Subscription),
            &host,
            bin.path(),
            80,
            24,
            Some(&mcp),
        )
        .expect("plan");
        assert_eq!(
            s.args,
            vec![
                "-c".to_string(),
                r"mcp_servers.mandor.command='C:\Program Files\Mandor\mandor-dev.exe'".to_string(),
                "-c".to_string(),
                "mcp_servers.mandor.args=['mcp']".to_string(),
                "-c".to_string(),
                r"mcp_servers.mandor.env.MANDOR_DATA_DIR='C:\Users\me\AppData\Roaming\Mandor'"
                    .to_string(),
                "-c".to_string(),
                "mcp_servers.mandor.tool_timeout_sec=660".to_string(),
            ]
        );
        assert!(s.args.iter().all(|a| !a.contains('"')), "{:?}", s.args);
    }

    #[test]
    fn a_path_with_a_single_quote_uses_triple_quotes() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        let host = host_with(bin.path(), &[]);
        let mcp = link(r"C:\Users\O'Brien\x.exe");
        let s = plan(
            &agent(CliId::Codex, AuthMode::Subscription),
            &host,
            bin.path(),
            80,
            24,
            Some(&mcp),
        )
        .expect("plan");
        assert!(
            s.args
                .contains(&r"mcp_servers.mandor.command='''C:\Users\O'Brien\x.exe'''".to_string()),
            "{:?}",
            s.args
        );
    }

    #[test]
    fn the_model_comes_last_for_claude_code() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "claude");
        let host = host_with(bin.path(), &[]);
        let mcp = link(r"C:\Program Files\Mandor\mandor-dev.exe");
        let main = TermAgent {
            model: Some("claude-opus-4-5".to_string()),
            ..agent(CliId::Claude, AuthMode::Subscription)
        };
        let s = plan(&main, &host, bin.path(), 80, 24, Some(&mcp)).expect("plan");
        assert_eq!(
            s.args,
            vec![
                "--mcp-config".to_string(),
                mcp.config_file.to_string_lossy().into_owned(),
                "--append-system-prompt".to_string(),
                LEAD.to_string(),
                "--model".to_string(),
                "claude-opus-4-5".to_string(),
            ]
        );
    }

    #[test]
    fn the_model_comes_last_for_codex() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        let host = host_with(bin.path(), &[]);
        let mcp = link(r"C:\Program Files\Mandor\mandor-dev.exe");
        let main = TermAgent {
            model: Some("gpt-5".to_string()),
            ..agent(CliId::Codex, AuthMode::Subscription)
        };
        let s = plan(&main, &host, bin.path(), 80, 24, Some(&mcp)).expect("plan");
        assert!(
            s.args
                .ends_with(&["--model".to_string(), "gpt-5".to_string()]),
            "{:?}",
            s.args
        );
    }

    #[test]
    fn a_blank_model_adds_nothing() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "claude");
        let host = host_with(bin.path(), &[]);
        let main = TermAgent {
            model: Some("   ".to_string()),
            ..agent(CliId::Claude, AuthMode::Subscription)
        };
        let s = plan(&main, &host, bin.path(), 80, 24, None).expect("plan");
        assert!(s.args.is_empty(), "{:?}", s.args);
    }

    #[test]
    fn an_invalid_model_is_refused() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "claude");
        let host = host_with(bin.path(), &[]);
        for model in ["-x", "a b"] {
            let main = TermAgent {
                model: Some(model.to_string()),
                ..agent(CliId::Claude, AuthMode::Subscription)
            };
            let err = plan(&main, &host, bin.path(), 80, 24, None).expect_err("model");
            assert!(err.contains("Invalid model name"), "{err}");
        }
    }

    #[test]
    fn another_terminal_programs_variables_are_removed() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "claude");
        let host = host_with(
            bin.path(),
            &[
                ("HC_SESSION", "mandor"),
                ("HC_TERMINAL_ID", "1"),
                ("OSC7577_TOKEN", "t"),
                ("TERM_PROGRAM", "herdr"),
                ("TERM_PROGRAM_VERSION", "0.1"),
                ("KEEP_ME", "yes"),
            ],
        );
        let s = plan(
            &agent(CliId::Claude, AuthMode::Subscription),
            &host,
            bin.path(),
            80,
            24,
            None,
        )
        .expect("plan");
        for name in [
            "HC_SESSION",
            "HC_TERMINAL_ID",
            "OSC7577_TOKEN",
            "TERM_PROGRAM",
            "TERM_PROGRAM_VERSION",
        ] {
            assert_eq!(var(&s, name), None, "{name}");
        }
        assert_eq!(var(&s, "KEEP_ME"), Some("yes"));
    }

    fn job<'a>(prompt: &'a str, writes: bool) -> JobPlan<'a> {
        JobPlan {
            cli: CliId::Codex,
            prompt,
            writes,
            model: None,
            effort: None,
            resume: None,
            images: &[],
            turn_file: Path::new(r"C:\runs\t\turn.json"),
            helper: Path::new(r"C:\Program Files\Mandor\mandor-terminal.exe"),
            env: &NO_ENV,
        }
    }

    static NO_ENV: EnvVars = EnvVars(Vec::new());

    /// What the adapter gives for a run whose folders are under `root`.
    fn adapter_env(root: &Path) -> EnvVars {
        let dir = |name: &str| root.join(name).to_string_lossy().into_owned();
        EnvVars(
            [
                ("OPENAI_API_KEY", "sk-in-the-environment".to_string()),
                ("OPENCODE_CONFIG_DIR", dir("opencode-config")),
                ("XDG_CONFIG_HOME", dir("config")),
                ("PI_CODING_AGENT_DIR", dir("agent")),
            ]
            .map(|(k, v)| (k.to_string(), v))
            .into(),
        )
    }

    const ODD_PROMPT: &str = "-x \"quoted\" and 'single'\nsecond line %PATH% & echo @file";

    #[test]
    fn opencode_and_omp_tasks_get_exactly_these_arguments_and_the_key_only_in_the_environment() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "opencode");
        fake_cli(bin.path(), "omp");
        let host = host_with(bin.path(), &[("ANTHROPIC_API_KEY", "sk-of-the-host")]);
        let root = bin.path().join("cli");
        let env = adapter_env(&root);
        let agent = root.join("agent");
        let config = agent.join("mandor.yml").to_string_lossy().into_owned();
        let hook = agent.join("mandor.js").to_string_lossy().into_owned();
        let prompt_arg = format!("--prompt={ODD_PROMPT}");
        let opencode: Vec<&str> = vec!["--agent", "plan", "--model", "openai/gpt-x", &prompt_arg];
        let omp: Vec<&str> = vec![
            "--no-session",
            "--no-extensions",
            "--no-skills",
            "--no-lsp",
            "--no-title",
            "--offline",
            "--only-mcp=none",
            "--tools",
            "read,grep,glob",
            "--approval-mode",
            "always-ask",
            "--config",
            &config,
            "--model",
            "openai/gpt-x",
            "--thinking",
            "low",
            "--hook",
            &hook,
            "--",
            ODD_PROMPT,
        ];
        for (cli, effort, want) in [
            (CliId::Opencode, None, opencode),
            (CliId::Omp, Some(Effort::Low), omp),
        ] {
            let task = JobPlan {
                cli,
                model: Some("openai/gpt-x"),
                effort,
                env: &env,
                ..job(ODD_PROMPT, false)
            };
            let s = plan_job(&task, &host, bin.path()).expect("plan");
            assert_eq!(s.args, want);
            let mut names: Vec<&str> = s.env.iter().map(|(k, _)| k.as_str()).collect();
            names.sort_unstable();
            assert_eq!(
                names,
                [
                    "COLORTERM",
                    "MANDOR_TERMINAL",
                    "MANDOR_TURN_FILE",
                    "OPENAI_API_KEY",
                    "OPENCODE_CONFIG_DIR",
                    "PI_CODING_AGENT_DIR",
                    "TERM",
                    "XDG_CONFIG_HOME",
                ]
            );
            assert_eq!(var(&s, "OPENAI_API_KEY"), Some("sk-in-the-environment"));
            assert_eq!(var(&s, "MANDOR_TURN_FILE"), Some(r"C:\runs\t\turn.json"));
            for shown in [format!("{s:?}"), format!("{task:?}"), s.args.join(" ")] {
                assert!(!shown.contains("sk-in-the-environment"), "{shown}");
            }

            let writing = JobPlan {
                writes: true,
                ..task
            };
            let err = plan_job(&writing, &host, bin.path()).expect_err("writes");
            assert!(err.contains("only read"), "{err}");
            let bare = JobPlan {
                env: &NO_ENV,
                ..task
            };
            assert!(plan_job(&bare, &host, bin.path()).is_err());
        }
    }

    #[test]
    fn the_connector_files_are_written_into_the_folders_of_the_run() {
        let dir = tempfile::tempdir().expect("tmp");
        let env = adapter_env(dir.path());
        for cli in [CliId::Opencode, CliId::Omp] {
            let task = JobPlan {
                cli,
                env: &env,
                ..job("p", false)
            };
            write_job_hook(&task).expect("files");
        }
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).expect(name);
        let json =
            |name: &str| -> serde_json::Value { serde_json::from_str(&read(name)).expect("json") };
        assert_eq!(
            json("opencode-config/opencode.json"),
            serde_json::json!({
                "$schema": "https://opencode.ai/config.json",
                "share": "disabled",
                "autoupdate": false,
                "permission": { "edit": "deny", "bash": "deny", "webfetch": "deny" }
            })
        );
        for folder in ["opencode-config", "config/opencode"] {
            assert_eq!(
                json(&format!("{folder}/package-lock.json")),
                serde_json::json!({
                    "lockfileVersion": 3,
                    "packages": { "": { "dependencies": { "@opencode-ai/plugin": "*" } } }
                })
            );
            assert!(dir.path().join(folder).join("node_modules").is_dir());
        }
        assert_eq!(
            json("agent/mandor.yml"),
            serde_json::json!({
                "startup": { "setupWizard": false, "checkUpdate": false },
                "dev": { "autoqa": false },
                "telemetry": { "otlpExportEnabled": false },
                "marketplace": { "autoUpdate": "off" }
            })
        );
        assert!(read("opencode-config/plugins/mandor.js").contains("session.idle"));
        assert!(read("agent/mandor.js").contains("session_stop"));
    }

    /// Runs each connector with a fake client; skipped where `node` is not on PATH.
    #[test]
    fn the_connectors_report_a_finished_turn_and_nothing_else() {
        let path = std::env::var("PATH").unwrap_or_default();
        let dir = tempfile::tempdir().expect("tmp");
        let Some(node) = mandor_proc::resolve_program("node", Some(&path), dir.path()) else {
            return;
        };
        let write = |name: &str, content: &str| {
            std::fs::write(dir.path().join(name), content).expect("write");
        };
        write("opencode.mjs", include_str!("connectors/opencode.js"));
        write("omp.mjs", include_str!("connectors/omp.js"));
        // `node` takes the place of mandor-terminal and runs `turn-ended`, which keeps the input.
        write(
            "turn-ended",
            r#"const fs = require("fs");
fs.appendFileSync(process.argv[4], fs.readFileSync(0, "utf8") + "\n");"#,
        );
        write(
            "test.mjs",
            r#"import { Mandor } from "./opencode.mjs";
import omp from "./omp.mjs";
const info = (id, role, error) => ({ info: { id, role, error }, parts: [{ type: "text", text: id }] });
const summary = info("a1", "assistant");
summary.info.summary = true;
const turns = [[info("u1", "user"), info("a1", "assistant")], [info("u1", "user"), info("a1", "assistant", {})], [info("u1", "user")], [info("u1", "user"), summary]];
for (const [data, parentID] of [...turns.map((t) => [t]), [turns[0], "p"]]) {
  const client = { session: { get: async () => ({ data: { parentID } }), messages: async () => ({ data }) } };
  await (await Mandor({ client })).event({ event: { type: "session.idle", properties: { sessionID: "s1" } } });
}
await (await Mandor({ client: {} })).event({ event: { type: "session.idle", properties: {} } });
let stop;
omp({ on: (name, handler) => (stop = handler) });
for (const stopReason of ["stop", "error", "aborted"]) {
  const messages = [{ role: "user", content: "u2" }, { role: "assistant", content: [{ type: "text", text: "a2" }], stopReason }];
  if ((await stop({ session_id: "s2", turn_id: 7, messages }, {})) !== undefined) process.exit(1);
}
// The character at the limit is two units long, so it is left out whole.
const long = "x".repeat(39999) + "\u{1F600}tail";
const big = [{ info: { id: "u3", role: "user" }, parts: [{ type: "text", text: long }] }, info("a3", "assistant")];
const client = { session: { get: async () => ({ data: {} }), messages: async () => ({ data: big }) } };
await (await Mandor({ client })).event({ event: { type: "session.idle", properties: { sessionID: "s3" } } });
await stop({ session_id: "s4", turn_id: 8, messages: [{ role: "user", content: long }, { role: "assistant", content: "a4" }] }, {});
"#,
        );
        let out = dir.path().join("out.jsonl");
        let done = std::process::Command::new(&node)
            .arg("test.mjs")
            .current_dir(dir.path())
            .env("MANDOR_TERMINAL", &node)
            .env("MANDOR_TURN_FILE", &out)
            .output()
            .expect("node");
        assert!(done.status.success(), "{done:?}");
        let reported: Vec<serde_json::Value> = std::fs::read_to_string(&out)
            .expect("reports")
            .lines()
            .map(|l| serde_json::from_str(l).expect("json"))
            .collect();
        for turn in &reported[2..] {
            assert_eq!(turn["inputs"][0], "x".repeat(39999));
        }
        assert_eq!(reported.len(), 4);
        assert_eq!(
            reported[..2],
            [
                serde_json::json!({ "thread": "s1", "turn": "a1", "message": "a1", "inputs": ["u1", "u1"] }),
                serde_json::json!({ "thread": "s2", "turn": "7", "message": "a2", "inputs": ["u2", "u2"] }),
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_npm_script_of_opencode_starts_the_program_of_the_package() {
        let bin = tempfile::tempdir().expect("tmp");
        let host = host_with(bin.path(), &[("PATHEXT", ".CMD")]);
        std::fs::write(bin.path().join("opencode.cmd"), "").expect("write");
        let env = adapter_env(bin.path());
        let task = JobPlan {
            cli: CliId::Opencode,
            env: &env,
            ..job("p", false)
        };
        let err = plan_job(&task, &host, bin.path()).expect_err("script");
        assert!(err.contains("script"), "{err}");
        let exe = bin.path().join("node_modules/opencode-ai/bin/opencode.exe");
        std::fs::create_dir_all(exe.parent().expect("dir")).expect("mkdir");
        std::fs::write(&exe, "").expect("write");
        let s = plan_job(&task, &host, bin.path()).expect("plan");
        assert_eq!(s.program, exe);
        std::fs::write(bin.path().join("omp.cmd"), "").expect("write");
        let omp = JobPlan {
            cli: CliId::Omp,
            ..task
        };
        let err = plan_job(&omp, &host, bin.path()).expect_err("script");
        assert!(err.contains("script"), "{err}");
    }

    #[test]
    fn a_task_gets_exactly_these_arguments() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        let host = host_with(bin.path(), &[]);
        let prompt = "-x \"quoted\" and 'single'\nsecond line %PATH% & echo";
        for (writes, approval, sandbox) in [
            (true, "on-request", "workspace-write"),
            (false, "never", "read-only"),
        ] {
            let task = JobPlan {
                model: Some("gpt-x"),
                effort: Some(Effort::Low),
                ..job(prompt, writes)
            };
            let s = plan_job(&task, &host, bin.path()).expect("plan");
            let helper = r"'C:\Program Files\Mandor\mandor-terminal.exe'";
            let mcp = format!("mcp_servers.mandor={{command={helper},args=['mcp'],enabled=false}}");
            let notify = format!(r"notify=[{helper},'turn-ended','--file','C:\runs\t\turn.json']");
            assert_eq!(
                s.args,
                [
                    "--ask-for-approval",
                    approval,
                    "--sandbox",
                    sandbox,
                    "-c",
                    "sandbox_workspace_write.writable_roots=[]",
                    "-c",
                    "sandbox_workspace_write.network_access=false",
                    "-c",
                    "model_provider='openai'",
                    "-c",
                    "windows.sandbox='unelevated'",
                    "-c",
                    "check_for_update_on_startup=false",
                    "-c",
                    &mcp,
                    "-c",
                    &notify,
                    "--model",
                    "gpt-x",
                    "-c",
                    "model_reasoning_effort='low'",
                    "--",
                    prompt,
                ]
            );
            assert_eq!((s.cols, s.rows), (120, 30));
        }
    }

    #[test]
    fn a_resumed_task_gets_exactly_these_arguments() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        let host = host_with(bin.path(), &[]);
        let prompt = "-x \"quoted\"\nsecond line";
        let task = JobPlan {
            resume: Some("t1"),
            ..job(prompt, true)
        };
        let s = plan_job(&task, &host, bin.path()).expect("plan");
        let helper = r"'C:\Program Files\Mandor\mandor-terminal.exe'";
        let mcp = format!("mcp_servers.mandor={{command={helper},args=['mcp'],enabled=false}}");
        let notify = format!(r"notify=[{helper},'turn-ended','--file','C:\runs\t\turn.json']");
        let cwd = bin.path().to_string_lossy().into_owned();
        assert_eq!(
            s.args,
            [
                "resume",
                "--ask-for-approval",
                "on-request",
                "--sandbox",
                "workspace-write",
                "-c",
                "sandbox_workspace_write.writable_roots=[]",
                "-c",
                "sandbox_workspace_write.network_access=false",
                "-c",
                "model_provider='openai'",
                "-c",
                "windows.sandbox='unelevated'",
                "-c",
                "check_for_update_on_startup=false",
                "-c",
                &mcp,
                "-c",
                &notify,
                "-C",
                &cwd,
                "--",
                "t1",
                prompt,
            ]
        );
    }

    #[test]
    fn a_task_gets_the_allowed_environment_only() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "codex");
        let host = host_with(
            bin.path(),
            &[
                ("CODEX_HOME", "/c"),
                ("OPENAI_API_KEY", "sk-x"),
                ("CODEX_API_KEY", "sk-y"),
                ("MANDOR_DATA_DIR", "/d"),
                ("HC_SESSION", "mandor"),
                ("HOME", "/h"),
            ],
        );
        let s = plan_job(&job("p", true), &host, bin.path()).expect("plan");
        let mut names: Vec<&str> = s.env.iter().map(|(k, _)| k.as_str()).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "CODEX_HOME",
                "COLORTERM",
                "HOME",
                "MANDOR_DEPTH",
                "PATH",
                "TERM"
            ]
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_task_is_refused_when_codex_is_a_script_or_missing() {
        let bin = tempfile::tempdir().expect("tmp");
        let host = host_with(bin.path(), &[("PATHEXT", ".CMD")]);
        let err = plan_job(&job("p", true), &host, bin.path()).expect_err("missing");
        assert!(err.contains("not on PATH"), "{err}");
        std::fs::write(bin.path().join("codex.cmd"), "").expect("write");
        let err = plan_job(&job("p", true), &host, bin.path()).expect_err("script");
        assert!(err.contains("script"), "{err}");
        std::fs::write(bin.path().join("agy.cmd"), "").expect("write");
        let agy = JobPlan {
            cli: CliId::Agy,
            ..job("p", false)
        };
        let err = plan_job(&agy, &host, bin.path()).expect_err("script");
        assert!(err.contains("script"), "{err}");
    }

    #[test]
    fn an_antigravity_task_gets_exactly_these_arguments() {
        let bin = tempfile::tempdir().expect("tmp");
        fake_cli(bin.path(), "agy");
        let host = host_with(
            bin.path(),
            &[
                ("GEMINI_API_KEY", "sk-g"),
                ("GOOGLE_API_KEY", "sk-h"),
                ("OPENAI_API_KEY", "sk-o"),
            ],
        );
        let prompt = "-x \"quoted\" and 'single'\nsecond line %PATH% & echo";
        let task = JobPlan {
            cli: CliId::Agy,
            model: Some("gemini-x"),
            effort: Some(Effort::Low),
            ..job(prompt, false)
        };
        let s = plan_job(&task, &host, bin.path()).expect("plan");
        let settings: serde_json::Value = serde_json::from_str(&s.args[2]).expect("json");
        assert_eq!(
            settings,
            serde_json::json!({
                "permissions": { "deny": ["write_file(*)", "command(*)", "mcp(*)"] }
            })
        );
        let hook_dir = Path::new(r"C:\runs\t\turn.json").with_file_name("agy-hook");
        assert_eq!(
            s.args,
            [
                "--no-server",
                "--settings",
                &s.args[2],
                "--add-dir",
                &hook_dir.to_string_lossy(),
                "--model",
                "gemini-x",
                "--effort",
                "low",
                &format!("--prompt-interactive={prompt}"),
            ]
        );
        assert!(s.env.iter().all(|(k, _)| !k.ends_with("_API_KEY")));

        let writing = JobPlan {
            writes: true,
            ..task
        };
        let err = plan_job(&writing, &host, bin.path()).expect_err("writes");
        assert!(err.contains("only read"), "{err}");
    }

    #[test]
    fn the_antigravity_hook_quotes_its_paths() {
        let dir = tempfile::tempdir().expect("tmp");
        let turn_file = dir.path().join("turn-1.json");
        let task = JobPlan {
            cli: CliId::Agy,
            turn_file: &turn_file,
            ..job("p", false)
        };
        write_job_hook(&task).expect("hook");
        let text = std::fs::read_to_string(dir.path().join("agy-hook/.agents/hooks.json"))
            .expect("hooks.json");
        let hooks: serde_json::Value = serde_json::from_str(&text).expect("json");
        assert_eq!(
            hooks["mandor-turn"]["Stop"][0]["command"],
            format!(
                r#""C:\Program Files\Mandor\mandor-terminal.exe" turn-ended --agy --file "{}""#,
                turn_file.display()
            )
        );
        let odd = JobPlan {
            helper: Path::new(r"C:\100%\mandor-terminal.exe"),
            ..task
        };
        assert!(write_job_hook(&odd).is_err());
    }

    #[test]
    fn the_effort_follows_the_model() {
        let bin = tempfile::tempdir().expect("tmp");
        for (name, cli, want) in [
            ("claude", CliId::Claude, ["--effort", "high"]),
            (
                "codex",
                CliId::Codex,
                ["-c", "model_reasoning_effort='high'"],
            ),
        ] {
            fake_cli(bin.path(), name);
            let host = host_with(bin.path(), &[]);
            let main = TermAgent {
                model: Some("m".to_string()),
                effort: Some(Effort::High),
                ..agent(cli, AuthMode::Subscription)
            };
            let s = plan(&main, &host, bin.path(), 80, 24, None).expect("plan");
            assert_eq!(s.args, ["--model", "m", want[0], want[1]]);
        }
    }
}
