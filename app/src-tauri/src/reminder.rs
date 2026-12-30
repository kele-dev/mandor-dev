//! Reminders for a usage limit that resets. A task that hits the limit of a login leaves
//! a reminder for that login (one per CLI, auth mode and provider), so the user can start
//! the task again when the limit resets. A later result of the same login replaces it, and
//! an ok result removes it. Mandor starts nothing by itself: the reminder is only a
//! notification. The reminders are kept in memory and read again from the task history at
//! the start, so a limit that was reached before the app started is still remembered. The
//! clock is checked every 30 seconds, not with one long timer, because the computer may
//! sleep and a timer would then fire late.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use mandor_core::{AuthMode, CliId, ErrorKind, RunStatus, WorkerResult};
use tauri::{AppHandle, Manager};

use crate::commands::now_unix;
use crate::{AppState, notify};

/// A reset further away than this is not trusted: the CLI gave a wrong time.
const WINDOW: i64 = 32 * 24 * 60 * 60;

/// How often the reminders are checked against the clock.
const CHECK_EVERY: Duration = Duration::from_secs(30);

/// One reminder per login: the CLI, its auth mode and its provider.
type Key = (CliId, AuthMode, Option<String>);

/// A task that waits for a usage limit of its login to reset.
#[derive(Debug, Clone)]
pub(crate) struct Reminder {
    pub task_id: String,
    pub project: String,
    pub goal: String,
    pub cli_name: &'static str,
    pub resets_unix: i64,
}

#[derive(Debug, Default)]
pub(crate) struct Reminders(Mutex<HashMap<Key, Reminder>>);

impl Reminders {
    fn map(&self) -> MutexGuard<'_, HashMap<Key, Reminder>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records the result of a finished task. An ok result removes the reminder of its
    /// login, whoever started the task. A reached limit of an app task sets the reminder
    /// when the reset is in the future and within `WINDOW`. Anything else changes nothing.
    pub(crate) fn note(
        &self,
        task_id: &str,
        project: &str,
        goal: &str,
        from_app: bool,
        result: &WorkerResult,
        now: i64,
    ) {
        let key = (result.cli, result.auth_mode, result.provider.clone());
        if matches!(result.status, RunStatus::Ok) {
            self.map().remove(&key);
            return;
        }
        let Some(error) = &result.error else { return };
        if !from_app || error.kind != ErrorKind::LimitReached {
            return;
        }
        let Some(resets_unix) = error.resets_unix else {
            return;
        };
        if resets_unix <= now || resets_unix > now + WINDOW {
            return;
        }
        let reminder = Reminder {
            task_id: task_id.to_string(),
            project: project.to_string(),
            goal: goal.to_string(),
            cli_name: result.cli.display_name(),
            resets_unix,
        };
        self.map().insert(key, reminder);
    }

    /// Removes and returns the reminders whose reset time has come.
    pub(crate) fn take_due(&self, now: i64) -> Vec<Reminder> {
        let mut map = self.map();
        let due: Vec<Key> = map
            .iter()
            .filter(|(_, r)| r.resets_unix <= now)
            .map(|(key, _)| key.clone())
            .collect();
        due.iter().filter_map(|key| map.remove(key)).collect()
    }

    /// Adds the reminders read from the history, but never over one that a task of this
    /// session has already set.
    fn seed(&self, found: Reminders) {
        let found = found.0.into_inner().unwrap_or_else(|e| e.into_inner());
        let mut map = self.map();
        for (key, reminder) in found {
            map.entry(key).or_insert(reminder);
        }
    }
}

/// Starts the reminder loop. It first reads the limits of the last window from the task
/// history, then checks the clock every `CHECK_EVERY`.
pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let history = {
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || history(&app)).await
        };
        if let Ok(found) = history {
            app.state::<AppState>().engine.reminders.seed(found);
        }
        loop {
            tokio::time::sleep(CHECK_EVERY).await;
            let due = app
                .state::<AppState>()
                .engine
                .reminders
                .take_due(now_unix());
            for reminder in &due {
                notify::remind(&app, reminder);
            }
        }
    });
}

