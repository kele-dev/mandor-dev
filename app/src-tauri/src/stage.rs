//! A task in a terminal: the app's [`TerminalStage`]. It runs the interactive CLI of one task
//! in a window-engine terminal, follows the turns it reports and decides when the task ends.
//! The window shows the terminal in the helper's tile and says what the user does there.
//! Nothing of the prompt, the messages or the output goes to a log.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mandor_core::spec::TaskSpec;
use mandor_core::team::{Target, Team, resolve_mention};
use mandor_core::{CliId, tr};
use mandor_runner::{
    Runner, StageEnd, StageError, StageFuture, StageRun, Task, TerminalStage, TurnRecord, read_turn,
};
use mandor_term::{JobPlan, Terminal, clamp_size, plan_job, write_job_hook};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Notify, oneshot};

use crate::{AppState, notify};

/// Event that tells the window about a task's terminal; `ended` is the last one.
pub(crate) const EVENT_TASK_TERMINAL: &str = "mandor://task-terminal";

/// How long the user has to keep the terminal open after a turn ended.
const COUNTDOWN: Duration = Duration::from_secs(10);
/// How often the turn file is read.
const POLL: Duration = Duration::from_millis(250);
/// How long a turn may still arrive after the program ended.
const LAST_TURN: Duration = Duration::from_secs(1);
/// How often the turn file is read while a turn may still arrive after the program ended.
const TURN_STEP: Duration = Duration::from_millis(20);
/// How long the programs of a terminal may take to end.
const END_LIMIT: Duration = Duration::from_secs(15);

/// Whether the task of `spec`, given to `mention` of `team`, runs in a terminal. Verification
/// runs, tasks with a budget and tasks without a helper stay in the background.
pub(crate) fn runs_in_terminal(
    team: &Team,
    mention: &str,
    spec: &TaskSpec,
    verification: bool,
) -> bool {
    let Some(Target::Helper(i)) = resolve_mention(team, mention) else {
        return false;
    };
    let Some(helper) = team.helpers.get(i) else {
        return false;
    };
    let fits = |cli: CliId, auth, custom: bool| {
        cli.terminal_auth() == Some(auth) && (!custom || cli == CliId::Omp)
    };
    !verification
        // Of the CLIs that work in a terminal, only Codex's screen starts with pictures.
        && (spec.images.is_empty() || spec.cli == CliId::Codex)
        && spec.budget_usd.is_none()
        && helper.in_terminal
        && helper.agent.cli == spec.cli
        && fits(
            helper.agent.cli,
            helper.agent.auth,
            helper.agent.provider.is_some(),
        )
        && fits(spec.cli, spec.auth, spec.provider.is_some())
}

/// Lets `task` run in a terminal of the tile of `agent` in `project`.
pub(crate) fn seat(
    app: &AppHandle,
    runner: Arc<Runner>,
    task: &mut Task,
    project: String,
    agent: String,
    limit: Option<Duration>,
) {
    let stage = AppStage {
        app: app.clone(),
        runner,
        project,
        agent,
    };
    task.use_terminal(Arc::new(stage), limit);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TaskState {
    Working,
    Counting,
    Held,
    Sending,
    Ended,
}

/// When a task in a terminal ends. Every change goes through one lock, so the first one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Machine {
    state: TaskState,
    /// The end of the countdown, only while counting.
    until: Option<Instant>,
    /// A key or paste since the start or the last turn end.
    touched: bool,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            state: TaskState::Working,
            until: None,
            touched: false,
        }
    }
}

impl Machine {
    fn set(&mut self, state: TaskState) {
        self.state = state;
        self.until = None;
    }

    /// A turn ended. True when the terminal now waits for the user.
    fn turn(&mut self, now: Instant) -> bool {
        match self.state {
            TaskState::Working | TaskState::Counting if self.touched => self.set(TaskState::Held),
            TaskState::Working | TaskState::Counting => {
                self.state = TaskState::Counting;
                self.until = Some(now + COUNTDOWN);
            }
            TaskState::Held => {}
            TaskState::Sending | TaskState::Ended => return false,
        }
        self.touched = false;
        self.state == TaskState::Held
    }

    /// The user pressed a key, pasted or chose to keep talking.
    fn hold(&mut self) {
        match self.state {
            TaskState::Working => self.touched = true,
            TaskState::Counting => self.set(TaskState::Held),
            _ => {}
        }
    }

