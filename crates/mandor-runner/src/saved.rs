//! Which applied tasks still wait for a commit.
//!
//! The user commits by hand as well, in a terminal or in an editor, and the next task changes
//! the same files again. So a file that differs from the last commit is not enough to say that
//! a task is not saved: what a commit held once is written down in its record, and changes that
//! a later task wrote over are of that task.

use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use mandor_core::write::{ApplyState, Committed, WriteOutcome};

use crate::commit::{changed, subject};
use crate::safe::{self, ApplyLock};
use crate::worktree::{Git, TempFiles, conflicting, git_step, only_this, text};
use crate::{PATCH_FILE, Runner, new_task_id};

/// What a look at the tasks of a folder found.
#[derive(Debug, Default)]
pub struct Unsaved {
    /// The tasks that wrote something no commit holds yet, or were undone while one does.
    pub ids: Vec<String>,
    /// The tasks whose record says from now on that a commit of the user holds them, or no
    /// longer does.
    pub noted: Vec<(String, WriteOutcome)>,
}

/// A task that a commit may have something to do with.
struct Task<'a> {
    id: &'a String,
    run_dir: PathBuf,
    w: WriteOutcome,
    files: Vec<String>,
}

impl Task<'_> {
    /// When its changes went into the folder, or out of it.
    fn at(&self) -> (&str, &str) {
        (self.w.updated_at.as_deref().unwrap_or_default(), self.id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stand {
    /// It waits for a commit.
    Waits,
    /// A commit of the user did it.
    Done,
    /// There is nothing of it left to save: taken back by hand, or written over by a later task.
    Gone,
}

impl Runner {
    /// Looks at the tasks `ids`, and writes down what the user has committed by hand.
    pub async fn unsaved(&self, ids: &[String]) -> Unsaved {
        let mut repos: HashMap<String, Vec<Task>> = HashMap::new();
        for id in ids {
            let Some(run_dir) = self.run_dir_of(id) else {
                continue;
            };
            let Some(w) = safe::load(&run_dir) else {
                continue;
            };
            let Some(files) = subject(&w) else { continue };
            let files = files.into_iter().map(|f| f.path.clone()).collect();
            let root = w.repo_root.clone();
            let task = Task {
                id,
                run_dir,
                w,
                files,
            };
            repos.entry(root).or_default().push(task);
        }
        let data = self.data_dir.clone().unwrap_or_default();
        let mut out = Unsaved::default();
        for (root, tasks) in repos {
            let root = Path::new(&root);
            let paths: BTreeSet<&str> = (tasks.iter().flat_map(|t| &t.files))
                .map(String::as_str)
                .collect();
            // A repository that is gone or that git refuses has nothing to say here.
            let Ok(changed) = changed(&self.host, &data, root, &paths).await else {
                continue;
            };
            let Ok(git) = Git::find(&self.host, root, &data) else {
                continue;
            };
            let mut look = Look {
                git,
                root,
                data: &data,
                oldest: tasks.iter().map(|t| t.at().0).min().unwrap_or_default(),
                last: HashMap::new(),
                head: None,
            };
            for task in &tasks {
                let mut waits = false;
                let mut done: Vec<String> = vec![];
                let mut id = String::new();
                for f in &task.files {
                    let since = look.commit_since(f, task.at().0).await;
                    match look
                        .stand(task, f, changed.contains(f), since.is_some(), &tasks)
                        .await
                    {
                        Stand::Waits => waits = true,
                        Stand::Done => {
                            done.push(f.clone());
                            id = since.unwrap_or(id);
                        }
                        Stand::Gone => {}
                    }
                }
                if waits {
                    out.ids.push(task.id.clone());
                }
                if !done.is_empty()
                    && let Some(w) = note(&data, task, &done, id).await
                {
                    out.noted.push((task.id.clone(), w));
                }
            }
        }
        // In the order they were asked for.
        out.ids
            .sort_by_key(|id| ids.iter().position(|other| other == id));
        out
    }
}

/// Questions about one repository. Git is asked only where the files leave a doubt.
struct Look<'a> {
    git: Git,
    root: &'a Path,
    data: &'a Path,
    /// When the first of the tasks was applied: older commits do not matter.
    oldest: &'a str,
    /// The last commit of each file: its time and its short id.
    last: HashMap<String, Option<(String, String)>>,
    /// An index that holds the last commit.
    head: Option<TempFiles>,
}

impl Look<'_> {
    /// The commit that touched a file last, when it is not older than `time`.
    async fn commit_since(&mut self, file: &str, time: &str) -> Option<String> {
        if !self.last.contains_key(file) && !self.oldest.is_empty() {
            // Without the limit git reads the whole history for a file that is in no commit.
            let after = format!("--since={}", self.oldest);
            let args = [
                "--no-optional-locks",
                "--literal-pathspecs",
                "log",
                "-1",
                "--format=%ct %h",
                &after,
                "HEAD",
                "--",
                file,
            ];
            let said = self.git.run(self.root, &args).await.ok().filter(|o| o.ok);
            let found = said.and_then(|o| {
                let line = text(&o.stdout);
                let (at, id) = line.trim().split_once(' ')?;
                let at = mandor_core::date::rfc3339_utc(at.parse().ok()?);
                Some((at, id.to_string()))
            });
            self.last.insert(file.to_string(), found);
        }
        let (at, id) = self.last.get(file)?.as_ref()?;
        // Both are UTC in the same form, so they compare as text.
        (!time.is_empty() && at.as_str() >= time).then(|| id.clone())
    }

    /// Whether the last commit has the changes of a task in this file.
    async fn in_head(&mut self, task: &Task<'_>, file: &str) -> bool {
        if self.head.is_none() {
            let _ = std::fs::create_dir_all(self.data);
            let Ok(temp) = TempFiles::new(self.data, &new_task_id(SystemTime::now())) else {
                return false;
            };
            let index = [("GIT_INDEX_FILE", temp.index.clone().into_os_string())];
            if git_step(&self.git, self.root, &["read-tree", "HEAD"], &index)
                .await
                .is_err()
            {
                return false;
            }
            self.head = Some(temp);
        }
        let Some(temp) = &self.head else { return false };
        let index = [("GIT_INDEX_FILE", temp.index.clone().into_os_string())];
        let mut args: Vec<OsString> = ["apply", "--cached", "--check", "--reverse"]
            .iter()
            .map(OsString::from)
            .collect();
        args.push(only_this(file));
        args.push("--".into());
        args.push(task.run_dir.join(PATCH_FILE).into_os_string());
        let said = self.git.run_env(self.root, args, &index).await;
        said.is_ok_and(|o| o.ok)
    }

    /// Whether the folder still has the changes of a task in this file.
    async fn in_folder(&self, task: &Task<'_>, file: &str) -> bool {
        let patch = task.run_dir.join(PATCH_FILE);
        let one = [file.to_string()];
        conflicting(&self.git, self.root, &patch, true, &one)
            .await
            .is_empty()
    }

    async fn stand(
        &mut self,
        task: &Task<'_>,
        file: &str,
        changed: bool,
        since: bool,
        all: &[Task<'_>],
    ) -> Stand {
        if task.w.state == ApplyState::Undone {
            // Taken back in the folder: a commit still has it, or has lost it again since.
            return match (changed, since) {
                (true, false) => Stand::Waits,
                (false, false) => Stand::Gone,
                (_, true) if self.in_head(task, file).await => {
                    if changed {
                        Stand::Waits
                    } else {
                        Stand::Gone
                    }
                }
                (_, true) => Stand::Done,
            };
        }
        if !changed {
            return if since { Stand::Done } else { Stand::Gone };
        }
        if since {
            // The user can commit a part of a file, and leave out what the agent did.
            let left = self.in_folder(task, file).await && !self.in_head(task, file).await;
            return if left { Stand::Waits } else { Stand::Done };
        }
        let later = all.iter().any(|t| {
            t.w.state == ApplyState::Applied
                && t.at() > task.at()
                && t.files.iter().any(|f| f == file)
        });
        if later && !self.in_folder(task, file).await {
            Stand::Gone
        } else {
            Stand::Waits
        }
    }
}

/// Writes down that a commit holds these files, or that none holds them any more. Nothing when
/// the record was changed meanwhile: the next look sees it.
async fn note(data: &Path, task: &Task<'_>, files: &[String], id: String) -> Option<WriteOutcome> {
    let _lock = ApplyLock::take(data).await.ok()?;
    let mut w = safe::load(&task.run_dir).filter(|w| *w == task.w)?;
    let (kept, mut held) = (w.committed.take())
        .map(|c| (Some(c.id), c.files))
        .unwrap_or_default();
    if w.state == ApplyState::Applied {
        held.extend(files.iter().cloned());
    } else {
        held.retain(|f| !files.contains(f));
    }
    // The commit that has the rest is still the one that saved them.
    let id = kept.filter(|_| w.state == ApplyState::Undone).unwrap_or(id);
    w.committed = (!held.is_empty()).then_some(Committed { id, files: held });
    safe::save(&task.run_dir, &w).ok()?;
    Some(w)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use mandor_adapters::HostEnv;
    use mandor_core::write::{ApplyMode, ChangeKind, FileDiff};
    use std::process::Command;

    /// A repository in which tasks and the user work one after the other.
    struct Day {
        data: tempfile::TempDir,
        dir: tempfile::TempDir,
        ids: Vec<String>,
        /// Minutes since the start.
        clock: i64,
    }

    const START: i64 = 1_790_000_000;

    impl Day {
        fn new() -> Self {
            let mut d = Self {
                data: tempfile::tempdir().unwrap(),
                dir: tempfile::tempdir().unwrap(),
                ids: vec![],
                clock: 0,
            };
            d.git(&["init", "-q", "-b", "main"]);
            d.git(&["config", "core.autocrlf", "false"]);
            d.write("page.html", "<h1>one</h1>\n\n\n\n\n\n\n<p>end</p>\n");
            d.write("price.js", "price\n");
            d.commit("start");
            d
        }
        fn write(&self, path: &str, words: &str) {
            std::fs::write(self.dir.path().join(path), words).unwrap();
        }
        fn read(&self, path: &str) -> String {
            std::fs::read_to_string(self.dir.path().join(path)).unwrap()
        }
        fn git(&self, args: &[&str]) -> String {
            let at = format!("{} +0000", START + self.clock * 60);
            let out = Command::new("git")
                .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
                .args(args)
                .env("GIT_COMMITTER_DATE", &at)
                .env("GIT_AUTHOR_DATE", &at)
                .current_dir(self.dir.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {out:?}");
            text(&out.stdout)
        }
        /// By hand, in a terminal.
        fn commit(&mut self, words: &str) {
            self.clock += 1;
            self.git(&["add", "-A"]);
            self.git(&["commit", "-qm", words]);
        }
        /// An agent changes these files, and the changes are applied.
        fn task(&mut self, files: &[(&str, &str)]) -> String {
            self.clock += 1;
            let id = format!("01JG7Q2M8Z3V5W9K4T6R1B0C{:02}", self.ids.len());
            self.git(&["add", "-A"]);
            let before = self.git(&["write-tree"]);
            for (path, words) in files {
                self.write(path, words);
            }
            self.git(&["add", "-A"]);
            let patch = self.git(&["diff", "--cached", "--binary", before.trim()]);
            self.git(&["reset", "-q"]);
            let run = self.run_dir(&id);
            std::fs::create_dir_all(&run).unwrap();
            std::fs::write(run.join(PATCH_FILE), patch).unwrap();
            let diff = |path: &str| FileDiff {
                path: path.into(),
                change: ChangeKind::Modified,
                in_scope: true,
                additions: Some(1),
                deletions: Some(1),
            };
            let w = WriteOutcome {
                schema: "mandor.write.v1".into(),
                apply_mode: ApplyMode::Auto,
                state: ApplyState::Applied,
                held: None,
                scope: vec![],
                base: String::new(),
                repo_root: self.dir.path().to_string_lossy().into_owned(),
                prefix: String::new(),
                files: files.iter().map(|(path, _)| diff(path)).collect(),
                left_out: vec![],
                accept: None,
                setup: None,
                updated_at: Some(mandor_core::date::rfc3339_utc(START + self.clock * 60)),
                note: None,
                conflicts: vec![],
                committed: None,
            };
            safe::save(&run, &w).unwrap();
            self.ids.push(id.clone());
            id
        }
        fn heading(&mut self, words: &str) -> String {
            let page = self.read("page.html");
            let (_, rest) = page.split_once('\n').unwrap();
            self.task(&[("page.html", &format!("<h1>{words}</h1>\n{rest}"))])
        }
        fn run_dir(&self, id: &str) -> PathBuf {
            self.data.path().join("runs").join(id)
        }
        fn record(&self, id: &str) -> WriteOutcome {
            safe::load(&self.run_dir(id)).unwrap()
        }
        fn runner(&self) -> Runner {
            let mut runner = Runner::new(HostEnv::from_process());
            runner.data_dir = Some(self.data.path().to_path_buf());
            runner
        }
        async fn look(&self) -> Unsaved {
            self.runner().unsaved(&self.ids).await
        }
    }

    #[tokio::test]
    async fn tasks_that_the_user_committed_do_not_come_back_with_the_next_change() {
        let mut d = Day::new();
        for words in ["two", "three", "four"] {
            d.heading(words);
        }
        d.task(&[("price.js", "Rp price\n")]);
        d.commit("all of it, by hand");
        // Nobody looked in between: the window may have been closed.
        let last = d.heading("five");
        let found = d.look().await;
        assert_eq!(found.ids, std::slice::from_ref(&last));
        assert_eq!(found.noted.len(), 4);
        let head = d.git(&["rev-parse", "HEAD"]);
        for (id, w) in &found.noted {
            assert!(head.starts_with(&w.committed.as_ref().unwrap().id));
            assert_eq!(d.record(id), *w);
        }
        // Written down once.
        let again = d.look().await;
        assert_eq!(
            (again.ids.as_slice(), again.noted.len()),
            ([last].as_slice(), 0)
        );
    }

    #[tokio::test]
    async fn a_change_that_a_later_task_wrote_over_is_of_that_task() {
        let mut d = Day::new();
        d.heading("two");
        let last = d.heading("three");
        assert_eq!(d.look().await.ids, [last]);
        // Another place of the same file: both are there.
        let mut d = Day::new();
        let first = d.heading("two");
        let page = d.read("page.html").replace("end", "the end");
        let last = d.task(&[("page.html", &page)]);
        assert_eq!(d.look().await.ids, [first.clone(), last.clone()]);
        // The commit of the later one takes the file, and says so for both.
        let runner = d.runner();
        let saved = runner.commit_changes(&last, "The end", &[]).await.unwrap();
        let found = d.look().await;
        assert!(found.ids.is_empty());
        assert_eq!(found.noted.len(), 1);
        assert_eq!(found.noted[0].0, first);
        let id = &saved.committed.unwrap().id;
        assert_eq!(&found.noted[0].1.committed.as_ref().unwrap().id, id);
    }

    #[tokio::test]
    async fn a_file_of_a_later_task_stays_out_of_the_commit() {
        let mut d = Day::new();
        let page = d.read("page.html").replace("one", "two");
        let first = d.task(&[("page.html", &page), ("price.js", "Rp price\n")]);
        let last = d.task(&[("page.html", &page.replace("end", "the end"))]);
        let runner = d.runner();
        let leave = ["page.html".to_string()];
        let w = runner.commit_changes(&first, "Price", &leave).await;
        assert_eq!(w.unwrap().committed.unwrap().files, ["price.js"]);
        assert_eq!(
            d.git(&["show", "--name-only", "--format=%s", "HEAD"]),
            "Price\n\nprice.js\n"
        );
        runner.commit_changes(&last, "Page", &[]).await.unwrap();
        let found = d.look().await;
        assert!(found.ids.is_empty());
        let held = found.noted[0].1.committed.clone().unwrap().files;
        assert_eq!(held, ["price.js", "page.html"]);
    }

    #[tokio::test]
    async fn what_the_user_threw_away_or_kept_out_is_not_called_saved() {
        let mut d = Day::new();
        let first = d.heading("two");
        d.git(&["checkout", "-q", "--", "page.html"]);
        let found = d.look().await;
        assert!(found.ids.is_empty() && found.noted.is_empty());
        let last = d.heading("three");
        assert_eq!(d.look().await.ids, [last]);
        assert_eq!(d.record(&first).committed, None);
        // Only a part of the file went into the commit, and not the agent's.
        let mut d = Day::new();
        let first = d.heading("two");
        let page = d.read("page.html");
        d.write(
            "page.html",
            &page.replace("two", "one").replace("end", "mine"),
        );
        d.commit("mine");
        d.write("page.html", &page.replace("end", "mine"));
        let found = d.look().await;
        assert_eq!((found.ids, found.noted.len()), (vec![first], 0));
    }

    #[tokio::test]
    async fn an_undone_change_counts_until_a_commit_loses_it() {
        let mut d = Day::new();
        let id = d.heading("two");
        d.commit("in");
        d.look().await;
        d.clock += 1;
        d.write("page.html", &d.read("page.html").replace("two", "one"));
        let mut w = d.record(&id);
        w.state = ApplyState::Undone;
        w.updated_at = Some(mandor_core::date::rfc3339_utc(START + d.clock * 60));
        safe::save(&d.run_dir(&id), &w).unwrap();
        assert_eq!(d.look().await.ids, std::slice::from_ref(&id));
        d.commit("out");
        let page = d.read("page.html").replace("end", "later");
        d.write("page.html", &page);
        let found = d.look().await;
        assert!(found.ids.is_empty());
        assert_eq!(d.record(&id).committed, None);
    }
}
