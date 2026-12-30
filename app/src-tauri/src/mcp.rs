//! The app side of `mandor mcp`: the app serves the same MCP tools over the named pipe, so
//! tasks the CLI hands to the app run here, in the window, under the folder's rules.

use std::future::Future;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use mandor_core::policy::PolicyCtx;
use mandor_core::spec::TaskSpec;
use mandor_core::team::{self, Target, Team};
use mandor_core::{AgentEvent, PastTask, Timeouts, WriteOutcome, tr};
use mandor_mcp::pipe::Descriptor;
use mandor_mcp::{TaskHost, TeamAgent};
use mandor_runner::{Finished, Runner, Task, TaskRequest};
use mandor_term::McpLink;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;

use crate::commands::now_unix;
use crate::config::{NoteBy, Project};
use mandor_core::provider::Provider;

use crate::engine::{Engine, Phase, TaskInfo, policy_ctx};
use crate::{AppState, rules, stage};

/// Event that tells the window a task's record changed (apply or discard).
pub(crate) const EVENT_CHANGE: &str = "mandor://change";

/// Event that carries a folder's project after the main agent added a note.
const EVENT_NOTES: &str = "mandor://notes";

/// The file in the data folder that Claude Code gets as `--mcp-config`.
const MCP_CONFIG_FILE: &str = "terminal-mcp.json";

// English only: the main CLI reads these.
const NOT_OPEN: &str =
    "this folder is not open in Mandor; ask the user to open it in the Mandor window";
const HAS_NO_TEAM: &str =
    "this folder has no team in Mandor; ask the user to choose one in the Mandor window";
const TEAM_REFUSED: &str = "the team of this folder does not pass the ToS check; ask the user to open Team in the Mandor window and fix it";
const IS_MAIN: &str = "that is you; do it yourself";

/// The pipe of this app run: the descriptor while it is served, and why it is not, if not.
#[derive(Debug, Default)]
pub(crate) struct PipeState {
    descriptor: OnceLock<Descriptor>,
    /// Why the pipe could not start: the error alone, so that the line around it follows
    /// the language chosen later.
    failure: OnceLock<String>,
    /// How the terminal's main agent reaches this app's MCP server.
    link: OnceLock<McpLink>,
}

impl PipeState {
    /// The line the window shows when the pipe could not start.
    pub fn warning(&self) -> Option<String> {
        self.failure.get().map(|e| {
            tr!(
                "Tasks from the main CLI cannot show in this window ({e}); mandor mcp still works on its own",
                "Tugas dari CLI utama tidak bisa tampil di jendela ini ({e}); mandor mcp tetap jalan sendiri"
            )
        })
    }

    /// Deletes the descriptor file, so `mandor mcp` stops finding this app.
    pub fn remove_descriptor(&self, data_dir: &Path) {
        if let Some(d) = self.descriptor.get() {
            d.remove(data_dir);
        }
    }

    /// The connection the terminal passes to its CLI, when it could be set up.
    pub fn link(&self) -> Option<&McpLink> {
        self.link.get()
    }

    fn keep(&self, d: Descriptor) {
        let _ = self.descriptor.set(d);
    }

    pub(crate) fn fail(&self, error: String) {
        let _ = self.failure.set(error);
    }
}

/// The host of the pipe's `MandorServer`: its tasks run in the app and show in the window.
#[derive(Debug)]
struct AppHost {
    app: AppHandle,
    engine: Arc<Engine>,
}

/// The projects as stored, copied out so the config lock is not held while the rules
/// canonicalize paths or the hooks emit.
fn project_list(app: &AppHandle) -> Vec<Project> {
    app.state::<AppState>().config().projects.clone()
}

/// The projects and teams as stored, copied out as [`project_list`] does.
fn team_config(app: &AppHandle) -> (Vec<Project>, Vec<Team>) {
    let state = app.state::<AppState>();
    let config = state.config();
    (config.projects.clone(), config.teams.clone())
}

