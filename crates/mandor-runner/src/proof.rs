//! Which changes of a task the folder's check does not need. The check runs on a private copy
//! with all the task's changes, then once for each changed file with only that file put back
//! to its state before the task. A file whose put-back still passes is one the check does not
//! guard. Test files are never tried: a check passes without a new test of course.

use std::ffi::OsString;
use std::future::Future;
use std::path::Path;
use std::time::SystemTime;

use mandor_core::write::{AcceptOutcome, ChangeKind, FileDiff};
use mandor_core::{ErrorKind, MandorError};
use serde::Serialize;

use crate::safe::{self, CancelSignal};
use crate::test_files::is_test_file;
use crate::worktree::{self, Worktree};
use crate::{Runner, io_err, new_task_id, valid_task_id};

/// The most files that are tried. Files past this are `unknown`.
const MAX_FILES: usize = 12;

/// What the check says about each changed file of a task.
#[derive(Debug, Serialize)]
pub struct ProofMap {
    /// The check with all changes. When it did not pass, no file was tried.
    pub check: AcceptOutcome,
    /// Files without which the check still passes.
    pub unneeded: Vec<String>,
    /// Files without which the check fails with an exit code.
    pub needed: Vec<String>,
    /// Files that were not tried, or whose check timed out or could not run.
    pub unknown: Vec<String>,
    pub warnings: Vec<String>,
}

impl Runner {
    /// Says which changes of a task the folder's check needs. See the module doc.
    pub async fn prove_changes(
        &self,
        cwd: &Path,
        id: &str,
        setup: Option<&str>,
        check: &str,
        cancel: impl Future<Output = ()>,
    ) -> Result<ProofMap, MandorError> {
        if self.inside_worker() {
            return Err(crate::recursion_error());
        }
        if !valid_task_id(id) {
            return Err(usage(format!("{id:?} is not a task id")));
        }
        mandor_core::spec::validate_accept(check)?;
        if let Some(cmd) = setup {
            mandor_core::spec::validate_setup(cmd)?;
        }
        let data = self
            .data_dir()
            .ok_or_else(|| usage("no Mandor data folder"))?;
        let mut cancel = CancelSignal::new(cancel);
        let located = worktree::locate(&self.host, data, cwd).await?;
        let mut wt =
            worktree::create_until(located, data, &new_task_id(SystemTime::now()), &mut cancel)
                .await?;
        let dir = data
            .join("verification")
            .join(new_task_id(SystemTime::now()));
        // Always remove the copy and the logs, including on errors and cancellation.
        let proved: Result<ProofMap, MandorError> = async {
            std::fs::create_dir_all(&dir).map_err(|e| io_err("create", &dir, &e))?;
            let mut warnings = vec![];
            if let Some(warning) = wt.left_out.take() {
                warnings.push(warning);
            }
            self.set_up_copy(&mut wt, setup, &dir, &mut cancel).await?;
            let (before, after, files) = self.both_trees(&wt, id).await?;
            // Decided before the first check runs: test files are not tried.
            let candidates: Vec<FileDiff> = files
                .into_iter()
                .filter(|f| !is_test_file(&f.path))
                .collect();
            if candidates.is_empty() {
                return Err(usage(
                    "only test files changed, so there is nothing to leave out",
                ));
            }
            let now = self.check_at(&wt, &after, check, &dir, &mut cancel).await?;
            let passed = now.passed;
            let mut proof = ProofMap {
                check: now,
                unneeded: vec![],
                needed: vec![],
                unknown: vec![],
                warnings,
            };
            if !passed {
                return Ok(proof);
            }
            for (i, file) in candidates.iter().enumerate() {
                if cancel.poll_now().await {
                    return Err(cancelled());
                }
                if i >= MAX_FILES {
                    proof.unknown.push(file.path.clone());
                    continue;
                }
                worktree::reset(&wt, &after).await?;
                if !self.put_back(&wt, &before, file).await {
                    proof.unknown.push(file.path.clone());
                    continue;
                }
                // Nothing was left out when the copy is the same as with all changes.
                let tree = worktree::write_tree(&wt).await?;
                if tree == after {
                    proof.unknown.push(file.path.clone());
                    continue;
                }
                let outcome = self.check_at(&wt, &tree, check, &dir, &mut cancel).await?;
                if outcome.passed {
                    proof.unneeded.push(file.path.clone());
                } else if !outcome.timed_out && outcome.exit_code.is_some() {
                    proof.needed.push(file.path.clone());
                } else {
                    proof.unknown.push(file.path.clone());
                }
            }
            if cancel.poll_now().await {
                return Err(cancelled());
            }
            Ok(proof)
        }
        .await;
        worktree::remove(&wt).await;
        let _ = std::fs::remove_dir_all(&dir);
        proved
    }

    /// Puts one file of the copy back to `before`; an added file is removed. False when the
    /// file sits behind a link or git refuses.
    async fn put_back(&self, wt: &Worktree, before: &str, file: &FileDiff) -> bool {
        if !safe::no_link_in_path(&wt.path, &file.path) {
            return false;
        }
        let args: Vec<OsString> = match file.change {
            ChangeKind::Added => vec![
                "--literal-pathspecs".into(),
                "rm".into(),
                "-q".into(),
                "-f".into(),
                "--".into(),
                file.path.clone().into(),
            ],
            ChangeKind::Modified | ChangeKind::Deleted => vec![
                "--literal-pathspecs".into(),
                "checkout".into(),
                before.into(),
                "--".into(),
                file.path.clone().into(),
            ],
        };
        wt.git.run_os(&wt.path, args).await.is_ok_and(|out| out.ok)
    }
}

fn usage(message: impl Into<String>) -> MandorError {
    MandorError::new(ErrorKind::Usage, message)
}

fn cancelled() -> MandorError {
    MandorError::new(
        ErrorKind::Cancelled,
        "the check of the changes was cancelled",
    )
}
