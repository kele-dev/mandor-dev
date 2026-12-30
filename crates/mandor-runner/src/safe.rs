//! "Tulis aman": what happens after a task that writes has run in its worktree.
//!
//! 1. The worker's changes are collected as a patch (`changes.patch` in the run folder).
//! 2. Each changed file is checked against the scope.
//! 3. The acceptance command runs in the worktree, if the task has one.
//! 4. The worktree is removed.
//! 5. The patch is applied to the user's folder when the task is an `edit` in auto mode,
//!    the worker succeeded, the scope is clean and the check passed. Otherwise it waits
//!    for the user (`mandor apply` or `mandor discard`). An applied patch can be taken
//!    back out with `mandor undo`.
//!
//! The record is `write.json` in the run folder; `result.json` keeps a copy.

use mandor_core::tr;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use mandor_adapters::HostEnv;
use mandor_adapters::env::build_check_env;
use mandor_core::date::rfc3339_utc;
use mandor_core::result::ErrorInfo;
use mandor_core::write::{
    AcceptOutcome, ApplyMode, ApplyState, FileDiff, HoldReason, WRITE_SCHEMA, WriteOutcome,
};
use mandor_core::{ErrorKind, MandorError, TaskKind, TaskSpec, WorkerResult};
use mandor_proc::{Limits, ProcSpec, Stop};

use tokio::io::{AsyncBufReadExt, AsyncWrite, BufReader};

use crate::claims;
use crate::redact;
use crate::test_files;
use crate::worktree::{self, Git, Worktree};

/// The record of a task's changes, next to `result.json`.
pub const WRITE_FILE: &str = "write.json";
/// The worker's changes as a binary git patch.
pub const PATCH_FILE: &str = "changes.patch";
pub(crate) const ACCEPT_LOG: &str = "accept.log";
pub(crate) const ACCEPT_ERR_LOG: &str = "accept.stderr.log";
/// The folder's check on the copy without the worker's changes.
pub(crate) const BASE_LOG: &str = "accept-base.log";
pub(crate) const BASE_ERR_LOG: &str = "accept-base.stderr.log";
/// The folder's check with the old tests put back, after a passed check that changed them.
const OLD_TESTS_LOG: &str = "accept-old-tests.log";
const OLD_TESTS_ERR_LOG: &str = "accept-old-tests.stderr.log";
const SETUP_LOG: &str = "setup.log";
const SETUP_ERR_LOG: &str = "setup.stderr.log";
const PICTURE_LOG: &str = "picture.log";
/// Letters of one line of a program that runs for the user.
const LIVE_LINE: usize = 2000;
const PICTURE_ERR_LOG: &str = "picture.err.log";

/// Longest time the acceptance command may run.
pub const ACCEPT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Lines of the acceptance output kept in the record.
const TAIL_LINES: usize = 30;
const TAIL_BYTES: usize = 4000;

/// A cancel future that can be awaited more than once: once it has fired, it stays
/// ready. The worker and the acceptance check share one.
pub(crate) struct CancelSignal<F> {
    fut: Option<Pin<Box<F>>>,
    fired: bool,
}

impl<F: Future<Output = ()>> CancelSignal<F> {
    pub fn new(fut: F) -> Self {
        Self {
            fut: Some(Box::pin(fut)),
            fired: false,
        }
    }

    pub fn fired(&self) -> bool {
        self.fired
    }

    /// Polls once without waiting, and says whether it has fired.
    pub async fn poll_now(&mut self) -> bool {
        std::future::poll_fn(|cx| {
            let _ = Pin::new(&mut *self).poll(cx);
            Poll::Ready(())
        })
        .await;
        self.fired
    }

    /// Marks it fired, for a cancel request that was seen another way.
    pub fn fire(&mut self) {
        self.fired = true;
        self.fut = None;
    }
}

