//! The usage report (`mandor usage`, the Pemakaian page): what the worker runs used, per
//! model, CLI, local day and task, from the `usage` rows of `state.db`.
//!
//! Tokens are split the same way for every CLI before they are added (see
//! `mandor_core::TokenSplit`). A run counts once per group, however many models it used,
//! and a group says how many of its runs reported no tokens and how many no cost.
//! Nothing is guessed: a missing number stays missing.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use mandor_core::{
    ApplyMode, ApplyState, CliId, ErrorKind, MandorError, RunStatus, TokenSplit, Ymd,
};
use mandor_store::{Store, UsageRow};
use serde::Serialize;

use crate::Runner;

/// Schema name of the report (`mandor usage --json`).
pub const USAGE_SCHEMA: &str = "mandor.usage/v0";

/// Tasks listed in a report.
pub const USAGE_TASKS: usize = 20;

/// The days a report covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsagePeriod {
    /// Today and the days before it, `n` in all.
    LastDays(u32),
    /// From this local day on.
    Since(Ymd),
    /// Every run on record.
    All,
}

/// Sums over a group of runs. Counts are runs; the rest are `None` when nothing was reported.
#[derive(Debug, Clone, Serialize)]
pub struct UsageSum {
    pub runs: u64,
    pub runs_without_tokens: u64,
    pub total_tokens: Option<u64>,
    pub input_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub cost_usd: Option<f64>,
    pub runs_without_cost: u64,
}

/// The whole report.
#[derive(Debug, Clone, Serialize)]
pub struct UsageReport {
    pub schema: &'static str,
    /// The first local day covered, `None` for all of it.
    pub since: Option<String>,
    /// Today, a local day.
    pub until: String,
    pub total: UsageSum,
    pub models: Vec<ModelRow>,
    pub clis: Vec<CliRow>,
    pub days: Vec<DayRow>,
    pub tasks: Vec<TaskUsage>,
    pub scorecard: Vec<ScorecardRow>,
}

/// Finished tasks grouped by the last worker and its reported model set. Patch counts
/// describe the current write records, not an action history.
#[derive(Debug, Clone, Serialize)]
pub struct ScorecardRow {
    pub cli: CliId,
    pub models: Vec<String>,
    pub auth_mode: String,
    pub tasks: u64,
    pub succeeded: u64,
    pub write_tasks: u64,
    pub missing_records: u64,
    pub patches: u64,
    pub accepted: u64,
    pub auto_applied: u64,
    pub undone: u64,
    pub discarded: u64,
    /// Includes conflicts waiting for a decision.
    pub pending: u64,
    /// In-period spend on all writing tasks, including retries, or None if incomplete.
    pub write_cost_usd: Option<f64>,
    /// Only manual acceptances count in the denominator.
    pub cost_per_accepted_usd: Option<f64>,
}

/// One model of one CLI and login mode. `model` is `None` when the run did not report one.
#[derive(Debug, Clone, Serialize)]
pub struct ModelRow {
    #[serde(flatten)]
    pub sum: UsageSum,
    pub cli: CliId,
    pub name: &'static str,
    pub model: Option<String>,
    pub auth_mode: String,
}

/// One CLI and login mode.
#[derive(Debug, Clone, Serialize)]
pub struct CliRow {
    #[serde(flatten)]
    pub sum: UsageSum,
    pub cli: CliId,
    pub name: &'static str,
    pub auth_mode: String,
}

/// One local day, with the total of each CLI that ran on it.
#[derive(Debug, Clone, Serialize)]
pub struct DayRow {
    #[serde(flatten)]
    pub sum: UsageSum,
    pub day: String,
    pub clis: Vec<CliTokens>,
}

/// The tokens of one CLI on one day.
#[derive(Debug, Clone, Serialize)]
pub struct CliTokens {
    pub cli: CliId,
    pub total_tokens: Option<u64>,
}

/// One of the largest tasks of the period.
#[derive(Debug, Clone, Serialize)]
pub struct TaskUsage {
    #[serde(flatten)]
    pub sum: UsageSum,
    pub task_id: String,
    pub cli: CliId,
    pub name: &'static str,
    /// The reported model names, sorted and without repeats.
    pub models: Vec<String>,
    pub auth_mode: String,
    /// The local day the task's run ended on.
    pub day: String,
    pub kind: String,
    pub goal: String,
    pub cwd: String,
    pub state: String,
}

