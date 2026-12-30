//! `state.db`: the task index and run log of Mandor.
//!
//! The full record of a run stays in `runs/<task_id>/` (spec, prompt, events, stderr,
//! result). This database only indexes it, so that `mandor result`, `mandor workers`,
//! the MCP server and later the dashboard can find tasks across processes, and so that
//! token use can be summed. It holds three tables: `tasks`, `runs` and `usage`.
//!
//! The database is a helper: callers keep working when it cannot be opened. Every call
//! here is synchronous and short; async callers run it on a blocking thread.

use std::path::Path;
use std::time::Duration;

use mandor_core::event::{CostSource, Usage};
use mandor_core::{AuthMode, CliId, ErrorKind, RunStatus, TaskKind, WorkerResult};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};

/// Schema version stored in `PRAGMA user_version`.
pub const SCHEMA_VERSION: i32 = 1;

/// How many characters of the goal are kept in the database.
pub const GOAL_PREVIEW_CHARS: usize = 200;

/// A running task whose owner is alive but which has passed its own time limit by this
/// much is treated as orphaned (the owner's pid may have been reused). It is long because
/// the limit counts from the creation of a task, and an hour behind one other task is ordinary.
pub const ORPHAN_GRACE_SECS: i64 = 12 * 3600;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("state.db: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("state.db is read-only (made by a newer Mandor, or the file cannot be written)")]
    ReadOnly,
}

impl StoreError {
    /// The file is no database (any more), so trying again never helps.
    pub fn is_damaged(&self) -> bool {
        matches!(self, Self::Sql(rusqlite::Error::SqliteFailure(e, _)) if matches!(
            e.code,
            rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt
        ))
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Where a task came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Run,
    Mcp,
    /// The desktop app's window.
    App,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Run => "run",
            Origin::Mcp => "mcp",
            Origin::App => "app",
        }
    }
}

/// Status of a task in `state.db`: the two live states plus the final result statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Queued,
    Running,
    Done(RunStatus),
}

impl TaskState {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskState::Queued => "queued",
            TaskState::Running => "running",
            TaskState::Done(s) => status_word(s),
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "queued" => TaskState::Queued,
            "running" => TaskState::Running,
            "ok" => TaskState::Done(RunStatus::Ok),
            "failed" => TaskState::Done(RunStatus::Failed),
            "timeout" => TaskState::Done(RunStatus::Timeout),
            "cancelled" => TaskState::Done(RunStatus::Cancelled),
            "denied" => TaskState::Done(RunStatus::Denied),
            "unavailable" => TaskState::Done(RunStatus::Unavailable),
            _ => return None,
        })
    }

    pub fn is_active(self) -> bool {
        matches!(self, TaskState::Queued | TaskState::Running)
    }
}

/// The word for a status in `state.db` and in the window.
pub fn status_word(s: RunStatus) -> &'static str {
    match s {
        RunStatus::Ok => "ok",
        RunStatus::Failed => "failed",
        RunStatus::Timeout => "timeout",
        RunStatus::Cancelled => "cancelled",
        RunStatus::Denied => "denied",
        RunStatus::Unavailable => "unavailable",
    }
}

/// A task as it is first written (status `queued`).
#[derive(Debug, Clone)]
pub struct NewTask<'a> {
    pub task_id: &'a str,
    pub origin: Origin,
    pub created_at: &'a str,
    pub created_unix: i64,
    pub kind: TaskKind,
    pub cli: CliId,
    pub model: Option<&'a str>,
    pub auth_mode: AuthMode,
    pub cwd: &'a str,
    pub goal: &'a str,
    pub run_dir: &'a str,
    pub owner_pid: u32,
    pub timeout_ms: u64,
}

/// How the worker process ended, for the `runs` table.
#[derive(Debug, Clone, Default)]
pub struct RunRecord {
    pub worker_pid: Option<u32>,
    pub started_at: Option<String>,
    /// exited, timeout_total, timeout_idle, cancelled or budget; `None` when no process started.
    pub stop: Option<&'static str>,
    pub hard_killed: bool,
}

/// A task whose owner died (or ran far past its limit), and the worker it was running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orphan {
    pub task_id: String,
    pub worker_pid: Option<u32>,
    /// The start time the worker had when it was recorded; see `mandor_proc::process_started`.
    pub worker_started: Option<i64>,
}

type ActiveRow = (String, Option<i64>, i64, i64, Option<i64>, Option<i64>);

/// One row of `tasks`, as read back.
#[derive(Debug, Clone, PartialEq)]
pub struct TaskRow {
    pub task_id: String,
    pub origin: String,
    pub created_at: String,
    pub kind: String,
    pub cli: String,
    pub model: Option<String>,
    pub auth_mode: String,
    pub cwd: String,
    pub goal_preview: String,
    pub state: TaskState,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
    pub summary: Option<String>,
    pub run_dir: String,
    pub owner_pid: Option<u32>,
    pub cancel_requested: bool,
    pub finished_at: Option<String>,
    pub duration_ms: Option<u64>,
    /// It has left the queue at some time.
    pub began: bool,
}

/// What one run used on one model: one row of `usage`.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageRow {
    pub task_id: String,
    pub run_id: i64,
    /// Local day the run ended on, `YYYY-MM-DD`.
    pub day: String,
    pub cli: String,
    pub model: Option<String>,
    pub auth_mode: String,
    pub usage: Usage,
    /// A final result only when this run ended with its task, not an earlier attempt.
    pub finished_task: Option<(TaskKind, RunStatus)>,
}

/// Token totals of one CLI over some period. `None` means nothing was reported.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TokenTotals {
    pub cli: String,
    pub runs: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cost_usd: Option<f64>,
}

/// How the finished tasks of one kind went for one CLI, model and login.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    pub cli: String,
    /// The model asked for, `None` for the CLI's default.
    pub model: Option<String>,
    pub auth_mode: String,
    pub passed: u64,
    pub failed: u64,
    /// Sum over the tasks whose cost is known, and how many those are.
    pub cost_usd: Option<f64>,
    pub cost_tasks: u64,
}

#[derive(Debug)]
pub struct Store {
    conn: Connection,
    read_only: bool,
}

const MIGRATION_1: &str = r"
CREATE TABLE tasks (
    task_id          TEXT PRIMARY KEY,
    origin           TEXT NOT NULL,
    created_at       TEXT NOT NULL,
    created_unix     INTEGER NOT NULL,
    updated_at       TEXT NOT NULL,
    kind             TEXT NOT NULL,
    cli              TEXT NOT NULL,
    model            TEXT,
    auth_mode        TEXT NOT NULL,
    cwd              TEXT NOT NULL,
    goal_preview     TEXT NOT NULL,
    status           TEXT NOT NULL,
    error_kind       TEXT,
    error_message    TEXT,
    summary          TEXT,
    summary_source   TEXT,
    warnings         TEXT NOT NULL DEFAULT '[]',
    run_dir          TEXT NOT NULL,
    owner_pid        INTEGER,
    worker_pid       INTEGER,
    timeout_ms       INTEGER NOT NULL,
    cancel_requested INTEGER NOT NULL DEFAULT 0,
    started_at       TEXT,
    finished_at      TEXT,
    duration_ms      INTEGER,
    session_id       TEXT
);
CREATE INDEX tasks_status ON tasks(status);
CREATE INDEX tasks_created ON tasks(created_at);