impl<F: Future<Output = ()>> Future for CancelSignal<F> {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.fired {
            return Poll::Ready(());
        }
        let ready = match self.fut.as_mut() {
            Some(f) => f.as_mut().poll(cx).is_ready(),
            None => false,
        };
        if ready {
            self.fired = true;
            self.fut = None;
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

/// True when a repository path is inside the task's folder and its scope.
pub(crate) fn in_scope(prefix: &str, scope: &[String], path: &str) -> bool {
    match path.strip_prefix(prefix) {
        Some(rel) => mandor_core::scope::allows(scope, rel),
        None => false,
    }
}

/// False when a folder on the way to `repo_root/rel` is a link (a symlink or a junction),
/// wherever it points. Git never tracks files beneath a link, so a changed path beneath one
/// is wrong even when the link leads to another folder of the same repository. Folders
/// are checked from `repo_root` down; the walk stops at the first one that does not exist.
/// The file name itself is not checked, so a tracked symlink file may still change.
/// Links above `repo_root` do not count.
pub(crate) fn no_link_in_path(repo_root: &Path, rel: &str) -> bool {
    use std::path::Component;
    let rel_path = Path::new(rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return false;
    }
    let Some(folders) = rel_path.parent() else {
        return true;
    };
    let mut cur = repo_root.to_path_buf();
    for part in folders.components() {
        if let Component::Normal(name) = part {
            cur.push(name);
        }
        match fs::symlink_metadata(&cur) {
            Ok(meta) if meta.file_type().is_symlink() => return false,
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => return false,
        }
    }
    true
}

/// What [`check`] found out about a run, for [`settle`].
#[derive(Debug)]
pub(crate) struct Checked {
    pub outcome: WriteOutcome,
    /// The worker itself ended without an error. Noted before the checks set one, so a
    /// failed check is not taken for a failed worker.
    pub worker_ok: bool,
    /// The worktree as the worker left it, without what the accept command wrote.
    pub tree: Option<String>,
    /// The changes were never saved, so the worktree must stay for a manual recovery.
    pub keep_worktree: bool,
}

/// What the folder's own check says about the copy without the worker's changes. Asked at most
/// once per task.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Untouched {
    /// Not asked: a command given for this one task is often red on purpose before the work.
    /// Also when the copy could not be reset.
    #[default]
    Skip,
    Unknown,
    Passes,
    Fails,
}

/// Collects the changes, saves the patch, checks the scope and runs the accept check, and
/// sets the error of a failed check on `result`. The worktree stays.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn check<F: Future<Output = ()>>(
    host: &HostEnv,
    spec: &TaskSpec,
    watch_tests: bool,
    run_dir: &Path,
    wt: &Worktree,
    result: &mut WorkerResult,
    cancel: &mut CancelSignal<F>,
    untouched: &mut Untouched,
) -> Checked {
    let mut w = WriteOutcome {
        schema: WRITE_SCHEMA.into(),
        left_out: vec![],
        apply_mode: spec.apply,
        state: ApplyState::NoChanges,
        held: None,
        scope: spec.scope.clone(),
        base: wt.base.clone(),
        repo_root: wt.repo_root.to_string_lossy().into_owned(),
        prefix: wt.prefix.clone(),
        files: vec![],
        accept: None,
        setup: None,
        updated_at: Some(now()),
        note: None,
        conflicts: vec![],
        committed: None,
    };

    let collected = worktree::collect(wt).await;
    let worker_ok = result.error.is_none();
    let mut tree = None;
    let mut keep_worktree = false;
    match collected {
        Err(e) => {
            let said = tr!(
                "Mandor could not collect the worker's changes: {}; its worktree is kept",
                "Mandor tidak bisa mengumpulkan perubahan agen: {}. Salinan terpisahnya disimpan",
                e.message
            );
            w.note = Some(said.clone());
            w.state = ApplyState::Conflict;
            keep_worktree = true;
            result.warnings.push(said);
        }
        Ok((patch, changes)) => {
            // Before the accept command, which may write files. Without a tree the task
            // ends as it would anyway.
            tree = worktree::write_tree(wt).await.ok();
            if let Err(e) = crate::write_whole(&run_dir.join(PATCH_FILE), &patch) {
                let said = tr!(
                    "Mandor could not save the patch: {e}; the worktree is kept",
                    "Mandor tidak bisa menyimpan perubahannya: {e}. Salinan terpisahnya disimpan"
                );
                w.note = Some(said.clone());
                w.state = ApplyState::Conflict;
                keep_worktree = true;
                result.warnings.push(said);
            } else {
                w.files = files_of(wt, &spec.scope, changes);
                if worker_ok {
                    let said = claims::warnings(result.final_text.as_deref(), wt, &w.files).await;
                    result.warnings.extend(said);
                }
            }
        }
    }

    if worker_ok
        && !cancel.fired()
        && let Some(cmd) = spec.accept.as_deref()
    {
        w.accept = Some(run_accept(host, cmd, &wt.worker_cwd(), run_dir, cancel).await);
    }
    // A worker that goes on after a failed check may pass only because it changed a test. The
    // check runs once more with the old tests back, so the warning can say so. Nothing is blocked.
    if worker_ok
        && !cancel.fired()
        && watch_tests
        && spec.kind != TaskKind::Test
        && w.accept.as_ref().is_some_and(|a| a.passed)
    {
        let tests = test_files::old_tests(&w.files);
        if !tests.is_empty() {
            let passes = match (tree.as_deref(), keep_worktree, spec.accept.as_deref()) {
                (Some(tree), false, Some(cmd)) => {
                    passes_with_old_tests(host, cmd, wt, tree, &tests, run_dir, cancel).await
                }
                _ => None,
            };
            if !cancel.fired() {
                result.warnings.push(test_files::warning(&tests, passes));
            }
        }
    }
    // A failed check may be red before the worker too. Asked once per task, and only where the
    // copy can be reset without losing anything: never with keep_worktree, out of scope or a cancel.
    if worker_ok
        && !cancel.fired()
        && *untouched == Untouched::Unknown
        && !keep_worktree
        && w.out_of_scope().is_empty()
        && w.accept.as_ref().is_some_and(|a| !a.passed)
        && let Some(cmd) = spec.accept.as_deref()
    {
        *untouched = if w.files.is_empty() {
            // The check has just run on the untouched copy.
            Untouched::Fails
        } else if worktree::reset(wt, &wt.diff_base).await.is_err() {
            Untouched::Skip
        } else {
            let base = run_command(
                host,
                cmd,
                &wt.worker_cwd(),
                run_dir,
                [BASE_LOG, BASE_ERR_LOG],
                &[],
                cancel,
            )
            .await;
            if cancel.fired() {
                Untouched::Unknown
            } else if base.passed {
                Untouched::Passes
            } else {
                Untouched::Fails
            }
        };
    }
    if worker_ok && cancel.fired() {
        result.error = Some(ErrorInfo {
            kind: ErrorKind::Cancelled,
            message: "cancelled while the changes were being checked".to_string(),
            resets_unix: None,
        });
        result.status = ErrorKind::Cancelled.status();
    }

    let out_of_scope: Vec<String> = w.out_of_scope().into_iter().map(String::from).collect();
    let accept_failed = w.accept.as_ref().is_some_and(|a| !a.passed);
    if worker_ok && result.error.is_none() {
        if !out_of_scope.is_empty() {
            result.error = Some(ErrorInfo {
                kind: ErrorKind::OutOfScope,
                message: tr!(
                    "the worker changed files outside the scope ({}); the changes wait for you",
                    "agen mengubah file di luar bagian yang boleh diubah ({}). Perubahannya menunggu kamu",
                    list(&out_of_scope)
                ),
                resets_unix: None,
            });
        } else if accept_failed {
            let a = w
                .accept
                .as_ref()
                .map(|a| a.command.clone())
                .unwrap_or_default();
            result.error = Some(if *untouched == Untouched::Fails {
                ErrorInfo {
                    kind: ErrorKind::AcceptBroken,
                    message: tr!(
                        "the accept check `{a}` failed, and it fails without the worker's changes too; the changes wait for you",
                        "cek `{a}` gagal, juga tanpa perubahan dari agen. Perubahannya menunggu kamu"
                    ),
                    resets_unix: None,
                }
            } else {
                ErrorInfo {
                    kind: ErrorKind::AcceptFailed,
                    message: tr!(
                        "the accept check `{a}` failed; the changes wait for you",
                        "cek `{a}` gagal. Perubahannya menunggu kamu"
                    ),
                    resets_unix: None,
                }
            });
        }
        if let Some(e) = &result.error {
            result.status = e.kind.status();
        }
    }

    Checked {
        outcome: w,
        worker_ok,
        tree,
        keep_worktree,
    }
}