/// The team of the folder's project, when it passes the ToS check.
fn folder_team<'a>(
    projects: &[Project],
    teams: &'a [Team],
    providers: &[Provider],
    cwd: &Path,
    ctx: PolicyCtx,
) -> Result<&'a Team, &'static str> {
    let project = rules::owner(projects, cwd).ok_or(NOT_OPEN)?;
    let team = project
        .team_id
        .as_ref()
        .and_then(|id| teams.iter().find(|t| &t.id == id))
        .ok_or(HAS_NO_TEAM)?;
    if !team::is_valid(&team::check_team(team, providers, ctx)) {
        return Err(TEAM_REFUSED);
    }
    Ok(team)
}

/// The helpers of `team`, in its order.
fn helpers_of(team: &Team) -> Vec<TeamAgent> {
    team::helper_mentions(team)
        .into_iter()
        .zip(&team.helpers)
        .map(|(mention, helper)| {
            let brief = helper.brief();
            TeamAgent {
                name: team::mention_label(&mention),
                id: mention,
                team_id: team.id.clone(),
                role: brief.name.clone(),
                brief,
                kind: helper.task_kind(),
                cli: helper.agent.cli,
                model: helper
                    .agent
                    .model
                    .as_deref()
                    .map(str::trim)
                    .filter(|m| !m.is_empty())
                    .map(str::to_string),
                effort: helper.agent.effort,
                auth: helper.agent.auth,
                provider: helper.agent.provider.clone(),
            }
        })
        .collect()
}

/// The helpers the main agent may name in `cwd`; empty when there is no usable team.
fn team_agents(
    projects: &[Project],
    teams: &[Team],
    providers: &[Provider],
    cwd: &Path,
    ctx: PolicyCtx,
) -> Vec<TeamAgent> {
    folder_team(projects, teams, providers, cwd, ctx)
        .map(helpers_of)
        .unwrap_or_default()
}

/// The helper `name` means in the team of `cwd`, resolved as the window does.
fn team_agent(
    projects: &[Project],
    teams: &[Team],
    providers: &[Provider],
    cwd: &Path,
    name: &str,
    ctx: PolicyCtx,
) -> Result<TeamAgent, String> {
    let team = folder_team(projects, teams, providers, cwd, ctx)?;
    let mut helpers = helpers_of(team);
    match team::resolve_mention(team, name) {
        Some(Target::Helper(i)) if i < helpers.len() => Ok(helpers.swap_remove(i)),
        Some(Target::Main) => Err(IS_MAIN.into()),
        _ => {
            let names: Vec<String> = helpers.iter().map(|a| format!("@{}", a.name)).collect();
            Err(format!(
                "no agent @{} in the team of this folder; the agents are {}",
                name.trim().trim_start_matches('@'),
                names.join(", ")
            ))
        }
    }
}

/// The project that owns `cwd`.
fn folder_project<'a>(projects: &'a [Project], cwd: &Path) -> Option<&'a Project> {
    // `owner` compares text, so it needs the folder as `canonicalize` names it.
    let cwd = rules::canonical(cwd)?;
    rules::owner(projects, &cwd)
}

/// The notes of the project that owns `cwd`; none for a folder of no project.
fn folder_notes(projects: &[Project], cwd: &Path) -> Vec<String> {
    folder_project(projects, cwd).map_or_else(Vec::new, Project::note_texts)
}

/// The start of the topic of the project that owns `cwd`; `None` for a folder of no project,
/// whose tasks take nothing along.
fn folder_topic(projects: &[Project], cwd: &Path) -> Option<i64> {
    folder_project(projects, cwd).map(|p| p.topic_unix.unwrap_or(0))
}

/// Gives a task from the CLI the same earlier tasks that one from the window gets.
fn fill_context(runner: &Runner, projects: &[Project], req: &mut TaskRequest) {
    req.context = match req.cwd.as_deref() {
        Some(cwd) => {
            folder_topic(projects, cwd).map_or_else(Vec::new, |since| runner.topic(cwd, since))
        }
        None => vec![],
    };
}

impl TaskHost for AppHost {
    fn runner(&self) -> Arc<Runner> {
        self.engine.runner()
    }

