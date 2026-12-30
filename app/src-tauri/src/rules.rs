//! The folder rules: the write mode of a folder, and whether an MCP task may write in it or
//! apply its changes. Pure functions of the config and canonical paths, so they are tested
//! without Tauri.
//!
//! Paths are compared component by component, never as strings, and case-insensitively on
//! Windows. A path that cannot be resolved to a folder is never treated as one the rules
//! know, so a write there is refused.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Component, Path, PathBuf};

use mandor_core::write::{HoldReason, WriteOutcome};
use mandor_core::{ApplyMode, tr};
use mandor_runner::TaskRequest;

use crate::config::{Project, WriteMode, strip_verbatim};

// The sentences are English in both languages (the main CLI reads them); only the names
// of the window's mode and buttons follow the window.
pub(crate) fn refused_read_only() -> &'static str {
    tr(
        "this folder is read-only in Mandor (Read only); ask the user to change its write mode in the Mandor window",
        "this folder is read-only in Mandor (Baca saja); ask the user to change its write mode in the Mandor window",
    )
}

pub(crate) fn refused_user_decides() -> &'static str {
    tr(
        "the user decides about these changes in the Mandor window (Apply or Discard); do not apply them yourself",
        "the user decides about these changes in the Mandor window (Terapkan or Buang); do not apply them yourself",
    )
}

const REFUSED_UNKNOWN: &str = "Mandor cannot tell which folder this is; use its normal local path";
const REFUSED_NO_CHANGES: &str = "there are no changes of this task to apply";

/// What the rules say about one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderRules {
    /// The owner's path as stored in the config.
    pub project: Option<String>,
    pub mode: WriteMode,
    /// The check command, only when the folder is the owner itself.
    pub accept: Option<String>,
    /// The setup command, only when the folder is the owner itself.
    pub setup: Option<String>,
}

impl FolderRules {
    fn unowned() -> Self {
        Self {
            project: None,
            mode: WriteMode::Auto,
            accept: None,
            setup: None,
        }
    }
}

/// A project folder as the rules compare it: its components, canonical when it can be.
struct Entry<'a> {
    project: &'a Project,
    comps: Vec<String>,
}

fn entries(projects: &[Project]) -> Vec<Entry<'_>> {
    projects
        .iter()
        .map(|p| {
            let path = canonical(Path::new(&p.path)).unwrap_or_else(|| PathBuf::from(&p.path));
            Entry {
                project: p,
                comps: components(&path),
            }
        })
        .collect()
}

/// The canonical form of an existing path, without the `\\?\` prefix. A path whose
/// stripped form resolves to another folder (a `\\?\` name such as `ro.`, which Win32 reads
/// as `ro`) has no canonical form: the stripped path is not trusted.
pub(crate) fn canonical(path: &Path) -> Option<PathBuf> {
    let first = fs::canonicalize(path).ok()?;
    let second = fs::canonicalize(strip_verbatim(first.clone())).ok()?;
    (second == first).then(|| strip_verbatim(second))
}

fn fold(s: &str) -> String {
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s.to_string()
    }
}

/// The path as components; a root or prefix counts as one component, `..` removes one.
fn components(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut anchored = 0;
    for c in path.components() {
        match c {
            Component::Prefix(p) => {
                out.push(fold(&p.as_os_str().to_string_lossy()));
                anchored += 1;
            }
            Component::RootDir => {
                out.push("\\".to_string());
                anchored += 1;
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if out.len() > anchored {
                    out.pop();
                }
            }
            Component::Normal(s) => out.push(fold(&s.to_string_lossy())),
        }
    }
    out
}

/// A name Win32 reads as another one: a trailing dot or space is dropped, and `:` starts a
/// stream or a drive.
fn windows_unsafe_name(name: &OsStr) -> bool {
    cfg!(windows) && {
        let s = name.to_string_lossy();
        s.ends_with('.') || s.ends_with(' ') || s.contains(':')
    }
}

fn is_same_or_beneath(child: &[String], parent: &[String]) -> bool {
    child.len() >= parent.len() && &child[..parent.len()] == parent
}

