//! The rules of the escalation ladder: what a failed run leads to, and whether time allows
//! another run. The runner does the work; this module only decides.

use std::ops::RangeInclusive;
use std::time::Duration;

use crate::error::ErrorKind;

/// The most runs one task may have (decision 4 allows 1 to 6).
pub const MAX_RUNS: u8 = 6;

/// With less time left than this, no other run starts.
pub const MIN_RUN: Duration = Duration::from_secs(30);

/// The runs a task with `rounds` may have: the most runs of the task (IC-095).
pub const ROUNDS: RangeInclusive<u8> = 2..=20;

/// Runs in a row without progress that end a task with `rounds`.
pub const MAX_STALLS: u32 = 3;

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
        | ErrorKind::WorkerAsks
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
        | ErrorKind::WorkerAsks
        | ErrorKind::WorkerBlocked
        | ErrorKind::NoWorker => false,
    }
}

/// Whether a named worker with `rounds` may go on after this error (IC-095).
pub fn another_round(error: ErrorKind) -> bool {
    match error {
        ErrorKind::AcceptFailed | ErrorKind::AcceptBroken => true,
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
        | ErrorKind::OutOfScope
        | ErrorKind::TimeoutIdle
        | ErrorKind::WorkerAsks
        | ErrorKind::WorkerBlocked
        | ErrorKind::NoWorker
        | ErrorKind::WorkerError
        | ErrorKind::WorkerExit
        | ErrorKind::EmptyOutput
        | ErrorKind::LimitReached => false,
    }
}

/// The check's output reduced to what two runs can be compared by; `None` when nothing is left.
pub fn comparable(output: &str) -> Option<String> {
    let mut lines: Vec<String> = output
        .lines()
        .map(|line| comparable_line(&without_ansi(line)))
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return None;
    }
    lines.sort();
    Some(lines.join("\n"))
}

