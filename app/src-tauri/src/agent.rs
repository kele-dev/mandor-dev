//! The helper program `mandor-terminal` (D7), which runs beside the app as `mandor-terminal.exe`
//! in the console subsystem: a GUI program cannot sit in a pseudo-console. It exists because
//! herdr-core writes a terminal's `env` to a file in plain text and refreshes the environment
//! from the registry for every program, so neither can carry or remove a key. The helper reads
//! the key from Credential Manager itself, and no key is ever in its arguments.
//!
//! `run` starts the CLI of a terminal, `mcp` serves the MCP tools, `turn-ended` is what the CLI
//! of a task calls at the end of a turn and `remove` deletes the `terminal` folder of the data
//! folder at uninstall.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mandor_adapters::HostEnv;
use mandor_core::{AuthMode, CliId, Effort, Lang, set_lang, tr};
use mandor_term::{CoreHome, McpLink, TermAgent, panel_supports, plan, run_here};

use crate::engine::session_env;

/// A `run` never ends sooner than this after its start, so the window attaches and shows the
/// last lines, also after an error.
const MIN_RUN: Duration = Duration::from_secs(1);

/// `remove` keeps trying locked files for this long.
const REMOVE_FOR: Duration = Duration::from_secs(5);

/// What `run` starts.
#[derive(Debug, PartialEq)]
struct Run {
    data_dir: PathBuf,
    who: TermAgent,
    lang: Lang,
    mcp: bool,
}

/// Runs the helper with its arguments (without the program name) and returns the exit code.
pub fn terminal_main(args: impl Iterator<Item = OsString>) -> i32 {
    let args: Vec<OsString> = args.collect();
    let Some((command, rest)) = args.split_first() else {
        return usage(None);
    };
    match (command.to_str(), rest.is_empty()) {
        (Some("run"), _) => match parse_run(rest) {
            Ok(run) => run_timed(&run),
            Err(e) => usage(Some(&e)),
        },
        (Some("turn-ended"), _) => turn_ended(rest),
        (Some("mcp"), true) => crate::serve_mcp_with(true),
        (Some("remove"), true) => match remove() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("Mandor: {e}");
                1
            }
        },
        _ => usage(None),
    }
}

fn usage(problem: Option<&str>) -> i32 {
    if let Some(problem) = problem {
        eprintln!("Mandor: {problem}");
    }
    eprintln!(
        "usage: mandor-terminal run --data-dir DIR --cli claude|codex --auth subscription|api_key --lang en|id [--model MODEL] [--effort low|medium|high|xhigh|max] [--mcp] | turn-ended --file FILE JSON | turn-ended --agy --file FILE | turn-ended --json --file FILE | mcp | remove"
    );
    2
}

/// Keeps the turn that Codex reports. It prints nothing and never waits for anything, because
/// it runs inside the user's session; the code says whether a turn was written.
fn turn_ended(args: &[OsString]) -> i32 {
    let from_stdin: Option<Record> = match args.first().and_then(|a| a.to_str()) {
        Some("--agy") => Some(|file, event| mandor_runner::record_agy_turn(file, event)),
        Some("--json") => Some(|file, event| mandor_runner::record_event_turn(file, event)),
        _ => None,
    };
    if let Some(record) = from_stdin {
        return hook_turn_ended(
            &args[1..],
            std::io::stdin().lock(),
            std::io::stdout(),
            record,
        );
    }
    let written = match args {
        [flag, file, json] if flag == "--file" => json
            .to_str()
            .is_some_and(|json| mandor_runner::record_turn(Path::new(file), json)),
        _ => false,
    };
    i32::from(!written)
}

/// Keeps the turn of an event on standard input.
type Record = fn(&Path, &mut dyn Read) -> bool;

