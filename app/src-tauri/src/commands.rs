//! Commands the window calls with `invoke`. They return plain JSON-friendly data and
//! never secrets: worker detection checks that a key variable is set or a key is
//! stored, never its value, and no command returns a key.

use std::path::PathBuf;
use std::sync::Arc;

use mandor_adapters::HostEnv;
use mandor_core::CliId;
use mandor_core::policy::POLICY_CHECKED_ON;
use mandor_core::project_file::{self, ProjectFile};
use mandor_core::prompt::without_result_block;
use mandor_core::provider::ProviderApi;
use mandor_core::team::{self, Helper, Role, Team, TeamIssue, Template};
use mandor_core::write::WriteOutcome;
use mandor_core::{set_lang, tr};
use mandor_runner::Action;
use mandor_runner::{UsagePeriod, UsageReport, WorkersReport};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::AppState;
use crate::check;
use crate::config::{self, AppConfig, ConfigWarning, NoteBy, Project, Settings, WriteMode};
use crate::detect::{self, Detection, ModelChoice};
use crate::engine::{self, Counts, TaskInfo, TaskOptions};
use crate::keys::{self, Credentials, KeyStatus};
use crate::providers::{self, ProviderInput, ProviderView};
use crate::tray;

#[derive(Debug, Serialize)]
pub(crate) struct AppInfo {
    version: &'static str,
    /// Mandor's data folder, shared with the `mandor` CLI.
    data_dir: Option<String>,
    policy_checked_on: String,
    policy_expires_in_days: i64,
    /// Why `state.db` or `app.json` is not in use, if it is not.
    warnings: Vec<String>,
    settings: Settings,
    /// Whether API keys can be stored in Credential Manager on this system.
    key_store: bool,
}

fn policy_expiry_warning(days_left: i64) -> Option<String> {
    if days_left > mandor_core::policy::POLICY_WARN_BEFORE_DAYS {
        return None;
    }
    Some(if days_left > 1 {
        tr!(
            "The ToS policy table (checked {POLICY_CHECKED_ON}) expires in {days_left} days. Update Mandor to keep subscription mode enabled.",
            "Tabel aturan penyedia (dicek {POLICY_CHECKED_ON}) kedaluwarsa dalam {days_left} hari. Perbarui Mandor agar mode langganan tetap aktif."
        )
    } else if days_left == 1 {
        tr!(
            "The ToS policy table (checked {POLICY_CHECKED_ON}) expires in 1 day. Update Mandor to keep subscription mode enabled.",
            "Tabel aturan penyedia (dicek {POLICY_CHECKED_ON}) kedaluwarsa dalam 1 hari. Perbarui Mandor agar mode langganan tetap aktif."
        )
    } else if days_left == 0 {
        tr!(
            "The ToS policy table (checked {POLICY_CHECKED_ON}) expires after today. Update Mandor to keep subscription mode enabled.",
            "Tabel aturan penyedia (dicek {POLICY_CHECKED_ON}) kedaluwarsa setelah hari ini. Perbarui Mandor agar mode langganan tetap aktif."
        )
    } else {
        tr!(
            "The ToS policy table (checked {POLICY_CHECKED_ON}) has expired. Subscription mode is off until Mandor is updated.",
            "Tabel aturan penyedia (dicek {POLICY_CHECKED_ON}) sudah kedaluwarsa. Mode langganan dimatikan sampai Mandor diperbarui."
        )
    })
}

#[tauri::command]
pub(crate) fn app_info(state: State<'_, AppState>) -> AppInfo {
    let runner = state.engine.runner();
    let policy_expires_in_days =
        mandor_core::policy::days_until_expiry(mandor_core::date::Ymd::today_utc());
    let mut warnings: Vec<String> = runner
        .store_warning()
        .map(str::to_string)
        .into_iter()
        .collect();
    warnings.extend(state.config_warning.as_ref().map(ConfigWarning::text));
    warnings.extend(state.pipe.warning());
    warnings.extend(policy_expiry_warning(policy_expires_in_days));
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        data_dir: runner.data_dir().map(|p| p.to_string_lossy().into_owned()),
        policy_checked_on: POLICY_CHECKED_ON.to_string(),
        policy_expires_in_days,
        warnings,
        settings: state.config().settings.clone(),
        key_store: keys::supported(),
    }
}

/// Which worker CLIs are installed and which login modes the ToS table allows. It runs
/// on a blocking thread because it searches PATH and opens `state.db`.
#[tauri::command]
pub(crate) async fn workers_report(state: State<'_, AppState>) -> Result<WorkersReport, String> {
    let runner = state.engine.runner();
    tauri::async_runtime::spawn_blocking(move || runner.workers_report())
        .await
        .map_err(|e| e.to_string())
}

