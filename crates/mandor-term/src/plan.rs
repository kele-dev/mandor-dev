//! What the panel starts: which CLI, from where, with which environment.

use std::path::{Path, PathBuf};

use mandor_adapters::env::build_env;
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

/// What a task terminal of Codex is started with.
#[derive(Debug, Clone, Copy)]
pub struct JobPlan<'a> {
    pub prompt: &'a str,
    /// A task that reads runs in the user's own folder, so it may change nothing.
    pub writes: bool,
    pub model: Option<&'a str>,
    pub effort: Option<Effort>,
    /// Where `turn-ended` writes the end of a turn.
    pub turn_file: &'a Path,
    /// `mandor-terminal`, which Codex calls at the end of a turn.
    pub helper: &'a Path,
}

/// The size of a task terminal before a window attaches.
const JOB_SIZE: (u16, u16) = (120, 30);

/// Builds the interactive Codex of one task, on the subscription login. Every setting that
/// decides what it may do is given here, so the user's own config cannot widen it.
pub fn plan_job(job: &JobPlan<'_>, host: &HostEnv, cwd: &Path) -> Result<TermSpec, String> {
    let program = mandor_proc::resolve_program("codex", host.get("PATH"), cwd)
        .ok_or_else(|| tr("Codex is not on PATH", "Codex tidak ditemukan di PATH").to_string())?;
    // cmd.exe would read the prompt as commands.
    if program
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
    {
        return Err(tr!(
            "{} is a script, which cannot take a task safely",
            "{} adalah skrip, yang tidak bisa menerima tugas dengan aman",
            program.display()
        ));
    }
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
    let mut args: Vec<String> = ["--ask-for-approval", approval, "--sandbox", sandbox]
        .map(String::from)
        .into();
    args.extend(settings.into_iter().flat_map(|s| ["-c".to_string(), s]));
    if let Some(model) = job.model.map(str::trim).filter(|m| !m.is_empty()) {
        validate_model(model).map_err(|_| {
            tr!(
                "Invalid model name: {}",
                "Nama model tidak valid: {}",
                model
            )
        })?;
        args.extend(["--model".to_string(), model.to_string()]);
    }
    if let Some(effort) = job.effort.map(Effort::as_str) {
        args.extend([
            "-c".to_string(),
            format!("model_reasoning_effort='{effort}'"),
        ]);
    }
    // After `--`, a prompt that starts with `-` is still the prompt.
    args.extend(["--".to_string(), job.prompt.to_string()]);
    let env = build_env(
        host,
        &["CODEX_HOME"],
        vec![
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("COLORTERM".to_string(), "truecolor".to_string()),
        ],
    );
    Ok(TermSpec {
        program,
        args,
        cwd: PathBuf::from(cwd),
        env,
        cols: JOB_SIZE.0,
        rows: JOB_SIZE.1,
    })
}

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
        ],
        (CliId::Codex, Some(link)) => codex_args(link),
        _ => vec![],
    };
    if let Some(model) = agent
        .model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    {
        validate_model(model).map_err(|_| {
            tr!(
                "Invalid model name: {}",
                "Nama model tidak valid: {}",
                model
            )
        })?;
        args.extend(["--model".to_string(), model.to_string()]);
    }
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
/// environment are those of `plan`.
pub fn plan_login(
    cli: CliId,
    host: &HostEnv,
    cwd: &Path,
    cols: u16,
    rows: u16,
) -> Result<TermSpec, String> {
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
            ]
        );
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
            prompt,
            writes,
            model: None,
            effort: None,
            turn_file: Path::new(r"C:\runs\t\turn.json"),
            helper: Path::new(r"C:\Program Files\Mandor\mandor-terminal.exe"),
        }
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
