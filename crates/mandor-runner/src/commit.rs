//! Saves the applied changes of one task in a commit of the user's branch, or, when a commit
//! already holds them and they were undone, the undoing.
//!
//! Only the user starts this, after the window has shown what goes in. Only the files of that
//! task go in: what else is changed or staged stays as it is. The hooks and the signing of the
//! repository run as for every commit of the user, and nothing is sent anywhere.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use mandor_adapters::HostEnv;
use mandor_core::write::{ApplyState, Committed, FileDiff, WriteOutcome};
use mandor_core::{ErrorKind, MandorError, tr};
use serde::Serialize;

use crate::prepare::{identity, is_nobody};
use crate::safe::{self, ApplyLock};
use crate::worktree::{Git, TempFiles, git_step, looks_secret, text};
use crate::{Runner, new_task_id};

/// The checks that a project runs before a commit count too. Shorter than the time after
/// which another apply takes the lock over.
const COMMIT_TIMEOUT: Duration = Duration::from_secs(4 * 60);

/// Longer than any sensible message.
const MAX_MESSAGE: usize = 10_000;

/// Paths in one command: Windows allows 32,767 characters.
const PATHS_AT_ONCE: usize = 60;

/// Every changed file by itself, for [`changed`] and [`look`]; paths follow.
const STATUS: [&str; 6] = [
    "status",
    "--porcelain",
    "-z",
    "--no-renames",
    "--untracked-files=all",
    "--",
];

/// What a commit would hold, for the question before it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CommitPlan {
    pub branch: String,
    /// The files that go in. Empty when the last commit holds all of it already.
    pub files: Vec<String>,
    /// Those of them that hold more than the changes of this task. All of that goes in.
    pub mixed: Vec<String>,
    /// New files that look like secrets. They stay out.
    pub secrets: Vec<String>,
    /// Git knows no name here, so the commit names Mandor.
    pub nobody: bool,
}

pub(crate) fn no(why: impl Into<String>) -> MandorError {
    MandorError::new(ErrorKind::Usage, why)
}

/// Whether a commit has something to do with these changes, and for which files.
fn subject(w: &WriteOutcome) -> Option<Vec<&FileDiff>> {
    let held: HashSet<&str> = (w.committed.iter().flat_map(|c| &c.files))
        .map(String::as_str)
        .collect();
    let files: Vec<&FileDiff> = match w.state {
        ApplyState::Applied => (w.files.iter())
            .filter(|f| !held.contains(f.path.as_str()))
            .collect(),
        ApplyState::Undone => (w.files.iter())
            .filter(|f| held.contains(f.path.as_str()))
            .collect(),
        _ => vec![],
    };
    (!files.is_empty()).then_some(files)
}

struct Ready {
    git: Git,
    repo_root: PathBuf,
    plan: CommitPlan,
    /// The files of the plan that git does not know yet.
    new: Vec<String>,
}

impl Runner {
    /// What [`Runner::commit_changes`] would do. Changes nothing.
    pub async fn commit_plan(&self, task_id: &str) -> Result<CommitPlan, MandorError> {
        let (data, run_dir) = self.places(task_id)?;
        let _lock = ApplyLock::take(&data).await?;
        let w = record(&run_dir)?;
        Ok(look(&self.host, &data, &run_dir, &w).await?.plan)
    }

    /// Makes the commit. When the last commit holds the changes already, nothing is made and
    /// only the record says so from now on.
    pub async fn commit_changes(
        &self,
        task_id: &str,
        message: &str,
    ) -> Result<WriteOutcome, MandorError> {
        let message = message.trim();
        if message.is_empty() || message.len() > MAX_MESSAGE {
            return Err(no(tr("Write a short message.", "Tulis pesan singkat.")));
        }
        let (data, run_dir) = self.places(task_id)?;
        let _lock = ApplyLock::take(&data).await?;
        let mut w = record(&run_dir)?;
        let ready = look(&self.host, &data, &run_dir, &w).await?;
        if !ready.plan.files.is_empty() {
            commit(&data, &ready, message)
                .await
                .map_err(|why| no(self.redact(&why)))?;
        }
        let id = ready
            .git
            .must(
                &ready.repo_root,
                &["rev-parse", "--short", "HEAD"],
                "read the new commit",
            )
            .await?;
        w.committed = (w.state == ApplyState::Applied).then(|| Committed {
            id: text(&id).trim().to_string(),
            files: w.files.iter().map(|f| f.path.clone()).collect(),
        });
        safe::save(&run_dir, &w)?;
        Ok(w)
    }

