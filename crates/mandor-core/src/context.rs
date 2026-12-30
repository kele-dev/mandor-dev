//! What a later task of a conversation is told about the earlier ones: the types, how one
//! is built from a finished task, and the limits that keep the prompt small. The prompt
//! text itself is in [`crate::prompt`].

use serde::{Deserialize, Serialize};

use crate::prompt::{first_chars, last_chars, without_result_block};
use crate::result::{RunStatus, WorkerResult};
use crate::write::{ApplyState, WriteOutcome};

/// Most references one task takes; with more, the newest count.
pub const MAX_CONTEXT_REFS: usize = 10;
/// Most earlier tasks with an answer in one prompt.
const MAX_TASKS: usize = 5;
/// Characters of answers in all.
pub const TOTAL_ANSWER_CHARS: usize = 12_000;
/// The same for a task in a terminal, whose prompt and answer share one command line.
pub const TERMINAL_ANSWER_CHARS: usize = 6000;
const ANSWER_CHARS: usize = 6000;
const SUMMARY_CHARS: usize = 800;
const CHECK_OUTPUT_CHARS: usize = 2000;
const GOAL_CHARS: usize = 400;
const OUTCOME_CHARS: usize = 400;
const MAX_FILES: usize = 20;

/// A task the caller names as part of the conversation. Its result is read only when the
/// new worker is about to start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextRef {
    pub task_id: String,
    pub agent: String,
    pub goal: String,
}

/// One earlier task of the conversation, as a later worker is told about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PastTask {
    pub agent: String,
    pub goal: String,
    /// "ok", or "accept_failed: the check failed with exit code 1".
    pub outcome: String,
    pub answer: String,
    /// End of a failed check.
    pub check_output: Option<String>,
    pub files: Vec<String>,
    pub changes: Option<PastChanges>,
    /// What [`bounded`] puts in place of an answer that no longer fits. Never stored.
    #[serde(skip)]
    pub summary: String,
}

/// Where the changes of an earlier task stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PastChanges {
    InFolder,
    Waiting,
    TakenBack,
}

impl PastTask {
    /// `write` is the record of the changes (`write.json`): apply and undo change only
    /// that, not the copy in `result.json`.
    pub fn from_result(
        agent: &str,
        goal: &str,
        result: &WorkerResult,
        write: Option<&WriteOutcome>,
    ) -> Self {
        let outcome = match &result.error {
            Some(e) => format!("{}: {}", e.kind.as_str(), e.message),
            None => match result.status {
                RunStatus::Ok => "ok",
                RunStatus::Failed => "failed",
                RunStatus::Timeout => "timeout",
                RunStatus::Cancelled => "cancelled",
                RunStatus::Denied => "denied",
                RunStatus::Unavailable => "unavailable",
            }
            .to_string(),
        };
        // One line, because a task without an answer is told as one line.
        let outcome = outcome.split_whitespace().collect::<Vec<_>>().join(" ");
        let summary = result.summary.trim().to_string();
        let answer = result
            .final_text
            .as_deref()
            .map(without_result_block)
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| summary.clone());
        let changes = write.and_then(|w| match w.state {
            ApplyState::NoChanges => None,
            ApplyState::Applied => Some(PastChanges::InFolder),
            ApplyState::Pending | ApplyState::Conflict => Some(PastChanges::Waiting),
            ApplyState::Discarded | ApplyState::Undone => Some(PastChanges::TakenBack),
        });
        // From the record, never `files_changed`: that is only what the worker claims.
        let files = match write {
            Some(w) if changes.is_some() => w
                .files
                .iter()
                .map(|f| match f.path.strip_prefix(&w.prefix) {
                    Some(inside) => inside.to_string(),
                    None => format!("(repository root) {}", f.path),
                })
                .collect(),
            _ => vec![],
        };
        Self {
            agent: agent.to_string(),
            goal: goal.to_string(),
            outcome: first_chars(&outcome, OUTCOME_CHARS).to_string(),
            answer,
            check_output: write
                .and_then(|w| w.accept.as_ref())
                .filter(|a| !a.passed)
                .map(|a| a.output_tail.clone()),
            files,
            changes,
            summary,
        }
    }
}

/// How many of `tasks` bring an answer along.
pub fn answered(tasks: &[PastTask]) -> usize {
    tasks.iter().filter(|t| !t.answer.is_empty()).count()
}