fn files_of(wt: &Worktree, scope: &[String], changes: Vec<worktree::Change>) -> Vec<FileDiff> {
    changes
        .into_iter()
        .map(|c| FileDiff {
            in_scope: in_scope(&wt.prefix, scope, &c.path)
                && no_link_in_path(&wt.repo_root, &c.path),
            path: c.path,
            change: c.change,
            additions: c.additions,
            deletions: c.deletions,
        })
        .collect()
}

/// The user applied the earlier changes while the worker went on with them: the folder has them,
/// so only what came after the tree `earlier` is still a change. False when that is not known.
pub(crate) async fn keep_only_new(
    spec: &TaskSpec,
    run_dir: &Path,
    wt: &Worktree,
    earlier: &str,
    checked: &mut Checked,
) -> bool {
    let Some(tree) = checked.tree.as_deref().filter(|_| !checked.keep_worktree) else {
        return false;
    };
    let Ok((patch, changes)) = worktree::between(wt, earlier, tree).await else {
        return false;
    };
    // The whole patch stays when the new one cannot be written.
    let whole = fs::read(run_dir.join(PATCH_FILE));
    if crate::write_whole(&run_dir.join(PATCH_FILE), &patch).is_err() {
        if let Ok(whole) = whole {
            let _ = fs::write(run_dir.join(PATCH_FILE), whole);
        }
        return false;
    }
    checked.outcome.files = files_of(wt, &spec.scope, changes);
    true
}

