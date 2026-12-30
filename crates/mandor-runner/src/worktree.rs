//! Git worktrees for tasks that write ("Tulis aman").
//!
//! A task that writes never touches the user's folder directly. Mandor makes a detached
//! git worktree under `<data>/wt/<id>` from a snapshot of the user's work (`HEAD`, or
//! `git stash create` when tracked files have uncommitted changes, plus the new files
//! that git neither tracks nor ignores, added through a temporary index), the worker runs
//! there, and Mandor collects the changes as a binary patch. The worktree is removed as
//! soon as the patch is saved; applying and undoing work from the patch.
//!
//! Every git command runs with `core.hooksPath` pointed at an empty folder and
//! `core.fsmonitor` off, so a repository's own config cannot make Mandor run a program,
//! and with `core.longpaths` on for deep paths on Windows. No branch is created, so the
//! user's repository keeps no trace of the task once the worktree is gone.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use mandor_adapters::HostEnv;
use mandor_core::write::ChangeKind;
use mandor_core::{ErrorKind, MandorError, tr};

/// Longest time one git command may take.
pub(crate) const GIT_TIMEOUT: Duration = Duration::from_secs(120);

/// Folder under the data directory that holds the worktrees.
pub const WORKTREES_DIR: &str = "wt";

/// How much of the files git does not track goes into a worker's copy.
pub(crate) struct Limits {
    pub file_bytes: u64,
    pub files: usize,
    pub total_bytes: u64,
}

/// Every blob stays in the repository's object store, and adding thousands of small
/// files takes tens of seconds.
const NEW_FILE_LIMITS: Limits = Limits {
    file_bytes: 10 * 1024 * 1024,
    files: 2_000,
    total_bytes: 200 * 1024 * 1024,
};

/// Most names the warning about left-out files spells out.
const NAMES_IN_WARNING: usize = 5;

/// How long removing a temporary file of the snapshot is retried: half a second at most.
const REMOVE_TRIES: u32 = 50;
const REMOVE_PAUSE: std::time::Duration = std::time::Duration::from_millis(10);

/// Starts the name of a folder under [`WORKTREES_DIR`] that keeps installed packages.
const KEEP_PREFIX: &str = "keep-";
/// Kept `node_modules` folders that stay; each can take hundreds of megabytes.
const KEPT_MOST: usize = 3;
const PACKAGES: &str = "node_modules";
/// The files that say which packages belong in `node_modules`: the manifest, then the
/// lock files.
const PACKAGE_FILES: [&str; 6] = [
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];