    /// Send now, or send the result; with no finished turn the task ends without a message.
    fn send(&mut self) {
        if matches!(
            self.state,
            TaskState::Working | TaskState::Counting | TaskState::Held
        ) {
            self.set(TaskState::Sending);
        }
    }

    /// True once the task is to be sent: by the user or by the end of the countdown.
    fn tick(&mut self, now: Instant) -> bool {
        if self.until.is_some_and(|until| now >= until) {
            self.set(TaskState::Sending);
        }
        self.state == TaskState::Sending
    }

    fn takes_input(&self) -> bool {
        !matches!(self.state, TaskState::Sending | TaskState::Ended)
    }

    /// What is left of the countdown, in whole seconds.
    fn seconds(&self, now: Instant) -> Option<u64> {
        self.until
            .map(|u| u.saturating_duration_since(now).as_millis().div_ceil(1000) as u64)
    }
}

/// The turns of the thread that got the prompt; other threads are ignored.
#[derive(Debug, Default)]
struct Turns {
    newest: Option<TurnRecord>,
}

impl Turns {
    /// True when `turn` is a new end of a turn of the task.
    fn take(&mut self, turn: TurnRecord) -> bool {
        let new = match &self.newest {
            Some(last) => last.thread_id == turn.thread_id && last.turn_id != turn.turn_id,
            None => turn.has_prompt,
        };
        if new {
            self.newest = Some(turn);
        }
        new
    }
}

/// Why the run of a terminal is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Cancelled,
    Exited(Option<u32>),
    Sent,
    Limit,
}

fn outcome(why: Why, turn: Option<TurnRecord>) -> StageEnd {
    match (why, turn) {
        (Why::Cancelled, _) => StageEnd::Cancelled,
        (_, Some(turn)) => StageEnd::Turn {
            message: turn.message,
            thread_id: turn.thread_id,
        },
        (Why::Exited(code), None) => StageEnd::NoTurn {
            code: code.map(|c| c as i32),
        },
        (Why::Sent, None) => StageEnd::NoTurn { code: None },
        (Why::Limit, None) => StageEnd::TimedOut,
    }
}

/// What the window gets about one task terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct TaskTerminal {
    task_id: String,
    terminal: u32,
    project: String,
    agent: String,
    cols: u16,
    rows: u16,
    state: TaskState,
    seconds: Option<u64>,
}

#[derive(Debug)]
struct Inner {
    machine: Machine,
    cols: u16,
    rows: u16,
}

/// One running task terminal.
#[derive(Debug)]
pub(crate) struct Tile {
    id: u32,
    task_id: String,
    project: String,
    agent: String,
    /// `None` only in tests.
    terminal: Option<Arc<Terminal>>,
    /// Never held across an await.
    inner: Mutex<Inner>,
    /// Wakes the run, which alone sends the events, so that they stay in order.
    changed: Notify,
}

