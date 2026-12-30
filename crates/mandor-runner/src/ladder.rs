//! The escalation ladder of one `auto` task, and the rounds of a named worker: whether another
//! run may follow a failed one, which worker gets it, and what a finished run leaves behind.
//! The pure rules are in `mandor_core::ladder`; the loop itself is in `execute_observed`.

use mandor_core::tr;
use std::collections::HashSet;
use std::fs;
use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::Duration;

use mandor_core::catalog::Price;
use mandor_core::date::rfc3339_utc;
use mandor_core::ladder::{self, Next};
use mandor_core::prompt::{Earlier, EarlierChanges};
use mandor_core::result::Attempt;
use mandor_core::{
    AgentEvent, AuthMode, Decoded, ErrorInfo, ErrorKind, MandorError, Route, TaskKind, TaskSpec,
    TokenSplit, WorkerResult,
};
use mandor_store::{ORPHAN_GRACE_SECS, RunRecord};

use crate::safe::{self, CancelSignal, Checked};
use crate::{Routed, Runner, Task, WriteSlot, now_unix, worktree};

/// The files of one run. The next run writes its own, so they are kept in `run-<n>`.
const RUN_FILES: [&str; 7] = [
    "spec.json",
    "prompt.txt",
    "events.jsonl",
    "stderr.log",
    safe::ACCEPT_LOG,
    safe::ACCEPT_ERR_LOG,
    safe::PATCH_FILE,
];

/// A check log larger than this is not compared with the one of another run.
const MAX_COMPARED_LOG: u64 = 4 * 1024 * 1024;

/// What a run after the first one is given.
#[derive(Debug)]
pub(crate) struct Turn {
    pub earlier: Earlier,
    /// What is left of the task's time limit.
    pub time: Duration,
    /// What is left of the task's budget; `None` when it has none.
    pub budget: Option<f64>,
}

/// What `run_worker` measures about one run.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    pub record: RunRecord,
    /// How long the worker process ran.
    pub worked: Duration,
}

/// One run that has ended and been checked, but not settled.
#[derive(Debug)]
pub(crate) struct Run {
    pub result: WorkerResult,
    pub record: RunRecord,
    /// `None` when the task has no worktree.
    pub checked: Option<Checked>,
    /// This run alone, with its accept check.
    pub duration: Duration,
}

/// What one run cost (decision 11). Nothing was paid per token for a subscription or for a
/// worker that never started; otherwise it is what the result says, if it says anything.
fn run_cost(auth: AuthMode, run: &Run) -> Option<f64> {
    if auth == AuthMode::Subscription || run.record.stop.is_none() {
        Some(0.0)
    } else {
        run.result.usage.cost_usd
    }
}

/// What is left of `budget` after run `number` and the runs before it, or why no other run
/// may start.
fn budget_left(
    budget: f64,
    earlier: &[Option<f64>],
    this: Option<f64>,
    number: u32,
) -> Result<f64, String> {
    let spent: Option<f64> = earlier.iter().copied().chain([this]).sum();
    let Some(spent) = spent else {
        return Err(format!(
            "the cost of run {number} is unknown, so the budget cannot be checked; \
             no other run was started"
        ));
    };
    let left = budget - spent;
    if left > 0.0 {
        Ok(left)
    } else {
        Err("the budget is used up".into())
    }
}

/// Whether a running worker has cost more than what was left, so that it is stopped. `spec`
/// is the worker's own, whose budget is what was left when it started. A worker that has
/// given its final answer is finished and is never stopped for its cost.
pub(crate) fn over_budget(spec: &TaskSpec, price: Option<Price>, decoded: &Decoded) -> bool {
    let Some(left) = spec.budget_usd else {
        return false;
    };
    if spec.auth != AuthMode::ApiKey || decoded.final_text.is_some() {
        return false;
    }
    let cost = decoded.usage.cost_usd.or_else(|| {
        // The same rule as the price of a finished run.
        if !decoded.usage_by_model.is_empty() {
            return None;
        }
        price?.cost(&TokenSplit::of(spec.cli, &decoded.usage))
    });
    cost.is_some_and(|cost| cost > left)
}