/// The start value of [`fnv`].
const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a: a hash that stays the same between versions, for file names.
fn fnv(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// A git binary and the safe settings Mandor uses with it.
#[derive(Debug, Clone)]
pub(crate) struct Git {
    program: PathBuf,
    no_hooks: PathBuf,
}

/// The output of one git command.
pub(crate) struct GitOut {
    pub ok: bool,
    /// The exit code, `None` when a signal ended git.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

impl Git {
    pub(crate) fn find(host: &HostEnv, cwd: &Path, data_dir: &Path) -> Result<Self, MandorError> {
        let program =
            mandor_proc::resolve_program("git", host.get("PATH"), cwd).ok_or_else(|| {
                MandorError::new(
                    ErrorKind::CliNotFound,
                    tr(
                        "tasks that write need git on PATH; install git first",
                        "tugas yang menulis butuh Git, dan Git belum terpasang",
                    ),
                )
            })?;
        Ok(Self {
            program,
            no_hooks: data_dir.join("nohooks"),
        })
    }

    pub(crate) async fn run(&self, cwd: &Path, args: &[&str]) -> Result<GitOut, MandorError> {
        self.run_os(cwd, args.iter().map(OsString::from).collect())
            .await
    }

    pub(crate) async fn run_os(
        &self,
        cwd: &Path,
        args: Vec<OsString>,
    ) -> Result<GitOut, MandorError> {
        self.run_env(cwd, args, &[]).await
    }

    /// Like [`Git::run_os`], with extra environment variables.
    pub(crate) async fn run_env(
        &self,
        cwd: &Path,
        args: Vec<OsString>,
        env: &[(&str, OsString)],
    ) -> Result<GitOut, MandorError> {
        let mut hooks = OsString::from("core.hooksPath=");
        hooks.push(self.no_hooks.as_os_str());
        self.start(cwd, &["-c".into(), hooks], args, env, GIT_TIMEOUT)
            .await
    }

    /// The top folder of the repository that holds `cwd`. Git's words are the English ones,
    /// because a refusal is told apart by them.
    pub(crate) async fn top(&self, cwd: &Path) -> Result<GitOut, MandorError> {
        let args = ["rev-parse", "--show-toplevel"].map(OsString::from).into();
        self.run_env(cwd, args, &[("LC_ALL", "C".into())]).await
    }

    /// Like [`Git::run_env`], but with the hooks of the repository: for a commit that the
    /// user makes, which has to pass what the project asks of every commit.
    pub(crate) async fn run_with_hooks(
        &self,
        cwd: &Path,
        args: Vec<OsString>,
        env: &[(&str, OsString)],
        limit: Duration,
    ) -> Result<GitOut, MandorError> {
        self.start(cwd, &[], args, env, limit).await
    }

    async fn start(
        &self,
        cwd: &Path,
        first: &[OsString],
        args: Vec<OsString>,
        env: &[(&str, OsString)],
        limit: Duration,
    ) -> Result<GitOut, MandorError> {
        let mut cmd = tokio::process::Command::new(&self.program);
        cmd.args(first)
            .args([
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.longpaths=true",
                "-c",
                "core.quotepath=false",
            ])
            .args(args)
            .current_dir(cwd)
            .env("GIT_TERMINAL_PROMPT", "0")
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null());
        crate::git::drop_provider_keys(&mut cmd);
        let out = tokio::time::timeout(limit, mandor_proc::output(cmd))
            .await
            .map_err(|_| MandorError::new(ErrorKind::Io, "git took too long and was stopped"))?
            .map_err(|e| MandorError::new(ErrorKind::Io, format!("cannot run git: {e}")))?;
        Ok(GitOut {
            ok: out.status.success(),
            code: out.status.code(),
            stdout: out.stdout,
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }

    /// Like [`Git::run`], but a failure becomes an error that names `what`.
    pub(crate) async fn must(
        &self,
        cwd: &Path,
        args: &[&str],
        what: &str,
    ) -> Result<Vec<u8>, MandorError> {
        let out = self.run(cwd, args).await?;
        if out.ok {
            Ok(out.stdout)
        } else {
            Err(MandorError::new(
                ErrorKind::Io,
                format!("git could not {what}: {}", first_line(&out.stderr)),
            ))
        }
    }
}

/// A worktree made for one task.
#[derive(Debug, Clone)]
pub(crate) struct Worktree {
    pub git: Git,
    /// Root of the user's repository.
    pub repo_root: PathBuf,
    /// The task's working directory inside the repository, with `/` and a trailing `/`,
    /// or `""` at the root.
    pub prefix: String,
    pub base: String,
    /// What the worker's changes are compared with: `base`, or, after a setup command,
    /// a tree of the worktree as setup left it, so its files are not the worker's work.
    pub diff_base: String,
    /// The worktree folder.
    pub path: PathBuf,
    /// The warning for the task when some new files are not in the copy.
    pub left_out: Option<String>,
}

impl Worktree {
    /// The working directory of the worker inside the worktree.
    pub fn worker_cwd(&self) -> PathBuf {
        let mut p = self.path.clone();
        for seg in self.prefix.split('/').filter(|s| !s.is_empty()) {
            p.push(seg);
        }
        p
    }
}

/// Where a task's folder sits in its repository.
#[derive(Debug, Clone)]
pub(crate) struct Located {
    pub git: Git,
    pub repo_root: PathBuf,
    pub prefix: String,
}

/// Whether git refused because the folder belongs to another account of this computer.
pub(crate) fn is_distrust(said: &str) -> bool {
    said.contains("detected dubious ownership")
}

pub(crate) fn distrust_error(cwd: &Path) -> MandorError {
    MandorError::new(
        ErrorKind::Usage,
        tr!(
            "git does not trust {}, because it belongs to another account of this computer; trust it above the message box when you know the folder",
            "Git belum mempercayai {}, karena foldernya milik akun lain di komputer ini. Kalau kamu mengenal foldernya, percayai di atas kotak pesan",
            cwd.display()
        ),
    )
}

/// Why no private copy can be made while a merge, a rebase or the like waits for the user: git
/// takes no snapshot of a file with conflicts. `None` when there is no such file.
async fn open_conflicts(git: &Git, repo_root: &Path) -> Option<MandorError> {
    let args = ["diff", "--name-only", "--diff-filter=U", "-z"];
    let out = git.run(repo_root, &args).await.ok().filter(|o| o.ok)?;
    let listed = text(&out.stdout);
    let files: Vec<&str> = listed.split('\0').filter(|f| !f.is_empty()).collect();
    let (first, more) = files.split_first()?;
    let named = if more.is_empty() {
        (*first).to_string()
    } else {
        tr!("{first} and {} more", "{first} dan {} lainnya", more.len())
    };
    Some(MandorError::new(
        ErrorKind::Usage,
        tr!(
            "a merge in Git is not finished in this folder. Solve the conflicts in {named} and commit, or stop the merge with git merge --abort; then send this again",
            "Merge Git di folder ini belum selesai. Selesaikan bentroknya di {named} lalu commit, atau batalkan dengan git merge --abort. Setelah itu kirim lagi"
        ),
    ))
}

/// Finds the repository that holds `cwd`.
pub(crate) async fn locate(
    host: &HostEnv,
    data_dir: &Path,
    cwd: &Path,
) -> Result<Located, MandorError> {
    let git = Git::find(host, cwd, data_dir)?;
    let top = git.top(cwd).await?;
    if !top.ok && is_distrust(&top.stderr) {
        return Err(distrust_error(cwd));
    }
    if !top.ok && !top.stderr.contains("not a git repository") {
        return Err(MandorError::new(
            ErrorKind::Usage,
            tr!(
                "git cannot read the repository of {}: {}",
                "Git tidak bisa membaca repositori di {}: {}",
                cwd.display(),
                first_line(&top.stderr)
            ),
        ));
    }
    if !top.ok {
        return Err(MandorError::new(
            ErrorKind::Usage,
            tr!(
                "{} is not inside a git repository; tasks that write need one (run git init and make a first commit)",
                "{} belum memakai Git, dan tugas yang menulis membutuhkannya (jalankan git init, lalu buat commit pertama)",
                cwd.display()
            ),
        ));
    }
    let repo_root = PathBuf::from(text(&top.stdout).trim());
    // A repository can keep its files elsewhere (core.worktree). Then every
    // file would count as inside the task's folder, so such tasks are refused.
    let inside = match (
        std::fs::canonicalize(cwd),
        std::fs::canonicalize(&repo_root),
    ) {
        (Ok(c), Ok(r)) => c.starts_with(&r),
        _ => false,
    };
    if !inside {
        return Err(MandorError::new(
            ErrorKind::Usage,
            tr!(
                "the git repository of {} keeps its files in another folder ({}); tasks that write cannot run there",
                "repositori Git dari {} menaruh filenya di folder lain ({}), jadi tugas yang menulis tidak bisa berjalan di sana",
                cwd.display(),
                repo_root.display()
            ),
        ));
    }
    let prefix = text(
        &git.must(
            cwd,
            &["rev-parse", "--show-prefix"],
            "read the folder inside the repository",
        )
        .await?,
    )
    .trim()
    .to_string();
    Ok(Located {
        git,
        repo_root,
        prefix,
    })
}

/// One snapshot at a time per repository in this process: `git stash create` takes the
/// index lock. Other Mandor processes are kept out by [`snapshot_file`].
pub(crate) fn snapshot_lock(repo_root: &Path) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Default::default);
    let key = canonical_repo(repo_root);
    let mut locks = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    locks
        .entry(key)
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone()
}

fn canonical_repo(repo_root: &Path) -> PathBuf {
    std::fs::canonicalize(repo_root).unwrap_or_else(|_| repo_root.to_path_buf())
}

/// The lock file shared by every Mandor process that snapshots `repo_root`, even when
/// one process uses a different data folder: one file per repository in the per-user
/// cache (or the data folder when there is no cache folder), named after the canonical
/// repository path.
fn snapshot_file(data_dir: &Path, repo_root: &Path) -> Result<PathBuf, MandorError> {
    let root = canonical_repo(repo_root);
    let hash = fnv(FNV_START, root.as_os_str().as_encoded_bytes());
    let dir = directories::ProjectDirs::from("dev", "kele", "mandor")
        .map(|p| p.cache_dir().join("locks"))
        .unwrap_or_else(|| data_dir.join("locks"));
    std::fs::create_dir_all(&dir).map_err(|e| {
        MandorError::new(
            ErrorKind::Io,
            format!("cannot create {}: {e}", dir.display()),
        )
    })?;
    Ok(dir.join(format!("snapshot-{hash:016x}.lock")))
}

/// Makes the worktree for `task_id`, with no way to cancel.
#[cfg(test)]
pub(crate) async fn create(
    located: Located,
    data_dir: &Path,
    task_id: &str,
) -> Result<Worktree, MandorError> {
    create_until(located, data_dir, task_id, std::future::pending()).await
}

/// Makes the worktree for `task_id`. `cancel` ends waiting for another snapshot and the
/// copying of new files, which can take long; `git worktree add` is never cut off, so no
/// half-made worktree stays.
pub(crate) async fn create_until<C>(
    located: Located,
    data_dir: &Path,
    task_id: &str,
    cancel: C,
) -> Result<Worktree, MandorError>
where
    C: Future<Output = ()>,
{
    let Located {
        git,
        repo_root,
        prefix,
    } = located;
    let head = git
        .run(
            &repo_root,
            &["rev-parse", "--verify", "-q", "HEAD^{commit}"],
        )
        .await?;
    if !head.ok {
        return Err(MandorError::new(
            ErrorKind::Usage,
            tr(
                "the repository has no commit yet; make a first commit before a task writes",
                "Git di folder ini belum punya commit; buat commit pertama sebelum ada tugas yang menulis",
            ),
        ));
    }
    let head = text(&head.stdout).trim().to_string();
    let mut cancel = std::pin::pin!(cancel);
    // A snapshot of uncommitted changes to tracked files, without touching the folder,
    // the index or the stash list. Empty output means there is nothing uncommitted.
    // Git takes the repository's index lock for it, so parallel tasks in one repository
    // must not run this at the same time; without these locks git exits with code 1 and
    // no message.
    let stash = {
        let lock = snapshot_lock(&repo_root);
        let _local = tokio::select! {
            biased;
            () = cancel.as_mut() => {
                return Err(MandorError::new(
                    ErrorKind::Cancelled,
                    "cancelled while waiting for another task's snapshot",
                ));
            }
            guard = lock.lock() => guard,
        };
        let path = snapshot_file(data_dir, &repo_root)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| {
                MandorError::new(
                    ErrorKind::Io,
                    format!("cannot open {}: {e}", path.display()),
                )
            })?;
        let mut file_lock = fd_lock::RwLock::new(file);
        let _across_processes = loop {
            match file_lock.try_write() {
                Ok(guard) => break guard,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    tokio::select! {
                        biased;
                        () = cancel.as_mut() => {
                            return Err(MandorError::new(
                                ErrorKind::Cancelled,
                                "cancelled while waiting for another task's snapshot",
                            ));
                        }
                        () = tokio::time::sleep(Duration::from_millis(25)) => {}
                    }
                }
                Err(e) => {
                    return Err(MandorError::new(
                        ErrorKind::Io,
                        format!("cannot lock {}: {e}", path.display()),
                    ));
                }
            }
        };
        let args = ["stash", "create"];
        // A tracked file that was only saved again, with the same content, makes git exit with
        // code 1 and no word. It has then noted that nothing changed, so the second try knows it.
        let first = git.run(&repo_root, &args).await?;
        if first.ok {
            first.stdout
        } else if let Some(open) = open_conflicts(&git, &repo_root).await {
            return Err(open);
        } else {
            let what = "take a snapshot of your uncommitted changes";
            git.must(&repo_root, &args, what).await?
        }
    };
    let stash = text(&stash).trim().to_string();
    let base = if stash.is_empty() { head } else { stash };

    let dir = data_dir.join(WORKTREES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| {
        MandorError::new(
            ErrorKind::Io,
            format!("cannot create {}: {e}", dir.display()),
        )
    })?;
    let path = dir.join(short_id(task_id));
    if path.exists() {
        return Err(MandorError::new(
            ErrorKind::Internal,
            format!("worktree folder {} already exists", path.display()),
        ));
    }
    let (base, left_out) = tokio::select! {
        // A cancel that has already arrived wins over a step that is done at once.
        biased;
        () = cancel.as_mut() => {
            return Err(MandorError::new(
                ErrorKind::Cancelled,
                "cancelled while your new files were copied",
            ));
        }
        copied = add_new_files(&git, &repo_root, &prefix, &dir, task_id, base) => copied,
    };
    let mut args: Vec<OsString> = ["worktree", "add", "--detach", "--quiet"]
        .iter()
        .map(OsString::from)
        .collect();
    args.push(path.clone().into_os_string());
    args.push(OsString::from(&base));
    let out = git.run_os(&repo_root, args).await?;
    if !out.ok {
        return Err(MandorError::new(
            ErrorKind::Io,
            format!("git could not make a worktree: {}", first_line(&out.stderr)),
        ));
    }
    let _ = std::fs::write(owner_file(&path), format!("{}\n", std::process::id()));
    Ok(Worktree {
        git,
        repo_root,
        prefix,
        diff_base: base.clone(),
        base,
        path,
        left_out,
    })
}

/// The temporary files of [`snapshot_with_new_files`]. Dropping removes them, so they go
/// on every way out, also when the task is cancelled halfway.
pub(crate) struct TempFiles {
    pub paths: PathBuf,
    pub index: PathBuf,
    lock: PathBuf,
}

impl TempFiles {
    /// Absolute, because git runs in the repository and would resolve them from there.
    pub(crate) fn new(dir: &Path, task_id: &str) -> Result<Self, String> {
        let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
        let id = short_id(task_id);
        Ok(Self {
            paths: dir.join(format!("{id}.paths")),
            index: dir.join(format!("{id}.index")),
            lock: dir.join(format!("{id}.index.lock")),
        })
    }

    pub(crate) fn write_paths(&self, chosen: &[String]) -> Result<(), String> {
        std::fs::write(&self.paths, chosen.join("\0"))
            .map_err(|e| format!("cannot write {}: {e}", self.paths.display()))
    }
}