/// Token usage per model over a period: all time when `days` is absent, otherwise the
/// last `days` days. It runs on a blocking thread because it opens `state.db`.
#[tauri::command]
pub(crate) async fn usage_report(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Result<UsageReport, String> {
    let runner = state.engine.runner();
    let period = match days {
        None => UsagePeriod::All,
        Some(n) => UsagePeriod::LastDays(n),
    };
    tauri::async_runtime::spawn_blocking(move || runner.usage_report(period))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

/// How much of the Codex plan is used, by its own answer. `None` when no team uses that login:
/// then Codex is not even started.
#[tauri::command]
pub(crate) async fn codex_limits(
    state: State<'_, AppState>,
) -> Result<Option<Vec<crate::limits::Window>>, String> {
    if !crate::limits::uses_subscription(&state.config()) {
        return Ok(None);
    }
    crate::limits::read(&state.engine.runner()).await.map(Some)
}

/// The first-run check: the workers report plus versions and saved-login hints.
#[tauri::command]
pub(crate) async fn detect(state: State<'_, AppState>) -> Result<Detection, String> {
    if detect::find_program_folders() {
        // The runner took its PATH when it was made.
        state.engine.reload(&state.config());
    }
    let runner = state.engine.runner();
    Ok(detect::detect(&runner).await)
}

/// The models a CLI can run, for the team editor's model list.
#[tauri::command]
pub(crate) async fn list_models(
    state: State<'_, AppState>,
    cli: CliId,
) -> Result<Vec<ModelChoice>, String> {
    let runner = state.engine.runner();
    detect::models(&runner, cli).await
}

#[tauri::command]
pub(crate) fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    // Before the lock: the shortcut is set on the main thread, which may wait for the settings.
    let key = state.config().settings.quick_task.clone();
    crate::quick::change(&app, key.as_deref(), settings.quick_task.as_deref())?;
    let wanted = settings.quick_task.clone();
    let saved = {
        let mut c = state.config_mut();
        let experimental_changed = c.settings.experimental != settings.experimental
            || c.settings.codex_app_server != settings.codex_app_server;
        store_settings(&mut c, settings, |c| state.save(c)).map(|()| {
            if experimental_changed {
                state.engine.reload(&c);
            }
            c.settings.clone()
        })
    };
    let saved = rollback_after_save_error(saved, || {
        crate::quick::change(&app, wanted.as_deref(), key.as_deref())
    });
    // Also after a failed write: the menu then has the old language's texts again.
    tray::relabel(&app);
    saved
}

fn rollback_after_save_error(
    saved: Result<Settings, String>,
    rollback: impl FnOnce() -> Result<(), String>,
) -> Result<Settings, String> {
    match saved {
        Ok(settings) => Ok(settings),
        Err(err) => match rollback() {
            Ok(()) => Err(err),
            Err(rb) => {
                tracing::warn!(
                    error = %rb,
                    "failed to restore previous quick-task shortcut after settings save error"
                );
                Err(format!("{err} ({rb})"))
            }
        },
    }
}

/// Takes the new settings and their language into use and writes them. When the write
/// fails, the old settings and their language stay, as the window keeps them too.
pub(crate) fn store_settings(
    config: &mut AppConfig,
    settings: Settings,
    write: impl FnOnce(&AppConfig) -> Result<(), String>,
) -> Result<(), String> {
    let old = std::mem::replace(&mut config.settings, settings);
    set_lang(config.settings.language);
    let written = write(config);
    if written.is_err() {
        config.settings = old;
        set_lang(config.settings.language);
    }
    written
}

// ---- Tim ----

#[derive(Debug, Serialize)]
pub(crate) struct TeamsView {
    teams: Vec<Team>,
    templates: Vec<Template>,
    /// What the main agent, the writer and the checker of a new Tim can be.
    choices: team::Choices,
    /// The `@` names of each Tim's helpers, by Tim id.
    mentions: Vec<(String, Vec<String>)>,
    /// The built-in roles with their procedure, in the language of the window.
    roles: Vec<RoleView>,
}

#[derive(Debug, Serialize)]
struct RoleView {
    id: Role,
    steps: Vec<&'static str>,
}

fn role_views() -> Vec<RoleView> {
    Role::ALL
        .into_iter()
        .filter(|role| *role != Role::Custom)
        .map(|id| RoleView {
            id,
            steps: id.steps().iter().map(|(en, id)| tr(en, id)).collect(),
        })
        .collect()
}

#[tauri::command]
pub(crate) fn list_teams(state: State<'_, AppState>) -> TeamsView {
    let teams = state.config().teams.clone();
    let mentions = teams
        .iter()
        .map(|t| (t.id.clone(), team::helper_mentions(t)))
        .collect();
    TeamsView {
        teams,
        templates: team::templates(),
        choices: team::choices(engine::policy_ctx(&state.engine.runner())),
        mentions,
        roles: role_views(),
    }
}

/// Checks a Tim against the ToS table without saving it.
#[tauri::command]
pub(crate) fn check_team(state: State<'_, AppState>, team: Team) -> Vec<TeamIssue> {
    let runner = state.engine.runner();
    team::check_team(&team, runner.providers(), engine::policy_ctx(&runner))
}

/// Saves a Tim when it passes the checks; returns the saved Tim (with its id).
#[tauri::command]
pub(crate) fn save_team(state: State<'_, AppState>, mut team: Team) -> Result<Team, String> {
    team.schema = team::TEAM_SCHEMA.into();
    team.name = team.name.trim().to_string();
    for h in &mut team.helpers {
        h.agent.model = clean_model(h.agent.model.take());
        clean_custom_role(h);
    }
    team.main.model = clean_model(team.main.model.take());
    let runner = state.engine.runner();
    let issues = team::check_team(&team, runner.providers(), engine::policy_ctx(&runner));
    if !team::is_valid(&issues) {
        let first = issues
            .iter()
            .find(|i| i.severity == team::Severity::Error)
            .map(|i| i.message.clone())
            .unwrap_or_default();
        return Err(tr!(
            "The team cannot be saved yet: {first}",
            "Tim belum bisa disimpan: {first}"
        ));
    }
    if team.id.is_empty() {
        team.id = config::new_team_id();
    }
    let mut c = state.config_mut();
    c.upsert_team(team.clone());
    state.save(&c)?;
    Ok(team)
}

#[tauri::command]
pub(crate) fn delete_team(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut c = state.config_mut();
    c.delete_team(&id);
    state.save(&c)
}

/// Keeps the written role only on a helper with the custom role, with its name trimmed.
fn clean_custom_role(helper: &mut Helper) {
    if helper.role != Role::Custom {
        helper.custom = None;
    } else if let Some(custom) = helper.custom.as_mut() {
        custom.name = custom.name.trim().to_string();
    }
}

fn clean_model(m: Option<String>) -> Option<String> {
    m.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

// ---- Project folders ----

#[tauri::command]
pub(crate) fn list_projects(state: State<'_, AppState>) -> Vec<Project> {
    state.config().projects.clone()
}

/// Opens (or adds) a project folder and returns it with the Tim it used last.
#[tauri::command]
pub(crate) fn open_project(state: State<'_, AppState>, path: String) -> Result<Project, String> {
    let folder = config::canonical_folder(&path)?;
    let mut c = state.config_mut();
    let p = c
        .touch_project(&folder.to_string_lossy(), now_unix())
        .clone();
    state.save(&c)?;
    Ok(p)
}

#[tauri::command]
pub(crate) fn set_project_team(
    state: State<'_, AppState>,
    path: String,
    team_id: Option<String>,
) -> Result<(), String> {
    let mut c = state.config_mut();
    if let Some(id) = &team_id
        && c.team(id).is_none()
    {
        return Err(tr!("That team no longer exists", "Tim itu sudah tidak ada"));
    }
    c.set_project_team(&path, team_id);
    state.save(&c)
}

/// Whether the folder that the user shows looks like the one that was at `path`; `None` when no
/// task there says.
#[tauri::command]
pub(crate) async fn same_project(
    state: State<'_, AppState>,
    path: String,
    to: String,
) -> Result<Option<bool>, String> {
    listed_folder(&state, &path)?;
    let folder = config::canonical_folder(&to)?;
    let runner = state.engine.runner();
    Ok(runner.same_project(&path, &folder).await)
}

/// The user moved or renamed a folder of the list, and says where it is now. Its tasks and
/// settings go along; the files are not touched.
#[tauri::command]
pub(crate) async fn move_project(
    state: State<'_, AppState>,
    path: String,
    to: String,
) -> Result<Project, String> {
    let old = listed_folder(&state, &path)?;
    if old.is_dir() {
        return Err(tr!(
            "{path} is still there, so nothing was changed",
            "{path} masih ada di tempatnya, jadi tidak ada yang diubah"
        ));
    }
    nothing_runs(&state, &path)?;
    let folder = config::canonical_folder(&to)?;
    let new = folder.to_string_lossy().into_owned();
    // A try on a copy first: the tasks only go along when the list can take the folder.
    state.config().clone().move_project(&path, &new)?;
    let runner = state.engine.runner();
    runner
        .move_tasks(&path, &folder)
        .await
        .map_err(|e| e.message)?;
    let mut c = state.config_mut();
    let moved = c.move_project(&path, &new)?;
    state.save(&c)?;
    Ok(moved)
}

/// A task of a folder that is no longer listed would go on and change its files, with no way left
/// to see it, stop it or undo it.
fn nothing_runs(state: &AppState, project: &str) -> Result<(), String> {
    if state
        .engine
        .live_tasks()
        .iter()
        .any(|t| t.project == project)
    {
        return Err(tr!(
            "Tasks still run or wait in this folder. Stop them first",
            "Masih ada tugas yang berjalan atau antre di folder ini. Hentikan dulu"
        ));
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn forget_project(state: State<'_, AppState>, path: String) -> Result<(), String> {
    nothing_runs(&state, &path)?;
    let mut c = state.config_mut();
    c.forget_project(&path);
    state.save(&c)
}

// ---- Tasks ----

/// The model and effort of one task only; `None` is the CLI's own default. The team stays.
#[derive(Debug, Clone, serde::Deserialize)]
pub(crate) struct Tune {
    model: Option<String>,
    effort: Option<mandor_core::Effort>,
}

impl Tune {
    fn apply(self, team: &mut Team, mention: &str) {
        if let Some(mandor_core::team::Target::Helper(i)) =
            mandor_core::team::resolve_mention(team, mention)
            && let Some(helper) = team.helpers.get_mut(i)
        {
            helper.agent.model = self.model;
            helper.agent.effort = self.effort;
        }
    }
}

/// Sends `goal` to the agent `@mention` of the project's Tim. With `replaces` it takes the
/// place of a task that still waits in the queue; with `reply_to` the agent goes on with its
/// changes of that finished task. With `after` it waits until that running task is over.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_task(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    mention: String,
    goal: String,
    verification: Option<engine::Verification>,
    scope: Option<Vec<String>>,
    replaces: Option<String>,
    reply_to: Option<String>,
    images: Option<Vec<String>>,
    tune: Option<Tune>,
    after: Option<String>,
) -> Result<TaskInfo, String> {
    let (folder_path, mut team, options) = {
        let c = state.config();
        let p = c.project(&project).ok_or_else(config::open_folder_first)?;
        let team_id = p.team_id.clone().ok_or_else(no_team_yet)?;
        let team = c.team(&team_id).cloned().ok_or_else(team_deleted)?;
        let options = TaskOptions {
            mode: p.write_mode,
            accept: p.accept.clone(),
            setup: p.setup.clone(),
            scope: scope.unwrap_or_default(),
            verification,
            reply_to,
            images: images.unwrap_or_default(),
            after,
            limit_minutes: p.limit_minutes,
            budget_usd: p.budget_usd,
            rounds: p.rounds,
            spending: p.spending.into(),
            topic_unix: p.topic_unix.unwrap_or(0),
            notes: p.note_texts(),
        };
        (p.path.clone(), team, options)
    };
    if let Some(tune) = tune {
        tune.apply(&mut team, &mention);
    }
    state.engine.submit(
        &app,
        PathBuf::from(folder_path),
        &team,
        &mention,
        goal,
        options,
        replaces,
    )
}

/// Starts a new topic of a folder (`/new`): tasks sent from now on leave the earlier ones out.
#[tauri::command]
pub(crate) fn set_project_topic(
    state: State<'_, AppState>,
    path: String,
    at_unix: i64,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    c.set_project_topic(&path, at_unix, now_unix())?;
    state.save(&c)?;
    c.project(&path).cloned().ok_or_else(folder_gone)
}

/// Changes the notes of a folder, saves them and returns the folder.
fn change_notes(
    state: &AppState,
    path: &str,
    change: impl FnOnce(&mut AppConfig) -> Result<(), String>,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    change(&mut c)?;
    state.save(&c)?;
    c.project(path).cloned().ok_or_else(folder_gone)
}

#[tauri::command]
pub(crate) fn add_note(
    state: State<'_, AppState>,
    project: String,
    text: String,
) -> Result<Project, String> {
    let text = state.engine.runner().redact(&text);
    change_notes(&state, &project, |c| {
        c.add_note(&project, &text, NoteBy::User, now_unix())
    })
}

#[tauri::command]
pub(crate) fn edit_note(
    state: State<'_, AppState>,
    project: String,
    id: u32,
    text: String,
) -> Result<Project, String> {
    let text = state.engine.runner().redact(&text);
    change_notes(&state, &project, |c| c.edit_note(&project, id, &text))
}

#[tauri::command]
pub(crate) fn remove_note(
    state: State<'_, AppState>,
    project: String,
    id: u32,
) -> Result<Project, String> {
    change_notes(&state, &project, |c| c.remove_note(&project, id))
}

/// How many earlier answers would go along with a task sent now.
#[tauri::command]
pub(crate) async fn topic_tasks(
    state: State<'_, AppState>,
    project: String,
) -> Result<usize, String> {
    let (folder, since) = state
        .config()
        .project(&project)
        .map(|p| (PathBuf::from(&p.path), p.topic_unix.unwrap_or(0)))
        .ok_or_else(config::open_folder_first)?;
    let runner = state.engine.runner();
    tauri::async_runtime::spawn_blocking(move || {
        mandor_core::context::answered(&runner.topic_tasks(&folder, since))
    })
    .await
    .map_err(|e| e.to_string())
}

/// Sets the write mode (Shift+Tab) and the check command (`/cek`) of a folder.
#[tauri::command]
pub(crate) fn set_project_write(
    state: State<'_, AppState>,
    path: String,
    mode: WriteMode,
    accept: Option<String>,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    c.set_project_write(&path, mode, accept)?;
    state.save(&c)?;
    c.project(&path).cloned().ok_or_else(folder_gone)
}

/// Sets the setup command of a folder (`/setup`), run before the worker of a task that
/// writes.
#[tauri::command]
pub(crate) fn set_project_setup(
    state: State<'_, AppState>,
    path: String,
    setup: Option<String>,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    c.set_project_setup(&path, setup)?;
    state.save(&c)?;
    c.project(&path).cloned().ok_or_else(folder_gone)
}

/// Sets the picture command of a folder (`/picture`), run for the before and after pictures
/// of a task.
#[tauri::command]
pub(crate) fn set_project_picture(
    state: State<'_, AppState>,
    path: String,
    picture: Option<String>,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    c.set_project_picture(&path, picture)?;
    state.save(&c)?;
    c.project(&path).cloned().ok_or_else(folder_gone)
}

/// Sets the command that starts the program of a folder, for "Try it" on a change card.
#[tauri::command]
pub(crate) fn set_project_try_out(
    state: State<'_, AppState>,
    path: String,
    try_out: Option<String>,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    c.set_project_try_out(&path, try_out)?;
    state.save(&c)?;
    c.project(&path).cloned().ok_or_else(folder_gone)
}

/// Only a user action changes the folder guard. A failed save must not weaken it.
#[tauri::command]
pub(crate) fn set_project_spending(
    state: State<'_, AppState>,
    path: String,
    spending: mandor_core::SpendingMode,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    let index = c
        .projects
        .iter()
        .position(|p| config::same_path(&p.path, &path))
        .ok_or_else(config::open_folder_first)?;
    let previous = std::mem::replace(&mut c.projects[index].spending, spending);
    if let Err(e) = state.save(&c) {
        c.projects[index].spending = previous;
        return Err(e);
    }
    Ok(c.projects[index].clone())
}

/// Sets the rounds of a folder for tasks from the window (`/putaran`); `null` clears them.
#[tauri::command]
pub(crate) fn set_project_rounds(
    state: State<'_, AppState>,
    path: String,
    rounds: Option<f64>,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    c.set_project_rounds(&path, rounds)?;
    state.save(&c)?;
    c.project(&path).cloned().ok_or_else(folder_gone)
}

/// Sets the limits of a folder for tasks from the window (`/batas`, `/anggaran`);
/// `null` clears one. The minutes arrive as a plain number, so that a value that is not
/// a whole one gets our message.
#[tauri::command]
pub(crate) fn set_project_limits(
    state: State<'_, AppState>,
    path: String,
    limit_minutes: Option<f64>,
    budget_usd: Option<f64>,
) -> Result<Project, String> {
    let mut c = state.config_mut();
    c.set_project_limits(&path, limit_minutes, budget_usd)?;
    state.save(&c)?;
    c.project(&path).cloned().ok_or_else(folder_gone)
}

/// Most paths offered for one `@` completion.
const MAX_FILE_MATCHES: usize = 20;

/// Files and folders of a project folder that match `query`, for `@` in the message box.
#[tauri::command]
pub(crate) async fn project_files(
    state: State<'_, AppState>,
    project: String,
    query: String,
) -> Result<Vec<String>, String> {
    let folder = listed_folder(&state, &project)?;
    let runner = state.engine.runner();
    Ok(runner
        .project_files(&folder, &query, MAX_FILE_MATCHES)
        .await)
}

/// Whether tasks can write in a folder: git with a first commit.
#[tauri::command]
pub(crate) async fn git_state(
    state: State<'_, AppState>,
    project: String,
) -> Result<mandor_runner::GitState, String> {
    let folder = listed_folder(&state, &project)?;
    let found = state.engine.runner().git_state(&folder).await;
    // Git may have been installed after Mandor started.
    if found == mandor_runner::GitState::NoGit && detect::find_program_folders() {
        state.engine.reload(&state.config());
        return Ok(state.engine.runner().git_state(&folder).await);
    }
    Ok(found)
}

/// Makes the repository and the first commit that tasks that write need. The window has said
/// what this makes, and the user pressed the button.
#[tauri::command]
pub(crate) async fn prepare_git(
    state: State<'_, AppState>,
    project: String,
) -> Result<mandor_runner::FirstCommit, String> {
    let folder = listed_folder(&state, &project)?;
    let runner = state.engine.runner();
    runner.prepare_git(&folder).await.map_err(|e| e.message)
}

/// Lets git work in a folder that belongs to another account of this computer. The window has
/// said what that means, and the user pressed the button.
#[tauri::command]
pub(crate) async fn trust_git(state: State<'_, AppState>, project: String) -> Result<(), String> {
    let folder = listed_folder(&state, &project)?;
    let runner = state.engine.runner();
    runner.trust_git(&folder).await.map_err(|e| e.message)
}

/// The path of a folder of the list: the window cannot make git run anywhere else.
fn listed_folder(state: &AppState, project: &str) -> Result<PathBuf, String> {
    state
        .config()
        .project(project)
        .map(|p| PathBuf::from(&p.path))
        .ok_or_else(config::open_folder_first)
}

/// What files dropped on the window are for a message about `project`.
#[tauri::command]
pub(crate) async fn attach_files(
    state: State<'_, AppState>,
    project: String,
    paths: Vec<PathBuf>,
) -> Result<Vec<mandor_runner::Dropped>, String> {
    let folder = listed_folder(&state, &project)?;
    let runner = state.engine.runner();
    Ok(runner
        .dropped(&folder, paths.get(..MAX_FILE_MATCHES).unwrap_or(&paths))
        .await)
}

/// Keeps a pasted picture, sent as raw bytes, and returns its name.
#[tauri::command(async)]
pub(crate) fn attach_image(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("the picture has no bytes".into());
    };
    state.engine.runner().keep_image(bytes).map_err(|_| {
        tr!(
            "Mandor takes PNG, JPEG, GIF and WebP pictures of at most 5 MB",
            "Mandor menerima gambar PNG, JPEG, GIF, dan WebP, paling besar 5 MB"
        )
    })
}

/// The bytes of a picture that waits in the message box; empty when it is gone.
#[tauri::command(async)]
pub(crate) fn attached_image(state: State<'_, AppState>, name: String) -> tauri::ipc::Response {
    tauri::ipc::Response::new(state.engine.runner().kept_image(&name).unwrap_or_default())
}

/// The bytes of one picture of a sent message, counted from 0; empty when it is gone.
#[tauri::command(async)]
pub(crate) fn task_image(
    state: State<'_, AppState>,
    task_id: String,
    index: usize,
) -> tauri::ipc::Response {
    let image = state
        .engine
        .runner()
        .task_images(&task_id)
        .into_iter()
        .nth(index);
    tauri::ipc::Response::new(image.unwrap_or_default())
}

/// Puts the pictures of a sent message back for the message box.
#[tauri::command(async)]
pub(crate) fn attach_images_of(state: State<'_, AppState>, task_id: String) -> Vec<String> {
    state.engine.runner().keep_images_of(&task_id)
}

/// What a folder's `mandor.json` suggests, for the question in the conversation.
#[derive(Debug, Serialize)]
pub(crate) struct ProjectFileView {
    setup: Option<String>,
    check: Option<String>,
    mode: Option<String>,
    /// Why the file cannot be used; the user can only ignore it then.
    error: Option<String>,
    fingerprint: String,
}

/// Reads the folder's `mandor.json`. Nothing in it is used until the user answers.
fn read_project_file(folder: &str) -> Option<Result<ProjectFile, String>> {
    let path = PathBuf::from(folder).join(project_file::FILE_NAME);
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    if meta.len() > project_file::MAX_BYTES {
        return Some(Err(tr!(
            "larger than {} KB",
            "lebih besar dari {} KB",
            project_file::MAX_BYTES / 1024
        )));
    }
    Some(match std::fs::read_to_string(&path) {
        Ok(text) => ProjectFile::parse(&text),
        Err(e) => Err(tr!("cannot be read ({e})", "tidak bisa dibaca ({e})")),
    })
}

fn fingerprint_of(read: &Result<ProjectFile, String>) -> String {
    match read {
        Ok(f) => f.fingerprint(),
        Err(e) => format!("error: {e}"),
    }
}

/// The check that the files of an open folder name. Only read; the user decides about it.
#[tauri::command]
pub(crate) async fn check_idea(
    state: State<'_, AppState>,
    path: String,
) -> Result<Option<check::CheckIdea>, String> {
    let folder = state
        .config()
        .project(&path)
        .map(|p| PathBuf::from(&p.path))
        .ok_or_else(folder_gone)?;
    tauri::async_runtime::spawn_blocking(move || check::idea(&folder))
        .await
        .map_err(|e| e.to_string())
}

/// The folder's `mandor.json` when it suggests something the user has not answered yet.
#[tauri::command]
pub(crate) fn project_file_suggestion(
    state: State<'_, AppState>,
    path: String,
) -> Option<ProjectFileView> {
    project_file_suggestion_in(&state, &path)
}

fn project_file_suggestion_in(state: &AppState, path: &str) -> Option<ProjectFileView> {
    let (folder, seen, setup, accept, write_mode) = {
        let c = state.config();
        let p = c.project(path)?;
        (
            p.path.clone(),
            p.mandor_json_seen.clone(),
            p.setup.clone(),
            p.accept.clone(),
            p.write_mode,
        )
    };
    let read = read_project_file(&folder)?;
    let fingerprint = fingerprint_of(&read);
    if seen.as_deref() == Some(fingerprint.as_str()) {
        return None;
    }
    match read {
        Ok(f) => {
            let mode_now = serde_json::to_value(write_mode)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string));
            let same =
                |want: &Option<String>, have: &Option<String>| want.is_none() || want == have;
            if f.is_empty()
                || (same(&f.setup, &setup) && same(&f.check, &accept) && same(&f.mode, &mode_now))
            {
                return None;
            }
            Some(ProjectFileView {
                setup: f.setup,
                check: f.check,
                mode: f.mode,
                error: None,
                fingerprint,
            })
        }
        Err(error) => Some(ProjectFileView {
            setup: None,
            check: None,
            mode: None,
            error: Some(error),
            fingerprint,
        }),
    }
}