/// Runs the check with the old tests back in the copy. The worker's other changes stay. None
/// when the copy could not be prepared, or the check timed out or was cancelled.
async fn passes_with_old_tests<F: Future<Output = ()>>(
    host: &HostEnv,
    cmd: &str,
    wt: &Worktree,
    tree: &str,
    tests: &[&FileDiff],
    run_dir: &Path,
    cancel: &mut CancelSignal<F>,
) -> Option<bool> {
    // The reset removes what the check of the worker's copy wrote.
    worktree::reset(wt, tree).await.ok()?;
    let mut args: Vec<OsString> = [
        "--literal-pathspecs",
        "checkout",
        wt.diff_base.as_str(),
        "--",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.extend(tests.iter().map(|f| OsString::from(&f.path)));
    if !wt.git.run_os(&wt.path, args).await.ok()?.ok {
        return None;
    }
    let outcome = run_command(
        host,
        cmd,
        &wt.worker_cwd(),
        run_dir,
        [OLD_TESTS_LOG, OLD_TESTS_ERR_LOG],
        &[],
        cancel,
    )
    .await;
    if outcome.passed {
        Some(true)
    } else if outcome.timed_out || cancel.fired() || outcome.exit_code.is_none() {
        None
    } else {
        Some(false)
    }
}

/// Removes the worktree, then holds the patch or applies it, and saves the record.
pub(crate) async fn settle(
    data_dir: &Path,
    spec: &TaskSpec,
    run_dir: &Path,
    wt: &Worktree,
    result: &mut WorkerResult,
    cancelled: bool,
    checked: Checked,
) -> WriteOutcome {
    let Checked {
        outcome: mut w,
        worker_ok,
        keep_worktree,
        ..
    } = checked;
    if !keep_worktree {
        // The packages of a cancelled or failed worker are not to be trusted again.
        let finished = result.error.as_ref().is_none_or(|e| {
            matches!(
                e.kind,
                ErrorKind::WorkerAsks | ErrorKind::WorkerBlocked | ErrorKind::AcceptFailed
            )
        });
        if finished && !cancelled {
            worktree::keep_packages(wt).await;
        }
        worktree::remove(wt).await;
    }

    let out_of_scope = !w.out_of_scope().is_empty();
    let accept_failed = w.accept.as_ref().is_some_and(|a| !a.passed);
    if !w.files.is_empty() && w.note.is_none() {
        let held = if !worker_ok || cancelled {
            Some(HoldReason::WorkerFailed)
        } else if out_of_scope {
            Some(HoldReason::OutOfScope)
        } else if accept_failed {
            Some(HoldReason::AcceptFailed)
        } else if spec.kind == TaskKind::Test {
            Some(HoldReason::TestTask)
        } else if spec.apply == ApplyMode::Manual {
            Some(HoldReason::ManualMode)
        } else {
            None
        };
        w.held = held;
        w.state = ApplyState::Pending;
        if held.is_none() {
            match apply_now(
                data_dir,
                &wt.git,
                &wt.repo_root,
                &run_dir.join(PATCH_FILE),
                false,
            )
            .await
            {
                Ok(()) => w.state = ApplyState::Applied,
                Err(e) => {
                    let paths: Vec<String> = w.files.iter().map(|f| f.path.clone()).collect();
                    let patch = run_dir.join(PATCH_FILE);
                    w.conflicts =
                        worktree::conflicting(&wt.git, &wt.repo_root, &patch, false, &paths).await;
                    // Without such a file it is not the folder: they wait, and the note says why.
                    let said = if w.conflicts.is_empty() {
                        tr!(
                            "the changes could not be applied ({e}); nothing was overwritten, and they wait for you",
                            "perubahannya tidak bisa diterapkan ({e}). Tidak ada yang ditimpa, dan perubahannya menunggu kamu"
                        )
                    } else {
                        w.state = ApplyState::Conflict;
                        tr!(
                            "the changes could not be applied because your folder changed in the same places: {}; nothing was overwritten, and they wait for you",
                            "perubahannya tidak bisa diterapkan karena foldermu berubah di tempat yang sama: {}. Tidak ada yang ditimpa, dan perubahannya menunggu kamu",
                            list(&w.conflicts)
                        )
                    };
                    w.note = Some(e);
                    result.warnings.push(said);
                }
            }
        }
    }
    w.updated_at = Some(now());
    if let Err(e) = crate::write_json(&run_dir.join(WRITE_FILE), &w) {
        result.warnings.push(tr!(
            "Mandor could not save the changes record: {e}",
            "Mandor tidak bisa menyimpan catatan perubahannya: {e}"
        ));
    }
    w
}

pub(crate) fn list(paths: &[String]) -> String {
    const MAX: usize = 5;
    let mut v: Vec<String> = paths.iter().take(MAX).cloned().collect();
    if paths.len() > MAX {
        v.push(tr!("and {} more", "dan {} lagi", paths.len() - MAX));
    }
    v.join(", ")
}

/// The shell that runs the acceptance command, and the command line to give it.
fn shell(host: &HostEnv, cmd: &str) -> (PathBuf, Vec<String>, String) {
    if cfg!(windows) {
        let comspec = host
            .non_empty("ComSpec")
            .map(PathBuf::from)
            .or_else(|| {
                host.non_empty("SystemRoot")
                    .map(|r| Path::new(r).join("System32").join("cmd.exe"))
            })
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows\System32\cmd.exe"));
        // With /S, cmd.exe removes only the outer quotes, so the command keeps its own.
        (
            comspec,
            vec!["/D".into(), "/S".into(), "/C".into()],
            format!("\"{cmd}\""),
        )
    } else {
        (PathBuf::from("/bin/sh"), vec!["-c".into()], cmd.to_string())
    }
}

pub(crate) async fn run_accept<F: Future<Output = ()>>(
    host: &HostEnv,
    cmd: &str,
    cwd: &Path,
    run_dir: &Path,
    cancel: &mut CancelSignal<F>,
) -> AcceptOutcome {
    run_command(
        host,
        cmd,
        cwd,
        run_dir,
        [ACCEPT_LOG, ACCEPT_ERR_LOG],
        &[],
        cancel,
    )
    .await
}

/// Runs the folder's setup command (for example `npm ci`) in a fresh worktree, before
/// the worker starts, with the same environment and limits as the accept check.
pub(crate) async fn run_setup<F: Future<Output = ()>>(
    host: &HostEnv,
    cmd: &str,
    cwd: &Path,
    run_dir: &Path,
    cancel: &mut CancelSignal<F>,
) -> AcceptOutcome {
    run_command(
        host,
        cmd,
        cwd,
        run_dir,
        [SETUP_LOG, SETUP_ERR_LOG],
        &[],
        cancel,
    )
    .await
}

/// Runs the folder's picture command in the worktree, with `MANDOR_PICTURE` set to `target`.
/// Its logs go to the run folder given, like the check's.
pub(crate) async fn run_picture<F: Future<Output = ()>>(
    host: &HostEnv,
    cmd: &str,
    cwd: &Path,
    run_dir: &Path,
    target: &Path,
    cancel: &mut CancelSignal<F>,
) -> AcceptOutcome {
    let target = target.to_string_lossy().into_owned();
    run_command(
        host,
        cmd,
        cwd,
        run_dir,
        [PICTURE_LOG, PICTURE_ERR_LOG],
        &[("MANDOR_PICTURE", target.as_str())],
        cancel,
    )
    .await
}

/// Runs a command of the folder in the worktree until it ends or `cancel` fires, for a program
/// that goes on, such as a development server. `on_line` gets each line of both its outputs.
/// Returns the exit code when it ended by itself.
pub(crate) async fn run_live<F: Future<Output = ()>>(
    host: &HostEnv,
    cmd: &str,
    cwd: &Path,
    limit: Duration,
    mut on_line: impl FnMut(String),
    cancel: &mut CancelSignal<F>,
) -> Result<Option<i32>, String> {
    let (program, args, line) = shell(host, cmd);
    let own: Vec<_> = (host.vars().into_iter())
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let secrets = redact::secrets(host, &own, &[]);
    let spec = ProcSpec {
        program,
        args,
        env: build_check_env(host),
        cwd: cwd.to_path_buf(),
        stdin: Vec::new(),
        keep_stdin_open: false,
        limits: Limits {
            total: limit,
            idle: limit,
            grace: Duration::from_secs(3),
            ..Limits::default()
        },
        shell_command: Some(line),
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let (err_in, err_out) = tokio::io::duplex(16 * 1024);
    let from_err = tx.clone();
    // It ends with the writing half, which the run owns.
    tokio::spawn(async move {
        let mut lines = BufReader::new(err_out).split(b'\n');
        while let Ok(Some(l)) = lines.next_segment().await {
            let _ = from_err.send(l);
        }
    });
    let from_out = move |l: &[u8], _cut: bool| {
        let _ = tx.send(l.to_vec());
        false
    };
    let mut show = |l: Vec<u8>| {
        let l = redact::scrub(&l, &secrets);
        let l = String::from_utf8_lossy(&l);
        on_line(l.trim_end().chars().take(LIVE_LINE).collect());
    };
    let run = mandor_proc::run(spec, from_out, err_in, &mut *cancel);
    tokio::pin!(run);
    let ended = loop {
        tokio::select! {
            Some(l) = rx.recv() => show(l),
            ended = &mut run => break ended,
        }
    };
    while let Some(l) = rx.recv().await {
        show(l);
    }
    match ended {
        Ok(o) if o.stop == Stop::Exited => Ok(o.code),
        Ok(_) => Ok(None),
        Err(e) => Err(format!("cannot start the command: {e}")),
    }
}

/// The user's own shell command in the worktree, without keys or login tokens in its
/// environment, logged to `logs` in the run folder. `extra` variables are set last, and
/// replace an inherited variable of the same name.
pub(crate) async fn run_command<F: Future<Output = ()>>(
    host: &HostEnv,
    cmd: &str,
    cwd: &Path,
    run_dir: &Path,
    logs: [&str; 2],
    extra: &[(&str, &str)],
    cancel: &mut CancelSignal<F>,
) -> AcceptOutcome {
    let clock = Instant::now();
    let mut outcome = AcceptOutcome {
        command: cmd.to_string(),
        passed: false,
        exit_code: None,
        timed_out: false,
        duration_ms: 0,
        output_tail: String::new(),
    };
    let (program, args, line) = shell(host, cmd);
    // The check does not get Mandor's keys, but it can read the same ones from a file.
    let own: Vec<_> = (host.vars().into_iter())
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let secrets = redact::secrets(host, &own, &[]);
    let log_path = run_dir.join(logs[0]);
    let err_path = run_dir.join(logs[1]);
    let err_tail = Arc::new(Mutex::new(Vec::new()));
    let (Ok(log), Ok(err_log)) = (
        fs::File::create(&log_path),
        LogEnd::create(&err_path, err_tail.clone(), secrets.clone()),
    ) else {
        outcome.output_tail = format!("Mandor could not create {}", logs[0]);
        return outcome;
    };
    let mut log = BufWriter::new(log);
    let mut written = 0u64;
    let mut tail: VecDeque<String> = VecDeque::new();
    let on_line = |l: &[u8], _cut: bool| {
        let clean = redact::scrub(l, &secrets);
        // A check that goes round in circles must not fill the disk. Its end is in `tail`.
        written += clean.len() as u64 + 1;
        if written <= redact::MAX_RUN_LOG_BYTES {
            let _ = log.write_all(&clean).and_then(|()| log.write_all(b"\n"));
        }
        if tail.len() == TAIL_LINES {
            tail.pop_front();
        }
        tail.push_back(String::from_utf8_lossy(&clean).into_owned());
        false
    };
    let mut env = build_check_env(host);
    env.retain(|(k, _)| !extra.iter().any(|(name, _)| k.eq_ignore_ascii_case(name)));
    env.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    let spec = ProcSpec {
        program,
        args,
        env,
        cwd: cwd.to_path_buf(),
        stdin: Vec::new(),
        keep_stdin_open: false,
        limits: Limits {
            total: ACCEPT_TIMEOUT,
            idle: ACCEPT_TIMEOUT,
            grace: Duration::from_secs(5),
            ..Limits::default()
        },
        shell_command: Some(line),
    };
    let run = mandor_proc::run(spec, on_line, err_log, &mut *cancel).await;
    let _ = log.flush();
    drop(log);
    match run {
        Err(e) => {
            outcome.output_tail = format!("cannot start the command: {e}");
        }
        Ok(o) => {
            outcome.exit_code = o.code;
            outcome.timed_out = matches!(o.stop, Stop::TimeoutTotal | Stop::TimeoutIdle);
            outcome.passed = o.stop == Stop::Exited && o.code == Some(0);
            let mut text: Vec<String> = tail.into_iter().collect();
            if let Ok(err) = err_tail.lock() {
                let err = String::from_utf8_lossy(&err);
                let lines: Vec<&str> = err.lines().collect();
                let from = lines.len().saturating_sub(TAIL_LINES);
                text.extend(lines[from..].iter().map(|s| s.to_string()));
            }
            if outcome.timed_out {
                text.push(format!(
                    "(stopped after {} minutes)",
                    ACCEPT_TIMEOUT.as_secs() / 60
                ));
            }
            let clean = redact::scrub(text.join("\n").as_bytes(), &secrets);
            outcome.output_tail = cut_tail(&String::from_utf8_lossy(&clean));
        }
    }
    outcome.duration_ms = u64::try_from(clock.elapsed().as_millis()).unwrap_or(u64::MAX);
    outcome
}

/// The error output of a command: the first [`redact::MAX_RUN_LOG_BYTES`] go to its log
/// redacted, and the end, which says what went wrong, stays in memory.
struct LogEnd {
    file: redact::RedactingFile,
    end: Arc<Mutex<Vec<u8>>>,
}

/// More than [`TAIL_BYTES`], so that the last lines are whole.
const LOG_END_BYTES: usize = 16 * TAIL_BYTES;

impl LogEnd {
    fn create(
        path: &Path,
        end: Arc<Mutex<Vec<u8>>>,
        secrets: Vec<Vec<u8>>,
    ) -> std::io::Result<Self> {
        Ok(Self {
            file: redact::RedactingFile::create(path, secrets, redact::MAX_RUN_LOG_BYTES)?,
            end,
        })
    }
}

impl AsyncWrite for LogEnd {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        // The result of the command does not depend on its log.
        let _ = Pin::new(&mut self.file).poll_write(cx, buf);
        if let Ok(mut end) = self.end.lock() {
            end.extend_from_slice(buf);
            if end.len() > 2 * LOG_END_BYTES {
                let from = end.len() - LOG_END_BYTES;
                end.drain(..from);
            }
        }
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let _ = Pin::new(&mut self.file).poll_flush(cx);
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let _ = Pin::new(&mut self.file).poll_shutdown(cx);
        Poll::Ready(Ok(()))
    }
}

fn cut_tail(s: &str) -> String {
    if s.len() <= TAIL_BYTES {
        return s.to_string();
    }
    let mut start = s.len() - TAIL_BYTES;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &s[start..])
}