/// The `Stop` hook of Antigravity and the plugins of OpenCode and omp, with the event on
/// standard input. Whatever happens it answers `{}` and succeeds, because another answer could
/// keep the agent going.
fn hook_turn_ended(
    args: &[OsString],
    mut event: impl Read,
    mut answer: impl Write,
    record: Record,
) -> i32 {
    if let [flag, file] = args
        && flag == "--file"
    {
        record(Path::new(file), &mut event);
    }
    // What is left is read too, so that the CLI never writes into a closed pipe.
    let _ = std::io::copy(&mut event, &mut std::io::sink());
    let _ = writeln!(answer, "{{}}");
    0
}

/// Parses the options of `run` in any order. Unknown, repeated and missing ones are refused,
/// and so is text that is not Unicode.
fn parse_run(args: &[OsString]) -> Result<Run, String> {
    let mut data_dir = None;
    let mut cli = None;
    let mut auth = None;
    let mut lang = None;
    let mut model = None;
    let mut effort = None;
    let mut mcp = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let name = text(arg)?;
        if name == "--mcp" {
            if mcp {
                return Err(repeated(&name));
            }
            mcp = true;
            continue;
        }
        let value = rest.next().ok_or_else(|| missing_value(&name))?;
        let value = text(value)?;
        match name.as_str() {
            "--data-dir" => once(&mut data_dir, &name, PathBuf::from(value))?,
            "--cli" => {
                let found = CliId::ALL
                    .into_iter()
                    .find(|c| panel_supports(*c) && c.as_str() == value)
                    .ok_or_else(|| format!("unknown CLI {value}"))?;
                once(&mut cli, &name, found)?;
            }
            "--auth" => {
                let found = match value.as_str() {
                    "subscription" => AuthMode::Subscription,
                    "api_key" => AuthMode::ApiKey,
                    _ => {
                        return Err(format!("unknown login {value}"));
                    }
                };
                once(&mut auth, &name, found)?;
            }
            "--lang" => {
                let found = match value.as_str() {
                    "en" => Lang::En,
                    "id" => Lang::Id,
                    _ => {
                        return Err(format!("unknown language {value}"));
                    }
                };
                once(&mut lang, &name, found)?;
            }
            "--model" => once(&mut model, &name, value)?,
            "--effort" => {
                let found = Effort::ALL
                    .into_iter()
                    .find(|e| e.as_str() == value)
                    .ok_or_else(|| format!("unknown effort {value}"))?;
                once(&mut effort, &name, found)?;
            }
            _ => {
                return Err(format!("unknown option {name}"));
            }
        }
    }
    let missing = |name: &str| format!("missing option {name}");
    Ok(Run {
        data_dir: data_dir.ok_or_else(|| missing("--data-dir"))?,
        who: TermAgent {
            cli: cli.ok_or_else(|| missing("--cli"))?,
            auth: auth.ok_or_else(|| missing("--auth"))?,
            model,
            effort,
        },
        lang: lang.ok_or_else(|| missing("--lang"))?,
        mcp,
    })
}

fn text(arg: &OsString) -> Result<String, String> {
    arg.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "an argument is not Unicode text".to_string())
}

fn once<T>(slot: &mut Option<T>, name: &str, value: T) -> Result<(), String> {
    if slot.is_some() {
        return Err(repeated(name));
    }
    *slot = Some(value);
    Ok(())
}

fn repeated(name: &str) -> String {
    format!("option {name} is repeated")
}

fn missing_value(name: &str) -> String {
    format!("option {name} has no value")
}

/// The one place that writes the command line of `run`; the first element is the helper.
pub(crate) fn run_argv(
    helper: &Path,
    data_dir: &Path,
    who: &TermAgent,
    lang: Lang,
    mcp: bool,
) -> Vec<String> {
    let lang = match lang {
        Lang::En => "en",
        Lang::Id => "id",
    };
    let mut argv = vec![
        helper.display().to_string(),
        "run".into(),
        "--data-dir".into(),
        data_dir.display().to_string(),
        "--cli".into(),
        who.cli.as_str().into(),
        "--auth".into(),
        who.auth.as_str().into(),
        "--lang".into(),
        lang.into(),
    ];
    if let Some(model) = &who.model {
        argv.push("--model".into());
        argv.push(model.clone());
    }
    if let Some(effort) = who.effort {
        argv.push("--effort".into());
        argv.push(effort.as_str().into());
    }
    if mcp {
        argv.push("--mcp".into());
    }
    argv
}