/// The user's answer to the folder's `mandor.json`: use its suggestions, or ignore this
/// version of the file. The file is read again, and a file that changed since the
/// question was shown is not used.
#[tauri::command]
pub(crate) fn answer_project_file(
    state: State<'_, AppState>,
    path: String,
    fingerprint: String,
    use_it: bool,
) -> Result<Project, String> {
    answer_project_file_in(&state, &path, fingerprint, use_it)
}

fn answer_project_file_in(
    state: &AppState,
    path: &str,
    fingerprint: String,
    use_it: bool,
) -> Result<Project, String> {
    let folder = state
        .config()
        .project(path)
        .map(|p| p.path.clone())
        .ok_or_else(config::open_folder_first)?;
    let read = read_project_file(&folder).ok_or_else(|| {
        tr!(
            "mandor.json no longer exists",
            "mandor.json sudah tidak ada"
        )
    })?;
    if fingerprint_of(&read) != fingerprint {
        return Err(tr!(
            "mandor.json changed since it was shown. Look at it again first",
            "mandor.json berubah sejak ditampilkan. Lihat lagi isinya dulu"
        ));
    }
    let file = match (&read, use_it) {
        (Ok(f), true) => Some(f),
        (Err(e), true) => {
            return Err(tr!(
                "mandor.json cannot be used: {e}",
                "mandor.json tidak bisa dipakai: {e}"
            ));
        }
        (_, false) => None,
    };
    let mut c = state.config_mut();
    c.answer_project_file(&folder, fingerprint, file)?;
    state.save(&c)?;
    c.project(&folder).cloned().ok_or_else(folder_gone)
}