impl Runner {
    /// The usage of the runs in `period`, up to today (the computer's local day).
    pub fn usage_report(&self, period: UsagePeriod) -> Result<UsageReport, MandorError> {
        let Some(store) = &self.store else {
            let reason = self.store_warning().map_or_else(
                || format!("cannot find a data folder; set {}", crate::DATA_DIR_VAR),
                str::to_string,
            );
            return Err(MandorError::new(ErrorKind::Io, reason));
        };
        let now = crate::now_unix();
        let (mut report, groups) = store
            .call_sync(|s| Some(build(s, period, now)))
            .unwrap_or_else(|| Err(MandorError::new(ErrorKind::Io, "state.db is not available")))?;
        // Do not hold the shared database lock while reading write.json files.
        report.scorecard = groups.into_iter().map(|g| g.finish(self)).collect();
        Ok(report)
    }
}

/// Reads the rows of the period and adds them up. Runs on the store's thread.
fn build(
    store: &Store,
    period: UsagePeriod,
    now: i64,
) -> Result<(UsageReport, Vec<ScoreGroup>), MandorError> {
    let until_text = store.local_day(now).map_err(io_err)?;
    let until = Ymd::parse(&until_text)
        .ok_or_else(|| MandorError::new(ErrorKind::Io, format!("bad local day {until_text:?}")))?;
    let since = match period {
        UsagePeriod::LastDays(n) => {
            let back = i64::from(n.max(1) - 1);
            Some(Ymd::from_days_since_epoch(until.days_since_epoch() - back))
        }
        UsagePeriod::Since(day) => Some(day),
        UsagePeriod::All => None,
    };
    let since_text = since.map(|d| d.to_string());
    let rows = store.usage_rows(since_text.as_deref()).map_err(io_err)?;

    let mut total = Acc::default();
    let mut models = BTreeMap::new();
    let mut clis = BTreeMap::new();
    let mut days: BTreeMap<String, DayGroup> = BTreeMap::new();
    let mut tasks: BTreeMap<&str, TaskGroup<'_>> = BTreeMap::new();
    for row in &rows {
        // A row of a CLI this build does not know is left out everywhere, so the parts
        // still add up to the total.
        let Some(cli) = parse_cli(&row.cli) else {
            continue;
        };
        // The computer's clock was ahead when the run was recorded: a day after today is
        // not part of "the last n days". `Since` and `All` keep it.
        if matches!(period, UsagePeriod::LastDays(_)) && row.day.as_str() > until_text.as_str() {
            continue;
        }
        total.add(cli, row);
        let model_key = (cli.as_str(), row.model.clone(), row.auth_mode.clone());
        bump(&mut models, model_key, cli, row);
        bump(&mut clis, (cli.as_str(), row.auth_mode.clone()), cli, row);

        let day = days.entry(row.day.clone()).or_default();
        day.all.add(cli, row);
        bump(&mut day.clis, cli.as_str(), cli, row);

        let task = tasks.entry(&row.task_id).or_insert_with(|| TaskGroup {
            cli,
            last: row,
            day: &row.day,
            models: BTreeSet::new(),
            earlier_models: BTreeSet::new(),
            missing_cost: false,
            acc: Acc::default(),
        });
        // Rows come oldest first, so the task ends up with the worker that has it at the end,
        // as `mandor result` shows it. The day stays that of the first run.
        if task.last.run_id != row.run_id {
            task.earlier_models.append(&mut task.models);
        }
        task.cli = cli;
        task.last = row;
        task.missing_cost |= row.usage.cost_usd.is_none();
        task.acc.add(cli, row);
        if let Some(model) = &row.model {
            task.models.insert(model);
        }
    }

    let mut model_rows: Vec<ModelRow> = models
        .into_iter()
        .map(|((_, model, auth_mode), (cli, acc))| ModelRow {
            sum: acc.finish(),
            cli,
            name: cli.display_name(),
            model,
            auth_mode,
        })
        .collect();
    model_rows.sort_by(|a, b| {
        by_tokens(a.sum.total_tokens, b.sum.total_tokens)
            .then_with(|| a.cli.as_str().cmp(b.cli.as_str()))
            .then_with(|| a.model.cmp(&b.model))
            .then_with(|| a.auth_mode.cmp(&b.auth_mode))
    });

    let mut cli_rows: Vec<CliRow> = clis
        .into_iter()
        .map(|((_, auth_mode), (cli, acc))| CliRow {
            sum: acc.finish(),
            cli,
            name: cli.display_name(),
            auth_mode,
        })
        .collect();
    cli_rows.sort_by(|a, b| {
        by_tokens(a.sum.total_tokens, b.sum.total_tokens)
            .then_with(|| a.cli.as_str().cmp(b.cli.as_str()))
            .then_with(|| a.auth_mode.cmp(&b.auth_mode))
    });

    // Oldest day first; the CLIs of a day in `CliId::ALL` order.
    let day_rows: Vec<DayRow> = days
        .into_iter()
        .map(|(day, group)| {
            let mut clis: Vec<CliTokens> = group
                .clis
                .into_values()
                .map(|(cli, acc)| CliTokens {
                    cli,
                    total_tokens: acc.finish().total_tokens,
                })
                .collect();
            clis.sort_by_key(|c| CliId::ALL.iter().position(|x| *x == c.cli));
            DayRow {
                sum: group.all.finish(),
                day,
                clis,
            }
        })
        .collect();

    // A retry or a run that reported several models must not earn several outcomes.
    let mut groups = BTreeMap::new();
    for (&id, task) in &tasks {
        let Some((kind, status)) = task.last.finished_task else {
            continue;
        };
        let key = (task.cli.as_str(), &task.models, &task.last.auth_mode);
        let group = groups.entry(key).or_insert_with(|| ScoreGroup::new(task));
        group.row.tasks += 1;
        group.row.succeeded += u64::from(status == RunStatus::Ok);
        if !kind.is_read_only() {
            group.write_ids.push(id.to_owned());
            // Acc.cost alone may be a partial sum, even within a single multi-model run.
            group.row.write_cost_usd = match (group.row.write_cost_usd, task.acc.cost) {
                (Some(sum), Some(cost)) if !task.missing_cost => Some(sum + cost),
                _ => None,
            };
        }
    }
    let groups = groups.into_values().collect();
    let mut task_rows: Vec<_> = tasks.into_iter().collect();
    task_rows.sort_by(|(id_a, a), (id_b, b)| {
        by_tokens(a.acc.total(), b.acc.total()).then_with(|| id_a.cmp(id_b))
    });
    let mut task_out = Vec::new();
    for (task_id, group) in task_rows.into_iter().take(USAGE_TASKS) {
        // The task's row gives its kind, goal, folder and state. Without one, they are empty.
        let row = store.get_task(task_id).map_err(io_err)?;
        let (kind, goal, cwd, state) = match row {
            Some(r) => (r.kind, r.goal_preview, r.cwd, r.state.as_str().to_string()),
            None => (String::new(), String::new(), String::new(), String::new()),
        };
        task_out.push(TaskUsage {
            sum: group.acc.finish(),
            task_id: task_id.to_owned(),
            cli: group.cli,
            name: group.cli.display_name(),
            models: group
                .models
                .union(&group.earlier_models)
                .map(|s| (*s).to_owned())
                .collect(),
            auth_mode: group.last.auth_mode.clone(),
            day: group.day.to_owned(),
            kind,
            goal,
            cwd,
            state,
        });
    }

    Ok((
        UsageReport {
            schema: USAGE_SCHEMA,
            since: since_text,
            until: until_text,
            total: total.finish(),
            models: model_rows,
            clis: cli_rows,
            days: day_rows,
            tasks: task_out,
            scorecard: Vec::new(),
        },
        groups,
    ))
}

