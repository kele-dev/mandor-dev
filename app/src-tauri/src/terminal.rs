//! The terminal panel: the agents of the folder's Tim (Claude Code or Codex, and the sign-in of
//! Antigravity) running in pseudo-terminals inside the window, typed in by the user. A folder can have several
//! terminals, each running one agent of its team.
//!
//! A terminal runs in Mandor's private herdr-core, where it outlives the window, or, when
//! that cannot be used, in a pseudo-terminal of this process (the window engine).
//!
//! The terminals of tasks (`stage`) share the numbers and the attach, input and resize
//! commands, but are not in the list and cannot be closed here.
//!
//! The window sends only what the user typed or pasted (`terminal_input`); nothing in the
//! app writes to a session by itself (apart from the answer to a task terminal's first cursor
//! question, see `mandor_term`), presses Enter, or reads the output. The output goes
//! to the window as it is; the window reads one thing only, the status report (OSC 7501)
//! that the program sends about itself.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use mandor_adapters::HostEnv;
use mandor_core::team::{Target, Team, helper_mentions, resolve_mention};
use mandor_core::{AuthMode, CliId, tr};
use mandor_term::{
    Colors, CoreHome, CoreRun, CoreTerminal, CoreView, Link, TermAgent, Terminal, ViewEnd,
    installers, panel_supports, plan, plan_install, plan_login,
};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppState;
use crate::commands::{no_team_yet, team_deleted};
use crate::config::open_folder_first;
use crate::stage::Tiles;

/// How long, and how often, a lost view waits for the core to come back.
const RECONNECT_FOR: Duration = Duration::from_secs(10);
const RECONNECT_EVERY: Duration = Duration::from_secs(1);

/// A terminal's output is joined for this long before it crosses to the window: one message
/// per burst, because the crossing costs about 50 µs per message whatever its size.
const OUT_FLUSH: Duration = Duration::from_millis(4);
/// A burst longer than this is sent without waiting for the interval above.
const OUT_CHUNK: usize = 64 * 1024;

/// The variables a terminal of the core gets from Mandor's environment. The core writes them
/// to a file in plain text, so no key is ever among them.
const TERMINAL_ENV: [&str; 6] = [
    "PATH",
    "XDG_STATE_HOME",
    "XDG_CONFIG_HOME",
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "MANDOR_DATA_DIR",
];

// The labels by which a terminal of the core is known again after a new start.
const LABEL_FOLDER: &str = "mandor.folder";
const LABEL_AGENT: &str = "mandor.agent";
const LABEL_CLI: &str = "mandor.cli";
const LABEL_AUTH: &str = "mandor.auth";

/// The open sessions, by id.
#[derive(Debug, Default)]
pub(crate) struct TermHub {
    next: AtomicU32,
    /// Never held across an await.
    sessions: Mutex<HashMap<u32, Session>>,
    /// Held by terminal_open, terminal_list, quit_app and update_install, one at a time.
    pub opening: tokio::sync::Mutex<()>,
    /// `None` without a data folder or the folder of the program.
    pub home: Option<CoreHome>,
    /// The terminals of running tasks. None of what counts or ends sessions here sees them.
    pub tiles: Tiles,
}

/// One open terminal: its folder, what it runs and where it runs.
#[derive(Debug)]
struct Session {
    project: String,
    agent: String,
    who: TermAgent,
    /// A sign-in of the CLI on its subscription, or its installer, which has no folder. It does
    /// not count for the limit of a folder.
    login: bool,
    cols: u16,
    rows: u16,
    run: Run,
}

#[derive(Debug)]
enum Run {
    Window(Arc<Terminal>),
    /// `view` is `None` before the attach and while the core is gone.
    Core {
        address: String,
        view: Option<Attached>,
        ended: bool,
    },
}

/// A view with the mark of its attach, by which the end of a replaced view is told from the
/// end of the current one.
#[derive(Debug)]
struct Attached {
    mark: Arc<AtomicBool>,
    view: CoreView,
}

impl Session {
    fn running(&self) -> bool {
        match &self.run {
            Run::Window(t) => !t.has_exited(),
            Run::Core { ended, .. } => !ended,
        }
    }

    fn info(&self, id: u32, note: Option<String>) -> TermInfo {
        TermInfo {
            id,
            project: self.project.clone(),
            agent: self.agent.clone(),
            cli: self.who.cli.as_str(),
            cli_name: self.who.cli.display_name(),
            auth: self.who.auth.as_str(),
            login: self.login,
            cols: self.cols,
            rows: self.rows,
            survives: matches!(self.run, Run::Core { .. }),
            note,
        }
    }
}