/// What the task has used of its ladder so far.
#[derive(Debug, Default)]
pub(crate) struct Ladder {
    /// Read from the catalog at the first failure, then kept.
    max_runs: Option<u8>,
    /// Time the worker processes ran, all runs together.
    pub worked: Duration,
    /// Earlier runs of the worker that has the task now.
    earlier_of_worker: u32,
    /// Workers that had the task, by catalog id.
    used: Vec<String>,
    attempts: Vec<Attempt>,
    /// The cost of each entry of `attempts`.
    costs: Vec<Option<f64>>,
    /// Warnings of the runs before the last one, with the number of their run.
    warnings: Vec<(u32, String)>,
    /// Rounds: the file tree of each run.
    trees: Vec<String>,
    /// Rounds: the hash of each run's check output.
    outputs: Vec<u64>,
    /// Rounds: runs in a row without progress.
    stalls: u32,
}

impl Ladder {
    fn number(&self) -> u32 {
        u32::try_from(self.attempts.len()).map_or(u32::MAX, |n| n.saturating_add(1))
    }

    /// Whether the limits allow `step` after a failed run, how much time it gets and what is
    /// left of the budget. `worked` is what counts against the time limit. `budget` is the
    /// task's budget with the cost of the run that just ended. `Ok(None)` ends the task without
    /// a word; `Err` is the warning that says which limit ended it.
    fn decide(
        &mut self,
        step: Next,
        total: Duration,
        worked: Duration,
        since_prepare: Duration,
        budget: Option<(f64, Option<f64>)>,
        max_runs: impl FnOnce() -> Result<u8, MandorError>,
    ) -> Result<Option<(Next, Duration, Option<f64>)>, String> {
        if step == Next::Stop {
            return Ok(None);
        }
        let max = match self.max_runs {
            Some(max) => max,
            None => max_runs().map_err(|e| e.message)?,
        };
        self.max_runs = Some(max);
        // 1 turns the ladder off, so there is nothing to say.
        if max <= 1 {
            return Ok(None);
        }
        if self.number() >= u32::from(max) {
            return Err(tr!(
                "the task reached its limit of {max} runs",
                "tugas ini mencapai batas {max} percobaan"
            ));
        }
        let grace = Duration::from_secs(ORPHAN_GRACE_SECS.unsigned_abs());
        let Some(time) = ladder::time_left(total, worked, since_prepare, grace) else {
            return Err(tr(
                "no time left for another run",
                "waktunya tidak cukup untuk percobaan lagi",
            )
            .into());
        };
        let left = match budget {
            Some((budget, this)) => Some(budget_left(budget, &self.costs, this, self.number())?),
            None => None,
        };
        Ok(Some((step, time, left)))
    }

    /// Counts the runs in a row without progress, `run` included. Call it before `run` is
    /// recorded and while its logs are still at the top of `run_dir`.
    fn count_stalls(&mut self, run: &Run, run_dir: &Path) -> u32 {
        let first = self.attempts.is_empty();
        let checked = run.checked.as_ref();
        let tree = checked.and_then(|c| c.tree.clone());
        let output = output_hash(run_dir, [safe::ACCEPT_LOG, safe::ACCEPT_ERR_LOG]);
        let no_file = first && checked.is_some_and(|c| c.outcome.files.is_empty());
        let same_tree = tree.as_ref().is_some_and(|t| self.trees.contains(t));
        let same_output = output.is_some_and(|hash| {
            self.outputs.contains(&hash)
                || (first
                    && output_hash(run_dir, [safe::BASE_LOG, safe::BASE_ERR_LOG]) == Some(hash))
        });
        self.stalls = if no_file || same_tree || same_output {
            self.stalls.saturating_add(1)
        } else {
            0
        };
        self.trees.extend(tree);
        self.outputs.extend(output);
        self.stalls
    }