/// The sums of one group, kept until the group is finished.
#[derive(Debug, Default)]
struct Acc {
    split: TokenSplit,
    cost: Option<f64>,
    runs: HashSet<i64>,
    with_tokens: HashSet<i64>,
    with_cost: HashSet<i64>,
}

impl Acc {
    /// Adds one usage row of `cli`. A run with several rows in the group counts once.
    fn add(&mut self, cli: CliId, row: &UsageRow) {
        self.runs.insert(row.run_id);
        let split = TokenSplit::of(cli, &row.usage);
        if split.total().is_some() {
            self.with_tokens.insert(row.run_id);
        }
        self.split.add(&split);
        if let Some(cost) = row.usage.cost_usd {
            self.with_cost.insert(row.run_id);
            self.cost = Some(self.cost.unwrap_or(0.0) + cost);
        }
    }

    /// The total tokens so far, `None` when nothing was reported.
    fn total(&self) -> Option<u64> {
        self.split.total()
    }

    fn finish(self) -> UsageSum {
        UsageSum {
            runs: count(self.runs.len()),
            runs_without_tokens: count(self.runs.difference(&self.with_tokens).count()),
            total_tokens: self.split.total(),
            input_tokens: self.split.input,
            cache_read_tokens: self.split.cache_read,
            cache_write_tokens: self.split.cache_write,
            output_tokens: self.split.output,
            reasoning_tokens: self.split.reasoning,
            cost_usd: self.cost,
            runs_without_cost: count(self.runs.difference(&self.with_cost).count()),
        }
    }
}