CREATE TABLE runs (
    run_id      INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id     TEXT NOT NULL REFERENCES tasks(task_id) ON DELETE CASCADE,
    attempt     INTEGER NOT NULL,
    worker_pid  INTEGER,
    started_at  TEXT,
    finished_at TEXT,
    stop        TEXT,
    exit_code   INTEGER,
    signal      INTEGER,
    hard_killed INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX runs_task ON runs(task_id);

CREATE TABLE usage (
    id                 INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id            TEXT NOT NULL REFERENCES tasks(task_id) ON DELETE CASCADE,
    run_id             INTEGER REFERENCES runs(run_id) ON DELETE CASCADE,
    recorded_at        TEXT NOT NULL,
    day                TEXT NOT NULL,
    cli                TEXT NOT NULL,
    model              TEXT,
    auth_mode          TEXT NOT NULL,
    input_tokens       INTEGER,
    output_tokens      INTEGER,
    cache_read_tokens  INTEGER,
    cache_write_tokens INTEGER,
    reasoning_tokens   INTEGER,
    cost_usd           REAL,
    cost_source        TEXT NOT NULL
);
CREATE INDEX usage_day_cli ON usage(day, cli);
";

const TASK_ROW_COLS: &str =
    "task_id, origin, created_at, kind, cli, model, auth_mode, cwd, goal_preview,
                    status, error_kind, error_message, summary, run_dir, owner_pid,
                    cancel_requested, finished_at, duration_ms, started_at IS NOT NULL";

fn row_to_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRow> {
    let status: String = row.get(9)?;
    Ok(TaskRow {
        task_id: row.get(0)?,
        origin: row.get(1)?,
        created_at: row.get(2)?,
        kind: row.get(3)?,
        cli: row.get(4)?,
        model: row.get(5)?,
        auth_mode: row.get(6)?,
        cwd: row.get(7)?,
        goal_preview: row.get(8)?,
        state: TaskState::parse(&status).unwrap_or(TaskState::Done(RunStatus::Failed)),
        error_kind: row.get(10)?,
        error_message: row.get(11)?,
        summary: row.get(12)?,
        run_dir: row.get(13)?,
        owner_pid: row
            .get::<_, Option<i64>>(14)?
            .and_then(|p| u32::try_from(p).ok()),
        cancel_requested: row.get::<_, i64>(15)? != 0,
        finished_at: row.get(16)?,
        duration_ms: row
            .get::<_, Option<i64>>(17)?
            .and_then(|d| u64::try_from(d).ok()),
        began: row.get(18)?,
    })
}

impl Store {
    /// Opens (and creates or migrates) `state.db` at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        Self::setup(conn, true)
    }

    /// An in-memory database, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::setup(Connection::open_in_memory()?, false)
    }

    fn setup(conn: Connection, wal: bool) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        if wal {
            // Returns the new mode as a row, so it is read with query_row.
            let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        }
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        let mut store = Self {
            conn,
            read_only: false,
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            // A newer Mandor made this file. Reading still works for the columns we know.
            self.read_only = true;
            return Ok(());
        }
        if version < 1 {
            let tx = self.conn.transaction()?;
            tx.execute_batch(MIGRATION_1)?;
            tx.execute_batch("PRAGMA user_version = 1")?;
            tx.commit()?;
        }
        // Added after schema version 1 on purpose: an index does not change the columns, so
        // older builds keep working on the file.
        match self
            .conn
            .execute_batch("CREATE INDEX IF NOT EXISTS tasks_created_unix ON tasks(created_unix)")
        {
            Ok(()) => {}
            Err(rusqlite::Error::SqliteFailure(e, _))
                if e.code == rusqlite::ErrorCode::ReadOnly =>
            {
                self.read_only = true;
            }
            Err(e) => return Err(e.into()),
        }
        self.add_missing_run_columns()?;
        self.add_missing_task_column()
    }

    /// Adds `tasks.worker_pid` for databases made before the orphan sweep could stop a
    /// worker tree. The schema version stays 1 so older builds keep working on the file.
    fn add_missing_task_column(&mut self) -> Result<()> {
        if missing_task_columns(&self.conn)?.is_empty() {
            return Ok(());
        }
        match self.add_task_column() {
            Err(StoreError::Sql(rusqlite::Error::SqliteFailure(e, _)))
                if e.code == rusqlite::ErrorCode::ReadOnly =>
            {
                self.read_only = true;
                Ok(())
            }
            other => other,
        }
    }

    fn add_task_column(&mut self) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (name, sql_type) in missing_task_columns(&tx)? {
            tx.execute_batch(&format!("ALTER TABLE tasks ADD COLUMN {name} {sql_type}"))?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Adds the columns that a run of the ladder needs, when the file lacks them. The schema
    /// version stays 1 so that a released Mandor, which names its columns, keeps working on
    /// the file.
    fn add_missing_run_columns(&mut self) -> Result<()> {
        // Most opens find nothing to add, and then no write transaction is opened.
        if missing_run_columns(&self.conn)?.is_empty() {
            return Ok(());
        }
        match self.add_run_columns() {
            // A file that cannot be written is still read, as before the ladder.
            Err(StoreError::Sql(rusqlite::Error::SqliteFailure(e, _)))
                if e.code == rusqlite::ErrorCode::ReadOnly =>
            {
                self.read_only = true;
                Ok(())
            }
            other => other,
        }
    }

    fn add_run_columns(&mut self) -> Result<()> {
        // The write lock is taken first, and the list is read again inside it, because another
        // process may have added the columns since the check above.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        for (name, sql_type) in missing_run_columns(&tx)? {
            tx.execute_batch(&format!("ALTER TABLE runs ADD COLUMN {name} {sql_type}"))?;
        }
        tx.commit()?;
        Ok(())
    }

    /// True when the file is not written to: a newer Mandor made it, or it cannot be written.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn writable(&self) -> Result<()> {
        if self.read_only {
            Err(StoreError::ReadOnly)
        } else {
            Ok(())
        }
    }

    /// Opens a database file without migrating it, read-only. Used to check that a
    /// newer schema is refused for writes.
    pub fn open_read_only(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        Ok(Self {
            conn,
            read_only: true,
        })
    }

    pub fn insert_task(&self, t: &NewTask<'_>) -> Result<()> {
        self.writable()?;
        let preview: String = t.goal.chars().take(GOAL_PREVIEW_CHARS).collect();
        self.conn.execute(
            "INSERT INTO tasks (task_id, origin, created_at, created_unix, updated_at, kind, cli, model,
                auth_mode, cwd, goal_preview, status, run_dir, owner_pid, timeout_ms)
             VALUES (?1, ?2, ?3, ?4, ?3, ?5, ?6, ?7, ?8, ?9, ?10, 'queued', ?11, ?12, ?13)",
            params![
                t.task_id,
                t.origin.as_str(),
                t.created_at,
                t.created_unix,
                t.kind.as_str(),
                t.cli.as_str(),
                t.model,
                t.auth_mode.as_str(),
                t.cwd,
                preview,
                t.run_dir,
                t.owner_pid,
                i64::try_from(t.timeout_ms).unwrap_or(i64::MAX),
            ],
        )?;
        Ok(())
    }

    /// Gives every goal in the list of tasks to `clean` and saves what that changes. The old text
    /// is overwritten in the file, not only marked as free.
    pub fn rewrite_goals(&self, clean: impl Fn(&str) -> String) -> Result<()> {
        self.writable()?;
        let mut rows = self
            .conn
            .prepare("SELECT task_id, goal_preview FROM tasks")?;
        let changed: Vec<(String, String)> = rows
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .filter_map(|row| row.ok())
            .filter_map(|(id, goal)| Some((id, clean(&goal))).filter(|(_, new)| *new != goal))
            .collect();
        if changed.is_empty() {
            return Ok(());
        }
        self.conn.execute_batch("PRAGMA secure_delete = ON")?;
        for (id, goal) in changed {
            self.conn.execute(
                "UPDATE tasks SET goal_preview = ?2 WHERE task_id = ?1",
                params![id, goal],
            )?;
        }
        Ok(())
    }

    /// Marks a queued task as running.
    pub fn set_running(&self, task_id: &str, now: &str) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "UPDATE tasks SET status = 'running', started_at = ?2, updated_at = ?2
             WHERE task_id = ?1 AND status = 'queued'",
            params![task_id, now],
        )?;
        Ok(())
    }

    /// Writes the final result: the task row, one `runs` row and one `usage` row per model
    /// (or one for the run when the CLI reports no per-model usage).
    pub fn finish(&mut self, r: &WorkerResult, run: &RunRecord) -> Result<()> {
        self.writable()?;
        let tx = self.conn.transaction()?;
        let warnings = serde_json::to_string(&r.warnings).unwrap_or_else(|_| "[]".into());
        let summary_source = serde_json::to_value(r.summary_source)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string));
        // `tasks.model` stays as requested; the model the CLI reported goes to `usage` only.
        tx.execute(
            "UPDATE tasks SET status = ?2, error_kind = ?3, error_message = ?4, summary = ?5,
                summary_source = ?6, warnings = ?7, finished_at = ?8, updated_at = ?8,
                duration_ms = ?9, session_id = ?10, worker_pid = NULL,
                started_at = COALESCE(started_at, ?11)
             WHERE task_id = ?1",
            params![
                r.task_id,
                status_word(r.status),
                r.error.as_ref().map(|e| e.kind.as_str()),
                r.error.as_ref().map(|e| e.message.as_str()),
                r.summary,
                summary_source,
                warnings,
                r.finished_at,
                i64::try_from(r.duration_ms).unwrap_or(i64::MAX),
                r.session_id,
                r.started_at,
            ],
        )?;

        let attempt = u32::try_from(r.attempts.len()).unwrap_or(u32::MAX).max(1);
        write_run(&tx, r, run, attempt)?;
        tx.commit()?;
        Ok(())
    }

    /// Writes the `runs` and `usage` rows of a run that another run follows. Nothing in `tasks`
    /// changes; `next_worker` does that once the next worker is chosen.
    pub fn add_run(&mut self, r: &WorkerResult, run: &RunRecord, attempt: u32) -> Result<()> {
        self.writable()?;
        // The write lock is taken at once: `write_run` reads first, and SQLite does not wait
        // for another writer when a transaction that has read turns into a write.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        write_run(&tx, r, run, attempt)?;
        tx.commit()?;
        Ok(())
    }

    /// Makes the task row show the worker that has the task now.
    pub fn next_worker(
        &self,
        task_id: &str,
        cli: CliId,
        model: Option<&str>,
        auth: AuthMode,
        now: &str,
    ) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "UPDATE tasks SET cli = ?2, model = ?3, auth_mode = ?4, updated_at = ?5 WHERE task_id = ?1",
            params![task_id, cli.as_str(), model, auth.as_str(), now],
        )?;
        Ok(())
    }

    pub fn get_task(&self, task_id: &str) -> Result<Option<TaskRow>> {
        let sql = format!("SELECT {TASK_ROW_COLS} FROM tasks WHERE task_id = ?1");
        Ok(self
            .conn
            .query_row(&sql, params![task_id], row_to_task)
            .optional()?)
    }

    /// Reads many task rows in chunked `IN (...)` queries to avoid N+1 SQLite round trips.
    pub fn get_tasks(
        &self,
        task_ids: &[String],
    ) -> Result<std::collections::HashMap<String, TaskRow>> {
        let mut out = std::collections::HashMap::new();
        if task_ids.is_empty() {
            return Ok(out);
        }
        for chunk in task_ids.chunks(500) {
            let placeholders = std::iter::repeat_n("?", chunk.len())
                .collect::<Vec<_>>()
                .join(", ");
            let sql =
                format!("SELECT {TASK_ROW_COLS} FROM tasks WHERE task_id IN ({placeholders})");
            let mut stmt = self.conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(chunk.iter()), row_to_task)?;
            for row in rows {
                let row = row?;
                out.insert(row.task_id.clone(), row);
            }
        }
        Ok(out)
    }

    /// Asks the owner of an active task to cancel it. Returns false when the task does
    /// not exist or has already ended.
    pub fn request_cancel(&self, task_id: &str, now: &str) -> Result<bool> {
        self.writable()?;
        let n = self.conn.execute(
            "UPDATE tasks SET cancel_requested = 1, updated_at = ?2
             WHERE task_id = ?1 AND status IN ('queued', 'running')",
            params![task_id, now],
        )?;
        Ok(n > 0)
    }

    pub fn cancel_requested(&self, task_id: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row(
                "SELECT cancel_requested FROM tasks WHERE task_id = ?1",
                params![task_id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .is_some_and(|v| v != 0))
    }

    /// Marks a running task's worker pid and its start time until the task ends or the run
    /// stops. The start time means nothing without the pid, so both are written together.
    pub fn set_worker_pid(
        &self,
        task_id: &str,
        worker_pid: Option<u32>,
        started: Option<i64>,
    ) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "UPDATE tasks SET worker_pid = ?2, worker_started = ?3
             WHERE task_id = ?1 AND status IN ('queued', 'running')",
            params![task_id, worker_pid.map(i64::from), started],
        )?;
        Ok(())
    }

    /// Marks active tasks whose owner is gone as failed with `orphaned`. `owner_alive`
    /// answers whether a pid is still running. Returns the marked tasks and the worker
    /// pid each one was running, so the caller can stop its tree.
    pub fn sweep_orphans(
        &self,
        now: &str,
        now_unix: i64,
        owner_alive: impl Fn(u32) -> bool,
    ) -> Result<Vec<Orphan>> {
        if self.read_only {
            return Ok(vec![]);
        }
        let mut stmt = self.conn.prepare(
            "SELECT task_id, owner_pid, created_unix, timeout_ms, worker_pid, worker_started
             FROM tasks WHERE status IN ('queued', 'running')",
        )?;
        let rows: Vec<ActiveRow> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        drop(stmt);
        let mut marked = Vec::new();
        for (task_id, pid, created, timeout_ms, worker_pid, worker_started) in rows {
            let dead = pid
                .and_then(|p| u32::try_from(p).ok())
                .is_none_or(|p| !owner_alive(p));
            let overdue = now_unix > created + timeout_ms / 1000 + ORPHAN_GRACE_SECS;
            if dead || overdue {
                let why = if dead {
                    "the process that owned this task stopped before the task ended"
                } else {
                    "the task ran far past its time limit; its owner is gone or stuck"
                };
                let n = self.conn.execute(
                    "UPDATE tasks SET status = 'failed', error_kind = 'orphaned', error_message = ?2,
                        finished_at = ?3, updated_at = ?3, worker_pid = NULL
                     WHERE task_id = ?1 AND status IN ('queued', 'running')",
                    params![task_id, why, now],
                )?;
                if n > 0 {
                    marked.push(Orphan {
                        task_id,
                        worker_pid: worker_pid.and_then(|p| u32::try_from(p).ok()),
                        worker_started,
                    });
                }
            }
        }
        Ok(marked)
    }

    /// Usage rows of runs that ended on or after a local day (all of them when `None`),
    /// oldest first.
    pub fn usage_rows(&self, since_day: Option<&str>) -> Result<Vec<UsageRow>> {
        let base = "SELECT u.task_id, COALESCE(run_id, -id),
                COALESCE(date(recorded_at, 'localtime'), day), u.cli, u.model, u.auth_mode, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
                reasoning_tokens, cost_usd, cost_source, t.kind, t.status
             FROM usage u LEFT JOIN tasks t ON t.task_id = u.task_id AND t.finished_at = u.recorded_at";
        let sql = match since_day {
            // `day` is the UTC day, so a local day can start one UTC day earlier. The
            // bound on `day` lets the usage_day_cli index do the first cut.
            Some(_) => format!(
                "{base} WHERE day >= date(?1, '-1 day')
                    AND date(recorded_at, 'localtime') >= ?1 ORDER BY id"
            ),
            None => format!("{base} ORDER BY id"),
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let map = |r: &rusqlite::Row<'_>| -> rusqlite::Result<UsageRow> {
            let cost_source = match r.get::<_, String>(12)?.as_str() {
                "reported" => CostSource::Reported,
                "catalog" => CostSource::Catalog,
                _ => CostSource::Unknown,
            };
            let finished_task = if let Ok(kind) = r.get_ref(13)?.as_str()
                && let Some(kind) = TaskKind::ALL.into_iter().find(|k| k.as_str() == kind)
                && let Ok(status) = r.get_ref(14)?.as_str()
                && let Some(TaskState::Done(status)) = TaskState::parse(status)
            {
                Some((kind, status))
            } else {
                None
            };
            Ok(UsageRow {
                finished_task,
                task_id: r.get(0)?,
                run_id: r.get(1)?,
                day: r.get(2)?,
                cli: r.get(3)?,
                model: r.get(4)?,
                auth_mode: r.get(5)?,
                usage: Usage {
                    input_tokens: opt_u64(r.get(6)?),
                    output_tokens: opt_u64(r.get(7)?),
                    cache_read_tokens: opt_u64(r.get(8)?),
                    cache_write_tokens: opt_u64(r.get(9)?),
                    reasoning_tokens: opt_u64(r.get(10)?),
                    cost_usd: r.get(11)?,
                    cost_source,
                },
            })
        };
        let rows = match since_day {
            Some(since) => stmt
                .query_map(params![since], map)?
                .collect::<std::result::Result<_, _>>()?,
            None => stmt
                .query_map([], map)?
                .collect::<std::result::Result<_, _>>()?,
        };
        Ok(rows)
    }

    /// The local day (`YYYY-MM-DD`) of a time in seconds since the Unix epoch.
    pub fn local_day(&self, unix_secs: i64) -> Result<String> {
        Ok(self.conn.query_row(
            "SELECT date(?1, 'unixepoch', 'localtime')",
            params![unix_secs],
            |r| r.get(0),
        )?)
    }

    /// Token totals per CLI for one local day (`YYYY-MM-DD`). A run counts once, even
    /// when it has one usage row per model.
    pub fn tokens_for_day(&self, day: &str) -> Result<Vec<TokenTotals>> {
        let mut stmt = self.conn.prepare(
            "SELECT cli, COUNT(DISTINCT run_id), SUM(input_tokens), SUM(output_tokens),
                SUM(cost_usd)
             FROM usage
             WHERE date(recorded_at, 'localtime') = ?1
                AND day BETWEEN date(?1, '-1 day') AND date(?1, '+1 day')
             GROUP BY cli ORDER BY cli",
        )?;
        let rows = stmt
            .query_map(params![day], |r| {
                Ok(TokenTotals {
                    cli: r.get(0)?,
                    runs: r.get::<_, i64>(1).map(|n| u64::try_from(n).unwrap_or(0))?,
                    input_tokens: r
                        .get::<_, Option<i64>>(2)?
                        .and_then(|n| u64::try_from(n).ok()),
                    output_tokens: r
                        .get::<_, Option<i64>>(3)?
                        .and_then(|n| u64::try_from(n).ok()),
                    cost_usd: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    /// The app's tasks that ended at a reached limit and were created since `since_unix`,
    /// oldest first. One is left out when a later task with the same CLI and login ended
    /// `ok`: the login works again.
    pub fn limited_task_ids(&self, since_unix: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.task_id FROM tasks t
             WHERE t.origin = ?1 AND t.error_kind = ?2 AND t.created_unix >= ?3
               AND NOT EXISTS (
                   SELECT 1 FROM tasks later
                   WHERE later.cli = t.cli AND later.auth_mode = t.auth_mode
                     AND later.status = 'ok'
                     AND (later.created_unix, later.rowid) > (t.created_unix, t.rowid))
             ORDER BY t.created_unix, t.rowid",
        )?;
        let ids = stmt
            .query_map(
                params![
                    Origin::App.as_str(),
                    ErrorKind::LimitReached.as_str(),
                    since_unix
                ],
                |r| r.get(0),
            )?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(ids)
    }

    /// Id and run folder of the newest `limit` tasks of the window and MCP in `cwd` that
    /// were made after `since_unix`, newest first.
    pub fn topic_task_dirs(
        &self,
        cwd: &str,
        since_unix: i64,
        limit: usize,
    ) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT task_id, run_dir FROM tasks
             WHERE cwd = ?1 AND created_unix > ?2 AND origin IN (?3, ?4)
             ORDER BY created_unix DESC, task_id DESC LIMIT ?5",
        )?;
        let rows = stmt.query_map(
            params![
                cwd,
                since_unix,
                Origin::App.as_str(),
                Origin::Mcp.as_str(),
                limit as i64
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Ids of every task that ran in the folder `cwd`.
    pub fn tasks_in(&self, cwd: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT task_id FROM tasks WHERE cwd = ?1")?;
        let rows = stmt.query_map(params![cwd], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The folder `from` is at `to` now: its tasks belong to that one.
    pub fn move_tasks(&self, from: &str, to: &str) -> Result<()> {
        self.writable()?;
        self.conn.execute(
            "UPDATE tasks SET cwd = ?2 WHERE cwd = ?1",
            params![from, to],
        )?;
        Ok(())
    }

    /// Ids of tasks that are still queued or running.
    pub fn active_task_ids(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT task_id FROM tasks WHERE status IN ('queued', 'running')")?;
        let rows = stmt
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    /// Number of active (queued or running) tasks per CLI.
    pub fn active_counts(&self) -> Result<Vec<(String, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT cli, COUNT(*) FROM tasks WHERE status IN ('queued', 'running') GROUP BY cli",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    /// The finished tasks of one kind that were created at or after `since_unix`, per CLI,
    /// model and login. Several runs of one worker in one task count once: its last run decides
    /// and their costs are added up. `ok` counts as passed; `failed` and `timeout` count as failed when
    /// the error says something about the worker. Other tasks are left out.
    pub fn worker_history(&self, kind: TaskKind, since_unix: i64) -> Result<Vec<HistoryRow>> {
        let against: Vec<String> = ErrorKind::ALL
            .iter()
            .copied()
            .filter(|k| k.counts_against_worker())
            .map(|k| format!("'{}'", k.as_str()))
            .collect();
        // Without the run columns (a read-only open of an older file) every run counts for
        // its task's worker, as before.
        let per_run = missing_run_columns(&self.conn)?.is_empty();
        let sql = if per_run {
            format!(
                "WITH per_run AS (
                    SELECT r.task_id, r.run_id, t.kind, t.created_unix,
                        CASE WHEN r.cli IS NULL THEN t.cli ELSE r.cli END AS cli,
                        CASE WHEN r.cli IS NULL THEN t.model ELSE r.model END AS model,
                        CASE WHEN r.cli IS NULL THEN t.auth_mode ELSE r.auth_mode END AS auth_mode,
                        CASE WHEN r.cli IS NULL THEN t.status ELSE r.status END AS status,
                        CASE WHEN r.cli IS NULL THEN t.error_kind ELSE r.error_kind END AS error_kind,
                        c.cost_usd
                    FROM runs r JOIN tasks t ON t.task_id = r.task_id
                    LEFT JOIN (
                        SELECT run_id,
                            CASE WHEN COUNT(*) = COUNT(cost_usd) THEN SUM(cost_usd) END AS cost_usd
                        FROM usage WHERE run_id IS NOT NULL GROUP BY run_id
                    ) c ON c.run_id = r.run_id
                    -- A later run gets only the rest of the task's time, so running out of
                    -- it says little about the worker.
                    WHERE r.attempt = 1 OR r.error_kind IS NOT 'timeout_total'
                 ),
                 units AS (
                    -- One row per task and worker. With a single MAX(), SQLite takes the other
                    -- plain columns from that row, so the worker's last run decides.
                    SELECT MAX(run_id) AS last_run, kind, created_unix, cli, model, auth_mode,
                        status, error_kind, COUNT(*) AS runs,
                        CASE WHEN COUNT(*) = COUNT(cost_usd) THEN SUM(cost_usd) END AS cost_usd
                    FROM per_run GROUP BY task_id, cli, model, auth_mode
                    UNION ALL
                    SELECT NULL, t.kind, t.created_unix, t.cli, t.model, t.auth_mode,
                        t.status, t.error_kind, 1, NULL
                    FROM tasks t
                    WHERE NOT EXISTS (SELECT 1 FROM runs r WHERE r.task_id = t.task_id)
                 )
                SELECT u.cli, u.model, u.auth_mode,
                    -- `auto` gives a worker 2 runs only, so a named worker that needed
                    -- more (rounds) did not pass by that measure.
                    SUM(CASE WHEN u.status = 'ok' AND u.runs <= 2 THEN 1 ELSE 0 END),
                    SUM(CASE WHEN u.status = 'ok' AND u.runs <= 2 THEN 0 ELSE 1 END),
                    SUM(u.cost_usd), COUNT(u.cost_usd)
                 FROM units u
                 WHERE u.kind = ?1 AND u.created_unix >= ?2
                    AND (u.status = 'ok'
                        OR (u.status IN ('failed', 'timeout') AND u.error_kind IN ({})))
                 GROUP BY u.cli, u.model, u.auth_mode",
                against.join(", ")
            )
        } else {
            format!(
                "SELECT t.cli, t.model, t.auth_mode,
                SUM(CASE WHEN t.status = 'ok' THEN 1 ELSE 0 END),
                SUM(CASE WHEN t.status = 'ok' THEN 0 ELSE 1 END),
                SUM(c.cost_usd), COUNT(c.cost_usd)
             FROM tasks t
             LEFT JOIN (
                SELECT task_id,
                    CASE WHEN COUNT(*) = COUNT(cost_usd) THEN SUM(cost_usd) END AS cost_usd
                FROM usage GROUP BY task_id
             ) c ON c.task_id = t.task_id
             WHERE t.kind = ?1 AND t.created_unix >= ?2
                AND (t.status = 'ok'
                    OR (t.status IN ('failed', 'timeout') AND t.error_kind IN ({})))
             GROUP BY t.cli, t.model, t.auth_mode",
                against.join(", ")
            )
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![kind.as_str(), since_unix], |r| {
                Ok(HistoryRow {
                    cli: r.get(0)?,
                    model: r.get(1)?,
                    auth_mode: r.get(2)?,
                    passed: u64::try_from(r.get::<_, i64>(3)?).unwrap_or(0),
                    failed: u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
                    cost_usd: r.get(5)?,
                    cost_tasks: u64::try_from(r.get::<_, i64>(6)?).unwrap_or(0),
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }
}

/// The columns that a running task stores for the orphan sweep.
const TASK_ADDED_COLUMNS: [(&str, &str); 2] =
    [("worker_pid", "INTEGER"), ("worker_started", "INTEGER")];

/// The `TASK_ADDED_COLUMNS` that `tasks` lacks, in order.
fn missing_task_columns(conn: &Connection) -> Result<Vec<(&'static str, &'static str)>> {
    let mut stmt = conn.prepare("PRAGMA table_info(tasks)")?;
    let present: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(TASK_ADDED_COLUMNS
        .into_iter()
        .filter(|(name, _)| !present.iter().any(|p| p == name))
        .collect())
}

/// The columns of `runs` that the ladder adds, with their types.
const RUN_COLUMNS: [(&str, &str); 5] = [
    ("cli", "TEXT"),
    ("model", "TEXT"),
    ("auth_mode", "TEXT"),
    ("status", "TEXT"),
    ("error_kind", "TEXT"),
];

/// The `RUN_COLUMNS` that `runs` lacks, in order.
fn missing_run_columns(conn: &Connection) -> Result<Vec<(&'static str, &'static str)>> {
    let mut stmt = conn.prepare("PRAGMA table_info(runs)")?;
    let present: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(RUN_COLUMNS
        .into_iter()
        .filter(|(name, _)| !present.iter().any(|p| p == name))
        .collect())
}

/// Writes the `runs` row of a run and one `usage` row per model (or one for the run when the
/// CLI reports no per-model usage). The worker comes from the task row, which names the worker
/// that has the task now. A run whose worker never started writes nothing.
fn write_run(tx: &Transaction<'_>, r: &WorkerResult, run: &RunRecord, attempt: u32) -> Result<()> {
    if run.stop.is_none() {
        return Ok(());
    }
    let (cli, model, auth_mode): (String, Option<String>, String) = tx.query_row(
        "SELECT cli, model, auth_mode FROM tasks WHERE task_id = ?1",
        params![r.task_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    tx.execute(
        "INSERT INTO runs (task_id, attempt, worker_pid, started_at, finished_at, stop,
            exit_code, signal, hard_killed, cli, model, auth_mode, status, error_kind)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            r.task_id,
            i64::from(attempt),
            run.worker_pid,
            run.started_at.as_deref().unwrap_or(&r.started_at),
            r.finished_at,
            run.stop,
            r.exit.and_then(|e| e.code),
            r.exit.and_then(|e| e.signal),
            run.hard_killed,
            cli,
            model,
            auth_mode,
            status_word(r.status),
            r.error.as_ref().map(|e| e.kind.as_str()),
        ],
    )?;
    let run_id = tx.last_insert_rowid();

    let mut rows: Vec<(Option<&str>, &Usage)> = r
        .usage_by_model
        .iter()
        .map(|m| (Some(m.model.as_str()), &m.usage))
        .collect();
    if rows.is_empty() {
        // The usage report shows the model that ran, which the CLI reports.
        rows.push((r.model.as_deref(), &r.usage));
    }
    for (row_model, u) in rows {
        let cost_source = serde_json::to_value(u.cost_source)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "unknown".into());
        tx.execute(
            "INSERT INTO usage (task_id, run_id, recorded_at, day, cli, model, auth_mode,
                input_tokens, output_tokens, cache_read_tokens, cache_write_tokens,
                reasoning_tokens, cost_usd, cost_source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                r.task_id,
                run_id,
                r.finished_at,
                day_of(&r.finished_at),
                cli,
                row_model,
                auth_mode,
                to_i64(u.input_tokens),
                to_i64(u.output_tokens),
                to_i64(u.cache_read_tokens),
                to_i64(u.cache_write_tokens),
                to_i64(u.reasoning_tokens),
                u.cost_usd,
                cost_source,
            ],
        )?;
    }
    Ok(())
}

fn to_i64(v: Option<u64>) -> Option<i64> {
    v.and_then(|n| i64::try_from(n).ok())
}

fn opt_u64(v: Option<i64>) -> Option<u64> {
    v.and_then(|n| u64::try_from(n).ok())
}

/// `2026-12-21T16:41:15Z` -> `2026-12-21`.
fn day_of(rfc3339: &str) -> &str {
    rfc3339.get(..10).unwrap_or(rfc3339)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandor_core::event::CostSource;
    use mandor_core::result::RESULT_SCHEMA;
    use mandor_core::{ErrorInfo, ErrorKind, ExitInfo, SummarySource, Usage};

    fn new_task(id: &str, pid: u32) -> NewTask<'_> {
        NewTask {
            task_id: id,
            origin: Origin::Mcp,
            created_at: "2026-12-21T10:00:00Z",
            created_unix: 1_000_000,
            kind: TaskKind::Review,
            cli: CliId::Codex,
            model: None,
            auth_mode: AuthMode::ApiKey,
            cwd: "/repo",
            goal: "Review the auth module",
            run_dir: "/data/runs/x",
            owner_pid: pid,
            timeout_ms: 900_000,
        }
    }

    fn result(id: &str) -> WorkerResult {
        WorkerResult {
            schema: RESULT_SCHEMA.into(),
            task_id: id.into(),
            cli: CliId::Codex,
            model: Some("gpt-x".into()),
            auth_mode: AuthMode::ApiKey,
            status: RunStatus::Ok,
            error: None,
            summary: "Looks fine".into(),
            summary_source: SummarySource::Block,
            final_text: None,
            session_id: Some("thr_1".into()),
            files_changed: vec![],
            warnings: vec!["w".into()],
            usage: Usage {
                input_tokens: Some(100),
                output_tokens: Some(20),
                cache_read_tokens: None,
                cache_write_tokens: None,
                reasoning_tokens: Some(5),
                cost_usd: None,
                cost_source: CostSource::Unknown,
            },
            exit: Some(ExitInfo {
                code: Some(0),
                signal: None,
            }),
            started_at: "2026-12-21T10:00:01Z".into(),
            finished_at: "2026-12-21T10:01:00Z".into(),
            duration_ms: 59_000,
            usage_by_model: vec![],
            write: None,
            route: None,
            attempts: vec![],
            total_cost_usd: None,
            provider: None,
            receipt: None,
        }
    }

    #[test]
    fn history_filter_uses_the_created_unix_index() {
        let s = Store::open_in_memory().expect("open");
        let plan: String = s
            .conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT task_id FROM tasks WHERE created_unix >= 0",
                [],
                |r| r.get(3),
            )
            .expect("plan");
        assert!(plan.contains("tasks_created_unix"), "{plan}");
    }

    #[test]
    fn task_life_cycle() {
        let mut s = Store::open_in_memory().expect("open");
        s.insert_task(&new_task("T1", 42)).expect("insert");
        let row = s.get_task("T1").expect("get").expect("row");
        assert_eq!(row.state, TaskState::Queued);
        assert_eq!(row.goal_preview, "Review the auth module");

        s.set_running("T1", "2026-12-21T10:00:01Z")
            .expect("running");
        assert_eq!(
            s.get_task("T1").expect("get").expect("row").state,
            TaskState::Running
        );

        s.finish(
            &result("T1"),
            &RunRecord {
                worker_pid: Some(7),
                started_at: None,
                stop: Some("exited"),
                hard_killed: false,
            },
        )
        .expect("finish");
        let row = s.get_task("T1").expect("get").expect("row");
        assert_eq!(row.state, TaskState::Done(RunStatus::Ok));
        assert_eq!(row.summary.as_deref(), Some("Looks fine"));
        // The task was asked without a model, so it stays NULL; the reported "gpt-x" is in usage.
        assert_eq!(row.model, None);
        assert_eq!(row.duration_ms, Some(59_000));

        let totals = s.tokens_for_day("2026-12-21").expect("totals");
        assert_eq!(totals.len(), 1);
        assert_eq!(totals[0].cli, "codex");
        assert_eq!(totals[0].input_tokens, Some(100));
        assert_eq!(totals[0].output_tokens, Some(20));
        assert_eq!(totals[0].cost_usd, None);
    }

    #[test]
    fn denied_task_has_no_run_row() {
        let mut s = Store::open_in_memory().expect("open");
        s.insert_task(&new_task("T2", 42)).expect("insert");
        let mut r = result("T2");
        r.status = RunStatus::Denied;
        r.error = Some(ErrorInfo {
            kind: ErrorKind::TosDenied,
            message: "no".into(),
            resets_unix: None,
        });
        s.finish(&r, &RunRecord::default()).expect("finish");
        let row = s.get_task("T2").expect("get").expect("row");
        assert_eq!(row.state, TaskState::Done(RunStatus::Denied));
        assert_eq!(row.error_kind.as_deref(), Some("tos_denied"));
        assert!(s.tokens_for_day("2026-12-21").expect("totals").is_empty());
    }

    #[test]
    fn long_goals_are_cut() {
        let s = Store::open_in_memory().expect("open");
        let goal = "é".repeat(500);
        let mut t = new_task("T3", 1);
        t.goal = &goal;
        s.insert_task(&t).expect("insert");
        let row = s.get_task("T3").expect("get").expect("row");
        assert_eq!(row.goal_preview.chars().count(), GOAL_PREVIEW_CHARS);
    }

    #[test]
    fn cancel_requests_only_reach_active_tasks() {
        let mut s = Store::open_in_memory().expect("open");
        s.insert_task(&new_task("T4", 1)).expect("insert");
        assert!(!s.cancel_requested("T4").expect("flag"));
        assert!(s.request_cancel("T4", "now").expect("cancel"));
        assert!(s.cancel_requested("T4").expect("flag"));
        s.finish(&result("T4"), &RunRecord::default())
            .expect("finish");
        assert!(!s.request_cancel("T4", "now").expect("cancel"));
        assert!(!s.request_cancel("missing", "now").expect("cancel"));
        assert!(!s.cancel_requested("missing").expect("flag"));
    }

    #[test]
    fn orphans_are_marked() {
        let s = Store::open_in_memory().expect("open");
        s.insert_task(&new_task("dead", 100)).expect("insert");
        s.insert_task(&new_task("alive", 200)).expect("insert");
        s.insert_task(&new_task("overdue", 200)).expect("insert");
        s.set_worker_pid("dead", Some(77), Some(5_555))
            .expect("pid");
        // Make "overdue" old enough to pass its limit plus the grace hour.
        s.conn
            .execute(
                "UPDATE tasks SET created_unix = 0 WHERE task_id = 'overdue'",
                [],
            )
            .expect("update");
        let marked = s
            .sweep_orphans("later", 1_000_100, |pid| pid == 200)
            .expect("sweep");
        assert_eq!(
            marked,
            vec![
                Orphan {
                    task_id: "dead".to_string(),
                    worker_pid: Some(77),
                    worker_started: Some(5_555),
                },
                Orphan {
                    task_id: "overdue".to_string(),
                    worker_pid: None,
                    worker_started: None,
                },
            ]
        );
        let row = s.get_task("dead").expect("get").expect("row");
        assert_eq!(row.state, TaskState::Done(RunStatus::Failed));
        assert_eq!(row.error_kind.as_deref(), Some("orphaned"));
        // It never left the queue, which the window tells apart from one that ran.
        assert!(!row.began);
        assert_eq!(
            s.get_task("alive").expect("get").expect("row").state,
            TaskState::Queued
        );
    }

    #[test]
    fn file_database_survives_reopen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.db");
        {
            let s = Store::open(&path).expect("open");
            s.insert_task(&new_task("T5", 1)).expect("insert");
        }
        let s = Store::open(&path).expect("reopen");
        assert!(s.get_task("T5").expect("get").is_some());
        assert!(!s.is_read_only());
    }

    #[test]
    fn each_model_gets_a_row_and_the_run_counts_once() {
        let mut s = Store::open_in_memory().expect("open");
        s.insert_task(&new_task("T6", 42)).expect("insert");
        let mut r = result("T6");
        r.finished_at = "2026-12-21T12:00:00Z".into();
        r.usage_by_model = vec![
            mandor_core::ModelUsage {
                model: "claude-sonnet-4-5".into(),
                usage: Usage {
                    input_tokens: Some(1200),
                    output_tokens: Some(210),
                    cache_read_tokens: Some(9000),
                    cache_write_tokens: Some(300),
                    reasoning_tokens: None,
                    cost_usd: Some(0.0123),
                    cost_source: CostSource::Reported,
                },
            },
            mandor_core::ModelUsage {
                model: "claude-haiku-4-5".into(),
                usage: Usage {
                    input_tokens: Some(2500),
                    output_tokens: Some(100),
                    cache_read_tokens: Some(0),
                    cache_write_tokens: Some(0),
                    reasoning_tokens: None,
                    cost_usd: Some(0.0030),
                    cost_source: CostSource::Reported,
                },
            },
        ];
        s.finish(
            &r,
            &RunRecord {
                stop: Some("exited"),
                ..RunRecord::default()
            },
        )
        .expect("finish");

        let rows = s.usage_rows(None).expect("rows");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].run_id, rows[1].run_id);
        assert_eq!(rows[0].model.as_deref(), Some("claude-sonnet-4-5"));
        assert_eq!(rows[1].model.as_deref(), Some("claude-haiku-4-5"));
        assert_eq!(rows[0].day, "2026-12-21");
        assert_eq!(rows[0].usage.cost_source, CostSource::Reported);
        assert_eq!(
            rows[0].finished_task.map(|(_, status)| status),
            Some(RunStatus::Ok)
        );

        let totals = s.tokens_for_day("2026-12-21").expect("totals");
        assert_eq!(totals.len(), 1);
        assert_eq!(totals[0].runs, 1);
        assert_eq!(totals[0].input_tokens, Some(3700));
        assert_eq!(totals[0].output_tokens, Some(310));
    }

    #[test]
    fn usage_rows_leave_out_earlier_days() {
        let mut s = Store::open_in_memory().expect("open");
        for (id, finished) in [
            ("T7", "2026-12-19T12:00:00Z"),
            ("T8", "2026-12-21T12:00:00Z"),
        ] {
            s.insert_task(&new_task(id, 42)).expect("insert");
            let mut r = result(id);
            r.finished_at = finished.into();
            s.finish(
                &r,
                &RunRecord {
                    stop: Some("exited"),
                    ..RunRecord::default()
                },
            )
            .expect("finish");
        }
        let since = s.usage_rows(Some("2026-12-21")).expect("rows");
        assert_eq!(since.len(), 1);
        assert_eq!(since[0].task_id, "T8");
        assert_eq!(s.usage_rows(None).expect("rows").len(), 2);
    }

    #[test]
    fn local_day_of_a_unix_time() {
        let s = Store::open_in_memory().expect("open");
        assert_eq!(s.local_day(1_797_854_400).expect("day"), "2026-12-21");
    }

    #[test]
    fn newer_schema_is_not_written() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.db");
        {
            let s = Store::open(&path).expect("open");
            s.conn
                .execute_batch("PRAGMA user_version = 99")
                .expect("bump");
        }
        let s = Store::open(&path).expect("reopen");
        assert!(s.is_read_only());
        assert!(matches!(
            s.insert_task(&new_task("T6", 1)),
            Err(StoreError::ReadOnly)
        ));
        let ro = Store::open_read_only(&path).expect("read only");
        assert!(ro.is_read_only());
    }

    #[test]
    fn active_counts_per_cli() {
        let s = Store::open_in_memory().expect("open");
        s.insert_task(&new_task("a", 1)).expect("insert");
        s.insert_task(&new_task("b", 1)).expect("insert");
        assert_eq!(
            s.active_counts().expect("counts"),
            vec![("codex".to_string(), 2)]
        );
    }

    fn store_task(s: &Store, id: &str, kind: TaskKind, created_unix: i64, model: Option<&str>) {
        s.insert_task(&NewTask {
            task_id: id,
            origin: Origin::Mcp,
            created_at: "2026-12-21T10:00:00Z",
            created_unix,
            kind,
            cli: CliId::Codex,
            model,
            auth_mode: AuthMode::ApiKey,
            cwd: "/repo",
            goal: "Review the auth module",
            run_dir: "/data/runs/x",
            owner_pid: 42,
            timeout_ms: 900_000,
        })
        .expect("insert");
    }

    #[test]
    fn limited_tasks_are_the_apps_until_the_login_works_again() {
        let mut s = Store::open_in_memory().expect("open");
        let add = |s: &mut Store,
                   id: &str,
                   origin: Origin,
                   created_unix: i64,
                   auth_mode: AuthMode,
                   error: Option<ErrorKind>| {
            s.insert_task(&NewTask {
                origin,
                created_unix,
                auth_mode,
                ..new_task(id, 42)
            })
            .expect("insert");
            let status = error.map_or(RunStatus::Ok, ErrorKind::status);
            finish_task(s, id, status, error, Vec::new());
        };
        let limit = Some(ErrorKind::LimitReached);
        let (key, login) = (AuthMode::ApiKey, AuthMode::Subscription);
        add(&mut s, "old", Origin::App, 5, login, limit);
        add(&mut s, "recovered", Origin::App, 20, key, limit);
        add(&mut s, "works", Origin::Mcp, 30, key, None);
        add(&mut s, "kept", Origin::App, 40, key, limit);
        add(&mut s, "other-login", Origin::App, 10, login, limit);
        add(&mut s, "not-the-apps", Origin::Mcp, 50, key, limit);
        assert_eq!(
            s.limited_task_ids(10).expect("ids"),
            ["other-login", "kept"]
        );
    }

    fn finish_task(
        s: &mut Store,
        id: &str,
        status: RunStatus,
        error: Option<ErrorKind>,
        usage_by_model: Vec<mandor_core::ModelUsage>,
    ) {
        let mut r = result(id);
        r.status = status;
        r.error = error.map(|kind| ErrorInfo {
            kind,
            message: "failed".into(),
            resets_unix: None,
        });
        r.usage_by_model = usage_by_model;
        s.finish(
            &r,
            &RunRecord {
                stop: Some("exited"),
                ..RunRecord::default()
            },
        )
        .expect("finish");
    }

    fn model_usage(model: &str, cost_usd: Option<f64>) -> mandor_core::ModelUsage {
        mandor_core::ModelUsage {
            model: model.into(),
            usage: Usage {
                input_tokens: Some(10),
                output_tokens: Some(5),
                cache_read_tokens: None,
                cache_write_tokens: None,
                reasoning_tokens: None,
                cost_usd,
                cost_source: if cost_usd.is_some() {
                    CostSource::Reported
                } else {
                    CostSource::Unknown
                },
            },
        }
    }

    #[test]
    fn worker_history_counts_only_finished_tasks_of_one_kind() {
        let mut s = Store::open_in_memory().expect("open");
        let now = 1_000_500;
        store_task(&s, "ok1", TaskKind::Review, now, None);
        finish_task(&mut s, "ok1", RunStatus::Ok, None, vec![]);
        store_task(&s, "ok2", TaskKind::Review, now, None);
        finish_task(&mut s, "ok2", RunStatus::Ok, None, vec![]);
        store_task(&s, "f1", TaskKind::Review, now, None);
        finish_task(
            &mut s,
            "f1",
            RunStatus::Failed,
            Some(ErrorKind::WorkerError),
            vec![],
        );
        store_task(&s, "t1", TaskKind::Review, now, None);
        finish_task(
            &mut s,
            "t1",
            RunStatus::Timeout,
            Some(ErrorKind::TimeoutTotal),
            vec![],
        );
        // Left out: failed for another reason, cancelled, orphaned, still active.
        store_task(&s, "f2", TaskKind::Review, now, None);
        finish_task(
            &mut s,
            "f2",
            RunStatus::Failed,
            Some(ErrorKind::SetupFailed),
            vec![],
        );
        store_task(&s, "c1", TaskKind::Review, now, None);
        finish_task(&mut s, "c1", RunStatus::Cancelled, None, vec![]);
        store_task(&s, "o1", TaskKind::Review, now, None);
        finish_task(
            &mut s,
            "o1",
            RunStatus::Failed,
            Some(ErrorKind::Orphaned),
            vec![],
        );
        store_task(&s, "r1", TaskKind::Review, now, None);
        s.set_running("r1", "2026-12-21T10:00:01Z")
            .expect("running");
        store_task(&s, "q1", TaskKind::Review, now, None);
        // Left out: another kind, and a task before the window.
        store_task(&s, "x1", TaskKind::Explore, now, None);
        finish_task(&mut s, "x1", RunStatus::Ok, None, vec![]);
        store_task(&s, "old", TaskKind::Review, 999_000, None);
        finish_task(&mut s, "old", RunStatus::Ok, None, vec![]);

        let rows = s
            .worker_history(TaskKind::Review, 1_000_000)
            .expect("history");
        assert_eq!(
            rows,
            vec![HistoryRow {
                cli: "codex".into(),
                model: None,
                auth_mode: AuthMode::ApiKey.as_str().into(),
                passed: 2,
                failed: 2,
                cost_usd: None,
                cost_tasks: 0,
            }]
        );
    }

    #[test]
    fn worker_history_sums_known_costs_and_keeps_requested_models_apart() {
        let mut s = Store::open_in_memory().expect("open");
        let now = 1_000_500;
        // Two usage rows with known costs: 0.01 + 0.02.
        store_task(&s, "a1", TaskKind::Review, now, Some("gpt-x"));
        finish_task(
            &mut s,
            "a1",
            RunStatus::Ok,
            None,
            vec![
                model_usage("m-a", Some(0.01)),
                model_usage("m-b", Some(0.02)),
            ],
        );
        // One usage row without a cost: the task has no known cost.
        store_task(&s, "a2", TaskKind::Review, now, Some("gpt-x"));
        finish_task(
            &mut s,
            "a2",
            RunStatus::Ok,
            None,
            vec![model_usage("m-a", Some(0.01)), model_usage("m-b", None)],
        );
        // Same reported model, but the default model was asked for.
        store_task(&s, "b1", TaskKind::Review, now, None);
        finish_task(
            &mut s,
            "b1",
            RunStatus::Ok,
            None,
            vec![model_usage("gpt-x", Some(0.5))],
        );

        let rows = s
            .worker_history(TaskKind::Review, 1_000_000)
            .expect("history");
        assert_eq!(rows.len(), 2);
        let requested = rows
            .iter()
            .find(|r| r.model.as_deref() == Some("gpt-x"))
            .expect("requested model row");
        assert_eq!(requested.passed, 2);
        assert_eq!(requested.cost_tasks, 1);
        assert!((requested.cost_usd.expect("known cost") - 0.03).abs() < 1e-9);
        let default = rows
            .iter()
            .find(|r| r.model.is_none())
            .expect("default model row");
        assert_eq!(default.passed, 1);
        assert_eq!(default.cost_tasks, 1);
        assert!((default.cost_usd.expect("known cost") - 0.5).abs() < 1e-9);
    }

    /// The `runs` columns a released Mandor (v0.4.0) knows, which it names when it inserts.
    const V0_4_RUN_INSERT: &str = "INSERT INTO runs (task_id, attempt, worker_pid, started_at,
        finished_at, stop, exit_code, signal, hard_killed)
        VALUES ('T1', 1, 7, '2026-12-21T10:00:01Z', '2026-12-21T10:01:00Z', 'exited', 0, NULL, 0)";

    /// A file made by the first schema only, as before the ladder.
    fn old_file(path: &Path) {
        let c = Connection::open(path).expect("open");
        c.execute_batch(MIGRATION_1).expect("schema 1");
        c.execute_batch("PRAGMA user_version = 1").expect("version");
    }

    #[test]
    fn old_file_gets_the_run_columns_once_and_v0_4_inserts_still_work() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.db");
        old_file(&path);
        {
            let s = Store::open(&path).expect("first open");
            assert!(missing_run_columns(&s.conn).expect("list").is_empty());
            assert!(missing_task_columns(&s.conn).expect("list").is_empty());
        }
        let s = Store::open(&path).expect("second open");
        assert!(!s.is_read_only());
        assert!(missing_run_columns(&s.conn).expect("list").is_empty());
        assert!(missing_task_columns(&s.conn).expect("list").is_empty());
        s.insert_task(&new_task("T1", 42)).expect("task");
        s.conn.execute(V0_4_RUN_INSERT, []).expect("v0.4 insert");
        let loaded = s.get_task("T1").expect("get_task").expect("task present");
        assert_eq!(loaded.task_id, "T1");
        let n: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM runs WHERE cli IS NULL", [], |r| {
                r.get(0)
            })
            .expect("count");
        assert_eq!(n, 1);
    }

    #[test]
    fn get_tasks_batches_lookup_across_chunks() {
        let s = Store::open_in_memory().expect("open");
        assert!(s.get_tasks(&[]).expect("empty").is_empty());
        s.insert_task(&new_task("T1", 10)).expect("insert T1");
        s.insert_task(&new_task("T2", 20)).expect("insert T2");
        s.insert_task(&new_task("T3", 30)).expect("insert T3");

        let mut ids: Vec<String> = (0..502).map(|i| format!("MISSING-{i}")).collect();
        ids.push("T1".into());
        ids.push("T2".into());
        ids.push("T2".into());
        ids.insert(10, "T3".into());
        let found = s.get_tasks(&ids).expect("batched lookup");
        assert_eq!(found.len(), 3);
        assert!(found.contains_key("T1"));
        assert!(found.contains_key("T2"));
        assert!(found.contains_key("T3"));
    }

    #[test]
    fn a_read_only_store_without_the_columns_still_reads_history() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.db");
        {
            let c = Connection::open(&path).expect("open");
            c.execute_batch(MIGRATION_1).expect("schema 1");
            c.execute_batch("PRAGMA user_version = 1").expect("version");
            c.execute(
                "INSERT INTO tasks (task_id, origin, created_at, created_unix, updated_at, kind,
                    cli, auth_mode, cwd, goal_preview, status, error_kind, run_dir, timeout_ms)
                 VALUES ('R1', 'mcp', '2026-12-21T10:00:00Z', 1000500, '2026-12-21T10:01:00Z',
                    'review', 'codex', 'api_key', '/repo', 'g', 'failed', 'worker_error', '/r', 1000)",
                [],
            )
            .expect("task");
            c.execute(
                "INSERT INTO runs (task_id, attempt, stop) VALUES ('R1', 1, 'exited')",
                [],
            )
            .expect("run");
        }
        let s = Store::open_read_only(&path).expect("read only");
        assert!(!missing_run_columns(&s.conn).expect("list").is_empty());
        let rows = s.worker_history(TaskKind::Review, 0).expect("history");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cli, "codex");
        assert_eq!(rows[0].failed, 1);
    }

    #[test]
    fn a_task_that_moved_counts_each_run_for_its_own_worker() {
        let mut s = Store::open_in_memory().expect("open");
        let now = 1_000_500;
        store_task(&s, "L1", TaskKind::Review, now, None);
        let mut first = result("L1");
        first.status = RunStatus::Failed;
        first.error = Some(ErrorInfo {
            kind: ErrorKind::WorkerError,
            message: "failed".into(),
            resets_unix: None,
        });
        let run = RunRecord {
            stop: Some("exited"),
            ..RunRecord::default()
        };
        s.add_run(&first, &run, 1).expect("first run");
        assert_eq!(s.usage_rows(None).expect("usage")[0].finished_task, None);
        s.next_worker("L1", CliId::Claude, Some("sonnet"), AuthMode::ApiKey, NOW)
            .expect("next worker");
        let mut second = result("L1");
        second.cli = CliId::Claude;
        second.model = Some("sonnet".into());
        s.finish(&second, &run).expect("second run");

        let rows = s.worker_history(TaskKind::Review, now).expect("history");
        assert_eq!(rows.len(), 2);
        let codex = rows.iter().find(|r| r.cli == "codex").expect("codex row");
        assert_eq!((codex.passed, codex.failed), (0, 1));
        let claude = rows.iter().find(|r| r.cli == "claude").expect("claude row");
        assert_eq!((claude.passed, claude.failed), (1, 0));
        assert_eq!(claude.model.as_deref(), Some("sonnet"));
    }

    #[test]
    fn a_run_without_the_columns_counts_for_the_tasks_worker() {
        let mut s = Store::open_in_memory().expect("open");
        let now = 1_000_500;
        store_task(&s, "O1", TaskKind::Review, now, None);
        finish_task(
            &mut s,
            "O1",
            RunStatus::Failed,
            Some(ErrorKind::WorkerError),
            vec![],
        );
        s.conn
            .execute(
                "UPDATE runs SET cli = NULL, model = NULL, auth_mode = NULL, status = NULL,
                    error_kind = NULL WHERE task_id = 'O1'",
                [],
            )
            .expect("make the run look old");
        let rows = s.worker_history(TaskKind::Review, now).expect("history");
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].cli.as_str(), rows[0].failed), ("codex", 1));
    }

    #[test]
    fn a_null_model_on_a_run_means_no_model_not_the_tasks() {
        let mut s = Store::open_in_memory().expect("open");
        let now = 1_000_500;
        store_task(&s, "N1", TaskKind::Review, now, Some("gpt-5"));
        let r = result("N1");
        let run = RunRecord {
            stop: Some("exited"),
            ..RunRecord::default()
        };
        s.finish(&r, &run).expect("finish");
        s.conn
            .execute("UPDATE runs SET model = NULL WHERE task_id = 'N1'", [])
            .expect("no model on the run");
        let rows = s.worker_history(TaskKind::Review, now).expect("history");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].model, None);
        assert_eq!(rows[0].passed, 1);
    }

    #[test]
    fn next_worker_changes_the_task_row() {
        let s = Store::open_in_memory().expect("open");
        store_task(&s, "W1", TaskKind::Review, 1_000_500, None);
        let auth = AuthMode::Subscription;
        s.next_worker("W1", CliId::Claude, Some("opus"), auth, NOW)
            .expect("next worker");
        let t = s.get_task("W1").expect("get").expect("row");
        assert_eq!(t.cli, "claude");
        assert_eq!(t.model.as_deref(), Some("opus"));
        assert_eq!(t.auth_mode, AuthMode::Subscription.as_str());
    }

    #[test]
    fn attempt_numbers_count_the_runs() {
        use mandor_core::result::Attempt;
        let mut s = Store::open_in_memory().expect("open");
        store_task(&s, "A1", TaskKind::Review, 1_000_500, None);
        let run = RunRecord {
            stop: Some("exited"),
            ..RunRecord::default()
        };
        let mut first = result("A1");
        first.status = RunStatus::Failed;
        first.error = Some(ErrorInfo {
            kind: ErrorKind::AcceptFailed,
            message: "failed".into(),
            resets_unix: None,
        });
        s.add_run(&first, &run, 1).expect("first run");
        s.next_worker("A1", CliId::Codex, None, AuthMode::ApiKey, NOW)
            .expect("next worker");
        let mut second = result("A1");
        second.attempts = vec![Attempt {
            number: 1,
            worker: "codex-api".into(),
            tier: 1,
            cli: CliId::Codex,
            model: None,
            auth_mode: AuthMode::ApiKey,
            error: None,
            usage: Usage::default(),
            duration_ms: 0,
        }];
        second.attempts.push(Attempt {
            number: 2,
            ..second.attempts[0].clone()
        });
        s.finish(&second, &run).expect("second run");
        let numbers: Vec<i64> = s
            .conn
            .prepare("SELECT attempt FROM runs WHERE task_id = 'A1' ORDER BY run_id")
            .expect("prepare")
            .query_map([], |r| r.get(0))
            .expect("query")
            .collect::<std::result::Result<_, _>>()
            .expect("rows");
        assert_eq!(numbers, vec![1, 2]);
        // The task asked for no model; usage names the one the CLI reported.
        let sql = "SELECT COUNT(*) FROM usage WHERE task_id = 'A1' AND model = 'gpt-x'";
        let reported: i64 = s.conn.query_row(sql, [], |r| r.get(0)).expect("count");
        assert_eq!(reported, 2);
    }

    const NOW: &str = "2026-12-21T10:02:00Z";

    #[test]
    fn a_later_run_that_ran_out_of_time_is_not_counted() {
        let mut s = Store::open_in_memory().expect("open");
        let now = 1_000_500;
        let run = RunRecord {
            stop: Some("timeout_total"),
            ..RunRecord::default()
        };
        let ended = |id: &str, status, kind| {
            let mut r = result(id);
            r.status = status;
            r.error = Some(ErrorInfo {
                kind,
                message: "failed".into(),
                resets_unix: None,
            });
            r
        };
        store_task(&s, "T1", TaskKind::Review, now, None);
        let first = ended("T1", RunStatus::Failed, ErrorKind::WorkerError);
        s.add_run(&first, &run, 1).expect("run 1");
        s.next_worker("T1", CliId::Claude, Some("sonnet"), AuthMode::ApiKey, NOW)
            .expect("next worker");
        let late = ended("T1", RunStatus::Timeout, ErrorKind::TimeoutTotal);
        s.add_run(&late, &run, 2).expect("run 2");
        let rows = s.worker_history(TaskKind::Review, now).expect("history");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!((rows[0].cli.as_str(), rows[0].failed), ("codex", 1));

        // The first run had the whole time limit, so it counts.
        store_task(&s, "T2", TaskKind::Edit, now, None);
        let first = ended("T2", RunStatus::Timeout, ErrorKind::TimeoutTotal);
        s.add_run(&first, &run, 1).expect("run");
        let rows = s.worker_history(TaskKind::Edit, now).expect("history");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].failed, 1);
    }

    #[test]
    fn add_run_waits_for_another_writer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.db");
        let mut s = Store::open(&path).expect("open");
        store_task(&s, "B1", TaskKind::Review, 1_000_500, None);
        let (locked, wait) = std::sync::mpsc::channel();
        let other = std::thread::spawn(move || {
            let c = Connection::open(&path).expect("second connection");
            c.execute_batch("BEGIN IMMEDIATE").expect("lock");
            locked.send(()).expect("send");
            std::thread::sleep(Duration::from_millis(300));
            c.execute_batch("COMMIT").expect("unlock");
        });
        wait.recv().expect("locked");
        let run = RunRecord {
            stop: Some("exited"),
            ..RunRecord::default()
        };
        s.add_run(&result("B1"), &run, 1).expect("add");
        other.join().expect("thread");
    }

    #[test]
    fn a_file_that_cannot_be_written_is_still_read() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("state.db");
        old_file(&path);
        {
            // Every file Mandor made is in WAL mode already.
            let c = Connection::open(&path).expect("open");
            let _: String = c
                .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
                .expect("wal");
        }
        let writable = std::fs::metadata(&path).expect("metadata").permissions();
        let mut read_only = writable.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).expect("make read-only");

        let opened = Store::open(&path).map(|s| {
            (
                s.is_read_only(),
                s.worker_history(TaskKind::Review, 0).map(|rows| rows.len()),
                s.get_task("none").map(|row| row.is_none()),
                s.insert_task(&new_task("T1", 1)),
            )
        });
        std::fs::set_permissions(&path, writable).expect("make writable again");

        let (is_read_only, history, row, insert) = opened.expect("open");
        assert!(is_read_only);
        assert_eq!(history.expect("history"), 0);
        assert!(row.expect("get"));
        assert!(matches!(insert, Err(StoreError::ReadOnly)));
    }

    #[test]
    fn several_runs_of_one_worker_count_as_one_task() {
        let run = RunRecord {
            stop: Some("exited"),
            ..RunRecord::default()
        };
        let failed_check = |id: &str, cost: f64| {
            let mut r = result(id);
            r.status = RunStatus::Failed;
            r.error = Some(ErrorInfo {
                kind: ErrorKind::AcceptFailed,
                message: "failed".into(),
                resets_unix: None,
            });
            r.usage_by_model = vec![model_usage("m", Some(cost))];
            r
        };
        let passed = |id: &str, cost: f64| {
            let mut r = result(id);
            r.usage_by_model = vec![model_usage("m", Some(cost))];
            r
        };
        let now = 1_000_500;

        let mut s = Store::open_in_memory().expect("open");
        store_task(&s, "P1", TaskKind::Review, now, None);
        s.add_run(&failed_check("P1", 0.25), &run, 1)
            .expect("run 1");
        s.finish(&passed("P1", 0.5), &run).expect("run 2");
        let rows = s.worker_history(TaskKind::Review, now).expect("history");
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].passed, rows[0].failed), (1, 0));
        assert_eq!((rows[0].cost_usd, rows[0].cost_tasks), (Some(0.75), 1));

        let mut s = Store::open_in_memory().expect("open");
        store_task(&s, "P2", TaskKind::Review, now, None);
        s.add_run(&failed_check("P2", 0.25), &run, 1)
            .expect("run 1");
        s.add_run(&failed_check("P2", 0.25), &run, 2)
            .expect("run 2");
        s.next_worker("P2", CliId::Claude, Some("sonnet"), AuthMode::ApiKey, NOW)
            .expect("next worker");
        s.finish(&passed("P2", 1.0), &run).expect("run 3");
        let rows = s.worker_history(TaskKind::Review, now).expect("history");
        assert_eq!(rows.len(), 2);
        let codex = rows.iter().find(|r| r.cli == "codex").expect("codex row");
        assert_eq!((codex.passed, codex.failed), (0, 1));
        assert_eq!((codex.cost_usd, codex.cost_tasks), (Some(0.5), 1));
        let claude = rows.iter().find(|r| r.cli == "claude").expect("claude row");
        assert_eq!((claude.passed, claude.failed), (1, 0));
    }

    #[test]
    fn a_worker_that_passed_after_more_than_two_runs_did_not_pass() {
        let run = RunRecord {
            stop: Some("exited"),
            ..RunRecord::default()
        };
        let now = 1_000_500;
        let mut s = Store::open_in_memory().expect("open");
        store_task(&s, "R1", TaskKind::Review, now, None);
        let mut failed = result("R1");
        failed.status = RunStatus::Failed;
        failed.error = Some(ErrorInfo {
            kind: ErrorKind::AcceptFailed,
            message: "failed".into(),
            resets_unix: None,
        });
        s.add_run(&failed, &run, 1).expect("run 1");
        s.add_run(&failed, &run, 2).expect("run 2");
        s.finish(&result("R1"), &run).expect("run 3");
        let rows = s.worker_history(TaskKind::Review, now).expect("history");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!((rows[0].passed, rows[0].failed), (0, 1));
    }

    #[test]
    fn add_run_writes_nothing_when_the_worker_never_started() {
        let mut s = Store::open_in_memory().expect("open");
        store_task(&s, "S1", TaskKind::Review, 1_000_500, None);
        s.add_run(&result("S1"), &RunRecord::default(), 1)
            .expect("add");
        let n: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM runs", [], |r| r.get(0))
            .expect("count");
        assert_eq!(n, 0);
    }
}