/// Applies (or with `reverse`, undoes) a patch while holding the apply lock.
async fn apply_now(
    data_dir: &Path,
    git: &Git,
    repo_root: &Path,
    patch: &Path,
    reverse: bool,
) -> Result<(), String> {
    let _lock = ApplyLock::take(data_dir).await.map_err(|e| e.message)?;
    worktree::apply_patch(git, repo_root, patch, reverse).await
}

/// One apply or undo at a time across Mandor processes. The system holds the lock, so it is free
/// again as soon as its process ends, also after a crash. The file itself stays.
pub(crate) struct ApplyLock {
    _file: fs::File,
}

impl ApplyLock {
    pub(crate) async fn take(data_dir: &Path) -> Result<Self, MandorError> {
        let dir = data_dir.join("locks");
        fs::create_dir_all(&dir).map_err(|e| {
            MandorError::new(
                ErrorKind::Io,
                format!("cannot create {}: {e}", dir.display()),
            )
        })?;
        // Not `apply.lock`: for an older version that file means that it is taken.
        let path = dir.join("changes.lock");
        let failed = |e: std::io::Error| {
            MandorError::new(
                ErrorKind::Io,
                format!("cannot lock {}: {e}", path.display()),
            )
        };
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(failed)?;
        for _ in 0..300 {
            match file.try_lock() {
                Ok(()) => return Ok(Self { _file: file }),
                Err(fs::TryLockError::WouldBlock) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                Err(fs::TryLockError::Error(e)) => return Err(failed(e)),
            }
        }
        Err(MandorError::new(
            ErrorKind::Io,
            "another apply or undo is still running; try again in a moment",
        ))
    }
}