#[derive(Debug, Default)]
struct DayGroup {
    all: Acc,
    clis: BTreeMap<&'static str, (CliId, Acc)>,
}

#[derive(Debug)]
struct TaskGroup<'a> {
    cli: CliId,
    last: &'a UsageRow,
    day: &'a str,
    models: BTreeSet<&'a str>,
    earlier_models: BTreeSet<&'a str>,
    missing_cost: bool,
    acc: Acc,
}

struct ScoreGroup {
    row: ScorecardRow,
    write_ids: Vec<String>,
}

impl ScoreGroup {
    fn new(task: &TaskGroup<'_>) -> Self {
        Self {
            row: ScorecardRow {
                cli: task.cli,
                models: task.models.iter().map(|s| (*s).to_owned()).collect(),
                auth_mode: task.last.auth_mode.clone(),
                tasks: 0,
                succeeded: 0,
                write_tasks: 0,
                missing_records: 0,
                patches: 0,
                accepted: 0,
                auto_applied: 0,
                undone: 0,
                discarded: 0,
                pending: 0,
                write_cost_usd: Some(0.0),
                cost_per_accepted_usd: None,
            },
            write_ids: Vec::new(),
        }
    }

    fn finish(mut self, runner: &Runner) -> ScorecardRow {
        let row = &mut self.row;
        row.write_tasks = count(self.write_ids.len());
        if self.write_ids.is_empty() {
            row.write_cost_usd = None;
        }
        for id in self.write_ids {
            let Some(w) = runner.write_record(&id) else {
                row.missing_records += 1;
                continue;
            };
            match w.state {
                ApplyState::NoChanges => continue,
                ApplyState::Applied if w.apply_mode == ApplyMode::Manual || w.held.is_some() => {
                    row.accepted += 1
                }
                ApplyState::Applied => row.auto_applied += 1,
                ApplyState::Undone => row.undone += 1,
                ApplyState::Discarded => row.discarded += 1,
                ApplyState::Pending | ApplyState::Conflict => row.pending += 1,
            }
            row.patches += 1;
        }
        if row.accepted > 0 {
            row.cost_per_accepted_usd = row.write_cost_usd.map(|sum| sum / row.accepted as f64);
        }
        self.row
    }
}

/// Adds a row to the group under `key`, which keeps the CLI it was first seen with.
fn bump<K: Ord>(map: &mut BTreeMap<K, (CliId, Acc)>, key: K, cli: CliId, row: &UsageRow) {
    map.entry(key)
        .or_insert_with(|| (cli, Acc::default()))
        .1
        .add(cli, row);
}

fn parse_cli(text: &str) -> Option<CliId> {
    CliId::ALL.iter().copied().find(|c| c.as_str() == text)
}

/// Total tokens descending, with unknown (`None`) last.
fn by_tokens(a: Option<u64>, b: Option<u64>) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => y.cmp(&x),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

fn io_err(e: impl std::fmt::Display) -> MandorError {
    MandorError::new(ErrorKind::Io, e.to_string())
}

#[cfg(test)]
mod tests {
    use mandor_core::event::{CostSource, Usage};
    use mandor_core::result::RESULT_SCHEMA;
    use mandor_core::{
        AuthMode, ErrorKind, ModelUsage, RunStatus, SummarySource, TaskKind, WorkerResult, Ymd,
    };
    use mandor_store::{NewTask, Origin, RunRecord, Store};

    use super::*;
    use crate::{DATA_DIR_VAR, STATE_DB};
    use mandor_adapters::HostEnv;

    fn tok(
        input: Option<u64>,
        output: Option<u64>,
        read: Option<u64>,
        write: Option<u64>,
        reasoning: Option<u64>,
        cost: Option<f64>,
    ) -> Usage {
        Usage {
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: read,
            cache_write_tokens: write,
            reasoning_tokens: reasoning,
            cost_usd: cost,
            cost_source: if cost.is_some() {
                CostSource::Reported
            } else {
                CostSource::Unknown
            },
        }
    }

    /// A finished run at 12:00 UTC on `day`, with one usage entry per model.
    fn run(
        task_id: &str,
        cli: CliId,
        auth: AuthMode,
        day: &str,
        models: Vec<(&str, Usage)>,
    ) -> WorkerResult {
        let at = format!("{day}T12:00:00Z");
        WorkerResult {
            schema: RESULT_SCHEMA.into(),
            task_id: task_id.into(),
            cli,
            model: None,
            auth_mode: auth,
            status: RunStatus::Ok,
            error: None,
            summary: String::new(),
            summary_source: SummarySource::None,
            final_text: None,
            session_id: None,
            files_changed: vec![],
            warnings: vec![],
            usage: Usage::default(),
            usage_by_model: models
                .into_iter()
                .map(|(model, usage)| ModelUsage {
                    model: model.into(),
                    usage,
                })
                .collect(),
            exit: None,
            started_at: at.clone(),
            finished_at: at,
            duration_ms: 0,
            write: None,
            route: None,
            attempts: vec![],
            total_cost_usd: None,
            provider: None,
            receipt: None,
        }
    }

