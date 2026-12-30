//! Finds the applied task that made a folder's check fail. The applied changes are taken
//! out of a private copy one by one, newest first, and the check runs on each state.

use std::path::Path;
use std::time::SystemTime;

use mandor_core::write::{AcceptOutcome, WriteOutcome};
use mandor_core::{ApplyState, ErrorKind, MandorError};
use serde::Serialize;

use crate::safe::CancelSignal;
use crate::worktree::{self, Worktree};
use crate::{Runner, io_err, new_task_id, parts, safe};

/// The most tasks one search takes out.
const MAX_TASKS: usize = 8;

/// What the search for the task that broke the folder's check found.
#[derive(Debug, Serialize)]
pub struct CulpritSearch {
    /// The task the check started to fail with: it passes before this task's changes and
    /// fails with them. `None` when it passes now, or in none of the states without `tried`.
    pub culprit: Option<String>,
    /// The applied tasks that were taken out, newest first. Empty when the check passes.
    pub tried: Vec<String>,
    /// Applied tasks whose changes no longer come out, because the same lines changed later.
    pub stuck: Vec<String>,
    /// The check in the folder as it is now.
    pub check: AcceptOutcome,
    pub warnings: Vec<String>,
}

impl Runner {
    pub async fn find_culprit(
        &self,
        cwd: &Path,
        setup: Option<&str>,
        check: &str,
        cancel: impl Future<Output = ()>,
    ) -> Result<CulpritSearch, MandorError> {
        if self.inside_worker() {
            return Err(crate::recursion_error());
        }
        mandor_core::spec::validate_accept(check)?;
        if let Some(cmd) = setup {
            mandor_core::spec::validate_setup(cmd)?;
        }
        let data = self
            .data_dir()
            .ok_or_else(|| MandorError::new(ErrorKind::Usage, "no Mandor data folder"))?;
        let mut cancel = CancelSignal::new(cancel);
        let located = worktree::locate(&self.host, data, cwd).await?;
        let mut wt =
            worktree::create_until(located, data, &new_task_id(SystemTime::now()), &mut cancel)
                .await?;
        let dir = data
            .join("verification")
            .join(new_task_id(SystemTime::now()));
        // Always remove the copy and the logs, including on errors and cancellation.
        let searched: Result<CulpritSearch, MandorError> = async {
            std::fs::create_dir_all(&dir).map_err(|e| io_err("create", &dir, &e))?;
            let mut warnings = vec![];
            if let Some(warning) = wt.left_out.take() {
                warnings.push(warning);
            }
            // Read after the copy is made: a task applied meanwhile is not in the copy, so
            // it ends up as stuck and is never blamed.
            let mut tasks: Vec<(String, WriteOutcome)> = self
                .recent_writes(usize::MAX)
                .into_iter()
                .filter(|(_, w)| {
                    w.state == ApplyState::Applied
                        && !w.files.is_empty()
                        && Path::new(&w.repo_root) == wt.repo_root
                })
                .collect();
            tasks.sort_by(|(a, x), (b, y)| (&y.updated_at, b).cmp(&(&x.updated_at, a)));
            tasks.truncate(MAX_TASKS);
            if tasks.is_empty() {
                return Err(MandorError::new(
                    ErrorKind::Usage,
                    "no applied changes to search",
                ));
            }
            self.set_up_copy(&mut wt, setup, &dir, &mut cancel).await?;
            let base = wt.diff_base.clone();
            let now = self.check_at(&wt, &base, check, &dir, &mut cancel).await?;
            if now.passed {
                return Ok(CulpritSearch {
                    culprit: None,
                    tried: vec![],
                    stuck: vec![],
                    check: now,
                    warnings,
                });
            }
            // trees[k] is the copy without the k newest tried tasks; trees[0] is failing.
            let mut trees = vec![base.clone()];
            let mut tried = vec![];
            let mut stuck = vec![];
            worktree::reset(&wt, &base).await?;
            for (id, w) in &tasks {
                if self.take_out(&wt, id, w).await {
                    trees.push(worktree::write_tree(&wt).await?);
                    tried.push(id.clone());
                } else {
                    stuck.push(id.clone());
                }
            }
            let n = tried.len();
            let mut culprit = None;
            // When the state without all of them passes, halving finds a culprit in few checks.
            // Otherwise the check was red before them too. It may still have been green in
            // between, so each state is tried, from the newest on.
            let (mut red, mut green) = (0, n);
            let mut found = n > 0
                && self
                    .check_at(&wt, &trees[n], check, &dir, &mut cancel)
                    .await?
                    .passed;
            if !found {
                for (k, tree) in trees.iter().enumerate().take(n).skip(1) {
                    if self
                        .check_at(&wt, tree, check, &dir, &mut cancel)
                        .await?
                        .passed
                    {
                        (red, green, found) = (k - 1, k, true);
                        break;
                    }
                }
            }
            if found {
                while green - red > 1 {
                    let mid = (red + green) / 2;
                    if self
                        .check_at(&wt, &trees[mid], check, &dir, &mut cancel)
                        .await?
                        .passed
                    {
                        green = mid;
                    } else {
                        red = mid;
                    }
                }
                culprit = Some(tried[green - 1].clone());
            }
            Ok(CulpritSearch {
                culprit,
                tried,
                stuck,
                check: now,
                warnings,
            })
        }
        .await;
        worktree::remove(&wt).await;
        let _ = std::fs::remove_dir_all(&dir);
        searched
    }