impl Tile {
    fn new(
        id: u32,
        task_id: String,
        project: String,
        agent: String,
        terminal: Option<Arc<Terminal>>,
        (cols, rows): (u16, u16),
    ) -> Self {
        Self {
            id,
            task_id,
            project,
            agent,
            terminal,
            inner: Mutex::new(Inner {
                machine: Machine::default(),
                cols,
                rows,
            }),
            changed: Notify::new(),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn view(&self) -> TaskTerminal {
        let inner = self.inner();
        TaskTerminal {
            task_id: self.task_id.clone(),
            terminal: self.id,
            project: self.project.clone(),
            agent: self.agent.clone(),
            cols: inner.cols,
            rows: inner.rows,
            state: inner.machine.state,
            seconds: inner.machine.seconds(Instant::now()),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Machine)) {
        change(&mut self.inner().machine);
        self.changed.notify_one();
    }

    pub fn input(&self, data: &[u8]) -> Result<(), String> {
        if !self.inner().machine.takes_input() {
            return Err(tr!(
                "the task is ending; its terminal takes no more input",
                "tugas sedang diakhiri; terminalnya tidak menerima ketikan lagi"
            ));
        }
        match &self.terminal {
            Some(terminal) => terminal.write_input(data),
            None => Ok(()),
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        {
            let mut inner = self.inner();
            (inner.cols, inner.rows) = clamp_size(cols, rows);
        }
        match &self.terminal {
            Some(terminal) => terminal.resize(cols, rows),
            None => Ok(()),
        }
    }

    pub fn subscribe(&self, on_output: impl FnMut(&str) + Send + 'static) {
        if let Some(terminal) = &self.terminal {
            terminal.subscribe(on_output);
        }
    }
}

/// The task terminals that run, by the number they share with the user's terminals.
#[derive(Debug, Default)]
pub(crate) struct Tiles(Mutex<HashMap<u32, Arc<Tile>>>);

impl Tiles {
    fn map(&self) -> MutexGuard<'_, HashMap<u32, Arc<Tile>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn add(&self, tile: Arc<Tile>) {
        self.map().insert(tile.id, tile);
    }

    pub fn get(&self, id: u32) -> Option<Arc<Tile>> {
        self.map().get(&id).cloned()
    }

    fn of_task(&self, task_id: &str) -> Result<Arc<Tile>, String> {
        self.map()
            .values()
            .find(|t| t.task_id == task_id)
            .cloned()
            .ok_or_else(|| {
                tr!(
                    "this task has no terminal",
                    "tugas ini tidak punya terminal"
                )
            })
    }
}

/// The tile of a run; dropping it, however the run ends, sends the last event.
struct Seated {
    app: AppHandle,
    tile: Arc<Tile>,
}

impl Drop for Seated {
    fn drop(&mut self) {
        self.tile.inner().machine.set(TaskState::Ended);
        self.app
            .state::<AppState>()
            .terms
            .tiles
            .map()
            .remove(&self.tile.id);
        let _ = self.app.emit(EVENT_TASK_TERMINAL, self.tile.view());
    }
}

struct AppStage {
    app: AppHandle,
    runner: Arc<Runner>,
    project: String,
    agent: String,
}

impl TerminalStage for AppStage {
    fn run<'a>(
        &'a self,
        run: StageRun,
        started: Box<dyn FnOnce(u32) + Send + 'a>,
        cancel: Pin<&'a mut (dyn Future<Output = ()> + Send)>,
    ) -> StageFuture<'a> {
        Box::pin(self.drive(run, started, cancel))
    }
}

impl AppStage {
    /// Starts the CLI of the task; `Err` says why nothing runs.
    fn start(&self, run: &StageRun) -> Result<(Terminal, oneshot::Receiver<Option<u32>>), String> {
        let state = self.app.state::<AppState>();
        // The same copy of the helper program that the user's terminals use.
        let home = state.terms.home.as_ref().ok_or_else(|| {
            tr!(
                "the helper program mandor-terminal is missing",
                "program pembantu mandor-terminal tidak ada"
            )
        })?;
        let helper: PathBuf = home
            .programs()
            .map_err(|e| {
                tr!(
                    "cannot prepare the helper program: {e}",
                    "program pembantu tidak bisa disiapkan: {e}"
                )
            })?
            .join("mandor-terminal.exe");
        let job = JobPlan {
            cli: run.cli,
            prompt: &run.prompt,
            writes: run.writes,
            model: run.model.as_deref(),
            effort: run.effort,
            resume: run.resume.as_deref(),
            images: &run.images,
            turn_file: &run.turn_file,
            helper: &helper,
            env: &run.env,
        };
        let spec = plan_job(&job, self.runner.host(), &run.cwd)?;
        write_job_hook(&job)?;
        let (exit_tx, exit_rx) = oneshot::channel();
        let terminal = Terminal::spawn_task(&spec, move |code| {
            let _ = exit_tx.send(code);
        })?;
        Ok((terminal, exit_rx))
    }