/// Runs `run` and holds the process for at least `MIN_RUN`, also after an error.
fn run_timed(run: &Run) -> i32 {
    let started = Instant::now();
    set_lang(run.lang);
    let code = match start(run) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Mandor: {e}");
            1
        }
    };
    let elapsed = started.elapsed();
    if elapsed < MIN_RUN {
        std::thread::sleep(MIN_RUN - elapsed);
    }
    code
}

/// Builds the session of `run` in the current folder and waits for it.
fn start(run: &Run) -> Result<i32, String> {
    let mut host = session_env(run.who.cli, run.who.auth);
    // The variables that point into the terminal folder belong to the core, not to the CLI.
    let terminal = run.data_dir.join("terminal");
    for name in ["XDG_STATE_HOME", "XDG_CONFIG_HOME"] {
        if host
            .get(name)
            .is_some_and(|v| Path::new(v).starts_with(&terminal))
        {
            host.remove(name);
        }
    }
    host.remove("PWD");
    let cwd = std::env::current_dir().map_err(|e| {
        tr!(
            "cannot read the current folder: {e}",
            "tidak bisa membaca folder aktif: {e}"
        )
    })?;
    let link = if run.mcp {
        Some(McpLink {
            command: current_exe()?,
            data_dir: run.data_dir.clone(),
            config_file: terminal.join("mcp.json"),
        })
    } else {
        None
    };
    let spec = plan(&run.who, &host, &cwd, 80, 24, link.as_ref())?;
    run_here(&spec)
}

/// Ends the core and deletes `<data>/terminal`; the rest of the data folder stays.
fn remove() -> Result<(), String> {
    let Some(data) = mandor_runner::data_dir(&HostEnv::from_process()) else {
        return Ok(());
    };
    let data =
        std::path::absolute(&data).map_err(|e| format!("cannot read the data folder: {e}"))?;
    let terminal = data.join("terminal");
    if !terminal.exists() {
        return Ok(());
    }
    let exe = current_exe()?;
    let install = exe.parent().unwrap_or(Path::new(".")).to_path_buf();
    let home = CoreHome::new(&data, &install);
    tauri::async_runtime::block_on(home.stop())?;
    remove_tree(&terminal)
}

