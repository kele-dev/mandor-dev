//! `mandor usage`: the tokens and cost of worker runs, per model, CLI, day or task.

use std::io::Write;

use clap::{Args, ValueEnum};
use mandor_adapters::HostEnv;
use mandor_core::Ymd;
use mandor_runner::{Runner, USAGE_TASKS, UsagePeriod, UsageReport, UsageSum};

#[derive(Debug, Args)]
pub(crate) struct UsageArgs {
    /// Group the table by model, cli, day or task (the JSON report is the same).
    #[arg(long, value_enum, default_value = "model")]
    pub by: By,

    /// Days to show: `today`, `<n>d` (1 to 3650), `all` or `YYYY-MM-DD`.
    #[arg(long, value_parser = since_period, default_value = "7d")]
    pub since: UsagePeriod,

    /// Print the whole report as JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum By {
    Model,
    Cli,
    Day,
    Task,
}

/// Parses `--since`: `today`, `<n>d` (1 to 3650), `all` or `YYYY-MM-DD`.
pub(crate) fn since_period(s: &str) -> Result<UsagePeriod, String> {
    match s {
        "today" => return Ok(UsagePeriod::LastDays(1)),
        "all" => return Ok(UsagePeriod::All),
        _ => {}
    }
    if let Some(digits) = s.strip_suffix('d') {
        let n = if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            digits.parse::<u32>().ok()
        } else {
            None
        };
        return match n {
            Some(n @ 1..=3650) => Ok(UsagePeriod::LastDays(n)),
            _ => Err(format!("{s:?} must be 1 to 3650 days, like 7d")),
        };
    }
    Ymd::parse(s)
        .map(UsagePeriod::Since)
        .ok_or_else(|| format!("{s:?} is not today, <n>d, all or YYYY-MM-DD"))
}

pub(crate) fn cmd_usage(
    args: &UsageArgs,
    host: HostEnv,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let runner = Runner::new(host);
    let report = match runner.usage_report(args.since) {
        Ok(report) => report,
        Err(e) => {
            let _ = writeln!(stderr, "mandor: error [{}]: {}", e.kind.as_str(), e.message);
            return e.exit_code();
        }
    };
    if let Some(w) = runner.store_warning() {
        let _ = writeln!(stderr, "mandor usage: warning: {w}");
    }
    if args.json {
        if let Ok(text) = serde_json::to_string_pretty(&report) {
            let _ = writeln!(stdout, "{text}");
        }
        return 0;
    }
    if report.total.runs == 0 {
        let _ = match &report.since {
            Some(day) => writeln!(stdout, "No worker runs since {day}."),
            None => writeln!(stdout, "No worker runs yet."),
        };
        return 0;
    }
    let _ = write!(stdout, "{}", render(&report, args.by));
    0
}