impl Drop for TempFiles {
    fn drop(&mut self) {
        for file in [&self.paths, &self.index, &self.lock] {
            // Best effort: most of the time some of them were never made. After a cancel,
            // Windows can hold a file for a moment while the killed git goes away.
            for _ in 0..REMOVE_TRIES {
                match std::fs::remove_file(file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        std::thread::sleep(REMOVE_PAUSE);
                    }
                    _ => break,
                }
            }
        }
    }
}

struct Snapshot {
    base: String,
    left_out: Vec<String>,
}

pub(crate) struct CopyError {
    pub reason: String,
    /// `git add` gave up, as it does when a file disappears after it was listed.
    pub again: bool,
}

impl From<String> for CopyError {
    fn from(reason: String) -> Self {
        Self {
            reason,
            again: false,
        }
    }
}

/// The base with the new files added, and the warning for the task. It never fails: a
/// task is better off with the old base than not running.
async fn add_new_files(
    git: &Git,
    repo_root: &Path,
    prefix: &str,
    dir: &Path,
    task_id: &str,
    base: String,
) -> (String, Option<String>) {
    let mut second = false;
    loop {
        match snapshot_with_new_files(git, repo_root, prefix, dir, task_id, &base).await {
            Ok(s) => return (s.base, left_out_warning(&s.left_out)),
            Err(e) if e.again && !second => second = true,
            Err(e) => {
                let warning = format!("new files could not be copied: {}", e.reason);
                return (base, Some(warning));
            }
        }
    }
}

/// Commits `base` plus the new files through an index of its own, so the user's folder,
/// index and stash list stay as they are.
async fn snapshot_with_new_files(
    git: &Git,
    repo_root: &Path,
    prefix: &str,
    dir: &Path,
    task_id: &str,
    base: &str,
) -> Result<Snapshot, CopyError> {
    let listed = git_step(
        git,
        repo_root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
        &[],
    )
    .await?;
    let (chosen, mut left_out) = choose_new_files(repo_root, prefix, &listed, &NEW_FILE_LIMITS);
    if chosen.is_empty() {
        return Ok(Snapshot {
            base: base.to_string(),
            left_out,
        });
    }

    let temp = TempFiles::new(dir, task_id)?;
    temp.write_paths(&chosen)?;
    let index = [("GIT_INDEX_FILE", temp.index.clone().into_os_string())];

    git_step(git, repo_root, &["read-tree", base], &index).await?;
    left_out.extend(stage(git, repo_root, &temp.paths, &chosen, &index).await?);
    let tree = git_step(git, repo_root, &["write-tree"], &index).await?;
    let tree = text(&tree).trim().to_string();

    // Set here, so the commit needs no git identity of the user.
    let identity = [
        ("GIT_AUTHOR_NAME", OsString::from("Mandor")),
        ("GIT_AUTHOR_EMAIL", OsString::from("mandor@localhost")),
        ("GIT_COMMITTER_NAME", OsString::from("Mandor")),
        ("GIT_COMMITTER_EMAIL", OsString::from("mandor@localhost")),
    ];
    let commit = git_step(
        git,
        repo_root,
        &["commit-tree", &tree, "-p", base, "-m", "mandor snapshot"],
        &identity,
    )
    .await?;
    Ok(Snapshot {
        base: text(&commit).trim().to_string(),
        left_out,
    })
}

/// Adds `chosen`, which `paths` lists with NUL between them, to the index that `env` names,
/// or else to the repository's own. Returns those that could not be read.
pub(crate) async fn stage(
    git: &Git,
    repo_root: &Path,
    paths: &Path,
    chosen: &[String],
    env: &[(&str, OsString)],
) -> Result<Vec<String>, CopyError> {
    let mut from_file = OsString::from("--pathspec-from-file=");
    from_file.push(paths);
    let mut add: Vec<OsString> = [
        "-c",
        "core.safecrlf=false",
        "--literal-pathspecs",
        "add",
        "--sparse",
        "--ignore-errors",
        "--pathspec-file-nul",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    add.push(from_file);
    let out = git
        .run_env(repo_root, add, env)
        .await
        .map_err(|e| e.message)?;
    if out.ok {
        return Ok(vec![]);
    }
    // 1 means some files could not be read; the others are in the index.
    if out.code != Some(1) {
        return Err(CopyError {
            reason: reason_line(&out.stderr).to_string(),
            again: true,
        });
    }
    let staged = git_step(git, repo_root, &["ls-files", "-z"], env).await?;
    let staged: HashSet<&[u8]> = staged.split(|b| *b == 0).collect();
    Ok(chosen
        .iter()
        .filter(|p| !staged.contains(p.as_bytes()))
        .cloned()
        .collect())
}

/// One git command of the snapshot; a failure is the reason for the warning.
pub(crate) async fn git_step(
    git: &Git,
    cwd: &Path,
    args: &[&str],
    env: &[(&str, OsString)],
) -> Result<Vec<u8>, String> {
    let out = git
        .run_env(cwd, args.iter().map(OsString::from).collect(), env)
        .await
        .map_err(|e| e.message)?;
    if out.ok {
        Ok(out.stdout)
    } else {
        Err(reason_line(&out.stderr).to_string())
    }
}

/// The line that says what went wrong. The first line is often only a remark on line
/// endings.
fn reason_line(stderr: &str) -> &str {
    stderr
        .lines()
        .find(|l| l.starts_with("error:") || l.starts_with("fatal:"))
        .unwrap_or_else(|| first_line(stderr))
}

/// Splits what `ls-files --others -z` listed into the files to copy and the names that
/// are left out. Files under the task's folder come first, so the limits cut elsewhere.
pub(crate) fn choose_new_files(
    repo_root: &Path,
    prefix: &str,
    listed: &[u8],
    limits: &Limits,
) -> (Vec<String>, Vec<String>) {
    let mut entries: Vec<&[u8]> = listed
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .collect();
    // Stable, so each half keeps git's order.
    entries.sort_by_key(|e| !e.starts_with(prefix.as_bytes()));
    let mut chosen = Vec::new();
    let mut left_out = Vec::new();
    let mut total = 0;
    for entry in entries {
        let Ok(path) = std::str::from_utf8(entry) else {
            left_out.push(text(entry));
            continue;
        };
        // A folder that is a repository itself is listed with a trailing `/`.
        if path.ends_with('/') || looks_secret(path) || goes_through_link(repo_root, path) {
            left_out.push(path.to_string());
            continue;
        }
        let meta = match std::fs::symlink_metadata(repo_root.join(path)) {
            Ok(meta) => meta,
            // Gone since git listed it.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                left_out.push(path.to_string());
                continue;
            }
        };
        let size = meta.len();
        if !meta.is_file()
            || size > limits.file_bytes
            || chosen.len() >= limits.files
            || size > limits.total_bytes - total
        {
            left_out.push(path.to_string());
            continue;
        }
        total += size;
        chosen.push(path.to_string());
    }
    (chosen, left_out)
}

/// Whether a folder on the way to `path` is a link. Git on Windows lists the files behind
/// a junction as if they were inside the repository.
fn goes_through_link(repo_root: &Path, path: &str) -> bool {
    Path::new(path)
        .ancestors()
        .skip(1)
        .filter(|p| !p.as_os_str().is_empty())
        .any(|p| std::fs::symlink_metadata(repo_root.join(p)).is_ok_and(|m| m.is_symlink()))
}

/// Whether the file name says it may hold a secret. The worker sends what it reads to its
/// provider.
pub(crate) fn looks_secret(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let ends = |suffixes: &[&str]| suffixes.iter().any(|s| name.ends_with(s));
    let env = name == ".env"
        || (name.starts_with(".env.") && !ends(&[".example", ".sample", ".template", ".dist"]));
    let known = matches!(
        name,
        ".npmrc" | ".netrc" | ".pypirc" | ".git-credentials" | "credentials.json"
    );
    let folder = [".aws/", ".kube/", ".docker/"]
        .iter()
        .any(|dir| lower.contains(dir));
    env || known
        || folder
        || ends(&[".pem", ".key", ".pfx", ".p12", ".kdbx"])
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
}

fn left_out_warning(names: &[String]) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let mut list = names[..names.len().min(NAMES_IN_WARNING)].join(", ");
    if names.len() > NAMES_IN_WARNING {
        list.push_str(&tr!(
            ", and {} more",
            ", dan {} lagi",
            names.len() - NAMES_IN_WARNING
        ));
    }
    Some(tr!(
        "left out of the worker's copy: {list} (files git does not track that look like secrets, are links, are too large or could not be read)",
        "tidak ikut ke salinan agen: {list} (file yang tidak dicatat Git dan tampak seperti rahasia, berupa tautan, terlalu besar, atau tidak bisa dibaca)"
    ))
}

/// Takes the worktree as the setup command left it (installed packages, a changed
/// lock file) as the point the worker's changes are compared with.
pub(crate) async fn mark_setup(wt: &mut Worktree) -> Result<(), MandorError> {
    let g = &wt.git;
    g.must(
        &wt.path,
        &["add", "-A"],
        "record what the setup command made",
    )
    .await?;
    let tree = g
        .must(
            &wt.path,
            &["write-tree"],
            "record what the setup command made",
        )
        .await?;
    wt.diff_base = text(&tree).trim().to_string();
    Ok(())
}

/// The tree of what is staged, which after [`collect`] is the worktree as it is.
pub(crate) async fn write_tree(wt: &Worktree) -> Result<String, MandorError> {
    let tree = wt
        .git
        .must(&wt.path, &["write-tree"], "record the worker's changes")
        .await?;
    Ok(text(&tree).trim().to_string())
}

