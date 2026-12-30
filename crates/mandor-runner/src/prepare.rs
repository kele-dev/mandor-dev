//! What a folder still needs before a task can write in it, and the first commit that gives
//! it that. Tasks that write need git with at least one commit (see [`crate::worktree`]).
//!
//! Nothing here runs by itself: the window says what will be made, and the user presses the
//! button. Hooks, signing and the user's git configuration stay out of it, and nothing is sent
//! anywhere.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mandor_adapters::HostEnv;
use mandor_core::{ErrorKind, MandorError, tr};
use serde::Serialize;

use crate::worktree::{self, Git, Limits, Located, TempFiles, choose_new_files, git_step, text};
use crate::{Runner, new_task_id};

/// A first commit holds the whole project, so it takes more than a task's new files. A folder
/// with more is a home or download folder rather than a project.
const FIRST_LIMITS: Limits = Limits {
    file_bytes: 50 * 1024 * 1024,
    files: 20_000,
    total_bytes: 500 * 1024 * 1024,
};

/// Folders with installed packages or build results, which every tool can make again.
const MADE_FOLDERS: [&str; 4] = ["node_modules", ".venv", "venv", "__pycache__"];

/// The person a commit names when git knows none on this computer.
const NOBODY: (&str, &str) = ("Mandor", "mandor@localhost");

/// Whether a task can write in a folder, and what is missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GitState {
    Ready {
        /// What the next commit goes to; `None` while git stands on no branch.
        branch: Option<String>,
    },
    /// The folder was moved, renamed or removed, or its drive is not there.
    Gone,
    /// Git is not installed.
    NoGit,
    /// The folder is in no repository.
    NoRepo,
    /// It is in a repository without any commit.
    NoCommit,
    /// It belongs to another account of this computer, so git does not touch it before the
    /// user says that the folder can be trusted.
    NotTrusted,
    /// The branch has no commit, while others of the repository do.
    EmptyBranch { branch: String },
    /// Something that a first commit does not solve.
    Other { why: String },
}

/// What [`Runner::prepare_git`] made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FirstCommit {
    pub files: usize,
    /// Secrets, links, too large files and folders that are repositories themselves.
    pub left_out: Vec<String>,
    /// There was no `.gitignore`, and one was made for what should never go into git.
    pub ignore_file: bool,
}

/// What was made so far. All of it goes away again when a later step fails.
#[derive(Default)]
struct Made(Vec<PathBuf>);

impl Drop for Made {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = if path.is_dir() {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            };
        }
    }
}

fn failed(why: impl std::fmt::Display) -> MandorError {
    MandorError::new(
        ErrorKind::Io,
        tr!(
            "git could not be set up here ({why}); nothing was changed",
            "Git tidak bisa disiapkan di sini ({why}). Tidak ada yang berubah"
        ),
    )
}

impl Runner {
    /// Whether a task can write in `cwd`.
    pub async fn git_state(&self, cwd: &Path) -> GitState {
        let Some(data) = self.data_dir() else {
            return GitState::Ready { branch: None };
        };
        state(self.host(), data, cwd).await.0
    }

    /// Makes `cwd` ready for tasks that write: a repository when it is in none, and a first
    /// commit of what is in the folder now.
    pub async fn prepare_git(&self, cwd: &Path) -> Result<FirstCommit, MandorError> {
        let data = self
            .data_dir()
            .ok_or_else(|| failed("Mandor has no data folder"))?;
        prepare(self.host(), data, cwd).await
    }

    /// Puts the repository of `cwd` on git's own list of folders that this user trusts, for a
    /// folder that belongs to another account. Only on the user's press.
    pub async fn trust_git(&self, cwd: &Path) -> Result<(), MandorError> {
        let data = self
            .data_dir()
            .ok_or_else(|| failed("Mandor has no data folder"))?;
        trust(self.host(), data, cwd).await
    }
}

async fn trust(host: &HostEnv, data: &Path, cwd: &Path) -> Result<(), MandorError> {
    let git = Git::find(host, cwd, data)?;
    let out = git.top(cwd).await?;
    let Some(folder) = distrusted(&out.stderr).filter(|_| !out.ok) else {
        return Ok(());
    };
    let args = ["config", "--global", "--add", "safe.directory", &folder];
    let set = git.run(cwd, &args).await?;
    if set.ok {
        Ok(())
    } else {
        Err(failed(set.stderr))
    }
}