    fn admit(&self, req: &mut TaskRequest) -> Result<(), String> {
        if self.engine.is_closing() {
            return Err("the Mandor app is closing; try again in a moment".into());
        }
        let projects = project_list(&self.app);
        rules::admit(&projects, req)?;
        fill_context(&self.engine.runner(), &projects, req);
        Ok(())
    }

    fn context(&self, cwd: &Path) -> Result<Vec<PastTask>, String> {
        let projects = project_list(&self.app);
        Ok(folder_topic(&projects, cwd).map_or_else(Vec::new, |since| {
            self.engine.runner().topic_tasks(cwd, since)
        }))
    }

    fn notes(&self, cwd: &Path) -> Vec<String> {
        folder_notes(&project_list(&self.app), cwd)
    }

    fn add_note(&self, cwd: &Path, text: &str) -> Result<(), String> {
        let state = self.app.state::<AppState>();
        let project = {
            let mut c = state.config_mut();
            let path = folder_project(&c.projects, cwd)
                .ok_or(NOT_OPEN)?
                .path
                .clone();
            c.add_note(&path, text, NoteBy::Main, now_unix())?;
            state.save(&c)?;
            c.project(&path).cloned()
        };
        // Emitted after the lock is dropped.
        let _ = self.app.emit(EVENT_NOTES, project);
        Ok(())
    }

    fn may_apply(&self, task_id: &str) -> Result<(), String> {
        let outcome = self.engine.runner().write_record(task_id);
        rules::may_apply(&project_list(&self.app), outcome.as_ref())
    }

    fn team(&self, cwd: &Path) -> Vec<TeamAgent> {
        let (projects, teams) = team_config(&self.app);
        let runner = self.engine.runner();
        team_agents(
            &projects,
            &teams,
            runner.providers(),
            cwd,
            policy_ctx(&runner),
        )
    }

    fn agent(&self, cwd: &Path, name: &str) -> Result<TeamAgent, String> {
        let (projects, teams) = team_config(&self.app);
        let runner = self.engine.runner();
        let ctx = policy_ctx(&runner);
        team_agent(&projects, &teams, runner.providers(), cwd, name, ctx)
    }

    fn queued(&self, task: &mut Task, cancel: watch::Sender<bool>, agent: Option<&TeamAgent>) {
        crate::engine::attach_spending_prompt(&self.app, task, "MCP");
        let input = task.live_input();
        let spec = task.spec();
        let folder = rules::folder_rules(&project_list(&self.app), Path::new(&spec.cwd));
        let project = folder.project.unwrap_or_else(|| spec.cwd.clone());
        let mut info = task_info(spec, project, agent);
        if agent.is_some() {
            task.set_agent(info.agent.clone());
        }
        task.set_notes(folder_notes(
            &project_list(&self.app),
            Path::new(&task.spec().cwd),
        ));
        info.goal = task.shown_goal();
        info.earlier = self.engine.runner().earlier_count(task);
        let spec = task.spec();
        // The team is read again: it may have changed since the task was asked for.
        let (projects, teams) = team_config(&self.app);
        let team = agent.and_then(|a| teams.iter().find(|t| t.id == a.team_id));
        if team.is_some_and(|t| stage::runs_in_terminal(t, &info.agent, spec, false)) {
            let folder_minutes = projects
                .iter()
                .find(|p| crate::config::same_path(&p.path, &info.project))
                .and_then(|p| p.limit_minutes);
            let limit = terminal_limit(spec, folder_minutes);
            let runner = self.engine.runner();
            stage::seat(
                &self.app,
                runner,
                task,
                info.project.clone(),
                info.agent.clone(),
                limit,
            );
        }
        self.engine
            .begin(&self.app, &info, cancel, input, String::new());
    }

    fn may_start(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(self.engine.wait_unpaused())
    }

    fn running(&self, task_id: &str) {
        self.engine.mark_running(&self.app, task_id);
    }

    fn event(&self, task_id: &str, event: &AgentEvent) {
        self.engine.step(&self.app, task_id, event);
    }

