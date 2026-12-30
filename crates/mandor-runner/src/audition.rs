//! Audition: grade workers on a historical commit in an isolated snapshot with no git history.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use mandor_core::{
    ApplyMode, AuthMode, CliId, ErrorKind, MandorError, RunStatus, TaskKind, Timeouts,
    spec::validate_accept, spending::SpendingGuard,
};

use crate::{Origin, Runner, TaskRequest, new_task_id, safe, test_files};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditionWorker {
    pub cli: CliId,
    pub auth: AuthMode,
    pub model: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AuditionRequest {
    pub repo: PathBuf,
    pub commit: String,
    pub accept: String,
    pub workers: Vec<AuditionWorker>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditionCandidate {
    pub cli: CliId,
    pub model: Option<String>,
    pub passed: bool,
    pub worker_ok: bool,
    pub tests_applied: bool,
    pub duration_ms: u64,
    pub cost_usd: Option<f64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditionReport {
    pub commit: String,
    pub parent: String,
    pub prompt: String,
    pub code_files: Vec<String>,
    pub test_files: Vec<String>,
    pub candidates: Vec<AuditionCandidate>,
}

struct SnapshotGuard(PathBuf);

impl Drop for SnapshotGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Splits changed paths into `(code_files, test_files)` using the runner's test-file heuristic.
pub fn split_changed_files(files: &[String]) -> (Vec<String>, Vec<String>) {
    let mut code = Vec::new();
    let mut tests = Vec::new();
    for file in files {
        if test_files::is_test_file(file) {
            tests.push(file.clone());
        } else {
            code.push(file.clone());
        }
    }
    (code, tests)
}

fn git_cmd(host: &mandor_adapters::HostEnv, cwd: &Path) -> Result<Command, MandorError> {
    let git = mandor_proc::resolve_program("git", host.get("PATH"), cwd)
        .ok_or_else(|| MandorError::new(ErrorKind::Io, "git is not on PATH"))?;
    let mut cmd = Command::new(git);
    cmd.arg("-c").arg("core.fsmonitor=false").current_dir(cwd);
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(mandor_core::is_provider_key_var) {
            cmd.env_remove(&name);
        }
    }
    Ok(cmd)
}

fn git_stdout(
    host: &mandor_adapters::HostEnv,
    cwd: &Path,
    args: &[&str],
) -> Result<Vec<u8>, MandorError> {
    let out = git_cmd(host, cwd)?
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| MandorError::new(ErrorKind::Io, format!("git failed to run: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(MandorError::new(
            ErrorKind::Usage,
            format!("git {} failed: {err}", args.join(" ")),
        ));
    }
    Ok(out.stdout)
}

/// Checks out `parent_commit` into `dest` using a scratch index so `repo`'s index and HEAD stay
/// untouched, then creates a fresh single-commit repository so workers cannot read target history.
fn create_isolated_snapshot(
    host: &mandor_adapters::HostEnv,
    repo: &Path,
    parent_commit: &str,
    dest: &Path,
) -> Result<SnapshotGuard, MandorError> {
    fs::create_dir_all(dest)
        .map_err(|e| MandorError::new(ErrorKind::Io, format!("create snapshot dir: {e}")))?;
    let guard = SnapshotGuard(dest.to_path_buf());
    let scratch_index = dest.join(".audition-index");

    let mut checkout = git_cmd(host, repo)?;
    checkout
        .env("GIT_INDEX_FILE", &scratch_index)
        .args(["-c", "core.autocrlf=false"])
        .arg("--work-tree")
        .arg(dest)
        .args(["checkout", "-q", parent_commit, "--", "."])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let out = checkout
        .output()
        .map_err(|e| MandorError::new(ErrorKind::Io, format!("git checkout failed: {e}")))?;
    let _ = fs::remove_file(&scratch_index);
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(MandorError::new(
            ErrorKind::Io,
            format!("git checkout {parent_commit} failed: {err}"),
        ));
    }

    git_stdout(host, dest, &["init", "-q"])?;
    git_stdout(host, dest, &["config", "core.autocrlf", "false"])?;
    git_stdout(host, dest, &["add", "-A"])?;
    git_stdout(
        host,
        dest,
        &[
            "-c",
            "user.name=audition",
            "-c",
            "user.email=audition@local",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "base",
        ],
    )?;
    Ok(guard)
}