/// The folder that git does not trust, written as git wants it back. Git ends its explanation
/// with the command that adds it: `git config --global --add safe.directory <folder>`.
fn distrusted(said: &str) -> Option<String> {
    if !worktree::is_distrust(said) {
        return None;
    }
    let (_, folder) = said.rsplit_once("--add safe.directory ")?;
    let folder = folder.lines().next()?.trim();
    // Quoted for a shell when it holds a space or the like.
    let plain = folder
        .strip_prefix('\'')
        .and_then(|f| f.strip_suffix('\''))
        .map(|f| f.replace("'\\''", "'").replace("'\\!'", "!"));
    // `*` would trust every folder there is.
    Some(plain.unwrap_or_else(|| folder.into())).filter(|f| !f.is_empty() && f != "*")
}

/// The state, and the repository when there is one.
async fn state(host: &HostEnv, data: &Path, cwd: &Path) -> (GitState, Option<Located>) {
    // Before git: a program cannot even start in a folder that is not there.
    if !cwd.is_dir() {
        return (GitState::Gone, None);
    }
    let other = |why: String| (GitState::Other { why }, None);
    let git = match Git::find(host, cwd, data) {
        Ok(git) => git,
        Err(_) => return (GitState::NoGit, None),
    };
    match git.top(cwd).await {
        Err(e) => return other(e.message),
        // Git names the parents only when it found nothing in any of them: not for a broken
        // repository, and not for one that belongs to someone else.
        Ok(out) if !out.ok && out.stderr.contains("not a git repository (or any") => {
            return (GitState::NoRepo, None);
        }
        Ok(out) if !out.ok && distrusted(&out.stderr).is_some() => {
            return (GitState::NotTrusted, None);
        }
        Ok(out) if !out.ok => return other(out.stderr.lines().next().unwrap_or("").to_string()),
        Ok(_) => {}
    }
    let found = match worktree::locate(host, data, cwd).await {
        Ok(found) => found,
        Err(e) => return other(e.message),
    };
    let ok = async |args: &[&str]| found.git.run(&found.repo_root, args).await;
    let head = async || {
        let out = ok(&["symbolic-ref", "-q", "--short", "HEAD"]).await;
        out.map_or(String::new(), |out| text(&out.stdout).trim().to_string())
    };
    match ok(&["rev-parse", "--verify", "-q", "HEAD^{commit}"]).await {
        Ok(out) if out.ok => {
            let branch = Some(head().await).filter(|b| !b.is_empty());
            return (GitState::Ready { branch }, Some(found));
        }
        Ok(_) => {}
        Err(e) => return other(e.message),
    }
    // A branch without commits in a repository that has some is the user's own doing.
    match ok(&["rev-list", "-n", "1", "--all"]).await {
        Ok(out) if out.ok && out.stdout.is_empty() => (GitState::NoCommit, Some(found)),
        _ => {
            let branch = head().await;
            (GitState::EmptyBranch { branch }, None)
        }
    }
}

async fn prepare(host: &HostEnv, data: &Path, cwd: &Path) -> Result<FirstCommit, MandorError> {
    let lock = worktree::snapshot_lock(cwd);
    let _one = lock.lock().await;
    let mut made = Made::default();
    let found = match state(host, data, cwd).await {
        (GitState::Ready { .. }, _) => return Ok(FirstCommit::default()),
        (GitState::Gone, _) => {
            return Err(failed(tr(
                "the folder is no longer there",
                "foldernya tidak ada lagi di tempatnya",
            )));
        }
        (GitState::NoGit, _) => {
            return Err(MandorError::new(
                ErrorKind::CliNotFound,
                tr("Git is not installed", "Git belum terpasang"),
            ));
        }
        (GitState::NotTrusted, _) => return Err(worktree::distrust_error(cwd)),
        (GitState::EmptyBranch { .. }, _) => {
            return Err(failed(tr(
                "the current branch has no commit",
                "branch yang sedang dipakai belum punya commit",
            )));
        }
        (GitState::Other { why }, _) => return Err(failed(why)),
        (GitState::NoCommit, Some(found)) => found,
        (GitState::NoRepo | GitState::NoCommit, _) => {
            if not_a_project(host, cwd) {
                return Err(MandorError::new(
                    ErrorKind::Usage,
                    tr(
                        "this is a whole drive or your home folder; open the folder of the project instead",
                        "ini seluruh drive atau folder utama akunmu; buka folder proyeknya saja",
                    ),
                ));
            }
            init(host, data, cwd, &mut made).await?;
            worktree::locate(host, data, cwd)
                .await
                .map_err(|e| failed(e.message))?
        }
    };
    let out = first_commit(data, &found, cwd, &mut made)
        .await
        .map_err(failed)?;
    made.0.clear();
    Ok(out)
}