impl TermHub {
    pub fn new(data_dir: Option<&Path>) -> Self {
        // Absolute once: the programs of a terminal start in the folders of the projects.
        let home = data_dir
            .and_then(|d| std::path::absolute(d).ok())
            .and_then(|data| {
                let exe = std::env::current_exe().ok()?;
                Some(CoreHome::new(&data, exe.parent()?))
            });
        Self {
            home,
            ..Self::default()
        }
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<u32, Session>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A terminal number; never used again while the app runs.
    pub fn new_id(&self) -> u32 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// A task's terminal ends only with its task.
    fn refuse_task(&self, id: u32) -> Result<(), String> {
        if self.tiles.get(id).is_some() {
            return Err(tr!(
                "This terminal belongs to a task. Cancel the task to end it.",
                "Terminal ini milik sebuah tugas. Batalkan tugasnya untuk mengakhirinya."
            ));
        }
        Ok(())
    }

    fn insert(&self, session: Session) -> u32 {
        let id = self.new_id();
        self.sessions().insert(id, session);
        id
    }

    /// The folders of the running terminals that count for the limit of 4. Sign-ins do not.
    fn counted_folders(&self) -> Vec<String> {
        self.sessions()
            .values()
            .filter(|s| s.running() && !s.login)
            .map(|s| s.project.clone())
            .collect()
    }

    /// The CLIs of the running sign-ins, in any folder.
    fn running_logins(&self) -> Vec<CliId> {
        self.sessions()
            .values()
            .filter(|s| s.login && s.running())
            .map(|s| s.who.cli)
            .collect()
    }

    /// Sessions whose program still runs, with or without a view.
    pub fn live(&self) -> usize {
        self.sessions().values().filter(|s| s.running()).count()
    }

    /// Running sessions that end with Mandor.
    pub fn window_live(&self) -> usize {
        self.sessions()
            .values()
            .filter(|s| matches!(s.run, Run::Window(_)) && s.running())
            .count()
    }

    /// Whether a terminal runs, or one is being started or the running ones are being read.
    pub fn busy(&self) -> bool {
        self.live() > 0 || self.opening.try_lock().is_err()
    }

    /// Ends the terminals of the window engine and forgets their sessions.
    fn end_window(&self) {
        self.sessions().retain(|_, s| match &s.run {
            Run::Window(t) => {
                t.kill();
                false
            }
            Run::Core { .. } => true,
        });
    }

    /// When the app quits: the terminals of the window engine end, and those of the core
    /// are only detached.
    pub fn detach_all(&self) {
        self.end_window();
        self.sessions().clear();
    }

    /// Makes a session, without a view, of every terminal of the core that Mandor started
    /// and that no running session has, oldest first. Returns the sessions it added.
    fn adopt(&self, live: &[CoreTerminal]) -> Vec<TermInfo> {
        let mut found: Vec<&CoreTerminal> = live.iter().collect();
        found.sort_by_key(|t| t.created_ms);
        let mut added = Vec::new();
        let mut sessions = self.sessions();
        for t in found {
            let known = sessions.values().any(|s| {
                s.running() && matches!(&s.run, Run::Core { address, .. } if *address == t.address)
            });
            if known {
                continue;
            }
            let Some((project, agent, who)) = read_labels(&t.labels) else {
                continue;
            };
            let id = self.new_id();
            let session = Session {
                project,
                agent,
                who,
                login: false,
                cols: t.cols,
                rows: t.rows,
                run: Run::Core {
                    address: t.address.clone(),
                    view: None,
                    ended: false,
                },
            };
            added.push(session.info(id, None));
            sessions.insert(id, session);
        }
        added
    }

    /// Forgets the sessions of the core whose program is not in `live`.
    fn forget_gone(&self, live: &[CoreTerminal]) {
        self.sessions().retain(|_, s| match &s.run {
            Run::Window(_) => true,
            Run::Core { address, ended, .. } => {
                !ended && live.iter().any(|t| &t.address == address)
            }
        });
    }

    /// All sessions, oldest first: ids grow, and older terminals are adopted before a new
    /// one starts.
    fn infos(&self) -> Vec<TermInfo> {
        let mut infos: Vec<TermInfo> = self
            .sessions()
            .iter()
            .map(|(id, s)| s.info(*id, None))
            .collect();
        infos.sort_by_key(|i| i.id);
        infos
    }

    /// The address and size of a session of the core.
    fn core_of(&self, id: u32) -> Option<(String, u16, u16)> {
        let sessions = self.sessions();
        let s = sessions.get(&id)?;
        match &s.run {
            Run::Core { address, .. } => Some((address.clone(), s.cols, s.rows)),
            Run::Window(_) => None,
        }
    }

    /// The address of a session that runs and has no view.
    fn waiting(&self, id: u32) -> Option<String> {
        match &self.sessions().get(&id)?.run {
            Run::Core {
                address,
                view: None,
                ended: false,
            } => Some(address.clone()),
            _ => None,
        }
    }

    /// Stores the view of an attach, unless its session is gone or has ended, or the view
    /// has ended already. `replace` is false for the loop, so that it never takes the
    /// place of a view the window attached meanwhile. `size` is what the attach used.
    fn keep(&self, id: u32, attached: Attached, replace: bool, size: (u16, u16)) {
        let mut sessions = self.sessions();
        let Some(s) = sessions.get_mut(&id) else {
            return;
        };
        let now = (s.cols, s.rows);
        let Run::Core { view, ended, .. } = &mut s.run else {
            return;
        };
        if *ended || attached.mark.load(Ordering::Acquire) || (!replace && view.is_some()) {
            return;
        }
        // The window may have resized while the attach was under way.
        if now != size {
            let _ = attached.view.resize(now.0, now.1);
        }
        *view = Some(attached);
    }

    /// Takes the end of the view with `mark`: the session loses its view, and with
    /// `exited` its program is over. False when that view was replaced or the session is
    /// gone or had ended, so there is nothing to tell the window.
    fn view_ended(&self, id: u32, mark: &Arc<AtomicBool>, exited: bool) -> bool {
        let mut sessions = self.sessions();
        // Under the lock, so that `keep` cannot store this view afterwards.
        mark.store(true, Ordering::Release);
        let Some(Run::Core { view, ended, .. }) = sessions.get_mut(&id).map(|s| &mut s.run) else {
            return false;
        };
        if *ended || view.as_ref().is_some_and(|v| !Arc::ptr_eq(&v.mark, mark)) {
            return false;
        }
        *view = None;
        *ended = exited;
        true
    }

    /// Ends a session that still has no view. False when there is none.
    fn give_up(&self, id: u32) -> bool {
        match self.sessions().get_mut(&id).map(|s| &mut s.run) {
            Some(Run::Core {
                view: None, ended, ..
            }) if !*ended => {
                *ended = true;
                true
            }
            _ => false,
        }
    }
}

fn gone() -> String {
    tr!(
        "this terminal is already closed",
        "terminal ini sudah ditutup"
    )
}

pub(crate) fn closing_error() -> String {
    tr!("Mandor is closing.", "Mandor sedang ditutup.")
}

pub(crate) fn connecting_error() -> String {
    tr!(
        "The terminal is connecting again.",
        "Terminal sedang menyambung lagi."
    )
}

pub(crate) fn silent_error() -> String {
    tr!(
        "The terminals do not answer. Try again in a moment.",
        "Terminal tidak menjawab. Coba lagi sebentar lagi."
    )
}

/// The colors go to the core, which takes only `#rrggbb`.
pub(crate) fn check_colors(colors: &Colors) -> Result<(), String> {
    for color in [&colors.fg, &colors.bg, &colors.cursor] {
        let ok = color
            .strip_prefix('#')
            .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
        if !ok {
            return Err(tr!(
                "a terminal color is not #rrggbb: {color}",
                "warna terminal bukan #rrggbb: {color}"
            ));
        }
    }
    Ok(())
}

fn terminal_env(host: &HostEnv) -> BTreeMap<String, String> {
    TERMINAL_ENV
        .iter()
        .filter_map(|name| Some((name.to_string(), host.get(name)?.to_string())))
        .collect()
}

fn labels(project: &str, agent: &str, who: &TermAgent) -> BTreeMap<String, String> {
    [
        (LABEL_FOLDER, project),
        (LABEL_AGENT, agent),
        (LABEL_CLI, who.cli.as_str()),
        (LABEL_AUTH, who.auth.as_str()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

/// The folder, agent and login of a terminal, when its labels are Mandor's. The model is not
/// kept: it only matters when a program starts.
fn read_labels(labels: &BTreeMap<String, String>) -> Option<(String, String, TermAgent)> {
    let get = |key: &str| labels.get(key).map(String::as_str);
    let cli = get(LABEL_CLI)?;
    let cli = CliId::ALL
        .into_iter()
        .find(|c| panel_supports(*c) && c.as_str() == cli)?;
    let auth = get(LABEL_AUTH)?;
    let auth = [AuthMode::Subscription, AuthMode::ApiKey]
        .into_iter()
        .find(|a| a.as_str() == auth)?;
    let who = TermAgent {
        cli,
        auth,
        model: None,
        effort: None,
    };
    Some((
        get(LABEL_FOLDER)?.to_string(),
        get(LABEL_AGENT)?.to_string(),
        who,
    ))
}

/// What the window gets from a session.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum TermEvent {
    Output { data: String },
    Exit { code: Option<u32> },
}

/// Joins a terminal's output before it crosses to the window. The end of the program is sent
/// after whatever it printed, through the same queue.
#[derive(Clone)]
struct Outbox {
    tx: Sender<OutMsg>,
}

enum OutMsg {
    Output(String),
    Exit(Option<u32>),
}

impl Outbox {
    fn to_channel(channel: Channel<TermEvent>) -> Self {
        Self::spawn(move |event| {
            let _ = channel.send(event);
        })
    }

    fn spawn(mut sink: impl FnMut(TermEvent) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("mandor-term-out".into())
            .spawn(move || run_outbox(rx, &mut sink))
            .expect("cannot start the terminal output thread");
        Self { tx }
    }

    fn output(&self, data: String) {
        let _ = self.tx.send(OutMsg::Output(data));
    }

    fn exit(&self, code: Option<u32>) {
        let _ = self.tx.send(OutMsg::Exit(code));
    }
}

fn run_outbox(rx: Receiver<OutMsg>, sink: &mut impl FnMut(TermEvent)) {
    let mut pending = String::new();
    let mut due: Option<Instant> = None;
    loop {
        // A burst that is long enough goes now; otherwise it waits at most `OUT_FLUSH`.
        if due.is_some_and(|at| Instant::now() >= at) || pending.len() >= OUT_CHUNK {
            if !pending.is_empty() {
                sink(TermEvent::Output {
                    data: std::mem::take(&mut pending),
                });
            }
            due = None;
            continue;
        }
        let msg = match due {
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(msg) => msg,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(msg) => msg,
                Err(_) => break,
            },
        };
        match msg {
            OutMsg::Output(data) => {
                if due.is_none() {
                    due = Some(Instant::now() + OUT_FLUSH);
                }
                pending.push_str(&data);
            }
            OutMsg::Exit(code) => {
                if !pending.is_empty() {
                    sink(TermEvent::Output {
                        data: std::mem::take(&mut pending),
                    });
                }
                sink(TermEvent::Exit { code });
                return;
            }
        }
    }
    if !pending.is_empty() {
        sink(TermEvent::Output { data: pending });
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TermInfo {
    id: u32,
    project: String,
    agent: String,
    cli: &'static str,
    cli_name: &'static str,
    auth: &'static str,
    login: bool,
    cols: u16,
    rows: u16,
    survives: bool,
    note: Option<String>,
}

/// The stored name of a team's agent (`utama` or a helper's mention) and what the terminal
/// runs for it.
pub(crate) fn agent_of(team: &Team, name: &str) -> Result<(String, TermAgent), String> {
    let (stored, spec) = match resolve_mention(team, name) {
        Some(Target::Main) => ("utama".to_string(), &team.main),
        Some(Target::Helper(i)) => (helper_mentions(team)[i].clone(), &team.helpers[i].agent),
        None => {
            return Err(tr!(
                "The team has no agent {name}",
                "Tim tidak punya agen {name}"
            ));
        }
    };
    // The terminal could fall back to the claude.ai login, which would then go to the
    // custom address.
    if spec.provider.is_some() {
        return Err(tr!(
            "An agent with a custom provider cannot run in the terminal",
            "Agen dengan penyedia sendiri belum bisa berjalan di terminal"
        ));
    }
    let who = TermAgent {
        cli: spec.cli,
        auth: spec.auth,
        model: spec.model.clone(),
        effort: spec.effort,
    };
    Ok((stored, who))
}

/// Lets a new terminal in the folder start: at most 4 running terminals per folder. The
/// login does not count, so several terminals may use one subscription. `running` holds the
/// folders of the sessions still running.
pub(crate) fn admit<'a>(
    running: impl Iterator<Item = &'a str>,
    project: &str,
) -> Result<(), String> {
    if running.filter(|folder| *folder == project).count() >= 4 {
        return Err(tr!(
            "This folder already has 4 terminals. Close one first.",
            "Folder ini sudah punya 4 terminal. Tutup salah satu dulu."
        ));
    }
    Ok(())
}

/// Lets a sign-in of `cli` start: only for an agent on its subscription, and not while a sign-in
/// of the same CLI runs, in any folder. `running` holds the CLIs of the sign-ins still running.
pub(crate) fn admit_login(auth: AuthMode, cli: CliId, running: &[CliId]) -> Result<(), String> {
    if auth != AuthMode::Subscription {
        return Err(tr(
            "Only an agent with a subscription login can sign in",
            "Hanya agen dengan login langganan yang bisa masuk",
        )
        .to_string());
    }
    if running.contains(&cli) {
        return Err(tr!(
            "A sign-in or install of {} is already open",
            "Proses masuk atau pemasangan {} sudah terbuka",
            cli.display_name()
        ));
    }
    Ok(())
}

/// Terminals that ran unseen: the window gets them as `TermInfo`s.
const EVENT_TERMINALS: &str = "mandor://terminals";

/// The core, started when none runs, with its running terminals taken in. What it adds is
/// sent to the window at once: the core did not answer `terminal_list`, so what it runs
/// must not stay unseen.
async fn reach(app: &AppHandle, home: &CoreHome) -> Result<Link, String> {
    let mut link = home.ensure().await?;
    let live = link.live().await.map_err(|e| e.message)?;
    let found = app.state::<AppState>().terms.adopt(&live);
    if !found.is_empty() {
        let _ = app.emit(EVENT_TERMINALS, found);
    }
    Ok(link)
}

/// What `terminal_open` starts.
struct Opening<'a> {
    project: &'a str,
    agent: &'a str,
    who: &'a TermAgent,
    cols: u16,
    rows: u16,
    colors: &'a Colors,
}

/// Starts the terminal in the core and attaches to it. After a failure nothing of it is
/// left, and the reason becomes the note of the window engine.
async fn open_in_core(
    app: &AppHandle,
    home: &CoreHome,
    mut link: Link,
    new: &Opening<'_>,
    on_event: &Channel<TermEvent>,
) -> Result<TermInfo, String> {
    let state = app.state::<AppState>();
    let bin = home.programs().map_err(|e| {
        tr!(
            "cannot prepare the terminal core: {e}",
            "core terminal tidak bisa disiapkan: {e}"
        )
    })?;
    let helper = bin.join("mandor-terminal.exe");
    let data = home.dir().parent().unwrap_or(home.dir());
    // Only the main agent gets the MCP link.
    let mcp = new.agent == "utama" && state.pipe.link().is_some();
    if mcp {
        crate::mcp::write_link(&helper, data, &home.dir().join("mcp.json"))
            .map_err(|e| e.to_string())?;
    }
    let run = CoreRun {
        argv: crate::agent::run_argv(&helper, data, new.who, mandor_core::lang(), mcp),
        cwd: PathBuf::from(new.project),
        env: terminal_env(&HostEnv::from_process()),
        labels: labels(new.project, new.agent, new.who),
        cols: new.cols,
        rows: new.rows,
        colors: Some(new.colors.clone()),
    };
    let failure = match link.run(&run).await {
        Ok(started) => {
            let session = Session {
                project: new.project.to_string(),
                agent: new.agent.to_string(),
                who: new.who.clone(),
                login: false,
                cols: new.cols,
                rows: new.rows,
                run: Run::Core {
                    address: started.address,
                    view: None,
                    ended: false,
                },
            };
            let info = session.info(0, None);
            // In the hub before the attach: the program may end before the view is stored.
            let id = state.terms.insert(session);
            match attach(app.clone(), id, new.colors.clone(), on_event.clone(), true).await {
                Ok(()) => return Ok(TermInfo { id, ..info }),
                Err(e) => {
                    state.terms.sessions().remove(&id);
                    e
                }
            }
        }
        Err(e) => e.message,
    };
    end_unknown(&state.terms, home, new.project, new.agent).await;
    Err(failure)
}

/// Ends what a failed start left in the core: older terminals are all in the hub and
/// `opening` is held, so an unknown one of this folder and agent is this call's.
async fn end_unknown(hub: &TermHub, home: &CoreHome, project: &str, agent: &str) {
    // A new link: the old one may be out of step.
    let Some(mut link) = home.running().await else {
        return;
    };
    let Ok(live) = link.live().await else {
        return;
    };
    let unknown: Vec<String> = {
        let sessions = hub.sessions();
        live.into_iter()
            .filter(|t| {
                read_labels(&t.labels).is_some_and(|(p, a, _)| p == project && a == agent)
                    && !sessions.values().any(
                        |s| matches!(&s.run, Run::Core { address, .. } if *address == t.address),
                    )
            })
            .map(|t| t.address)
            .collect()
    };
    for address in unknown {
        // The window engine takes over whether this works or not.
        let _ = link.kill(&address).await;
    }
}

/// Attaches the window to a session of the core. Boxed, because the end of a view can start
/// [`reconnect`], which calls this again.
fn attach(
    app: AppHandle,
    id: u32,
    colors: Colors,
    on_event: Channel<TermEvent>,
    replace: bool,
) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send>> {
    Box::pin(async move {
        let state = app.state::<AppState>();
        let hub = &state.terms;
        let (address, cols, rows) = hub.core_of(id).ok_or_else(gone)?;
        let link = match &hub.home {
            Some(home) => home.running().await,
            None => None,
        };
        let link = link.ok_or_else(silent_error)?;
        let mark = Arc::new(AtomicBool::new(false));
        let outbox = Outbox::to_channel(on_event.clone());
        let end = {
            let (app, mark, colors) = (app.clone(), mark.clone(), colors.clone());
            let outbox = outbox.clone();
            move |end| match end {
                ViewEnd::Exited(code) => {
                    if app.state::<AppState>().terms.view_ended(id, &mark, true) {
                        outbox.exit(code);
                    }
                }
                // The core is gone, not the program.
                ViewEnd::Lost => {
                    if app.state::<AppState>().terms.view_ended(id, &mark, false) {
                        tauri::async_runtime::spawn(reconnect(app, id, colors, on_event));
                    }
                }
            }
        };
        let view = link
            .attach(
                &address,
                cols,
                rows,
                Some(&colors),
                move |data| outbox.output(data),
                end,
            )
            .await
            .map_err(|e| e.message)?;
        let attached = Attached { mark, view };
        hub.keep(id, attached, replace, (cols, rows));
        Ok(())
    })
}

/// Waits for a core that was lost: its holder keeps the programs and starts it again.
async fn reconnect(app: AppHandle, id: u32, colors: Colors, on_event: Channel<TermEvent>) {
    let state = app.state::<AppState>();
    let hub = &state.terms;
    let deadline = tokio::time::Instant::now() + RECONNECT_FOR;
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(RECONNECT_EVERY).await;
        // Closed, ended, or the window attached meanwhile.
        let Some(address) = hub.waiting(id) else {
            return;
        };
        let Some(home) = &hub.home else {
            break;
        };
        let Some(mut link) = home.running().await else {
            continue;
        };
        let Ok(live) = link.live().await else {
            continue;
        };
        if !live.iter().any(|t| t.address == address) {
            break;
        }
        // Clears the screen: the first paint of the attach brings it back whole.
        let _ = on_event.send(TermEvent::Output {
            data: "\x1bc".into(),
        });
        let again = attach(app.clone(), id, colors.clone(), on_event.clone(), false);
        if again.await.is_ok() {
            return;
        }
    }
    if hub.give_up(id) {
        let _ = on_event.send(TermEvent::Exit { code: None });
    }
}

/// Starts an agent of the folder's Tim in the folder.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn terminal_open(
    app: AppHandle,
    state: State<'_, AppState>,
    project: String,
    agent: String,
    login: Option<bool>,
    cols: u16,
    rows: u16,
    colors: Colors,
    on_event: Channel<TermEvent>,
) -> Result<TermInfo, String> {
    let hub = &state.terms;
    // Held until the session is in the hub, so two opens cannot both pass the limits.
    let _opening = hub.opening.lock().await;
    if state.engine.is_closing() {
        return Err(closing_error());
    }
    check_colors(&colors)?;
    let login = login == Some(true);
    let (name, who, host) = {
        let c = state.config();
        let p = c.project(&project).ok_or_else(open_folder_first)?;
        let team_id = p.team_id.clone().ok_or_else(no_team_yet)?;
        let team = c.team(&team_id).ok_or_else(team_deleted)?;
        let (name, who) = agent_of(team, &agent)?;
        let host = crate::engine::session_env(who.cli, who.auth);
        (name, who, host)
    };
    // Only the main agent gets the MCP link.
    let mcp = if name == "utama" {
        state.pipe.link()
    } else {
        None
    };
    // Also checks what the core's helper would find wrong too late, such as a missing key.
    let spec = if login {
        admit_login(who.auth, who.cli, &hub.running_logins())?;
        plan_login(who.cli, &host, &PathBuf::from(&project), cols, rows)?
    } else {
        plan(&who, &host, &PathBuf::from(&project), cols, rows, mcp)?
    };

    let mut note = None;
    let mut core = None;
    // A sign-in always runs in the window engine, so that it ends with Mandor.
    if !login {
        if let Some(home) = hub.home.as_ref().filter(|h| h.available()) {
            match reach(&app, home).await {
                Ok(link) => core = Some((home, link)),
                Err(e) => note = Some(e),
            }
        }
        admit(hub.counted_folders().iter().map(String::as_str), &project)?;
    }
    if let Some((home, link)) = core {
        let new = Opening {
            project: &project,
            agent: &name,
            who: &who,
            cols,
            rows,
            colors: &colors,
        };
        match open_in_core(&app, home, link, &new, &on_event).await {
            Ok(info) => return Ok(info),
            Err(e) => note = Some(e),
        }
    }

    let outbox = Outbox::to_channel(on_event);
    let terminal = Terminal::spawn(
        &spec,
        {
            let out = outbox.clone();
            move |data| out.output(data)
        },
        move |code| outbox.exit(code),
    )?;
    let session = Session {
        project,
        agent: name,
        who,
        login,
        cols,
        rows,
        run: Run::Window(Arc::new(terminal)),
    };
    let info = session.info(0, note);
    let id = hub.insert(session);
    Ok(TermInfo { id, ..info })
}