    fn add_attempt(&mut self, (worker, tier): (String, u8), spec: &TaskSpec, run: &Run) {
        self.costs.push(run_cost(spec.auth, run));
        self.attempts.push(Attempt {
            number: self.number(),
            worker,
            tier,
            cli: spec.cli,
            model: spec.model_label(),
            auth_mode: spec.auth,
            error: run.result.error.clone(),
            usage: run.result.usage.clone(),
            duration_ms: u64::try_from(run.duration.as_millis()).unwrap_or(u64::MAX),
        });
    }

    /// Records a run that another one follows.
    fn close_run(&mut self, worker: (String, u8), spec: &TaskSpec, run: &mut Run) {
        let number = self.number();
        self.warnings.extend(
            std::mem::take(&mut run.result.warnings)
                .into_iter()
                .map(|w| (number, w)),
        );
        self.add_attempt(worker, spec, run);
    }

    /// Puts the history of the runs into the last result. A task with one run looks as it
    /// did without a ladder.
    pub(crate) fn report(
        mut self,
        route: Option<&Route>,
        rounds: Option<u8>,
        spec: &TaskSpec,
        run: &mut Run,
    ) {
        // A task with several runs says this in the warning that ended it.
        if self.attempts.is_empty()
            && spec.budget_usd.is_some()
            && run_cost(spec.auth, run).is_none()
            && !run
                .result
                .warnings
                .iter()
                .any(|w| w.starts_with("the cost of run"))
        {
            run.result.warnings.push(
                tr(
                    "the worker did not report a cost, so the budget could not be checked",
                    "agen tidak melaporkan biaya, jadi anggarannya tidak bisa dicek",
                )
                .into(),
            );
        }
        if (route.is_none() && rounds.is_none()) || self.attempts.is_empty() {
            return;
        }
        self.add_attempt(worker_of(route, spec), spec, run);
        run.result.total_cost_usd = self.costs.iter().copied().sum();
        run.result.attempts = self.attempts;
        if rounds.is_some() {
            // Twenty rounds must not repeat one warning twenty times: the last run's text
            // stays, or else the first one.
            let mut seen: HashSet<String> = run.result.warnings.iter().cloned().collect();
            self.warnings.retain(|(_, w)| seen.insert(w.clone()));
        }
        let mut warnings: Vec<String> = self
            .warnings
            .into_iter()
            .map(|(number, w)| format!("run {number}: {w}"))
            .collect();
        warnings.append(&mut run.result.warnings);
        run.result.warnings = warnings;
    }
}

impl Runner {
    /// Looks for a cancel once. A request in `state.db` is read directly, because the
    /// watch inside the signal only looks while something waits on it.
    pub(crate) async fn cancel_now<F>(&self, task_id: &str, cancel: &mut CancelSignal<F>) -> bool
    where
        F: Future<Output = ()>,
    {
        if cancel.poll_now().await {
            return true;
        }
        let Some(store) = &self.store else {
            return false;
        };
        let id = task_id.to_string();
        let asked = store
            .call(move |s| s.cancel_requested(&id).ok())
            .await
            .unwrap_or(false);
        if asked {
            cancel.fire();
        }
        asked
    }