/// Whether `cwd` is a drive, or the home folder or one above it.
fn not_a_project(host: &HostEnv, cwd: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let cwd = real(cwd);
    cwd.parent().is_none()
        || ["USERPROFILE", "HOME"]
            .iter()
            .filter_map(|name| host.non_empty(name))
            .any(|home| real(Path::new(home)).starts_with(&cwd))
}

async fn init(host: &HostEnv, data: &Path, cwd: &Path, made: &mut Made) -> Result<(), MandorError> {
    let git = Git::find(host, cwd, data)?;
    let folder = cwd.join(".git");
    // `state` has looked, so this is a leftover that git does not take for a repository.
    if std::fs::symlink_metadata(&folder).is_ok() {
        return Err(failed(tr(
            "there is a .git that git cannot read",
            "ada .git yang tidak bisa dibaca Git",
        )));
    }
    // Without a choice of the user's own, git still says "master" and explains it at length.
    let chosen = git.run(cwd, &["config", "init.defaultBranch"]).await?;
    let init: &[&str] = if chosen.ok {
        &["init", "-q"]
    } else {
        &["init", "-q", "-b", "main"]
    };
    made.0.push(folder);
    let out = git.run(cwd, init).await?;
    if out.ok {
        Ok(())
    } else {
        Err(failed(out.stderr))
    }
}

/// Commits what is under the folder now. The user's own index gets the same files; what was
/// staged before stays staged when it is not part of the commit.
async fn first_commit(
    data: &Path,
    found: &Located,
    cwd: &Path,
    made: &mut Made,
) -> Result<FirstCommit, String> {
    let Located {
        git,
        repo_root,
        prefix,
    } = found;
    let mut skip: Vec<String> = MADE_FOLDERS.iter().map(|f| format!("{f}/")).collect();
    if cwd.join("Cargo.toml").exists() {
        skip.push("target/".into());
    }
    let list = async |more: &[&str]| {
        let mut args = vec!["ls-files", "--others", "-z"];
        args.extend(skip.iter().flat_map(|s| ["-x", s.as_str()]));
        args.extend(more);
        args.extend(["--", if prefix.is_empty() { "." } else { prefix }]);
        git_step(git, repo_root, &args, &[]).await
    };
    let new = list(&["--cached", "--exclude-standard"]).await?;
    if new.iter().filter(|b| **b == 0).count() > FIRST_LIMITS.files {
        return Err(tr!(
            "there are more than {} files here, so this is probably not the folder of one project",
            "ada lebih dari {} file di sini, jadi mungkin ini bukan folder satu proyek",
            FIRST_LIMITS.files
        ));
    }
    let (mut chosen, mut left_out) = choose_new_files(repo_root, prefix, &new, &FIRST_LIMITS);
    // Git lists a conflicted file more than once.
    chosen.sort();
    chosen.dedup();

    let has_ignore = |dir: &Path| std::fs::symlink_metadata(dir.join(".gitignore")).is_ok();
    let mut ignore_file = false;
    if !has_ignore(cwd) && !has_ignore(repo_root) {
        // Every file: `--directory` would name a parent that holds nothing else.
        let made_by_tools = list(&["--ignored"]).await?;
        let lines = ignore_lines(prefix, &skip, &made_by_tools, &left_out);
        if !lines.is_empty() {
            let path = cwd.join(".gitignore");
            // Never over a file that came in this moment.
            let mut file = std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
            made.0.push(path);
            std::io::Write::write_all(&mut file, lines.as_bytes()).map_err(|e| e.to_string())?;
            chosen.push(format!("{prefix}.gitignore"));
            ignore_file = true;
        }
    }

    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let temp = TempFiles::new(data, &new_task_id(SystemTime::now()))?;
    let index = [("GIT_INDEX_FILE", temp.index.clone().into_os_string())];
    git_step(git, repo_root, &["read-tree", "--empty"], &index).await?;
    if !chosen.is_empty() {
        temp.write_paths(&chosen)?;
        let unread = worktree::stage(git, repo_root, &temp.paths, &chosen, &index)
            .await
            .map_err(|e| e.reason)?;
        worktree::stage(git, repo_root, &temp.paths, &chosen, &[])
            .await
            .map_err(|e| e.reason)?;
        chosen.retain(|p| !unread.contains(p));
        left_out.extend(unread);
    }
    let tree = text(&git_step(git, repo_root, &["write-tree"], &index).await?);
    let who = identity(git, repo_root).await?;
    let message = tr("First commit", "Commit pertama");
    let commit = git_step(
        git,
        repo_root,
        &["commit-tree", tree.trim(), "-m", message],
        &who,
    )
    .await?;
    // The empty old value refuses to replace a commit that came in meanwhile.
    git_step(
        git,
        repo_root,
        &[
            "update-ref",
            "-m",
            message,
            "HEAD",
            text(&commit).trim(),
            "",
        ],
        &who,
    )
    .await?;
    Ok(FirstCommit {
        files: chosen.len(),
        left_out,
        ignore_file,
    })
}