/// Puts the worktree back to `tree` (a tree or a commit) for another run. Ignored files
/// stay, so installed packages survive.
pub(crate) async fn reset(wt: &Worktree, tree: &str) -> Result<(), MandorError> {
    let g = &wt.git;
    // A worker may have committed, or switched to a branch of the user's repository.
    // `--no-deref` moves only this worktree's HEAD, never that branch.
    g.must(
        &wt.path,
        &["update-ref", "--no-deref", "HEAD", &wt.base],
        "reset the worktree",
    )
    .await?;
    g.must(
        &wt.path,
        &["read-tree", "--reset", "-u", tree],
        "reset the worktree",
    )
    .await?;
    // Twice `f`, so a nested repository a worker left behind goes too.
    g.must(&wt.path, &["clean", "-ffd"], "reset the worktree")
        .await?;
    Ok(())
}

/// The last 8 characters of the task id (the random part), lower case, to keep Windows
/// paths short.
fn short_id(task_id: &str) -> String {
    let n = task_id.len();
    task_id[n.saturating_sub(8)..].to_ascii_lowercase()
}

/// One changed file, by repository path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Change {
    pub path: String,
    pub change: ChangeKind,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
}

/// Stages everything in the worktree (ignored files stay out) and returns the patch
/// against the base and the list of changed files.
pub(crate) async fn collect(wt: &Worktree) -> Result<(Vec<u8>, Vec<Change>), MandorError> {
    wt.git
        .must(&wt.path, &["add", "-A"], "collect the worker's changes")
        .await?;
    changes_in(wt, &["--cached", &wt.diff_base]).await
}

/// The patch and the changed files from one tree to another.
pub(crate) async fn between(
    wt: &Worktree,
    from: &str,
    to: &str,
) -> Result<(Vec<u8>, Vec<Change>), MandorError> {
    changes_in(wt, &[from, to]).await
}

async fn changes_in(wt: &Worktree, range: &[&str]) -> Result<(Vec<u8>, Vec<Change>), MandorError> {
    let diff = async |options: &[&str], what: &str| {
        let args = [&["diff", "--no-renames"], options, range, &["--"]].concat();
        wt.git.must(&wt.path, &args, what).await
    };
    let patch = diff(
        &["--binary", "--no-color", "--no-ext-diff", "--no-textconv"],
        "write the patch",
    )
    .await?;
    let status = diff(&["--name-status", "-z"], "list the changed files").await?;
    let numstat = diff(&["--numstat", "-z"], "count the changed lines").await?;
    let mut changes = parse_name_status(&status);
    let counts = parse_numstat(&numstat);
    for c in &mut changes {
        if let Some((_, a, d)) = counts.iter().find(|(p, _, _)| *p == c.path) {
            c.additions = *a;
            c.deletions = *d;
        }
    }
    Ok((patch, changes))
}

fn parse_name_status(raw: &[u8]) -> Vec<Change> {
    let mut out = Vec::new();
    let mut it = raw.split(|b| *b == 0).filter(|s| !s.is_empty());
    while let (Some(code), Some(path)) = (it.next(), it.next()) {
        let change = match code.first() {
            Some(b'A') => ChangeKind::Added,
            Some(b'D') => ChangeKind::Deleted,
            _ => ChangeKind::Modified,
        };
        out.push(Change {
            path: text(path),
            change,
            additions: None,
            deletions: None,
        });
    }
    out
}

/// `--numstat -z` without renames: `ADDED\tDELETED\tPATH\0`, with `-` for binary files.
fn parse_numstat(raw: &[u8]) -> Vec<(String, Option<u64>, Option<u64>)> {
    raw.split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .filter_map(|rec| {
            let rec = text(rec);
            let mut parts = rec.splitn(3, '\t');
            let a = parts.next()?.parse().ok();
            let d = parts.next()?.parse().ok();
            Some((parts.next()?.to_string(), a, d))
        })
        .collect()
}

/// Removes the worktree folder and git's record of it. Best effort: a folder that
/// cannot be removed now is pruned the next time.
pub(crate) async fn remove(wt: &Worktree) {
    let mut args: Vec<OsString> = ["worktree", "remove", "--force"]
        .iter()
        .map(OsString::from)
        .collect();
    args.push(wt.path.clone().into_os_string());
    let _ = wt.git.run_os(&wt.repo_root, args).await;
    if wt.path.exists() {
        let _ = std::fs::remove_dir_all(&wt.path);
    }
    let _ = std::fs::remove_file(owner_file(&wt.path));
    let _ = wt.git.run(&wt.repo_root, &["worktree", "prune"]).await;
}

fn owner_file(wt_path: &Path) -> PathBuf {
    let mut name = wt_path.as_os_str().to_os_string();
    name.push(".owner");
    PathBuf::from(name)
}

