//! Mandor, the desktop app of Mandor Dev.
//!
//! The app is the engine that always runs: the window (and, from v0.4, the `mandor`
//! CLI) hands tasks to it, and it runs the workers with the same crates as the CLI
//! (`mandor-runner`, `mandor-adapters`, `mandor-core`). This crate holds the window's
//! commands, the task engine, the app's settings and Tim (`app.json`), API keys in
//! Credential Manager, the tray, update notices (`updater`), the terminal panel
//! (`terminal`), tasks that run in a terminal (`stage`), the helper program `mandor-terminal` (`agent`), Windows notifications (`notify`)
//! and the reminders when a usage limit resets (`reminder`).

mod agent;
mod check;
mod commands;
mod config;
mod detect;
mod editor;
mod engine;
#[cfg(test)]
mod indonesian;
mod keys;
mod limits;
#[cfg_attr(not(windows), allow(dead_code))]
mod mcp;
#[cfg_attr(not(windows), allow(dead_code))]
mod notify;
mod providers;
#[cfg_attr(not(windows), allow(dead_code))]
mod quick;
mod reminder;
#[cfg_attr(not(windows), allow(dead_code))]
mod rules;
mod stage;
mod terminal;
mod tray;
mod updater;
mod web;

pub use agent::terminal_main;

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tauri::{Emitter, Manager, RunEvent, WindowEvent};

use config::{AppConfig, ConfigWarning};
use engine::Engine;

/// Shared state of the app.
#[derive(Debug)]
pub(crate) struct AppState {
    pub engine: Arc<Engine>,
    /// Open terminal panels (the folder's main agent, typed in by the user).
    pub terms: terminal::TermHub,
    /// The named pipe the `mandor mcp` CLI reaches the app through.
    pub pipe: mcp::PipeState,
    config: Mutex<AppConfig>,
    data_dir: Option<PathBuf>,
    /// Why `app.json` could not be read, if it could not.
    pub config_warning: Option<ConfigWarning>,
}

impl AppState {
    fn new() -> Self {
        // Before anything looks for a program.
        detect::find_program_folders();
        let data_dir = mandor_runner::data_dir(&mandor_adapters::HostEnv::from_process());
        let (config, config_warning) = match &data_dir {
            Some(d) => AppConfig::load(d),
            None => (AppConfig::default(), Some(ConfigWarning::NoDataDir)),
        };
        // Before anything builds a text: the tray, a second start, errors at the start.
        mandor_core::set_lang(config.settings.language);
        Self {
            engine: Arc::new(Engine::new(&config)),
            terms: terminal::TermHub::new(data_dir.as_deref()),
            pipe: mcp::PipeState::default(),
            config: Mutex::new(config),
            data_dir,
            config_warning,
        }
    }

    pub fn config(&self) -> MutexGuard<'_, AppConfig> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn config_mut(&self) -> MutexGuard<'_, AppConfig> {
        self.config()
    }

    pub fn save(&self, c: &AppConfig) -> Result<(), String> {
        let dir = self
            .data_dir
            .as_ref()
            .ok_or_else(|| ConfigWarning::NoDataDir.text())?;
        c.save(dir)
    }
}

/// Event that asks the window to confirm quitting while tasks run.
pub(crate) const EVENT_CONFIRM_QUIT: &str = "mandor://confirm-quit";

/// Serves the MCP tools on stdio (`mandor-dev mcp`, which the CLI in the terminal panel
/// starts), without any window. stdout belongs to the protocol, so messages go to stderr.
/// Returns the exit code.
pub fn serve_mcp() -> i32 {
    serve_mcp_with(false)
}

/// Serves the MCP tools; with `app_only`, a call is refused while the app cannot be reached.
fn serve_mcp_with(app_only: bool) -> i32 {
    let runner = mandor_runner::Runner::open(mandor_adapters::HostEnv::from_process(), Vec::new());
    runner.clean_up_later();
    init_mcp_log(runner.data_dir());
    let mut stderr = std::io::stderr();
    if let Some(w) = runner.store_warning() {
        let _ = writeln!(stderr, "mandor-dev mcp: warning: {w}");
    }
    match tauri::async_runtime::block_on(mandor_mcp::serve_stdio(runner, app_only)) {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(stderr, "mandor-dev mcp: error: {e}");
            1
        }
    }
}

/// From this size on, the next start opens a new log and keeps the one before.
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// Opens `<dir>/logs/<name>` in append mode, rotating to `<name>.1` when it exceeds `max_bytes`.
fn open_log_file(
    dir: &std::path::Path,
    name: &str,
    max_bytes: u64,
) -> std::io::Result<std::fs::File> {
    let logs = dir.join("logs");
    let path = logs.join(name);
    // Best effort: another process may still write to it, and then Windows keeps it.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > max_bytes) {
        let _ = std::fs::rename(&path, logs.join(format!("{name}.1")));
    }
    std::fs::create_dir_all(&logs)?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
}

fn default_mcp_log_level() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "warn"
    }
}