/// The lines of a new `.gitignore`: the folders that tools made, and the files that look like
/// secrets, each by its own path. Empty when there is nothing to keep out.
fn ignore_lines(prefix: &str, skip: &[String], made: &[u8], left_out: &[String]) -> String {
    let mut names = BTreeSet::new();
    for path in made.split(|b| *b == 0) {
        let path = text(path);
        let first = path
            .split_inclusive('/')
            .find(|part| skip.iter().any(|s| s == part));
        if let Some(name) = first {
            names.insert(format!("{name}\n"));
        }
    }
    let secrets = left_out.iter().filter(|p| worktree::looks_secret(p));
    let paths = secrets.filter_map(|p| p.strip_prefix(prefix)).map(|p| {
        let mut line = String::from("/");
        for c in p.chars() {
            if matches!(c, '\\' | '*' | '?' | '[' | ' ') {
                line.push('\\');
            }
            line.push(c);
        }
        line + "\n"
    });
    names.into_iter().chain(paths).collect()
}

/// Whether [`identity`] had to name Mandor.
pub(crate) fn is_nobody(who: &[(&'static str, OsString); 4]) -> bool {
    who[1].1 == NOBODY.1
}

/// The name and address for a commit, as variables for git: the user's own, or Mandor's when
/// git knows none. Git's configuration is not changed.
pub(crate) async fn identity(
    git: &Git,
    repo_root: &Path,
) -> Result<[(&'static str, OsString); 4], String> {
    let get = async |key: &str| {
        let out = git.run(repo_root, &["config", key]).await;
        out.ok()
            .filter(|o| o.ok)
            .map(|o| text(&o.stdout).trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let (name, email) = match (get("user.name").await, get("user.email").await) {
        (Some(name), Some(email)) => (name, email),
        _ => (NOBODY.0.into(), NOBODY.1.into()),
    };
    Ok([
        ("GIT_AUTHOR_NAME", name.clone().into()),
        ("GIT_AUTHOR_EMAIL", email.clone().into()),
        ("GIT_COMMITTER_NAME", name.into()),
        ("GIT_COMMITTER_EMAIL", email.into()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        text(&out.stdout)
    }

    struct Folder {
        data: tempfile::TempDir,
        dir: tempfile::TempDir,
        host: HostEnv,
    }

    impl Folder {
        fn new(files: &[(&str, &str)]) -> Self {
            let f = Self {
                data: tempfile::tempdir().unwrap(),
                dir: tempfile::tempdir().unwrap(),
                host: HostEnv::from_process(),
            };
            for (path, words) in files {
                f.write(path, words);
            }
            f
        }
        fn path(&self) -> &Path {
            self.dir.path()
        }
        fn write(&self, path: &str, words: &str) {
            let path = self.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, words).unwrap();
        }
        async fn state(&self, cwd: &Path) -> GitState {
            state(&self.host, self.data.path(), cwd).await.0
        }
        async fn prepare(&self, cwd: &Path) -> Result<FirstCommit, MandorError> {
            prepare(&self.host, self.data.path(), cwd).await
        }
        fn committed(&self) -> Vec<String> {
            let out = git(self.path(), &["ls-tree", "-r", "--name-only", "HEAD"]);
            out.lines().map(str::to_string).collect()
        }
    }

    #[tokio::test]
    async fn a_plain_folder_gets_a_repository_with_everything_but_secrets_and_packages() {
        let f = Folder::new(&[
            ("src/a.ts", "a\n"),
            (".env", "KEY=1\n"),
            (".env.example", "KEY=\n"),
            ("deploy/server [1].key", "k\n"),
            ("node_modules/x/index.js", "x\n"),
            ("web/node_modules/y/index.js", "y\n"),
        ]);
        assert_eq!(f.state(f.path()).await, GitState::NoRepo);
        let out = f.prepare(f.path()).await.unwrap();
        assert_eq!(out.files, 3);
        assert_eq!(out.left_out, [".env", "deploy/server [1].key"]);
        assert!(out.ignore_file);
        assert_eq!(
            std::fs::read_to_string(f.path().join(".gitignore")).unwrap(),
            "node_modules/\n/.env\n/deploy/server\\ \\[1].key\n"
        );
        assert_eq!(f.committed(), [".env.example", ".gitignore", "src/a.ts"]);
        // Nothing is left to say: the index agrees, and the secrets are ignored.
        assert_eq!(git(f.path(), &["status", "--porcelain"]), "");
        assert!(matches!(f.state(f.path()).await, GitState::Ready { .. }));
        assert_eq!(std::fs::read_dir(f.data.path()).unwrap().count(), 0);
        // A second press changes nothing.
        assert_eq!(f.prepare(f.path()).await.unwrap(), FirstCommit::default());
        assert_eq!(git(f.path(), &["rev-list", "--count", "HEAD"]).trim(), "1");
    }

    #[tokio::test]
    async fn an_own_gitignore_stays_and_an_empty_folder_works() {
        let f = Folder::new(&[(".gitignore", "*.log\n"), ("b.log", "b\n"), (".env", "K\n")]);
        let out = f.prepare(f.path()).await.unwrap();
        assert!(!out.ignore_file);
        assert_eq!(f.committed(), [".gitignore"]);
        assert_eq!(
            std::fs::read_to_string(f.path().join(".gitignore")).unwrap(),
            "*.log\n"
        );

        let empty = Folder::new(&[]);
        assert_eq!(empty.prepare(empty.path()).await.unwrap().files, 0);
        assert!(matches!(
            empty.state(empty.path()).await,
            GitState::Ready { .. }
        ));
    }

    #[tokio::test]
    async fn a_repository_without_a_commit_keeps_what_is_staged_and_what_is_beside_the_folder() {
        let f = Folder::new(&[
            ("app/a.txt", "a\n"),
            ("app/.env", "K\n"),
            ("other.txt", "o\n"),
        ]);
        git(f.path(), &["init", "-q"]);
        git(f.path(), &["add", "-f", "app/.env", "other.txt"]);
        let app = f.path().join("app");
        assert_eq!(f.state(&app).await, GitState::NoCommit);
        let out = f.prepare(&app).await.unwrap();
        assert_eq!(out.left_out, ["app/.env"]);
        assert_eq!(f.committed(), ["app/.gitignore", "app/a.txt"]);
        assert_eq!(
            git(f.path(), &["status", "--porcelain"]),
            "A  app/.env\nA  other.txt\n"
        );
    }

    #[tokio::test]
    async fn a_folder_inside_another_repository_gets_none_of_its_own() {
        let f = Folder::new(&[("a.txt", "a\n"), ("sub/b.txt", "b\n")]);
        git(f.path(), &["init", "-q"]);
        git(f.path(), &["add", "a.txt"]);
        git(f.path(), &["commit", "-q", "-m", "one"]);
        let sub = f.path().join("sub");
        assert!(matches!(f.state(&sub).await, GitState::Ready { .. }));
        f.prepare(&sub).await.unwrap();
        assert!(!sub.join(".git").exists());
        assert_eq!(f.committed(), ["a.txt"]);

        // An empty branch beside the user's commits is not for Mandor to fill.
        git(f.path(), &["checkout", "-q", "--orphan", "fresh"]);
        let branch = "fresh".to_string();
        assert_eq!(f.state(&sub).await, GitState::EmptyBranch { branch });
        assert!(f.prepare(&sub).await.is_err());
    }

    #[test]
    fn the_folder_that_git_does_not_trust_is_read_as_git_wants_it_back() {
        let said = |folder: &str| {
            format!(
                "fatal: detected dubious ownership in repository at 'x'\nTo add an exception for \
                 this directory, call:\n\n\tgit config --global --add safe.directory {folder}"
            )
        };
        let folder = |f: &str| distrusted(&said(f));
        assert_eq!(folder("D:/Kele/app").as_deref(), Some("D:/Kele/app"));
        assert_eq!(folder("'D:/My app'").as_deref(), Some("D:/My app"));
        assert_eq!(folder("'D:/It'\\''s'").as_deref(), Some("D:/It's"));
        let share = "%(prefix)///server/share/app";
        assert_eq!(folder(&format!("'{share}'")).as_deref(), Some(share));
        assert_eq!(folder("'*'"), None);
        assert_eq!(folder(""), None);
        assert_eq!(distrusted("fatal: not a git repository"), None);
    }

    /// Only who may give files away can make such a folder, so this passes quietly elsewhere.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_folder_of_another_account_is_not_called_a_folder_without_git() {
        let f = Folder::new(&[("a.txt", "a\n")]);
        f.prepare(f.path()).await.unwrap();
        for path in [f.path().to_path_buf(), f.path().join(".git")] {
            if std::os::unix::fs::chown(path, Some(12345), None).is_err() {
                return;
            }
        }
        assert_eq!(f.state(f.path()).await, GitState::NotTrusted);
        let said = f.prepare(f.path()).await.unwrap_err().message;
        assert!(!said.contains("git init"), "{said}");
        let said = worktree::locate(&f.host, f.data.path(), f.path()).await;
        assert!(!said.unwrap_err().message.contains("git init"));
        if std::env::var_os("MANDOR_TEST_TRUST").is_some() {
            trust(&f.host, f.data.path(), f.path()).await.unwrap();
            assert!(matches!(f.state(f.path()).await, GitState::Ready { .. }));
        }
    }

    #[tokio::test]
    async fn without_git_and_in_a_home_folder_nothing_is_made() {
        let mut f = Folder::new(&[("a.txt", "a\n")]);
        f.host = HostEnv::default();
        assert_eq!(f.state(f.path()).await, GitState::NoGit);
        assert!(f.prepare(f.path()).await.is_err());

        let home = f.path().join("me").to_string_lossy().into_owned();
        std::fs::create_dir(&home).unwrap();
        let path = std::env::var("PATH").unwrap();
        for name in ["USERPROFILE", "HOME"] {
            f.host = HostEnv::from_pairs([("PATH", &path), (name, &home)]);
            assert!(f.prepare(f.path()).await.is_err(), "above the home folder");
            assert!(f.prepare(Path::new(&home)).await.is_err());
        }
        assert!(!f.path().join(".git").exists());
    }

    #[tokio::test]
    async fn a_step_that_fails_takes_everything_away_again() {
        let f = Folder::new(&[("a.txt", "a\n"), (".env", "K\n")]);
        // The data folder is a file, so the index of the commit cannot be made.
        let data = f.path().join("a.txt");
        assert!(prepare(&f.host, &data, f.path()).await.is_err());
        assert!(!f.path().join(".git").exists());
        assert!(!f.path().join(".gitignore").exists());
        assert_eq!(f.state(f.path()).await, GitState::NoRepo);
    }
}