    fn done(&self, task_id: &str, finished: &Finished) {
        self.engine.finish(&self.app, task_id, &finished.result);
    }

    fn changed(&self, task_id: &str, write: &WriteOutcome) {
        emit_change(&self.app, task_id, write);
    }
}

/// Tells the window that the changes of a task got another state.
pub(crate) fn emit_change(app: &AppHandle, task_id: &str, write: &WriteOutcome) {
    let _ = app.emit(EVENT_CHANGE, ChangeEvent { task_id, write });
}

#[derive(Debug, Clone, Serialize)]
struct ChangeEvent<'a> {
    task_id: &'a str,
    write: &'a WriteOutcome,
}

/// The limit that the request or the folder sets on a task from the CLI, if either does.
/// A total other than the kind's default was set by one of them.
fn terminal_limit(spec: &TaskSpec, folder_minutes: Option<u32>) -> Option<Duration> {
    let total = spec.timeouts.total_ms;
    if total != Timeouts::for_kind(spec.kind).total_ms {
        return Some(Duration::from_millis(total));
    }
    folder_minutes.map(|minutes| Duration::from_secs(u64::from(minutes) * 60))
}

/// What the window shows for a task that came from the CLI. `project` is the folder's
/// owner as stored, or the folder itself; `agent` the helper the main CLI named, if any.
pub(crate) fn task_info(spec: &TaskSpec, project: String, agent: Option<&TeamAgent>) -> TaskInfo {
    let writes = !spec.kind.is_read_only();
    TaskInfo {
        task_id: spec.task_id.clone(),
        project,
        team_id: agent.map(|a| a.team_id.clone()).unwrap_or_default(),
        agent: agent.map_or_else(|| spec.cli.as_str().to_string(), |a| a.id.clone()),
        cli: spec.cli.as_str().to_string(),
        cli_name: spec.cli.display_name(),
        auth: spec.auth.as_str().to_string(),
        model: spec.model_label(),
        effort: spec.effort,
        provider: spec.provider.as_ref().map(|p| p.name.clone()),
        kind: spec.kind.as_str().to_string(),
        goal: spec.goal.clone(),
        scope: spec.scope.clone(),
        apply: writes.then(|| spec.apply.as_str()),
        accept: spec.accept.clone(),
        phase: Phase::Queued,
        result: None,
        earlier: 0,
        limit_ms: spec.timeouts.total_ms,
        ask: None,
        origin: "mcp",
    }
}

/// The content of the `--mcp-config` file: this app's program as the server `mandor`.
fn mcp_config(command: &Path, data_dir: &Path) -> io::Result<Vec<u8>> {
    let text = |p: &Path| {
        p.to_str()
            .map(str::to_string)
            .ok_or_else(|| io::Error::other(format!("{} is not valid Unicode", p.display())))
    };
    serde_json::to_vec_pretty(&serde_json::json!({
        "mcpServers": {
            "mandor": {
                "type": "stdio",
                "command": text(command)?,
                "args": ["mcp"],
                "env": { "MANDOR_DATA_DIR": text(data_dir)? },
            }
        }
    }))
    .map_err(io::Error::other)
}

/// Writes the `--mcp-config` file through a temporary file, so that a starting CLI never
/// reads half of it. `data_dir` must be absolute: the CLI starts the server from the
/// project's folder.
pub(crate) fn write_link(command: &Path, data_dir: &Path, file: &Path) -> io::Result<McpLink> {
    let json = mcp_config(command, data_dir)?;
    let mut temp = file.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", std::process::id()));
    if let Err(e) = std::fs::write(&temp, json).and_then(|()| std::fs::rename(&temp, file)) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok(McpLink {
        command: command.to_path_buf(),
        data_dir: data_dir.to_path_buf(),
        config_file: file.to_path_buf(),
    })
}