/// The text report: a header, one table grouped by `by`, and the notes that are true.
pub(crate) fn render(report: &UsageReport, by: By) -> String {
    let runs = report.total.runs;
    let mut lines = vec![header(report), String::new()];
    let (cols, rows) = table(report, by);
    lines.push(aligned(&cols, &rows));

    let mut notes = Vec::new();
    if report.total.runs_without_tokens > 0 {
        notes.push(format!(
            "{} of {runs} runs reported no tokens and are not in the sums.",
            report.total.runs_without_tokens
        ));
    }
    let without_cost = report.total.runs_without_cost;
    if without_cost == 0 {
        notes.push(
            "Cost is each CLI's own estimate, or the price in config.toml, not a bill.".to_string(),
        );
    } else if without_cost >= runs {
        notes.push("No run reported a cost.".to_string());
    } else {
        notes.push(format!(
            "Cost covers {} of {runs} runs. It is each CLI's own estimate, or the price in config.toml, not a bill.",
            runs.saturating_sub(without_cost)
        ));
    }
    if by == By::Task {
        let shown: u64 = report.tasks.iter().map(|t| t.sum.runs).sum();
        if shown < runs {
            notes.push(format!("Showing the {USAGE_TASKS} largest tasks."));
        }
    }
    if !notes.is_empty() {
        lines.push(String::new());
        lines.extend(notes);
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn header(report: &UsageReport) -> String {
    match (&report.since, report.days.first()) {
        (Some(day), _) => format!("Worker runs since {day}."),
        (None, Some(first)) => format!("Worker runs since {}.", first.day),
        (None, None) => "Worker runs.".to_string(),
    }
}

const TOKEN_COLUMNS: [(&str, bool); 6] = [
    ("INPUT", false),
    ("CACHE READ", false),
    ("CACHE WRITE", false),
    ("OUTPUT", false),
    ("TOTAL", false),
    ("COST", false),
];

/// The columns (title, left-aligned) and the rows, the total row last.
fn table(report: &UsageReport, by: By) -> (Vec<(&'static str, bool)>, Vec<Vec<String>>) {
    let mut cols = match by {
        By::Model => vec![
            ("MODEL", true),
            ("CLI", true),
            ("LOGIN", true),
            ("RUNS", false),
        ],
        By::Cli => vec![("CLI", true), ("LOGIN", true), ("RUNS", false)],
        By::Day => vec![("DAY", true), ("RUNS", false)],
        By::Task => vec![
            ("TASK", true),
            ("CLI", true),
            ("MODEL", true),
            ("GOAL", true),
        ],
    };
    cols.extend(TOKEN_COLUMNS);

    let mut rows: Vec<Vec<String>> = match by {
        By::Model => report
            .models
            .iter()
            .map(|r| {
                let model = printable(
                    &r.model
                        .clone()
                        .unwrap_or_else(|| "(not reported)".to_string()),
                );
                let lead = vec![
                    model,
                    r.name.to_string(),
                    r.auth_mode.clone(),
                    group(r.sum.runs),
                ];
                with_tokens(lead, &r.sum)
            })
            .collect(),
        By::Cli => report
            .clis
            .iter()
            .map(|c| {
                let lead = vec![c.name.to_string(), c.auth_mode.clone(), group(c.sum.runs)];
                with_tokens(lead, &c.sum)
            })
            .collect(),
        By::Day => report
            .days
            .iter()
            .map(|d| with_tokens(vec![d.day.clone(), group(d.sum.runs)], &d.sum))
            .collect(),
        By::Task => report
            .tasks
            .iter()
            .map(|t| {
                let models = if t.models.is_empty() {
                    "-".to_string()
                } else {
                    printable(&t.models.join(", "))
                };
                let goal = printable(
                    &t.goal
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(40)
                        .collect::<String>(),
                );
                let lead = vec![t.task_id.clone(), t.name.to_string(), models, goal];
                with_tokens(lead, &t.sum)
            })
            .collect(),
    };

    let total_lead: Vec<String> = match by {
        By::Model => vec![
            "Total".to_string(),
            String::new(),
            String::new(),
            group(report.total.runs),
        ],
        By::Cli => vec!["Total".to_string(), String::new(), group(report.total.runs)],
        By::Day => vec!["Total".to_string(), group(report.total.runs)],
        By::Task => vec![
            "Total".to_string(),
            String::new(),
            String::new(),
            String::new(),
        ],
    };
    rows.push(with_tokens(total_lead, &report.total));
    (cols, rows)
}

/// A cell text with control characters (an escape code, a tab) turned into spaces, so a
/// model name or goal cannot change the terminal.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn with_tokens(mut cells: Vec<String>, sum: &UsageSum) -> Vec<String> {
    cells.extend(token_cells(sum));
    cells
}

fn token_cells(sum: &UsageSum) -> Vec<String> {
    let counts = [
        sum.input_tokens,
        sum.cache_read_tokens,
        sum.cache_write_tokens,
        sum.output_tokens,
        sum.total_tokens,
    ];
    let mut cells: Vec<String> = counts
        .into_iter()
        .map(|n| n.map_or_else(|| "-".to_string(), group))
        .collect();
    cells.push(
        sum.cost_usd
            .map_or_else(|| "-".to_string(), |c| format!("${c:.4}")),
    );
    cells
}

/// Digits with a comma every three places: 1234567 is "1,234,567".
pub(crate) fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Pads every column to its widest cell; text left, numbers right, no trailing spaces.
pub(crate) fn aligned(cols: &[(&str, bool)], rows: &[Vec<String>]) -> String {
    let titles: Vec<String> = cols.iter().map(|(t, _)| t.to_string()).collect();
    let mut all = vec![titles];
    all.extend(rows.iter().cloned());
    let widths: Vec<usize> = (0..cols.len())
        .map(|i| {
            all.iter()
                .filter_map(|r| r.get(i))
                .map(|c| c.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let lines: Vec<String> = all
        .iter()
        .map(|row| {
            let cells: Vec<String> = row
                .iter()
                .zip(cols)
                .zip(&widths)
                .map(|((cell, (_, left)), width)| {
                    let pad = " ".repeat(width.saturating_sub(cell.chars().count()));
                    if *left {
                        format!("{cell}{pad}")
                    } else {
                        format!("{pad}{cell}")
                    }
                })
                .collect();
            cells.join("  ").trim_end().to_string()
        })
        .collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandor_core::CliId;
    use mandor_runner::{ModelRow, USAGE_SCHEMA};

    fn sum(runs: u64, counts: [Option<u64>; 5], cost: Option<f64>) -> UsageSum {
        let [input, cache_read, cache_write, output, total] = counts;
        UsageSum {
            runs,
            runs_without_tokens: 0,
            total_tokens: total,
            input_tokens: input,
            cache_read_tokens: cache_read,
            cache_write_tokens: cache_write,
            output_tokens: output,
            reasoning_tokens: None,
            cost_usd: cost,
            runs_without_cost: 0,
        }
    }

    #[test]
    fn since_takes_the_five_forms() {
        assert_eq!(since_period("today"), Ok(UsagePeriod::LastDays(1)));
        assert_eq!(since_period("1d"), Ok(UsagePeriod::LastDays(1)));
        assert_eq!(since_period("3650d"), Ok(UsagePeriod::LastDays(3650)));
        assert_eq!(since_period("all"), Ok(UsagePeriod::All));
        assert_eq!(
            since_period("2026-12-19"),
            Ok(UsagePeriod::Since(Ymd::new(2026, 12, 19)))
        );
    }

    #[test]
    fn since_refuses_everything_else() {
        for bad in ["0d", "3651d", "x", "2026-02-30", "+5d", "d", ""] {
            assert!(since_period(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn digits_are_grouped_by_three() {
        assert_eq!(group(0), "0");
        assert_eq!(group(999), "999");
        assert_eq!(group(1000), "1,000");
        assert_eq!(group(1_234_567), "1,234,567");
    }

    #[test]
    fn model_table_renders_as_a_whole() {
        let models = vec![
            ModelRow {
                sum: sum(
                    12,
                    [
                        Some(1_234_567),
                        Some(20_000),
                        Some(3_000),
                        Some(45_000),
                        Some(1_302_567),
                    ],
                    Some(0.0153),
                ),
                cli: CliId::Claude,
                name: "claude",
                model: Some("claude-sonnet-4".to_string()),
                auth_mode: "api_key".to_string(),
            },
            ModelRow {
                sum: sum(3, [None, None, None, Some(900), Some(900)], None),
                cli: CliId::Codex,
                name: "codex",
                model: None,
                auth_mode: "subscription".to_string(),
            },
        ];
        let report = UsageReport {
            schema: USAGE_SCHEMA,
            since: Some("2026-12-19".to_string()),
            until: "2026-12-25".to_string(),
            total: sum(
                15,
                [
                    Some(1_234_567),
                    Some(20_000),
                    Some(3_000),
                    Some(45_900),
                    Some(1_303_467),
                ],
                Some(0.0153),
            ),
            models,
            clis: Vec::new(),
            days: Vec::new(),
            tasks: Vec::new(),
            scorecard: Vec::new(),
        };
        let expected = r#"Worker runs since 2026-12-19.

MODEL            CLI     LOGIN         RUNS      INPUT  CACHE READ  CACHE WRITE  OUTPUT      TOTAL     COST
claude-sonnet-4  claude  api_key         12  1,234,567      20,000        3,000  45,000  1,302,567  $0.0153
(not reported)   codex   subscription     3          -           -            -     900        900        -
Total                                    15  1,234,567      20,000        3,000  45,900  1,303,467  $0.0153

Cost is each CLI's own estimate, or the price in config.toml, not a bill.
"#;
        assert_eq!(render(&report, By::Model), expected);
    }

    #[test]
    fn control_characters_in_cells_become_spaces() {
        assert_eq!(printable("fix\x1b[2Jbug\tnow"), "fix [2Jbug now");
        assert_eq!(printable("claude-sonnet-4"), "claude-sonnet-4");
    }

    #[test]
    fn no_cost_note_says_so() {
        let mut report = UsageReport {
            schema: USAGE_SCHEMA,
            since: None,
            until: "2026-12-25".to_string(),
            total: sum(3, [None, None, None, Some(900), Some(900)], None),
            models: Vec::new(),
            clis: Vec::new(),
            days: Vec::new(),
            tasks: Vec::new(),
            scorecard: Vec::new(),
        };
        report.total.runs_without_cost = 3;
        assert!(render(&report, By::Model).ends_with("\n\nNo run reported a cost.\n"));
    }

    #[test]
    fn partial_cost_note_names_the_config_price() {
        let mut report = UsageReport {
            schema: USAGE_SCHEMA,
            since: None,
            until: "2026-12-25".to_string(),
            total: sum(4, [None, None, None, Some(900), Some(900)], Some(0.5)),
            models: Vec::new(),
            clis: Vec::new(),
            days: Vec::new(),
            tasks: Vec::new(),
            scorecard: Vec::new(),
        };
        report.total.runs_without_cost = 1;
        assert!(render(&report, By::Model).ends_with(
            "\n\nCost covers 3 of 4 runs. It is each CLI's own estimate, or the price in config.toml, not a bill.\n"
        ));
    }
}
