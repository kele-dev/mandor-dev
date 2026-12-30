//! `mandor result`, `mandor cancel`, `mandor workers` and `mandor mcp`.

use std::io::Write;

use mandor_adapters::HostEnv;
use mandor_core::ErrorKind;
use mandor_core::catalog::ValueSource;
use mandor_runner::{CatalogInfo, Runner, valid_task_id};
use mandor_store::TaskState;

use crate::{CancelArgs, ResultArgs, WorkersArgs};

/// Exit code for an unknown or malformed task id.
const NOT_FOUND: i32 = 2;

pub(crate) fn cmd_result(
    args: &ResultArgs,
    host: HostEnv,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    if !valid_task_id(&args.task_id) {
        let _ = writeln!(stderr, "mandor: {:?} is not a task id", args.task_id);
        return NOT_FOUND;
    }
    let runner = Runner::new(host);
    if let Some(mut r) = runner.load_result(&args.task_id) {
        if let Some(w) = runner.write_record(&args.task_id) {
            r.write = Some(w);
        }
        let dir = runner.run_dir_of(&args.task_id);
        crate::run::report(&r, dir.as_deref(), args.json, stdout, stderr);
        return r.exit_code();
    }
    match runner.task_row(&args.task_id) {
        Some(row) => {
            if args.json {
                let _ = writeln!(
                    stdout,
                    "{}",
                    serde_json::json!({
                        "task_id": row.task_id,
                        "status": row.state.as_str(),
                        "cli": row.cli,
                        "kind": row.kind,
                        "created_at": row.created_at,
                        "error_kind": row.error_kind,
                        "error_message": row.error_message,
                    })
                );
            }
            let _ = writeln!(
                stderr,
                "mandor: task {} is {} on {}",
                row.task_id,
                row.state.as_str(),
                row.cli
            );
            if row.state.is_active() {
                0
            } else {
                // Ended without a result file (for example an orphaned task).
                row.error_kind
                    .as_deref()
                    .and_then(kind_from_str)
                    .map_or(1, ErrorKind::exit_code)
            }
        }
        None => {
            let _ = writeln!(stderr, "mandor: no task {}", args.task_id);
            NOT_FOUND
        }
    }
}

fn kind_from_str(s: &str) -> Option<ErrorKind> {
    ErrorKind::ALL.into_iter().find(|k| k.as_str() == s)
}

pub(crate) fn cmd_cancel(
    args: &CancelArgs,
    host: HostEnv,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    if !valid_task_id(&args.task_id) {
        let _ = writeln!(stderr, "mandor: {:?} is not a task id", args.task_id);
        return NOT_FOUND;
    }
    let runner = Runner::new(host);
    if runner.request_cancel(&args.task_id) {
        let _ = writeln!(
            stdout,
            "Asked the process that owns task {} to stop it.",
            args.task_id
        );
        return 0;
    }
    match runner.task_row(&args.task_id) {
        Some(row) if !matches!(row.state, TaskState::Queued | TaskState::Running) => {
            let _ = writeln!(
                stdout,
                "Task {} has already ended ({}).",
                args.task_id,
                row.state.as_str()
            );
            0
        }
        _ => {
            let _ = writeln!(stderr, "mandor: no task {}", args.task_id);
            NOT_FOUND
        }
    }
}

pub(crate) fn cmd_workers(args: &WorkersArgs, host: HostEnv, stdout: &mut dyn Write) -> i32 {
    let runner = Runner::new(host);
    let report = runner.workers_report();
    if args.json {
        if let Ok(text) = serde_json::to_string_pretty(&report) {
            let _ = writeln!(stdout, "{text}");
        }
        return 0;
    }
    let _ = writeln!(
        stdout,
        "Mandor {} (ToS table checked {}{})",
        report.version,
        report.policy_checked_on,
        if report.in_ci {
            "; CI is set, so subscription mode is off"
        } else {
            ""
        }
    );
    if let Some(warn) = mandor_core::policy::expiry_warning(mandor_core::date::Ymd::today_utc()) {
        let _ = writeln!(stdout, "Warning: {warn}");
    }
    for w in &report.workers {
        let state = if !w.supported {
            "no adapter in this build".to_string()
        } else if w.experimental && !w.enabled {
            format!("experimental, off (set MANDOR_EXPERIMENTAL={})", w.cli)
        } else if w.experimental {
            "experimental, on".to_string()
        } else {
            "stable".to_string()
        };
        let installed = match &w.path {
            Some(p) => format!("installed at {p}"),
            None => "not installed".to_string(),
        };
        let _ = writeln!(stdout, "\n{} ({}): {installed}, {state}", w.cli, w.name);
        for m in &w.modes {
            let _ = writeln!(
                stdout,
                "  {}: {}{}",
                m.auth,
                if m.usable { "usable" } else { "not usable" },
                m.reason
                    .as_deref()
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default()
            );
        }
        if let Some(t) = &w.tokens_today {
            let n = |v: Option<u64>| v.map_or_else(|| "unknown".to_string(), |v| v.to_string());
            let _ = writeln!(
                stdout,
                "  today: {} runs, tokens in {} out {}",
                t.runs,
                n(t.input_tokens),
                n(t.output_tokens)
            );
        }
        if w.active > 0 {
            let _ = writeln!(stdout, "  active tasks: {}", w.active);
        }
    }
    write_catalog(&report.catalog, stdout);
    0
}

/// The workers `auto` chooses from, and whether each can run now.
fn write_catalog(catalog: &CatalogInfo, stdout: &mut dyn Write) {
    let source = match (&catalog.error, &catalog.path, catalog.source) {
        (Some(e), _, _) => format!("Catalog for auto: {e}"),
        (None, Some(path), ValueSource::ConfigFile) => format!("Catalog for auto ({path}):"),
        (None, _, _) => "Catalog for auto (built in):".to_string(),
    };
    let _ = writeln!(stdout, "\n{source}");
    for entry in &catalog.workers {
        let w = &entry.worker;
        let state = match &entry.reason {
            Some(reason) if !entry.ready => format!("not ready ({reason})"),
            _ => "ready".to_string(),
        };
        let _ = writeln!(
            stdout,
            "  {}: tier {}, {}: {state}",
            w.id,
            w.tier,
            crate::config::kinds(&w.good_at)
        );
    }
}

pub(crate) async fn cmd_mcp(host: HostEnv, stderr: &mut dyn Write) -> i32 {
    // Logs go to stderr: stdout belongs to the protocol.
    let filter = host.non_empty("MANDOR_LOG").unwrap_or("warn").to_string();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new(filter))
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();
    let runner = Runner::new(host);
    if let Some(w) = runner.store_warning() {
        let _ = writeln!(stderr, "mandor mcp: warning: {w}");
    }
    match mandor_mcp::serve_stdio(runner, false).await {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(stderr, "mandor mcp: error: {e}");
            ErrorKind::Io.exit_code()
        }
    }
}
