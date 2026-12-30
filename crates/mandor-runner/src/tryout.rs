//! Runs the program with a task's waiting changes, so that the user sees it work before
//! deciding. It runs in a private copy: the user's folder is not touched, and the copy goes
//! away when the program ends or the user stops it.

use std::fs;
use std::future::Future;
use std::path::Path;
use std::time::{Duration, SystemTime};

use mandor_core::{ErrorKind, MandorError};
use serde::Serialize;

use crate::safe::{self, CancelSignal};
use crate::{Runner, io_err, new_task_id, valid_task_id, worktree};

/// Forgotten programs do not run for ever.
const LIMIT: Duration = Duration::from_secs(4 * 3600);

/// What the window follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TryEvent {
    /// The setup command of the folder runs in the copy.
    Setup,
    /// The program runs.
    Running,
    Output {
        line: String,
    },
}

impl Runner {
    /// Runs `command` in a copy with the changes of `id` until it ends or `cancel` fires.
    /// Returns the exit code when it ended by itself.
    pub async fn try_out(
        &self,
        cwd: &Path,
        id: &str,
        setup: Option<&str>,
        command: &str,
        mut on_event: impl FnMut(TryEvent),
        cancel: impl Future<Output = ()>,
    ) -> Result<Option<i32>, MandorError> {
        if self.inside_worker() {
            return Err(crate::recursion_error());
        }
        if !valid_task_id(id) {
            return Err(usage(format!("{id:?} is not a task id")));
        }
        mandor_core::spec::validate_accept(command)?;
        if let Some(cmd) = setup {
            mandor_core::spec::validate_setup(cmd)?;
        }
        let data = self
            .data_dir()
            .ok_or_else(|| usage("no Mandor data folder"))?;
        let mut cancel = CancelSignal::new(cancel);
        let located = worktree::locate(self.host(), data, cwd).await?;
        let mut wt =
            worktree::create_until(located, data, &new_task_id(SystemTime::now()), &mut cancel)
                .await?;
        let dir = data
            .join("verification")
            .join(new_task_id(SystemTime::now()));
        // Always remove the copy, including on errors and when it is stopped.
        let ran: Result<Option<i32>, MandorError> = async {
            fs::create_dir_all(&dir).map_err(|e| io_err("create", &dir, &e))?;
            if setup.is_some() {
                on_event(TryEvent::Setup);
            }
            self.set_up_copy(&mut wt, setup, &dir, &mut cancel).await?;
            let (_, with, _) = self.both_trees(&wt, id).await?;
            worktree::reset(&wt, &with).await?;
            if cancel.poll_now().await {
                return Ok(None);
            }
            on_event(TryEvent::Running);
            let line = |line| on_event(TryEvent::Output { line });
            safe::run_live(
                self.host(),
                command,
                &wt.worker_cwd(),
                LIMIT,
                line,
                &mut cancel,
            )
            .await
            .map_err(|why| MandorError::new(ErrorKind::SpawnFailed, why))
        }
        .await;
        worktree::remove(&wt).await;
        let _ = fs::remove_dir_all(&dir);
        ran
    }
}

fn usage(message: impl Into<String>) -> MandorError {
    MandorError::new(ErrorKind::Usage, message)
}
