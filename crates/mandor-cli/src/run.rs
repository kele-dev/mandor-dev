//! `mandor run`: one task on one worker CLI.

use std::io::{Read, Write};
use std::path::Path;

use mandor_adapters::HostEnv;
use mandor_core::{AgentEvent, AuthMode, ErrorKind, MandorError, TaskKind, Timeouts, WorkerResult};
use mandor_runner::{Runner, TaskRequest};
use mandor_store::Origin;

use crate::RunArgs;

pub(crate) async fn cmd_run(
    args: RunArgs,
    host: HostEnv,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    interactive: bool,
) -> i32 {
    let auto = args.cli.cli().is_none();
    if auto && (args.model.is_some() || args.auth.is_some()) {
        let e = MandorError::new(
            ErrorKind::Usage,
            "--model and --auth need --cli; with auto they come from the catalog",
        );
        let _ = writeln!(stderr, "mandor: error [{}]: {}", e.kind.as_str(), e.message);
        return e.exit_code();
    }
    if auto && args.rounds.is_some() {
        let e = MandorError::new(
            ErrorKind::Usage,
            "--rounds needs --cli; a task chosen by auto has its own retries",
        );
        let _ = writeln!(stderr, "mandor: error [{}]: {}", e.kind.as_str(), e.message);
        return e.exit_code();
    }
    let goal = match read_goal(args.goal.as_deref(), stdin) {
        Ok(g) => g,
        Err(e) => {
            let _ = writeln!(stderr, "mandor: error [{}]: {}", e.kind.as_str(), e.message);
            return e.exit_code();
        }
    };
    let runner = Runner::new(host);
    if let Some(w) = runner.store_warning() {
        let _ = writeln!(stderr, "mandor: warning: {w}");
    }

    let spending = match runner.spending_for(
        args.spending.into(),
        args.cwd.as_deref().unwrap_or(Path::new(".")),
        None,
    ) {
        Ok(guard) => guard,
        Err(e) => {
            let _ = writeln!(stderr, "mandor: error [{}]: {}", e.kind.as_str(), e.message);
            return e.exit_code();
        }
    };
    let kind: TaskKind = args.kind.into();
    let (cli, model, auth, route) = match args.cli.cli() {
        Some(cli) => {
            let auth: AuthMode = args.auth.unwrap_or(crate::AuthArg::ApiKey).into();
            (cli, args.model.clone(), auth, None)
        }
        None => match runner.route(kind, args.experimental, spending) {
            Ok(routed) => {
                let model = routed.model.clone();
                let _ = writeln!(
                    stderr,
                    "mandor: auto chose {} ({}, {}, {}): {}",
                    routed.route.worker,
                    routed.cli,
                    model.as_deref().unwrap_or("default model"),
                    routed.auth,
                    routed.route.reason
                );
                (routed.cli, model, routed.auth, Some(routed.route))
            }
            Err(e) => {
                let _ = writeln!(stderr, "mandor: error [{}]: {}", e.kind.as_str(), e.message);
                return e.exit_code();
            }
        },
    };
    let mut task = runner.prepare(TaskRequest {
        goal,
        kind,
        cli,
        model,
        effort: None,
        auth,
        cwd: args.cwd.clone(),
        timeouts: {
            // A value the user gives always wins; otherwise the limits follow the kind.
            let by_kind = Timeouts::for_kind(kind);
            Timeouts {
                total_ms: args.timeout.map_or(by_kind.total_ms, secs_to_ms),
                idle_ms: args.idle_timeout.map_or(by_kind.idle_ms, secs_to_ms),
                grace_ms: secs_to_ms(args.grace),
            }
        },
        origin: Origin::Run,
        allow_experimental: args.experimental,
        scope: args.scope.clone(),
        accept: args.accept.clone(),
        apply: args.apply.into(),
        setup: args.setup.clone(),
        route,
        spending,
        budget_usd: args.budget,
        context: vec![],
        role: None,
        provider: None,
    });
    if let Some(rounds) = args.rounds {
        task.work_until_check_passes(rounds);
    }

    if interactive {
        task.on_paid_run(|spec, reply| {
            let model = spec.model.as_deref().unwrap_or("default model");
            let budget = spec.budget_usd.map_or_else(|| "no budget limit".to_string(), |b| format!("${b} budget left"));
            let message = format!("mandor: allow one paid API run on {} ({model}, {budget})? Actual charges may exceed the budget. Type yes to approve: ", spec.cli);
            // A terminal read must not block Ctrl+C or keep the async runtime alive.
            std::thread::spawn(move || {
                let mut stderr = std::io::stderr();
                let mut line = String::new();
                let allowed = write!(stderr, "{message}").is_ok() && stderr.flush().is_ok()
                    && std::io::stdin().read_line(&mut line).is_ok() && line.trim() == "yes";
                let _ = reply.send(allowed);
            });
        });
    }

    let cancel = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    // The closure must be Send and stderr is not, so the lines go through a channel and
    // are printed while the task runs.
    let (lines_tx, mut lines_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let on_event = move |event: &AgentEvent| {
        if let AgentEvent::NextRun {
            number,
            worker,
            cli,
            model,
            auth,
            reason,
        } = event
        {
            let _ = lines_tx.send(format!(
                "mandor: run {number}: {worker} ({cli}, {}, {auth}): {reason}",
                model.as_deref().unwrap_or("default model")
            ));
        }
    };
    let running = runner.execute_observed(task, cancel, on_event);
    tokio::pin!(running);
    let finished = loop {
        tokio::select! {
            finished = &mut running => break finished,
            Some(line) = lines_rx.recv() => {
                let _ = writeln!(stderr, "{line}");
            }
        }
    };
    while let Ok(line) = lines_rx.try_recv() {
        let _ = writeln!(stderr, "{line}");
    }
    report(
        &finished.result,
        finished.run_dir.as_deref(),
        args.json,
        stdout,
        stderr,
    );
    finished.result.exit_code()
}

fn read_goal(arg: Option<&str>, stdin: &mut dyn Read) -> Result<String, MandorError> {
    match arg {
        Some(g) if g != "-" => Ok(g.to_string()),
        _ => {
            let mut buf = String::new();
            stdin.read_to_string(&mut buf).map_err(|e| {
                MandorError::new(
                    ErrorKind::Usage,
                    format!("cannot read the goal from stdin: {e}"),
                )
            })?;
            Ok(buf)
        }
    }
}

pub(crate) fn report(
    r: &WorkerResult,
    run_dir: Option<&Path>,
    json: bool,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) {
    let details = run_dir
        .map(|d| format!(" (details: {})", d.display()))
        .unwrap_or_default();
    if json {
        if let Ok(text) = serde_json::to_string_pretty(r) {
            let _ = writeln!(stdout, "{text}");
        }
    } else if !r.summary.is_empty() {
        let _ = writeln!(stdout, "{}", r.summary);
    }
    for w in &r.warnings {
        let _ = writeln!(stderr, "mandor: warning: {w}");
    }
    if let Some(w) = &r.write {
        crate::changes::describe(&r.task_id, w, stderr);
    }
    let line = match &r.error {
        None => {
            let tokens = match (r.usage.input_tokens, r.usage.output_tokens) {
                (Some(i), Some(o)) => format!(", tokens in {i} out {o}"),
                _ => String::new(),
            };
            format!(
                "mandor: ok, {} with {} in {:.1}s{tokens}{details}",
                r.cli,
                r.auth_mode,
                r.duration_ms as f64 / 1000.0
            )
        }
        Some(e) => format!(
            "mandor: error [{}]: {}{details}",
            e.kind.as_str(),
            e.message
        ),
    };
    let _ = writeln!(stderr, "{line}");
    if !r.attempts.is_empty() {
        let cost = match r.total_cost_usd {
            Some(c) => format!("${c:.4} in all"),
            None => "cost unknown".to_string(),
        };
        let _ = writeln!(stderr, "runs: {}, {cost}", r.attempts.len());
    }
}

fn secs_to_ms(secs: f64) -> u64 {
    // Bounded by the clap parser (0 < secs <= one week).
    (secs * 1000.0).round().max(1.0) as u64
}