/// Runs the maker's installer of a CLI, or with `login` its own sign-in, in a terminal of a
/// dialog. The user pressed the button for it, and types the login there.
#[tauri::command]
pub(crate) async fn program_open(
    state: State<'_, AppState>,
    cli: CliId,
    login: bool,
    cols: u16,
    rows: u16,
    colors: Colors,
    on_event: Channel<TermEvent>,
) -> Result<TermInfo, String> {
    let hub = &state.terms;
    let _opening = hub.opening.lock().await;
    if state.engine.is_closing() {
        return Err(closing_error());
    }
    check_colors(&colors)?;
    admit_login(AuthMode::Subscription, cli, &hub.running_logins())?;
    let spec = if login {
        // It belongs to no project, so it runs where nothing of one is in reach.
        let folder = std::env::temp_dir();
        let host = crate::engine::session_env(cli, AuthMode::Subscription);
        plan_login(cli, &host, &folder, cols, rows)?
    } else {
        let installer = installers().iter().find(|i| i.cli == cli).ok_or_else(|| {
            tr!(
                "Mandor cannot install {}. Follow the instructions of its maker",
                "Mandor tidak bisa memasang {}. Ikuti petunjuk pembuatnya",
                cli.display_name()
            )
        })?;
        plan_install(installer, &HostEnv::from_process(), cols, rows)?
    };
    let outbox = Outbox::to_channel(on_event);
    let terminal = Terminal::spawn(
        &spec,
        {
            let out = outbox.clone();
            move |data| out.output(data)
        },
        move |code| outbox.exit(code),
    )?;
    let session = Session {
        project: String::new(),
        agent: cli.as_str().to_string(),
        who: TermAgent {
            cli,
            auth: AuthMode::Subscription,
            model: None,
            effort: None,
        },
        login: true,
        cols,
        rows,
        run: Run::Window(Arc::new(terminal)),
    };
    let info = session.info(0, None);
    let id = hub.insert(session);
    Ok(TermInfo { id, ..info })
}