fn is_unc(path: &Path) -> bool {
    path.to_string_lossy().starts_with(r"\\")
}

/// Index of the owner: the project equal to `comps`, or its nearest ancestor.
fn owner_index(entries: &[Entry], comps: &[String]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, e) in entries.iter().enumerate() {
        // Equal length means the same folder: the stricter mode owns it.
        let closer = best.is_none_or(|b| {
            let (len, other) = (e.comps.len(), entries[b].comps.len());
            len > other
                || (len == other
                    && rank(e.project.write_mode) > rank(entries[b].project.write_mode))
        });
        if closer && is_same_or_beneath(comps, &e.comps) {
            best = Some(i);
        }
    }
    best
}

/// The project the folder `cwd` belongs to, by the same rules as [`folder_rules`].
/// `None` when it is outside every project or cannot be resolved.
pub(crate) fn owner<'a>(projects: &'a [Project], cwd: &Path) -> Option<&'a Project> {
    let cwd = canonical(cwd)?;
    let entries = entries(projects);
    owner_index(&entries, &components(&cwd)).map(|i| entries[i].project)
}

fn rank(mode: WriteMode) -> u8 {
    match mode {
        WriteMode::ReadOnly => 2,
        WriteMode::Approve => 1,
        WriteMode::Auto => 0,
    }
}

fn stricter(a: WriteMode, b: WriteMode) -> WriteMode {
    if rank(b) > rank(a) { b } else { a }
}

fn rules_at(entries: &[Entry], cwd: &[String]) -> FolderRules {
    let owner = owner_index(entries, cwd);
    let mut mode = owner.map_or(WriteMode::Auto, |i| entries[i].project.write_mode);
    for e in entries {
        if e.comps.len() > cwd.len() && is_same_or_beneath(&e.comps, cwd) {
            mode = stricter(mode, e.project.write_mode);
        }
    }
    let Some(i) = owner else {
        return FolderRules {
            mode,
            ..FolderRules::unowned()
        };
    };
    let owner = &entries[i];
    let strictly_beneath = owner.comps.len() < cwd.len();
    if strictly_beneath && (owner.project.accept.is_some() || owner.project.setup.is_some()) {
        mode = stricter(mode, WriteMode::Approve);
    }
    let at_owner = !strictly_beneath;
    FolderRules {
        project: Some(owner.project.path.clone()),
        mode,
        accept: at_owner.then(|| owner.project.accept.clone()).flatten(),
        setup: at_owner.then(|| owner.project.setup.clone()).flatten(),
    }
}

/// The write mode and owner of `cwd`, which must be canonical.
pub(crate) fn folder_rules(projects: &[Project], cwd: &Path) -> FolderRules {
    rules_at(&entries(projects), &components(cwd))
}

/// Holds a task to the limits of its folder. The caller may ask for less, never for more.
fn cap(req: &mut TaskRequest, owner: &Project) {
    req.spending.restrict(owner.spending);
    if let Some(minutes) = owner.limit_minutes {
        let t = &mut req.timeouts;
        t.total_ms = t.total_ms.min(u64::from(minutes) * 60 * 1000);
        t.idle_ms = t.idle_ms.min(t.total_ms);
    }
    if let Some(budget) = owner.budget_usd {
        req.budget_usd = Some(req.budget_usd.map_or(budget, |b| b.min(budget)));
    }
}

