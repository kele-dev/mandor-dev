//! The rules of the escalation ladder: what a failed run leads to, and whether time allows
//! another run. The runner does the work; this module only decides.

use std::time::Duration;

use crate::error::ErrorKind;

/// The most runs one task may have (decision 4 allows 1 to 6).
pub const MAX_RUNS: u8 = 6;

/// With less time left than this, no other run starts.
pub const MIN_RUN: Duration = Duration::from_secs(30);

/// Time kept back for the accept check, which can run twice, and the rest of the task after a
/// run.
const AFTER_RUN: Duration = Duration::from_secs(25 * 60);

/// What the ladder does after a run that ended with an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// The task ends with the last run's error.
    Stop,
    /// The same worker runs once more.
    Again,
    /// The next worker is chosen from the tiers above the failed one.
    Above,
    /// The next worker is chosen from the failed worker's own tier, because it never worked.
    Aside,
}

/// `runs_of_worker` counts the runs the current worker has had in this task (1 or more).
pub fn next_step(error: ErrorKind, runs_of_worker: u32) -> Next {
    match error {
        // A check or a scope problem may be the worker's fault once; a second time it is not.
        ErrorKind::AcceptFailed | ErrorKind::OutOfScope => {
            if runs_of_worker <= 1 {
                Next::Again
            } else {
                Next::Above
            }
        }
        // The check was red before the worker started. The same worker may have been asked to
        // repair it, but a stronger one is the user's choice.
        ErrorKind::AcceptBroken => {
            if runs_of_worker <= 1 {
                Next::Again
            } else {
                Next::Stop
            }
        }
        ErrorKind::WorkerError
        | ErrorKind::WorkerExit
        | ErrorKind::EmptyOutput
        | ErrorKind::WorkerBlocked
        | ErrorKind::TimeoutIdle => Next::Above,
        // These say nothing about the work: the worker never got to do it.
        ErrorKind::SubscriptionBusy
        | ErrorKind::CliNotFound
        | ErrorKind::AuthMissing
        | ErrorKind::SpawnFailed
        | ErrorKind::AdapterDisabled
        | ErrorKind::TosDenied
        | ErrorKind::LimitReached => Next::Aside,
        ErrorKind::TimeoutTotal
        | ErrorKind::SpendingDenied
        | ErrorKind::BudgetExceeded
        | ErrorKind::SetupFailed
        | ErrorKind::Cancelled
        | ErrorKind::Config
        | ErrorKind::Usage
        | ErrorKind::Recursion
        | ErrorKind::Io
        | ErrorKind::Internal
        | ErrorKind::Orphaned
        | ErrorKind::NoWorker => Next::Stop,
    }
}

/// The error is often about the CLI's account, so another CLI is asked first (decision 3).
pub fn other_cli_first(error: ErrorKind) -> bool {
    match error {
        ErrorKind::WorkerError
        | ErrorKind::WorkerExit
        | ErrorKind::EmptyOutput
        | ErrorKind::LimitReached => true,
        ErrorKind::SubscriptionBusy
        | ErrorKind::CliNotFound
        | ErrorKind::AuthMissing
        | ErrorKind::SpawnFailed
        | ErrorKind::AdapterDisabled
        | ErrorKind::TosDenied
        | ErrorKind::SpendingDenied
        | ErrorKind::TimeoutTotal
        | ErrorKind::BudgetExceeded
        | ErrorKind::SetupFailed
        | ErrorKind::Cancelled
        | ErrorKind::Config
        | ErrorKind::Usage
        | ErrorKind::Recursion
        | ErrorKind::Io
        | ErrorKind::Internal
        | ErrorKind::Orphaned
        | ErrorKind::AcceptFailed
        | ErrorKind::AcceptBroken
        | ErrorKind::OutOfScope
        | ErrorKind::TimeoutIdle
        | ErrorKind::WorkerBlocked
        | ErrorKind::NoWorker => false,
    }
}

