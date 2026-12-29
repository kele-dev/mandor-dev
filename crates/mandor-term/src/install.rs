//! Installing a CLI from the window: the maker's own documented installer, in a terminal that
//! the user watches. Mandor starts it only on the user's click, with the command shown before,
//! asks for no admin rights, and leaves the login to the CLI.

use std::path::PathBuf;

use mandor_adapters::HostEnv;
use mandor_core::{CliId, tr};

use crate::TermSpec;
use crate::plan::task_env;

/// How the maker of a CLI says to install it on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installer {
    pub cli: CliId,
    /// The command as its page gives it.
    pub command: &'static str,
    /// What PowerShell gets for it.
    args: &'static [&'static str],
    /// The page of the maker that gives the command.
    pub page: &'static str,
}

/// Only CLIs whose maker documents one command for the user's own account. OpenCode is not
/// here: its page now installs version 2, and Mandor drives version 1. omp is experimental.
const INSTALLERS: [Installer; 3] = [
    Installer {
        cli: CliId::Claude,
        command: "irm https://claude.ai/install.ps1 | iex",
        args: &[
            "-NoProfile",
            "-Command",
            "irm https://claude.ai/install.ps1 | iex",
        ],
        page: "https://code.claude.com/docs/en/setup",
    },
    Installer {
        cli: CliId::Codex,
        command: "powershell -ExecutionPolicy ByPass -c \"irm https://chatgpt.com/codex/install.ps1 | iex\"",
        // The policy holds for this one process.
        args: &[
            "-ExecutionPolicy",
            "ByPass",
            "-c",
            "irm https://chatgpt.com/codex/install.ps1 | iex",
        ],
        page: "https://github.com/openai/codex",
    },
    Installer {
        cli: CliId::Agy,
        command: "irm https://antigravity.google/cli/install.ps1 | iex",
        args: &[
            "-NoProfile",
            "-Command",
            "irm https://antigravity.google/cli/install.ps1 | iex",
        ],
        page: "https://antigravity.google/docs/cli/getting-started",
    },
];

/// What can be installed from the window on this system.
pub fn installers() -> &'static [Installer] {
    if cfg!(windows) { &INSTALLERS } else { &[] }
}

/// The terminal that runs `command` in Windows PowerShell, in the user's own folder. It gets the
/// environment of a task: no API key and no login token.
pub fn plan_install(
    installer: &Installer,
    host: &HostEnv,
    cols: u16,
    rows: u16,
) -> Result<TermSpec, String> {
    let gone = || {
        tr!(
            "Windows PowerShell was not found on this computer",
            "Windows PowerShell tidak ditemukan di komputer ini"
        )
    };
    let system = host.non_empty("SystemRoot").ok_or_else(gone)?;
    // Not looked up on PATH, so no other program of that name can take its place.
    let program = [
        system,
        "System32",
        "WindowsPowerShell",
        "v1.0",
        "powershell.exe",
    ]
    .iter()
    .collect::<PathBuf>();
    if !program.is_file() {
        return Err(gone());
    }
    let cwd = host.non_empty("USERPROFILE").ok_or_else(gone)?;
    Ok(TermSpec {
        program,
        args: installer.args.iter().map(|a| a.to_string()).collect(),
        cwd: PathBuf::from(cwd),
        env: task_env(host, &[]),
        cols,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_command_comes_from_the_maker_over_https() {
        let hosts = [
            (CliId::Claude, "https://claude.ai/"),
            (CliId::Codex, "https://chatgpt.com/codex/"),
            (CliId::Agy, "https://antigravity.google/"),
        ];
        assert_eq!(INSTALLERS.len(), hosts.len());
        for (i, (cli, from)) in INSTALLERS.iter().zip(hosts) {
            assert_eq!(i.cli, cli);
            let run = i.args.last().expect("a command");
            let script = run.strip_prefix("irm ").expect("one download");
            assert!(script.starts_with(from) && script.ends_with("/install.ps1 | iex"));
            assert!(!run.contains(';') && i.page.starts_with("https://"));
            assert!(i.command.contains(run), "what is shown is what runs");
        }
    }

    #[test]
    fn the_installer_runs_as_the_user_and_gets_no_key() {
        let dir = tempfile::tempdir().expect("tmp");
        let shell = dir.path().join("System32/WindowsPowerShell/v1.0");
        std::fs::create_dir_all(&shell).expect("folders");
        std::fs::write(shell.join("powershell.exe"), "").expect("write");
        let root = dir.path().to_string_lossy().into_owned();
        let host = HostEnv::from_pairs([
            ("SystemRoot", root.as_str()),
            ("USERPROFILE", root.as_str()),
            ("PATH", "x"),
            ("ANTHROPIC_API_KEY", "sk-secret"),
            ("CLAUDE_CODE_OAUTH_TOKEN", "secret"),
        ]);
        let spec = plan_install(&INSTALLERS[0], &host, 80, 24).expect("plan");
        assert!(spec.program.ends_with("powershell.exe"));
        assert_eq!(
            spec.args.last().map(String::as_str),
            Some(INSTALLERS[0].command)
        );
        assert_eq!(spec.cwd, dir.path());
        assert!(!spec.env.iter().any(|(_, v)| v.contains("secret")));
        assert!(!spec.args.iter().any(|a| a.to_lowercase().contains("runas")));

        assert!(plan_install(&INSTALLERS[0], &HostEnv::default(), 80, 24).is_err());
    }

    /// The same way, with a harmless command: PowerShell starts in the terminal and ends.
    #[cfg(windows)]
    #[test]
    fn powershell_runs_a_command_in_the_terminal() {
        let quiet = Installer {
            args: &[
                "-NoProfile",
                "-Command",
                "Write-Output ('ready ' + 'now'); exit 7",
            ],
            ..INSTALLERS[0]
        };
        let spec = plan_install(&quiet, &HostEnv::from_process(), 80, 24).expect("plan");
        let (out_tx, out) = std::sync::mpsc::channel();
        let (exit_tx, exit) = std::sync::mpsc::channel();
        let terminal = crate::Terminal::spawn(
            &spec,
            move |text| {
                let _ = out_tx.send(text);
            },
            move |code| {
                let _ = exit_tx.send(code);
            },
        )
        .expect("start");
        // The window's terminal answers ConPTY's first question, where the cursor is.
        let mut text = String::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let code = loop {
            assert!(std::time::Instant::now() < deadline, "no end: {text:?}");
            if let Ok(chunk) = out.recv_timeout(std::time::Duration::from_millis(50)) {
                if chunk.contains("\x1b[6n") {
                    terminal.write_input(b"\x1b[1;1R").expect("answer");
                }
                text.push_str(&chunk);
            }
            if let Ok(code) = exit.try_recv() {
                break code;
            }
        };
        // The last output may come after the end.
        while let Ok(chunk) = out.recv_timeout(std::time::Duration::from_secs(2)) {
            text.push_str(&chunk);
        }
        assert_eq!(code, Some(7), "{text:?}");
        assert!(text.contains("ready now"), "{text:?}");
    }
}