/// Applies the limits to tasks given oldest first, with `total` characters of answers.
/// The newest come first in line for the room, and the order stays oldest first.
pub fn bounded(tasks: Vec<PastTask>, total: usize) -> Vec<PastTask> {
    let mut answered = 0;
    let mut used = 0;
    let mut output_taken = false;
    let mut kept = Vec::new();
    for mut task in tasks.into_iter().rev() {
        let summary = std::mem::take(&mut task.summary);
        if task.answer.is_empty() {
            // Only how it ended, and it takes no place from a task with an answer.
            task.goal.clear();
            task.check_output = None;
            task.files.clear();
            task.changes = None;
            kept.push(task);
            continue;
        }
        if answered == MAX_TASKS {
            continue;
        }
        answered += 1;
        let whole = first_chars(&task.answer, ANSWER_CHARS);
        let answer = if used + whole.chars().count() <= total {
            whole
        } else if summary.is_empty() {
            first_chars(&task.answer, SUMMARY_CHARS)
        } else {
            first_chars(&summary, SUMMARY_CHARS)
        }
        .to_string();
        used += answer.chars().count();
        task.answer = answer;
        task.goal = first_chars(&task.goal, GOAL_CHARS).to_string();
        task.check_output = task
            .check_output
            .filter(|_| !output_taken)
            .map(|o| last_chars(&o, CHECK_OUTPUT_CHARS).to_string());
        output_taken |= task.check_output.is_some();
        if task.files.len() > MAX_FILES {
            let more = task.files.len() - MAX_FILES;
            task.files.truncate(MAX_FILES);
            task.files.push(format!("and {more} more"));
        }
        kept.push(task);
    }
    kept.reverse();
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::event::Usage;
    use crate::result::{ErrorInfo, RESULT_SCHEMA, SummarySource};
    use crate::spec::{AuthMode, CliId};
    use crate::write::{AcceptOutcome, ApplyMode, ChangeKind, FileDiff, WRITE_SCHEMA};

    fn past(goal: &str, answer: &str) -> PastTask {
        PastTask {
            agent: "reviewer".into(),
            goal: goal.into(),
            outcome: "ok".into(),
            answer: answer.into(),
            check_output: None,
            files: vec![],
            changes: None,
            summary: format!("summary of {goal}"),
        }
    }

    fn result(final_text: Option<&str>, summary: &str) -> WorkerResult {
        WorkerResult {
            schema: RESULT_SCHEMA.into(),
            task_id: "01TEST".into(),
            cli: CliId::Claude,
            model: None,
            auth_mode: AuthMode::ApiKey,
            status: RunStatus::Ok,
            error: None,
            summary: summary.into(),
            summary_source: SummarySource::Block,
            final_text: final_text.map(String::from),
            session_id: None,
            files_changed: vec!["claimed.rs".into()],
            warnings: vec![],
            usage: Usage::default(),
            usage_by_model: vec![],
            exit: None,
            started_at: String::new(),
            finished_at: String::new(),
            duration_ms: 0,
            write: None,
            route: None,
            attempts: vec![],
            total_cost_usd: None,
            provider: None,
            receipt: None,
        }
    }

    fn record(state: ApplyState, prefix: &str, paths: &[&str]) -> WriteOutcome {
        WriteOutcome {
            schema: WRITE_SCHEMA.into(),
            left_out: vec![],
            apply_mode: ApplyMode::Auto,
            state,
            held: None,
            scope: vec![],
            base: "abc".into(),
            repo_root: "/r".into(),
            prefix: prefix.into(),
            files: paths
                .iter()
                .map(|p| FileDiff {
                    path: (*p).into(),
                    change: ChangeKind::Modified,
                    in_scope: true,
                    additions: None,
                    deletions: None,
                })
                .collect(),
            accept: None,
            setup: None,
            updated_at: None,
            note: None,
            conflicts: vec![],
            committed: None,
        }
    }

    #[test]
    fn the_answer_is_the_final_text_without_its_block() {
        let text = "1. A bug.\n<mandor-result>\nstatus: done\nsummary: one bug\nfiles: none\n\
                    </mandor-result>\n";
        let t = PastTask::from_result("a", "g", &result(Some(text), "one bug"), None);
        assert_eq!(t.answer, "1. A bug.");
        assert_eq!(t.outcome, "ok");
        assert!(t.files.is_empty(), "{t:?}");
        assert_eq!(t.changes, None);
        let t = PastTask::from_result("a", "g", &result(None, "short"), None);
        assert_eq!(t.answer, "short");
    }

    #[test]
    fn files_and_state_come_from_the_record_without_its_prefix() {
        let r = result(Some("done"), "done");
        let paths = ["sub/a.rs", "top.rs"];
        for (state, changes) in [
            (ApplyState::Applied, PastChanges::InFolder),
            (ApplyState::Pending, PastChanges::Waiting),
            (ApplyState::Conflict, PastChanges::Waiting),
            (ApplyState::Discarded, PastChanges::TakenBack),
            (ApplyState::Undone, PastChanges::TakenBack),
        ] {
            let t = PastTask::from_result("a", "g", &r, Some(&record(state, "sub/", &paths)));
            assert_eq!(t.changes, Some(changes), "{state:?}");
            assert_eq!(t.files, ["a.rs", "(repository root) top.rs"]);
        }
        let none = record(ApplyState::NoChanges, "", &[]);
        let t = PastTask::from_result("a", "g", &r, Some(&none));
        assert_eq!(t.changes, None);
        assert!(t.files.is_empty());
    }

    #[test]
    fn a_failed_check_brings_its_message_and_output() {
        let mut r = result(Some("done"), "done");
        r.error = Some(ErrorInfo {
            kind: ErrorKind::AcceptFailed,
            message: "the check failed\nwith exit code 1".into(),
            resets_unix: None,
        });
        let mut w = record(ApplyState::Pending, "", &["a.rs"]);
        w.accept = Some(AcceptOutcome {
            command: "check".into(),
            passed: false,
            exit_code: Some(1),
            timed_out: false,
            duration_ms: 1,
            output_tail: "expected 2".into(),
        });
        let t = PastTask::from_result("a", "g", &r, Some(&w));
        assert_eq!(
            t.outcome,
            "accept_failed: the check failed with exit code 1"
        );
        assert_eq!(t.check_output.as_deref(), Some("expected 2"));
    }

    #[test]
    fn long_texts_and_lists_are_cut() {
        let mut t = past(&"g".repeat(500), &"é".repeat(7000));
        t.check_output = Some(format!("start{}", "o".repeat(2000)));
        t.files = (0..23).map(|i| format!("{i}.rs")).collect();
        let mut older = past("older", "a");
        older.check_output = Some("older output".into());
        let out = bounded(vec![older, t], TOTAL_ANSWER_CHARS);
        assert_eq!(out[1].goal.chars().count(), 400);
        assert_eq!(out[1].answer.chars().count(), 6000);
        assert_eq!(out[1].check_output.as_deref(), Some(&*"o".repeat(2000)));
        assert_eq!(out[1].files.len(), 21);
        assert_eq!(out[1].files[20], "and 3 more");
        // Only the newest failed check brings its output.
        assert_eq!(out[0].check_output, None);
    }

    #[test]
    fn five_tasks_and_the_total_of_the_answers_are_the_limit() {
        let long = "x".repeat(7000);
        let tasks = (0..7).map(|i| past(&i.to_string(), &long)).collect();
        let out = bounded(tasks, TOTAL_ANSWER_CHARS);
        let goals: Vec<&str> = out.iter().map(|t| t.goal.as_str()).collect();
        assert_eq!(goals, ["2", "3", "4", "5", "6"]);
        assert_eq!(out[4].answer.len(), 6000);
        assert_eq!(out[3].answer.len(), 6000);
        assert_eq!(out[2].answer, "summary of 4");
        let mut no_summary = past("0", &long);
        no_summary.summary = "s".repeat(900);
        let out = bounded(
            vec![no_summary, past("1", &long), past("2", &long)],
            TOTAL_ANSWER_CHARS,
        );
        assert_eq!(out[0].answer, "s".repeat(800));
    }

    #[test]
    fn a_review_list_survives_a_small_task_after_it() {
        let list = "- point\n".repeat(600);
        let out = bounded(
            vec![past("review", &list), past("small", "ok")],
            TOTAL_ANSWER_CHARS,
        );
        assert_eq!(out[0].answer, list);
    }

    #[test]
    fn a_task_without_an_answer_is_one_line_and_takes_no_place() {
        let mut tasks: Vec<PastTask> = (0..5).map(|i| past(&i.to_string(), "a")).collect();
        let mut cancelled = past("stopped", "");
        cancelled.outcome = "cancelled".into();
        cancelled.files = vec!["a.rs".into()];
        tasks.insert(3, cancelled);
        let out = bounded(tasks, TOTAL_ANSWER_CHARS);
        assert_eq!(out.len(), 6);
        assert_eq!(out[3].outcome, "cancelled");
        assert!(out[3].goal.is_empty() && out[3].files.is_empty());
    }
}