    /// Writes the runs into `state.db` under `dir`, then drops the store.
    fn seed(dir: &std::path::Path, runs: &[WorkerResult]) {
        seed_kind(dir, runs, TaskKind::Review);
    }

    fn seed_kind(dir: &std::path::Path, runs: &[WorkerResult], kind: TaskKind) {
        let mut store = Store::open(&dir.join(STATE_DB)).expect("open");
        for r in runs {
            store
                .insert_task(&NewTask {
                    task_id: &r.task_id,
                    origin: Origin::Run,
                    created_at: &r.started_at,
                    created_unix: 0,
                    kind,
                    cli: r.cli,
                    model: None,
                    auth_mode: r.auth_mode,
                    cwd: "/repo",
                    goal: &format!("goal of {}", r.task_id),
                    run_dir: "/data/runs",
                    owner_pid: std::process::id(),
                    timeout_ms: 900_000,
                })
                .expect("insert");
            // Usage rows are written only for a run that stopped (`stop` is set).
            let run = RunRecord {
                stop: Some("exited"),
                ..RunRecord::default()
            };
            store.finish(r, &run).expect("finish");
        }
    }

    fn save_patch(
        dir: &std::path::Path,
        id: &str,
        state: ApplyState,
        mode: ApplyMode,
        held: Option<mandor_core::write::HoldReason>,
    ) {
        let folder = dir.join(crate::RUNS_DIR).join(id);
        std::fs::create_dir_all(&folder).expect("task folder");
        let write = mandor_core::WriteOutcome {
            schema: mandor_core::write::WRITE_SCHEMA.into(),
            left_out: vec![],
            apply_mode: mode,
            state,
            held,
            scope: vec![],
            base: String::new(),
            repo_root: String::new(),
            prefix: String::new(),
            files: vec![],
            accept: None,
            setup: None,
            updated_at: None,
            note: None,
            conflicts: vec![],
            committed: None,
        };
        crate::write_json(&folder.join(crate::WRITE_FILE), &write).expect("save write");
    }

    fn runner_for(dir: &std::path::Path) -> Runner {
        Runner::new(HostEnv::from_pairs([(
            DATA_DIR_VAR,
            dir.to_string_lossy().into_owned(),
        )]))
    }

    /// Claude (two models, API key), Codex (API key), Codex on a subscription that reported
    /// nothing, and an older Claude run on 2026-12-10.
    fn fixture() -> Vec<WorkerResult> {
        let day = "2026-12-21";
        vec![
            run(
                "task-a",
                CliId::Claude,
                AuthMode::ApiKey,
                day,
                vec![
                    // claude-sonnet: 1200 + 9000 + 300 + 210 = 10710
                    (
                        "claude-sonnet-4-5",
                        tok(
                            Some(1200),
                            Some(210),
                            Some(9000),
                            Some(300),
                            None,
                            Some(0.0123),
                        ),
                    ),
                    // claude-haiku: 2500 + 100 = 2600
                    (
                        "claude-haiku-4-5",
                        tok(Some(2500), Some(100), Some(0), Some(0), None, Some(0.0030)),
                    ),
                ],
            ),
            run(
                "task-b",
                CliId::Codex,
                AuthMode::ApiKey,
                day,
                // Codex input includes the cache: 18200 - 12000 = 6200; 6200 + 12000 + 640 = 18840
                vec![(
                    "gpt-x",
                    tok(Some(18200), Some(640), Some(12000), None, Some(210), None),
                )],
            ),
            run("task-c", CliId::Codex, AuthMode::Subscription, day, vec![]),
            run(
                "task-old",
                CliId::Claude,
                AuthMode::ApiKey,
                "2026-12-10",
                vec![(
                    "claude-sonnet-4-5",
                    tok(Some(100), Some(50), None, None, None, None),
                )],
            ),
        ]
    }

