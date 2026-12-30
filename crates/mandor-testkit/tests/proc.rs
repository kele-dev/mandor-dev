//! Process supervision tests, run on Windows, macOS and Linux in CI.

use std::path::{Path, PathBuf};
use std::time::Duration;

use mandor_adapters::HostEnv;
use mandor_adapters::env::build_env;
use mandor_proc::{Limits, ProcOutcome, ProcSpec, Stop};
use mandor_testkit::{heartbeat, heartbeats_stopped, wait_for_heartbeats};

const TREE: [&str; 3] = ["top", "child", "leaf"];

fn worker() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_testworker"))
}

fn limits(total_ms: u64, idle_ms: u64, grace_ms: u64) -> Limits {
    Limits {
        total: Duration::from_millis(total_ms),
        idle: Duration::from_millis(idle_ms),
        grace: Duration::from_millis(grace_ms),
        ..Limits::default()
    }
}

fn spec(args: &[&str], limits: Limits, cwd: &Path) -> ProcSpec {
    ProcSpec {
        program: worker(),
        args: args.iter().map(|s| s.to_string()).collect(),
        env: build_env(&HostEnv::from_process(), &[], vec![]),
        cwd: cwd.to_path_buf(),
        stdin: Vec::new(),
        keep_stdin_open: false,
        shell_command: None,
        limits,
    }
}

/// Runs a worker and collects its stdout lines.
async fn run_collect<C: std::future::Future<Output = ()>>(
    spec: ProcSpec,
    cancel: C,
) -> (ProcOutcome, Vec<(String, bool)>) {
    let mut lines = Vec::new();
    let outcome = mandor_proc::run(
        spec,
        |l, cut| {
            let text = String::from_utf8_lossy(l).into_owned();
            let done = text.contains("\"done\"");
            lines.push((text, cut));
            done
        },
        tokio::io::sink(),
        cancel,
    )
    .await
    .expect("spawn");
    (outcome, lines)
}

async fn after_heartbeats(dir: PathBuf) {
    let ok = tokio::task::spawn_blocking(move || {
        wait_for_heartbeats(&dir, &TREE, Duration::from_secs(20))
    })
    .await
    .unwrap_or(false);
    assert!(ok, "the process tree did not start");
}