    /// Puts the copy at `tree` and runs the check there.
    pub(super) async fn check_at<F: Future<Output = ()>>(
        &self,
        wt: &Worktree,
        tree: &str,
        check: &str,
        dir: &Path,
        cancel: &mut CancelSignal<F>,
    ) -> Result<AcceptOutcome, MandorError> {
        worktree::reset(wt, tree).await?;
        if cancel.poll_now().await {
            return Err(cancelled());
        }
        let outcome = safe::run_accept(&self.host, check, &wt.worker_cwd(), dir, cancel).await;
        if cancel.fired() {
            return Err(cancelled());
        }
        Ok(outcome)
    }

    /// Runs the setup command in the copy, when there is one, and marks the tree it leaves as
    /// not the worker's work. The searches and the pictures all start this way.
    pub(super) async fn set_up_copy<F: Future<Output = ()>>(
        &self,
        wt: &mut Worktree,
        setup: Option<&str>,
        dir: &Path,
        cancel: &mut CancelSignal<F>,
    ) -> Result<(), MandorError> {
        let Some(cmd) = setup else {
            return Ok(());
        };
        let run = safe::run_setup(&self.host, cmd, &wt.worker_cwd(), dir, cancel).await;
        if cancel.fired() {
            return Err(MandorError::new(
                ErrorKind::Cancelled,
                "cancelled while the setup command ran",
            ));
        }
        if !run.passed {
            return Err(MandorError::new(
                ErrorKind::SetupFailed,
                crate::setup_failure(&run),
            ));
        }
        worktree::mark_setup(wt).await
    }

    /// Takes one task's changes out of the copy. Git changes nothing when they do not fit,
    /// so a false result leaves the copy as it was.
    pub(super) async fn take_out(&self, wt: &Worktree, id: &str, w: &WriteOutcome) -> bool {
        // Only what was applied is in the folder.
        let Some(Ok(patch)) = self
            .run_dir_of(id)
            .map(|d| parts::patch_file(&d, &w.files, &w.left_out))
        else {
            return false;
        };
        if w.files
            .iter()
            .any(|f| !safe::no_link_in_path(&wt.path, &f.path))
        {
            return false;
        }
        wt.git
            .run_os(
                &wt.path,
                vec![
                    "apply".into(),
                    "--index".into(),
                    "--reverse".into(),
                    "--whitespace=nowarn".into(),
                    "--".into(),
                    patch.into_os_string(),
                ],
            )
            .await
            .is_ok_and(|out| out.ok)
    }
}

fn cancelled() -> MandorError {
    MandorError::new(
        ErrorKind::Cancelled,
        "the search for the culprit was cancelled",
    )
}
