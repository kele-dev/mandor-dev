//! Starts `mandor-terminal` with a fake `claude.cmd` on PATH (Windows only). Every start clears
//! the environment and sets `MANDOR_DATA_DIR` to a temporary folder, because `remove` would
//! otherwise end real terminals. Only the subscription login is used: with the API key login
//! the fake CLI would print a real key from Credential Manager.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

const HELPER: &str = env!("CARGO_BIN_EXE_mandor-terminal");

/// Prints its arguments and its environment, then ends with code 7.
const FAKE_CLAUDE: &str = "@echo off\r\necho ARGS %*\r\nset\r\nexit /b 7\r\n";

struct Fixture {
    _root: tempfile::TempDir,
    root: PathBuf,
    data: PathBuf,
    fake: PathBuf,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().expect("tmp");
    let root_path = root.path().to_path_buf();
    let data = root_path.join("data");
    let fake = root_path.join("fake");
    std::fs::create_dir_all(&fake).expect("fake folder");
    std::fs::write(fake.join("claude.cmd"), FAKE_CLAUDE).expect("fake claude");
    Fixture {
        _root: root,
        root: root_path,
        data,
        fake,
    }
}

fn start(f: &Fixture, args: &[&str], extra: &[(&str, &Path)]) -> Output {
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let system32 = Path::new(&system_root).join("System32");
    let path = format!("{};{}", f.fake.display(), system32.display());
    let mut cmd = Command::new(HELPER);
    cmd.args(args)
        .current_dir(&f.fake)
        .env_clear()
        .env("SystemRoot", &system_root)
        .env("ComSpec", system32.join("cmd.exe"))
        .env("PATH", path)
        // Finds `claude.cmd` as Windows does; the environment is otherwise empty.
        .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
        .env("MANDOR_DATA_DIR", &f.data)
        .env("KEEP_ME", "yes")
        .env("HC_SESSION", "session-1")
        .env("HC_TERMINAL_ID", "terminal-1")
        .env("PWD", r"C:\somewhere")
        .env("ANTHROPIC_API_KEY", "sk-test-not-real")
        .env("XDG_STATE_HOME", f.data.join("terminal").join("state"))
        .env("XDG_CONFIG_HOME", f.data.join("terminal").join("config"));
    for (name, value) in extra {
        cmd.env(name, value);
    }
    cmd.output().expect("start mandor-terminal")
}

fn run_args<'a>(data: &'a str, extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "run",
        "--data-dir",
        data,
        "--cli",
        "claude",
        "--auth",
        "subscription",
        "--lang",
        "en",
    ];
    args.extend_from_slice(extra);
    args
}

#[test]
fn run_starts_the_cli_without_the_helper_variables_or_the_key() {
    let f = fixture();
    let data = f.data.display().to_string();
    let out = start(&f, &run_args(&data, &["--model", "opus", "--mcp"]), &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(7), "stderr: {stderr}");
    assert!(stdout.contains("--mcp-config"), "{stdout}");
    let config = f.data.join("terminal").join("mcp.json");
    assert!(
        stdout.contains(&config.display().to_string()),
        "{} is not in {stdout}",
        config.display()
    );
    assert!(stdout.contains("--model opus"), "{stdout}");
    assert!(stdout.contains("KEEP_ME=yes"), "{stdout}");
    for gone in [
        "HC_SESSION=",
        "HC_TERMINAL_ID=",
        "PWD=",
        "ANTHROPIC_API_KEY=",
        "XDG_STATE_HOME=",
        "XDG_CONFIG_HOME=",
        "sk-test-not-real",
    ] {
        assert!(!stdout.contains(gone), "{gone} is in {stdout}");
    }
}

#[test]
fn xdg_state_home_outside_the_terminal_folder_stays() {
    let f = fixture();
    let data = f.data.display().to_string();
    let elsewhere = f.root.join("elsewhere");
    let out = start(
        &f,
        &run_args(&data, &[]),
        &[("XDG_STATE_HOME", elsewhere.as_path())],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(7));
    assert!(
        stdout.contains(&format!("XDG_STATE_HOME={}", elsewhere.display())),
        "{stdout}"
    );
}

#[test]
fn run_without_the_cli_on_path_fails_after_the_minimum_time() {
    let f = fixture();
    let data = f.data.display().to_string();
    let empty = f.root.join("empty");
    std::fs::create_dir_all(&empty).expect("empty folder");
    let started = Instant::now();
    let out = start(&f, &run_args(&data, &[]), &[("PATH", empty.as_path())]);
    let elapsed = started.elapsed();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "stderr: {stderr}");
    assert!(stderr.starts_with("Mandor: "), "{stderr}");
    assert!(elapsed >= Duration::from_secs(1), "took {elapsed:?}");
}

#[test]
fn an_unknown_argument_gives_code_2() {
    let f = fixture();
    let data = f.data.display().to_string();
    let out = start(&f, &run_args(&data, &["--bogus"]), &[]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn remove_deletes_only_the_terminal_folder() {
    let f = fixture();
    let terminal = f.data.join("terminal");
    std::fs::create_dir_all(terminal.join("bin-x")).expect("terminal folder");
    std::fs::write(terminal.join("bin-x").join("a.txt"), "x").expect("file");
    std::fs::write(f.data.join("app.json"), "{}").expect("app.json");
    let out = start(&f, &["remove"], &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!terminal.exists());
    assert!(f.data.join("app.json").exists());
}

#[test]
fn remove_without_a_data_folder_makes_none() {
    let f = fixture();
    let out = start(&f, &["remove"], &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!f.data.exists());
}