struct RotatingLogFile {
    dir: std::path::PathBuf,
    name: String,
    max_bytes: u64,
    written: u64,
    file: Option<std::fs::File>,
}

impl RotatingLogFile {
    fn open(dir: &std::path::Path, name: &str, max_bytes: u64) -> std::io::Result<Self> {
        let file = open_log_file(dir, name, max_bytes)?;
        let written = file.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Self {
            dir: dir.to_path_buf(),
            name: name.to_string(),
            max_bytes,
            written,
            file: Some(file),
        })
    }

    fn rotate(&mut self) -> std::io::Result<()> {
        if let Some(mut file) = self.file.take() {
            let _ = file.flush();
        }
        let logs = self.dir.join("logs");
        let path = logs.join(&self.name);
        let backup = logs.join(format!("{}.1", self.name));
        let file = if std::fs::rename(&path, &backup).is_ok() {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)?
        } else {
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&path)?
        };
        self.written = 0;
        self.file = Some(file);
        Ok(())
    }
}

impl Write for RotatingLogFile {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.written > 0 && self.written.saturating_add(buf.len() as u64) > self.max_bytes {
            self.rotate()?;
        }
        let file = match self.file.as_mut() {
            Some(file) => file,
            None => {
                let opened = open_log_file(&self.dir, &self.name, self.max_bytes)?;
                self.written = opened.metadata().map(|m| m.len()).unwrap_or(0);
                self.file.insert(opened)
            }
        };
        let n = file.write(buf)?;
        self.written = self.written.saturating_add(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self.file.as_mut() {
            Some(file) => file.flush(),
            None => Ok(()),
        }
    }
}

/// Sends tracing logs to `<data>/logs/<name>`, falling back to stderr when no folder is usable.
fn init_log(dir: Option<&std::path::Path>, name: &str, default_level: &str) {
    let filter = std::env::var("MANDOR_LOG").unwrap_or_else(|_| default_level.to_string());
    let filter = tracing_subscriber::EnvFilter::new(filter);
    if let Some(dir) = dir
        && let Ok(file) = RotatingLogFile::open(dir, name, MAX_LOG_BYTES)
    {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter.clone())
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init();
        return;
    }
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .try_init();
}

/// Logs of the MCP server go to `<data>/logs/mcp.log`: release builds have no stderr.
fn init_mcp_log(dir: Option<&std::path::Path>) {
    init_log(dir, "mcp.log", default_mcp_log_level());
}

/// Logs of the desktop app go to `<data>/logs/app.log`: release builds have no console.
fn init_app_log(dir: Option<&std::path::Path>) {
    init_log(dir, "app.log", "info");
}