    /// Decides what follows `run`. `None` leaves it as the task's last run, with a warning
    /// or a `cancelled` error on it where that explains the end.
    pub(crate) async fn follow_up<F>(
        &self,
        task: &mut Task,
        run: &mut Run,
        ladder: &mut Ladder,
        write: &WriteSlot,
        cancel: &mut CancelSignal<F>,
    ) -> Option<(Turn, AgentEvent)>
    where
        F: Future<Output = ()>,
    {
        // Without a worktree the next run would meet the same problem.
        // Nor may anything touch a copy that a terminal may still write in.
        if write.unprepared || write.stuck {
            return None;
        }
        // Only a worker that `auto` chose is replaced, and a task with a custom provider never
        // moves to another worker. A named worker goes on only when the task has rounds.
        let replaceable = !task.pinned && task.spec.provider.is_none();
        match task.route {
            Some(_) if !replaceable => return None,
            None if task.rounds.is_none() => return None,
            _ => {}
        }
        let error = run.result.error.clone()?;
        // Never retry or escalate a worker that accessed the decoy secret.
        if error.message.contains(crate::decoy::DECOY_ENV_VAR) {
            return None;
        }
        let step = match task.rounds {
            None => ladder::next_step(error.kind, ladder.earlier_of_worker.saturating_add(1)),
            Some(_) if ladder::another_round(error.kind) => Next::Again,
            Some(_) => Next::Stop,
        };
        let mut worked = ladder.worked;
        if task.rounds.is_some() {
            if step == Next::Stop {
                return None;
            }
            let run_dir = task.run_dir.clone().unwrap_or_default();
            if ladder.count_stalls(run, &run_dir) >= ladder::MAX_STALLS {
                run.result.warnings.push(tr!(
                    "{} runs in a row made no progress; no other run was started",
                    "{} putaran berturut-turut tidak ada kemajuan, jadi tidak ada putaran lagi",
                    ladder::MAX_STALLS
                ));
                return None;
            }
            // With rounds the time limit covers the whole task, checks included, but not the
            // wait for the write gate.
            worked = write.gated.map_or(worked, |s| s.elapsed());
        }
        let rounds = task.rounds;
        let decided = ladder.decide(
            step,
            task.total_limit(),
            worked,
            task.clock.elapsed(),
            task.spec
                .budget_usd
                .map(|budget| (budget, run_cost(task.spec.auth, run))),
            || match rounds {
                Some(rounds) => Ok(rounds),
                None => self.catalog().map(|c| c.max_runs),
            },
        );
        let (step, time, budget) = match decided {
            Ok(Some(next)) => next,
            Ok(None) => return None,
            Err(warning) => {
                run.result.warnings.push(warning);
                return None;
            }
        };
        if self.cancel_now(&task.spec.task_id, cancel).await {
            let e = MandorError::new(ErrorKind::Cancelled, "cancelled before another run");
            run.result.status = e.kind.status();
            run.result.error = Some(ErrorInfo::from(&e));
            return None;
        }
        match self
            .hand_over(task, run, ladder, write, step, &error, time, budget)
            .await
        {
            Ok(next) => Some(next),
            Err(why) => {
                run.result.warnings.push(why);
                None
            }
        }
    }

    /// Chooses the next worker, puts the worktree back and records `run`. On an error
    /// nothing is recorded yet, so `run` still ends the task in the usual way.
    #[allow(clippy::too_many_arguments)]
    async fn hand_over(
        &self,
        task: &mut Task,
        run: &mut Run,
        ladder: &mut Ladder,
        write: &WriteSlot,
        step: Next,
        error: &ErrorInfo,
        time: Duration,
        budget: Option<f64>,
    ) -> Result<(Turn, AgentEvent), String> {
        let (worker, tier) = worker_of(task.route.as_ref(), &task.spec);
        // `None` when the same worker runs again.
        let next: Option<Routed> = if step == Next::Again {
            None
        } else {
            if !ladder.used.contains(&worker) {
                ladder.used.push(worker.clone());
            }
            Some(
                self.choose_next(task, &ladder.used, tier, step, error.kind)
                    .await?,
            )
        };

        if let Some(wt) = &write.worktree {
            let tree = if step == Next::Again {
                run.checked
                    .as_ref()
                    .and_then(|c| c.tree.as_deref())
                    .ok_or(tr(
                        "the worker's changes could not be kept for another run",
                        "perubahan agen tidak bisa disimpan untuk percobaan berikutnya",
                    ))?
            } else {
                &wt.diff_base
            };
            worktree::reset(wt, tree).await.map_err(|e| e.message)?;
        }
        let run_dir = task.run_dir.clone().unwrap_or_default();
        let number = ladder.number();
        keep_files(&run_dir, number)?;

        // From here the next run is certain. Nothing waits for the user while the task goes
        // on, so this run's error no longer says so.
        let mut error = error.clone();
        if let Some(short) = error.message.strip_suffix("; the changes wait for you") {
            error.message = short.to_string();
        }
        run.result.error = Some(error.clone());
        let earlier = earlier(task.spec.kind, step, &error, run);
        ladder.close_run((worker, tier), &task.spec, run);
        ladder.earlier_of_worker = if step == Next::Again {
            ladder.earlier_of_worker.saturating_add(1)
        } else {
            0
        };
        if let Some(store) = &self.store {
            // Before `next_worker`: the run's worker is read from the task row.
            let result = run.result.clone();
            let record = run.record.clone();
            store
                .call(move |s| s.add_run(&result, &record, number).ok())
                .await;
        }
        drop_files(&run_dir);
        if let Some(next) = next {
            task.spec.cli = next.cli;
            task.spec.model = next.model;
            task.spec.auth = next.auth;
            task.route = Some(next.route);
        }
        // The window that sends input is following the first run only.
        if let Ok(mut slot) = task.live_input.lock() {
            *slot = None;
        }
        // With rounds the worker stays, and the row holds `<provider>/<model>`, which the bare
        // model name would destroy.
        if task.rounds.is_none()
            && let Some(store) = &self.store
        {
            let spec = task.spec.clone();
            let now = rfc3339_utc(now_unix());
            store
                .call(move |s| {
                    s.next_worker(
                        &spec.task_id,
                        spec.cli,
                        spec.model.as_deref(),
                        spec.auth,
                        &now,
                    )
                    .ok()
                })
                .await;
        }
        // Best effort, like `result.json`: the run itself uses the spec in memory.
        let _ = task.save_spec(&run_dir);

        let event = AgentEvent::NextRun {
            number: ladder.number(),
            worker: worker_of(task.route.as_ref(), &task.spec).0,
            cli: task.spec.cli,
            model: task.spec.model_label(),
            auth: task.spec.auth,
            reason: one_line(&error.message),
        };
        Ok((
            Turn {
                earlier,
                time,
                budget,
            },
            event,
        ))
    }