    #[test]
    fn sums_split_per_cli_and_keep_api_key_apart_from_subscription() {
        let dir = tempfile::tempdir().expect("tempdir");
        seed(dir.path(), &fixture());
        let report = runner_for(dir.path())
            .usage_report(UsagePeriod::Since(Ymd::new(2026, 12, 20)))
            .expect("report");

        assert_eq!(report.schema, USAGE_SCHEMA);
        assert_eq!(report.since.as_deref(), Some("2026-12-20"));
        assert_eq!(report.total.runs, 3);
        assert_eq!(report.total.runs_without_tokens, 1);
        assert_eq!(report.total.total_tokens, Some(32150));
        assert_eq!(report.total.input_tokens, Some(9900));
        assert_eq!(report.total.cache_read_tokens, Some(21000));
        assert_eq!(report.total.cache_write_tokens, Some(300));
        assert_eq!(report.total.output_tokens, Some(950));
        assert_eq!(report.total.reasoning_tokens, Some(210));
        assert_eq!(report.total.runs_without_cost, 2);
        assert_eq!(report.scorecard.iter().map(|s| s.tasks).sum::<u64>(), 3);
        assert!(report.scorecard.iter().all(|s| s.write_tasks == 0
            && s.write_cost_usd.is_none()
            && s.cost_per_accepted_usd.is_none()));
        let cost = report.total.cost_usd.expect("cost");
        assert!((cost - 0.0153).abs() < 1e-9, "{cost}");

        // Codex on an API key and Codex on a subscription are separate rows.
        assert_eq!(report.clis.len(), 3);
        let codex_api = report
            .clis
            .iter()
            .find(|c| c.cli == CliId::Codex && c.auth_mode == "api_key")
            .expect("codex api row");
        assert_eq!(codex_api.sum.input_tokens, Some(6200));
        assert_eq!(codex_api.sum.total_tokens, Some(18840));
        let codex_sub = report
            .clis
            .iter()
            .find(|c| c.cli == CliId::Codex && c.auth_mode == "subscription")
            .expect("codex subscription row");
        assert_eq!(codex_sub.sum.total_tokens, None);
        assert_eq!(codex_sub.sum.runs_without_tokens, 1);
        // Unknown tokens sort last.
        assert_eq!(
            report.clis.last().map(|c| c.auth_mode.as_str()),
            Some("subscription")
        );

        // Models: the two Claude models of one run count the run once in the CLI row.
        let claude = report
            .clis
            .iter()
            .find(|c| c.cli == CliId::Claude)
            .expect("claude row");
        assert_eq!(claude.sum.runs, 1);
        assert_eq!(claude.sum.total_tokens, Some(13310));
        assert_eq!(report.models.len(), 4);
        assert_eq!(report.models[0].model.as_deref(), Some("gpt-x"));
        assert_eq!(report.models[1].model.as_deref(), Some("claude-sonnet-4-5"));
        assert_eq!(report.models[2].model.as_deref(), Some("claude-haiku-4-5"));

        assert_eq!(report.days.len(), 1);
        assert_eq!(report.days[0].day, "2026-12-21");
        assert_eq!(report.days[0].sum.total_tokens, Some(32150));
        let day_clis: Vec<CliId> = report.days[0].clis.iter().map(|c| c.cli).collect();
        assert_eq!(day_clis, vec![CliId::Claude, CliId::Codex]);

        // Tasks: most tokens first, the task without tokens last.
        let ids: Vec<&str> = report.tasks.iter().map(|t| t.task_id.as_str()).collect();
        assert_eq!(ids, vec!["task-b", "task-a", "task-c"]);
        assert_eq!(
            report.tasks[1].models,
            vec!["claude-haiku-4-5", "claude-sonnet-4-5"]
        );
        assert_eq!(report.tasks[0].goal, "goal of task-b");
        assert!(!report.tasks[0].state.is_empty());
    }

