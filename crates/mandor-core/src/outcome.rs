//! Turning a finished run (decoded events, exit status, stop reason) into a status.

use crate::error::{ErrorKind, MandorError};
use crate::event::{AgentEvent, ModelUsage, Usage};
use crate::prompt::{
    BlockStatus, SUMMARY_FALLBACK_WORDS, parse_result_block, strip_result_block, truncate_words,
};
use crate::result::{ExitInfo, SummarySource};
use crate::tr;

/// What the events of one run add up to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Decoded {
    pub session_id: Option<String>,
    pub model: Option<String>,
    pub final_text: Option<String>,
    pub final_is_error: bool,
    pub errors: Vec<String>,
    pub usage: Usage,
    pub usage_by_model: Vec<ModelUsage>,
    pub files: Vec<String>,
    pub events: u64,
    /// The CLI said it reached the budget it was given.
    pub budget_reached: bool,
    /// The CLI said its login or key reached a usage or rate limit.
    pub limit_reached: bool,
    /// When that limit resets, in seconds since 1970, if the CLI gave it.
    pub limit_resets_unix: Option<i64>,
}

impl Decoded {
    pub fn apply(&mut self, event: &AgentEvent) {
        self.events += 1;
        match event {
            AgentEvent::Started { session_id, model } => {
                if session_id.is_some() {
                    self.session_id.clone_from(session_id);
                }
                if model.is_some() {
                    self.model.clone_from(model);
                }
            }
            AgentEvent::FileChange { path, .. } => {
                if !self.files.contains(path) {
                    self.files.push(path.clone());
                }
            }
            AgentEvent::Usage { usage, cumulative } => {
                if *cumulative {
                    self.usage = usage.clone();
                    // A new total replaces the split of the old one; the decoder sends
                    // `ModelUsage` after `Usage`.
                    self.usage_by_model.clear();
                } else {
                    self.usage.add(usage);
                }
            }
            AgentEvent::ModelUsage { models } => self.usage_by_model.clone_from(models),
            AgentEvent::Final { text, is_error } => {
                // A later result (for example after background work) replaces an earlier one.
                self.final_text = Some(text.clone());
                self.final_is_error = *is_error;
            }
            AgentEvent::Error { message } => self.errors.push(message.clone()),
            AgentEvent::BudgetReached => self.budget_reached = true,
            AgentEvent::LimitReached { resets_unix } => {
                self.limit_reached = true;
                // A later event without a time keeps the known one.
                self.limit_resets_unix = resets_unix.or(self.limit_resets_unix);
            }
            // A worker that goes on after a limit is no longer at it. A final does not count:
            // Claude Code sends its final after the limit flag.
            AgentEvent::Message { .. } | AgentEvent::Reasoning { .. } | AgentEvent::ToolCall { .. } => {
                self.limit_reached = false;
                self.limit_resets_unix = None;
            }
            AgentEvent::ToolResult { .. }
            | AgentEvent::ApprovalRequest { .. }
            | AgentEvent::ApprovalResolved { .. }
            | AgentEvent::Steered { .. }
            // Mandor's own note between two runs; nothing the worker did.
            | AgentEvent::NextRun { .. }
            | AgentEvent::Other { .. } => {}
        }
    }
}

/// Why the run stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    Exited,
    TimeoutTotal,
    TimeoutIdle,
    Cancelled,
    /// Mandor stopped the worker because its cost went over what was left of the budget.
    Budget,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Classified {
    pub error: Option<MandorError>,
    pub summary: String,
    pub summary_source: SummarySource,
    pub files: Vec<String>,
    /// See [`crate::prompt::ResultBlock::skipped`].
    pub skipped: Option<String>,
}