/// Removes worktrees left by a crashed Mandor process. A worktree stays while its task
/// is active, while its owner process is alive, or while it is fresh and has no owner
/// marker yet (a version before the marker or a crash during creation).
pub(crate) fn prune_orphans(host: &HostEnv, data_dir: &Path, active: &HashSet<String>) -> usize {
    let dir = data_dir.join(WORKTREES_DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let entries: Vec<std::fs::DirEntry> = entries.filter_map(Result::ok).collect();
    let active: HashSet<String> = active.iter().map(|id| short_id(id)).collect();
    let live = |short: &str| -> bool {
        if active.contains(short) {
            return true;
        }
        let owner = dir.join(format!("{short}.owner"));
        if let Ok(pid) = std::fs::read_to_string(&owner)
            .and_then(|s| s.trim().parse::<u32>().map_err(std::io::Error::other))
        {
            return mandor_proc::process_alive(pid);
        }
        std::fs::metadata(dir.join(short))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| std::time::SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < std::time::Duration::from_secs(12 * 3600))
    };
    let mut removed = 0usize;
    let mut common_dirs: HashSet<PathBuf> = HashSet::new();
    for entry in &entries {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        if name.starts_with(KEEP_PREFIX) || live(&name) {
            continue;
        }
        if let Some(common) = common_git_dir(&path) {
            common_dirs.insert(common);
        }
        if std::fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
        let _ = std::fs::remove_file(owner_file(&path));
    }
    for entry in &entries {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let base = name
            .strip_suffix(".owner")
            .or_else(|| name.strip_suffix(".paths"))
            .or_else(|| name.strip_suffix(".index.lock"))
            .or_else(|| name.strip_suffix(".index"));
        if let Some(short) = base
            && !live(short)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    prune_kept(&entries);
    if let Some(program) = mandor_proc::resolve_program("git", host.get("PATH"), data_dir) {
        for common in common_dirs {
            let _ = std::process::Command::new(&program)
                .arg("--git-dir")
                .arg(&common)
                .args(["-c", "core.fsmonitor=false", "worktree", "prune"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    removed
}

/// Moves the installed packages of a finished task out of its copy, so a later task with
/// the same package files finds them. Best effort.
pub(crate) async fn keep_packages(wt: &Worktree) {
    for folder in package_folders(&wt.prefix) {
        let Some(dir) = real_folder(wt, folder) else {
            continue;
        };
        let packages = dir.join(PACKAGES);
        if !is_real_dir(&packages) || !ignored(wt, folder).await || !no_links(&packages, true) {
            continue;
        }
        // Named after the files as they are now, so the name fits what is installed.
        let Some(keep) = keep_dir(wt, folder, &dir) else {
            continue;
        };
        let kept = keep.join(PACKAGES);
        if std::fs::symlink_metadata(&kept).is_ok()
            || std::fs::create_dir_all(&keep).is_err()
            || !is_real_dir(&keep)
        {
            continue;
        }
        if std::fs::rename(&packages, &kept).is_err() {
            let _ = std::fs::remove_dir(&keep);
        }
    }
}

/// Moves kept packages into a new copy, for each package folder that has none. The
/// rename is atomic, so two tasks never get the same ones. Best effort.
pub(crate) async fn take_packages(wt: &Worktree) {
    for folder in package_folders(&wt.prefix) {
        let Some(dir) = real_folder(wt, folder) else {
            continue;
        };
        let packages = dir.join(PACKAGES);
        if std::fs::symlink_metadata(&packages).is_ok() {
            continue;
        }
        let Some(keep) = keep_dir(wt, folder, &dir) else {
            continue;
        };
        let kept = keep.join(PACKAGES);
        if !is_real_dir(&keep) || !is_real_dir(&kept) || !ignored(wt, folder).await {
            continue;
        }
        if std::fs::rename(&kept, &packages).is_ok() {
            let _ = std::fs::remove_dir(&keep);
        }
    }
}

/// The folders that may have packages for a task in `prefix`: the root (`""`), then each
/// folder down to the worker's, with a trailing `/`.
fn package_folders(prefix: &str) -> impl Iterator<Item = &str> {
    std::iter::once("").chain(prefix.match_indices('/').map(|(i, _)| &prefix[..=i]))
}

/// A folder itself, not a link or junction to one.
fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// `folder` of the copy, when no part of the way to it is a link that could lead out.
fn real_folder(wt: &Worktree, folder: &str) -> Option<PathBuf> {
    let mut path = wt.path.clone();
    for seg in folder.split('/').filter(|s| !s.is_empty()) {
        path.push(seg);
        if !is_real_dir(&path) {
            return None;
        }
    }
    Some(path)
}

async fn ignored(wt: &Worktree, folder: &str) -> bool {
    let path = format!("{folder}{PACKAGES}/");
    wt.git
        .run(&wt.path, &["check-ignore", "-q", "--", &path])
        .await
        .is_ok_and(|out| out.ok)
}

/// Whether no entry of `dir`, or of its `@scope` folders, is a link: npm workspaces and
/// pnpm link with absolute paths, which do not survive the move.
fn no_links(dir: &Path, scopes: bool) -> bool {
    let Ok(mut entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.all(|entry| {
        let Ok((entry, kind)) = entry.and_then(|e| e.file_type().map(|kind| (e, kind))) else {
            return false;
        };
        let scope = scopes && entry.file_name().as_encoded_bytes().starts_with(b"@");
        !kind.is_symlink() && (!scope || !kind.is_dir() || no_links(&entry.path(), false))
    })
}

/// Where the packages of `folder` (at `dir` in the copy) are kept, named after the
/// repository, the folder and its package files. `None` without `package.json` or
/// without a lock file.
fn keep_dir(wt: &Worktree, folder: &str, dir: &Path) -> Option<PathBuf> {
    // The length keeps one part from running into the next.
    let part = |hash: u64, bytes: &[u8]| {
        let length = (bytes.len() as u64).to_le_bytes();
        fnv(fnv(fnv(hash, &[0]), &length), bytes)
    };
    let root = canonical_repo(&wt.repo_root);
    let mut hash = part(FNV_START, root.as_os_str().as_encoded_bytes());
    hash = part(hash, folder.as_bytes());
    let (mut manifest, mut lock) = (false, false);
    for name in PACKAGE_FILES {
        let file = dir.join(name);
        if !std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) {
            continue;
        }
        hash = part(part(hash, name.as_bytes()), &std::fs::read(&file).ok()?);
        if name == PACKAGE_FILES[0] {
            manifest = true;
        } else {
            lock = true;
        }
    }
    (manifest && lock).then(|| wt.path.with_file_name(format!("{KEEP_PREFIX}{hash:016x}")))
}

/// Only the newest kept packages stay, and an empty `keep-*` left over for an hour goes.
fn prune_kept(entries: &[std::fs::DirEntry]) {
    let mut kept = Vec::new();
    for entry in entries {
        let path = entry.path();
        if !entry
            .file_name()
            .as_encoded_bytes()
            .starts_with(KEEP_PREFIX.as_bytes())
            || !is_real_dir(&path)
        {
            continue;
        }
        let Ok(time) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
            continue;
        };
        if is_real_dir(&path.join(PACKAGES)) {
            kept.push((time, path));
        } else if time
            .elapsed()
            .is_ok_and(|age| age > Duration::from_secs(3600))
        {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
    kept.sort_by(|a, b| b.cmp(a));
    for (_, path) in kept.into_iter().skip(KEPT_MOST) {
        // Renamed first, so a removal that stops half way leaves nothing to be taken.
        if std::fs::rename(path.join(PACKAGES), path.join("removing")).is_ok() {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn common_git_dir(wt_path: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(wt_path.join(".git")).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let gitdir = PathBuf::from(line);
    let gitdir = if gitdir.is_absolute() {
        gitdir
    } else {
        wt_path.join(gitdir)
    };
    gitdir.parent()?.parent().map(Path::to_path_buf)
}

/// Applies `patch_file` to the repository at `repo_root` (only the working tree, never the
/// index), or takes it back out with `reverse`. It checks first, so a patch that does not
/// fit changes nothing.
pub(crate) async fn apply_patch(
    git: &Git,
    repo_root: &Path,
    patch_file: &Path,
    reverse: bool,
) -> Result<(), String> {
    let mut base: Vec<OsString> = vec!["apply".into(), "--whitespace=nowarn".into()];
    if reverse {
        base.push("--reverse".into());
    }
    let mut check = base.clone();
    check.push("--check".into());
    check.push(patch_file.as_os_str().to_os_string());
    let out = git.run_os(repo_root, check).await.map_err(|e| e.message)?;
    if !out.ok {
        return Err(first_lines(&out.stderr, 3));
    }
    let mut run = base;
    run.push(patch_file.as_os_str().to_os_string());
    let out = git.run_os(repo_root, run).await.map_err(|e| e.message)?;
    if out.ok {
        Ok(())
    } else {
        Err(first_lines(&out.stderr, 3))
    }
}

/// The files of a patch that do not fit the folder. Git names only the first places, and in words
/// that change between versions, so it is asked about groups of files: a group that fits is done,
/// any other is halved until single files are left.
pub(crate) async fn conflicting(
    git: &Git,
    repo_root: &Path,
    patch_file: &Path,
    reverse: bool,
    paths: &[String],
) -> Vec<String> {
    let mut out = vec![];
    // The last group is asked first, so the groups go in backwards and the answer is in order.
    let mut groups: Vec<&[String]> = vec![];
    let mut rest = paths;
    while !rest.is_empty() {
        let (group, more) = rest.split_at(fitting(rest));
        groups.push(group);
        rest = more;
    }
    groups.reverse();
    while let Some(group) = groups.pop() {
        let mut args: Vec<OsString> = vec!["apply".into(), "--check".into()];
        args.extend(group.iter().map(|path| only_this(path)));
        if reverse {
            args.push("--reverse".into());
        }
        args.push("--".into());
        args.push(patch_file.as_os_str().to_os_string());
        if git.run_os(repo_root, args).await.is_ok_and(|o| !o.ok) {
            match group {
                [path] => out.push(path.clone()),
                _ => {
                    let (first, second) = group.split_at(group.len() / 2);
                    groups.extend([second, first]);
                }
            }
        }
    }
    out
}

/// How many of `paths` go into one command line. Windows takes 32,767 letters in all.
fn fitting(paths: &[String]) -> usize {
    const ROOM: usize = 16_000;
    let mut used = 0;
    let fit = paths.iter().take_while(|p| {
        // Letters of a pattern may be escaped, see `only_this`.
        used += "--include=".len() + 2 * p.len() + 3;
        used <= ROOM
    });
    fit.count().max(1)
}

/// The option of `git apply` for one file of a patch. The name is a pattern there.
pub(crate) fn only_this(path: &str) -> OsString {
    let mut only = String::from("--include=");
    for c in path.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            only.push('\\');
        }
        only.push(c);
    }
    only.into()
}

/// Brings a patch that no longer fits the folder into the private copy: what fits is changed,
/// and where both sides changed the same lines git leaves its conflict marks for the worker.
/// False when git cannot do that; then nothing was changed.
pub(crate) async fn merge_patch(wt: &Worktree, patch_file: &Path) -> Result<bool, MandorError> {
    let args: Vec<OsString> = vec![
        "apply".into(),
        "--3way".into(),
        "--whitespace=nowarn".into(),
        "--".into(),
        patch_file.as_os_str().to_os_string(),
    ];
    let out = wt.git.run_os(&wt.path, args).await?;
    let changed = wt
        .git
        .must(
            &wt.path,
            &["status", "--porcelain", "-z"],
            "read the merged changes",
        )
        .await?;
    // The marks end the merge in the index; the files keep them.
    wt.git
        .must(&wt.path, &["add", "-A"], "record the merged changes")
        .await?;
    Ok(out.ok || !changed.is_empty())
}

pub(crate) fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("unknown error")
}

fn first_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().take(n).collect();
    if lines.is_empty() {
        "git refused the patch".to_string()
    } else {
        lines.join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_git_lists() {
        let ns = b"M\0src/a.rs\0A\0new file.txt\0D\0old.bin\0";
        let c = parse_name_status(ns);
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].change, ChangeKind::Modified);
        assert_eq!(c[1].path, "new file.txt");
        assert_eq!(c[2].change, ChangeKind::Deleted);
        let num = parse_numstat(b"3\t1\tsrc/a.rs\0-\t-\told.bin\0");
        assert_eq!(num[0], ("src/a.rs".into(), Some(3), Some(1)));
        assert_eq!(num[1], ("old.bin".into(), None, None));
    }

    #[tokio::test]
    async fn the_files_that_clash_are_found_in_groups_in_order() {
        let repo = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = repo.path();
        let git = Git::find(&HostEnv::from_process(), root, data.path()).unwrap();
        let run = |args: &'static [&'static str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
                .args(args)
                .output()
                .expect("git on PATH");
            assert!(status.status.success(), "git {args:?} failed");
            status.stdout
        };
        let paths: Vec<String> = (0..40)
            .map(|i| format!("a [{i:02}]/{}.txt", "x".repeat(60)))
            .collect();
        run(&["init", "-q"]);
        for p in &paths {
            let file = root.join(p);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "one\n").unwrap();
        }
        run(&["add", "-A"]);
        run(&["commit", "-q", "-m", "first"]);
        for p in &paths {
            std::fs::write(root.join(p), "two\n").unwrap();
        }
        let patch = repo.path().join(".git").join("p.patch");
        std::fs::write(&patch, run(&["diff", "--binary"])).unwrap();
        run(&["checkout", "-q", "."]);
        let found = conflicting(&git, root, &patch, false, &paths).await;
        assert!(found.is_empty(), "{found:?}");
        for i in [3, 4, 39] {
            std::fs::write(root.join(&paths[i]), "other\n").unwrap();
        }
        let found = conflicting(&git, root, &patch, false, &paths).await;
        let expected = [&paths[3], &paths[4], &paths[39]];
        assert_eq!(found.iter().collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_command_line_takes_only_so_many_paths() {
        let paths: Vec<String> = (0..1000)
            .map(|i| format!("{}{i:04}", "x".repeat(96)))
            .collect();
        let n = fitting(&paths);
        assert!((50..200).contains(&n), "{n}");
        assert_eq!(fitting(&["y".repeat(40_000)]), 1, "never none");
    }

    #[test]
    fn short_ids_are_the_random_tail() {
        assert_eq!(short_id("01JG7Q2M8Z3V5W9K4T6R1B0CDE"), "6r1b0cde");
        assert_eq!(short_id("AB"), "ab");
    }

    #[test]
    fn secret_names_are_known_in_any_case_by_the_last_part() {
        for path in [
            ".env",
            "a/.ENV",
            ".env.local",
            ".Env.Production",
            "certs/server.PEM",
            "a.key",
            "a.pfx",
            "a.p12",
            "id_rsa",
            "x/ID_RSA.pub",
            "id_ed25519_work",
            ".npmrc",
            "a/.npmrc",
            ".netrc",
            "home/.pypirc",
            ".git-credentials",
            "credentials.json",
            "a/.aws/credentials",
            "x/.kube/config",
            "x/.docker/config.json",
            "pass.kdbx",
        ] {
            assert!(looks_secret(path), "{path}");
        }
        for path in [
            ".env.example",
            ".env.SAMPLE",
            ".env.template",
            ".env.local.dist",
            ".environment",
            "env",
            "keys.txt",
            ".env/readme.md",
            "id_rsa/notes.txt",
            "npmrc.txt",
            "credentials.md",
            "kube/config",
        ] {
            assert!(!looks_secret(path), "{path}");
        }
    }

    fn files_in(dir: &Path, files: &[(&str, usize)]) -> Vec<u8> {
        let mut listed = Vec::new();
        for (name, size) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![b'x'; *size]).unwrap();
            listed.extend_from_slice(name.as_bytes());
            listed.push(0);
        }
        listed
    }

    const SMALL: Limits = Limits {
        file_bytes: 10,
        files: 3,
        total_bytes: 15,
    };

    #[test]
    fn a_file_too_large_or_past_the_total_is_left_out_and_smaller_ones_still_go() {
        let dir = tempfile::tempdir().unwrap();
        let listed = files_in(
            dir.path(),
            &[("big", 11), ("a", 10), ("b", 6), ("c", 5), ("d", 1)],
        );
        let (chosen, left_out) = choose_new_files(dir.path(), "", &listed, &SMALL);
        assert_eq!(chosen, ["a", "c"]);
        assert_eq!(left_out, ["big", "b", "d"]);
    }

    #[test]
    fn the_count_limit_keeps_the_task_folder_first() {
        let dir = tempfile::tempdir().unwrap();
        let listed = files_in(
            dir.path(),
            &[("a", 1), ("b", 1), ("sub/c", 1), ("sub/d", 1), ("z", 1)],
        );
        let (chosen, left_out) = choose_new_files(dir.path(), "sub/", &listed, &SMALL);
        assert_eq!(chosen, ["sub/c", "sub/d", "a"]);
        assert_eq!(left_out, ["b", "z"]);
    }

    #[test]
    fn nested_repositories_and_odd_names_are_named_and_gone_files_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let mut listed = files_in(dir.path(), &[("ok", 1)]);
        listed.extend_from_slice(b"nested/\0gone\0bad\xff\0");
        let (chosen, left_out) = choose_new_files(dir.path(), "", &listed, &SMALL);
        assert_eq!(chosen, ["ok"]);
        assert_eq!(left_out, ["nested/", "bad\u{fffd}"]);
    }

    #[test]
    fn files_behind_a_link_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        let outside = dir.path().join("outside");
        std::fs::create_dir(&repo).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("o.txt"), "o").unwrap();
        let link = repo.join("link");
        link_dir(&outside, &link);
        let (chosen, left_out) = choose_new_files(&repo, "", b"link/o.txt\0", &SMALL);
        assert!(chosen.is_empty());
        assert_eq!(left_out, ["link/o.txt"]);
    }

    #[test]
    fn the_warning_names_at_most_five() {
        let names: Vec<String> = (1..=7).map(|n| format!("f{n}")).collect();
        let warning = left_out_warning(&names).unwrap();
        assert!(
            warning.contains("f1, f2, f3, f4, f5, and 2 more ("),
            "{warning}"
        );
        assert!(left_out_warning(&[]).is_none());
    }

    #[test]
    fn the_reason_is_the_error_line_not_a_remark() {
        let stderr = "warning: LF will be replaced by CRLF\nfatal: pathspec did not match";
        assert_eq!(reason_line(stderr), "fatal: pathspec did not match");
        assert_eq!(reason_line("something else"), "something else");
    }

    /// Runs a real git command in `dir` and panics when it fails.
    fn git_in(dir: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .expect("git on PATH");
        assert!(status.success(), "git {args:?} failed");
    }

    #[tokio::test]
    async fn a_repository_with_its_files_elsewhere_is_refused() {
        let data = tempfile::tempdir().unwrap();
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        git_in(a.path(), &["init"]);
        git_in(
            a.path(),
            &["config", "core.worktree", &b.path().display().to_string()],
        );
        let host = HostEnv::from_process();
        let err = locate(&host, data.path(), a.path())
            .await
            .expect_err("a repository with its files elsewhere is refused");
        assert_eq!(err.kind, ErrorKind::Usage);
        assert!(err.message.contains("another folder"), "{}", err.message);
    }

    #[tokio::test]
    async fn a_normal_folder_and_a_subfolder_are_accepted() {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        git_in(root.path(), &["init"]);
        let sub = root.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let host = HostEnv::from_process();
        let at_root = locate(&host, data.path(), root.path()).await.unwrap();
        assert_eq!(at_root.prefix, "");
        let in_sub = locate(&host, data.path(), &sub).await.unwrap();
        assert_eq!(in_sub.prefix, "sub/");
    }

    /// A worktree of a new repository with one commit.
    async fn a_worktree(data: &Path, repo: &Path) -> Worktree {
        git_in(repo, &["init"]);
        git_in(repo, &["config", "core.autocrlf", "false"]);
        std::fs::write(repo.join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(repo.join("changed.txt"), "before\n").unwrap();
        std::fs::write(repo.join("deleted.txt"), "keep\n").unwrap();
        commit_all(repo);
        let host = HostEnv::from_process();
        let located = locate(&host, data, repo).await.unwrap();
        create(located, data, "01JG7Q2M8Z3V5W9K4T6R1B0CDE")
            .await
            .unwrap()
    }

    fn commit_all(dir: &Path) {
        git_in(dir, &["add", "-A"]);
        git_in(
            dir,
            &[
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.com",
                "commit",
                "-q",
                "-m",
                "first",
            ],
        );
    }

    /// What a worker may leave behind, collected the way a run's changes are.
    async fn work_in(wt: &Worktree) {
        let p = &wt.path;
        std::fs::write(p.join("changed.txt"), "after\n").unwrap();
        std::fs::remove_file(p.join("deleted.txt")).unwrap();
        std::fs::write(p.join("new.txt"), "new\n").unwrap();
        std::fs::create_dir(p.join("folder")).unwrap();
        std::fs::write(p.join("folder").join("a.txt"), "a\n").unwrap();
        let nested = p.join("nested");
        std::fs::create_dir(&nested).unwrap();
        git_in(&nested, &["init"]);
        std::fs::write(nested.join("b.txt"), "b\n").unwrap();
        commit_all(&nested);
        std::fs::write(p.join("ignored.txt"), "installed\n").unwrap();
        collect(wt).await.unwrap();
    }

    fn assert_work_is_gone(wt: &Worktree) {
        let p = &wt.path;
        let read = |name: &str| std::fs::read_to_string(p.join(name)).unwrap();
        assert_eq!(read("changed.txt"), "before\n");
        assert_eq!(read("deleted.txt"), "keep\n");
        assert_eq!(read("ignored.txt"), "installed\n");
        assert!(!p.join("new.txt").exists());
        assert!(!p.join("folder").exists());
        assert!(!p.join("nested").exists());
    }

    #[tokio::test]
    async fn reset_to_the_base_commit_keeps_only_ignored_files() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let wt = a_worktree(data.path(), repo.path()).await;
        work_in(&wt).await;
        reset(&wt, &wt.diff_base).await.unwrap();
        assert_work_is_gone(&wt);
        assert!(collect(&wt).await.unwrap().1.is_empty());
        remove(&wt).await;
    }

    /// What `rev` names in the worktree.
    async fn rev(wt: &Worktree, rev: &str) -> String {
        let out = wt
            .git
            .must(&wt.path, &["rev-parse", rev], "read a ref")
            .await
            .unwrap();
        text(&out).trim().to_string()
    }

    #[tokio::test]
    async fn reset_takes_back_a_commit_of_the_worker() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let wt = a_worktree(data.path(), repo.path()).await;
        work_in(&wt).await;
        commit_all(&wt.path);
        assert_ne!(rev(&wt, "HEAD").await, wt.base);
        reset(&wt, &wt.diff_base).await.unwrap();
        assert_eq!(rev(&wt, "HEAD").await, wt.base);
        assert_work_is_gone(&wt);
        assert!(collect(&wt).await.unwrap().1.is_empty());
        remove(&wt).await;
    }

    #[tokio::test]
    async fn reset_leaves_a_branch_the_worker_switched_to() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let wt = a_worktree(data.path(), repo.path()).await;
        git_in(&wt.path, &["switch", "-q", "-c", "other"]);
        work_in(&wt).await;
        commit_all(&wt.path);
        let committed = rev(&wt, "other").await;
        reset(&wt, &wt.diff_base).await.unwrap();
        assert_eq!(rev(&wt, "HEAD").await, wt.base);
        assert_eq!(rev(&wt, "other").await, committed);
        assert_work_is_gone(&wt);
        assert!(collect(&wt).await.unwrap().1.is_empty());
        remove(&wt).await;
    }

    #[tokio::test]
    async fn reset_to_the_setup_tree_keeps_what_setup_made() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let mut wt = a_worktree(data.path(), repo.path()).await;
        std::fs::write(wt.path.join("setup.txt"), "setup\n").unwrap();
        mark_setup(&mut wt).await.unwrap();
        work_in(&wt).await;
        std::fs::remove_file(wt.path.join("setup.txt")).unwrap();
        reset(&wt, &wt.diff_base).await.unwrap();
        assert_work_is_gone(&wt);
        assert_eq!(
            std::fs::read_to_string(wt.path.join("setup.txt")).unwrap(),
            "setup\n"
        );
        assert!(collect(&wt).await.unwrap().1.is_empty());
        remove(&wt).await;
    }

    /// A repository with one commit and two new files.
    fn repo_with_new_files() -> tempfile::TempDir {
        let repo = tempfile::tempdir().unwrap();
        git_in(repo.path(), &["init"]);
        git_in(repo.path(), &["config", "core.autocrlf", "false"]);
        std::fs::write(repo.path().join("a.txt"), "a\n").unwrap();
        commit_all(repo.path());
        std::fs::write(repo.path().join("locked.txt"), "locked\n").unwrap();
        std::fs::write(repo.path().join("open.txt"), "open\n").unwrap();
        repo
    }

    const TASK_ID: &str = "01JG7Q2M8Z3V5W9K4T6R1B0CDE";

    async fn copy_of(repo: &Path, data: &Path) -> Worktree {
        let host = HostEnv::from_process();
        let located = locate(&host, data, repo).await.unwrap();
        create(located, data, TASK_ID).await.unwrap()
    }

    fn assert_named_and_the_rest_copied(wt: &Worktree) {
        let warning = wt.left_out.as_deref().expect("a warning");
        assert!(warning.contains("locked.txt"), "{warning}");
        assert!(!warning.contains("open.txt"), "{warning}");
        assert!(wt.path.join("open.txt").exists());
        assert!(!wt.path.join("locked.txt").exists());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_file_git_cannot_read_is_named_and_the_others_are_copied() {
        use std::os::windows::fs::OpenOptionsExt;

        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_new_files();
        // No sharing: nobody else can read the file while this handle is open.
        let _held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(repo.path().join("locked.txt"))
            .unwrap();
        let wt = copy_of(repo.path(), data.path()).await;
        assert_named_and_the_rest_copied(&wt);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_file_git_cannot_read_is_named_and_the_others_are_copied() {
        use std::os::unix::fs::PermissionsExt;

        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_new_files();
        let locked = repo.path().join("locked.txt");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it all the same, so there is nothing to test then.
        if std::fs::File::open(&locked).is_ok() {
            return;
        }
        let wt = copy_of(repo.path(), data.path()).await;
        assert_named_and_the_rest_copied(&wt);
    }

    #[tokio::test]
    async fn a_file_that_was_only_saved_again_does_not_stop_the_copy() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        git_in(repo.path(), &["init"]);
        git_in(repo.path(), &["config", "core.autocrlf", "false"]);
        let file = repo.path().join("same.txt");
        std::fs::write(&file, "same\n").unwrap();
        commit_all(repo.path());
        std::fs::write(&file, "same\n").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        let open = std::fs::File::options().write(true).open(&file).unwrap();
        open.set_modified(later).unwrap();
        drop(open);
        let wt = copy_of(repo.path(), data.path()).await;
        assert_eq!(
            std::fs::read_to_string(wt.path.join("same.txt")).unwrap(),
            "same\n"
        );
    }

    #[tokio::test]
    async fn a_failed_copy_keeps_the_old_base_and_says_why() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_new_files();
        let host = HostEnv::from_process();
        let git = Git::find(&host, repo.path(), data.path()).unwrap();
        let missing = "1234567890123456789012345678901234567890".to_string();
        let (base, warning) =
            add_new_files(&git, repo.path(), "", data.path(), TASK_ID, missing.clone()).await;
        assert_eq!(base, missing);
        let warning = warning.expect("a warning");
        assert!(
            warning.starts_with("new files could not be copied: "),
            "{warning}"
        );
    }

    /// A repository with an uncommitted tracked edit whose clean filter records that it
    /// started and stalls while holding git's index lock.
    fn dirty_filtered_repo(root: &Path, pause: &str) -> (PathBuf, PathBuf) {
        let repo = root.join("repo");
        let data = root.join("data");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        git_in(&repo, &["init"]);
        git_in(&repo, &["config", "core.autocrlf", "false"]);
        std::fs::write(repo.join("slow.txt"), "before\n").unwrap();
        commit_all(&repo);
        std::fs::write(
            repo.join(".git").join("info").join("attributes"),
            "slow.txt filter=slow\n",
        )
        .unwrap();
        let filter = format!("printf started > .git/filter-started; sleep {pause}; cat");
        git_in(&repo, &["config", "filter.slow.clean", &filter]);
        std::fs::write(repo.join("slow.txt"), "after\n").unwrap();
        (repo, data)
    }

    #[tokio::test]
    async fn parallel_tasks_take_snapshots_one_after_another() {
        let root = tempfile::tempdir().unwrap();
        let (repo, data) = dirty_filtered_repo(root.path(), "0.5");
        let host = HostEnv::from_process();
        let located = locate(&host, &data, &repo).await.unwrap();
        let first = tokio::spawn({
            let located = located.clone();
            let data = data.clone();
            async move { create_until(located, &data, TASK_ID, std::future::pending()).await }
        });
        let started = repo.join(".git").join("filter-started");
        for _ in 0..100 {
            if started.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(
            started.exists(),
            "the first snapshot did not reach the slow filter"
        );
        let second = create_until(
            located,
            &data,
            "01JG7Q2M8Z3V5W9K4T6R1B0CD1",
            std::future::pending(),
        )
        .await;
        let first = first.await.unwrap().expect("the first snapshot finishes");
        assert_eq!(
            std::fs::read_to_string(first.path.join("slow.txt")).unwrap(),
            "after\n"
        );
        remove(&first).await;
        let second = second.expect("a parallel snapshot waits instead of colliding");
        assert_eq!(
            std::fs::read_to_string(second.path.join("slow.txt")).unwrap(),
            "after\n"
        );
        remove(&second).await;
    }

    const CROSS_PROCESS_TEST: &str =
        "worktree::tests::parallel_processes_take_snapshots_one_after_another";

    #[tokio::test]
    async fn parallel_processes_take_snapshots_one_after_another() {
        if let Some(root) = std::env::var_os("MANDOR_SNAPSHOT_CHILD_ROOT") {
            let root = PathBuf::from(root);
            // A different data folder, like a CLI with MANDOR_DATA_DIR set: the lock
            // file must still be the one the app uses.
            let (repo, data) = (root.join("repo"), root.join("child-data"));
            std::fs::create_dir_all(&data).unwrap();
            let host = HostEnv::from_process();
            let located = locate(&host, &data, &repo).await.unwrap();
            let wt = create_until(
                located,
                &data,
                "01JG7Q2M8Z3V5W9K4T6R1B0CD1",
                std::future::pending(),
            )
            .await
            .expect("the child process takes its snapshot");
            assert_eq!(
                std::fs::read_to_string(wt.path.join("slow.txt")).unwrap(),
                "after\n"
            );
            remove(&wt).await;
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let (repo, data) = dirty_filtered_repo(root.path(), "1");
        let exe = std::env::current_exe().unwrap();
        let child = std::process::Command::new(exe)
            .args(["--exact", CROSS_PROCESS_TEST, "--nocapture"])
            .env("MANDOR_SNAPSHOT_CHILD_ROOT", root.path())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // Wait until the child holds the snapshot lock inside the slow filter.
        let started = repo.join(".git").join("filter-started");
        let mut reached = false;
        for _ in 0..200 {
            if started.exists() {
                reached = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(reached, "the child snapshot did not reach the slow filter");
        let host = HostEnv::from_process();
        let located = locate(&host, &data, &repo).await.unwrap();
        let parent = create_until(located, &data, TASK_ID, std::future::pending()).await;
        let output = tokio::task::spawn_blocking(move || child.wait_with_output())
            .await
            .unwrap()
            .unwrap();
        assert!(
            output.status.success(),
            "child failed: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let parent = parent.expect("the parent waits for the child's snapshot");
        assert_eq!(
            std::fs::read_to_string(parent.path.join("slow.txt")).unwrap(),
            "after\n"
        );
        remove(&parent).await;
    }

    #[tokio::test]
    async fn crashed_worktrees_are_pruned_and_live_or_active_ones_stay() {
        let data = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        let first = a_worktree(data.path(), repo.path()).await;
        let second_id = "01JG7Q2M8Z3V5W9K4T6R1B0CD1";
        let host = HostEnv::from_process();
        let located = locate(&host, data.path(), repo.path()).await.unwrap();
        let second = create(located, data.path(), second_id).await.unwrap();
        // First looks like it belonged to a crashed process; second to a live one.
        std::fs::write(owner_file(&first.path), u32::MAX.to_string()).unwrap();
        let stale = data
            .path()
            .join(WORKTREES_DIR)
            .join(format!("{}.paths", short_id("01JG7Q2M8Z3V5W9K4T6R1B0C02")));
        std::fs::write(&stale, b"left").unwrap();
        assert_eq!(prune_orphans(&host, data.path(), &HashSet::new()), 1);
        assert!(!first.path.exists());
        assert!(!owner_file(&first.path).exists());
        assert!(!stale.exists());
        assert!(second.path.exists(), "a live owner keeps its worktree");
        // A dead owner still keeps a worktree whose task is active.
        std::fs::write(owner_file(&second.path), u32::MAX.to_string()).unwrap();
        let active: HashSet<String> = [second_id.to_string()].into_iter().collect();
        assert_eq!(prune_orphans(&host, data.path(), &active), 0);
        assert!(second.path.exists());
        remove(&second).await;
        let common = repo.path().join(".git").join("worktrees");
        let left = std::fs::read_dir(common).map(|d| d.count()).unwrap_or(0);
        assert_eq!(left, 0, "git's worktree records are pruned too");
    }

    /// Makes `link` a link to the folder `target`.
    fn link_dir(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        // A junction needs no special rights, unlike a symlink.
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .status()
                .unwrap()
                .success()
        );
    }

    /// A repository with a manifest and a lock file at the root, `node_modules` ignored.
    fn repo_with_packages() -> tempfile::TempDir {
        let repo = tempfile::tempdir().unwrap();
        git_in(repo.path(), &["init"]);
        git_in(repo.path(), &["config", "core.autocrlf", "false"]);
        std::fs::write(repo.path().join(".gitignore"), "node_modules/\n").unwrap();
        std::fs::write(repo.path().join("package.json"), "{}\n").unwrap();
        std::fs::write(repo.path().join("package-lock.json"), "1\n").unwrap();
        commit_all(repo.path());
        repo
    }

    /// Copy number `n` of `repo`, for a task in its folder `sub`.
    async fn copy_in(repo: &Path, data: &Path, sub: &str, n: u32) -> Worktree {
        let host = HostEnv::from_process();
        let located = locate(&host, data, &repo.join(sub)).await.unwrap();
        create(located, data, &format!("01JG7Q2M8Z3V5W9K4T6R1B{n:04}"))
            .await
            .unwrap()
    }

    fn install(wt: &Worktree, folder: &str) {
        let package = wt.path.join(folder).join("node_modules").join("x");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("index.js"), "x\n").unwrap();
    }

    fn installed(wt: &Worktree, folder: &str) -> bool {
        let index = wt.path.join(folder).join("node_modules/x/index.js");
        index.is_file()
    }

    fn kept(data: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(data.join(WORKTREES_DIR))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| {
                let name = p.file_name().unwrap().to_string_lossy();
                name.starts_with(KEEP_PREFIX)
            })
            .collect()
    }

    #[tokio::test]
    async fn kept_packages_are_in_the_next_copy_and_are_not_a_change() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_packages();
        let first = copy_in(repo.path(), data.path(), "", 1).await;
        install(&first, "");
        keep_packages(&first).await;
        assert!(!first.path.join("node_modules").exists());
        remove(&first).await;
        assert_eq!(kept(data.path()).len(), 1);

        let second = copy_in(repo.path(), data.path(), "", 2).await;
        take_packages(&second).await;
        assert!(installed(&second, ""));
        assert!(!first.path.exists());
        assert!(kept(data.path()).is_empty());
        assert!(collect(&second).await.unwrap().1.is_empty());
        remove(&second).await;
    }

    #[tokio::test]
    async fn other_package_files_or_another_folder_take_nothing() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_packages();
        let sub = repo.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        for name in ["package.json", "package-lock.json"] {
            std::fs::copy(repo.path().join(name), sub.join(name)).unwrap();
        }
        commit_all(repo.path());
        let first = copy_in(repo.path(), data.path(), "", 1).await;
        install(&first, "");
        keep_packages(&first).await;
        remove(&first).await;

        // The same files in another folder.
        let second = copy_in(repo.path(), data.path(), "sub", 2).await;
        std::fs::remove_file(second.path.join("package-lock.json")).unwrap();
        take_packages(&second).await;
        assert!(!installed(&second, "sub") && !installed(&second, ""));
        std::fs::write(second.path.join("package-lock.json"), "2\n").unwrap();
        take_packages(&second).await;
        assert!(!installed(&second, ""), "another lock file");
        assert_eq!(kept(data.path()).len(), 1);
        std::fs::write(second.path.join("package-lock.json"), "1\n").unwrap();
        take_packages(&second).await;
        assert!(installed(&second, "") && !installed(&second, "sub"));
        remove(&second).await;
    }

    #[tokio::test]
    async fn packages_git_does_not_ignore_are_not_kept_or_taken() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_packages();
        let first = copy_in(repo.path(), data.path(), "", 1).await;
        install(&first, "");
        std::fs::write(first.path.join(".gitignore"), "").unwrap();
        keep_packages(&first).await;
        assert!(installed(&first, "") && kept(data.path()).is_empty());
        std::fs::write(first.path.join(".gitignore"), "node_modules/\n").unwrap();
        keep_packages(&first).await;
        assert_eq!(kept(data.path()).len(), 1);
        remove(&first).await;

        let second = copy_in(repo.path(), data.path(), "", 2).await;
        std::fs::write(second.path.join(".gitignore"), "").unwrap();
        take_packages(&second).await;
        assert!(!installed(&second, ""));
        assert_eq!(kept(data.path()).len(), 1);
        remove(&second).await;
    }

    #[tokio::test]
    async fn packages_with_a_link_are_not_kept() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_packages();
        let outside = tempfile::tempdir().unwrap();
        for (n, at) in [(1, vec!["linked"]), (2, vec!["@scope", "linked"])] {
            let wt = copy_in(repo.path(), data.path(), "", n).await;
            install(&wt, "");
            // Part by part: `mklink` reads a `/` as the start of a switch.
            let mut link = wt.path.join("node_modules");
            link.extend(&at);
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            link_dir(outside.path(), &link);
            keep_packages(&wt).await;
            assert!(installed(&wt, ""), "{at:?}");
            assert!(kept(data.path()).is_empty(), "{at:?}");
            // Only the link goes, not what it leads to.
            #[cfg(windows)]
            std::fs::remove_dir(&link).unwrap();
            #[cfg(unix)]
            std::fs::remove_file(&link).unwrap();
            remove(&wt).await;
        }
        assert!(outside.path().is_dir());
    }

    #[tokio::test]
    async fn one_copy_gets_the_packages_and_the_first_kept_stay() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_packages();
        let first = copy_in(repo.path(), data.path(), "", 1).await;
        let second = copy_in(repo.path(), data.path(), "", 2).await;
        install(&first, "");
        install(&second, "");
        std::fs::write(second.path.join("node_modules/x/later"), "").unwrap();
        keep_packages(&first).await;
        keep_packages(&second).await;
        assert!(installed(&second, ""), "the other one stays");
        remove(&first).await;
        remove(&second).await;

        let third = copy_in(repo.path(), data.path(), "", 3).await;
        let fourth = copy_in(repo.path(), data.path(), "", 4).await;
        take_packages(&third).await;
        take_packages(&fourth).await;
        assert!(installed(&third, "") && !installed(&fourth, ""));
        assert!(!third.path.join("node_modules/x/later").exists());
        remove(&third).await;
        remove(&fourth).await;
    }

    #[test]
    fn the_three_newest_kept_packages_stay() {
        let data = tempfile::tempdir().unwrap();
        let wt = data.path().join(WORKTREES_DIR);
        let dirs: Vec<PathBuf> = (1..=4).map(|n| wt.join(format!("keep-{n}"))).collect();
        for dir in &dirs {
            std::fs::create_dir_all(dir.join("node_modules")).unwrap();
            // Longer than the steps of the file system's clock.
            std::thread::sleep(Duration::from_millis(50));
        }
        let host = HostEnv::from_process();
        assert_eq!(prune_orphans(&host, data.path(), &HashSet::new()), 0);
        let left: Vec<bool> = dirs.iter().map(|d| d.exists()).collect();
        assert_eq!(left, [false, true, true, true]);
    }

    #[tokio::test]
    async fn a_cancel_ends_the_copy_of_new_files_and_leaves_no_temporary_file() {
        let data = tempfile::tempdir().unwrap();
        let repo = repo_with_new_files();
        // A filter that takes long keeps `git add` busy until the cancel comes.
        git_in(repo.path(), &["config", "filter.slow.clean", "sleep 5"]);
        std::fs::write(
            repo.path().join(".git").join("info").join("attributes"),
            "open.txt filter=slow\n",
        )
        .unwrap();
        let host = HostEnv::from_process();
        let located = locate(&host, data.path(), repo.path()).await.unwrap();
        let dir = data.path().join(WORKTREES_DIR);
        let paths = dir.join(format!("{}.paths", short_id(TASK_ID)));
        let started = std::time::Instant::now();
        let cancel = async {
            while !paths.exists() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            // Long enough for `git add` to have started the filter.
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        };
        let err = create_until(located, data.path(), TASK_ID, cancel)
            .await
            .expect_err("cancelled");
        assert_eq!(err.kind, ErrorKind::Cancelled);
        assert_eq!(err.message, "cancelled while your new files were copied");
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