/// The open folder, when it may change. Refuses a folder that is not open or is read-only.
fn writable_folder(state: &AppState, project: &str) -> Result<Project, String> {
    let folder = state
        .config()
        .project(project)
        .cloned()
        .ok_or_else(config::open_folder_first)?;
    if folder.write_mode == WriteMode::ReadOnly {
        return Err(crate::rules::refused_read_only().into());
    }
    Ok(folder)
}

/// The open folder and its own check, for the commands that run it. Only these saved commands
/// can run, never commands from a task.
fn folder_with_check(state: &AppState, project: &str) -> Result<(Project, String), String> {
    let folder = writable_folder(state, project)?;
    let check = folder.accept.clone().ok_or_else(|| {
        tr!(
            "Set the folder check with /check first",
            "Atur cek folder dengan /cek dulu"
        )
    })?;
    Ok((folder, check))
}

/// Tests waiting changes together in a private copy of the folder.
#[tauri::command]
pub(crate) async fn rehearse(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    task_ids: Vec<String>,
    expected_failure: Option<String>,
) -> Result<mandor_runner::Rehearsal, String> {
    let (folder, check) = folder_with_check(&state, &project)?;
    let mut cancel = state.engine.begin_check(&app, &folder.path)?;
    let result = state
        .engine
        .runner()
        .rehearse(
            std::path::Path::new(&folder.path),
            task_ids,
            folder.setup.as_deref(),
            &check,
            expected_failure.as_deref(),
            async {
                let _ = cancel.wait_for(|v| *v).await;
            },
        )
        .await;
    state.engine.end_check(&app, &folder.path);
    result.map_err(|e| e.message)
}