    async fn choose_next(
        &self,
        task: &Task,
        used: &[String],
        failed_tier: u8,
        step: Next,
        error: ErrorKind,
    ) -> Result<Routed, String> {
        let runner = self.clone();
        let used = used.to_vec();
        let kind = task.spec.kind;
        let allow_experimental = task.allow_experimental;
        let spending = task.spending;
        let other_than = ladder::other_cli_first(error).then_some(task.spec.cli);
        let min_tier = if step == Next::Above {
            failed_tier.saturating_add(1)
        } else {
            failed_tier
        };
        tokio::task::spawn_blocking(move || {
            runner.next_worker(
                kind,
                min_tier,
                &used,
                other_than,
                allow_experimental,
                spending,
            )
        })
        .await
        .map_err(|e| format!("could not choose another worker: {e}"))?
        .map_err(|e| {
            if e.kind == ErrorKind::NoWorker && spending == Default::default() {
                "no other worker in the catalog can take over".into()
            } else {
                e.message
            }
        })
    }
}

/// The name and tier of the worker that has the task: those of its route, or, for a named
/// worker, its CLI's name and tier 0.
fn worker_of(route: Option<&Route>, spec: &TaskSpec) -> (String, u8) {
    route.map_or_else(|| (spec.cli.to_string(), 0), |r| (r.worker.clone(), r.tier))
}

/// A hash of the check output in `logs`, reduced to what two runs can be compared by. It only
/// lives in this process. `None` when a log is too large or cannot be read, or nothing is left.
fn output_hash(run_dir: &Path, logs: [&str; 2]) -> Option<u64> {
    let mut output = String::new();
    for name in logs {
        let path = run_dir.join(name);
        if fs::metadata(&path).ok()?.len() > MAX_COMPARED_LOG {
            return None;
        }
        output.push_str(&String::from_utf8_lossy(&fs::read(&path).ok()?));
        output.push('\n');
    }
    let mut hasher = DefaultHasher::new();
    ladder::comparable(&output)?.hash(&mut hasher);
    Some(hasher.finish())
}

/// What the next worker is told about the run that failed.
fn earlier(kind: TaskKind, step: Next, error: &ErrorInfo, run: &Run) -> Earlier {
    Earlier {
        problem: error.message.clone(),
        output: run
            .checked
            .as_ref()
            .and_then(|c| c.outcome.accept.as_ref())
            .filter(|a| !a.passed)
            .map(|a| a.output_tail.clone()),
        changes: if kind.is_read_only() {
            EarlierChanges::ReadOnly
        } else if step == Next::Again {
            EarlierChanges::Kept
        } else {
            EarlierChanges::Removed
        },
    }
}

