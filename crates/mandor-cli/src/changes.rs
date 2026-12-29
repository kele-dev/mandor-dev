//! `mandor apply`, `mandor undo`, `mandor discard` and `mandor diff`: the changes of a
//! task that wrote ("Tulis aman").

use std::io::Write;

use mandor_adapters::HostEnv;
use mandor_core::write::{ApplyState, ChangeKind, WriteOutcome};
use mandor_runner::{Action, Runner, valid_task_id};

/// Exit code for an unknown or malformed task id.
const NOT_FOUND: i32 = 2;

pub(crate) async fn cmd_act(
    task_id: &str,
    action: Action,
    host: HostEnv,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    if !valid_task_id(task_id) {
        let _ = writeln!(stderr, "mandor: {task_id:?} is not a task id");
        return NOT_FOUND;
    }
    let runner = Runner::new(host);
    match runner.act_on_changes(task_id, action).await {
        Ok(w) => {
            let what = match w.state {
                ApplyState::Applied => "applied to your folder (undo with `mandor undo`)",
                ApplyState::Undone => "taken back out of your folder",
                ApplyState::Discarded => "discarded",
                _ => w.state.as_str(),
            };
            let _ = writeln!(stdout, "Changes of task {task_id} {what}.");
            0
        }
        Err(e) => {
            let _ = writeln!(stderr, "mandor: error [{}]: {}", e.kind.as_str(), e.message);
            e.exit_code()
        }
    }
}

pub(crate) fn cmd_diff(
    task_id: &str,
    host: HostEnv,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    if !valid_task_id(task_id) {
        let _ = writeln!(stderr, "mandor: {task_id:?} is not a task id");
        return NOT_FOUND;
    }
    let runner = Runner::new(host);
    match runner.patch_text(task_id) {
        Some(p) => {
            let _ = write!(stdout, "{p}");
            0
        }
        None => {
            let _ = writeln!(stderr, "mandor: task {task_id} has no changes to show");
            NOT_FOUND
        }
    }
}

/// The lines `mandor run` and `mandor result` print about a task's changes.
pub(crate) fn describe(task_id: &str, w: &WriteOutcome, out: &mut dyn Write) {
    if w.files.is_empty() {
        let _ = writeln!(out, "mandor: the worker changed no files");
        return;
    }
    let _ = writeln!(out, "mandor: {} file(s) changed:", w.files.len());
    for f in &w.files {
        let mark = match f.change {
            ChangeKind::Added => "A",
            ChangeKind::Modified => "M",
            ChangeKind::Deleted => "D",
        };
        let counts = match (f.additions, f.deletions) {
            (Some(a), Some(d)) => format!(" (+{a} -{d})"),
            _ => " (binary)".to_string(),
        };
        let scope = if f.in_scope {
            ""
        } else {
            "  OUTSIDE THE SCOPE"
        };
        let _ = writeln!(out, "  {mark} {}{counts}{scope}", f.path);
    }
    for (label, a) in [("setup command", &w.setup), ("accept check", &w.accept)] {
        let Some(a) = a else { continue };
        let verdict = if a.passed { "passed" } else { "failed" };
        let _ = writeln!(out, "mandor: {label} `{}` {verdict}", a.command);
        if !a.passed && !a.output_tail.is_empty() {
            for line in a
                .output_tail
                .lines()
                .rev()
                .take(10)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                let _ = writeln!(out, "  | {line}");
            }
        }
    }
    let next = match w.state {
        ApplyState::Applied => format!("applied to your folder; undo with `mandor undo {task_id}`"),
        ApplyState::Pending => format!(
            "waiting for you: `mandor diff {task_id}`, then `mandor apply {task_id}` or `mandor discard {task_id}`"
        ),
        ApplyState::Conflict => format!(
            "not applied, your folder changed in the same places; nothing was overwritten. Try `mandor apply {task_id}` after resolving, or `mandor discard {task_id}`"
        ),
        s => s.as_str().to_string(),
    };
    let _ = writeln!(out, "mandor: changes {next}");
    if !w.left_out.is_empty() {
        let left: Vec<&str> = w.left_out.iter().map(|f| f.path.as_str()).collect();
        let _ = writeln!(
            out,
            "mandor: left out: {} (`mandor apply {task_id}` applies the rest)",
            left.join(", ")
        );
        if w.part_unchecked() {
            let _ = writeln!(
                out,
                "mandor: the accept check ran on all changes together, not on this part"
            );
        }
    }
    if let Some(h) = w.held {
        let _ = writeln!(out, "mandor: held because: {}", h.explain_en());
    }
}
