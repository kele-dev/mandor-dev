//! Takes the tasks of a folder along after the user moved or renamed it.
//!
//! A task remembers its folder by the path: `state.db` to find the earlier tasks of a topic,
//! `spec.json` for a reply, and `write.json` for the repository its changes go to. Without this
//! a renamed folder would start from nothing, and changes that wait could not be applied.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use mandor_core::{ErrorKind, MandorError, tr};

use crate::safe::{self, ApplyLock};
use crate::{Runner, folder_text, worktree, write_json};

/// So many tasks are asked which commit they started from.
const ASKED: usize = 50;

impl Runner {
    /// Whether `to` looks like the folder that was at `from`: its repository has a commit that
    /// a task there started from. `None` when no task says.
    pub async fn same_project(&self, from: &str, to: &Path) -> Option<bool> {
        let (store, data) = (self.store.clone()?, self.data_dir()?);
        let old = from.to_string();
        let ids = store.call(move |s| s.tasks_in(&old).ok()).await?;
        let bases: BTreeSet<String> = ids
            .iter()
            .rev()
            .filter_map(|id| safe::load(&self.run_dir_of(id)?))
            .map(|w| w.base)
            .filter(|base| !base.is_empty())
            .take(ASKED)
            .collect();
        if bases.is_empty() {
            return None;
        }
        let Ok(repo) = worktree::locate(self.host(), data, to).await else {
            return Some(false);
        };
        for base in &bases {
            let commit = format!("{base}^{{commit}}");
            let args = ["cat-file", "-e", commit.as_str()];
            if (repo.git.run(&repo.repo_root, &args).await).is_ok_and(|out| out.ok) {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Writes `to` in the records of every task of `from`, which is no longer there. Returns how
    /// many tasks went along.
    pub async fn move_tasks(&self, from: &str, to: &Path) -> Result<usize, MandorError> {
        let no = |e: String| {
            MandorError::new(
                ErrorKind::Io,
                tr!(
                    "the tasks of the folder could not be moved along ({e})",
                    "tugas-tugas folder ini tidak bisa ikut pindah ({e})"
                ),
            )
        };
        let (Some(store), Some(data)) = (self.store.clone(), self.data_dir()) else {
            return Ok(0);
        };
        let new = folder_text(to);
        let old = from.to_string();
        let ids = store
            .call(move |s| Some(s.tasks_in(&old)))
            .await
            .unwrap_or_else(|| Ok(vec![]))
            .map_err(|e| no(e.to_string()))?;
        let repo = worktree::locate(self.host(), data, to).await.ok();
        let _lock = ApplyLock::take(data).await?;
        for id in &ids {
            let Some(run_dir) = self.run_dir_of(id) else {
                continue;
            };
            if let Some(mut spec) = self.load_spec(id) {
                spec.cwd.clone_from(&new);
                write_json(&run_dir.join("spec.json"), &spec)?;
            }
            let Some(mut w) = safe::load(&run_dir) else {
                continue;
            };
            let root = match &repo {
                // At another place in its repository the paths of the changes would not fit.
                Some(r) if r.prefix == w.prefix => r.repo_root.clone(),
                None if Path::new(&w.repo_root) == Path::new(from) => PathBuf::from(&new),
                _ => continue,
            };
            w.repo_root = root.to_string_lossy().into_owned();
            safe::save(&run_dir, &w)?;
        }
        // Last: until here nothing has changed for a task that is looked up by its folder, so a
        // second try finds them all again.
        let (old, new) = (from.to_string(), new);
        store
            .call(move |s| Some(s.move_tasks(&old, &new)))
            .await
            .unwrap_or(Ok(()))
            .map_err(|e| no(e.to_string()))?;
        Ok(ids.len())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::{Action, DATA_DIR_VAR, PATCH_FILE};
    use mandor_adapters::HostEnv;
    use mandor_core::write::{ApplyMode, ApplyState, ChangeKind, FileDiff, WriteOutcome};

    fn git(dir: &Path, args: &[&str]) -> Vec<u8> {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        out.stdout
    }

    #[tokio::test]
    async fn a_renamed_folder_keeps_its_tasks_and_changes_that_wait_still_fit() {
        let data = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let old = home.path().join("shop");
        std::fs::create_dir(&old).unwrap();
        git(&old, &["init", "-q", "-b", "main"]);
        git(&old, &["config", "core.autocrlf", "false"]);
        std::fs::write(old.join("a.txt"), "one\n").unwrap();
        git(&old, &["add", "-A"]);
        git(&old, &["commit", "-qm", "start"]);
        std::fs::write(old.join("a.txt"), "two\n").unwrap();
        let patch = git(&old, &["diff", "--binary"]);
        let base = String::from_utf8(git(&old, &["rev-parse", "HEAD"])).unwrap();
        git(&old, &["checkout", "-q", "a.txt"]);

        let mut vars: Vec<(String, String)> = ["PATH", "SystemRoot", "SYSTEMROOT", "PATHEXT"]
            .iter()
            .filter_map(|k| Some((k.to_string(), std::env::var(k).ok()?)))
            .collect();
        vars.push((
            DATA_DIR_VAR.into(),
            data.path().to_string_lossy().into_owned(),
        ));
        let runner = Runner::new(HostEnv::from_pairs(vars));
        let task = runner.prepare(crate::tests::request("Say two", old.clone()));
        let id = task.task_id().to_string();
        let run_dir = runner.run_dir_of(&id).unwrap();
        std::fs::write(run_dir.join(PATCH_FILE), patch).unwrap();
        let from = folder_text(&old);
        let w = WriteOutcome {
            schema: "mandor.write.v1".into(),
            apply_mode: ApplyMode::Manual,
            state: ApplyState::Pending,
            held: None,
            scope: vec![],
            base: base.trim().into(),
            repo_root: from.clone(),
            prefix: String::new(),
            files: vec![FileDiff {
                path: "a.txt".into(),
                change: ChangeKind::Modified,
                in_scope: true,
                additions: Some(1),
                deletions: Some(1),
            }],
            left_out: vec![],
            accept: None,
            setup: None,
            updated_at: None,
            note: None,
            conflicts: vec![],
            committed: None,
        };
        safe::save(&run_dir, &w).unwrap();

        let new = home.path().join("shop 2027");
        std::fs::rename(&old, &new).unwrap();
        assert_eq!(runner.git_state(&old).await, crate::GitState::Gone);
        // A wrong folder is told apart before anything moves.
        let other = home.path().join("other");
        std::fs::create_dir(&other).unwrap();
        assert_eq!(runner.same_project(&from, &other).await, Some(false));
        git(&other, &["init", "-q"]);
        assert_eq!(runner.same_project(&from, &other).await, Some(false));
        assert_eq!(runner.same_project(&from, &new).await, Some(true));
        assert_eq!(runner.same_project("/nobody", &new).await, None);
        assert_eq!(runner.move_tasks(&from, &new).await.unwrap(), 1);

        let to = folder_text(&new);
        assert_eq!(runner.task_row(&id).unwrap().cwd, to);
        assert_eq!(runner.load_spec(&id).unwrap().cwd, to);
        runner
            .act_on_changes(&id, Action::Apply { force: false })
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(new.join("a.txt")).unwrap(), "two\n");
        // Nothing is left under the old path, so a second try has nothing to do.
        assert_eq!(runner.move_tasks(&from, &new).await.unwrap(), 0);
    }
}
