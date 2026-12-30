//! Error kinds of `mandor run` and their exit codes.
//!
//! Every error has exactly one kind, and every kind maps to exactly one exit code in
//! [`ErrorKind::exit_code`]. Scripts read the exit code; `result.json` carries the detail.

use serde::{Deserialize, Serialize};

use crate::result::RunStatus;

/// Exit code for a task that finished and whose worker reported `done`.
pub const EXIT_OK: i32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    /// The CLI reported failure (`is_error` in Claude Code, `turn.failed`/`error` in Codex).
    WorkerError,
    /// The worker process exited with a non-zero code.
    WorkerExit,
    /// The worker exited without a final answer.
    EmptyOutput,
    /// The worker wrote `status: blocked` in its result block: it needs an answer to go on.
    WorkerAsks,
    /// The worker wrote `status: failed` in its result block.
    WorkerBlocked,
    /// Wrong flags or input.
    Usage,
    /// Invalid configuration.
    Config,
    /// Refused by the ToS policy table.
    TosDenied,
    /// The spending guard ruled out this worker, or the user did not authorize the charge.
    SpendingDenied,
    /// Another subscription task for the same CLI is running.
    SubscriptionBusy,
    /// The CLI's login or key reached a usage or rate limit; the message says when it resets, if the CLI knows.
    LimitReached,
    /// `mandor run` was started from inside a worker.
    Recursion,
    /// The CLI is not on PATH.
    CliNotFound,
    /// The key for the chosen login mode is missing.
    AuthMissing,
    /// The OS refused to start the worker.
    SpawnFailed,
    /// Mandor could not read or write its own files.
    Io,
    /// A bug in Mandor.
    Internal,
    /// The total time limit was reached.
    TimeoutTotal,
    /// The worker produced no output for the idle limit.
    TimeoutIdle,
    /// Stopped with Ctrl+C or a cancel request.
    Cancelled,
    /// The adapter is experimental and was not turned on.
    AdapterDisabled,
    /// The process that owned the task died before the task ended.
    Orphaned,
    /// A task that writes: the acceptance check failed, so its changes were held.
    AcceptFailed,
    /// A task that writes: the folder's check failed, and it fails without the worker's changes
    /// too, so its changes were held.
    AcceptBroken,
    /// A task that writes: it changed files outside its scope, so its changes were held.
    OutOfScope,
    /// A task that writes: the setup command failed in the worktree, so no worker started.
    SetupFailed,
    /// No worker of the catalog can take the task.
    NoWorker,
    /// The run's cost went over the budget, or no run may start with what is left.
    BudgetExceeded,
}

impl ErrorKind {
    pub const ALL: [ErrorKind; 28] = [
        ErrorKind::WorkerError,
        ErrorKind::WorkerExit,
        ErrorKind::EmptyOutput,
        ErrorKind::WorkerAsks,
        ErrorKind::WorkerBlocked,
        ErrorKind::Usage,
        ErrorKind::Config,
        ErrorKind::TosDenied,
        ErrorKind::SpendingDenied,
        ErrorKind::SubscriptionBusy,
        ErrorKind::LimitReached,
        ErrorKind::Recursion,
        ErrorKind::CliNotFound,
        ErrorKind::AuthMissing,
        ErrorKind::SpawnFailed,
        ErrorKind::Io,
        ErrorKind::Internal,
        ErrorKind::TimeoutTotal,
        ErrorKind::TimeoutIdle,
        ErrorKind::Cancelled,
        ErrorKind::AdapterDisabled,
        ErrorKind::Orphaned,
        ErrorKind::AcceptFailed,
        ErrorKind::AcceptBroken,
        ErrorKind::OutOfScope,
        ErrorKind::SetupFailed,
        ErrorKind::NoWorker,
        ErrorKind::BudgetExceeded,
    ];

    /// The one place where error kinds become exit codes.
    pub const fn exit_code(self) -> i32 {
        match self {
            ErrorKind::WorkerError
            | ErrorKind::WorkerExit
            | ErrorKind::EmptyOutput
            | ErrorKind::WorkerAsks
            | ErrorKind::WorkerBlocked
            | ErrorKind::AcceptFailed
            | ErrorKind::AcceptBroken
            | ErrorKind::OutOfScope
            | ErrorKind::SetupFailed
            | ErrorKind::BudgetExceeded => 1,
            ErrorKind::Usage | ErrorKind::Config => 2,
            ErrorKind::TosDenied
            | ErrorKind::SpendingDenied
            | ErrorKind::SubscriptionBusy
            | ErrorKind::Recursion => 3,
            ErrorKind::CliNotFound
            | ErrorKind::AuthMissing
            | ErrorKind::SpawnFailed
            | ErrorKind::AdapterDisabled
            | ErrorKind::LimitReached
            | ErrorKind::NoWorker => 4,
            ErrorKind::Io | ErrorKind::Internal | ErrorKind::Orphaned => 5,
            ErrorKind::TimeoutTotal | ErrorKind::TimeoutIdle => 124,
            ErrorKind::Cancelled => 130,
        }
    }

    /// The `status` a result gets when it ends with this error.
    pub const fn status(self) -> RunStatus {
        match self {
            ErrorKind::TosDenied
            | ErrorKind::SpendingDenied
            | ErrorKind::SubscriptionBusy
            | ErrorKind::Recursion => RunStatus::Denied,
            ErrorKind::CliNotFound
            | ErrorKind::AuthMissing
            | ErrorKind::SpawnFailed
            | ErrorKind::AdapterDisabled
            | ErrorKind::LimitReached
            | ErrorKind::NoWorker => RunStatus::Unavailable,
            ErrorKind::TimeoutTotal | ErrorKind::TimeoutIdle => RunStatus::Timeout,
            ErrorKind::Cancelled => RunStatus::Cancelled,
            ErrorKind::WorkerError
            | ErrorKind::WorkerExit
            | ErrorKind::EmptyOutput
            | ErrorKind::WorkerAsks
            | ErrorKind::WorkerBlocked
            | ErrorKind::AcceptFailed
            | ErrorKind::AcceptBroken
            | ErrorKind::OutOfScope
            | ErrorKind::SetupFailed
            | ErrorKind::BudgetExceeded
            | ErrorKind::Usage
            | ErrorKind::Config
            | ErrorKind::Io
            | ErrorKind::Internal
            | ErrorKind::Orphaned => RunStatus::Failed,
        }
    }