/// The reminders of the app's limited tasks of the last window whose folder is still known.
fn history(app: &AppHandle) -> Reminders {
    let state = app.state::<AppState>();
    let now = now_unix();
    let found = Reminders::default();
    for (row, result) in state.engine.runner().limited_tasks(now - WINDOW) {
        let Some(project) = state.config().project(&row.cwd).map(|p| p.path.clone()) else {
            continue;
        };
        found.note(
            &row.task_id,
            &project,
            &row.goal_preview,
            true,
            &result,
            now,
        );
    }
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use mandor_core::result::{ErrorInfo, RESULT_SCHEMA};
    use mandor_core::{SummarySource, Usage};

    const NOW: i64 = 1_800_000_000;
    const PROJECT: &str = r"C:\Users\ana\proyek\mandor";

    fn limited(cli: CliId, provider: Option<&str>, resets: Option<i64>) -> WorkerResult {
        WorkerResult {
            schema: RESULT_SCHEMA.into(),
            task_id: "t1".into(),
            cli,
            model: None,
            auth_mode: AuthMode::Subscription,
            status: RunStatus::Failed,
            error: Some(ErrorInfo {
                kind: ErrorKind::LimitReached,
                message: "limit".into(),
                resets_unix: resets,
            }),
            summary: String::new(),
            summary_source: SummarySource::None,
            final_text: None,
            session_id: None,
            files_changed: vec![],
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
            provider: provider.map(Into::into),
            receipt: None,
        }
    }

    fn ok() -> WorkerResult {
        WorkerResult {
            status: RunStatus::Ok,
            error: None,
            ..limited(CliId::Claude, None, None)
        }
    }

    #[test]
    fn a_limited_task_is_due_once_at_its_reset() {
        let r = Reminders::default();
        r.note(
            "t1",
            PROJECT,
            "Periksa kode",
            true,
            &limited(CliId::Claude, None, Some(NOW + 100)),
            NOW,
        );
        assert!(r.take_due(NOW + 99).is_empty());
        let due = r.take_due(NOW + 100);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].task_id, "t1");
        assert_eq!(due[0].project, PROJECT);
        assert_eq!(due[0].goal, "Periksa kode");
        assert_eq!(due[0].cli_name, CliId::Claude.display_name());
        assert!(r.take_due(NOW + 200).is_empty());
    }

    #[test]
    fn an_ok_result_removes_the_reminder_also_from_mcp() {
        let r = Reminders::default();
        r.note(
            "t1",
            PROJECT,
            "a",
            true,
            &limited(CliId::Claude, None, Some(NOW + 100)),
            NOW,
        );
        r.note("t2", PROJECT, "b", false, &ok(), NOW);
        assert!(r.take_due(NOW + 200).is_empty());
    }

    #[test]
    fn a_limited_mcp_task_sets_none() {
        let r = Reminders::default();
        r.note(
            "t1",
            PROJECT,
            "a",
            false,
            &limited(CliId::Claude, None, Some(NOW + 100)),
            NOW,
        );
        assert!(r.take_due(NOW + 200).is_empty());
    }

    #[test]
    fn a_past_or_too_far_reset_sets_none() {
        let r = Reminders::default();
        r.note(
            "t1",
            PROJECT,
            "a",
            true,
            &limited(CliId::Claude, None, Some(NOW)),
            NOW,
        );
        r.note(
            "t2",
            PROJECT,
            "b",
            true,
            &limited(CliId::Codex, None, Some(NOW + WINDOW + 1)),
            NOW,
        );
        r.note(
            "t3",
            PROJECT,
            "c",
            true,
            &limited(CliId::Claude, None, None),
            NOW,
        );
        assert!(r.take_due(NOW + WINDOW * 2).is_empty());
    }

    #[test]
    fn two_tasks_of_one_login_give_one_reminder_the_later() {
        let r = Reminders::default();
        r.note(
            "t1",
            PROJECT,
            "a",
            true,
            &limited(CliId::Claude, None, Some(NOW + 100)),
            NOW,
        );
        r.note(
            "t2",
            PROJECT,
            "b",
            true,
            &limited(CliId::Claude, None, Some(NOW + 200)),
            NOW,
        );
        let due = r.take_due(NOW + 300);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].task_id, "t2");
    }

    #[test]
    fn other_logins_keep_their_own_reminder() {
        let r = Reminders::default();
        r.note(
            "t1",
            PROJECT,
            "a",
            true,
            &limited(CliId::Claude, None, Some(NOW + 100)),
            NOW,
        );
        r.note(
            "t2",
            PROJECT,
            "b",
            true,
            &limited(CliId::Claude, Some("my-gw"), Some(NOW + 100)),
            NOW,
        );
        assert_eq!(r.take_due(NOW + 100).len(), 2);
    }
}