    /// Which of these tasks wrote something that no commit holds yet, or were undone while a
    /// commit still holds them. What the user committed by hand counts as saved.
    pub async fn unsaved(&self, ids: &[String]) -> Vec<String> {
        let mut repos: HashMap<String, Vec<(&String, Vec<String>)>> = HashMap::new();
        for id in ids {
            let Some(w) = self.run_dir_of(id).and_then(|dir| safe::load(&dir)) else {
                continue;
            };
            if let Some(files) = subject(&w) {
                let files = files.into_iter().map(|f| f.path.clone()).collect();
                repos.entry(w.repo_root).or_default().push((id, files));
            }
        }
        let data = self.data_dir.clone().unwrap_or_default();
        let mut out = vec![];
        for (root, tasks) in repos {
            let paths: BTreeSet<&str> = (tasks.iter().flat_map(|(_, f)| f))
                .map(String::as_str)
                .collect();
            // A repository that is gone or that git refuses has nothing to say here.
            let Ok(changed) = changed(&self.host, &data, Path::new(&root), &paths).await else {
                continue;
            };
            let waits = |files: &[String]| files.iter().any(|f| changed.contains(f));
            out.extend(
                (tasks.iter())
                    .filter(|(_, f)| waits(f))
                    .map(|(id, _)| id.to_string()),
            );
        }
        // In the order they were asked for.
        out.sort_by_key(|id| ids.iter().position(|i| i == id));
        out
    }

    fn places(&self, task_id: &str) -> Result<(PathBuf, PathBuf), MandorError> {
        let run_dir = self.run_dir_of(task_id);
        let run_dir = run_dir.ok_or_else(|| no(format!("{task_id:?} is not a task id")))?;
        Ok((self.data_dir.clone().unwrap_or_default(), run_dir))
    }
}

fn record(run_dir: &Path) -> Result<WriteOutcome, MandorError> {
    safe::load(run_dir)
        .filter(|w| subject(w).is_some())
        .ok_or_else(|| {
            no(tr(
                "There is nothing of this task to save in Git right now.",
                "Saat ini tidak ada yang perlu disimpan ke Git dari tugas ini.",
            ))
        })
}

/// Those of `paths` that differ from the last commit. New files that look like secrets never
/// go into one, so they do not count.
async fn changed(
    host: &HostEnv,
    data: &Path,
    repo_root: &Path,
    paths: &BTreeSet<&str>,
) -> Result<HashSet<String>, MandorError> {
    let git = Git::find(host, repo_root, data)?;
    let all: Vec<&str> = paths.iter().copied().collect();
    // Many files: one look at the whole repository is faster than many at a part.
    let parts: Vec<&[&str]> = if all.len() > 4 * PATHS_AT_ONCE {
        vec![&[]]
    } else {
        all.chunks(PATHS_AT_ONCE).collect()
    };
    let mut out = HashSet::new();
    for some in parts {
        // It runs beside the user's own git, so it must not hold the index.
        let mut args = vec!["--no-optional-locks", "--literal-pathspecs"];
        args.extend(STATUS);
        args.extend(some);
        let found = git.must(repo_root, &args, "look at the files").await?;
        for line in found.split(|b| *b == 0).filter(|l| l.len() > 3) {
            let path = text(&line[3..]);
            if paths.contains(path.as_str()) && !(line[0] == b'?' && looks_secret(&path)) {
                out.insert(path);
            }
        }
    }
    Ok(out)
}