/// Starts the pipe `mandor mcp` connects to. Without a data folder, or outside Windows, it
/// does nothing. When it cannot start, the app runs on and the window gets a warning.
#[cfg(windows)]
pub(crate) fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Some(data_dir) = state.data_dir.clone() else {
        return;
    };
    let host = AppHost {
        app: app.clone(),
        engine: state.engine.clone(),
    };
    let server = mandor_mcp::MandorServer::with_host(Arc::new(host), data_dir.clone());
    let listener = mandor_mcp::pipe::Descriptor::generate().and_then(|d| {
        let listener = tauri::async_runtime::block_on(async { mandor_mcp::pipe::bind(d.clone()) })?;
        d.write(&data_dir)?;
        state.pipe.keep(d);
        Ok(listener)
    });
    match listener {
        Ok(listener) => {
            tauri::async_runtime::spawn(mandor_mcp::pipe::serve(listener, server));
            let link = std::path::absolute(&data_dir).and_then(|data| {
                let command = std::env::current_exe()?;
                write_link(&command, &data, &data.join(MCP_CONFIG_FILE))
            });
            match link {
                Ok(link) => {
                    let _ = state.pipe.link.set(link);
                }
                Err(e) => state.pipe.fail(e.to_string()),
            }
        }
        Err(e) => state.pipe.fail(e.to_string()),
    }
}

