//! The `mandor` command. The binary is a thin `main.rs`; everything lives here so tests
//! can run it in-process with their own environment and fake CLIs.

mod changes;
mod config;
mod run;
mod tasks;
mod usage;

use std::ffi::OsString;
use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use mandor_adapters::HostEnv;
use mandor_core::{ApplyMode, AuthMode, CliId, TaskKind};

use config::ConfigArgs;
pub use mandor_runner::RUNS_DIR;
use usage::UsageArgs;

#[derive(Debug, Parser)]
#[command(
    name = "mandor",
    version,
    about = "Let one coding CLI hand tasks to other coding CLIs, within each provider's terms."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run one task on one worker CLI and print its normalized result.
    Run(RunArgs),
    /// Serve the MCP tools (mandor_workers, mandor_context, mandor_note, mandor_delegate,
    /// mandor_fanout, mandor_reply, mandor_result, mandor_cancel, mandor_apply, mandor_discard)
    /// on stdio.
    Mcp,
    /// Show the status and result of a task.
    Result(ResultArgs),
    /// Ask the process that owns a task to stop it.
    Cancel(CancelArgs),
    /// List worker CLIs, their login modes and today's tokens.
    Workers(WorkersArgs),
    /// Show the tokens and cost of worker runs, per model, CLI, day or task.
    Usage(UsageArgs),
    /// Check config.toml and show the workers and tiers that auto uses.
    Config(ConfigArgs),
    /// Apply the changes of a task that wrote to your folder (only your files, never the index).
    Apply(ApplyArgs),
    /// Take the applied changes of a task back out of your folder.
    Undo(TaskArgs),
    /// Throw away the changes of a task that wrote, without applying them.
    Discard(TaskArgs),
    /// Print the changes of a task that wrote as a git diff.
    Diff(TaskArgs),
}

#[derive(Debug, Args)]
pub(crate) struct RunArgs {
    /// What the worker should do. Read from stdin when left out or `-`.
    pub goal: Option<String>,

    /// Worker CLI. auto picks the cheapest worker of the catalog that is ready and fits the kind (see `mandor config check`). agy, opencode and omp are experimental (see `--experimental`).
    #[arg(long, value_enum, default_value = "auto")]
    pub cli: CliArg,

    /// Task kind. `edit` and `test` write, in their own git worktree (Claude Code and
    /// Codex only).
    #[arg(long, value_enum, default_value = "explore")]
    pub kind: KindArg,

    /// Paths an edit or test task may change, relative to the working directory
    /// (`src/auth`, `src/**/*.rs`). Repeat for more. Default: the whole folder.
    #[arg(long = "scope", value_name = "GLOB")]
    pub scope: Vec<String>,

    /// Shell command that checks the work of an edit or test task, run in its worktree
    /// after the worker stops (for example "cargo test").
    #[arg(long, value_name = "COMMAND")]
    pub accept: Option<String>,

    /// Let the worker of --cli run again, keeping its changes, until --accept passes: at most this many runs in all, 2 to 20. Each is a full run; --timeout covers all of them together.
    #[arg(long, value_name = "N")]
    pub rounds: Option<u8>,

    /// Shell command run in an edit or test task's fresh worktree before the worker
    /// starts (for example "npm ci"); a worktree has no installed dependencies. What it
    /// makes is not counted as the worker's changes.
    #[arg(long, value_name = "COMMAND")]
    pub setup: Option<String>,

    /// When an edit task's changes reach your folder: auto (when the scope is clean and
    /// the check passes; undo with `mandor undo`) or manual (`mandor apply`).
    #[arg(long, value_enum, default_value = "auto")]
    pub apply: ApplyArg,

    /// Model name passed to the worker CLI.
    #[arg(long)]
    pub model: Option<String>,

    /// Login mode. The default is api_key. Subscription is opt-in and only for CLIs the ToS table allows.
    #[arg(long, value_enum)]
    pub auth: Option<AuthArg>,

    /// Working directory of the worker (default: current directory).
    #[arg(short = 'C', long = "cwd")]
    pub cwd: Option<PathBuf>,

    /// Print result.json to stdout instead of the summary.
    #[arg(long)]
    pub json: bool,

    /// Allow an experimental adapter (agy, opencode, omp) for this run.
    #[arg(long)]
    pub experimental: bool,

    /// Most seconds the task may take (default 900; 3600 for edit and test).
    #[arg(long, value_parser = positive_secs)]
    pub timeout: Option<f64>,

    /// Seconds without output before the worker is stopped (default 300; 600 for edit and test).
    #[arg(long, value_parser = positive_secs)]
    pub idle_timeout: Option<f64>,

    /// Seconds between the soft stop and the hard kill.
    #[arg(long, default_value_t = 10.0, value_parser = positive_secs)]
    pub grace: f64,

    /// Restrict all runs, including retries. ask-before-paid requires an interactive terminal.
    #[arg(long, value_enum, default_value = "automatic")]
    pub spending: SpendingArg,