    async fn drive<'a>(
        &'a self,
        run: StageRun,
        started: Box<dyn FnOnce(u32) + Send + 'a>,
        mut cancel: Pin<&'a mut (dyn Future<Output = ()> + Send)>,
    ) -> Result<StageEnd, StageError> {
        let state = self.app.state::<AppState>();
        if state.engine.is_closing() {
            return Ok(StageEnd::Cancelled);
        }
        let (terminal, mut exit) = self.start(&run).map_err(StageError)?;
        let terminal = Arc::new(terminal);
        if let Some(pid) = terminal.pid() {
            started(pid);
        }
        let tile = Arc::new(Tile::new(
            state.terms.new_id(),
            run.task_id.clone(),
            self.project.clone(),
            self.agent.clone(),
            Some(terminal.clone()),
            (120, 30),
        ));
        state.terms.tiles.add(tile.clone());
        let _seated = Seated {
            app: self.app.clone(),
            tile: tile.clone(),
        };

        let clock = Instant::now();
        let mut turns = Turns::default();
        let mut sent = None;
        let mut poll = tokio::time::interval(POLL);
        let why = loop {
            self.publish(&tile, &mut sent);
            tokio::select! {
                biased;
                () = &mut cancel => break Why::Cancelled,
                code = &mut exit => break Why::Exited(code.ok().flatten()),
                () = tile.changed.notified() => {}
                _ = poll.tick() => {}
            }
            // The turn first: a new one restarts the countdown before its end is looked at.
            if self.take_turn(&run, &tile, &mut turns) {
                self.tell_user(&run.task_id);
            }
            if tile.inner().machine.tick(Instant::now()) {
                break Why::Sent;
            }
            if clock.elapsed() >= run.total {
                break Why::Limit;
            }
        };
        if let Why::Exited(_) = why {
            // `turn-ended` may still be writing; its turn is taken as soon as it is there.
            Self::arrive_turn(&run.turn_file, &mut turns, LAST_TURN).await;
        }
        self.take_turn(&run, &tile, &mut turns);
        // No input from here on.
        tile.inner().machine.set(TaskState::Sending);
        self.publish(&tile, &mut sent);
        terminal.kill();
        if !terminal.wait_empty(END_LIMIT).await {
            return Ok(StageEnd::StillRunning);
        }
        // Quitting must apply nothing, whatever ended the run.
        let why = if state.engine.is_closing() {
            Why::Cancelled
        } else {
            why
        };
        Ok(outcome(why, turns.newest))
    }

    /// Reads the turn file. True when a turn ended and the terminal now waits for the user.
    fn take_turn(&self, run: &StageRun, tile: &Tile, turns: &mut Turns) -> bool {
        let new = read_turn(&run.turn_file).is_some_and(|turn| turns.take(turn));
        new && tile.inner().machine.turn(Instant::now())
    }

    /// Sends an event when the terminal changed; a new size alone is the window's own doing.
    fn publish(&self, tile: &Tile, sent: &mut Option<Machine>) {
        let mut now = tile.inner().machine;
        // Not part of what the window sees.
        now.touched = false;
        if *sent != Some(now) {
            *sent = Some(now);
            let _ = self.app.emit(EVENT_TASK_TERMINAL, tile.view());
        }
    }

    /// Reads the turn file until a new turn arrives or `budget` ends. True when one arrived.
    async fn arrive_turn(file: &Path, turns: &mut Turns, budget: Duration) -> bool {
        let deadline = Instant::now() + budget;
        loop {
            if read_turn(file).is_some_and(|turn| turns.take(turn)) {
                return true;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            tokio::time::sleep(TURN_STEP.min(left)).await;
        }
    }

    fn tell_user(&self, task_id: &str) {
        let state = self.app.state::<AppState>();
        if let Some(info) = state
            .engine
            .live_tasks()
            .into_iter()
            .find(|i| i.task_id == task_id)
        {
            notify::show(&self.app, &info, notify::held(&info));
        }
    }
}

/// The task terminals that run, for a window that starts or reloads.
#[tauri::command]
pub(crate) fn task_terminals(state: State<'_, AppState>) -> Vec<TaskTerminal> {
    let tiles: Vec<Arc<Tile>> = state.terms.tiles.map().values().cloned().collect();
    let mut all: Vec<TaskTerminal> = tiles.iter().map(|t| t.view()).collect();
    all.sort_by_key(|t| t.terminal);
    all
}

/// The user pressed a key or pasted, or chose to keep talking. Not async, so that it comes
/// before the input it belongs to.
#[tauri::command]
pub(crate) fn task_terminal_hold(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    state.terms.tiles.of_task(&task_id)?.change(Machine::hold);
    Ok(())
}