    #[test]
    fn scorecard_tracks_current_patches_beyond_the_largest_tasks() {
        use mandor_core::write::HoldReason;
        let dir = tempfile::tempdir().expect("tempdir");
        let mut runs = Vec::new();
        for i in 0..=USAGE_TASKS {
            let id = format!("{i:026}");
            let mut result = run(
                &id,
                CliId::Claude,
                AuthMode::ApiKey,
                "2026-12-21",
                vec![
                    ("sonnet", tok(Some(20), None, None, None, None, Some(0.75))),
                    ("haiku", tok(Some(1), None, None, None, None, Some(0.25))),
                ],
            );
            let (state, mode, held) = match i {
                0 => (ApplyState::Applied, ApplyMode::Auto, None),
                1 => (ApplyState::Undone, ApplyMode::Auto, None),
                2 => (ApplyState::Discarded, ApplyMode::Manual, None),
                3 => (ApplyState::Pending, ApplyMode::Manual, None),
                4 => (ApplyState::Conflict, ApplyMode::Auto, None),
                5 => {
                    result.status = RunStatus::Failed;
                    (
                        ApplyState::Applied,
                        ApplyMode::Auto,
                        Some(HoldReason::WorkerFailed),
                    )
                }
                USAGE_TASKS => (ApplyState::Applied, ApplyMode::Manual, None),
                _ => (ApplyState::NoChanges, ApplyMode::Auto, None),
            };
            save_patch(dir.path(), &id, state, mode, held);
            runs.push(result);
        }
        seed_kind(dir.path(), &runs, TaskKind::Edit);
        let runner = runner_for(dir.path());
        let report = runner.usage_report(UsagePeriod::All).expect("all");
        assert_eq!(report.tasks.len(), USAGE_TASKS);
        assert_eq!(report.scorecard.len(), 1);
        let score = &report.scorecard[0];
        assert_eq!(score.models, ["haiku", "sonnet"]);
        assert_eq!((score.tasks, score.succeeded), (21, 20));
        assert_eq!((score.write_tasks, score.patches), (21, 7));
        assert_eq!((score.accepted, score.auto_applied), (2, 1));
        assert_eq!((score.undone, score.discarded, score.pending), (1, 1, 2));
        assert_eq!(score.cost_per_accepted_usd, Some(10.5));

        save_patch(
            dir.path(),
            &runs[USAGE_TASKS].task_id,
            ApplyState::Undone,
            ApplyMode::Manual,
            None,
        );
        let updated = runner.usage_report(UsagePeriod::All).expect("after undo");
        let score = &updated.scorecard[0];
        assert_eq!((score.accepted, score.undone), (1, 2));
        assert_eq!(score.cost_per_accepted_usd, Some(21.0));
    }