fn apply_patch(host: &mandor_adapters::HostEnv, cwd: &Path, patch: &[u8]) -> bool {
    let Ok(mut cmd) = git_cmd(host, cwd) else {
        return false;
    };
    let Ok(mut child) = cmd
        .args(["-c", "core.autocrlf=false", "apply", "--whitespace=nowarn"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let wrote = child
        .stdin
        .take()
        .is_some_and(|mut stdin| stdin.write_all(patch).is_ok());
    let ok = child.wait().is_ok_and(|s| s.success());
    wrote && ok
}

impl Runner {
    /// Runs `req.workers` against `req.commit`'s parent snapshot without exposing target git
    /// history, applies the commit's test diff afterward, and grades each with `req.accept`.
    pub async fn audition(&self, req: AuditionRequest) -> Result<AuditionReport, MandorError> {
        if req.workers.is_empty() {
            return Err(MandorError::new(
                ErrorKind::Usage,
                "audition needs at least one worker",
            ));
        }
        validate_accept(&req.accept)?;
        let data_dir = self.data_dir.clone().ok_or_else(|| {
            MandorError::new(ErrorKind::Io, "cannot run audition without a data folder")
        })?;

        let commit = String::from_utf8_lossy(&git_stdout(
            &self.host,
            &req.repo,
            &["rev-parse", "--verify", &req.commit],
        )?)
        .trim()
        .to_string();
        let parent_spec = format!("{commit}^");
        let parent = String::from_utf8_lossy(&git_stdout(
            &self.host,
            &req.repo,
            &["rev-parse", "--verify", &parent_spec],
        )?)
        .trim()
        .to_string();
        let prompt = String::from_utf8_lossy(&git_stdout(
            &self.host,
            &req.repo,
            &["show", "-s", "--format=%B", &commit],
        )?)
        .trim()
        .to_string();
        let changed_raw = String::from_utf8_lossy(&git_stdout(
            &self.host,
            &req.repo,
            &["diff", "--name-only", &parent, &commit],
        )?)
        .to_string();
        let changed: Vec<String> = changed_raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        let (code_files, test_files) = split_changed_files(&changed);
        if code_files.is_empty() || test_files.is_empty() {
            return Err(MandorError::new(
                ErrorKind::Usage,
                "audition commit must change both code files and test files",
            ));
        }

        let mut diff_args = vec!["diff", "--binary", &parent, &commit, "--"];
        diff_args.extend(test_files.iter().map(String::as_str));
        let test_patch = git_stdout(&self.host, &req.repo, &diff_args)?;

        let mut candidates = Vec::with_capacity(req.workers.len());
        for worker in req.workers {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let snap_dir = data_dir
                .join("auditions")
                .join(format!("{}-{nanos}", new_task_id(SystemTime::now())));
            let _guard = create_isolated_snapshot(&self.host, &req.repo, &parent, &snap_dir)?;

            let task = self.prepare(TaskRequest {
                goal: prompt.clone(),
                kind: TaskKind::Edit,
                cli: worker.cli,
                model: worker.model.clone(),
                effort: None,
                auth: worker.auth,
                cwd: Some(snap_dir.clone()),
                scope: code_files.clone(),
                accept: None,
                setup: None,
                apply: ApplyMode::Auto,
                timeouts: Timeouts::default(),
                allow_experimental: false,
                origin: Origin::Run,
                budget_usd: None,
                spending: SpendingGuard::default(),
                context: vec![],
                role: None,
                provider: None,
                route: None,
            });
            let finished = self.execute(task, std::future::pending::<()>()).await;
            let worker_ok = finished.result.status == RunStatus::Ok;
            let tests_applied = apply_patch(&self.host, &snap_dir, &test_patch);
            let passed = if tests_applied {
                let run_dir = finished.run_dir.clone().unwrap_or_else(|| snap_dir.clone());
                let mut cancel = safe::CancelSignal::new(std::future::pending::<()>());
                let outcome = safe::run_command(
                    &self.host,
                    &req.accept,
                    &snap_dir,
                    &run_dir,
                    ["audition.log", "audition.err.log"],
                    &[],
                    &mut cancel,
                )
                .await;
                outcome.passed
            } else {
                false
            };
            candidates.push(AuditionCandidate {
                cli: worker.cli,
                model: worker.model,
                passed,
                worker_ok,
                tests_applied,
                duration_ms: finished.result.duration_ms,
                cost_usd: finished
                    .result
                    .total_cost_usd
                    .or(finished.result.usage.cost_usd),
                error: finished.result.error.map(|e| e.message),
            });
        }

        Ok(AuditionReport {
            commit,
            parent,
            prompt,
            code_files,
            test_files,
            candidates,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_changed_files_separates_code_and_tests() {
        let files = vec![
            "src/lib.rs".into(),
            "tests/integration.rs".into(),
            "app/src/util.test.ts".into(),
            "README.md".into(),
        ];
        let (code, tests) = split_changed_files(&files);
        assert_eq!(code, vec!["src/lib.rs", "README.md"]);
        assert_eq!(tests, vec!["tests/integration.rs", "app/src/util.test.ts"]);
    }

    #[test]
    fn isolated_snapshot_hides_target_commit_history() {
        let repo = tempfile::tempdir().unwrap();
        let snap_parent = tempfile::tempdir().unwrap();
        let host = mandor_adapters::HostEnv::from_process();

        git_stdout(&host, repo.path(), &["init", "-q"]).unwrap();
        fs::write(repo.path().join("lib.txt"), "v1\n").unwrap();
        git_stdout(&host, repo.path(), &["add", "-A"]).unwrap();
        git_stdout(
            &host,
            repo.path(),
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@local",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "parent",
            ],
        )
        .unwrap();
        let parent = String::from_utf8_lossy(
            &git_stdout(&host, repo.path(), &["rev-parse", "HEAD"]).unwrap(),
        )
        .trim()
        .to_string();

        fs::write(repo.path().join("lib.txt"), "secret-answer\n").unwrap();
        git_stdout(&host, repo.path(), &["add", "-A"]).unwrap();
        git_stdout(
            &host,
            repo.path(),
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@local",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "target",
            ],
        )
        .unwrap();
        let target = String::from_utf8_lossy(
            &git_stdout(&host, repo.path(), &["rev-parse", "HEAD"]).unwrap(),
        )
        .trim()
        .to_string();

        let snap_dir = snap_parent.path().join("snap");
        let _guard = create_isolated_snapshot(&host, repo.path(), &parent, &snap_dir).unwrap();
        assert_eq!(
            fs::read_to_string(snap_dir.join("lib.txt"))
                .unwrap()
                .replace("\r\n", "\n"),
            "v1\n"
        );
        assert!(git_stdout(&host, &snap_dir, &["cat-file", "-e", &target]).is_err());
        assert_eq!(
            fs::read_to_string(repo.path().join("lib.txt")).unwrap(),
            "secret-answer\n"
        );
    }
}