fn remove_tree(path: &Path) -> Result<(), String> {
    let started = Instant::now();
    loop {
        match std::fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(e) if started.elapsed() >= REMOVE_FOR => {
                return Err(format!("cannot delete {}: {e}", path.display()));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn current_exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| {
        tr!(
            "cannot find this program: {e}",
            "tidak bisa menemukan program ini: {e}"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn agent(model: Option<&str>) -> TermAgent {
        TermAgent {
            cli: CliId::Claude,
            auth: AuthMode::Subscription,
            model: model.map(str::to_owned),
            effort: None,
        }
    }

    /// Parses what `run_argv` wrote, without the helper and the word `run`.
    fn parse_back(argv: &[String]) -> Result<Run, String> {
        assert_eq!(argv[1], "run");
        let args: Vec<OsString> = argv[2..].iter().map(OsString::from).collect();
        parse_run(&args)
    }

    #[test]
    fn run_argv_parses_back_to_the_same_run() {
        let run = Run {
            data_dir: PathBuf::from(r"C:\data"),
            who: agent(Some("opus")),
            lang: Lang::Id,
            mcp: true,
        };
        let argv = run_argv(
            Path::new(r"C:\bin\mandor-terminal.exe"),
            &run.data_dir,
            &run.who,
            run.lang,
            run.mcp,
        );
        assert_eq!(parse_back(&argv), Ok(run));
    }

    #[test]
    fn run_argv_without_model_and_mcp_parses_back() {
        let run = Run {
            data_dir: PathBuf::from(r"C:\data"),
            who: agent(None),
            lang: Lang::En,
            mcp: false,
        };
        let argv = run_argv(
            Path::new(r"C:\bin\mandor-terminal.exe"),
            &run.data_dir,
            &run.who,
            run.lang,
            run.mcp,
        );
        assert!(!argv.iter().any(|a| a == "--model" || a == "--mcp"));
        assert_eq!(parse_back(&argv), Ok(run));
    }

    #[test]
    fn a_hook_answers_and_succeeds_on_rubbish() {
        let dir = tempfile::tempdir().expect("tmp");
        let file = dir.path().join("turn.json");
        let huge = "a".repeat(1024 * 1024);
        for (args, event) in [
            (os(&["--file"]), ""),
            (vec!["--file".into(), file.clone().into()], "{"),
            (vec!["--file".into(), file.clone().into()], &*huge),
            (os(&["--to", "x", "y"]), "{}"),
        ] {
            let mut answer = Vec::new();
            for record in [
                (|f, e| mandor_runner::record_agy_turn(f, e)) as Record,
                |f, e| mandor_runner::record_event_turn(f, e),
            ] {
                answer.clear();
                assert_eq!(
                    hook_turn_ended(&args, event.as_bytes(), &mut answer, record),
                    0
                );
                assert_eq!(answer, b"{}\n");
            }
        }
        assert!(!file.exists());
    }

    #[test]
    fn turn_ended_writes_a_finished_turn_and_nothing_else() {
        let dir = tempfile::tempdir().expect("tmp");
        let file = dir.path().join("turn.json");
        let path = file.to_string_lossy().into_owned();
        let turn = |kind: &str, message: &str| {
            format!(
                r#"{{"type":"{kind}","thread-id":"th","turn-id":"tu","input-messages":["p"],"last-assistant-message":"{message}"}}"#
            )
        };
        let run = |args: &[&str]| terminal_main(os(&[&["turn-ended"], args].concat()).into_iter());
        let good = turn("agent-turn-complete", "done");
        let huge = turn("agent-turn-complete", &"a".repeat(1024 * 1024));
        let wrong = turn("other", "done");
        for bad in ["", "{", &good[..good.len() - 4], &wrong, &huge] {
            assert_eq!(run(&["--file", &path, bad]), 1, "{bad:.60}");
        }
        for bad in [
            &[][..],
            &["--file", &path],
            &["--file", &path, &good, "more"],
            &["--to", &path, &good],
        ] {
            assert_eq!(run(bad), 1, "{bad:.60?}");
        }
        assert!(!file.exists());
        assert_eq!(run(&["--file", &path, &good]), 0);
        let written = mandor_runner::read_turn(&file).expect("turn");
        assert_eq!(written.message, "done");
    }

    #[test]
    fn a_missing_option_is_refused() {
        let args = os(&[
            "--data-dir",
            r"C:\data",
            "--cli",
            "claude",
            "--auth",
            "subscription",
        ]);
        assert!(parse_run(&args).is_err());
    }

    #[test]
    fn an_unknown_option_is_refused() {
        let args = os(&[
            "--data-dir",
            r"C:\data",
            "--cli",
            "claude",
            "--auth",
            "subscription",
            "--lang",
            "en",
            "--key",
            "x",
        ]);
        assert!(parse_run(&args).is_err());
    }

    #[test]
    fn an_unknown_cli_is_refused() {
        let args = os(&[
            "--data-dir",
            r"C:\data",
            "--cli",
            "foo",
            "--auth",
            "subscription",
            "--lang",
            "en",
        ]);
        assert!(parse_run(&args).is_err());
    }

    #[test]
    fn run_argv_with_an_effort_parses_back() {
        let run = Run {
            data_dir: PathBuf::from(r"C:\data"),
            who: TermAgent {
                effort: Some(Effort::Xhigh),
                ..agent(None)
            },
            lang: Lang::En,
            mcp: true,
        };
        let argv = run_argv(
            Path::new(r"C:\bin\mandor-terminal.exe"),
            &run.data_dir,
            &run.who,
            run.lang,
            run.mcp,
        );
        assert!(argv.windows(2).any(|w| w == ["--effort", "xhigh"]));
        assert_eq!(parse_back(&argv), Ok(run));
    }
}