/// The terminals that still run, for a window that starts.
#[tauri::command]
pub(crate) async fn terminal_list(state: State<'_, AppState>) -> Result<Vec<TermInfo>, String> {
    let hub = &state.terms;
    let _opening = hub.opening.lock().await;
    // Their window is gone.
    hub.end_window();
    let link = match &hub.home {
        Some(home) => home.running().await,
        None => None,
    };
    let Some(mut link) = link else {
        return Ok(Vec::new());
    };
    let live = link.live().await.map_err(|e| e.message)?;
    hub.adopt(&live);
    hub.forget_gone(&live);
    Ok(hub.infos())
}

/// Shows a terminal of the core in the window.
#[tauri::command]
pub(crate) async fn terminal_attach(
    app: AppHandle,
    id: u32,
    colors: Colors,
    on_event: Channel<TermEvent>,
) -> Result<(), String> {
    let tile = app.state::<AppState>().terms.tiles.get(id);
    if let Some(tile) = tile {
        let outbox = Outbox::to_channel(on_event);
        tile.subscribe(move |data| outbox.output(data.to_string()));
        return Ok(());
    }
    attach(app, id, colors, on_event, true).await
}

/// What the user typed or pasted in the panel, as it is.
#[tauri::command]
pub(crate) fn terminal_input(
    state: State<'_, AppState>,
    id: u32,
    data: String,
) -> Result<(), String> {
    if let Some(tile) = state.terms.tiles.get(id) {
        return tile.input(data.as_bytes());
    }
    // A write can block, so it happens after the lock on the sessions is released.
    let terminal = match &state.terms.sessions().get(&id).ok_or_else(gone)?.run {
        Run::Window(t) => t.clone(),
        Run::Core { ended: true, .. } => {
            return Err(tr!("the terminal is closed", "terminal sudah tertutup"));
        }
        Run::Core { view: Some(a), .. } => return a.view.write_input(data.as_bytes()),
        Run::Core { view: None, .. } => return Err(connecting_error()),
    };
    terminal.write_input(data.as_bytes())
}