/// Looks for the applied task that the folder's check started to fail with.
#[tauri::command]
pub(crate) async fn find_culprit(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
) -> Result<mandor_runner::CulpritSearch, String> {
    let (folder, check) = folder_with_check(&state, &project)?;
    let mut cancel = state.engine.begin_check(&app, &folder.path)?;
    let result = state
        .engine
        .runner()
        .find_culprit(
            std::path::Path::new(&folder.path),
            folder.setup.as_deref(),
            &check,
            async {
                let _ = cancel.wait_for(|v| *v).await;
            },
        )
        .await;
    state.engine.end_check(&app, &folder.path);
    result.map_err(|e| e.message)
}

/// Runs the folder's check without each changed file of a task, to name the files it does not need.
#[tauri::command]
pub(crate) async fn prove_changes(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    task_id: String,
) -> Result<mandor_runner::ProofMap, String> {
    let (folder, check) = folder_with_check(&state, &project)?;
    let mut cancel = state.engine.begin_check(&app, &folder.path)?;
    let result = state
        .engine
        .runner()
        .prove_changes(
            std::path::Path::new(&folder.path),
            &task_id,
            folder.setup.as_deref(),
            &check,
            async {
                let _ = cancel.wait_for(|v| *v).await;
            },
        )
        .await;
    state.engine.end_check(&app, &folder.path);
    result.map_err(|e| e.message)
}

/// Makes the before and after pictures of a task that wrote, with the folder's picture command.
#[tauri::command]
pub(crate) async fn make_pictures(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    task_id: String,
) -> Result<Vec<String>, String> {
    let folder = writable_folder(&state, &project)?;
    let command = folder.picture.clone().ok_or_else(|| {
        tr!(
            "Set the picture command with /picture first",
            "Atur perintah gambar dengan /gambar dulu"
        )
    })?;
    let mut cancel = state.engine.begin_check(&app, &folder.path)?;
    let result = state
        .engine
        .runner()
        .make_pictures(
            std::path::Path::new(&folder.path),
            &task_id,
            folder.setup.as_deref(),
            &command,
            async {
                let _ = cancel.wait_for(|v| *v).await;
            },
        )
        .await;
    state.engine.end_check(&app, &folder.path);
    result.map_err(|e| e.message)
}

/// One program at a time, whatever the folder: two would want the same port. The name is no path.
const TRY_SLOT: &str = "\0try";

/// Runs the folder's program in a private copy with the waiting changes of a task, until it
/// ends or [`stop_try_out`]. It counts as running work, so quitting asks first.
#[tauri::command]
pub(crate) async fn try_out(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    task_id: String,
    on_event: tauri::ipc::Channel<mandor_runner::TryEvent>,
) -> Result<Option<i32>, String> {
    let folder = state
        .config()
        .project(&project)
        .cloned()
        .ok_or_else(config::open_folder_first)?;
    let command = folder.try_out.clone().ok_or_else(|| {
        tr!(
            "Write the command in the folder settings first",
            "Tulis perintahnya di Setelan folder dulu"
        )
    })?;
    let mut cancel = state.engine.begin_check(&app, TRY_SLOT)?;
    let runner = state.engine.runner();
    let ran = runner
        .try_out(
            std::path::Path::new(&folder.path),
            &task_id,
            folder.setup.as_deref(),
            &command,
            |event| {
                let _ = on_event.send(event);
            },
            async {
                let _ = cancel.wait_for(|v| *v).await;
            },
        )
        .await;
    state.engine.end_check(&app, TRY_SLOT);
    ran.map_err(|e| e.message)
}