#[cfg(not(windows))]
pub(crate) fn start(_app: &AppHandle) {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::config::WriteMode;
    use crate::engine::{Verification, sent_context, sent_notes};
    use mandor_adapters::HostEnv;
    use mandor_core::Effort;
    use mandor_core::Ymd;
    use mandor_core::spec::test_spec;
    use mandor_core::team::{AgentSpec, Helper, Role, TEAM_SCHEMA};
    use mandor_core::{ApplyMode, AuthMode, CliId, ContextRef, TaskKind};
    use mandor_store::Origin;

    #[test]
    fn edit_task_info_carries_apply_scope_accept_origin_and_agent() {
        let mut spec = test_spec(CliId::Claude, TaskKind::Edit);
        spec.scope = vec!["src".into()];
        spec.accept = Some("cargo test".into());
        spec.apply = ApplyMode::Manual;
        let info = task_info(&spec, "C:\\repo".into(), None);
        assert_eq!(info.apply, Some(ApplyMode::Manual.as_str()));
        assert_eq!(info.scope, vec!["src".to_string()]);
        assert_eq!(info.accept.as_deref(), Some("cargo test"));
        assert_eq!(info.origin, "mcp");
        assert_eq!(info.agent, "claude");
        assert_eq!(info.team_id, "");
        assert_eq!(info.project, "C:\\repo");
    }

    #[test]
    fn a_terminal_limit_is_only_one_that_was_set() {
        let mut spec = test_spec(CliId::Codex, TaskKind::Edit);
        spec.timeouts = mandor_core::Timeouts::for_kind(TaskKind::Edit);
        assert_eq!(terminal_limit(&spec, None), None);
        // A folder limit above the default leaves the default in the spec.
        assert_eq!(
            terminal_limit(&spec, Some(180)),
            Some(Duration::from_secs(180 * 60))
        );
        spec.timeouts.total_ms = 60_000;
        assert_eq!(
            terminal_limit(&spec, Some(180)),
            Some(Duration::from_secs(60))
        );
    }

    #[test]
    fn review_task_info_has_no_apply() {
        let spec = test_spec(CliId::Codex, TaskKind::Review);
        let info = task_info(&spec, "C:\\repo".into(), None);
        assert_eq!(info.apply, None);
        assert_eq!(info.agent, "codex");
    }

    fn ctx() -> PolicyCtx {
        PolicyCtx {
            today: Ymd {
                year: 2026,
                month: 12,
                day: 25,
            },
            in_ci: false,
        }
    }

    fn agent_spec(cli: CliId, auth: AuthMode, model: Option<&str>) -> AgentSpec {
        AgentSpec {
            cli,
            auth,
            model: model.map(str::to_string),
            effort: None,
            provider: None,
        }
    }

    fn team() -> Team {
        let reviewer = |cli, auth, model| Helper {
            role: Role::Reviewer,
            custom: None,
            in_terminal: false,
            agent: agent_spec(cli, auth, model),
        };
        Team {
            schema: TEAM_SCHEMA.into(),
            id: "t1".into(),
            name: "Tim".into(),
            main: agent_spec(CliId::Claude, AuthMode::Subscription, None),
            helpers: vec![
                reviewer(CliId::Agy, AuthMode::Subscription, None),
                Helper {
                    agent: AgentSpec {
                        effort: Some(Effort::High),
                        ..agent_spec(CliId::Codex, AuthMode::ApiKey, Some(" gpt-x "))
                    },
                    ..reviewer(CliId::Codex, AuthMode::ApiKey, None)
                },
            ],
        }
    }

    fn project(path: &Path, team_id: Option<&str>) -> Project {
        Project {
            path: path.to_string_lossy().into_owned(),
            team_id: team_id.map(str::to_string),
            last_opened_unix: 0,
            write_mode: WriteMode::Auto,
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

    #[test]
    fn a_name_reaches_the_helper_with_its_cli_model_and_login() {
        let dir = tempfile::tempdir().unwrap();
        let projects = [project(dir.path(), Some("t1"))];
        let teams = [team()];
        for name in ["@reviewer2", "reviewer2", "Reviewer2", "codex"] {
            let agent = team_agent(&projects, &teams, &[], dir.path(), name, ctx()).unwrap();
            assert_eq!(
                agent,
                TeamAgent {
                    name: "reviewer2".into(),
                    id: "reviewer2".into(),
                    team_id: "t1".into(),
                    role: "Reviewer".into(),
                    brief: teams[0].helpers[1].brief(),
                    kind: TaskKind::Review,
                    cli: CliId::Codex,
                    model: Some("gpt-x".into()),
                    effort: Some(Effort::High),
                    auth: AuthMode::ApiKey,
                    provider: None,
                },
                "{name}"
            );
        }
        let all = team_agents(&projects, &teams, &[], dir.path(), ctx());
        let names: Vec<&str> = all.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["reviewer", "reviewer2"]);
    }

    #[test]
    fn names_that_reach_no_helper_say_why() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let teams = [team()];
        let ask = |projects: &[Project], cwd: &Path, name: &str| {
            team_agent(projects, &teams, &[], cwd, name, ctx()).unwrap_err()
        };
        let with = [project(dir.path(), Some("t1"))];
        let unknown = ask(&with, dir.path(), "@coder");
        assert!(unknown.contains("@reviewer, @reviewer2"), "{unknown}");
        assert_eq!(ask(&with, dir.path(), "main"), IS_MAIN);
        assert_eq!(ask(&with, other.path(), "reviewer"), NOT_OPEN);
        let without = [project(dir.path(), None)];
        assert_eq!(ask(&without, dir.path(), "reviewer"), HAS_NO_TEAM);
        assert!(team_agents(&without, &teams, &[], dir.path(), ctx()).is_empty());
        assert!(team_agents(&with, &teams, &[], other.path(), ctx()).is_empty());
    }

    #[test]
    fn a_subfolder_has_the_team_of_its_project() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir(&sub).unwrap();
        let projects = [project(dir.path(), Some("t1"))];
        let agent = team_agent(&projects, &[team()], &[], &sub, "reviewer", ctx()).unwrap();
        assert_eq!((agent.team_id.as_str(), agent.cli), ("t1", CliId::Agy));
    }

    #[test]
    fn a_team_that_fails_the_check_lists_nothing_and_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let projects = [project(dir.path(), Some("t1"))];
        let mut invalid = team();
        invalid.name.clear();
        let teams = [invalid];
        assert!(team_agents(&projects, &teams, &[], dir.path(), ctx()).is_empty());
        let refused = team_agent(&projects, &teams, &[], dir.path(), "reviewer", ctx());
        assert_eq!(refused.unwrap_err(), TEAM_REFUSED);
    }

    #[test]
    fn a_task_for_a_helper_carries_its_name_and_team() {
        let spec = test_spec(CliId::Codex, TaskKind::Review);
        let agent = helpers_of(&team()).remove(1);
        let info = task_info(&spec, "C:\\repo".into(), Some(&agent));
        assert_eq!(info.agent, "reviewer2");
        assert_eq!(info.team_id, "t1");
        assert_eq!(info.origin, "mcp");
        assert_eq!(info.cli, "codex");
    }

    #[test]
    fn the_config_file_names_this_program_as_the_mandor_server() {
        let command = Path::new(r"C:\Program Files\Mandor Dev\mandor-dev.exe");
        let data = Path::new(r"C:\Users\Ana Putri\Mandor data");
        let json: serde_json::Value =
            serde_json::from_slice(&mcp_config(command, data).unwrap()).unwrap();
        let server = &json["mcpServers"]["mandor"];
        assert_eq!(server["type"], "stdio");
        assert_eq!(server["command"], command.to_str().unwrap());
        assert_eq!(server["args"], serde_json::json!(["mcp"]));
        assert_eq!(server["env"]["MANDOR_DATA_DIR"], data.to_str().unwrap());
    }

    #[test]
    fn a_task_from_the_cli_takes_the_topic_of_the_folders_project_along() {
        let data = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let runner = Runner::new(HostEnv::from_pairs([(
            "MANDOR_DATA_DIR",
            data.path().to_string_lossy().into_owned(),
        )]));
        let request = || TaskRequest {
            goal: "Review".into(),
            kind: TaskKind::Review,
            cli: CliId::Codex,
            model: None,
            effort: None,
            auth: AuthMode::ApiKey,
            cwd: rules::canonical(work.path()),
            timeouts: Timeouts::for_kind(TaskKind::Review),
            origin: Origin::App,
            allow_experimental: false,
            scope: vec![],
            accept: None,
            apply: ApplyMode::Auto,
            setup: None,
            route: None,
            spending: Default::default(),
            budget_usd: None,
            context: vec![],
            role: None,
            provider: None,
        };
        let review = runner.prepare(request()).task_id().to_string();
        let other = runner.prepare(request()).task_id().to_string();
        let ids = |refs: &[ContextRef]| {
            let mut ids: Vec<String> = refs.iter().map(|r| r.task_id.clone()).collect();
            ids.sort();
            ids
        };
        let mut both = vec![review.clone(), other];
        both.sort();
        let mut projects = [project(work.path(), None)];
        projects[0].path = rules::canonical(work.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();

        let mut req = request();
        fill_context(&runner, &projects, &mut req);
        assert_eq!(ids(&req.context), both);
        fill_context(&runner, &[], &mut req);
        assert!(req.context.is_empty(), "a folder of no project");
        projects[0].topic_unix = Some(i64::MAX);
        fill_context(&runner, &projects, &mut req);
        assert!(req.context.is_empty(), "a new topic");

        // What the window sends: a verification judges alone, a revision gets its review.
        let sent = |verification, review| {
            ids(&sent_context(&runner, work.path(), 0, verification, review))
        };
        assert_eq!(sent(false, None), both);
        assert!(sent(true, None).is_empty());
        assert_eq!(
            sent(true, Some(review.as_str())),
            std::slice::from_ref(&review)
        );
        assert!(sent(true, Some("../nope")).is_empty());

        // The notes: a task of the CLI and one of the window get them, a blind check none.
        projects[0].notes = vec![crate::config::Note {
            id: 1,
            text: "Keep the API".into(),
            by: NoteBy::User,
            at_unix: 1,
        }];
        let notes = folder_notes(&projects, work.path());
        assert_eq!(notes, ["Keep the API"]);
        assert!(folder_notes(&[], work.path()).is_empty());
        assert_eq!(sent_notes(notes.clone(), None), notes);
        let revise = Verification::Revise {
            task_id: review.clone(),
            review: None,
        };
        assert_eq!(sent_notes(notes.clone(), Some(&revise)), notes);
        let blind = Verification::Blind {
            other_scope: vec![],
        };
        assert!(sent_notes(notes, Some(&blind)).is_empty());
    }
}