fn one_line(text: &str) -> String {
    text.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

/// Copies the files of run `number` to their own folder.
fn keep_files(run_dir: &Path, number: u32) -> Result<(), String> {
    let folder = run_dir.join(format!("run-{number}"));
    let failed = |e: std::io::Error| format!("cannot keep the files of run {number}: {e}");
    fs::create_dir_all(&folder).map_err(failed)?;
    for name in RUN_FILES {
        let from = run_dir.join(name);
        if from.exists() {
            fs::copy(&from, folder.join(name)).map_err(failed)?;
        }
    }
    Ok(())
}

/// Removes the files that were kept, so what is at the top is never an older run's.
/// `spec.json` stays: it is written again for the next run.
fn drop_files(run_dir: &Path) {
    for name in RUN_FILES.iter().filter(|n| **n != "spec.json") {
        let _ = fs::remove_file(run_dir.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandor_core::{CliId, Usage};

    fn run(stop: Option<&'static str>, cost_usd: Option<f64>) -> Run {
        Run {
            result: WorkerResult {
                schema: mandor_core::result::RESULT_SCHEMA.into(),
                task_id: "T".into(),
                cli: CliId::Codex,
                model: None,
                auth_mode: AuthMode::ApiKey,
                status: mandor_core::RunStatus::Ok,
                error: None,
                summary: String::new(),
                summary_source: mandor_core::SummarySource::None,
                final_text: None,
                session_id: None,
                files_changed: vec![],
                warnings: vec![],
                usage: Usage {
                    cost_usd,
                    ..Usage::default()
                },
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
            },
            record: RunRecord {
                stop,
                ..RunRecord::default()
            },
            checked: None,
            duration: Duration::ZERO,
        }
    }

    #[test]
    fn what_is_left_of_a_budget() {
        let paid = run_cost(AuthMode::ApiKey, &run(Some("exited"), Some(0.25)));
        let subscription = run_cost(AuthMode::Subscription, &run(Some("exited"), None));
        let never_started = run_cost(AuthMode::ApiKey, &run(None, None));
        let unknown = run_cost(AuthMode::ApiKey, &run(Some("exited"), None));
        assert_eq!(
            (paid, subscription, never_started, unknown),
            (Some(0.25), Some(0.0), Some(0.0), None)
        );

        assert_eq!(
            budget_left(1.0, &[paid, subscription], never_started, 3),
            Ok(0.75)
        );
        let used_up = Err("the budget is used up".to_string());
        assert_eq!(budget_left(0.25, &[subscription], paid, 2), used_up);
        assert_eq!(budget_left(0.1, &[], paid, 1), used_up);
        let why = budget_left(1.0, &[paid], unknown, 2).expect_err("unknown");
        assert!(why.starts_with("the cost of run 2 is unknown"), "{why}");
    }

    #[test]
    fn only_an_unfinished_api_key_run_over_its_budget_is_stopped() {
        let mut spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Explore);
        spec.auth = AuthMode::ApiKey;
        spec.budget_usd = Some(1.0);
        let price = Some(Price {
            input: 1.25,
            output: 10.0,
            cached_input: None,
        });
        let mut decoded = Decoded::default();
        let step = AgentEvent::Usage {
            usage: Usage {
                input_tokens: Some(500_000),
                output_tokens: Some(0),
                ..Usage::default()
            },
            cumulative: false,
        };
        decoded.apply(&step);
        assert!(!over_budget(&spec, price, &decoded));
        decoded.apply(&step);
        assert!(over_budget(&spec, price, &decoded));
        assert!(!over_budget(&spec, None, &decoded));

        let mut subscription = spec.clone();
        subscription.auth = AuthMode::Subscription;
        assert!(!over_budget(&subscription, price, &decoded));

        // The usage and the answer can come on one line.
        decoded.apply(&AgentEvent::Final {
            text: "done".into(),
            is_error: false,
        });
        assert!(!over_budget(&spec, price, &decoded));
    }
}
