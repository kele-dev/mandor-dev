//! A picture of the program before and after a task's changes. The folder's own picture
//! command runs in two private copies, one without the changes and one with them, and
//! Mandor keeps the two PNG files in the task's run folder.

use std::fs;
use std::future::Future;
use std::path::Path;
use std::time::SystemTime;

use mandor_core::write::AcceptOutcome;
use mandor_core::{ApplyState, ErrorKind, MandorError};

use crate::safe::{self, CancelSignal};
use crate::worktree::{self, Worktree};
use crate::{Runner, io_err, new_task_id, valid_task_id};

/// The largest picture that is kept.
const PICTURE_MAX_BYTES: u64 = 8 * 1024 * 1024;
/// The first eight bytes of every PNG file.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Which of the two pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Without the task's changes.
    Before,
    /// With the task's changes.
    After,
}

impl Side {
    /// The file name in the run folder.
    fn file(self) -> &'static str {
        match self {
            Side::Before => "before.png",
            Side::After => "after.png",
        }
    }

    fn subject(self) -> &'static str {
        match self {
            Side::Before => "the picture before the change",
            Side::After => "the picture after the change",
        }
    }
}

impl Runner {
    /// Makes both pictures of a task's changes and keeps them in its run folder. Returns the
    /// warnings of the copy. An earlier pair stays when a picture is not good.
    pub async fn make_pictures(
        &self,
        cwd: &Path,
        id: &str,
        setup: Option<&str>,
        command: &str,
        cancel: impl Future<Output = ()>,
    ) -> Result<Vec<String>, MandorError> {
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
        let located = worktree::locate(&self.host, data, cwd).await?;
        let mut wt =
            worktree::create_until(located, data, &new_task_id(SystemTime::now()), &mut cancel)
                .await?;
        let dir = data
            .join("verification")
            .join(new_task_id(SystemTime::now()));
        // Always remove the copy and the pictures, including on errors and cancellation.
        let made: Result<Vec<String>, MandorError> = async {
            fs::create_dir_all(&dir).map_err(|e| io_err("create", &dir, &e))?;
            let mut warnings = vec![];
            if let Some(warning) = wt.left_out.take() {
                warnings.push(warning);
            }
            if let Some(cmd) = setup {
                let run =
                    safe::run_setup(&self.host, cmd, &wt.worker_cwd(), &dir, &mut cancel).await;
                if cancel.fired() {
                    return Err(cancelled());
                }
                if !run.passed {
                    return Err(MandorError::new(
                        ErrorKind::SetupFailed,
                        crate::setup_failure(&run),
                    ));
                }
                worktree::mark_setup(&mut wt).await?;
            }
            let w = self
                .write_record(id)
                .ok_or_else(|| usage(format!("{id} has no record of changes")))?;
            if w.files.is_empty() || Path::new(&w.repo_root) != wt.repo_root {
                return Err(usage(format!("{id} has no changes in this project folder")));
            }
            // trees: (without the changes, with the changes).
            let (before, after) = match w.state {
                ApplyState::Pending => {
                    let after = self.stage_patches(&wt, &[id.to_string()]).await?;
                    (wt.diff_base.clone(), after)
                }
                ApplyState::Applied => {
                    let after = worktree::write_tree(&wt).await?;
                    if !self.take_out(&wt, id, &w).await {
                        return Err(usage(
                            "the same lines changed later, so there is no picture without this change",
                        ));
                    }
                    (worktree::write_tree(&wt).await?, after)
                }
                _ => {
                    return Err(usage(format!(
                        "{id} has no pending or applied changes to picture"
                    )));
                }
            };
            self.picture_at(&wt, &before, command, &dir, Side::Before, &mut cancel)
                .await?;
            self.picture_at(&wt, &after, command, &dir, Side::After, &mut cancel)
                .await?;
            self.keep_pictures(id, &dir)?;
            Ok(warnings)
        }
        .await;
        worktree::remove(&wt).await;
        let _ = fs::remove_dir_all(&dir);
        made
    }

    /// The saved picture, `None` when there is none. A link is never followed.
    pub fn picture(&self, id: &str, side: Side) -> Option<Vec<u8>> {
        if !valid_task_id(id) {
            return None;
        }
        let path = self.run_dir_of(id)?.join(side.file());
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > PICTURE_MAX_BYTES {
            return None;
        }
        let bytes = fs::read(&path).ok()?;
        bytes.starts_with(&PNG_SIGNATURE).then_some(bytes)
    }

    /// Puts the copy at `tree`, runs the picture command there and checks the file it wrote.
    async fn picture_at<F: Future<Output = ()>>(
        &self,
        wt: &Worktree,
        tree: &str,
        command: &str,
        dir: &Path,
        side: Side,
        cancel: &mut CancelSignal<F>,
    ) -> Result<(), MandorError> {
        worktree::reset(wt, tree).await?;
        if cancel.poll_now().await {
            return Err(cancelled());
        }
        // An old picture must never count as the new one.
        let target = dir.join(side.file());
        let _ = fs::remove_file(&target);
        let run =
            safe::run_picture(&self.host, command, &wt.worker_cwd(), dir, &target, cancel).await;
        if cancel.fired() {
            return Err(cancelled());
        }
        check_picture(&target, side, &run)
    }

    /// Replaces the pair in the run folder with the two new pictures. Each is copied under a
    /// temporary name in the run folder first, because a rename can fail between drives.
    fn keep_pictures(&self, id: &str, dir: &Path) -> Result<(), MandorError> {
        let run_dir = self
            .run_dir_of(id)
            .ok_or_else(|| usage(format!("{id:?} is not a task id")))?;
        for side in [Side::Before, Side::After] {
            let temp = run_dir.join(format!("{}.tmp", side.file()));
            let kept = run_dir.join(side.file());
            let copied =
                fs::copy(dir.join(side.file()), &temp).and_then(|_| fs::rename(&temp, &kept));
            if let Err(e) = copied {
                let _ = fs::remove_file(&temp);
                return Err(io_err("keep", &kept, &e));
            }
        }
        Ok(())
    }
}

/// Checks the file a picture command wrote: it must have exited with 0, be a regular file of
/// at most 8 MB and start with the PNG signature.
fn check_picture(path: &Path, side: Side, run: &AcceptOutcome) -> Result<(), MandorError> {
    let bad = |why: String| {
        let mut message = format!("{} {why}", side.subject());
        if !run.output_tail.is_empty() {
            message.push_str(":\n");
            message.push_str(&run.output_tail);
        }
        usage(message)
    };
    if !run.passed {
        let why = if run.timed_out {
            "took too long and was stopped".to_string()
        } else {
            match run.exit_code {
                Some(code) => format!("failed with exit code {code}"),
                None => "could not run".to_string(),
            }
        };
        return Err(bad(why));
    }
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        _ => return Err(bad("wrote no file".into())),
    };
    if meta.len() > PICTURE_MAX_BYTES {
        return Err(bad("was larger than 8 MB".into()));
    }
    let bytes = fs::read(path).map_err(|_| bad("wrote no file".into()))?;
    if !bytes.starts_with(&PNG_SIGNATURE) {
        return Err(bad("is not a PNG".into()));
    }
    Ok(())
}

fn usage(message: impl Into<String>) -> MandorError {
    MandorError::new(ErrorKind::Usage, message)
}

fn cancelled() -> MandorError {
    MandorError::new(
        ErrorKind::Cancelled,
        "the making of the pictures was cancelled",
    )
}