/// Whether time allows another run (decision 7), and how much time that run gets.
/// `worked` is the time the worker processes ran so far, `since_prepare` the time since the
/// task was made, and `grace` is the orphan grace of `state.db`.
pub fn time_left(
    total: Duration,
    worked: Duration,
    since_prepare: Duration,
    grace: Duration,
) -> Option<Duration> {
    let left = total.saturating_sub(worked);
    if left < MIN_RUN {
        return None;
    }
    // Setup and accept commands count too, so the orphan rule must still hold.
    if since_prepare.saturating_add(left).saturating_add(AFTER_RUN) > total.saturating_add(grace) {
        return None;
    }
    Some(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_a_step() {
        use ErrorKind::*;
        let expected = [
            (WorkerError, Next::Above),
            (WorkerExit, Next::Above),
            (EmptyOutput, Next::Above),
            (WorkerBlocked, Next::Above),
            (Usage, Next::Stop),
            (Config, Next::Stop),
            (TosDenied, Next::Aside),
            (SpendingDenied, Next::Stop),
            (SubscriptionBusy, Next::Aside),
            (LimitReached, Next::Aside),
            (Recursion, Next::Stop),
            (CliNotFound, Next::Aside),
            (AuthMissing, Next::Aside),
            (SpawnFailed, Next::Aside),
            (Io, Next::Stop),
            (Internal, Next::Stop),
            (TimeoutTotal, Next::Stop),
            (TimeoutIdle, Next::Above),
            (Cancelled, Next::Stop),
            (AdapterDisabled, Next::Aside),
            (Orphaned, Next::Stop),
            (AcceptFailed, Next::Again),
            (AcceptBroken, Next::Again),
            (OutOfScope, Next::Again),
            (SetupFailed, Next::Stop),
            (NoWorker, Next::Stop),
            (BudgetExceeded, Next::Stop),
        ];
        assert_eq!(expected.len(), ErrorKind::ALL.len());
        for (kind, step) in expected {
            assert_eq!(next_step(kind, 1), step, "{kind:?}");
        }
    }

    #[test]
    fn a_failed_check_gets_one_more_run_then_a_higher_worker() {
        assert_eq!(next_step(ErrorKind::AcceptFailed, 1), Next::Again);
        assert_eq!(next_step(ErrorKind::AcceptFailed, 2), Next::Above);
        assert_eq!(next_step(ErrorKind::OutOfScope, 1), Next::Again);
        assert_eq!(next_step(ErrorKind::OutOfScope, 2), Next::Above);
        assert_eq!(next_step(ErrorKind::AcceptBroken, 2), Next::Stop);
    }

    #[test]
    fn another_cli_is_asked_first_after_a_cli_error() {
        assert!(other_cli_first(ErrorKind::WorkerError));
        assert!(other_cli_first(ErrorKind::WorkerExit));
        assert!(other_cli_first(ErrorKind::EmptyOutput));
        assert!(other_cli_first(ErrorKind::LimitReached));
        assert!(!other_cli_first(ErrorKind::WorkerBlocked));
        assert!(!other_cli_first(ErrorKind::AcceptFailed));
        assert!(!other_cli_first(ErrorKind::BudgetExceeded));
    }

    #[test]
    fn time_left_has_edges_at_the_minimum_and_the_orphan_limit() {
        let total = Duration::from_secs(3600);
        let grace = Duration::from_secs(3600);
        let none = Duration::ZERO;
        // 30 seconds left is enough, 29 is not.
        assert_eq!(
            time_left(total, Duration::from_secs(3570), none, grace),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            time_left(total, Duration::from_secs(3571), none, grace),
            None
        );
        // Exactly at the orphan limit is still allowed, one second past it is not.
        assert!(time_left(total, none, Duration::from_secs(2100), grace).is_some());
        assert_eq!(
            time_left(total, none, Duration::from_secs(2101), grace),
            None
        );
    }
}