    /// Most this task may cost, in USD, over all its runs. Cost is seen only after it is spent, so a task can end above it.
    #[arg(long, value_name = "USD")]
    pub budget: Option<f64>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SpendingArg {
    Automatic,
    SubscriptionOnly,
    KnownCostOnly,
    AskBeforePaid,
}

impl From<SpendingArg> for mandor_core::SpendingMode {
    fn from(mode: SpendingArg) -> Self {
        match mode {
            SpendingArg::Automatic => Self::Automatic,
            SpendingArg::SubscriptionOnly => Self::SubscriptionOnly,
            SpendingArg::KnownCostOnly => Self::KnownCostOnly,
            SpendingArg::AskBeforePaid => Self::AskBeforePaid,
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct ResultArgs {
    /// The task id.
    pub task_id: String,
    /// Print result.json (or the task status while it runs) as JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub(crate) struct CancelArgs {
    /// The task id.
    pub task_id: String,
}

#[derive(Debug, Args)]
pub(crate) struct TaskArgs {
    /// The task id.
    pub task_id: String,
}

#[derive(Debug, Args)]
pub(crate) struct ApplyArgs {
    /// The task id.
    pub task_id: String,
    /// Apply even when some changed files are outside the task's scope.
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub(crate) struct WorkersArgs {
    /// Print the report as JSON.
    #[arg(long)]
    pub json: bool,
}

fn positive_secs(s: &str) -> Result<f64, String> {
    let v: f64 = s
        .parse()
        .map_err(|_| format!("{s:?} is not a number of seconds"))?;
    if v.is_finite() && v > 0.0 && v <= 7.0 * 24.0 * 3600.0 {
        Ok(v)
    } else {
        Err("must be more than 0 and at most one week".into())
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum CliArg {
    Auto,
    Claude,
    Codex,
    Agy,
    Opencode,
    Omp,
}

impl CliArg {
    /// The worker CLI, or `None` for `auto`.
    pub(crate) fn cli(self) -> Option<CliId> {
        match self {
            CliArg::Auto => None,
            CliArg::Claude => Some(CliId::Claude),
            CliArg::Codex => Some(CliId::Codex),
            CliArg::Agy => Some(CliId::Agy),
            CliArg::Opencode => Some(CliId::Opencode),
            CliArg::Omp => Some(CliId::Omp),
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum KindArg {
    Explore,
    Review,
    Research,
    Edit,
    Test,
}

impl From<KindArg> for TaskKind {
    fn from(k: KindArg) -> Self {
        match k {
            KindArg::Explore => TaskKind::Explore,
            KindArg::Review => TaskKind::Review,
            KindArg::Research => TaskKind::Research,
            KindArg::Edit => TaskKind::Edit,
            KindArg::Test => TaskKind::Test,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ApplyArg {
    Auto,
    Manual,
}

impl From<ApplyArg> for ApplyMode {
    fn from(a: ApplyArg) -> Self {
        match a {
            ApplyArg::Auto => ApplyMode::Auto,
            ApplyArg::Manual => ApplyMode::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum AuthArg {
    #[value(name = "api_key", alias = "api-key")]
    ApiKey,
    Subscription,
}

impl From<AuthArg> for AuthMode {
    fn from(a: AuthArg) -> Self {
        match a {
            AuthArg::ApiKey => AuthMode::ApiKey,
            AuthArg::Subscription => AuthMode::Subscription,
        }
    }
}

/// Only the process entrypoint may prompt on real terminal streams. An injected
/// stream, a pipe or a CI job cannot approve charges, even by supplying "yes".
pub fn run_cli() -> i32 {
    let host = HostEnv::from_process();
    let mut stdin = std::io::stdin();
    let mut stderr = std::io::stderr();
    let interactive = stdin.is_terminal()
        && stderr.is_terminal()
        && !host.flag("CI")
        && !host.flag("GITHUB_ACTIONS");
    dispatch(
        std::env::args_os().collect(),
        host,
        &mut stdin,
        &mut std::io::stdout(),
        &mut stderr,
        interactive,
    )
}

/// Runs `mandor` with explicit arguments, environment and streams, and returns the exit code.
pub fn main_with(
    args: Vec<OsString>,
    host: HostEnv,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    dispatch(args, host, stdin, stdout, stderr, false)
}

fn dispatch(
    args: Vec<OsString>,
    host: HostEnv,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    interactive: bool,
) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let code = if e.use_stderr() { 2 } else { 0 };
            let text = e.render().to_string();
            let _ = if e.use_stderr() {
                write!(stderr, "{text}")
            } else {
                write!(stdout, "{text}")
            };
            return code;
        }
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(
                stderr,
                "mandor: error [internal]: cannot start the runtime: {e}"
            );
            return mandor_core::ErrorKind::Internal.exit_code();
        }
    };

    match cli.command {
        Command::Run(args) => {
            runtime.block_on(run::cmd_run(args, host, stdin, stdout, stderr, interactive))
        }
        Command::Mcp => {
            let code = runtime.block_on(tasks::cmd_mcp(host, stderr));
            // After a signal the client is still there, and a read of stdin would wait for it.
            runtime.shutdown_background();
            code
        }
        Command::Result(args) => tasks::cmd_result(&args, host, stdout, stderr),
        Command::Cancel(args) => tasks::cmd_cancel(&args, host, stdout, stderr),
        Command::Workers(args) => tasks::cmd_workers(&args, host, stdout),
        Command::Usage(args) => usage::cmd_usage(&args, host, stdout, stderr),
        Command::Config(args) => config::cmd_config(args, host, stdout, stderr),
        Command::Apply(args) => runtime.block_on(changes::cmd_act(
            &args.task_id,
            mandor_runner::Action::Apply { force: args.force },
            host,
            stdout,
            stderr,
        )),
        Command::Undo(args) => runtime.block_on(changes::cmd_act(
            &args.task_id,
            mandor_runner::Action::Undo,
            host,
            stdout,
            stderr,
        )),
        Command::Discard(args) => runtime.block_on(changes::cmd_act(
            &args.task_id,
            mandor_runner::Action::Discard,
            host,
            stdout,
            stderr,
        )),
        Command::Diff(args) => changes::cmd_diff(&args.task_id, host, stdout, stderr),
    }
}