/// Decides whether a task may run in its folder, and sets what the worker gets from the
/// rules: the canonical `cwd`, the limits, the apply mode, `accept` and `setup`.
pub(crate) fn admit(projects: &[Project], req: &mut TaskRequest) -> Result<FolderRules, String> {
    let writes = !req.kind.is_read_only();
    let Some(cwd) = req.cwd.as_deref().and_then(canonical) else {
        if writes {
            return Err(REFUSED_UNKNOWN.into());
        }
        req.accept = None;
        req.setup = None;
        return Ok(FolderRules::unowned());
    };
    let entries = entries(projects);
    let comps = components(&cwd);
    let rules = rules_at(&entries, &comps);
    if writes && rules.project.is_none() && is_unc(&cwd) {
        return Err(REFUSED_UNKNOWN.into());
    }
    req.cwd = Some(cwd);
    if let Some(i) = owner_index(&entries, &comps) {
        cap(req, entries[i].project);
    }
    if !writes {
        req.accept = None;
        req.setup = None;
        return Ok(FolderRules {
            accept: None,
            setup: None,
            ..rules
        });
    }
    match rules.mode {
        WriteMode::ReadOnly => return Err(refused_read_only().into()),
        WriteMode::Approve => req.apply = ApplyMode::Manual,
        WriteMode::Auto => {}
    }
    req.accept = rules.accept.clone();
    req.setup = rules.setup.clone();
    Ok(rules)
}

/// Decides whether the changes of a task may be applied to its folder, with or without
/// `force`.
pub(crate) fn may_apply(
    projects: &[Project],
    outcome: Option<&WriteOutcome>,
) -> Result<(), String> {
    let Some(w) = outcome else {
        return Err(REFUSED_NO_CHANGES.into());
    };
    let root = PathBuf::from(&w.repo_root);
    let Some(cwd) = canonical(&root.join(&w.prefix)) else {
        return Err(REFUSED_UNKNOWN.into());
    };
    let entries = entries(projects);
    let cwd_comps = components(&cwd);
    let rules = rules_at(&entries, &cwd_comps);
    if rules.project.is_none() && is_unc(&cwd) {
        return Err(REFUSED_UNKNOWN.into());
    }
    match rules.mode {
        WriteMode::ReadOnly => return Err(refused_read_only().into()),
        WriteMode::Approve => return Err(refused_user_decides().into()),
        WriteMode::Auto => {}
    }
    if matches!(
        w.held,
        Some(HoldReason::AcceptFailed | HoldReason::WorkerFailed)
    ) {
        return Err(refused_user_decides().into());
    }
    let owner = owner_index(&entries, &cwd_comps);
    for file in &w.files {
        let comps = file_components(&root, &file.path)?;
        if owner_index(&entries, &comps) != owner {
            return Err(refused_user_decides().into());
        }
    }
    Ok(())
}