/// Send now, or send the result.
#[tauri::command]
pub(crate) fn task_terminal_send(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    state.terms.tiles.of_task(&task_id)?.change(Machine::send);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use mandor_core::spec::test_spec;
    use mandor_core::{AuthMode, TaskKind};

    use super::*;

    /// A tile without a program.
    pub(crate) fn add_tile(tiles: &Tiles, id: u32) -> Arc<Tile> {
        let tile = Arc::new(Tile::new(
            id,
            format!("task-{id}"),
            "/w/Web".into(),
            "reviewer".into(),
            None,
            (120, 30),
        ));
        tiles.add(tile.clone());
        tile
    }

    fn turn(thread: &str, id: &str, has_prompt: bool) -> TurnRecord {
        TurnRecord {
            thread_id: thread.into(),
            turn_id: id.into(),
            message: format!("answer {id}"),
            has_prompt,
        }
    }

    #[test]
    fn an_untouched_turn_end_counts_down_and_sends() {
        let start = Instant::now();
        let mut m = Machine::default();
        assert!(!m.turn(start));
        assert_eq!(m.state, TaskState::Counting);
        assert_eq!(m.seconds(start), Some(10));
        assert!(!m.tick(start + Duration::from_secs(9)));
        // A newer turn starts the countdown again.
        m.turn(start + Duration::from_secs(9));
        assert!(!m.tick(start + COUNTDOWN));
        assert!(m.tick(start + Duration::from_secs(19)));
        assert_eq!((m.state, m.seconds(start)), (TaskState::Sending, None));
        assert!(!m.takes_input());
    }

    #[test]
    fn a_key_before_the_turn_end_is_remembered_until_then() {
        let now = Instant::now();
        let mut m = Machine::default();
        m.hold();
        assert_eq!(m.state, TaskState::Working);
        assert!(m.turn(now));
        assert_eq!(m.state, TaskState::Held);
        // Held stays held, also without a key before the next turn end.
        assert!(m.turn(now));
        assert!(!m.tick(now + Duration::from_secs(3600)));
        assert!(m.takes_input());
        m.send();
        assert_eq!(m.state, TaskState::Sending);
    }

    #[test]
    fn a_key_in_the_countdown_holds_and_the_first_change_wins() {
        let now = Instant::now();
        let end = now + COUNTDOWN;
        let mut key_first = Machine::default();
        key_first.turn(now);
        // Keep talking, and a turn that the user starts, come the same way.
        key_first.hold();
        assert!(!key_first.tick(end));
        assert_eq!(key_first.state, TaskState::Held);

        let mut end_first = Machine::default();
        end_first.turn(now);
        assert!(end_first.tick(end));
        end_first.hold();
        assert!(!end_first.turn(end));
        assert_eq!(end_first.state, TaskState::Sending);

        let mut send_now = Machine::default();
        send_now.send();
        assert_eq!(send_now.state, TaskState::Sending);

        let mut turn_first = Machine::default();
        turn_first.turn(now);
        turn_first.send();
        assert!(turn_first.tick(now));
    }

    #[tokio::test]
    async fn a_turn_that_arrives_after_the_end_is_taken_without_the_whole_wait() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("turn.json");
        let mut turns = Turns::default();
        let writer = {
            let file = file.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(40)).await;
                let written = turn("task", "t1", true);
                std::fs::write(file, serde_json::to_vec(&written).unwrap()).unwrap();
            })
        };
        let started = Instant::now();
        let got = AppStage::arrive_turn(&file, &mut turns, LAST_TURN).await;
        writer.await.unwrap();
        assert!(got);
        assert!(
            started.elapsed() < LAST_TURN / 2,
            "waited {:?}",
            started.elapsed()
        );
        assert_eq!(
            turns.newest.as_ref().map(|t| t.turn_id.as_str()),
            Some("t1")
        );
    }

    #[tokio::test]
    async fn no_turn_after_the_end_waits_out_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("turn.json");
        let mut turns = Turns::default();
        let started = Instant::now();
        let got = AppStage::arrive_turn(&file, &mut turns, Duration::from_millis(60)).await;
        assert!(!got);
        assert!(started.elapsed() >= Duration::from_millis(50));
    }

    #[test]
    fn only_the_thread_with_the_prompt_counts() {
        let mut turns = Turns::default();
        assert!(!turns.take(turn("sub", "1", false)));
        assert!(turns.take(turn("task", "1", true)));
        assert!(!turns.take(turn("task", "1", true)));
        assert!(!turns.take(turn("sub", "2", true)));
        assert!(turns.take(turn("task", "2", false)));
        assert_eq!(turns.newest, Some(turn("task", "2", false)));
    }

    #[test]
    fn the_end_of_a_run_follows_the_newest_turn() {
        let kept = || Some(turn("task", "1", true));
        let sent = StageEnd::Turn {
            message: "answer 1".into(),
            thread_id: "task".into(),
        };
        for why in [Why::Exited(Some(1)), Why::Sent, Why::Limit] {
            assert_eq!(outcome(why, kept()), sent, "{why:?}");
        }
        assert_eq!(outcome(Why::Cancelled, kept()), StageEnd::Cancelled);
        assert_eq!(outcome(Why::Sent, None), StageEnd::NoTurn { code: None });
        assert_eq!(
            outcome(Why::Exited(Some(3)), None),
            StageEnd::NoTurn { code: Some(3) }
        );
        assert_eq!(outcome(Why::Limit, None), StageEnd::TimedOut);
    }

    #[test]
    fn a_sending_terminal_refuses_input() {
        let tiles = Tiles::default();
        let tile = add_tile(&tiles, 7);
        assert!(tile.input(b"a").is_ok());
        tile.change(|m| {
            m.turn(Instant::now());
            m.send();
        });
        assert_eq!(
            tile.input(b"a"),
            Err("the task is ending; its terminal takes no more input".to_string())
        );
        assert!(tiles.of_task("task-7").is_ok());
        assert_eq!(
            tiles.of_task("other").map(|_| ()),
            Err("this task has no terminal".to_string())
        );
    }

    #[test]
    fn only_a_helper_with_the_option_and_the_right_login_runs_in_a_terminal() {
        let team: Team = serde_json::from_value(serde_json::json!({
            "schema": mandor_core::team::TEAM_SCHEMA,
            "id": "t1",
            "name": "Web",
            "main": { "cli": "claude", "auth": "subscription" },
            "helpers": [
                { "role": "reviewer", "cli": "codex", "auth": "subscription", "in_terminal": true },
                { "role": "reviewer", "cli": "codex", "auth": "subscription" },
                { "role": "reviewer", "cli": "claude", "auth": "subscription", "in_terminal": true },
                { "role": "reviewer", "cli": "agy", "auth": "subscription", "in_terminal": true },
                { "role": "reviewer", "cli": "opencode", "auth": "api_key", "in_terminal": true },
                { "role": "reviewer", "cli": "opencode", "auth": "subscription", "in_terminal": true },
                { "role": "reviewer", "cli": "opencode", "auth": "api_key", "provider": "gw", "in_terminal": true },
                { "role": "reviewer", "cli": "omp", "auth": "api_key", "provider": "gw", "in_terminal": true }
            ]
        }))
        .expect("team");
        let mut spec = test_spec(CliId::Codex, TaskKind::Review);
        spec.auth = AuthMode::Subscription;
        spec.budget_usd = None;
        spec.provider = None;
        assert!(runs_in_terminal(&team, "reviewer", &spec, false));
        assert!(!runs_in_terminal(&team, "reviewer", &spec, true));
        assert!(!runs_in_terminal(&team, "reviewer2", &spec, false));
        assert!(!runs_in_terminal(&team, "reviewer3", &spec, false));
        assert!(!runs_in_terminal(&team, "@main", &spec, false));
        assert!(!runs_in_terminal(&team, "nobody", &spec, false));
        spec.budget_usd = Some(1.0);
        assert!(!runs_in_terminal(&team, "reviewer", &spec, false));
        spec.budget_usd = None;
        spec.cli = CliId::Agy;
        assert!(!runs_in_terminal(&team, "reviewer", &spec, false));
        assert!(runs_in_terminal(&team, "reviewer4", &spec, false));
        for (helper, cli, auth, provider, want) in [
            ("reviewer5", CliId::Opencode, AuthMode::ApiKey, false, true),
            (
                "reviewer6",
                CliId::Opencode,
                AuthMode::Subscription,
                false,
                false,
            ),
            ("reviewer7", CliId::Opencode, AuthMode::ApiKey, true, false),
            ("reviewer8", CliId::Omp, AuthMode::ApiKey, true, true),
        ] {
            let mut spec = test_spec(cli, TaskKind::Review);
            spec.auth = auth;
            spec.budget_usd = None;
            spec.provider = provider.then(|| {
                serde_json::from_value(serde_json::json!({
                    "id": "gw",
                    "name": "Gateway",
                    "api": "openai_chat",
                    "base_url": "http://127.0.0.1:1/v1"
                }))
                .expect("provider")
            });
            assert_eq!(
                runs_in_terminal(&team, helper, &spec, false),
                want,
                "{helper}"
            );
        }
    }
}