/// The text without ANSI color sequences (ESC `[`, then up to a final byte in `@`..=`~`).
fn without_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.as_str().starts_with('[') {
            chars.next();
            for end in chars.by_ref() {
                if ('@'..='~').contains(&end) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// One line without its durations, clock times, thread ids and positions, words joined by one space.
/// The line number of a code snippet (`120 |`) and a leading `line:column` (eslint) go too.
fn comparable_line(line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let mut kept: Vec<&str> = Vec::new();
    let leading_position = words.first().is_some_and(|first| {
        (is_digits(first) && words.get(1) == Some(&"|"))
            || first
                .split_once(':')
                .is_some_and(|(line, column)| is_digits(line) && is_digits(column))
    });
    let mut i = usize::from(leading_position);
    while i < words.len() {
        let word = words[i];
        let core = trimmed(word);
        if is_thread_id(word)
            || is_thread_number(word, &words[..i])
            || is_duration(core)
            || is_clock(core)
        {
            i += 1;
        } else if is_number(core)
            && words
                .get(i + 1)
                .is_some_and(|next| is_duration_unit(trimmed(next)))
        {
            i += 2;
        } else {
            let text = without_position(core);
            kept.push(if text.len() < core.len() { text } else { word });
            i += 1;
        }
    }
    kept.join(" ")
}

/// The word without the punctuation around it (`(12:30)` gives `12:30`).
fn trimmed(word: &str) -> &str {
    word.trim_start_matches(['(', '[', '"', '\''])
        .trim_end_matches([')', ']', '"', '\'', ',', ';', '.', ':'])
}

/// Digits only, at least one.
fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// A whole number, with an optional fraction (`12`, `1.23`).
fn is_number(core: &str) -> bool {
    match core.split_once('.') {
        Some((whole, fraction)) => is_digits(whole) && is_digits(fraction),
        None => is_digits(core),
    }
}

/// A unit word that follows a number to make a duration (`45 ms`, `1.2 seconds`).
fn is_duration_unit(core: &str) -> bool {
    matches!(
        core,
        "ns" | "us" | "µs" | "ms" | "s" | "sec" | "secs" | "seconds" | "min" | "mins" | "minutes"
    )
}

/// Units of a joined duration, the longest first so that `ms` is not read as `m`.
const DURATION_UNITS: [&str; 7] = ["ns", "us", "µs", "ms", "s", "m", "h"];

/// One or more numbers with their units, joined or not (`45ms`, `1m02s`, `1m2.5s`).
fn is_duration(core: &str) -> bool {
    let mut rest = core;
    let mut parts = 0;
    while !rest.is_empty() {
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        if digits.len() == rest.len() {
            return false;
        }
        let mut after = digits;
        if let Some(fraction) = after.strip_prefix('.') {
            let rest_fraction = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
            if rest_fraction.len() == fraction.len() {
                return false;
            }
            after = rest_fraction;
        }
        let Some(unit) = DURATION_UNITS.iter().find(|unit| after.starts_with(**unit)) else {
            return false;
        };
        rest = &after[unit.len()..];
        parts += 1;
    }
    parts > 0
}

/// A clock time, or the time at the end of a date (`10:11`, `10:11:12.345`, `2026-12-27T10:11:12Z`).
fn is_clock(core: &str) -> bool {
    match core.rsplit_once('T') {
        Some((date, time))
            if !date.is_empty() && date.chars().all(|c| c.is_ascii_digit() || c == '-') =>
        {
            is_time(time.trim_end_matches('Z'))
        }
        _ => is_time(core),
    }
}

/// `HH:MM`, `HH:MM:SS` or `HH:MM:SS.fraction`. With three parts the first may have one digit,
/// as in the durations of pytest (`0:01:05`).
fn is_time(text: &str) -> bool {
    let (clock, fraction) = match text.split_once('.') {
        Some((clock, fraction)) => (clock, Some(fraction)),
        None => (text, None),
    };
    let parts: Vec<&str> = clock.split(':').collect();
    let clock_ok = matches!(parts.len(), 2 | 3)
        && parts.iter().enumerate().all(|(i, part)| {
            (part.len() == 2 || (i == 0 && parts.len() == 3 && part.len() == 1)) && is_digits(part)
        });
    match fraction {
        None => clock_ok,
        Some(fraction) => clock_ok && parts.len() == 3 && is_digits(fraction),
    }
}

/// `ThreadId(12)` or `thread(12)`, the thread number of a test or panic line.
fn is_thread_id(word: &str) -> bool {
    let text = word
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != ')')
        .to_ascii_lowercase();
    let Some(pos) = text.find("thread") else {
        return false;
    };
    let rest = &text[pos + "thread".len()..];
    let rest = rest.strip_prefix("id").unwrap_or(rest);
    rest.strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .is_some_and(is_digits)
}

/// `(1234)` after the word `thread` earlier in the same line: the thread id of newer Rust versions.
fn is_thread_number(word: &str, before: &[&str]) -> bool {
    let after_thread = before
        .iter()
        .any(|earlier| trimmed(earlier).eq_ignore_ascii_case("thread"));
    after_thread
        && word
            .strip_prefix('(')
            .and_then(|inner| inner.strip_suffix(')'))
            .is_some_and(is_digits)
}

/// The file name before a position (`src/a.rs:120:5` gives `src/a.rs`); other text is kept.
fn without_position(core: &str) -> &str {
    core.char_indices()
        .find(|&(i, c)| {
            (c == ':' || c == '(') && is_position(&core[i..]) && is_file_name(&core[..i])
        })
        .map_or(core, |(i, _)| &core[..i])
}

/// `:line:column` or `(line,column)` up to the end of the word.
fn is_position(rest: &str) -> bool {
    if let Some(list) = rest.strip_prefix(':') {
        list.split(':').all(is_digits)
    } else if let Some(inner) = rest.strip_prefix('(') {
        let inner = inner.strip_suffix(')').unwrap_or(inner);
        inner
            .split_once(',')
            .is_some_and(|(line, column)| is_digits(line) && is_digits(column))
    } else {
        false
    }
}

/// A name with a letter and a `.` or a path separator, so that a drive letter alone is not one.
fn is_file_name(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_alphabetic())
        && text.chars().any(|c| matches!(c, '.' | '/' | '\\'))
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
            (WorkerAsks, Next::Above),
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

    #[test]
    fn another_round_only_follows_a_check_error() {
        use ErrorKind::*;
        let expected = [
            (WorkerError, false),
            (WorkerExit, false),
            (EmptyOutput, false),
            (WorkerAsks, false),
            (WorkerBlocked, false),
            (Usage, false),
            (Config, false),
            (TosDenied, false),
            (SpendingDenied, false),
            (SubscriptionBusy, false),
            (LimitReached, false),
            (Recursion, false),
            (CliNotFound, false),
            (AuthMissing, false),
            (SpawnFailed, false),
            (Io, false),
            (Internal, false),
            (TimeoutTotal, false),
            (TimeoutIdle, false),
            (Cancelled, false),
            (AdapterDisabled, false),
            (Orphaned, false),
            (AcceptFailed, true),
            (AcceptBroken, true),
            (OutOfScope, false),
            (SetupFailed, false),
            (NoWorker, false),
            (BudgetExceeded, false),
        ];
        assert_eq!(expected.len(), ErrorKind::ALL.len());
        for (kind, more) in expected {
            assert_eq!(another_round(kind), more, "{kind:?}");
        }
    }

    #[test]
    fn comparable_drops_durations_and_clock_times() {
        let cargo = "test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s";
        assert_eq!(
            comparable(cargo).as_deref(),
            Some(
                "test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in"
            )
        );
        assert_eq!(
            comparable("Start at  10:11:12").as_deref(),
            Some("Start at")
        );
        assert_eq!(
            comparable("Duration  1.23s (transform 45ms, setup 0ms)").as_deref(),
            Some("Duration (transform setup")
        );
        assert_eq!(
            comparable("===== 1 failed, 11 passed in 0.12s =====").as_deref(),
            Some("===== 1 failed, 11 passed in =====")
        );
        assert_eq!(
            comparable("Tests  1 failed | 11 passed (12)").as_deref(),
            Some("Tests 1 failed | 11 passed (12)")
        );
        assert_eq!(
            comparable("took 1m 02s, 2026-12-27T10:11:12Z done").as_deref(),
            Some("took done")
        );
        assert_eq!(
            comparable("ran 1m02s and 1m2.5s").as_deref(),
            Some("ran and")
        );
        assert_eq!(comparable("took 1.2 seconds").as_deref(), Some("took"));
        assert_eq!(comparable("45 ms left").as_deref(), Some("left"));
    }

    #[test]
    fn comparable_drops_thread_ids_and_positions() {
        assert_eq!(comparable("ThreadId(12) boom").as_deref(), Some("boom"));
        assert_eq!(
            comparable("thread 'a::b' (1234) panicked at src/lib.rs:12:5:").as_deref(),
            Some("thread 'a::b' panicked at src/lib.rs")
        );
        assert_eq!(comparable("src/a.rs:120 x").as_deref(), Some("src/a.rs x"));
        assert_eq!(
            comparable("src/a.ts(12,5) error").as_deref(),
            Some("src/a.ts error")
        );
        assert_eq!(
            comparable("C:\\x\\a.rs:1:2 boom").as_deref(),
            Some("C:\\x\\a.rs boom")
        );
    }

    #[test]
    fn comparable_drops_the_long_duration_of_pytest() {
        assert_eq!(
            comparable("2 failed, 40 passed in 65.12s (0:01:05)"),
            comparable("2 failed, 40 passed in 71.40s (0:01:11)")
        );
    }

    #[test]
    fn comparable_drops_leading_line_numbers() {
        assert_eq!(
            comparable("120 |  let x = 1;").as_deref(),
            Some("| let x = 1;")
        );
        assert_eq!(
            comparable("  5:12  error  Missing semicolon").as_deref(),
            Some("error Missing semicolon")
        );
        assert_eq!(
            comparable("3 failed | 11 passed").as_deref(),
            Some("3 failed | 11 passed")
        );
    }

    #[test]
    fn comparable_keeps_other_numbers_and_words() {
        assert_eq!(
            comparable("v2s 10 sets E0308 1/3").as_deref(),
            Some("v2s 10 sets E0308 1/3")
        );
        assert_ne!(comparable("3 failed"), comparable("2 failed"));
    }

    #[test]
    fn comparable_ignores_the_order_of_lines_and_the_timing() {
        assert_eq!(comparable("a\nb"), comparable("b\na"));
        assert_eq!(
            comparable("ran in 1.23s\nok"),
            comparable("ran in 4.56s\nok")
        );
    }

    #[test]
    fn comparable_drops_color_codes_and_is_none_without_text() {
        assert_eq!(
            comparable("\x1b[31mFAILED\x1b[0m").as_deref(),
            Some("FAILED")
        );
        assert_eq!(comparable(""), None);
        assert_eq!(comparable("\x1b[32m\n10:11:12\n"), None);
    }
}