    #[test]
    fn scorecard_rejects_partial_costs_and_keeps_logins_apart() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut runs = Vec::new();
        for (i, auth) in [AuthMode::ApiKey, AuthMode::ApiKey, AuthMode::Subscription]
            .into_iter()
            .enumerate()
        {
            let id = format!("{i:026}");
            let mut result = run(
                &id,
                CliId::Codex,
                auth,
                "2026-12-21",
                vec![
                    ("a", tok(None, None, None, None, None, Some(1.0))),
                    (
                        "b",
                        tok(None, None, None, None, None, (i != 1).then_some(1.0)),
                    ),
                ],
            );
            if i == 1 {
                result.status = RunStatus::Failed;
            } else {
                save_patch(
                    dir.path(),
                    &id,
                    ApplyState::Applied,
                    ApplyMode::Manual,
                    None,
                );
            }
            runs.push(result);
        }
        seed_kind(dir.path(), &runs, TaskKind::Test);
        let report = runner_for(dir.path())
            .usage_report(UsagePeriod::All)
            .expect("report");
        assert_eq!(report.scorecard.len(), 2);
        let api = &report.scorecard[0];
        assert_eq!(api.auth_mode, "api_key");
        assert_eq!((api.tasks, api.accepted, api.missing_records), (2, 1, 1));
        assert_eq!(api.write_cost_usd, None);
        assert_eq!(api.cost_per_accepted_usd, None);
        let sub = &report.scorecard[1];
        assert_eq!(sub.auth_mode, "subscription");
        assert_eq!(sub.cost_per_accepted_usd, Some(2.0));
    }

    #[test]
    fn a_task_that_moved_is_labelled_with_its_last_worker() {
        let dir = tempfile::tempdir().expect("tempdir");
        let tokens = || tok(Some(10), Some(5), None, None, None, Some(0.5));
        let id = "00000000000000000000000001";
        let mut first = run(
            id,
            CliId::Claude,
            AuthMode::ApiKey,
            "2026-12-20",
            vec![("claude-haiku-4-5", tokens())],
        );
        first.status = RunStatus::Failed;
        let second = run(
            id,
            CliId::Codex,
            AuthMode::Subscription,
            "2026-12-21",
            vec![("gpt-x", tokens())],
        );
        {
            let mut store = Store::open(&dir.path().join(STATE_DB)).expect("open");
            store
                .insert_task(&NewTask {
                    task_id: id,
                    origin: Origin::Run,
                    created_at: &first.started_at,
                    created_unix: 0,
                    kind: TaskKind::Edit,
                    cli: first.cli,
                    model: None,
                    auth_mode: first.auth_mode,
                    cwd: "/repo",
                    goal: "goal",
                    run_dir: "/data/runs",
                    owner_pid: std::process::id(),
                    timeout_ms: 900_000,
                })
                .expect("insert");
            let record = RunRecord {
                stop: Some("exited"),
                ..RunRecord::default()
            };
            store.add_run(&first, &record, 1).expect("first run");
            store
                .next_worker(id, second.cli, None, second.auth_mode, &second.started_at)
                .expect("next worker");
            store.finish(&second, &record).expect("second run");
        }
        save_patch(dir.path(), id, ApplyState::Applied, ApplyMode::Manual, None);
        let runner = runner_for(dir.path());
        let report = runner.usage_report(UsagePeriod::All).expect("report");
        assert_eq!(report.scorecard.len(), 1);
        let score = &report.scorecard[0];
        assert_eq!(score.cli, CliId::Codex);
        assert_eq!(score.models, ["gpt-x"]);
        assert_eq!((score.tasks, score.succeeded, score.accepted), (1, 1, 1));
        assert_eq!(score.cost_per_accepted_usd, Some(1.0));
        let last_day = Ymd::parse(&report.days[1].day).expect("last local day");
        let since = runner
            .usage_report(UsagePeriod::Since(last_day))
            .expect("since");
        assert_eq!(since.scorecard[0].cost_per_accepted_usd, Some(0.5));
        let task = &report.tasks[0];
        assert_eq!(task.models, ["claude-haiku-4-5", "gpt-x"]);
        assert_eq!(task.cli, CliId::Codex);
        assert_eq!(task.auth_mode, AuthMode::Subscription.as_str());
        assert_eq!(task.day, "2026-12-20");
    }

    #[test]
    fn all_includes_an_older_day_that_since_leaves_out() {
        let dir = tempfile::tempdir().expect("tempdir");
        seed(dir.path(), &fixture());
        let runner = runner_for(dir.path());

        let all = runner.usage_report(UsagePeriod::All).expect("all");
        assert_eq!(all.since, None);
        assert_eq!(all.total.runs, 4);
        assert_eq!(all.days.len(), 2);
        assert_eq!(all.days[0].day, "2026-12-10");
        assert_eq!(all.days[0].sum.total_tokens, Some(150));

        let since = runner
            .usage_report(UsagePeriod::Since(Ymd::new(2026, 12, 20)))
            .expect("since");
        assert_eq!(since.total.runs, 3);
        assert_eq!(since.days.len(), 1);
    }

    #[test]
    fn last_days_counts_back_from_today_and_a_future_date_is_empty() {
        let dir = tempfile::tempdir().expect("tempdir");
        seed(dir.path(), &fixture());
        let runner = runner_for(dir.path());

        let week = runner.usage_report(UsagePeriod::LastDays(7)).expect("week");
        let since = Ymd::parse(week.since.as_deref().expect("since")).expect("since date");
        let until = Ymd::parse(&week.until).expect("until date");
        assert_eq!(since.days_until(until), 6);

        let one = runner.usage_report(UsagePeriod::LastDays(0)).expect("one");
        assert_eq!(one.since.as_deref(), Some(one.until.as_str()));

        let future = runner
            .usage_report(UsagePeriod::Since(Ymd::new(2030, 1, 1)))
            .expect("future");
        assert_eq!(future.total.runs, 0);
        assert!(future.days.is_empty());
        assert!(future.tasks.is_empty());
    }

    #[test]
    fn last_days_leaves_out_a_run_dated_after_today() {
        let dir = tempfile::tempdir().expect("tempdir");
        let future = run(
            "task-future",
            CliId::Claude,
            AuthMode::ApiKey,
            "2099-01-01",
            vec![("m", tok(Some(10), Some(5), None, None, None, None))],
        );
        seed(dir.path(), &[future]);
        let runner = runner_for(dir.path());

        let week = runner.usage_report(UsagePeriod::LastDays(7)).expect("week");
        assert_eq!(week.total.runs, 0);
        assert!(week.scorecard.is_empty());

        let all = runner.usage_report(UsagePeriod::All).expect("all");
        assert_eq!(all.total.runs, 1);
        assert_eq!(all.days[0].day, "2099-01-01");
    }

    #[test]
    fn a_runner_without_a_usable_database_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A folder where the database file should be: the store cannot open.
        std::fs::create_dir_all(dir.path().join(STATE_DB)).expect("mkdir");
        let runner = runner_for(dir.path());
        let warning = runner.store_warning().expect("warning").to_string();

        let err = runner.usage_report(UsagePeriod::All).expect_err("error");
        assert_eq!(err.kind, ErrorKind::Io);
        assert!(err.message.contains(&warning), "{}", err.message);
    }
}