fn never() -> std::future::Pending<()> {
    std::future::pending()
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_stops_the_whole_tree() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("hb");
    let dir_s = dir.to_string_lossy().into_owned();
    let (out, lines) = run_collect(
        spec(&["tree", &dir_s], limits(60_000, 60_000, 2_000), tmp.path()),
        after_heartbeats(dir.clone()),
    )
    .await;
    assert_eq!(out.stop, Stop::Cancelled);
    assert!(
        lines.iter().any(|(l, _)| l.contains("\"leaf\"")),
        "{lines:?}"
    );
    assert!(
        heartbeats_stopped(&dir, &TREE, Duration::from_millis(800)),
        "a process of the tree is still running"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn hard_kill_after_grace_when_soft_stop_is_ignored() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("hb");
    let dir_s = dir.to_string_lossy().into_owned();
    let (out, _) = run_collect(
        spec(
            &["stubborn-tree", &dir_s],
            limits(60_000, 60_000, 500),
            tmp.path(),
        ),
        after_heartbeats(dir.clone()),
    )
    .await;
    assert_eq!(out.stop, Stop::Cancelled);
    assert!(out.hard_killed, "{out:?}");
    assert!(heartbeats_stopped(&dir, &TREE, Duration::from_millis(800)));
}

#[tokio::test(flavor = "multi_thread")]
async fn leftover_children_die_when_the_leader_exits() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("hb");
    let dir_s = dir.to_string_lossy().into_owned();
    let (out, _) = run_collect(
        spec(
            &["tree-exit", &dir_s],
            limits(30_000, 2_000, 500),
            tmp.path(),
        ),
        never(),
    )
    .await;
    if cfg!(windows) {
        // Waiting on a Job Object waits for every process in it, so the leftovers keep
        // the run open until the idle limit stops them.
        assert_eq!(out.stop, Stop::TimeoutIdle, "{out:?}");
    } else {
        assert_eq!(out.stop, Stop::Exited, "{out:?}");
        assert_eq!(out.code, Some(0));
    }
    assert!(heartbeat(&dir, "child").is_some() && heartbeat(&dir, "leaf").is_some());
    assert!(
        heartbeats_stopped(&dir, &["child", "leaf"], Duration::from_millis(800)),
        "a leftover child is still running"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn total_limit_stops_a_chatty_worker() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (out, lines) = run_collect(
        spec(&["chatty"], limits(1_000, 10_000, 500), tmp.path()),
        never(),
    )
    .await;
    assert_eq!(out.stop, Stop::TimeoutTotal);
    assert!(lines.len() >= 3, "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn idle_limit_stops_a_silent_worker() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (out, lines) = run_collect(
        spec(&["silent"], limits(30_000, 500, 500), tmp.path()),
        never(),
    )
    .await;
    assert_eq!(out.stop, Stop::TimeoutIdle);
    assert!(lines.is_empty());
}

/// The computer sleeps while a worker runs: here the only thread stands still, longer than both
/// limits allow. Neither counts that time, and both still work afterwards.
#[tokio::test(flavor = "current_thread")]
async fn time_asleep_does_not_count() {
    let tmp = tempfile::tempdir().expect("tempdir");
    for (cancel_ms, stop) in [(2_800, Stop::Cancelled), (20_000, Stop::TimeoutIdle)] {
        tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            std::thread::sleep(Duration::from_millis(2_000));
        });
        let (out, _) = run_collect(
            spec(&["silent"], limits(1_500, 1_000, 500), tmp.path()),
            tokio::time::sleep(Duration::from_millis(cancel_ms)),
        )
        .await;
        assert_eq!(out.stop, stop);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn exit_zero_without_output() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (out, lines) = run_collect(
        spec(&["empty"], limits(30_000, 30_000, 500), tmp.path()),
        never(),
    )
    .await;
    assert_eq!(out.stop, Stop::Exited);
    assert_eq!(out.code, Some(0));
    assert!(lines.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn exit_code_is_reported() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (out, _) = run_collect(
        spec(&["exit", "7"], limits(30_000, 30_000, 500), tmp.path()),
        never(),
    )
    .await;
    assert_eq!(out.stop, Stop::Exited);
    assert_eq!(out.code, Some(7));
}

#[tokio::test(flavor = "multi_thread")]
async fn stdin_is_delivered_then_closed() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut s = spec(&["echo-stdin"], limits(30_000, 30_000, 500), tmp.path());
    s.stdin = "line one\nline \"two\" ünïcode\n".as_bytes().to_vec();
    let (out, lines) = run_collect(s, never()).await;
    assert_eq!(out.code, Some(0));
    let v: serde_json::Value = serde_json::from_str(&lines[0].0).expect("json");
    assert_eq!(v["stdin"], "line one\nline \"two\" ünïcode\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn environment_starts_empty() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut s = spec(&["env"], limits(30_000, 30_000, 500), tmp.path());
    let host = HostEnv::from_process();
    s.env = vec![("MANDOR_TEST_ONLY".into(), "1".into())];
    if let Some(root) = host.get("SystemRoot") {
        s.env.push(("SystemRoot".into(), root.into()));
    }
    let (out, lines) = run_collect(s, never()).await;
    assert_eq!(out.code, Some(0));
    let v: serde_json::Value = serde_json::from_str(&lines[0].0).expect("json");
    let names: Vec<&str> = v["env"]
        .as_array()
        .expect("array")
        .iter()
        .filter_map(|n| n.as_str())
        .collect();
    assert!(names.contains(&"MANDOR_TEST_ONLY"), "{names:?}");
    for n in &names {
        assert!(
            [
                "MANDOR_TEST_ONLY",
                "SystemRoot",
                "SYSTEMROOT",
                "__CF_USER_TEXT_ENCODING"
            ]
            .contains(n),
            "unexpected variable {n} in {names:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn long_lines_are_cut() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut l = limits(30_000, 30_000, 500);
    l.max_line_bytes = 1_000;
    let (out, lines) = run_collect(spec(&["bigline", "50000"], l, tmp.path()), never()).await;
    assert_eq!(out.code, Some(0));
    assert_eq!(
        lines.len(),
        2,
        "{:?}",
        lines.iter().map(|(l, c)| (l.len(), c)).collect::<Vec<_>>()
    );
    assert_eq!(lines[0].0.len(), 1_000);
    assert!(lines[0].1);
    assert_eq!(lines[1], ("{\"after\":true}".to_string(), false));
}

#[test]
fn resolve_program_uses_the_given_path_only() {
    let exe = worker();
    let dir = exe.parent().expect("dir").to_string_lossy().into_owned();
    let tmp = tempfile::tempdir().expect("tempdir");
    assert!(mandor_proc::resolve_program("testworker", Some(&dir), tmp.path()).is_some());
    let empty = tempfile::tempdir().expect("tempdir");
    let empty_s = empty.path().to_string_lossy().into_owned();
    assert!(mandor_proc::resolve_program("testworker", Some(&empty_s), tmp.path()).is_none());
    assert!(mandor_proc::resolve_program("testworker", None, tmp.path()).is_none());
}

#[tokio::test]
async fn kept_stdin_closes_when_the_worker_is_done() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut s = spec(&["rpc"], limits(30_000, 5_000, 500), tmp.path());
    s.stdin = b"{\"type\":\"prompt\"}\n".to_vec();
    s.keep_stdin_open = true;
    let (outcome, lines) = run_collect(s, std::future::pending()).await;
    assert_eq!(outcome.stop, Stop::Exited, "{lines:?}");
    assert_eq!(outcome.code, Some(0));
    let texts: Vec<&str> = lines.iter().map(|(l, _)| l.as_str()).collect();
    assert!(texts.iter().any(|l| l.contains("got")), "{texts:?}");
    assert_eq!(texts.last(), Some(&"{\"eof\":true}"));
}

#[tokio::test]
async fn kept_stdin_stays_open_until_asked() {
    let tmp = tempfile::tempdir().expect("tempdir");
    // The line never contains "done", so stdin stays open and the idle limit stops it.
    let mut s = spec(&["rpc"], limits(30_000, 1_000, 500), tmp.path());
    s.args = vec!["rpc".into()];
    s.stdin = b"hello\n".to_vec();
    s.keep_stdin_open = true;
    let mut seen = Vec::new();
    let outcome = mandor_proc::run(
        s,
        |l, _| {
            seen.push(String::from_utf8_lossy(l).into_owned());
            false
        },
        tokio::io::sink(),
        std::future::pending(),
    )
    .await
    .expect("spawn");
    assert_eq!(outcome.stop, Stop::TimeoutIdle, "{seen:?}");
}

#[tokio::test]
async fn input_reaches_a_kept_open_stdin_while_the_worker_runs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut s = spec(&["chat"], limits(30_000, 5_000, 500), tmp.path());
    s.stdin = b"one\n".to_vec();
    s.keep_stdin_open = true;
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let mut seen = Vec::new();
    let outcome = mandor_proc::run_with_input(
        s,
        |l, _| {
            let text = String::from_utf8_lossy(l).into_owned();
            let done = text.contains("\"two\"");
            if text.contains("\"one\"") {
                // Answer the first reply, like a JSON-RPC client.
                let _ = tx.send(b"two\n".to_vec());
            }
            seen.push(text);
            done
        },
        tokio::io::sink(),
        std::future::pending(),
        mandor_proc::Input {
            rx,
            hold_idle: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            budget: Default::default(),
        },
    )
    .await
    .expect("spawn");
    assert_eq!(outcome.stop, Stop::Exited, "{seen:?}");
    assert_eq!(
        seen,
        vec![
            r#"{"echo":"one"}"#.to_string(),
            r#"{"echo":"two"}"#.to_string(),
            r#"{"eof":true}"#.to_string()
        ]
    );
}

#[tokio::test]
async fn holding_idle_keeps_a_silent_worker_alive_until_released() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let s = spec(&["silent"], limits(30_000, 400, 200), tmp.path());
    let hold = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (_tx, rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let release = hold.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        release.store(false, std::sync::atomic::Ordering::Relaxed);
    });
    let started = std::time::Instant::now();
    let outcome = mandor_proc::run_with_input(
        s,
        |_, _| false,
        tokio::io::sink(),
        std::future::pending(),
        mandor_proc::Input {
            rx,
            hold_idle: hold,
            budget: Default::default(),
        },
    )
    .await
    .expect("spawn");
    assert_eq!(outcome.stop, Stop::TimeoutIdle);
    // Not before the hold was released (1.5 s), although the idle limit is 0.4 s.
    assert!(
        started.elapsed() >= Duration::from_millis(1_500),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn own_process_is_alive() {
    assert!(mandor_proc::process_alive(std::process::id()));
    assert!(!mandor_proc::process_alive(0));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_budget_signal_stops_a_worker() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let input = mandor_proc::Input::none();
    let budget = input.budget.clone();
    let outcome = mandor_proc::run_with_input(
        spec(&["chatty"], limits(30_000, 10_000, 500), tmp.path()),
        |_, _| {
            budget.notify_one();
            false
        },
        tokio::io::sink(),
        never(),
        input,
    )
    .await
    .expect("spawn");
    assert_eq!(outcome.stop, Stop::Budget, "{outcome:?}");
}