/// The components of a changed file. `rel` is relative to `repo_root`. The file may not
/// exist yet, so the nearest existing ancestor is resolved and the rest is appended.
fn file_components(root: &Path, rel: &str) -> Result<Vec<String>, String> {
    let rel = Path::new(rel);
    if !rel.components().all(|c| match c {
        Component::Normal(name) => !windows_unsafe_name(name),
        Component::CurDir => true,
        _ => false,
    }) {
        return Err(refused_user_decides().into());
    }
    let mut existing = root.join(rel);
    let mut missing: Vec<OsString> = Vec::new();
    loop {
        if let Some(found) = canonical(&existing) {
            let full = missing.iter().rev().fold(found, |acc, name| acc.join(name));
            return Ok(components(&full));
        }
        let Some(name) = existing.file_name().map(OsStr::to_os_string) else {
            return Err(REFUSED_UNKNOWN.into());
        };
        missing.push(name);
        existing.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandor_core::write::{ChangeKind, FileDiff, WRITE_SCHEMA};
    use mandor_core::{ApplyState, AuthMode, CliId, TaskKind, Timeouts};
    use mandor_store::Origin;

    fn canon(path: &Path) -> PathBuf {
        strip_verbatim(fs::canonicalize(path).expect("canonicalize"))
    }

    fn project(path: &Path, write_mode: WriteMode) -> Project {
        Project {
            path: path.to_string_lossy().into_owned(),
            team_id: None,
            last_opened_unix: 0,
            write_mode,
            accept: None,
            setup: None,
            picture: None,
            try_out: None,
            mandor_json_seen: None,
            limit_minutes: None,
            spending: Default::default(),
            budget_usd: None,
            rounds: None,
            topic_unix: None,
            notes: vec![],
        }
    }

    fn with_commands(mut p: Project) -> Project {
        p.accept = Some("cargo test".into());
        p.setup = Some("npm ci".into());
        p
    }

    fn request(cwd: Option<PathBuf>, kind: TaskKind) -> TaskRequest {
        TaskRequest {
            goal: "goal".into(),
            kind,
            cli: CliId::Claude,
            model: None,
            effort: None,
            auth: AuthMode::Subscription,
            cwd,
            timeouts: Timeouts::default(),
            origin: Origin::Mcp,
            allow_experimental: false,
            scope: Vec::new(),
            accept: Some("client accept".into()),
            apply: ApplyMode::Auto,
            setup: Some("client setup".into()),
            route: None,
            spending: Default::default(),
            budget_usd: None,
            context: vec![],
            role: None,
            provider: None,
        }
    }

    fn outcome(
        root: &Path,
        prefix: &str,
        files: &[&str],
        held: Option<HoldReason>,
    ) -> WriteOutcome {
        WriteOutcome {
            schema: WRITE_SCHEMA.into(),
            left_out: vec![],
            apply_mode: ApplyMode::Auto,
            state: ApplyState::Pending,
            held,
            scope: Vec::new(),
            base: "HEAD".into(),
            repo_root: root.to_string_lossy().into_owned(),
            prefix: prefix.into(),
            files: files
                .iter()
                .map(|f| FileDiff {
                    path: (*f).into(),
                    change: ChangeKind::Modified,
                    in_scope: true,
                    additions: Some(1),
                    deletions: Some(0),
                })
                .collect(),
            accept: None,
            setup: None,
            updated_at: None,
            note: None,
            conflicts: vec![],
            committed: None,
        }
    }

    #[test]
    fn folder_rules_match_exact_sub_and_sibling() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let a = base.join("a");
        let ab = base.join("ab");
        fs::create_dir_all(a.join("sub")).expect("dirs");
        fs::create_dir_all(&ab).expect("dirs");
        let projects = [with_commands(project(&a, WriteMode::Approve))];
        let stored = a.to_string_lossy().into_owned();

        let exact = folder_rules(&projects, &a);
        assert_eq!(exact.project.as_deref(), Some(stored.as_str()));
        assert_eq!(exact.mode, WriteMode::Approve);
        assert_eq!(exact.accept.as_deref(), Some("cargo test"));
        assert_eq!(exact.setup.as_deref(), Some("npm ci"));

        let sub = folder_rules(&projects, &a.join("sub"));
        assert_eq!(sub.project.as_deref(), Some(stored.as_str()));
        assert_eq!(sub.accept, None);
        assert_eq!(sub.setup, None);

        // `C:\a` is not a parent of `C:\ab`.
        assert_eq!(folder_rules(&projects, &ab), FolderRules::unowned());
    }

    #[test]
    fn parent_of_read_only_folder_is_read_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let ro = base.join("ro");
        fs::create_dir_all(ro.join("deep")).expect("dirs");
        let projects = [project(&ro, WriteMode::ReadOnly)];

        assert_eq!(folder_rules(&projects, &base).mode, WriteMode::ReadOnly);
        assert_eq!(folder_rules(&projects, &base).project, None);

        let mut edit = request(Some(base.clone()), TaskKind::Edit);
        assert_eq!(
            admit(&projects, &mut edit).expect_err("refused"),
            refused_read_only()
        );
        let mut review = request(Some(base.clone()), TaskKind::Review);
        assert!(admit(&projects, &mut review).is_ok());
        assert_eq!(review.accept, None);
        assert_eq!(review.setup, None);
    }

    #[test]
    fn subfolder_of_accept_folder_is_approve_without_commands() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let p = base.join("p");
        let sub = p.join("sub");
        fs::create_dir_all(&sub).expect("dirs");
        let projects = [with_commands(project(&p, WriteMode::Auto))];

        assert_eq!(folder_rules(&projects, &sub).mode, WriteMode::Approve);

        let mut req = request(Some(sub.clone()), TaskKind::Edit);
        let rules = admit(&projects, &mut req).expect("admitted");
        assert_eq!(rules.mode, WriteMode::Approve);
        assert_eq!(req.apply, ApplyMode::Manual);
        assert_eq!(req.accept, None);
        assert_eq!(req.setup, None);
        assert_eq!(req.cwd, Some(sub));
    }

    #[test]
    fn spending_guard_mcp_may_only_tighten_the_folders_choice() {
        use mandor_core::SpendingMode;
        let dir = tempfile::tempdir().expect("tempdir");
        let mut folder = project(dir.path(), WriteMode::Auto);
        folder.spending = SpendingMode::AskBeforePaid;
        let mut req = request(Some(dir.path().to_owned()), TaskKind::Review);
        req.spending = SpendingMode::KnownCostOnly.into();
        admit(&[folder], &mut req).expect("admitted");
        assert!(req.spending.needs_consent(AuthMode::ApiKey));
        assert!(
            req.spending
                .check(CliId::Codex, AuthMode::ApiKey, false, || false)
                .is_err()
        );
    }

    #[test]
    fn admit_holds_a_task_to_the_limits_of_its_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let p = base.join("p");
        let sub = p.join("sub");
        fs::create_dir_all(&sub).expect("dirs");
        let mut owner = project(&p, WriteMode::Auto);
        owner.limit_minutes = Some(3);
        owner.budget_usd = Some(2.0);
        let projects = [owner];

        let mut explore = request(Some(sub.clone()), TaskKind::Explore);
        admit(&projects, &mut explore).expect("admitted");
        assert_eq!(explore.timeouts.total_ms, 180_000);
        assert_eq!(explore.timeouts.idle_ms, 180_000);
        assert_eq!(explore.budget_usd, Some(2.0));

        let mut edit = request(Some(sub.clone()), TaskKind::Edit);
        edit.timeouts.total_ms = 60_000;
        edit.timeouts.idle_ms = 30_000;
        edit.budget_usd = Some(0.5);
        admit(&projects, &mut edit).expect("admitted");
        assert_eq!(edit.timeouts.total_ms, 60_000);
        assert_eq!(edit.timeouts.idle_ms, 30_000);
        assert_eq!(edit.budget_usd, Some(0.5));

        let mut over = request(Some(sub), TaskKind::Edit);
        over.budget_usd = Some(9.0);
        admit(&projects, &mut over).expect("admitted");
        assert_eq!(over.budget_usd, Some(2.0));

        let outside = base.join("outside");
        fs::create_dir_all(&outside).expect("dirs");
        let mut other = request(Some(outside.clone()), TaskKind::Explore);
        let fresh = request(Some(outside), TaskKind::Explore);
        admit(&projects, &mut other).expect("admitted");
        assert_eq!(other.timeouts.total_ms, fresh.timeouts.total_ms);
        assert_eq!(other.timeouts.idle_ms, fresh.timeouts.idle_ms);
        assert_eq!(other.budget_usd, fresh.budget_usd);
    }

    #[cfg(windows)]
    #[test]
    fn admit_ignores_letter_case_and_verbatim_prefix() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let a = base.join("a");
        fs::create_dir_all(&a).expect("dirs");
        let upper = PathBuf::from(a.to_string_lossy().to_uppercase());
        let projects = [project(&upper, WriteMode::Approve)];

        let verbatim = format!(r"\\?\{}", a.to_string_lossy().to_lowercase());
        let mut req = request(Some(PathBuf::from(verbatim)), TaskKind::Edit);
        let rules = admit(&projects, &mut req).expect("admitted");
        assert_eq!(req.cwd, Some(a.clone()));
        assert_eq!(rules.mode, WriteMode::Approve);
        assert!(rules.project.is_some());
    }

    #[test]
    fn admit_resolves_dot_dot() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let a = base.join("a");
        let ab = base.join("ab");
        fs::create_dir_all(&a).expect("dirs");
        fs::create_dir_all(&ab).expect("dirs");
        let projects = [project(&a, WriteMode::ReadOnly)];

        let mut req = request(Some(ab.join("..").join("a")), TaskKind::Edit);
        assert_eq!(
            admit(&projects, &mut req).expect_err("refused"),
            refused_read_only()
        );
        let mut review = request(Some(ab.join("..").join("a")), TaskKind::Review);
        admit(&projects, &mut review).expect("admitted");
        assert_eq!(review.cwd, Some(a));
    }

    #[cfg(windows)]
    #[test]
    fn admit_resolves_junction() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let target = base.join("target");
        fs::create_dir_all(&target).expect("dirs");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J", "link", "target"])
            .current_dir(&base)
            .status()
            .expect("run mklink");
        assert!(status.success(), "mklink /J failed");
        let projects = [project(&target, WriteMode::ReadOnly)];

        let mut req = request(Some(base.join("link")), TaskKind::Edit);
        assert_eq!(
            admit(&projects, &mut req).expect_err("refused"),
            refused_read_only()
        );
        let mut review = request(Some(base.join("link")), TaskKind::Review);
        admit(&projects, &mut review).expect("admitted");
        assert_eq!(review.cwd, Some(target));
    }

    #[test]
    fn admit_refuses_unknown_folder_for_writes_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let missing = base.join("missing");
        let projects: [Project; 0] = [];

        let mut edit = request(Some(missing.clone()), TaskKind::Edit);
        assert_eq!(
            admit(&projects, &mut edit).expect_err("refused"),
            REFUSED_UNKNOWN
        );
        let mut none = request(None, TaskKind::Test);
        assert_eq!(
            admit(&projects, &mut none).expect_err("refused"),
            REFUSED_UNKNOWN
        );

        let mut review = request(Some(missing.clone()), TaskKind::Review);
        let rules = admit(&projects, &mut review).expect("admitted");
        assert_eq!(rules, FolderRules::unowned());
        assert_eq!(review.cwd, Some(missing));
        assert_eq!(review.accept, None);
        assert_eq!(review.setup, None);
    }

    #[cfg(windows)]
    #[test]
    fn admit_refuses_unc_path_without_owner() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let text = base.to_string_lossy().into_owned();
        // `C:\Users\...` becomes `\\localhost\C$\Users\...`.
        let unc = format!(r"\\localhost\{}$\{}", &text[..1], &text[3..]);
        if fs::canonicalize(&unc).is_err() {
            eprintln!("skipped: {unc} is not reachable");
            return;
        }
        let projects: [Project; 0] = [];

        let mut edit = request(Some(PathBuf::from(&unc)), TaskKind::Edit);
        assert_eq!(
            admit(&projects, &mut edit).expect_err("refused"),
            REFUSED_UNKNOWN
        );
        let mut review = request(Some(PathBuf::from(&unc)), TaskKind::Review);
        admit(&projects, &mut review).expect("admitted");
    }

    #[test]
    fn may_apply_refuses_without_record_or_unknown_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let projects: [Project; 0] = [];

        assert_eq!(
            may_apply(&projects, None).expect_err("refused"),
            REFUSED_NO_CHANGES
        );
        let missing = outcome(&base.join("missing"), "", &["a.rs"], None);
        assert_eq!(
            may_apply(&projects, Some(&missing)).expect_err("refused"),
            REFUSED_UNKNOWN
        );
    }

    #[test]
    fn may_apply_refuses_held_and_non_auto_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let auto = [project(&base, WriteMode::Auto)];
        let approve = [project(&base, WriteMode::Approve)];
        let read_only = [project(&base, WriteMode::ReadOnly)];

        for held in [HoldReason::AcceptFailed, HoldReason::WorkerFailed] {
            let w = outcome(&base, "", &["a.rs"], Some(held));
            assert_eq!(
                may_apply(&auto, Some(&w)).expect_err("refused"),
                refused_user_decides()
            );
        }
        // Changes outside the scope in an Auto folder pass; the runner still asks for force.
        let out_of_scope = outcome(&base, "", &["a.rs"], Some(HoldReason::OutOfScope));
        may_apply(&auto, Some(&out_of_scope)).expect("allowed");

        let w = outcome(&base, "", &["a.rs"], None);
        assert_eq!(
            may_apply(&approve, Some(&w)).expect_err("refused"),
            refused_user_decides()
        );
        assert_eq!(
            may_apply(&read_only, Some(&w)).expect_err("refused"),
            refused_read_only()
        );
    }

    #[test]
    fn may_apply_refuses_file_in_nested_project_with_empty_prefix() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let nested = base.join("nested");
        fs::create_dir_all(&nested).expect("dirs");
        let projects = [
            project(&base, WriteMode::Auto),
            project(&nested, WriteMode::Auto),
        ];

        let inside = outcome(&base, "", &["nested/x.rs"], None);
        assert_eq!(
            may_apply(&projects, Some(&inside)).expect_err("refused"),
            refused_user_decides()
        );
        let renamed = outcome(&base, "", &["nested/new/y.rs"], None);
        assert_eq!(
            may_apply(&projects, Some(&renamed)).expect_err("refused"),
            refused_user_decides()
        );
        let own = outcome(&base, "", &["y.rs", "other/z.rs"], None);
        may_apply(&projects, Some(&own)).expect("allowed");
    }

    #[test]
    fn may_apply_refuses_file_in_nested_project_with_prefix() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let app = base.join("app");
        let nested = app.join("nested");
        fs::create_dir_all(&nested).expect("dirs");
        let projects = [
            project(&app, WriteMode::Auto),
            project(&nested, WriteMode::Auto),
        ];

        let inside = outcome(&base, "app", &["app/nested/x.rs"], None);
        assert_eq!(
            may_apply(&projects, Some(&inside)).expect_err("refused"),
            refused_user_decides()
        );
        let own = outcome(&base, "app", &["app/y.rs"], None);
        may_apply(&projects, Some(&own)).expect("allowed");
    }

    #[test]
    fn may_apply_refuses_paths_that_leave_the_repository() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let projects = [project(&base, WriteMode::Auto)];

        for file in ["../outside.rs", "a/../../outside.rs"] {
            let w = outcome(&base, "", &[file], None);
            assert_eq!(
                may_apply(&projects, Some(&w)).expect_err("refused"),
                refused_user_decides(),
                "{file}"
            );
        }
        let absolute = base.join("abs.rs").to_string_lossy().into_owned();
        let w = outcome(&base, "", &[absolute.as_str()], None);
        assert_eq!(
            may_apply(&projects, Some(&w)).expect_err("refused"),
            refused_user_decides()
        );
    }

    #[cfg(windows)]
    #[test]
    fn may_apply_refuses_names_win32_reads_as_another() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let projects = [project(&base, WriteMode::Auto)];

        let w = outcome(&base, "", &["nested./x.rs"], None);
        assert_eq!(
            may_apply(&projects, Some(&w)).expect_err("refused"),
            refused_user_decides()
        );
    }

    #[cfg(windows)]
    #[test]
    fn admit_refuses_verbatim_name_with_trailing_dot() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let ro = base.join("ro");
        fs::create_dir_all(&ro).expect("dirs");
        // `ro.` is a sibling only a `\\?\` path can name; Win32 reads it as `ro`.
        let dotted = PathBuf::from(format!(r"\\?\{}.", ro.to_string_lossy()));
        fs::create_dir(&dotted).expect("create ro. through the verbatim path");
        let projects = [project(&ro, WriteMode::ReadOnly)];

        let mut edit = request(Some(dotted.clone()), TaskKind::Edit);
        let refused = admit(&projects, &mut edit).expect_err("refused");
        // Remove it through the same path: a temp folder cannot delete it otherwise.
        fs::remove_dir(&dotted).expect("remove ro. through the verbatim path");
        assert_eq!(refused, REFUSED_UNKNOWN);
    }

    #[test]
    fn same_folder_twice_takes_the_stricter_mode() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = canon(dir.path());
        let p = base.join("p");
        fs::create_dir_all(&p).expect("dirs");

        for [first, second] in [
            [WriteMode::Auto, WriteMode::ReadOnly],
            [WriteMode::ReadOnly, WriteMode::Auto],
        ] {
            let projects = [project(&p, first), project(&p, second)];
            assert_eq!(folder_rules(&projects, &p).mode, WriteMode::ReadOnly);
        }
    }
}