/// Decides the outcome of a run. Order matters: a stop by Mandor wins over what the
/// worker said, a failed process wins over its output, and an empty run is never a success.
pub fn classify(d: &Decoded, exit: ExitInfo, stop: StopReason) -> Classified {
    let block = d.final_text.as_deref().and_then(parse_result_block);
    let (summary, summary_source) = match (&block, d.final_text.as_deref()) {
        (Some(b), _) if !b.summary.is_empty() => (b.summary.clone(), SummarySource::Block),
        (_, Some(text)) => (
            truncate_words(strip_result_block(text), SUMMARY_FALLBACK_WORDS),
            SummarySource::Truncated,
        ),
        (_, None) => (String::new(), SummarySource::None),
    };
    let mut files = d.files.clone();
    if let Some(b) = &block {
        for f in &b.files {
            if !files.contains(f) {
                files.push(f.clone());
            }
        }
    }

    let last_error = d.errors.last().cloned();
    let limit = |last: Option<String>| {
        let mut e = MandorError::new(
            ErrorKind::LimitReached,
            last.unwrap_or_else(|| {
                tr(
                    "the worker's login or key reached a usage limit",
                    "login atau key agen sudah mencapai batas pemakaian",
                )
                .into()
            }),
        );
        e.resets_unix = d.limit_resets_unix;
        e
    };
    let over_budget = || {
        MandorError::new(
            ErrorKind::BudgetExceeded,
            tr(
                "the task reached its budget and was stopped",
                "anggaran tugas ini habis, jadi dihentikan",
            ),
        )
    };
    let error = match stop {
        StopReason::TimeoutTotal => Some(MandorError::new(
            ErrorKind::TimeoutTotal,
            tr(
                "the worker reached the total time limit and was stopped",
                "agen mencapai batas waktu tugas ini, jadi dihentikan",
            ),
        )),
        // A worker that went quiet while it waited out a limit reached that limit.
        StopReason::TimeoutIdle if d.limit_reached => Some(limit(last_error.clone())),
        StopReason::TimeoutIdle => Some(MandorError::new(
            ErrorKind::TimeoutIdle,
            tr(
                "the worker produced no output for the idle limit and was stopped",
                "agen terlalu lama tanpa keluaran, jadi dihentikan",
            ),
        )),
        StopReason::Cancelled => Some(MandorError::new(
            ErrorKind::Cancelled,
            tr(
                "cancelled; the worker and its child processes were stopped",
                "dibatalkan; agen dan proses yang dijalankannya dihentikan",
            ),
        )),
        // An answer that arrived while Mandor was stopping the worker counts: a finished run
        // is never failed for its cost.
        StopReason::Budget if d.final_text.is_none() => Some(over_budget()),
        // Before the exit code: a CLI that stops at its own budget may exit with an error.
        StopReason::Exited if d.budget_reached => Some(over_budget()),
        // A run that went on and finished after the limit is not failed.
        StopReason::Exited
            if d.limit_reached
                && (exit.code != Some(0) || d.final_is_error || d.final_text.is_none()) =>
        {
            Some(limit(last_error))
        }
        StopReason::Exited if exit.code != Some(0) => {
            // The window leaves this start out when the worker said why (failure.ts).
            let how = match (exit.code, exit.signal) {
                (Some(c), _) => tr!(
                    "the worker exited with code {c}",
                    "programnya berhenti dengan kode {c}"
                ),
                (None, Some(s)) => tr!(
                    "the worker was killed by signal {s}",
                    "programnya dihentikan oleh sinyal {s}"
                ),
                (None, None) => tr!(
                    "the worker exited abnormally",
                    "programnya berhenti tidak wajar"
                ),
            };
            let detail = last_error.map(|e| format!(": {e}")).unwrap_or_default();
            Some(MandorError::new(
                ErrorKind::WorkerExit,
                format!("{how}{detail}"),
            ))
        }
        // The exit code of a worker that Mandor stopped says nothing about its answer.
        StopReason::Exited | StopReason::Budget => match (&d.final_text, d.final_is_error) {
            (None, _) => Some(match last_error {
                Some(e) => MandorError::new(ErrorKind::WorkerError, e),
                None => MandorError::new(
                    ErrorKind::EmptyOutput,
                    tr(
                        "the worker exited without a final answer",
                        "programnya selesai tanpa jawaban akhir",
                    ),
                ),
            }),
            (Some(text), true) => Some(MandorError::new(
                ErrorKind::WorkerError,
                last_error.unwrap_or_else(|| truncate_words(text, 40)),
            )),
            (Some(_), false) => match block.as_ref().map(|b| b.status) {
                Some(BlockStatus::Blocked) => Some(MandorError::new(
                    ErrorKind::WorkerAsks,
                    tr(
                        "the worker reported status: blocked",
                        "agen melaporkan bahwa pekerjaannya terhalang",
                    ),
                )),
                Some(BlockStatus::Failed) => Some(MandorError::new(
                    ErrorKind::WorkerBlocked,
                    tr(
                        "the worker reported status: failed",
                        "agen melaporkan bahwa pekerjaannya gagal",
                    ),
                )),
                Some(BlockStatus::Done) | None => None,
            },
        },
    };

    Classified {
        error,
        summary,
        summary_source,
        files,
        skipped: block.and_then(|b| b.skipped),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_exit() -> ExitInfo {
        ExitInfo {
            code: Some(0),
            signal: None,
        }
    }

    fn with_final(text: &str) -> Decoded {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::Final {
            text: text.into(),
            is_error: false,
        });
        d
    }

    const DONE: &str = "Found it.\n<mandor-result>\nstatus: done\nsummary: Auth uses JWT.\nfiles: none\n</mandor-result>";

    #[test]
    fn done_block_is_ok() {
        let c = classify(&with_final(DONE), ok_exit(), StopReason::Exited);
        assert_eq!(c.error, None);
        assert_eq!(c.summary, "Auth uses JWT.");
        assert_eq!(c.summary_source, SummarySource::Block);
    }

    #[test]
    fn missing_block_falls_back_to_truncated_text() {
        let c = classify(
            &with_final("Just an answer."),
            ok_exit(),
            StopReason::Exited,
        );
        assert_eq!(c.error, None);
        assert_eq!(c.summary, "Just an answer.");
        assert_eq!(c.summary_source, SummarySource::Truncated);
    }

    #[test]
    fn exit_zero_without_final_is_empty_output() {
        let c = classify(&Decoded::default(), ok_exit(), StopReason::Exited);
        assert_eq!(c.error.map(|e| e.kind), Some(ErrorKind::EmptyOutput));
        assert_eq!(c.summary_source, SummarySource::None);
    }

    #[test]
    fn error_without_final_is_worker_error() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::Error {
            message: "quota exceeded".into(),
        });
        let c = classify(&d, ok_exit(), StopReason::Exited);
        let e = c.error.expect("error");
        assert_eq!(e.kind, ErrorKind::WorkerError);
        assert_eq!(e.message, "quota exceeded");
    }

    #[test]
    fn non_zero_exit_wins_over_final() {
        let c = classify(
            &with_final(DONE),
            ExitInfo {
                code: Some(2),
                signal: None,
            },
            StopReason::Exited,
        );
        assert_eq!(c.error.map(|e| e.kind), Some(ErrorKind::WorkerExit));
    }

    #[test]
    fn stop_reasons_win_over_everything() {
        for (stop, kind) in [
            (StopReason::TimeoutTotal, ErrorKind::TimeoutTotal),
            (StopReason::TimeoutIdle, ErrorKind::TimeoutIdle),
            (StopReason::Cancelled, ErrorKind::Cancelled),
        ] {
            let c = classify(&with_final(DONE), ok_exit(), stop);
            assert_eq!(c.error.map(|e| e.kind), Some(kind));
        }
    }

    #[test]
    fn a_budget_stop_and_a_budget_the_cli_reached_are_budget_exceeded() {
        let exit_1 = ExitInfo {
            code: Some(1),
            signal: None,
        };
        let kind = |d: &Decoded, exit, stop| classify(d, exit, stop).error.map(|e| e.kind);
        let exceeded = Some(ErrorKind::BudgetExceeded);

        let stopped = Decoded::default();
        assert_eq!(kind(&stopped, exit_1, StopReason::Budget), exceeded);

        let mut reached = with_final("Claude Code ended with error_max_budget_usd");
        reached.final_is_error = true;
        reached.apply(&AgentEvent::BudgetReached);
        for exit in [ok_exit(), exit_1] {
            assert_eq!(kind(&reached, exit, StopReason::Exited), exceeded);
        }
        // Mandor's own stops still come first.
        assert_eq!(
            kind(&reached, exit_1, StopReason::TimeoutTotal),
            Some(ErrorKind::TimeoutTotal)
        );
    }

    #[test]
    fn a_budget_stop_after_the_answer_changes_nothing() {
        let killed = ExitInfo {
            code: Some(1),
            signal: None,
        };
        let c = classify(&with_final(DONE), killed, StopReason::Budget);
        assert_eq!(c.error, None);
    }

    #[test]
    fn a_limit_is_its_own_error_with_the_clis_words() {
        let exit_1 = ExitInfo {
            code: Some(1),
            signal: None,
        };
        let mut d = Decoded::default();
        d.apply(&AgentEvent::LimitReached { resets_unix: None });
        d.apply(&AgentEvent::Error {
            message: "Usage limit reached, resets at 5pm".into(),
        });
        let e = classify(&d, exit_1, StopReason::Exited)
            .error
            .expect("error");
        assert_eq!(e.kind, ErrorKind::LimitReached);
        assert_eq!(e.message, "Usage limit reached, resets at 5pm");
    }

    #[test]
    fn a_limit_with_an_error_answer_is_a_limit() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::LimitReached { resets_unix: None });
        d.apply(&AgentEvent::Final {
            text: "Rate limited".into(),
            is_error: true,
        });
        let c = classify(&d, ok_exit(), StopReason::Exited);
        assert_eq!(c.error.map(|e| e.kind), Some(ErrorKind::LimitReached));
    }

    #[test]
    fn a_limit_before_a_good_answer_changes_nothing() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::LimitReached { resets_unix: None });
        d.apply(&AgentEvent::Final {
            text: DONE.into(),
            is_error: false,
        });
        let c = classify(&d, ok_exit(), StopReason::Exited);
        assert_eq!(c.error, None);
    }

    #[test]
    fn an_idle_stop_after_a_limit_is_a_limit_with_the_clis_words() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::LimitReached { resets_unix: None });
        d.apply(&AgentEvent::Error {
            message: "Rate limit reached for requests".into(),
        });
        let e = classify(&d, ok_exit(), StopReason::TimeoutIdle)
            .error
            .expect("error");
        assert_eq!(e.kind, ErrorKind::LimitReached);
        assert_eq!(e.message, "Rate limit reached for requests");
    }

    #[test]
    fn a_message_after_a_limit_clears_it_for_an_idle_stop() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::LimitReached { resets_unix: None });
        d.apply(&AgentEvent::Message {
            text: "Retrying.".into(),
            part_of: None,
        });
        let c = classify(&d, ok_exit(), StopReason::TimeoutIdle);
        assert_eq!(c.error.map(|e| e.kind), Some(ErrorKind::TimeoutIdle));
    }

    #[test]
    fn a_later_limit_without_a_time_keeps_it_and_a_message_clears_it() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::LimitReached {
            resets_unix: Some(1_798_362_245),
        });
        d.apply(&AgentEvent::LimitReached { resets_unix: None });
        let e = classify(&d, ok_exit(), StopReason::TimeoutIdle)
            .error
            .expect("error");
        assert_eq!(e.resets_unix, Some(1_798_362_245));
        d.apply(&AgentEvent::Message {
            text: "Retrying.".into(),
            part_of: None,
        });
        assert_eq!(d.limit_resets_unix, None);
    }

    #[test]
    fn a_cancel_after_a_limit_is_cancelled() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::LimitReached { resets_unix: None });
        let c = classify(&d, ok_exit(), StopReason::Cancelled);
        assert_eq!(c.error.map(|e| e.kind), Some(ErrorKind::Cancelled));
    }

    #[test]
    fn is_error_final_is_worker_error() {
        let mut d = Decoded::default();
        d.apply(&AgentEvent::Final {
            text: "Invalid API key".into(),
            is_error: true,
        });
        let c = classify(&d, ok_exit(), StopReason::Exited);
        assert_eq!(c.error.map(|e| e.kind), Some(ErrorKind::WorkerError));
    }

    #[test]
    fn a_blocked_block_asks_and_a_failed_one_does_not() {
        for (status, kind) in [
            ("blocked", ErrorKind::WorkerAsks),
            ("failed", ErrorKind::WorkerBlocked),
        ] {
            let text = format!(
                "<mandor-result>\nstatus: {status}\nsummary: Needs a key.\nfiles: none\n</mandor-result>"
            );
            let c = classify(&with_final(&text), ok_exit(), StopReason::Exited);
            assert_eq!(c.error.map(|e| e.kind), Some(kind), "{status}");
            assert_eq!(c.summary, "Needs a key.");
        }
    }

    #[test]
    fn cumulative_usage_replaces_and_partial_usage_adds() {
        let mut d = Decoded::default();
        let u = |n| crate::event::Usage {
            input_tokens: Some(n),
            ..Default::default()
        };
        d.apply(&AgentEvent::Usage {
            usage: u(5),
            cumulative: false,
        });
        d.apply(&AgentEvent::Usage {
            usage: u(7),
            cumulative: false,
        });
        assert_eq!(d.usage.input_tokens, Some(12));
        d.apply(&AgentEvent::Usage {
            usage: u(3),
            cumulative: true,
        });
        assert_eq!(d.usage.input_tokens, Some(3));
    }

    #[test]
    fn model_usage_event_replaces_earlier_ones() {
        let entry = |model: &str| ModelUsage {
            model: model.into(),
            usage: Usage::default(),
        };
        let mut d = Decoded::default();
        d.apply(&AgentEvent::ModelUsage {
            models: vec![entry("a")],
        });
        d.apply(&AgentEvent::ModelUsage {
            models: vec![entry("b"), entry("c")],
        });
        assert_eq!(d.usage_by_model, vec![entry("b"), entry("c")]);
    }

    #[test]
    fn cumulative_usage_clears_the_model_split() {
        let entry = ModelUsage {
            model: "a".into(),
            usage: Usage::default(),
        };
        let total = |n| Usage {
            input_tokens: Some(n),
            ..Default::default()
        };
        let mut d = Decoded::default();
        d.apply(&AgentEvent::Usage {
            usage: total(5),
            cumulative: true,
        });
        d.apply(&AgentEvent::ModelUsage {
            models: vec![entry.clone()],
        });
        d.apply(&AgentEvent::Usage {
            usage: total(6),
            cumulative: true,
        });
        assert!(d.usage_by_model.is_empty());

        d.apply(&AgentEvent::ModelUsage {
            models: vec![entry.clone()],
        });
        d.apply(&AgentEvent::Usage {
            usage: total(6),
            cumulative: true,
        });
        d.apply(&AgentEvent::ModelUsage {
            models: vec![entry.clone()],
        });
        assert_eq!(d.usage_by_model, vec![entry]);
    }
}
