//! Replay completed tasks in a disposable worktree. Only the caller's trusted folder
//! settings supply commands. A worker response or a saved task cannot supply one.

use std::collections::HashSet;
use std::path::Path;
use std::time::SystemTime;

use mandor_core::context::{ContextRef, MAX_CONTEXT_REFS};
use mandor_core::write::AcceptOutcome;
use mandor_core::{
    ApplyMode, ApplyState, CliId, ErrorKind, MandorError, TaskKind, TaskSpec, WriteOutcome, tr,
};
use serde::{Deserialize, Serialize};

use crate::safe::CancelSignal;
use crate::stage::EARLIER_PROMPTS_FILE;
use crate::worktree::Worktree;
use crate::{
    PATCH_FILE, Runner, Task, gate, io_err, new_task_id, ref_in, safe, worktree, write_json,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatchInputs {
    pub tasks: Vec<String>,
    /// A review requested after a successful rehearsal must see that exact tree.
    pub expected_tree: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Rehearsal {
    pub tasks: Vec<String>,
    pub before: Option<AcceptOutcome>,
    /// Absent if the test did not reproduce the expected failure.
    pub after: Option<AcceptOutcome>,
    pub tree: Option<String>,
    pub warnings: Vec<String>,
}

fn invalid(reason: impl Into<String>) -> MandorError {
    MandorError::new(ErrorKind::Usage, reason)
}

/// Adds the newest reference; the oldest makes room.
fn push_ref(context: &mut Vec<ContextRef>, past: ContextRef) {
    context.push(past);
    context.drain(..context.len().saturating_sub(MAX_CONTEXT_REFS));
}

impl Task {
    /// Only a human in the window or CLI may settle a verification candidate.
    pub fn require_user_decision(&mut self) {
        if let Some(dir) = self.run_dir() {
            let path = dir.join("user-decision");
            if let Err(e) = std::fs::write(&path, []) {
                self.prep_error = Some(io_err("write", &path, &e));
            }
        }
    }

    /// A revision is a new manual patch against the original folder, not an incremental
    /// patch against a worktree that will cease to exist.
    pub fn use_patches(&mut self, inputs: PatchInputs) {
        if self.route.is_some()
            || !(1..=4).contains(&inputs.tasks.len())
            || !(self.spec.kind == TaskKind::Review
                || (self.spec.kind == TaskKind::Edit
                    && self.spec.apply == ApplyMode::Manual
                    && inputs.tasks.len() == 1))
        {
            self.prep_error = Some(invalid(
                "patch inputs need a named reviewer or a manual revision",
            ));
        }
        self.patches = Some(inputs);
    }
}

impl Runner {
    /// Whether only the user may settle the changes of task `id`.
    pub fn awaits_user(&self, id: &str) -> bool {
        self.run_dir_of(id)
            .is_some_and(|dir| dir.join("user-decision").try_exists().unwrap_or(true))
    }

    /// Makes the prepared `task` a reply to the finished task `id`: it goes on in that task's
    /// session where Codex can, and takes along the changes of `id` that still wait. Call it
    /// after [`Runner::prepare`].
    pub fn reply(&self, task: &mut Task, id: &str) {
        if task.prep_error.is_some() {
            return;
        }
        let (Some(old), Some(result)) = (self.load_spec(id), self.load_result(id)) else {
            task.prep_error = Some(invalid(format!("no finished task {id}")));
            return;
        };
        if old.cwd != task.spec.cwd || old.kind != task.spec.kind {
            task.prep_error = Some(invalid(format!(
                "{id} ran in another folder or was another kind of task"
            )));
            return;
        }
        if self.awaits_user(id) {
            task.prep_error = Some(invalid(format!(
                "only the user decides about the changes of {id}"
            )));
            return;
        }

        let provider = |s: &TaskSpec| s.provider.as_ref().map(|p| p.id.clone());
        if task.spec.cli == CliId::Codex
            && old.cli == task.spec.cli
            && old.auth == task.spec.auth
            && provider(&old) == provider(&task.spec)
            && old.agent.is_some()
        {
            task.spec.resume = result.session_id;
            // The rest of the spec was checked when it was prepared.
            if task.spec.validate().is_err() {
                task.spec.resume = None;
            }
        }
        // A terminal needs the length of what the session already got.
        if task.spec.resume.is_some() && !self.keep_earlier_prompts(task, id) {
            task.spec.resume = None;
        }
        let known = task.context.iter().position(|r| r.task_id == id);
        if task.spec.resume.is_some() {
            // The session knows these.
            if let Some(last) = known {
                task.context.drain(..=last);
            }
        } else {
            if known.is_none()
                && let Some(dir) = self.run_dir_of(id)
                && let Some(past) = ref_in(&dir.to_string_lossy(), id.to_string())
            {
                push_ref(&mut task.context, past);
            }
            let cli = task.spec.cli.display_name();
            task.warnings.push(tr!(
                "{cli} started a new session for this reply; it got the earlier answer",
                "{cli} memulai sesi baru untuk balasan ini; jawaban sebelumnya ikut diberikan"
            ));
        }

        if !task.spec.kind.is_read_only()
            && self
                .write_record(id)
                .is_some_and(|w| w.state == ApplyState::Pending && !w.files.is_empty())
        {
            task.patches = Some(PatchInputs {
                tasks: vec![id.to_string()],
                expected_tree: None,
            });
            task.supersedes = Some(id.to_string());
            // The saved command is never run, so without it the user decides.
            if old.accept.is_some() && old.accept != task.spec.accept {
                task.spec.apply = ApplyMode::Manual;
                task.warnings.push(tr!(
                    "the check of the earlier task does not run for this reply, so its changes wait for you",
                    "pemeriksaan tugas sebelumnya tidak dijalankan untuk balasan ini, jadi perubahannya menunggu keputusanmu"
                ));
            }
        }
        if !task.spec.kind.is_read_only()
            && self
                .write_record(id)
                .is_some_and(|w| w.state == ApplyState::Conflict && !w.files.is_empty())
        {
            task.merge = Some(id.to_string());
            task.supersedes = Some(id.to_string());
            // Two versions of the same lines came together: the user looks at the outcome.
            task.spec.apply = ApplyMode::Manual;
        }
        if let Some(dir) = &task.run_dir {
            // Best effort: the run itself uses the spec in memory.
            let _ = task.save_spec(dir);
        }
    }

    /// Writes what the session of task `id` got so far into the run folder of `task`; false
    /// when that is not known.
    fn keep_earlier_prompts(&self, task: &Task, id: &str) -> bool {
        let (Some(old), Some(new)) = (self.run_dir_of(id), task.run_dir()) else {
            return false;
        };
        let Ok(last) = std::fs::read_to_string(old.join("prompt.txt")) else {
            return false;
        };
        let before = std::fs::read_to_string(old.join(EARLIER_PROMPTS_FILE)).unwrap_or_default();
        // Then it is not word for word what the session got.
        if last.contains("[key]") || before.contains("[key]") {
            return false;
        }
        std::fs::write(new.join(EARLIER_PROMPTS_FILE), before + &last).is_ok()
    }

    pub(super) fn pending_patch(
        &self,
        id: &str,
        wt: &Worktree,
    ) -> Result<WriteOutcome, MandorError> {
        let w = self
            .write_record(id)
            .ok_or_else(|| invalid("no change record for that task"))?;
        if w.state != ApplyState::Pending
            || w.files.is_empty()
            || !self
                .run_dir_of(id)
                .is_some_and(|dir| dir.join("result.json").is_file())
        {
            return Err(invalid(format!(
                "{id} is not a finished task with pending changes"
            )));
        }
        if Path::new(&w.repo_root) != wt.repo_root || w.prefix != wt.prefix {
            return Err(invalid("all patches must belong to this project folder"));
        }
        if w.files.iter().any(|f| {
            !f.in_scope
                || !safe::in_scope(&w.prefix, &w.scope, &f.path)
                || !safe::no_link_in_path(&wt.path, &f.path)
        }) {
            return Err(invalid(format!(
                "{id} contains changes outside the scope or behind a link"
            )));
        }
        Ok(w)
    }

    pub(super) async fn stage_patches(
        &self,
        wt: &Worktree,
        ids: &[String],
    ) -> Result<String, MandorError> {
        if !(1..=4).contains(&ids.len()) {
            return Err(invalid("select one to four pending patches"));
        }
        let mut tree = wt.diff_base.clone();
        for (i, id) in ids.iter().enumerate() {
            if ids[..i].contains(id) {
                return Err(invalid("a patch can only be selected once"));
            }
            let w = self.pending_patch(id, wt)?;
            let patch = self
                .run_dir_of(id)
                .ok_or_else(|| invalid("invalid task id"))?
                .join(PATCH_FILE);
            // --index checks the patch and stages even new files in the private copy only.
            let out = wt
                .git
                .run_os(
                    &wt.path,
                    vec![
                        "apply".into(),
                        "--index".into(),
                        "--whitespace=nowarn".into(),
                        "--".into(),
                        patch.into_os_string(),
                    ],
                )
                .await?;
            if !out.ok {
                return Err(invalid(format!(
                    "patch {id} does not fit: {}",
                    out.stderr.lines().next().unwrap_or("git refused the patch")
                )));
            }
            let actual = wt
                .git
                .must(
                    &wt.path,
                    &[
                        "diff",
                        "--cached",
                        "--name-only",
                        "--no-renames",
                        "-z",
                        &tree,
                        "--",
                    ],
                    "verify patch paths",
                )
                .await?;
            let paths: HashSet<_> = actual
                .split(|&b| b == 0)
                .filter(|p| !p.is_empty())
                .collect();
            if paths.len() != w.files.len()
                || w.files.iter().any(|f| !paths.contains(f.path.as_bytes()))
            {
                return Err(invalid("the patch no longer matches its recorded paths"));
            }
            tree = worktree::write_tree(wt).await?;
        }
        Ok(tree)
    }

    /// Check a group of pending changes. With an expected failure, the first patch must
    /// be an independent test and the second an edit, with disjoint write scopes.
    pub async fn rehearse(
        &self,
        cwd: &Path,
        ids: Vec<String>,
        setup: Option<&str>,
        check: &str,
        expected_failure: Option<&str>,
        cancel: impl Future<Output = ()>,
    ) -> Result<Rehearsal, MandorError> {
        if self.inside_worker() {
            return Err(crate::recursion_error());
        }
        if !(2..=4).contains(&ids.len())
            || ids
                .iter()
                .enumerate()
                .any(|(i, id)| !crate::valid_task_id(id) || ids[..i].contains(id))
        {
            return Err(invalid("select two to four distinct pending patches"));
        }
        mandor_core::spec::validate_accept(check)?;
        if let Some(cmd) = setup {
            mandor_core::spec::validate_setup(cmd)?;
        }
        let expected = expected_failure.map(str::trim);
        if let Some(marker) = expected {
            if ids.len() != 2
                || marker.is_empty()
                || marker.len() > 512
                || marker.contains(['\n', '\r', '\0'])
            {
                return Err(invalid(
                    "blind verification needs a test, an edit and the expected failure text",
                ));
            }
            for (id, kind) in ids.iter().zip([TaskKind::Test, TaskKind::Edit]) {
                let row = self
                    .task_row(id)
                    .ok_or_else(|| invalid("cannot confirm the independent workers"))?;
                if row.kind != kind.as_str()
                    || row.state.is_active()
                    || row
                        .error_kind
                        .as_deref()
                        .is_some_and(|s| s != "accept_failed" && s != "accept_broken")
                {
                    return Err(invalid(
                        "blind verification needs a completed tester followed by a completed coder",
                    ));
                }
            }
            let scopes = ids
                .iter()
                .map(|id| {
                    self.write_record(id).map(|w| {
                        w.scope
                            .into_iter()
                            .map(|p| p.to_lowercase())
                            .collect::<Vec<_>>()
                    })
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| invalid("missing blind patch"))?;
            if mandor_core::scope::overlap(&scopes[0], &scopes[1]) {
                return Err(invalid("test and code scopes must be separate"));
            }
        }
        let data = self
            .data_dir()
            .ok_or_else(|| invalid("no Mandor data folder"))?;
        let mut cancel = CancelSignal::new(cancel);
        let located = worktree::locate(&self.host, data, cwd).await?;
        let _gate = tokio::select! {
            g = gate::acquire(located.repo_root.clone(), vec![]) => g,
            () = &mut cancel => return Err(cancelled()),
        };
        let dir = data
            .join("verification")
            .join(new_task_id(SystemTime::now()));
        let mut report = Rehearsal {
            tasks: ids,
            before: None,
            after: None,
            tree: None,
            warnings: vec![],
        };
        let stages: &[bool] = if expected.is_some() {
            &[true, false]
        } else {
            &[false]
        };
        let mut baseline = None;
        let mut test_tree = None;
        for &before in stages {
            let logs = dir.join(if before { "before" } else { "after" });
            std::fs::create_dir_all(&logs).map_err(|e| io_err("create", &logs, &e))?;
            let mut wt = worktree::create_until(
                located.clone(),
                data,
                &new_task_id(SystemTime::now()),
                &mut cancel,
            )
            .await?;
            if let Some(warning) = wt.left_out.take()
                && !report.warnings.contains(&warning)
            {
                report.warnings.push(warning);
            }
            // Always remove the copy, including on conflicts, setup errors and cancellation.
            let checked = async {
                for id in &report.tasks {
                    self.pending_patch(id, &wt)?;
                }
                if let Some(cmd) = setup {
                    let setup =
                        safe::run_setup(&self.host, cmd, &wt.worker_cwd(), &logs, &mut cancel)
                            .await;
                    if cancel.fired() {
                        return Err(cancelled());
                    }
                    if !setup.passed {
                        return Err(MandorError::new(
                            ErrorKind::SetupFailed,
                            crate::setup_failure(&setup),
                        ));
                    }
                    worktree::mark_setup(&mut wt).await?;
                }
                let base = worktree::write_tree(&wt).await?;
                if baseline.as_ref().is_some_and(|b| b != &base) {
                    return Err(invalid(
                        "the project or setup changed between checks; retry on a stable snapshot",
                    ));
                }
                baseline = Some(base);
                let tree = if expected.is_some() {
                    let test = self.stage_patches(&wt, &report.tasks[..1]).await?;
                    if before {
                        test_tree = Some(test.clone());
                        test
                    } else {
                        if test_tree.as_ref() != Some(&test) {
                            return Err(invalid("the test changed between checks"));
                        }
                        wt.diff_base = test;
                        self.stage_patches(&wt, &report.tasks[1..]).await?
                    }
                } else {
                    self.stage_patches(&wt, &report.tasks).await?
                };
                if cancel.poll_now().await {
                    return Err(cancelled());
                }
                let outcome =
                    safe::run_accept(&self.host, check, &wt.worker_cwd(), &logs, &mut cancel).await;
                if cancel.fired() {
                    return Err(cancelled());
                }
                Ok((tree, outcome))
            }
            .await;
            worktree::remove(&wt).await;
            let (tree, outcome) = checked?;
            if before {
                let reproduced = !outcome.timed_out
                    && outcome.exit_code.is_some_and(|n| n > 0)
                    && expected.is_some_and(|marker| outcome.output_tail.contains(marker));
                report.before = Some(outcome);
                if !reproduced {
                    break;
                }
            } else {
                report.after = Some(outcome);
                report.tree = Some(tree);
            }
        }
        write_json(&dir.join("report.json"), &report)?;
        Ok(report)
    }
}

fn cancelled() -> MandorError {
    MandorError::new(ErrorKind::Cancelled, "verification cancelled")
}
