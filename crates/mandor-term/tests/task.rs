//! A task terminal with a real program: everything it started ends with it.

#![cfg(windows)]

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use mandor_term::{TermSpec, Terminal};

const LIMIT: Duration = Duration::from_secs(30);

/// Starts cmd.exe, which starts PowerShell as its child; the child notes its pid and waits.
fn start(dir: &std::path::Path) -> (Terminal, u32) {
    let spec = TermSpec {
        program: PathBuf::from(std::env::var_os("ComSpec").expect("ComSpec")),
        args: [
            "/D",
            "/C",
            "powershell",
            "-NoProfile",
            "-Command",
            "Set-Content -Path pid.txt -Value $PID; Write-Output ready; Start-Sleep 120",
        ]
        .map(String::from)
        .into(),
        cwd: dir.to_path_buf(),
        env: std::env::vars().collect(),
        cols: 120,
        rows: 30,
    };
    let terminal = Terminal::spawn_task(&spec, |_| {}).expect("spawn");
    let (tx, rx) = mpsc::channel();
    terminal.subscribe(move |s| {
        let _ = tx.send(s.to_string());
    });
    let deadline = Instant::now() + LIMIT;
    let mut out = String::new();
    while !out.contains("ready") {
        let left = deadline.saturating_duration_since(Instant::now());
        let chunk = rx.recv_timeout(left).expect("output");
        out.push_str(&chunk);
    }
    let pid = std::fs::read_to_string(dir.join("pid.txt")).expect("pid");
    (terminal, pid.trim().parse().expect("number"))
}

fn gone(pid: u32) -> bool {
    let deadline = Instant::now() + LIMIT;
    while mandor_proc::process_alive(pid) {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

#[test]
fn a_task_terminal_starts_its_program_without_a_reader() {
    let dir = tempfile::tempdir().expect("tmp");
    let spec = TermSpec {
        program: PathBuf::from(std::env::var_os("ComSpec").expect("ComSpec")),
        args: ["/D", "/C", "echo ran> marker.txt"]
            .map(String::from)
            .into(),
        cwd: dir.path().to_path_buf(),
        env: std::env::vars().collect(),
        cols: 120,
        rows: 30,
    };
    let (exit_tx, exit_rx) = mpsc::channel();
    let terminal = Terminal::spawn_task(&spec, move |code| {
        let _ = exit_tx.send(code);
    })
    .expect("spawn");
    assert_eq!(exit_rx.recv_timeout(LIMIT).expect("exit"), Some(0));
    assert!(dir.path().join("marker.txt").exists());
    let (tx, rx) = mpsc::channel();
    terminal.subscribe(move |s| {
        let _ = tx.send(s.to_string());
    });
    // A question that is answered is not asked again by a replay.
    assert!(!rx.try_iter().any(|s| s.contains("\x1b[6n")));
}

#[tokio::test]
async fn killing_a_task_terminal_ends_the_child_of_its_program_too() {
    let dir = tempfile::tempdir().expect("tmp");
    let (terminal, child) = start(dir.path());
    assert!(mandor_proc::process_alive(child));
    assert!(!terminal.wait_empty(Duration::from_millis(100)).await);

    // A reader that comes late still sees what was shown.
    let (tx, rx) = mpsc::channel();
    terminal.subscribe(move |s| {
        let _ = tx.send(s.to_string());
    });
    assert!(rx.recv_timeout(LIMIT).expect("replay").contains("ready"));

    terminal.kill();
    assert!(terminal.wait_empty(LIMIT).await);
    assert!(gone(child), "the child still runs");
}

#[test]
fn dropping_a_task_terminal_ends_the_child_of_its_program_too() {
    let dir = tempfile::tempdir().expect("tmp");
    let (terminal, child) = start(dir.path());
    drop(terminal);
    assert!(gone(child), "the child still runs");
}
