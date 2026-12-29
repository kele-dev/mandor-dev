//! "Tulis aman" (safe writes): what happened to the changes of a task that writes.
//!
//! A task that writes (`edit`, `test`) runs in its own git worktree. When the worker
//! stops, Mandor collects its changes as a patch, checks them against the task's scope,
//! runs the acceptance check, and then applies the patch to the user's folder, or keeps
//! it for the user to apply or discard. An applied patch can be undone.
//!
//! The record lives in `write.json` in the task's run folder, and a copy is kept in
//! `result.json`.

use serde::{Deserialize, Serialize};

use crate::tr;

pub const WRITE_SCHEMA: &str = "mandor.write/v0";

/// When the changes of an `edit` task reach the user's folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplyMode {
    /// Applied as soon as the scope is clean and the acceptance check passes, with undo.
    #[default]
    Auto,
    /// Kept until the user applies or discards them.
    Manual,
}

impl ApplyMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ApplyMode::Auto => "auto",
            ApplyMode::Manual => "manual",
        }
    }
}

/// Where the changes of a task stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplyState {
    /// The worker changed nothing.
    NoChanges,
    /// Waiting for the user to apply or discard (manual mode, a test task, a failed
    /// check, a worker error, or changes outside the scope).
    Pending,
    /// In the user's folder; can be undone.
    Applied,
    /// Could not be applied because the user's folder changed in the same places. Nothing
    /// was overwritten; the patch waits.
    Conflict,
    /// Thrown away by the user.
    Discarded,
    /// Applied, then taken back out with undo.
    Undone,
}

impl ApplyState {
    pub fn as_str(self) -> &'static str {
        match self {
            ApplyState::NoChanges => "no_changes",
            ApplyState::Pending => "pending",
            ApplyState::Applied => "applied",
            ApplyState::Conflict => "conflict",
            ApplyState::Discarded => "discarded",
            ApplyState::Undone => "undone",
        }
    }

    /// The patch can still be applied.
    pub fn can_apply(self) -> bool {
        matches!(
            self,
            ApplyState::Pending | ApplyState::Conflict | ApplyState::Undone
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}

/// One changed file. `path` is relative to the repository root, with `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    pub path: String,
    pub change: ChangeKind,
    pub in_scope: bool,
    /// Lines added and removed; `None` for binary files.
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
}

/// The acceptance check (`accept` command) and how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptOutcome {
    pub command: String,
    pub passed: bool,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
    /// The last lines of its output, for the window and the main CLI.
    pub output_tail: String,
}

/// Why the changes were not applied automatically, when they were not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldReason {
    ManualMode,
    TestTask,
    WorkerFailed,
    AcceptFailed,
    OutOfScope,
}

impl HoldReason {
    /// A short English reason for `mandor run`.
    pub fn explain_en(self) -> &'static str {
        match self {
            HoldReason::ManualMode => "apply is set to manual",
            HoldReason::TestTask => "changes from test tasks are never applied by themselves",
            HoldReason::WorkerFailed => "the worker did not finish well",
            HoldReason::AcceptFailed => "the accept check failed",
            HoldReason::OutOfScope => "some files are outside the scope (apply with --force)",
        }
    }

    /// A short sentence for the window, in the language of [`crate::lang`].
    pub fn explain(self) -> &'static str {
        match self {
            HoldReason::ManualMode => tr(
                "Write with approval: the changes wait for you",
                "Mode tulis dengan persetujuan: perubahan menunggu kamu",
            ),
            HoldReason::TestTask => tr(
                "Changes from the tester are not applied by themselves; apply them if you need them",
                "Perubahan dari penguji tidak diterapkan otomatis; terapkan sendiri kalau perlu",
            ),
            HoldReason::WorkerFailed => tr(
                "The agent did not finish well, so its changes are held",
                "Agen tidak selesai dengan baik, jadi perubahannya ditahan",
            ),
            HoldReason::AcceptFailed => tr(
                "The accept check failed, so the changes are held",
                "Cek accept gagal, jadi perubahannya ditahan",
            ),
            HoldReason::OutOfScope => tr(
                "Files outside the part this task may change were changed, so the changes are held",
                "Ada file di luar bagian yang boleh diubah, jadi perubahannya ditahan",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteOutcome {
    pub schema: String,
    pub apply_mode: ApplyMode,
    pub state: ApplyState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<HoldReason>,
    /// The scope the task had (normalized); empty is the whole working directory.
    pub scope: Vec<String>,
    /// Commit the worktree started from: `HEAD`, or a snapshot of your uncommitted
    /// changes (`git stash create`) and new files.
    pub base: String,
    /// The repository root and the working directory inside it (`""` for the root).
    pub repo_root: String,
    pub prefix: String,
    /// The files that count: all of them while the changes wait, the applied ones after that.
    pub files: Vec<FileDiff>,
    /// The files of the patch that the user left out when applying the rest. They wait, and
    /// undo puts them back into `files`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<FileDiff>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<AcceptOutcome>,
    /// The setup command run in the worktree before the worker (for example `npm ci`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<AcceptOutcome>,
    /// Last change of `state`, RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// What went wrong in the last apply or undo, if it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The files that kept the last apply or undo from going through: the folder changed in
    /// the same places. Empty when it failed for another reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    /// The commit of the user's branch that holds the changes, once the user saved them there.
    /// Undo in the folder does not take that commit back, so it stays here until the user
    /// saves the undoing too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed: Option<Committed>,
}

/// Changes that are saved in a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Committed {
    /// The short id.
    pub id: String,
    /// The files of the task that it holds.
    pub files: Vec<String>,
}

impl WriteOutcome {
    /// The check ran on all changes together, not on the part that is applied.
    pub fn part_unchecked(&self) -> bool {
        self.accept.is_some() && !self.left_out.is_empty()
    }

    pub fn out_of_scope(&self) -> Vec<&str> {
        self.files
            .iter()
            .filter(|f| !f.in_scope)
            .map(|f| f.path.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_json() {
        let w = WriteOutcome {
            schema: WRITE_SCHEMA.into(),
            apply_mode: ApplyMode::Auto,
            state: ApplyState::Applied,
            held: None,
            scope: vec!["src".into()],
            base: "abc".into(),
            repo_root: "/r".into(),
            prefix: String::new(),
            left_out: vec![],
            files: vec![FileDiff {
                path: "src/a.rs".into(),
                change: ChangeKind::Modified,
                in_scope: true,
                additions: Some(2),
                deletions: Some(1),
            }],
            accept: None,
            setup: None,
            updated_at: None,
            note: None,
            conflicts: vec![],
            committed: None,
        };
        let s = serde_json::to_string(&w).expect("json");
        assert!(s.contains("\"state\":\"applied\""));
        assert!(!s.contains("held"));
        let back: WriteOutcome = serde_json::from_str(&s).expect("parse");
        assert_eq!(back, w);
        assert!(back.out_of_scope().is_empty());
    }

    #[test]
    fn which_states_can_apply() {
        assert!(ApplyState::Pending.can_apply());
        assert!(ApplyState::Undone.can_apply());
        assert!(!ApplyState::Applied.can_apply());
        assert!(!ApplyState::Discarded.can_apply());
        assert!(!ApplyState::NoChanges.can_apply());
    }
}