fn now() -> String {
    rfc3339_utc(crate::now_unix())
}

/// What the user can do with a task's changes later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Apply {
        force: bool,
    },
    Undo,
    Discard,
    /// Takes a discard back: the changes wait again. The patch was kept all the time.
    Restore,
}

/// Reads `write.json` of a run folder.
pub(crate) fn load(run_dir: &Path) -> Option<WriteOutcome> {
    let text = fs::read_to_string(run_dir.join(WRITE_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

pub(crate) fn save(run_dir: &Path, w: &WriteOutcome) -> Result<(), MandorError> {
    crate::write_json(&run_dir.join(WRITE_FILE), w)?;
    // Keep the copy in result.json in step; it is only a convenience.
    let result_path = run_dir.join("result.json");
    if let Ok(text) = fs::read_to_string(&result_path)
        && let Ok(mut r) = serde_json::from_str::<WorkerResult>(&text)
    {
        r.write = Some(w.clone());
        let _ = crate::write_json(&result_path, &r);
    }
    Ok(())
}

/// The files of an apply and the rest. Without `chosen` it is everything that is not applied.
fn choose(
    waiting: &[FileDiff],
    chosen: Option<&[String]>,
) -> Result<(Vec<FileDiff>, Vec<FileDiff>), String> {
    let Some(chosen) = chosen else {
        return Ok((waiting.to_vec(), vec![]));
    };
    if chosen.is_empty() {
        return Err("choose at least one file".into());
    }
    if let Some(path) = chosen
        .iter()
        .find(|path| !waiting.iter().any(|f| f.path == **path))
    {
        return Err(format!("{path} is not one of the files that wait"));
    }
    Ok(waiting
        .iter()
        .cloned()
        .partition(|f| chosen.contains(&f.path)))
}

/// Applies, undoes or discards the changes of a finished task. `chosen` applies only those
/// files; the others are written down as left out and can be applied later.
pub(crate) async fn act(
    host: &HostEnv,
    data_dir: &Path,
    run_dir: &Path,
    action: Action,
    chosen: Option<&[String]>,
) -> Result<WriteOutcome, MandorError> {
    let usage = |m: String| MandorError::new(ErrorKind::Usage, m);
    let mut w = load(run_dir).ok_or_else(|| {
        usage("this task has no changes to manage (it did not write, or is still running)".into())
    })?;
    let state = w.state;
    // The rest of a part that is applied goes to files that the part does not touch.
    let rest = state == ApplyState::Applied && !w.left_out.is_empty();
    let waiting = if rest { &w.left_out } else { &w.files };
    let (files, others) = match action {
        Action::Apply { .. } => choose(waiting, chosen).map_err(usage)?,
        _ => (w.files.clone(), w.left_out.clone()),
    };
    match action {
        Action::Discard => {
            if !state.can_apply() {
                return Err(usage(match state {
                    ApplyState::Applied => {
                        "the changes are applied; undo them first, then discard".into()
                    }
                    s => format!("nothing to discard (the changes are {})", s.as_str()),
                }));
            }
            w.state = ApplyState::Discarded;
            w.note = None;
            w.conflicts.clear();
            w.updated_at = Some(now());
            save(run_dir, &w)?;
            return Ok(w);
        }
        Action::Restore => {
            if state != ApplyState::Discarded || w.files.is_empty() {
                return Err(usage(format!(
                    "only discarded changes can be brought back (these are {})",
                    state.as_str()
                )));
            }
            w.state = ApplyState::Pending;
            w.updated_at = Some(now());
            save(run_dir, &w)?;
            return Ok(w);
        }
        Action::Apply { force } => {
            if !state.can_apply() && !rest {
                return Err(usage(format!(
                    "nothing to apply (the changes are {})",
                    state.as_str()
                )));
            }
            let outside: Vec<String> = files
                .iter()
                .filter(|f| !f.in_scope)
                .map(|f| f.path.clone())
                .collect();
            if w.held == Some(HoldReason::OutOfScope) && !outside.is_empty() && !force {
                return Err(usage(format!(
                    "some changed files are outside the scope ({}); apply with --force if you want them anyway",
                    list(&outside)
                )));
            }
        }
        Action::Undo => {
            if state != ApplyState::Applied {
                return Err(usage(format!(
                    "only applied changes can be undone (these are {})",
                    state.as_str()
                )));
            }
        }
    }
    let repo_root = PathBuf::from(&w.repo_root);
    if let Some(f) = files.iter().find(|f| !no_link_in_path(&repo_root, &f.path)) {
        return Err(usage(format!(
            "{} is behind a link to another folder; nothing was changed",
            f.path
        )));
    }
    let git = Git::find(host, &repo_root, data_dir)?;
    let reverse = action == Action::Undo;
    // What the whole patch changes apart from the files of this step.
    let outside_step: Vec<FileDiff> = if rest && !reverse {
        w.files.iter().chain(&others).cloned().collect()
    } else {
        others.clone()
    };
    let patch = crate::parts::patch_file(run_dir, &files, &outside_step).map_err(usage)?;
    match apply_now(data_dir, &git, &repo_root, &patch, reverse).await {
        Ok(()) => {
            if reverse {
                // Taken back as one: all of it waits again.
                w.files.append(&mut w.left_out);
            } else {
                if rest {
                    w.files.extend(files);
                } else {
                    w.files = files;
                }
                w.left_out = others;
            }
            w.files.sort_by(|a, b| a.path.cmp(&b.path));
            w.state = if reverse {
                ApplyState::Undone
            } else {
                // A re-apply after Undo is an explicit choice, not an automatic acceptance.
                w.apply_mode = ApplyMode::Manual;
                ApplyState::Applied
            };
            w.note = None;
            w.conflicts.clear();
            w.updated_at = Some(now());
            save(run_dir, &w)?;
            Ok(w)
        }
        Err(why) => {
            // Only the files of this step can clash; the others were not tried.
            let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
            w.conflicts = worktree::conflicting(&git, &repo_root, &patch, reverse, &paths).await;
            let message = if w.conflicts.is_empty() {
                // Not the folder: a full disk, another program, a missing patch.
                format!("could not finish this ({why}); nothing was changed")
            } else if reverse {
                format!(
                    "cannot undo: the files changed since the changes were applied ({why}); nothing was changed"
                )
            } else {
                // The part that is applied stays as it is.
                if !rest {
                    w.state = ApplyState::Conflict;
                }
                format!(
                    "cannot apply: your folder changed in the same places ({why}); nothing was overwritten"
                )
            };
            w.note = Some(message.clone());
            w.updated_at = Some(now());
            save(run_dir, &w)?;
            Err(MandorError::new(ErrorKind::Usage, message))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_check_uses_the_task_folder() {
        let scope = vec!["src".to_string()];
        assert!(in_scope("", &scope, "src/a.rs"));
        assert!(!in_scope("", &scope, "Cargo.toml"));
        assert!(in_scope("app/", &scope, "app/src/a.ts"));
        assert!(!in_scope("app/", &scope, "src/a.rs"));
        assert!(in_scope("app/", &[], "app/x"));
        assert!(!in_scope("app/", &[], "other/x"));
    }

    #[test]
    fn paths_without_links_pass() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src").join("deep")).unwrap();
        fs::write(root.join("src").join("deep").join("a.rs"), "x").unwrap();
        assert!(no_link_in_path(root, "src/deep/a.rs"));
        assert!(no_link_in_path(root, "README.md"));
        // Folders that do not exist yet are fine: the walk stops at the first missing one.
        assert!(no_link_in_path(root, "new/er/file.txt"));
        assert!(!no_link_in_path(root, "../outside.txt"));
        assert!(!no_link_in_path(root, "/abs/file.txt"));
    }

    #[test]
    fn tails_are_cut_on_char_boundaries() {
        let s = "é".repeat(TAIL_BYTES);
        let t = cut_tail(&s);
        assert!(t.starts_with('…'));
        assert!(t.len() <= TAIL_BYTES + 4);
    }

    #[tokio::test]
    async fn a_check_that_prints_a_secret_leaves_it_out_of_the_output() {
        let run_dir = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let secret = "sk-check-secret-987654";
        let typed = format!("sk-ant-api03-{}", "a1B2".repeat(10));
        let cmd = &format!("echo {secret} {typed}&& echo {secret} {typed} 1>&2");
        let host =
            HostEnv::from_pairs(std::env::vars().chain([("TEST_API_KEY".into(), secret.into())]));
        let mut cancel = CancelSignal::new(std::future::pending::<()>());
        let outcome = run_command(
            &host,
            cmd,
            cwd.path(),
            run_dir.path(),
            [ACCEPT_LOG, ACCEPT_ERR_LOG],
            &[],
            &mut cancel,
        )
        .await;
        assert!(
            !outcome.output_tail.contains(secret) && !outcome.output_tail.contains(&typed),
            "{}",
            outcome.output_tail
        );
        assert!(
            outcome.output_tail.contains("[key]"),
            "{}",
            outcome.output_tail
        );
        for name in [ACCEPT_LOG, ACCEPT_ERR_LOG] {
            let disk = fs::read_to_string(run_dir.path().join(name)).unwrap();
            assert!(
                !disk.contains(secret) && !disk.contains(&typed),
                "{name}: {disk}"
            );
            assert!(disk.contains("[key]"), "{name}: {disk}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_check_that_prints_without_end_does_not_fill_the_disk() {
        let run_dir = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let mut cancel = CancelSignal::new(std::future::pending::<()>());
        let outcome = run_command(
            &HostEnv::from_process(),
            "head -c 20000000 /dev/zero | tr '\\0' 'x' | fold -w 999; \
             head -c 20000000 /dev/zero | tr '\\0' 'y' | fold -w 999 >&2; \
             echo the reason >&2; exit 3",
            cwd.path(),
            run_dir.path(),
            [ACCEPT_LOG, ACCEPT_ERR_LOG],
            &[],
            &mut cancel,
        )
        .await;
        assert_eq!(outcome.exit_code, Some(3));
        assert!(
            outcome.output_tail.ends_with("the reason"),
            "the end is still said"
        );
        for name in [ACCEPT_LOG, ACCEPT_ERR_LOG] {
            let size = fs::metadata(run_dir.path().join(name)).unwrap().len();
            assert!(
                (1_000_000..=redact::MAX_RUN_LOG_BYTES).contains(&size),
                "{name}: {size}"
            );
        }
    }

    #[tokio::test]
    async fn the_lock_of_a_mandor_that_is_gone_holds_nobody_up() {
        let data = tempfile::tempdir().unwrap();
        let first = ApplyLock::take(data.path()).await.unwrap();
        let second = tokio::time::timeout(Duration::from_millis(300), ApplyLock::take(data.path()));
        assert!(second.await.is_err(), "one at a time");
        drop(first);
        // The file stays, as after a crash; only the lock on it counts.
        assert!(data.path().join("locks").join("changes.lock").exists());
        let start = Instant::now();
        ApplyLock::take(data.path()).await.unwrap();
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn a_cancel_signal_stays_fired() {
        let mut s = CancelSignal::new(async {});
        (&mut s).await;
        assert!(s.fired());
        (&mut s).await;
        let mut never = CancelSignal::new(std::future::pending::<()>());
        let r = tokio::time::timeout(Duration::from_millis(20), &mut never).await;
        assert!(r.is_err());
        assert!(!never.fired());
    }

    #[tokio::test]
    async fn the_checked_tree_leaves_out_what_the_accept_command_wrote() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let run_dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(repo.path())
                .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
                .args(args)
                .status()
                .expect("git on PATH");
            assert!(status.success(), "git {args:?} failed");
        };
        git(&["init"]);
        fs::write(repo.path().join("a.txt"), "a\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "first"]);

        let host = HostEnv::from_process();
        let located = worktree::locate(&host, data.path(), repo.path())
            .await
            .unwrap();
        let wt = worktree::create(located, data.path(), "01JG7Q2M8Z3V5W9K4T6R1B0CDE")
            .await
            .unwrap();
        fs::write(wt.path.join("worker.txt"), "work\n").unwrap();

        let mut spec = mandor_core::spec::test_spec(mandor_core::CliId::Claude, TaskKind::Edit);
        spec.accept = Some("echo made>made.txt&& echo more>>a.txt".into());
        let mut result: WorkerResult = serde_json::from_value(serde_json::json!({
            "schema": "", "task_id": spec.task_id, "cli": spec.cli, "model": null,
            "auth_mode": spec.auth, "status": "ok", "error": null, "summary": "",
            "summary_source": "none", "final_text": null, "session_id": null,
            "files_changed": [], "usage": mandor_core::event::Usage::default(),
            "exit": null, "started_at": "", "finished_at": "", "duration_ms": 0
        }))
        .unwrap();
        let mut cancel = CancelSignal::new(std::future::pending::<()>());
        let checked = check(
            &host,
            &spec,
            false,
            run_dir.path(),
            &wt,
            &mut result,
            &mut cancel,
            &mut Untouched::Skip,
        )
        .await;
        assert!(checked.outcome.accept.as_ref().is_some_and(|a| a.passed));
        assert!(wt.path.join("made.txt").exists());

        worktree::reset(&wt, checked.tree.as_deref().unwrap())
            .await
            .unwrap();
        let changed: Vec<String> = worktree::collect(&wt)
            .await
            .unwrap()
            .1
            .into_iter()
            .map(|c| c.path)
            .collect();
        assert_eq!(changed, ["worker.txt"]);
        worktree::remove(&wt).await;
    }
}