    /// Whether a task that ended this way says something about the worker's work. Problems of the
    /// setup, the user's input or Mandor itself do not.
    pub const fn counts_against_worker(self) -> bool {
        match self {
            ErrorKind::WorkerError
            | ErrorKind::WorkerExit
            | ErrorKind::EmptyOutput
            | ErrorKind::WorkerAsks
            | ErrorKind::WorkerBlocked
            | ErrorKind::AcceptFailed
            | ErrorKind::OutOfScope
            | ErrorKind::TimeoutTotal
            | ErrorKind::TimeoutIdle => true,
            ErrorKind::Usage
            | ErrorKind::Config
            | ErrorKind::TosDenied
            | ErrorKind::SpendingDenied
            | ErrorKind::SubscriptionBusy
            | ErrorKind::LimitReached
            | ErrorKind::Recursion
            | ErrorKind::CliNotFound
            | ErrorKind::AuthMissing
            | ErrorKind::SpawnFailed
            | ErrorKind::Io
            | ErrorKind::Internal
            | ErrorKind::Cancelled
            | ErrorKind::AdapterDisabled
            | ErrorKind::Orphaned
            | ErrorKind::SetupFailed
            | ErrorKind::BudgetExceeded
            | ErrorKind::AcceptBroken
            | ErrorKind::NoWorker => false,
        }
    }

    /// The snake_case name used in `result.json`.
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::WorkerError => "worker_error",
            ErrorKind::WorkerExit => "worker_exit",
            ErrorKind::EmptyOutput => "empty_output",
            ErrorKind::WorkerAsks => "worker_asks",
            ErrorKind::WorkerBlocked => "worker_blocked",
            ErrorKind::Usage => "usage",
            ErrorKind::Config => "config",
            ErrorKind::TosDenied => "tos_denied",
            ErrorKind::SpendingDenied => "spending_denied",
            ErrorKind::SubscriptionBusy => "subscription_busy",
            ErrorKind::LimitReached => "limit_reached",
            ErrorKind::Recursion => "recursion",
            ErrorKind::CliNotFound => "cli_not_found",
            ErrorKind::AuthMissing => "auth_missing",
            ErrorKind::SpawnFailed => "spawn_failed",
            ErrorKind::Io => "io",
            ErrorKind::Internal => "internal",
            ErrorKind::TimeoutTotal => "timeout_total",
            ErrorKind::TimeoutIdle => "timeout_idle",
            ErrorKind::Cancelled => "cancelled",
            ErrorKind::AdapterDisabled => "adapter_disabled",
            ErrorKind::Orphaned => "orphaned",
            ErrorKind::AcceptFailed => "accept_failed",
            ErrorKind::AcceptBroken => "accept_broken",
            ErrorKind::OutOfScope => "out_of_scope",
            ErrorKind::SetupFailed => "setup_failed",
            ErrorKind::NoWorker => "no_worker",
            ErrorKind::BudgetExceeded => "budget_exceeded",
        }
    }
}

/// An error with its kind and a one-line message for people.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct MandorError {
    pub kind: ErrorKind,
    pub message: String,
    /// When a reached limit resets, in seconds since 1970, if the CLI said it.
    pub resets_unix: Option<i64>,
}

impl MandorError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            resets_unix: None,
        }
    }

    pub fn exit_code(&self) -> i32 {
        self.kind.exit_code()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_documented_exit_code() {
        for kind in ErrorKind::ALL {
            let code = kind.exit_code();
            assert!(
                [1, 2, 3, 4, 5, 124, 130].contains(&code),
                "{kind:?} -> {code}"
            );
            assert_ne!(code, EXIT_OK);
        }
    }

    #[test]
    fn exit_codes_match_the_design_doc() {
        use ErrorKind::*;
        let expected = [
            (WorkerError, 1),
            (WorkerExit, 1),
            (EmptyOutput, 1),
            (WorkerAsks, 1),
            (WorkerBlocked, 1),
            (Usage, 2),
            (Config, 2),
            (TosDenied, 3),
            (SpendingDenied, 3),
            (SubscriptionBusy, 3),
            (LimitReached, 4),
            (Recursion, 3),
            (CliNotFound, 4),
            (AuthMissing, 4),
            (SpawnFailed, 4),
            (Io, 5),
            (Internal, 5),
            (TimeoutTotal, 124),
            (TimeoutIdle, 124),
            (Cancelled, 130),
            (AdapterDisabled, 4),
            (Orphaned, 5),
            (AcceptFailed, 1),
            (AcceptBroken, 1),
            (OutOfScope, 1),
            (SetupFailed, 1),
            (NoWorker, 4),
            (BudgetExceeded, 1),
        ];
        assert_eq!(expected.len(), ErrorKind::ALL.len());
        for (kind, code) in expected {
            assert_eq!(kind.exit_code(), code, "{kind:?}");
        }
    }

    #[test]
    fn serde_name_matches_as_str() {
        for kind in ErrorKind::ALL {
            let json = serde_json::to_string(&kind).expect("serialize");
            assert_eq!(json, format!("\"{}\"", kind.as_str()));
        }
    }
}