#[tauri::command]
pub(crate) fn stop_try_out(state: State<'_, AppState>) -> bool {
    state.engine.cancel_check(TRY_SLOT)
}

/// The before or after picture of a task as raw PNG bytes; empty when there is none.
#[tauri::command]
pub(crate) async fn task_picture(
    state: State<'_, AppState>,
    task_id: String,
    after: bool,
) -> Result<tauri::ipc::Response, String> {
    let runner = state.engine.runner();
    tauri::async_runtime::spawn_blocking(move || {
        let side = if after {
            mandor_runner::Side::After
        } else {
            mandor_runner::Side::Before
        };
        tauri::ipc::Response::new(runner.picture(&task_id, side).unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn cancel_rehearsal(state: State<'_, AppState>, project: String) -> bool {
    let key = state
        .config()
        .project(&project)
        .map(|p| p.path.clone())
        .unwrap_or(project);
    state.engine.cancel_check(&key)
}

/// Largest patch sent to the window, in bytes; a bigger one is cut with a note.
const MAX_PATCH_BYTES: usize = 512 * 1024;

#[derive(Debug, Serialize)]
pub(crate) struct ChangesView {
    task_id: String,
    write: WriteOutcome,
    /// The git patch, cut at 512 KB.
    patch: String,
    patch_cut: bool,
}

/// The changes of a task that wrote, with its patch for the diff view.
#[tauri::command]
pub(crate) async fn task_changes(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Option<ChangesView>, String> {
    let runner = state.engine.runner();
    tauri::async_runtime::spawn_blocking(move || {
        let write = runner.write_record(&task_id)?;
        let mut patch = runner.patch_text(&task_id).unwrap_or_default();
        let patch_cut = patch.len() > MAX_PATCH_BYTES;
        if patch_cut {
            let mut end = MAX_PATCH_BYTES;
            while !patch.is_char_boundary(end) {
                end -= 1;
            }
            patch.truncate(end);
        }
        Some(ChangesView {
            task_id,
            write,
            patch,
            patch_cut,
        })
    })
    .await
    .map_err(|e| e.to_string())
}

/// The change records of several tasks (for the undo list), newest first.
#[tauri::command]
pub(crate) async fn changes_for(
    state: State<'_, AppState>,
    task_ids: Vec<String>,
) -> Result<Vec<(String, WriteOutcome)>, String> {
    let runner = state.engine.runner();
    tauri::async_runtime::spawn_blocking(move || {
        let mut out: Vec<(String, WriteOutcome)> = task_ids
            .into_iter()
            .take(MAX_SHOWN_TASKS)
            .filter_map(|id| runner.write_record(&id).map(|w| (id, w)))
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out
    })
    .await
    .map_err(|e| e.to_string())
}

/// Apply, discard or undo on a task's changes. `action` is `apply`, `apply_force`,
/// `undo`, `discard` or `restore`; with `files`, an apply takes only those.
#[tauri::command]
pub(crate) async fn change_action(
    state: State<'_, AppState>,
    task_id: String,
    action: String,
    files: Option<Vec<String>>,
) -> Result<WriteOutcome, String> {
    let action = match action.as_str() {
        "apply" => Action::Apply { force: false },
        "apply_force" => Action::Apply { force: true },
        "undo" => Action::Undo,
        "discard" => Action::Discard,
        "restore" => Action::Restore,
        other => return Err(tr!("unknown action {other}", "aksi {other} tidak dikenal")),
    };
    if state
        .engine
        .live_tasks()
        .iter()
        .any(|t| t.task_id == task_id)
    {
        return Err(tr!(
            "This task is still running",
            "Tugas ini masih berjalan"
        ));
    }
    let runner = state.engine.runner();
    runner
        .act_on_files(&task_id, action, files.as_deref())
        .await
        .map_err(|e| crate::engine::explain_change_error(&e))
}

/// What a commit of a task's changes would hold.
#[tauri::command]
pub(crate) async fn commit_plan(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<mandor_runner::CommitPlan, String> {
    let runner = state.engine.runner();
    let plan = runner.commit_plan(&task_id).await;
    plan.map_err(|e| crate::engine::explain_change_error(&e))
}

/// Which of these commits GitHub has, as far as git knows. Asks nobody.
#[tauri::command]
pub(crate) async fn sent_commits(
    state: State<'_, AppState>,
    project: String,
    ids: Vec<String>,
) -> Result<mandor_runner::Sent, String> {
    let folder = listed_folder(&state, &project)?;
    Ok(state.engine.runner().sent(&folder, &ids).await)
}

/// What a push would send, for the question before it.
#[tauri::command]
pub(crate) async fn push_plan(
    state: State<'_, AppState>,
    project: String,
) -> Result<mandor_runner::PushPlan, String> {
    let folder = listed_folder(&state, &project)?;
    let runner = state.engine.runner();
    runner.push_plan(&folder).await.map_err(|e| e.message)
}

/// Sends the commits that the question showed. Only the user's press of its button calls this.
#[tauri::command]
pub(crate) async fn push_commits(
    state: State<'_, AppState>,
    project: String,
    head: String,
    target: String,
    repo: String,
) -> Result<(), String> {
    let folder = listed_folder(&state, &project)?;
    let runner = state.engine.runner();
    let sent = runner.push_commits(&folder, &head, &target, &repo).await;
    sent.map_err(|e| e.message)
}

/// Takes in what is newer on GitHub, on the user's press.
#[tauri::command]
pub(crate) async fn take_newer(state: State<'_, AppState>, project: String) -> Result<(), String> {
    let folder = listed_folder(&state, &project)?;
    let runner = state.engine.runner();
    runner.take_newer(&folder).await.map_err(|e| e.message)
}

/// Tasks with the newest record of their changes.
type Records = Vec<(String, WriteOutcome)>;

/// Which of these tasks wrote something that no commit holds yet, and the records of those that
/// the user has committed by hand since the last look.
#[tauri::command]
pub(crate) async fn unsaved_changes(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(Vec<String>, Records), String> {
    let found = state.engine.runner().unsaved(&ids).await;
    Ok((found.ids, found.noted))
}

/// Saves a task's changes, or the undoing of them, in a commit of the folder's branch.
#[tauri::command]
pub(crate) async fn commit_changes(
    state: State<'_, AppState>,
    task_id: String,
    message: String,
    leave: Option<Vec<String>>,
) -> Result<WriteOutcome, String> {
    let runner = state.engine.runner();
    let leave = leave.unwrap_or_default();
    let done = runner.commit_changes(&task_id, &message, &leave).await;
    done.map_err(|e| crate::engine::explain_change_error(&e))
}

#[tauri::command]
pub(crate) fn cancel_task(state: State<'_, AppState>, task_id: String) -> bool {
    state.engine.cancel(&task_id)
}

#[tauri::command]
pub(crate) fn answer_approval(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    approval_id: String,
    decision: mandor_core::ApprovalDecision,
) -> bool {
    state.engine.answer_approval(
        &app,
        &task_id,
        mandor_core::ApprovalAnswer {
            approval_id,
            decision,
        },
    )
}

#[tauri::command]
pub(crate) async fn steer_task(
    state: State<'_, AppState>,
    task_id: String,
    text: String,
) -> Result<bool, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Ok(false);
    }
    Ok(state.engine.steer(&task_id, text).await)
}

#[tauri::command]
pub(crate) fn live_tasks(state: State<'_, AppState>) -> Vec<TaskInfo> {
    state.engine.live_tasks()
}

#[tauri::command]
pub(crate) fn counts(state: State<'_, AppState>) -> Counts {
    state.engine.counts()
}

#[tauri::command]
pub(crate) fn set_paused(app: AppHandle, state: State<'_, AppState>, paused: bool) {
    state.engine.set_paused(&app, paused);
}

/// The most tasks of one folder that the window can list: 200, and up to four times as many
/// more when that many still wait (stored.ts).
const MAX_SHOWN_TASKS: usize = 1000;

/// The whole messages of earlier tasks: the window keeps only the start of a long one.
#[tauri::command]
pub(crate) async fn task_goals(
    state: State<'_, AppState>,
    task_ids: Vec<String>,
) -> Result<Vec<(String, String)>, String> {
    let runner = state.engine.runner();
    tauri::async_runtime::spawn_blocking(move || {
        task_ids
            .into_iter()
            .take(MAX_SHOWN_TASKS)
            .filter_map(|id| Some((id.clone(), runner.load_spec(&id)?.goal)))
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}

/// The state and result of earlier tasks, for a conversation reopened later.
#[tauri::command]
pub(crate) async fn task_snapshots(
    state: State<'_, AppState>,
    task_ids: Vec<String>,
) -> Result<Vec<engine::Snapshot>, String> {
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<String> = task_ids.into_iter().take(MAX_SHOWN_TASKS).collect();
        engine.snapshots(&ids)
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub(crate) struct AnswerHit {
    task_id: String,
    line: String,
}

static ANSWER_SEARCH_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Fast pre-filter before parsing `result.json`: skips JSON decoding on plain ASCII non-matches.
fn raw_json_may_match(raw: &str, query: &str) -> bool {
    let needle = query.trim();
    if needle.is_empty() || !needle.is_ascii() || needle.contains(['\\', '"']) {
        return true;
    }
    let needle = needle.as_bytes();
    raw.as_bytes()
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn search_answers_with(
    turn: u64,
    current_gen: &std::sync::atomic::AtomicU64,
    task_ids: Vec<String>,
    query: &str,
    load_raw: impl FnMut(&str) -> Option<String>,
) -> Vec<AnswerHit> {
    let mut load_raw = load_raw;
    let mut hits = Vec::new();
    for id in task_ids.into_iter().take(5000) {
        if current_gen.load(std::sync::atomic::Ordering::Relaxed) != turn {
            return Vec::new();
        }
        let Some(raw) = load_raw(&id) else {
            continue;
        };
        if !raw_json_may_match(&raw, query) {
            continue;
        }
        let Ok(result) = serde_json::from_str::<mandor_core::WorkerResult>(&raw) else {
            continue;
        };
        let text = result
            .final_text
            .as_deref()
            .map(without_result_block)
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| result.summary.trim().to_string());
        if let Some(line) = matching_line(&text, query) {
            hits.push(AnswerHit { task_id: id, line });
        }
    }
    hits
}

/// The earlier answers that contain `query`, one matching line each, for the sidebar search.
/// A query of fewer than 3 characters finds nothing.
#[tauri::command]
pub(crate) async fn search_answers(
    state: State<'_, AppState>,
    task_ids: Vec<String>,
    query: String,
) -> Result<Vec<AnswerHit>, String> {
    let query = query.trim().to_string();
    if query.chars().count() < 3 {
        return Ok(Vec::new());
    }
    let turn = ANSWER_SEARCH_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let runner = state.engine.runner();
    tauri::async_runtime::spawn_blocking(move || {
        search_answers_with(turn, &ANSWER_SEARCH_GEN, task_ids, &query, |id| {
            runner.load_result_raw(id)
        })
    })
    .await
    .map_err(|e| e.to_string())
}

/// The first line of `text` that contains `query`, ignoring case, as a short excerpt
/// around the match. None when no line contains it.
fn matching_line(text: &str, query: &str) -> Option<String> {
    const LEAD: usize = 30;
    const MAX: usize = 160;
    fn lower(c: char) -> char {
        c.to_lowercase().next().unwrap_or(c)
    }
    let needle: Vec<char> = query.trim().chars().map(lower).collect();
    if needle.is_empty() {
        return None;
    }
    for raw in text.lines() {
        let line: Vec<char> = raw.trim().chars().collect();
        let folded: Vec<char> = line.iter().map(|&c| lower(c)).collect();
        let Some(at) = folded
            .windows(needle.len())
            .position(|w| w == needle.as_slice())
        else {
            continue;
        };
        let start = at.saturating_sub(LEAD);
        let prefix = if start > 0 { "…" } else { "" };
        let budget = MAX - prefix.chars().count();
        let end = line.len().min(start + budget);
        return Some(format!(
            "{prefix}{}",
            line[start..end].iter().collect::<String>()
        ));
    }
    None
}

/// Cancels every task and quits. The window asks first. With `end_terminals` the terminals
/// stop too; the core is stopped only when a terminal runs in it. Otherwise they go on
/// without Mandor.
#[tauri::command]
pub(crate) async fn quit_app(
    app: AppHandle,
    state: State<'_, AppState>,
    end_terminals: bool,
) -> Result<(), String> {
    {
        // No terminal starts between the flag and the stop.
        let _opening = state.terms.opening.lock().await;
        state.engine.set_closing(true);
        if end_terminals
            && state.terms.live() > state.terms.window_live()
            && let Some(home) = &state.terms.home
            && let Err(e) = home.stop().await
        {
            state.engine.set_closing(false);
            return Err(e);
        }
    }
    crate::quit_after_cancel(&app, &state.engine).await;
    Ok(())
}

// ---- API keys ----

#[tauri::command]
pub(crate) fn key_statuses() -> Vec<KeyStatus> {
    keys::statuses(&mandor_adapters::HostEnv::from_process())
}

#[tauri::command]
pub(crate) fn save_key(state: State<'_, AppState>, var: String, key: String) -> Result<(), String> {
    let c = state.config_mut();
    keys::save(&var, &key)?;
    state.engine.reload(&c);
    Ok(())
}

#[tauri::command]
pub(crate) fn delete_key(state: State<'_, AppState>, var: String) -> Result<(), String> {
    let c = state.config_mut();
    keys::delete(&var)?;
    state.engine.reload(&c);
    Ok(())
}

// ---- Custom providers ----

#[tauri::command]
pub(crate) fn list_providers(state: State<'_, AppState>) -> Vec<ProviderView> {
    let c = state.config();
    let env = HostEnv::from_process();
    c.providers
        .iter()
        .map(|p| providers::view(&c, &Credentials, &env, p))
        .collect()
}

/// Adds a provider (no `id`) or changes one. The key is stored, never returned.
#[tauri::command]
pub(crate) fn save_provider(
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
    api: ProviderApi,
    base_url: String,
    key: Option<String>,
) -> Result<ProviderView, String> {
    let mut c = state.config_mut();
    let env = HostEnv::from_process();
    let input = ProviderInput {
        id,
        name,
        api,
        base_url,
        key,
    };
    let saved = providers::save(&mut c, &Credentials, &env, input, |c| state.save(c))?;
    state.engine.reload(&c);
    Ok(providers::view(&c, &Credentials, &env, &saved))
}

#[tauri::command]
pub(crate) fn delete_provider(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut c = state.config_mut();
    let env = HostEnv::from_process();
    providers::delete(&mut c, &Credentials, &env, &id, |c| state.save(c))?;
    state.engine.reload(&c);
    Ok(())
}

#[tauri::command]
pub(crate) fn delete_provider_key(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let c = state.config_mut();
    providers::delete_key(&c, &Credentials, &id)?;
    state.engine.reload(&c);
    Ok(())
}

/// CLIs the user can turn on as experimental adapters.
#[tauri::command]
pub(crate) fn experimental_clis() -> Vec<(CliId, &'static str)> {
    CliId::ALL
        .iter()
        .filter(|c| mandor_adapters::adapter_for(**c).is_ok_and(|a| a.experimental()))
        .map(|c| (*c, c.display_name()))
        .collect()
}

pub(crate) fn no_team_yet() -> String {
    tr!(
        "This folder has no team yet. Choose or build a team first",
        "Folder ini belum punya Tim. Pilih atau susun Tim dulu"
    )
}

pub(crate) fn team_deleted() -> String {
    tr!(
        "This folder's team was deleted",
        "Tim folder ini sudah dihapus"
    )
}

pub(crate) fn folder_gone() -> String {
    tr!("the folder is gone", "folder hilang")
}

pub(crate) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{
        AppConfig, AppState, Settings, Tune, answer_project_file_in, config, matching_line,
        policy_expiry_warning, project_file, project_file_suggestion_in, raw_json_may_match,
        rollback_after_save_error, search_answers_with,
    };

    #[test]
    fn a_model_for_one_task_only_changes_the_agent_it_goes_to() {
        let mut team: mandor_core::team::Team = serde_json::from_value(serde_json::json!({
            "schema": "mandor.team/v0", "id": "t", "name": "T",
            "main": { "cli": "claude", "auth": "subscription" },
            "helpers": [
                { "role": "coder", "cli": "codex", "auth": "api_key", "model": "big", "effort": "high" },
                { "role": "reviewer", "cli": "codex", "auth": "api_key", "model": "big" },
            ],
        }))
        .unwrap();
        let names = mandor_core::team::helper_mentions(&team);
        let once = || Tune {
            model: Some("small".into()),
            effort: None,
        };
        once().apply(&mut team, &names[0]);
        once().apply(&mut team, "nobody");
        let models: Vec<_> = team
            .helpers
            .iter()
            .map(|h| h.agent.model.as_deref())
            .collect();
        assert_eq!(models, [Some("small"), Some("big")]);
        assert!(team.helpers[0].agent.effort.is_none());
    }

    #[test]
    fn matching_line_ignores_case() {
        assert_eq!(
            matching_line("Hello WORLD", "world").as_deref(),
            Some("Hello WORLD")
        );
    }

    #[test]
    fn matching_line_takes_the_first_matching_line() {
        assert_eq!(
            matching_line("alpha beta\nbeta gamma", "beta").as_deref(),
            Some("alpha beta")
        );
    }

    #[test]
    fn matching_line_is_none_without_a_match() {
        assert_eq!(matching_line("abc\ndef", "xyz"), None);
        assert_eq!(matching_line("abc", ""), None);
    }

    #[test]
    fn matching_line_cuts_a_long_line_around_the_match() {
        let text = format!("{}needle{}", "x".repeat(100), "y".repeat(10));
        let line = matching_line(&text, "needle").expect("a match");
        assert!(line.starts_with('…'));
        assert!(line.contains("needle"));
        assert!(line.chars().count() <= 160);
    }

    #[test]
    fn matching_line_does_not_split_non_ascii_text() {
        let text = format!("{}needle", "é".repeat(50));
        let line = matching_line(&text, "needle").expect("a match");
        assert!(line.contains("needle"));
        assert!(line.contains('é'));
    }

    #[test]
    fn unlisted_folder_never_reads_mandor_json() {
        let data = tempfile::tempdir().unwrap();
        let unlisted = tempfile::tempdir().unwrap();
        std::fs::write(unlisted.path().join(project_file::FILE_NAME), "{not json").unwrap();
        let config = AppConfig::default();
        let state = AppState {
            engine: std::sync::Arc::new(crate::engine::Engine::new(&config)),
            terms: crate::terminal::TermHub::new(Some(data.path())),
            pipe: crate::mcp::PipeState::default(),
            config: std::sync::Mutex::new(config),
            data_dir: Some(data.path().to_path_buf()),
            config_warning: None,
        };
        let path = unlisted.path().to_string_lossy().into_owned();
        assert!(project_file_suggestion_in(&state, &path).is_none());
        let err = answer_project_file_in(&state, &path, "fp".into(), true).unwrap_err();
        assert_eq!(err, config::open_folder_first());
    }

    #[test]
    fn rollback_after_save_error_preserves_ok_and_surfaces_rollback_failure() {
        let mut called = false;
        let ok = rollback_after_save_error(Ok(Settings::default()), || {
            called = true;
            Err("should not run".into())
        });
        assert!(ok.is_ok());
        assert!(!called);

        let err = rollback_after_save_error(Err("save failed".into()), || Ok(())).unwrap_err();
        assert_eq!(err, "save failed");

        let both =
            rollback_after_save_error(Err("save failed".into()), || Err("shortcut busy".into()))
                .unwrap_err();
        assert_eq!(both, "save failed (shortcut busy)");
    }

    #[test]
    fn policy_expiry_warning_warns_within_two_weeks() {
        assert_eq!(policy_expiry_warning(15), None);
        assert!(policy_expiry_warning(14).is_some());
        assert!(policy_expiry_warning(1).is_some());
        assert!(policy_expiry_warning(0).is_some());
        assert!(policy_expiry_warning(-1).is_some());
    }

    #[test]
    fn raw_json_may_match_prefilters_ascii_and_passes_complex_queries() {
        let raw = r#"{"summary":"Hello World"}"#;
        assert!(raw_json_may_match(raw, "world"));
        assert!(!raw_json_may_match(raw, "missing"));
        assert!(raw_json_may_match(raw, "café"));
        assert!(raw_json_may_match(raw, "a\"b"));
        assert!(raw_json_may_match(raw, r"a\b"));
    }

    #[test]
    fn search_answers_with_stops_when_superseded() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let current = AtomicU64::new(1);
        let mut loaded = 0usize;
        let result = search_answers_with(
            1,
            &current,
            vec!["T1".into(), "T2".into(), "T3".into()],
            "needle",
            |_id| {
                loaded += 1;
                current.store(2, Ordering::Relaxed);
                Some(r#"{"summary":"other"}"#.into())
            },
        );
        // Should bail before loading T2/T3 once generation changes.
        assert!(result.is_empty());
        assert_eq!(loaded, 1);
    }
}