/// Looks at the repository and at each file.
async fn look(
    host: &HostEnv,
    data: &Path,
    run_dir: &Path,
    w: &WriteOutcome,
) -> Result<Ready, MandorError> {
    let repo_root = PathBuf::from(&w.repo_root);
    let files = subject(w).unwrap_or_default();
    if let Some(f) = (files.iter()).find(|f| !safe::no_link_in_path(&repo_root, &f.path)) {
        return Err(no(tr!(
            "{} goes through a link to another folder, so Mandor does not save it in Git.",
            "{} lewat link ke folder lain, jadi Mandor tidak menyimpannya ke Git.",
            f.path
        )));
    }
    let git = Git::find(host, &repo_root, data)?;
    let branch = git
        .run(&repo_root, &["symbolic-ref", "--short", "-q", "HEAD"])
        .await?;
    if !branch.ok {
        return Err(no(tr(
            "This folder is on no branch right now. Go to a branch first, then save.",
            "Folder ini sedang tidak berada di branch mana pun. Pindah ke branch dulu, lalu simpan.",
        )));
    }
    if in_between(&git, &repo_root).await? {
        return Err(no(tr(
            "Git is in the middle of a merge or a rebase here. Finish that first, then save.",
            "Git di folder ini masih di tengah merge atau rebase. Selesaikan dulu, lalu simpan.",
        )));
    }

    let mut plan = CommitPlan {
        branch: text(&branch.stdout).trim().to_string(),
        nobody: is_nobody(&identity(&git, &repo_root).await.map_err(no)?),
        ..CommitPlan::default()
    };
    let mut new = vec![];
    let mut partly = vec![];
    for some in files.chunks(PATHS_AT_ONCE) {
        let mut args = vec!["--literal-pathspecs"];
        args.extend(STATUS);
        args.extend(some.iter().map(|f| f.path.as_str()));
        let out = git.must(&repo_root, &args, "look at the files").await?;
        for line in out.split(|b| *b == 0).filter(|l| l.len() > 3) {
            let (staged, folder, path) = (line[0], line[1], text(&line[3..]));
            // The folder of a file that is gone can hold another one by now.
            if !some.iter().any(|f| f.path == path) {
                continue;
            }
            match (staged, folder) {
                (b'?', _) if looks_secret(&path) => plan.secrets.push(path),
                (b'?', _) => {
                    new.push(path.clone());
                    plan.files.push(path);
                }
                (b' ', _) | (_, b' ') => plan.files.push(path),
                _ => partly.push(path),
            }
        }
    }
    // Deleted in the index and back in the folder: git names such a file twice.
    let twice: HashSet<&String> = new.iter().collect();
    partly.extend(
        (plan.files.iter())
            .filter(|p| twice.contains(p))
            .filter(|p| plan.files.iter().filter(|q| q == p).count() > 1)
            .cloned(),
    );
    if let Some(path) = partly.first() {
        return Err(no(tr!(
            "You staged another version of {} than the one in your folder. Commit or unstage it first, so that nothing gets lost.",
            "{} sudah kamu staging dengan isi yang berbeda dari yang ada di foldermu. Commit atau batalkan staging-nya dulu, supaya tidak ada yang hilang.",
            path
        )));
    }
    plan.files.sort();
    let going: Vec<FileDiff> = (files.iter())
        .filter(|f| plan.files.contains(&f.path))
        .map(|f| (*f).clone())
        .collect();
    if !going.is_empty() {
        plan.mixed = mixed(&git, data, run_dir, w, &repo_root, &going).await?;
    }
    Ok(Ready {
        git,
        repo_root,
        plan,
        new,
    })
}