#[tauri::command]
pub(crate) fn terminal_resize(
    state: State<'_, AppState>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    if let Some(tile) = state.terms.tiles.get(id) {
        return tile.resize(cols, rows);
    }
    let terminal = {
        let mut sessions = state.terms.sessions();
        let s = sessions.get_mut(&id).ok_or_else(gone)?;
        // The next attach uses it.
        (s.cols, s.rows) = (cols, rows);
        match &s.run {
            Run::Window(t) => t.clone(),
            Run::Core { view: Some(a), .. } => return a.view.resize(cols, rows),
            Run::Core { view: None, .. } => return Ok(()),
        }
    };
    terminal.resize(cols, rows)
}

/// Ends the program and forgets the session.
#[tauri::command]
pub(crate) async fn terminal_close(state: State<'_, AppState>, id: u32) -> Result<(), String> {
    let hub = &state.terms;
    hub.refuse_task(id)?;
    let address = match hub.sessions().get(&id).map(|s| &s.run) {
        None => return Ok(()),
        Some(Run::Core {
            address,
            ended: false,
            ..
        }) => Some(address.clone()),
        Some(Run::Window(t)) => {
            t.kill();
            None
        }
        Some(Run::Core { .. }) => None,
    };
    // A running program of the core: the session stays unless it is ended.
    if let Some(address) = address {
        let link = match &hub.home {
            Some(home) => home.running().await,
            None => None,
        };
        let mut link = link.ok_or_else(silent_error)?;
        link.kill(&address).await.map_err(|e| e.message)?;
    }
    hub.sessions().remove(&id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(cli: CliId, auth: AuthMode) -> TermAgent {
        TermAgent {
            cli,
            auth,
            model: None,
            effort: None,
        }
    }

    fn team() -> Team {
        serde_json::from_value(serde_json::json!({
            "schema": mandor_core::team::TEAM_SCHEMA,
            "id": "t1",
            "name": "Web",
            "main": { "cli": "claude", "auth": "subscription" },
            "helpers": [
                { "role": "reviewer", "cli": "codex", "auth": "subscription", "model": "gpt-x" },
                { "role": "reviewer", "cli": "claude", "auth": "api_key", "model": "m", "provider": "my-gw" }
            ]
        }))
        .expect("the team JSON is valid")
    }

    #[test]
    fn admit_allows_four_terminals_per_folder() {
        assert!(admit(["/w/Web"; 3].into_iter(), "/w/Web").is_ok());
        assert_eq!(
            admit(["/w/Web"; 4].into_iter(), "/w/Web"),
            Err("This folder already has 4 terminals. Close one first.".to_string())
        );
        assert!(admit(["/w/Web"; 4].into_iter(), "/w/Other").is_ok());
    }

    #[test]
    fn admit_allows_a_second_codex_subscription_terminal() {
        let codex = agent(CliId::Codex, AuthMode::Subscription);
        let running = [("/w/Web", &codex)];
        for folder in ["/w/Web", "/w/Other"] {
            let folders = running.iter().map(|(project, _)| *project);
            assert!(admit(folders, folder).is_ok(), "{folder}");
        }
    }

    #[test]
    fn agent_of_resolves_the_team_agents() {
        let team = team();
        let (name, who) = agent_of(&team, "@main").expect("the main agent");
        assert_eq!(name, "utama");
        assert_eq!(who.cli, CliId::Claude);
        assert_eq!(who.auth, AuthMode::Subscription);
        let (name, who) = agent_of(&team, "reviewer").expect("the first helper");
        assert_eq!(name, "reviewer");
        assert_eq!(who.cli, CliId::Codex);
        assert_eq!(who.auth, AuthMode::Subscription);
        assert_eq!(who.model.as_deref(), Some("gpt-x"));
        assert_eq!(
            agent_of(&team, "nobody").unwrap_err(),
            "The team has no agent nobody"
        );
        assert_eq!(
            agent_of(&team, "reviewer2").unwrap_err(),
            "An agent with a custom provider cannot run in the terminal"
        );
    }

    fn core_session(address: &str, ended: bool) -> Session {
        Session {
            project: "/w/Web".into(),
            agent: "utama".into(),
            who: agent(CliId::Claude, AuthMode::Subscription),
            login: false,
            cols: 80,
            rows: 24,
            run: Run::Core {
                address: address.into(),
                view: None,
                ended,
            },
        }
    }

    fn sign_in(cli: CliId, ended: bool) -> Session {
        Session {
            login: true,
            who: agent(cli, AuthMode::Subscription),
            ..core_session("sign-in", ended)
        }
    }

    #[test]
    fn a_sign_in_does_not_take_one_of_the_four_places() {
        let hub = TermHub::default();
        for address in ["t1", "t2", "t3"] {
            hub.insert(core_session(address, false));
        }
        hub.insert(sign_in(CliId::Codex, false));
        assert_eq!(hub.counted_folders().len(), 3);
        assert!(admit(hub.counted_folders().iter().map(String::as_str), "/w/Web").is_ok());
        hub.insert(core_session("t4", false));
        assert!(admit(hub.counted_folders().iter().map(String::as_str), "/w/Web").is_err());
    }

    #[test]
    fn a_second_sign_in_of_the_same_cli_waits_for_the_first() {
        let hub = TermHub::default();
        let id = hub.insert(sign_in(CliId::Codex, false));
        let refused = admit_login(AuthMode::Subscription, CliId::Codex, &hub.running_logins());
        assert!(refused.expect_err("one is open").contains("already open"));
        assert!(admit_login(AuthMode::Subscription, CliId::Claude, &hub.running_logins()).is_ok());
        assert!(hub.give_up(id));
        assert!(admit_login(AuthMode::Subscription, CliId::Codex, &hub.running_logins()).is_ok());
    }

    #[test]
    fn a_sign_in_is_refused_for_an_api_key_agent() {
        let err = admit_login(AuthMode::ApiKey, CliId::Codex, &[]).expect_err("api key");
        assert_eq!(
            err,
            "Only an agent with a subscription login can sign in".to_string()
        );
        assert!(admit_login(AuthMode::Subscription, CliId::Codex, &[]).is_ok());
    }

    fn core_terminal(
        address: &str,
        created_ms: i64,
        labels: BTreeMap<String, String>,
    ) -> CoreTerminal {
        CoreTerminal {
            address: address.into(),
            state: "live".into(),
            cols: 100,
            rows: 30,
            labels,
            created_ms,
        }
    }

    #[test]
    fn adopt_takes_the_unknown_terminals_oldest_first() {
        let claude = agent(CliId::Claude, AuthMode::Subscription);
        let ours = labels("/w/Web", "utama", &claude);
        let mut foreign = ours.clone();
        foreign.insert(LABEL_CLI.into(), "vim".into());
        let live = [
            core_terminal("t3", 30, ours.clone()),
            core_terminal("t1", 10, ours.clone()),
            core_terminal("t2", 20, foreign),
            core_terminal("t4", 40, BTreeMap::new()),
        ];
        let hub = TermHub::default();
        assert_eq!(hub.adopt(&live).len(), 2);
        assert!(hub.adopt(&live).is_empty());
        let addresses: Vec<String> = hub
            .infos()
            .iter()
            .map(|i| hub.core_of(i.id).expect("a core session").0)
            .collect();
        assert_eq!(addresses, ["t1", "t3"]);
        let first = &hub.infos()[0];
        assert_eq!((first.cols, first.rows, first.survives), (100, 30, true));
    }

    #[test]
    fn a_task_terminal_is_not_listed_counted_or_closed() {
        let hub = TermHub::default();
        let id = hub.new_id();
        crate::stage::tests::add_tile(&hub.tiles, id);
        assert!(hub.infos().is_empty());
        assert_eq!((hub.live(), hub.window_live(), hub.busy()), (0, 0, false));
        hub.detach_all();
        assert!(hub.tiles.get(id).is_some());
        assert_eq!(
            hub.refuse_task(id),
            Err("This terminal belongs to a task. Cancel the task to end it.".to_string())
        );
        assert!(hub.refuse_task(id + 1).is_ok());
        assert!(hub.insert(core_session("t1", false)) > id);
    }

    #[test]
    fn busy_counts_a_terminal_that_is_being_started() {
        let hub = TermHub::default();
        assert!(!hub.busy());
        let guard = hub.opening.try_lock().expect("free");
        assert!(hub.busy());
        drop(guard);
        assert!(!hub.busy());
    }

    #[test]
    fn a_terminal_gets_only_these_variables() {
        assert_eq!(
            TERMINAL_ENV,
            [
                "PATH",
                "XDG_STATE_HOME",
                "XDG_CONFIG_HOME",
                "CLAUDE_CONFIG_DIR",
                "CODEX_HOME",
                "MANDOR_DATA_DIR",
            ]
        );
        let mut host = HostEnv::default();
        for name in TERMINAL_ENV {
            host.set(name, "x");
        }
        host.set("ANTHROPIC_API_KEY", "secret");
        host.set("OPENAI_API_KEY", "secret");
        host.set("HOME", "h");
        let env = terminal_env(&host);
        let mut expected = TERMINAL_ENV.to_vec();
        expected.sort_unstable();
        assert_eq!(env.keys().collect::<Vec<_>>(), expected);
        assert!(terminal_env(&HostEnv::default()).is_empty());
    }

    #[test]
    fn the_labels_read_back() {
        let who = agent(CliId::Codex, AuthMode::ApiKey);
        assert_eq!(
            read_labels(&labels("/w/Web", "reviewer", &who)),
            Some(("/w/Web".to_string(), "reviewer".to_string(), who))
        );
    }

    #[test]
    fn a_color_is_rrggbb() {
        let colors = |fg: &str| Colors {
            fg: fg.into(),
            bg: "#000000".into(),
            cursor: "#A1b2C3".into(),
        };
        assert!(check_colors(&colors("#ffffff")).is_ok());
        for bad in ["", "ffffff", "#fff", "#gggggg", "#ffffff0", "red"] {
            assert!(check_colors(&colors(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn live_counts_core_sessions_without_a_view_until_they_end() {
        let hub = TermHub::default();
        hub.insert(core_session("t1", false));
        hub.insert(core_session("t2", true));
        assert_eq!(hub.live(), 1);
        assert_eq!(hub.window_live(), 0);
    }

    #[test]
    fn a_lost_view_waits_for_the_core_and_an_ended_program_does_not() {
        let hub = TermHub::default();
        let mark = Arc::new(AtomicBool::new(false));
        let id = hub.insert(core_session("t1", false));
        assert!(hub.view_ended(id, &mark, false));
        assert_eq!(hub.waiting(id).as_deref(), Some("t1"));
        assert_eq!(hub.live(), 1);
        assert!(hub.view_ended(id, &mark, true));
        assert_eq!(hub.waiting(id), None);
        assert!(!hub.view_ended(id, &mark, true), "the end is told once");
        let id = hub.insert(core_session("t2", false));
        assert!(hub.give_up(id));
        assert!(!hub.give_up(id));
        assert_eq!(hub.live(), 0);
    }

    #[test]
    fn joined_output_arrives_before_the_end() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let outbox = Outbox::spawn(move |event| sink.lock().unwrap().push(event));
        outbox.output("one ".into());
        outbox.output("two".into());
        outbox.exit(Some(7));
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && seen.lock().unwrap().len() < 2 {
            thread::sleep(Duration::from_millis(5));
        }
        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 2);
        match (&events[0], &events[1]) {
            (TermEvent::Output { data }, TermEvent::Exit { code }) => {
                assert_eq!(data, "one two");
                assert_eq!(*code, Some(7));
            }
            other => panic!("unexpected events: {other:?}"),
        }
    }

    #[test]
    fn dropping_the_outbox_sends_what_was_joined() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let outbox = Outbox::spawn(move |event| sink.lock().unwrap().push(event));
        outbox.output("kept".into());
        drop(outbox);
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline && seen.lock().unwrap().is_empty() {
            thread::sleep(Duration::from_millis(5));
        }
        let events = seen.lock().unwrap();
        assert_eq!(events.len(), 1);
        match &events[0] {
            TermEvent::Output { data } => assert_eq!(data, "kept"),
            other => panic!("unexpected event: {other:?}"),
        }
    }
}