/// Starts the app. Called from `main.rs`.
pub fn run() {
    let state = AppState::new();
    init_app_log(state.data_dir.as_deref());
    let app = tauri::Builder::default()
        // A second start (for example from the Start menu or a clicked `mandor://` link)
        // shows the running window; a link also asks the window to open its task.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            show_main_window(app);
            if let Some(task) = notify::opened(&args) {
                let _ = app.emit(notify::EVENT_OPEN_TASK, task);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state)
        .manage(updater::PendingUpdate::default())
        .setup(|app| {
            tray::create(app.handle())?;
            mcp::start(app.handle());
            reminder::start(app.handle());
            let key = app.state::<AppState>().config().settings.quick_task.clone();
            // The app also starts without its shortcut; Settings says that it does not work.
            if let Err(e) = quick::change(app.handle(), None, key.as_deref()) {
                tracing::warn!("{e}");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window hides it to the tray while tasks or terminal sessions
            // run (closing must not kill them) or when "keep in the tray" is on; otherwise
            // the app quits.
            if window.label() == quick::LABEL {
                match event {
                    WindowEvent::Focused(has) => quick::focus(window, *has),
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    _ => {}
                }
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let keep = state.config().settings.keep_in_tray;
                if keep || state.engine.active() > 0 || state.terms.busy() {
                    api.prevent_close();
                    let _ = window.hide();
                    // Who turned "keep in the tray" on knows where the window goes.
                    if !keep {
                        notify::still_working(window.app_handle());
                    }
                } else if let Some(quick) = window.app_handle().get_webview_window(quick::LABEL) {
                    // A hidden box must not keep the app from ending with its window.
                    let _ = quick.destroy();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            web::open_address,
            commands::app_info,
            commands::workers_report,
            commands::usage_report,
            commands::codex_limits,
            commands::detect,
            commands::list_models,
            commands::save_settings,
            commands::list_teams,
            commands::check_team,
            commands::save_team,
            commands::delete_team,
            commands::list_projects,
            commands::open_project,
            commands::set_project_team,
            commands::forget_project,
            commands::same_project,
            commands::move_project,
            commands::start_task,
            commands::set_project_topic,
            commands::add_note,
            commands::edit_note,
            commands::remove_note,
            commands::topic_tasks,
            commands::set_project_write,
            commands::set_project_setup,
            commands::set_project_picture,
            commands::set_project_try_out,
            commands::set_project_limits,
            commands::set_project_rounds,
            commands::set_project_spending,
            commands::rehearse,
            commands::cancel_rehearsal,
            commands::find_culprit,
            commands::prove_changes,
            commands::make_pictures,
            commands::try_out,
            commands::stop_try_out,
            commands::task_picture,
            commands::project_files,
            commands::git_state,
            commands::prepare_git,
            commands::trust_git,
            commands::attach_files,
            commands::attach_image,
            commands::attached_image,
            commands::task_image,
            commands::attach_images_of,
            commands::check_idea,
            editor::editors,
            editor::open_in_editor,
            quick::quick_keys,
            quick::quick_height,
            quick::quick_hide,
            quick::quick_to_main,
            commands::project_file_suggestion,
            commands::answer_project_file,
            commands::task_changes,
            commands::changes_for,
            commands::change_action,
            commands::commit_plan,
            commands::unsaved_changes,
            commands::sent_commits,
            commands::push_plan,
            commands::push_commits,
            commands::take_newer,
            commands::commit_changes,
            commands::cancel_task,
            commands::answer_approval,
            commands::steer_task,
            commands::live_tasks,
            commands::counts,
            commands::set_paused,
            commands::task_snapshots,
            commands::task_goals,
            commands::search_answers,
            commands::quit_app,
            commands::key_statuses,
            commands::save_key,
            commands::delete_key,
            commands::list_providers,
            commands::save_provider,
            commands::delete_provider,
            commands::delete_provider_key,
            commands::experimental_clis,
            updater::update_check,
            updater::update_install,
            terminal::terminal_open,
            terminal::program_open,
            terminal::terminal_list,
            terminal::terminal_attach,
            terminal::terminal_input,
            terminal::terminal_resize,
            terminal::terminal_close,
            stage::task_terminals,
            stage::task_terminal_hold,
            stage::task_terminal_send,
        ])
        .build(tauri::generate_context!());

    match app {
        Ok(app) => app.run(|app, event| {
            // The terminals of the window engine end with the app; those of the core go on,
            // and a core without any is stopped.
            if let RunEvent::Exit = event {
                let state = app.state::<AppState>();
                state.terms.detach_all();
                if let Some(home) = &state.terms.home {
                    // A core that does not stop must not keep the app from ending.
                    let _ = tauri::async_runtime::block_on(async {
                        tokio::time::timeout(Duration::from_secs(3), home.stop_if_idle()).await
                    });
                }
                if let Some(dir) = &state.data_dir {
                    state.pipe.remove_descriptor(dir);
                }
            }
        }),
        Err(e) => {
            eprintln!("Mandor could not start: {e}");
            std::process::exit(1);
        }
    }
}

/// Shows, restores and focuses the main window.
pub(crate) fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Quit from the tray: with tasks or terminals running, the window asks first.
pub(crate) fn request_quit(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    if state.engine.active() == 0 && !state.terms.busy() {
        app.exit(0);
        return;
    }
    show_main_window(app);
    // The window compares the number with the terminals it shows.
    let _ = app.emit(
        EVENT_CONFIRM_QUIT,
        (state.engine.counts(), state.terms.live()),
    );
}

/// Cancels every task, waits a little for the process trees to stop and their results
/// to be written, then quits.
pub(crate) async fn quit_after_cancel(app: &tauri::AppHandle, engine: &Engine) {
    engine.set_closing(true);
    {
        let state = app.state::<AppState>();
        if let Some(dir) = &state.data_dir {
            state.pipe.remove_descriptor(dir);
        }
    }
    engine.cancel_all();
    for _ in 0..100 {
        if engine.active() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_log_file_is_created_under_the_data_dir() {
        let dir = tempfile::tempdir().unwrap();
        init_mcp_log(Some(dir.path()));
        tracing::debug!("hello from the mcp server");
        let text = std::fs::read_to_string(dir.path().join("logs/mcp.log")).unwrap();
        assert!(text.contains("hello from the mcp server"), "{text}");
    }

    #[test]
    fn open_log_file_creates_and_rotates_past_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut first = open_log_file(dir.path(), "app.log", 8).unwrap();
        first.write_all(b"0123456789").unwrap();
        drop(first);
        let mut second = open_log_file(dir.path(), "app.log", 8).unwrap();
        second.write_all(b"new").unwrap();
        drop(second);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("logs/app.log.1")).unwrap(),
            "0123456789"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("logs/app.log")).unwrap(),
            "new"
        );
    }

    #[test]
    fn rotating_log_file_rotates_during_runtime_writes() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = RotatingLogFile::open(dir.path(), "mcp.log", 20).unwrap();
        log.write_all(b"123456789012").unwrap();
        log.write_all(b"abcdefghijkl").unwrap();
        drop(log);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("logs/mcp.log.1")).unwrap(),
            "123456789012"
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("logs/mcp.log")).unwrap(),
            "abcdefghijkl"
        );
    }

    #[test]
    fn default_mcp_log_level_matches_build_profile() {
        let expected = if cfg!(debug_assertions) {
            "debug"
        } else {
            "warn"
        };
        assert_eq!(default_mcp_log_level(), expected);
    }
}