/// A merge, rebase or cherry-pick that is not finished.
pub(crate) async fn in_between(git: &Git, repo_root: &Path) -> Result<bool, MandorError> {
    let marks = [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
    ];
    for mark in marks {
        let at = git
            .must(repo_root, &["rev-parse", "--git-path", mark], "look at git")
            .await?;
        if repo_root
            .join(text(&at).trim_end_matches(['\r', '\n']))
            .exists()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The files that are not the last commit with only the changes of this task: they hold
/// something else as well, which a commit takes along.
async fn mixed(
    git: &Git,
    data: &Path,
    run_dir: &Path,
    w: &WriteOutcome,
    repo_root: &Path,
    going: &[FileDiff],
) -> Result<Vec<String>, MandorError> {
    let goes = |f: &&FileDiff| !going.iter().any(|g| g.path == f.path);
    let others: Vec<FileDiff> = (w.files.iter().chain(&w.left_out))
        .filter(goes)
        .cloned()
        .collect();
    let patch = crate::parts::patch_file(run_dir, going, &others).map_err(no)?;
    std::fs::create_dir_all(data).map_err(|e| no(e.to_string()))?;
    let temp = TempFiles::new(data, &new_task_id(SystemTime::now())).map_err(no)?;
    let index = [("GIT_INDEX_FILE", temp.index.clone().into_os_string())];
    git_step(git, repo_root, &["read-tree", "HEAD"], &index)
        .await
        .map_err(no)?;
    let mut out = vec![];
    let apply = |only: Option<&str>| {
        let mut args: Vec<OsString> = vec![
            "apply".into(),
            "--cached".into(),
            "--whitespace=nowarn".into(),
        ];
        if w.state == ApplyState::Undone {
            args.push("--reverse".into());
        }
        args.extend(only.map(crate::worktree::only_this));
        args.push("--".into());
        args.push(patch.as_os_str().to_os_string());
        args
    };
    let whole = git.run_env(repo_root, apply(None), &index).await?;
    if !whole.ok {
        for f in going {
            let one = git.run_env(repo_root, apply(Some(&f.path)), &index).await?;
            if !one.ok {
                out.push(f.path.clone());
            }
        }
    }
    for some in going.chunks(PATHS_AT_ONCE) {
        let mut args = vec!["--literal-pathspecs", "diff", "--name-only", "-z", "--"];
        args.extend(some.iter().map(|f| f.path.as_str()));
        let other = git_step(git, repo_root, &args, &index).await.map_err(no)?;
        out.extend(other.split(|b| *b == 0).filter(|p| !p.is_empty()).map(text));
    }
    out.sort();
    out.dedup();
    Ok(out)
}

async fn commit(data: &Path, ready: &Ready, message: &str) -> Result<(), String> {
    let Ready {
        git,
        repo_root,
        plan,
        new,
    } = ready;
    let temp = TempFiles::new(data, &new_task_id(SystemTime::now()))?;
    let from_file = || {
        let mut arg = OsString::from("--pathspec-from-file=");
        arg.push(&temp.paths);
        [arg, "--pathspec-file-nul".into()]
    };
    let with_paths = |args: &[&str]| {
        let mut all: Vec<OsString> = vec!["--literal-pathspecs".into()];
        all.extend(args.iter().map(OsString::from));
        all.extend(from_file());
        all
    };
    // Git commits only files that it knows. Their words stay out of the index until then.
    if !new.is_empty() {
        temp.write_paths(new)?;
        let add = git
            .run_os(repo_root, with_paths(&["add", "--intent-to-add"]))
            .await
            .map_err(|e| e.message)?;
        if !add.ok {
            return Err(said(&add.stderr));
        }
    }
    temp.write_paths(&plan.files)?;
    let mut message_arg = OsString::from("--message=");
    message_arg.push(message);
    let mut args = with_paths(&["commit", "--quiet", "--only"]);
    args.push(message_arg);
    let who = identity(git, repo_root).await?;
    let env: &[(&str, OsString)] = if plan.nobody { &who } else { &[] };
    let done = git
        .run_with_hooks(repo_root, args, env, COMMIT_TIMEOUT)
        .await;
    let why = match done {
        Ok(out) if out.ok => return Ok(()),
        Ok(out) => said(&format!("{}\n{}", text(&out.stdout), out.stderr)),
        Err(e) => e.message,
    };
    // As it was before.
    if !new.is_empty() {
        temp.write_paths(new)?;
        let _ = git
            .run_os(repo_root, with_paths(&["reset", "--quiet"]))
            .await;
    }
    Err(why)
}

/// The end of what git or a check of the project said.
pub(crate) fn said(words: &str) -> String {
    let lines: Vec<&str> = words.lines().map(str::trim_end).collect();
    let lines: Vec<&str> = lines.into_iter().filter(|l| !l.is_empty()).collect();
    let end = lines[lines.len().saturating_sub(8)..].join("\n");
    if end.is_empty() {
        tr("Git gave no reason.", "Git tidak menyebut alasannya.").into()
    } else {
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn file(path: &str) -> FileDiff {
        FileDiff {
            path: path.into(),
            change: mandor_core::write::ChangeKind::Modified,
            in_scope: true,
            additions: Some(1),
            deletions: Some(1),
        }
    }

    struct Repo {
        data: tempfile::TempDir,
        dir: tempfile::TempDir,
        host: HostEnv,
    }

    const ID: &str = "01JG7Q2M8Z3V5W9K4T6R1B0CDE";

    impl Repo {
        /// A repository with a.txt and b.txt, and an applied task that changed a.txt and made
        /// new/c.txt.
        fn new() -> Self {
            let r = Self {
                data: tempfile::tempdir().unwrap(),
                dir: tempfile::tempdir().unwrap(),
                host: HostEnv::from_process(),
            };
            r.git(&["init", "-q", "-b", "main"]);
            r.git(&["config", "user.name", "Kawan"]);
            r.git(&["config", "user.email", "kawan@example.invalid"]);
            r.git(&["config", "core.autocrlf", "false"]);
            r.write("a.txt", "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n");
            r.write("b.txt", "b\n");
            r.git(&["add", "-A"]);
            r.git(&["commit", "-qm", "start"]);
            r.write("a.txt", "ONE\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n");
            r.write("new/c.txt", "c\n");
            r.git(&["add", "-A"]);
            let patch = r.git(&["diff", "--cached", "--no-renames", "--binary"]);
            r.git(&["reset", "-q"]);
            let run = r.run_dir();
            std::fs::create_dir_all(&run).unwrap();
            std::fs::write(run.join(crate::PATCH_FILE), patch).unwrap();
            r.save(ApplyState::Applied, None);
            r
        }
        fn run_dir(&self) -> PathBuf {
            self.data.path().join("runs").join(ID)
        }
        fn save(&self, state: ApplyState, committed: Option<Committed>) {
            let w = WriteOutcome {
                schema: "mandor.write.v1".into(),
                apply_mode: mandor_core::write::ApplyMode::Manual,
                state,
                held: None,
                scope: vec![],
                base: String::new(),
                repo_root: self.dir.path().to_string_lossy().into_owned(),
                prefix: String::new(),
                files: vec![file("a.txt"), file("new/c.txt")],
                left_out: vec![],
                accept: None,
                setup: None,
                updated_at: None,
                note: None,
                conflicts: vec![],
                committed,
            };
            safe::save(&self.run_dir(), &w).unwrap();
        }
        fn write(&self, path: &str, words: &str) {
            let path = self.dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, words).unwrap();
        }
        fn git(&self, args: &[&str]) -> String {
            let out = Command::new("git")
                .args(args)
                .current_dir(self.dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {out:?}");
            text(&out.stdout)
        }
        fn runner(&self) -> Runner {
            let mut runner = Runner::new(self.host.clone());
            runner.data_dir = Some(self.data.path().to_path_buf());
            runner
        }
        async fn plan(&self) -> Result<CommitPlan, MandorError> {
            self.runner().commit_plan(ID).await
        }
        async fn commit(&self, message: &str) -> Result<WriteOutcome, MandorError> {
            self.runner().commit_changes(ID, message).await
        }
    }

    #[tokio::test]
    async fn only_the_files_of_the_task_go_in_and_what_is_staged_stays() {
        let r = Repo::new();
        r.write("b.txt", "mine\n");
        r.git(&["add", "b.txt"]);
        r.write("d.txt", "also mine\n");
        let plan = r.plan().await.unwrap();
        assert_eq!(plan.branch, "main");
        assert_eq!(plan.files, ["a.txt", "new/c.txt"]);
        assert_eq!(plan.mixed, Vec::<String>::new());
        assert!(!plan.nobody);
        let w = r
            .commit("  Fix the first line\n\nWith a reason  ")
            .await
            .unwrap();
        let c = w.committed.unwrap();
        assert_eq!(c.files, ["a.txt", "new/c.txt"]);
        assert!(r.git(&["rev-parse", "HEAD"]).starts_with(&c.id));
        assert_eq!(
            r.git(&["show", "--name-only", "--format=%an|%B", "HEAD"]),
            "Kawan|Fix the first line\n\nWith a reason\n\n\na.txt\nnew/c.txt\n"
        );
        assert_eq!(r.git(&["status", "--porcelain"]), "M  b.txt\n?? d.txt\n");
        // Saved: there is nothing left to do.
        assert!(r.plan().await.is_err());
    }

    #[tokio::test]
    async fn what_no_commit_holds_is_named_until_one_does() {
        let r = Repo::new();
        let unsaved = async || {
            let ids = ["01JG7Q2M8Z3V5W9K4T6R1B0AAA", "../x", ID].map(String::from);
            r.runner().unsaved(&ids).await
        };
        assert_eq!(unsaved().await, [ID]);
        // By hand, in a terminal.
        r.git(&["add", "new/c.txt"]);
        r.git(&["commit", "-qm", "a part"]);
        assert_eq!(unsaved().await, [ID]);
        r.git(&["commit", "-qam", "the rest"]);
        assert!(unsaved().await.is_empty());
        // Later work in the same file is not of this task once a commit held it.
        let held = r.commit("x").await.unwrap().committed;
        r.write("a.txt", "later\n");
        assert!(unsaved().await.is_empty());
        // Undone, while the commit still has it.
        r.save(ApplyState::Undone, held);
        assert_eq!(unsaved().await, [ID]);
        // Only a file that looks like a secret is left.
        let mut w = safe::load(&r.run_dir()).unwrap();
        (w.state, w.committed, w.files) = (ApplyState::Applied, None, vec![file(".env")]);
        r.write(".env", "KEY=1\n");
        safe::save(&r.run_dir(), &w).unwrap();
        assert!(unsaved().await.is_empty());
    }

    #[tokio::test]
    async fn a_file_with_other_changes_is_named() {
        let r = Repo::new();
        r.write("a.txt", "ONE\ntwo\nthree\nfour\nfive\nsix\nseven\nMINE\n");
        assert_eq!(r.plan().await.unwrap().mixed, ["a.txt"]);
        // A place that the patch no longer fits.
        r.git(&["commit", "-qam", "all of a"]);
        r.write(
            "a.txt",
            "ONE more\ntwo\nthree\nfour\nfive\nsix\nseven\nMINE\n",
        );
        let plan = r.plan().await.unwrap();
        assert_eq!(plan.files, ["a.txt", "new/c.txt"]);
        assert_eq!(plan.mixed, ["a.txt"]);
    }

    #[tokio::test]
    async fn an_undone_change_can_be_saved_too() {
        let r = Repo::new();
        let held = r.commit("in").await.unwrap().committed;
        r.write("a.txt", "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n");
        std::fs::remove_file(r.dir.path().join("new/c.txt")).unwrap();
        r.save(ApplyState::Undone, held);
        let plan = r.plan().await.unwrap();
        assert_eq!(plan.files, ["a.txt", "new/c.txt"]);
        assert_eq!(plan.mixed, Vec::<String>::new());
        assert_eq!(r.commit("out").await.unwrap().committed, None);
        assert_eq!(r.git(&["status", "--porcelain"]), "");
        assert_eq!(r.git(&["ls-files"]), "a.txt\nb.txt\n");
        // Undone and in no commit: nothing to save.
        assert!(r.plan().await.is_err());
    }

    #[tokio::test]
    async fn changes_that_the_user_committed_are_only_written_down() {
        let r = Repo::new();
        r.git(&["add", "-A"]);
        r.git(&["commit", "-qm", "by hand"]);
        assert_eq!(r.plan().await.unwrap().files, Vec::<String>::new());
        assert!(r.commit("x").await.unwrap().committed.is_some());
        assert_eq!(r.git(&["rev-list", "--count", "HEAD"]), "2\n");
    }

    #[tokio::test]
    async fn another_staged_version_is_not_thrown_away() {
        let r = Repo::new();
        r.write("a.txt", "staged\n");
        r.git(&["add", "a.txt"]);
        r.write("a.txt", "ONE\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n");
        let why = r.commit("x").await.unwrap_err().message;
        assert!(why.contains("a.txt"), "{why}");
        assert_eq!(r.git(&["show", ":a.txt"]), "staged\n");
        assert_eq!(r.git(&["rev-list", "--count", "HEAD"]), "1\n");
    }

    #[tokio::test]
    async fn a_new_file_that_looks_like_a_secret_stays_out() {
        let r = Repo::new();
        r.write(".env", "KEY=1\n");
        r.git(&["add", "-A"]);
        let patch = r.git(&["diff", "--cached", "--no-renames", "--binary"]);
        r.git(&["reset", "-q"]);
        std::fs::write(r.run_dir().join(crate::PATCH_FILE), patch).unwrap();
        let mut w = safe::load(&r.run_dir()).unwrap();
        w.files.insert(0, file(".env"));
        safe::save(&r.run_dir(), &w).unwrap();
        let plan = r.plan().await.unwrap();
        assert_eq!(plan.secrets, [".env"]);
        assert_eq!(plan.files, ["a.txt", "new/c.txt"]);
        r.commit("x").await.unwrap();
        assert_eq!(r.git(&["status", "--porcelain"]), "?? .env\n");
        assert!(r.plan().await.is_err());
    }

    #[tokio::test]
    async fn no_commit_without_a_message_a_branch_or_in_the_middle_of_a_merge() {
        let r = Repo::new();
        assert!(r.commit("  \n ").await.is_err());
        let head = r.git(&["rev-parse", "HEAD"]);
        std::fs::write(r.dir.path().join(".git/MERGE_HEAD"), &head).unwrap();
        assert!(r.plan().await.is_err());
        std::fs::remove_file(r.dir.path().join(".git/MERGE_HEAD")).unwrap();
        assert!(r.plan().await.is_ok());
        r.git(&["checkout", "-q", "--detach"]);
        assert!(r.plan().await.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_hook_that_refuses_leaves_everything_as_it_was() {
        use std::os::unix::fs::PermissionsExt;
        let r = Repo::new();
        let hook = r.dir.path().join(".git/hooks/pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(
            &hook,
            "#!/bin/sh\necho 'lint: a.txt is wrong' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let before = r.git(&["status", "--porcelain"]);
        let why = r.commit("x").await.unwrap_err().message;
        assert_eq!(why, "lint: a.txt is wrong");
        assert_eq!(r.git(&["status", "--porcelain"]), before);
        assert_eq!(r.git(&["rev-list", "--count", "HEAD"]), "1\n");
        assert!(r.plan().await.is_ok());
    }

    #[tokio::test]
    async fn without_a_name_in_git_the_commit_names_mandor() {
        let r = Repo::new();
        r.git(&["config", "--unset", "user.name"]);
        // The computer that runs this may know a name of its own.
        if Command::new("git")
            .args(["config", "user.name"])
            .current_dir(r.dir.path())
            .status()
            .unwrap()
            .success()
        {
            return;
        }
        assert!(r.plan().await.unwrap().nobody);
        r.commit("x").await.unwrap();
        assert_eq!(r.git(&["log", "-1", "--format=%an"]), "Mandor\n");
    }
}
