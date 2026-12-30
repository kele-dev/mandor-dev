//! The task engine of the app: it starts tasks on a Tim's helper agents, streams their
//! events to the window, queues messages for a busy agent, and cancels. Tasks of the
//! Penulis kode and Penguji roles write in their own worktree ("Tulis aman", see
//! `mandor-runner`); the folder's write mode decides whether their changes are applied
//! by themselves or wait for the user.
//!
//! Each helper agent runs one task at a time, and helpers with a subscription login share
//! that one turn per CLI, across all teams; a message sent while it is busy waits in the
//! queue. The tray can pause the queue. The ToS checks happen twice: the Tim is
//! checked before a task is queued, and the runner checks the policy again when the
//! worker starts.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use mandor_adapters::HostEnv;
use mandor_core::policy::PolicyCtx;
use mandor_core::team::{self, Target, Team};
use mandor_core::{
    AgentEvent, ApplyMode, ApplyState, ApprovalAnswer, ApprovalDecision, ApprovalKind, AuthMode,
    CliId, ContextRef, Effort, ErrorKind, RunStatus, TaskKind, TaskSpec, Timeouts, WorkerResult,
    Ymd, tr,
};
use mandor_runner::{LiveInput, Runner, TaskRequest};
use mandor_store::Origin;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::watch;

use crate::config::{AppConfig, WriteMode};
use crate::reminder::Reminders;
use crate::{AppState, notify, stage};

/// Event names the window listens to.
pub(crate) const EVENT_TASK: &str = "mandor://task";
pub(crate) const EVENT_STEP: &str = "mandor://step";
pub(crate) const EVENT_COUNTS: &str = "mandor://counts";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Queued,
    Running,
    Done,
}

/// What the window knows about a task.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct TaskInfo {
    pub task_id: String,
    pub project: String,
    pub team_id: String,
    /// `@` name of the agent, for example `reviewer`.
    pub agent: String,
    pub cli: String,
    pub cli_name: &'static str,
    pub auth: String,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    /// The name of the custom provider, when the task runs on one.
    pub provider: Option<String>,
    pub kind: String,
    pub goal: String,
    /// Tasks that write: the paths they may change (empty: the whole folder).
    pub scope: Vec<String>,
    /// Tasks that write: `auto` or `manual`.
    pub apply: Option<&'static str>,
    pub accept: Option<String>,
    pub phase: Phase,
    pub result: Option<WorkerResult>,
    /// How many earlier answers went along when the task was sent.
    pub earlier: usize,
    /// How long it may run, all rounds together.
    pub limit_ms: u64,
    /// The question of the Spending Guard that waits for an answer. It is here too, so that a
    /// window that loads again still shows it.
    pub ask: Option<AgentEvent>,
    /// Who started the task: `"app"` (the window) or `"mcp"` (the `mandor` CLI through the pipe).
    pub origin: &'static str,
}

impl TaskInfo {
    /// A new run starts: the window shows the worker that has the task now.
    fn take_next_run(&mut self, cli: CliId, model: Option<String>, auth: AuthMode) {
        // The same worker again (rounds) keeps its provider. Another one is a catalog
        // worker; a task on a custom provider never gets one.
        if self.cli != cli.as_str() || self.model != model || self.auth != auth.as_str() {
            self.provider = None;
        }
        self.cli = cli.as_str().to_string();
        self.cli_name = cli.display_name();
        self.auth = auth.as_str().to_string();
        self.model = model;
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verification {
    Blind {
        other_scope: Vec<String>,
    },
    Review(mandor_runner::PatchInputs),
    Revise {
        task_id: String,
        /// The review whose answer the revision takes along.
        #[serde(default)]
        review: Option<String>,
    },
}

/// What a task from the window takes along. A verification judges on its own; only a revision
/// gets the one review that asked for it.
pub(crate) fn sent_context(
    runner: &Runner,
    project: &Path,
    topic_unix: i64,
    verification: bool,
    review: Option<&str>,
) -> Vec<ContextRef> {
    if verification {
        review
            .and_then(|id| runner.context_ref(id))
            .into_iter()
            .collect()
    } else {
        runner.topic(project, topic_unix)
    }
}

/// How a task from the window should run, from the folder's settings and the message.
#[derive(Debug, Clone, Default)]
pub(crate) struct TaskOptions {
    pub mode: WriteMode,
    pub accept: Option<String>,
    /// Run in the fresh worktree before the worker (`/setup`).
    pub setup: Option<String>,
    /// From `@path` in the message.
    pub scope: Vec<String>,
    /// The folder's time limit (`/batas`); it holds for tasks that read too.
    pub limit_minutes: Option<u32>,
    /// The folder's budget per task (`/anggaran`).
    pub budget_usd: Option<f64>,
    /// The folder's most runs until the check passes (`/putaran`).
    pub rounds: Option<u8>,
    pub spending: mandor_core::SpendingGuard,
    /// Tasks of the folder made after this go along (`/new`).
    pub topic_unix: i64,
    /// The folder's notes.
    pub notes: Vec<String>,
    pub verification: Option<Verification>,
    /// The finished task this one answers, as comments on its diff do.
    pub reply_to: Option<String>,
    /// Names of kept pictures that go along.
    pub images: Vec<String>,
    /// The running task this one waits for, so that it sees what that one made.
    pub after: Option<String>,
}

/// The notes a task from the window gets. A blind check and a review of the verification
/// judge on their own.
pub(crate) fn sent_notes(notes: Vec<String>, verification: Option<&Verification>) -> Vec<String> {
    match verification {
        None | Some(Verification::Revise { .. }) => notes,
        Some(Verification::Blind { .. } | Verification::Review(_)) => vec![],
    }
}

/// The rounds a task gets: the folder's, for a task from the window that writes, has a
/// check and is no verification. A reviewer or planner in the same folder runs as always.
fn task_rounds(
    rounds: Option<u8>,
    origin: Origin,
    writes: bool,
    has_check: bool,
    verification: bool,
) -> Option<u8> {
    rounds.filter(|_| matches!(origin, Origin::App) && writes && has_check && !verification)
}

/// The queue a helper's task waits in. A subscription login takes one background task at a
/// time, so all its agents share a queue; every other agent has its own.
fn queue_key(team_id: &str, index: usize, cli: CliId, auth: AuthMode) -> String {
    match auth {
        AuthMode::Subscription => format!("subscription/{}", cli.as_str()),
        AuthMode::ApiKey => format!("{team_id}/{index}"),
    }
}

/// Whether the task behind `end` ended well, once it is over. True without one.
async fn ended_well(end: Option<watch::Receiver<Option<bool>>>) -> bool {
    match end {
        // A sender that is gone without a word: the task never got to an end.
        Some(mut end) => match end.wait_for(Option::is_some).await {
            Ok(ok) => *ok == Some(true),
            Err(_) => false,
        },
        None => true,
    }
}

/// The time limits of a task: those of its kind, with the total from the folder when it
/// has one. A worker may not be silent for longer than the whole task may take.
fn task_timeouts(kind: TaskKind, limit_minutes: Option<u32>) -> Timeouts {
    let mut t = Timeouts::for_kind(kind);
    if let Some(minutes) = limit_minutes {
        t.total_ms = u64::from(minutes) * 60 * 1000;
        t.idle_ms = t.idle_ms.min(t.total_ms);
    }
    t
}

#[derive(Debug, Clone, Serialize)]
struct StepEvent<'a> {
    task_id: &'a str,
    event: &'a AgentEvent,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub(crate) struct Counts {
    pub running: usize,
    pub queued: usize,
    pub paused: bool,
}

#[derive(Debug)]
struct Live {
    info: TaskInfo,
    cancel: watch::Sender<bool>,
    /// Answers to the worker's approval requests (cards in the conversation) and
    /// messages added to its running turn.
    input: tokio::sync::mpsc::UnboundedSender<LiveInput>,
    /// The queue a task of the window waits in; empty for one of the pipe.
    queue: String,
    /// The edited message that takes this task's place while it waits.
    next: Option<Box<Waiting>>,
    /// Whether the task ended well, once it did, for those that wait for it.
    ended: watch::Sender<Option<bool>>,
    /// Where the answer to the question in `info.ask` goes, with the id of that question.
    paid: Option<(String, tokio::sync::oneshot::Sender<bool>)>,
}

/// A task of the window with everything it needs once its agent is free.
#[derive(Debug)]
struct Waiting {
    task_id: String,
    runner: Arc<Runner>,
    task: mandor_runner::Task,
    cancel: watch::Receiver<bool>,
    /// The task whose waiting changes these ones take the place of.
    answers: Option<String>,
}

/// What a waiting task does when it is its turn, or when it was cancelled.
#[derive(Debug)]
enum Turn {
    Run,
    /// Its message was edited: the edited one runs in its place.
    Replaced(Box<Waiting>),
}

#[derive(Debug)]
pub(crate) struct Engine {
    runner: RwLock<Arc<Runner>>,
    live: Mutex<HashMap<String, Live>>,
    /// Local checks have no worker or API usage, but quit and update must wait for them.
    checks: Mutex<HashMap<String, watch::Sender<bool>>>,
    /// One lock per agent (`team_id/index`): an agent runs one task at a time.
    agents: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    paused: watch::Sender<bool>,
    /// Set when the app quits: no task is admitted after it, and running ones are cancelled.
    closing: AtomicBool,
    /// The usage-limit reminders of the logins, see `reminder`.
    pub reminders: Reminders,
}

impl Engine {
    pub fn new(config: &AppConfig) -> Self {
        let (paused, _) = watch::channel(false);
        Self {
            runner: RwLock::new(Arc::new({
                let runner = new_runner(config);
                runner.clean_up_later();
                runner
            })),
            live: Mutex::new(HashMap::new()),
            checks: Mutex::new(HashMap::new()),
            agents: Mutex::new(HashMap::new()),
            paused,
            closing: AtomicBool::new(false),
            reminders: Reminders::default(),
        }
    }

    pub fn runner(&self) -> Arc<Runner> {
        self.runner
            .read()
            .map(|r| r.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    /// Builds a new runner after the keys, the providers or the settings changed.
    /// Running tasks keep the runner they started with. The caller holds the config
    /// lock, so an older config cannot replace a newer one; this takes no config lock.
    pub fn reload(&self, config: &AppConfig) {
        let fresh = Arc::new(new_runner(config));
        match self.runner.write() {
            Ok(mut r) => *r = fresh,
            Err(e) => *e.into_inner() = fresh,
        }
    }

    pub fn counts(&self) -> Counts {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        Counts {
            running: live
                .values()
                .filter(|l| l.info.phase == Phase::Running)
                .count()
                + self.checks.lock().unwrap_or_else(|e| e.into_inner()).len(),
            queued: live
                .values()
                .filter(|l| l.info.phase == Phase::Queued)
                .count(),
            paused: *self.paused.borrow(),
        }
    }

    pub fn active(&self) -> usize {
        let c = self.counts();
        c.running + c.queued
    }

    pub fn live_tasks(&self) -> Vec<TaskInfo> {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        let mut v: Vec<TaskInfo> = live.values().map(|l| l.info.clone()).collect();
        v.sort_by(|a, b| a.task_id.cmp(&b.task_id));
        v
    }

    pub fn set_paused(&self, app: &AppHandle, paused: bool) {
        self.paused.send_replace(paused);
        self.publish_counts(app);
    }

    pub fn cancel(&self, task_id: &str) -> bool {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        match live.get(task_id) {
            Some(l) => {
                l.cancel.send_replace(true);
                true
            }
            None => self.runner().request_cancel(task_id),
        }
    }

    /// Sends the user's answer to a running task's approval request. False when the task
    /// is not running in this window.
    pub fn answer_approval(&self, app: &AppHandle, task_id: &str, answer: ApprovalAnswer) -> bool {
        let reply = {
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            let Some(l) = live.get_mut(task_id) else {
                return false;
            };
            match l.paid.take_if(|(id, _)| *id == answer.approval_id) {
                Some((_, reply)) => {
                    l.info.ask = None;
                    reply
                }
                None => return l.input.send(LiveInput::Approval(answer)).is_ok(),
            }
        };
        // Money is allowed for this one run only, whatever else was answered.
        let sent = reply
            .send(answer.decision == ApprovalDecision::Accept)
            .is_ok();
        self.step(
            app,
            task_id,
            &AgentEvent::ApprovalResolved {
                approval_id: answer.approval_id,
                decision: Some(answer.decision),
            },
        );
        sent
    }

    /// Shows the question of the Spending Guard on the task's card. Gives `reply` back when no
    /// card can show it. A reply that is dropped, when the task ends, denies the run.
    fn ask_paid(
        &self,
        app: &AppHandle,
        spec: &TaskSpec,
        reason: String,
        reply: tokio::sync::oneshot::Sender<bool>,
    ) -> Result<(), tokio::sync::oneshot::Sender<bool>> {
        static NUMBER: AtomicU64 = AtomicU64::new(1);
        let id = format!("paid-{}", NUMBER.fetch_add(1, Ordering::Relaxed));
        let ask = AgentEvent::ApprovalRequest {
            approval_id: id.clone(),
            kind: ApprovalKind::PaidRun,
            command: None,
            cwd: Some(spec.cwd.clone()),
            reason: Some(reason),
        };
        {
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            let Some(l) = live.get_mut(&spec.task_id) else {
                return Err(reply);
            };
            l.info.ask = Some(ask.for_display());
            l.paid = Some((id, reply));
        }
        self.step(app, &spec.task_id, &ask);
        Ok(())
    }

    /// The folder of a task that waits or runs.
    fn project_of(&self, task_id: &str) -> Option<String> {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        live.get(task_id).map(|l| l.info.project.clone())
    }

    /// Adds a message to a running task's turn. False when the task is not running in
    /// this window or its worker cannot take one (only Codex through the app server can).
    pub async fn steer(&self, task_id: &str, text: String) -> bool {
        let (reply, answer) = tokio::sync::oneshot::channel();
        let sent = {
            let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            live.get(task_id).is_some_and(|l| {
                l.info.phase == Phase::Running
                    && l.input.send(LiveInput::Steer { text, reply }).is_ok()
            })
        };
        sent && answer.await.unwrap_or(false)
    }

    pub fn cancel_all(&self) {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        for l in live.values() {
            l.cancel.send_replace(true);
        }
        for tx in self
            .checks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
        {
            tx.send_replace(true);
        }
    }

    pub fn begin_check(
        &self,
        app: &AppHandle,
        project: &str,
    ) -> Result<watch::Receiver<bool>, String> {
        let (tx, rx) = watch::channel(false);
        {
            let mut checks = self.checks.lock().unwrap_or_else(|e| e.into_inner());
            if self.is_closing() || checks.contains_key(project) {
                return Err(tr!(
                    "Cannot start another check now",
                    "Tidak bisa memulai cek lain sekarang"
                ));
            }
            checks.insert(project.into(), tx);
        }
        self.publish_counts(app);
        Ok(rx)
    }

    pub fn end_check(&self, app: &AppHandle, project: &str) {
        self.checks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(project);
        self.publish_counts(app);
    }

    pub fn cancel_check(&self, project: &str) -> bool {
        if let Some(tx) = self
            .checks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(project)
        {
            tx.send_replace(true);
            return true;
        }
        false
    }

    fn publish_counts(&self, app: &AppHandle) {
        let counts = self.counts();
        let _ = app.emit(EVENT_COUNTS, counts);
        crate::tray::show_counts(app, counts);
    }

    fn agent_lock(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut agents = self.agents.lock().unwrap_or_else(|e| e.into_inner());
        agents
            .entry(key.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    fn update(&self, task_id: &str, f: impl FnOnce(&mut TaskInfo)) -> Option<TaskInfo> {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        let l = live.get_mut(task_id)?;
        f(&mut l.info);
        Some(l.info.clone())
    }

    fn register(
        &self,
        info: &TaskInfo,
        cancel: watch::Sender<bool>,
        input: tokio::sync::mpsc::UnboundedSender<LiveInput>,
        queue: String,
    ) {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        live.insert(
            info.task_id.clone(),
            Live {
                info: info.clone(),
                cancel,
                input,
                queue,
                next: None,
                ended: watch::channel(None).0,
                paid: None,
            },
        );
    }

    /// Registers a task that is about to queue: counts, the window and the tray see it.
    /// A task admitted while the app quits is cancelled at once.
    pub fn begin(
        &self,
        app: &AppHandle,
        info: &TaskInfo,
        cancel: watch::Sender<bool>,
        input: tokio::sync::mpsc::UnboundedSender<LiveInput>,
        queue: String,
    ) {
        self.register(info, cancel, input, queue);
        let _ = app.emit(EVENT_TASK, info);
        self.publish_counts(app);
        if self.is_closing() {
            self.cancel(&info.task_id);
        }
    }

    /// Gives the place of the queued task `old` to `next`. Hands `next` back when `old` has
    /// started, ended or was replaced already: from then on it cannot be edited.
    fn replace(&self, old: &str, next: Box<Waiting>) -> Result<(), Box<Waiting>> {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        match live.get_mut(old) {
            Some(l)
                if l.info.phase == Phase::Queued
                    && l.info.origin == "app"
                    && l.next.is_none()
                    && !*l.cancel.borrow() =>
            {
                l.next = Some(next);
                l.cancel.send_replace(true);
                Ok(())
            }
            _ => Err(next),
        }
    }

    /// The queue `old` waits in, while its message can still be edited.
    fn editable(&self, old: &str) -> Option<String> {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        live.get(old)
            .filter(|l| {
                l.info.phase == Phase::Queued
                    && l.info.origin == "app"
                    && l.next.is_none()
                    && !*l.cancel.borrow()
            })
            .map(|l| l.queue.clone())
    }

    /// Cancels `old` if it has not started. Its edited message goes to another queue.
    fn withdraw(&self, old: &str) -> bool {
        let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        live.get(old).is_some_and(|l| {
            let waits = l.info.phase == Phase::Queued && !*l.cancel.borrow();
            if waits {
                l.cancel.send_replace(true);
            }
            waits
        })
    }

    /// Decides in one step whether the task runs or an edited one does: after `Run` nothing
    /// can take its place any more.
    fn take_turn(&self, task_id: &str) -> Turn {
        let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = live.get_mut(task_id) {
            if let Some(next) = l.next.take() {
                return Turn::Replaced(next);
            }
            l.info.phase = Phase::Running;
        }
        Turn::Run
    }

    /// The end of a task that still runs or waits, or the outcome of one that already ended.
    fn end_of(&self, task_id: &str) -> watch::Receiver<Option<bool>> {
        if let Some(l) = self
            .live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(task_id)
        {
            return l.ended.subscribe();
        }
        let runner = self.runner();
        let ok = runner
            .load_result(task_id)
            .map(|r| matches!(r.status, RunStatus::Ok))
            .or_else(|| {
                runner
                    .task_row(task_id)
                    .map(|row| matches!(row.state, mandor_store::TaskState::Done(RunStatus::Ok)))
            })
            .unwrap_or(false);
        watch::channel(Some(ok)).1
    }

    /// Waits for the agent and for the queue to run, then runs the task. An edited message
    /// takes over the place in the queue: `lock` stays the same wait. With `after`, the place
    /// is only taken once that task is over; when it did not end well this one never starts,
    /// because it was sent to look at what that one made.
    async fn wait_and_run(
        self: Arc<Self>,
        app: AppHandle,
        lock: Arc<tokio::sync::Mutex<()>>,
        after: Option<watch::Receiver<Option<bool>>>,
        mut waiting: Box<Waiting>,
    ) {
        let place = async move {
            if !ended_well(after).await {
                return None;
            }
            Some(lock.lock_owned().await)
        };
        tokio::pin!(place);
        let mut guard = None;
        loop {
            let cancelled = tokio::select! {
                biased;
                _ = waiting.cancel.wait_for(|c| *c) => true,
                () = async {
                    if guard.is_none() {
                        guard = Some((&mut place).await);
                    }
                    if !matches!(guard, Some(None)) {
                        self.wait_unpaused().await;
                    }
                } => matches!(guard, Some(None)),
            };
            match self.take_turn(&waiting.task_id) {
                Turn::Replaced(next) => {
                    let old = std::mem::replace(&mut waiting, next);
                    // Its own end does not hold up the edited one.
                    tauri::async_runtime::spawn(self.clone().run(app.clone(), old, true));
                }
                Turn::Run => {
                    self.clone().run(app, waiting, cancelled).await;
                    return;
                }
            }
        }
    }

    /// Runs a task to its end; one that was cancelled first only gets its result.
    async fn run(self: Arc<Self>, app: AppHandle, waiting: Box<Waiting>, cancelled: bool) {
        let Waiting {
            task_id,
            runner,
            mut task,
            mut cancel,
            answers,
        } = *waiting;
        if cancelled {
            task.cancel_before_start();
        }
        self.mark_running(&app, &task_id);
        let engine = self.clone();
        let step_app = app.clone();
        let step_id = task_id.clone();
        let stop = async move {
            let _ = cancel.wait_for(|c| *c).await;
        };
        let finished = runner
            .execute_observed(task, stop, move |event| {
                engine.step(&step_app, &step_id, event);
            })
            .await;
        self.finish(&app, &task_id, &finished.result);
        // The new changes hold the old ones, which the runner then discards.
        if let Some(old) = answers
            && let Some(write) = runner.write_record(&old)
            && write.state == ApplyState::Discarded
        {
            crate::mcp::emit_change(&app, &old, &write);
        }
    }

    /// The task has its slot and starts its worker.
    pub fn mark_running(&self, app: &AppHandle, task_id: &str) {
        if let Some(i) = self.update(task_id, |i| i.phase = Phase::Running) {
            let _ = app.emit(EVENT_TASK, &i);
        }
        self.publish_counts(app);
    }

    /// One event of the worker, for the window.
    pub fn step(&self, app: &AppHandle, task_id: &str, event: &AgentEvent) {
        if let AgentEvent::NextRun {
            cli, model, auth, ..
        } = event
        {
            let info = self.update(task_id, |i| i.take_next_run(*cli, model.clone(), *auth));
            if let Some(i) = &info {
                let _ = app.emit(EVENT_TASK, i);
            }
        }
        // The only way events reach the window.
        let shown = event.for_display();
        let _ = app.emit(
            EVENT_STEP,
            StepEvent {
                task_id,
                event: &shown,
            },
        );
        if let AgentEvent::ApprovalRequest { kind, .. } = event {
            let info = {
                let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
                live.get(task_id).map(|l| l.info.clone())
            };
            if let Some(info) = info {
                notify::show(app, &info, notify::approval(&info, *kind));
            }
        }
    }

    /// The task ended: its result is kept, and it leaves the live tasks.
    pub fn finish(&self, app: &AppHandle, task_id: &str, result: &WorkerResult) {
        let done = self.update(task_id, |i| {
            i.phase = Phase::Done;
            i.result = Some(result.clone());
        });
        if let Some(i) = &done {
            let _ = app.emit(EVENT_TASK, i);
        }
        {
            let mut live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(l) = live.remove(task_id) {
                l.ended
                    .send_replace(Some(matches!(result.status, RunStatus::Ok)));
            }
        }
        self.publish_counts(app);
        if let Some(info) = done {
            self.reminders.note(
                &info.task_id,
                &info.project,
                &info.goal,
                info.origin == "app",
                result,
                crate::commands::now_unix(),
            );
            let approve_mode = app
                .state::<AppState>()
                .config()
                .project(&info.project)
                .is_some_and(|p| p.write_mode == WriteMode::Approve);
            if let Some(notice) = notify::ended(&info, result, approve_mode) {
                notify::show(app, &info, notice);
            }
        }
    }

    /// Resolves when the queue is not paused.
    pub async fn wait_unpaused(&self) {
        let mut paused = self.paused.subscribe();
        let _ = paused.wait_for(|p| !*p).await;
    }

    /// Marks the app as quitting. Set before `cancel_all`, so no task slips past it.
    /// An update that is then refused clears it again.
    pub fn set_closing(&self, closing: bool) {
        self.closing.store(closing, Ordering::SeqCst);
    }

    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }

    /// Queues `goal` for the agent `mention` of `team` in `project`, and returns the task
    /// at once. The task runs when the agent is free and the queue is not paused. With
    /// `replaces` it takes the place of that task, whose message was edited while it waited.
    #[allow(clippy::too_many_arguments)]
    pub fn submit(
        self: &Arc<Self>,
        app: &AppHandle,
        project: PathBuf,
        team: &Team,
        mention: &str,
        goal: String,
        mut options: TaskOptions,
        replaces: Option<String>,
    ) -> Result<TaskInfo, String> {
        let old_queue = match &replaces {
            Some(old) => Some(self.editable(old).ok_or_else(already_started)?),
            None => None,
        };
        let goal = goal.trim().to_string();
        if goal.is_empty() {
            return Err(tr!(
                "Write the task after the agent's name",
                "Tulis tugasnya setelah nama agen"
            ));
        }
        // One runner checks and prepares the task: addresses and keys of one moment.
        let runner = self.runner();
        let issues = team::check_team(team, runner.providers(), policy_ctx(&runner));
        if !team::is_valid(&issues) {
            return Err(tr!(
                "The team {} does not pass the ToS check yet; open Team to fix it",
                "Tim {} belum lolos pemeriksaan ToS; buka Tim untuk memperbaikinya",
                team.name
            ));
        }
        let index = match team::resolve_mention(team, mention) {
            Some(Target::Helper(i)) => i,
            Some(Target::Main) => {
                return Err(tr!(
                    "The main agent is in the Terminal tab. Send tasks to a helper with @role",
                    "Agen utama ada di tab Terminal. Kirim tugas ke agen lain dengan @peran"
                ));
            }
            None => {
                let names = team::helper_mentions(team)
                    .iter()
                    .map(|m| format!("@{}", team::mention_label(m)))
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(tr!(
                    "No agent @{} in the team {}. Choose from: {names}",
                    "Tidak ada agen @{} di Tim {}. Pilihannya: {names}",
                    team::mention_label(mention.trim_start_matches('@')),
                    team.name
                ));
            }
        };
        let helper = team
            .helpers
            .get(index)
            .ok_or_else(|| tr!("agent not found", "agen tidak ditemukan"))?;
        let writes = helper.writes();
        if writes && options.mode == WriteMode::ReadOnly {
            return Err(tr!(
                "This folder is read only, so the task for the {} was not sent. Press Ctrl+Shift+M to change the mode",
                "Folder ini dalam mode baca saja, jadi tugas untuk {} tidak dikirim. Tekan Ctrl+Shift+M untuk mengganti mode",
                helper.label()
            ));
        }
        if !options.images.is_empty() {
            let cli = helper.agent.cli;
            if !cli.takes_images() {
                return Err(tr!(
                    "{} takes no pictures. Remove them or pick another agent",
                    "{} tidak menerima gambar. Hapus gambarnya atau pilih agen lain",
                    cli.display_name()
                ));
            }
            if options.images.len() > mandor_runner::MAX_IMAGES {
                return Err(tr!(
                    "A message takes at most {} pictures",
                    "Satu pesan paling banyak membawa {} gambar",
                    mandor_runner::MAX_IMAGES
                ));
            }
            // Before the task exists: nothing is recorded for a message that cannot go.
            if options
                .images
                .iter()
                .any(|name| runner.kept_image(name).is_none())
            {
                return Err(tr!(
                    "A picture of this message is gone. Add it again",
                    "Ada gambar di pesan ini yang sudah hilang. Tambahkan lagi"
                ));
            }
        }
        let verification = options.verification.is_some();
        let notes = sent_notes(
            std::mem::take(&mut options.notes),
            options.verification.as_ref(),
        );
        let user_decides = writes && verification;
        let mut patches = None;
        let mut review_of = None;
        if let Some(verification) = options.verification.take() {
            let kind = helper.task_kind();
            match verification {
                Verification::Blind { other_scope } if writes => {
                    let normalized = |scope: &[String]| {
                        mandor_core::scope::normalize_all(scope)
                            .map(|paths| {
                                paths
                                    .into_iter()
                                    .map(|p| p.to_lowercase())
                                    .collect::<Vec<_>>()
                            })
                            .map_err(|e| e.message)
                    };
                    if mandor_core::scope::overlap(
                        &normalized(&options.scope)?,
                        &normalized(&other_scope)?,
                    ) {
                        return Err(tr!(
                            "Choose separate code and test paths",
                            "Pilih jalur kode dan tes yang terpisah"
                        ));
                    }
                    // The same trusted check runs on the test alone and on both patches, not on either worker's say-so.
                    options.accept = None;
                }
                Verification::Review(input) if kind == TaskKind::Review => {
                    patches = Some(input);
                }
                Verification::Revise { task_id, review } if kind == TaskKind::Edit => {
                    review_of = review;
                    let original = runner
                        .write_record(&task_id)
                        .ok_or_else(|| tr!("Changes not found", "Perubahan tidak ditemukan"))?;
                    options.scope = original.scope;
                    patches = Some(mandor_runner::PatchInputs {
                        tasks: vec![task_id],
                        expected_tree: None,
                    });
                }
                _ => {
                    return Err(tr!(
                        "Choose a helper with the right role",
                        "Pilih agen dengan peran yang sesuai"
                    ));
                }
            }
            // Verification never grants an automatic write, even in an auto folder.
            if writes {
                options.mode = WriteMode::Approve;
            }
        }
        if let Some(id) = &options.reply_to {
            options.scope = reply_scope(&runner, id, helper, team, index)?;
        }
        let setup = if writes || (patches.is_some() && options.mode != WriteMode::ReadOnly) {
            options.setup.clone()
        } else {
            None
        };
        let (scope, accept, apply) = if writes {
            let scope = mandor_core::scope::normalize_all(&options.scope).map_err(|e| {
                tr!(
                    "The part it may change is not valid: {}",
                    "Bagian yang boleh diubah tidak valid: {}",
                    e.message
                )
            })?;
            let apply = match options.mode {
                WriteMode::Auto => ApplyMode::Auto,
                _ => ApplyMode::Manual,
            };
            (scope, options.accept.clone(), Some(apply))
        } else {
            (vec![], None, None)
        };
        let mention = team::helper_mentions(team)
            .get(index)
            .cloned()
            .unwrap_or_default();

        let rounds = task_rounds(
            options.rounds,
            Origin::App,
            writes,
            accept.is_some(),
            verification,
        );
        let context = sent_context(
            &runner,
            &project,
            options.topic_unix,
            verification,
            review_of.as_deref(),
        );
        let mut task = runner.prepare(TaskRequest {
            goal: goal.clone(),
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
            cwd: Some(project.clone()),
            timeouts: task_timeouts(helper.task_kind(), options.limit_minutes),
            origin: Origin::App,
            // Experimental adapters run only when turned on in Settings, which sets
            // MANDOR_EXPERIMENTAL for the runner; a task cannot turn them on by itself.
            allow_experimental: false,
            scope: scope.clone(),
            accept: accept.clone(),
            apply: apply.unwrap_or_default(),
            setup,
            route: None,
            budget_usd: options.budget_usd,
            spending: options.spending,
            context,
            role: Some(helper.brief()),
            provider: helper.agent.provider.clone(),
        });
        let mut answers = None;
        if let Some(id) = options.reply_to.take() {
            runner.reply(&mut task, &id);
            answers = Some(id).filter(|id| {
                runner
                    .write_record(id)
                    .is_some_and(|w| matches!(w.state, ApplyState::Pending | ApplyState::Conflict))
            });
        }
        runner.attach_images(&mut task, &options.images);
        task.set_agent(mention.clone());
        task.set_notes(notes);
        if user_decides {
            task.require_user_decision();
        }
        if let Some(inputs) = patches {
            task.use_patches(inputs);
        }
        if let Some(rounds) = rounds {
            task.work_until_check_passes(rounds);
        }
        if stage::runs_in_terminal(team, &mention, task.spec(), verification) {
            let limit = options
                .limit_minutes
                .map(|minutes| Duration::from_secs(u64::from(minutes) * 60));
            let project = project.to_string_lossy().into_owned();
            let agent = mention.clone();
            stage::seat(app, runner.clone(), &mut task, project, agent, limit);
        }
        let key = queue_key(&team.id, index, helper.agent.cli, helper.agent.auth);
        // Asked before this one is listed: it may end at any moment.
        let after = options.after.take().map(|id| self.end_of(&id));
        let info = TaskInfo {
            earlier: runner.earlier_count(&task),
            limit_ms: task.spec().timeouts.total_ms,
            ask: None,
            task_id: task.task_id().to_string(),
            project: project.to_string_lossy().into_owned(),
            team_id: team.id.clone(),
            agent: mention,
            cli: helper.agent.cli.as_str().to_string(),
            cli_name: helper.agent.cli.display_name(),
            auth: helper.agent.auth.as_str().to_string(),
            model: task.spec().model_label(),
            effort: task.spec().effort,
            provider: task.spec().provider.as_ref().map(|p| p.name.clone()),
            kind: task.spec().kind.as_str().to_string(),
            goal: task.shown_goal(),
            scope: task.spec().scope.clone(),
            apply: apply.map(ApplyMode::as_str),
            accept,
            phase: Phase::Queued,
            result: None,
            origin: "app",
        };
        // Someone is at the window to answer approval requests (Codex through the app
        // server asks for them; other workers ask for nothing).
        attach_spending_prompt(app, &mut task, "Mandor");
        let input = task.live_input();
        let (cancel_tx, cancel) = watch::channel(false);
        self.begin(app, &info, cancel_tx, input, key.clone());
        let mut waiting = Box::new(Waiting {
            task_id: info.task_id.clone(),
            runner,
            task,
            cancel,
            answers,
        });
        if let Some(old) = &replaces {
            let same_queue = old_queue.as_ref() == Some(&key);
            let taken = if same_queue {
                match self.replace(old, waiting) {
                    Ok(()) => return Ok(info),
                    Err(back) => {
                        waiting = back;
                        false
                    }
                }
            } else {
                self.withdraw(old)
            };
            if !taken {
                // It started in this very moment: the edited one never runs.
                tauri::async_runtime::spawn(self.clone().run(app.clone(), waiting, true));
                return Err(already_started());
            }
        }
        let lock = self.agent_lock(&key);
        tauri::async_runtime::spawn(self.clone().wait_and_run(app.clone(), lock, after, waiting));

        Ok(info)
    }

    /// Tasks from an earlier session, batching `state.db` row lookups in a single query.
    pub fn snapshots(&self, task_ids: &[String]) -> Vec<Snapshot> {
        let mut live_map = std::collections::HashMap::new();
        let mut offline_ids = Vec::new();
        {
            let live = self.live.lock().unwrap_or_else(|e| e.into_inner());
            for id in task_ids {
                if let Some(i) = live.get(id) {
                    let phase = match i.info.phase {
                        Phase::Queued => "queued",
                        Phase::Running => "running",
                        Phase::Done => "done",
                    };
                    live_map.insert(
                        id.as_str(),
                        Snapshot {
                            task_id: id.clone(),
                            state: phase.into(),
                            result: None,
                            lost: None,
                        },
                    );
                } else {
                    offline_ids.push(id.clone());
                }
            }
        }
        let runner = self.runner();
        let mut rows = runner.task_rows(&offline_ids);
        let mut out = Vec::with_capacity(task_ids.len());
        for id in task_ids {
            if let Some(snap) = live_map.remove(id.as_str()) {
                out.push(snap);
            } else if let Some(snap) = snapshot_from_row(&runner, id, rows.remove(id)) {
                out.push(snap);
            }
        }
        out
    }
}

fn snapshot_from_row(
    runner: &Runner,
    task_id: &str,
    row: Option<mandor_store::TaskRow>,
) -> Option<Snapshot> {
    let result = runner.load_result(task_id);
    let Some(row) = row else {
        // The list of tasks was started anew: the run folder still has the result.
        let result = result?;
        return Some(Snapshot {
            task_id: task_id.into(),
            state: mandor_store::status_word(result.status).into(),
            result: Some(result),
            lost: None,
        });
    };
    let orphaned = row.error_kind.as_deref() == Some(ErrorKind::Orphaned.as_str());
    let lost = (result.is_none() && orphaned).then(|| Lost {
        began: row.began,
        cli: row.cli,
        auth: row.auth_mode,
        model: row.model,
        scope: runner.load_spec(task_id).map(|spec| spec.scope),
    });
    Some(Snapshot {
        task_id: task_id.into(),
        state: row.state.as_str().into(),
        result,
        lost,
    })
}

/// What the window reads of a task from an earlier session.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Snapshot {
    task_id: String,
    state: String,
    result: Option<WorkerResult>,
    lost: Option<Lost>,
}

/// A task that Mandor lost because it closed: it has no result.
#[derive(Debug, Clone, serde::Serialize)]
struct Lost {
    /// The agent had started; otherwise the message still waited.
    began: bool,
    cli: String,
    auth: String,
    model: Option<String>,
    /// What it was allowed to change; `None` when nobody knows any more.
    scope: Option<Vec<String>>,
}

fn already_started() -> String {
    tr!(
        "This task has already started or ended, so its message can no longer change. Send yours as a new task",
        "Tugas ini sudah mulai atau selesai, jadi pesannya tidak bisa diubah lagi. Kirim sebagai tugas baru"
    )
}

/// Asks before each run that costs money: on the task's card, or in a dialog of its own for a
/// folder that the window does not show. No answer is no.
/// A reply belongs only to the displayed run, never to another task or retry.
pub(crate) fn attach_spending_prompt(
    app: &AppHandle,
    task: &mut mandor_runner::Task,
    origin: &'static str,
) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

    let app = app.clone();
    task.on_paid_run(move |spec, reply| {
        let cli = spec.cli.display_name();
        let model = spec
            .model_label()
            .unwrap_or_else(|| tr!("default model", "model bawaan"));
        let budget = match spec.budget_usd {
            Some(usd) => tr!(
                "Budget left: ${usd}. Charges may exceed it.",
                "Sisa anggaran: ${usd}. Biaya bisa melebihinya."
            ),
            None => tr!("No budget limit.", "Tanpa batas anggaran."),
        };
        let state = app.state::<AppState>();
        let engine = state.engine.clone();
        let project = engine.project_of(&spec.task_id);
        let on_card = project.is_some_and(|p| state.config().project(&p).is_some());
        let reply = if on_card {
            let reason = format!("{cli} ({model}). {budget}");
            match engine.ask_paid(&app, spec, reason, reply) {
                Ok(()) => return,
                Err(reply) => reply,
            }
        } else {
            reply
        };
        let kind = spec.kind.as_str();
        let message = tr!(
            "Allow one paid API run on {cli} ({model})?\n{budget}\n\n{origin} · {kind} · {}\n{}",
            "Izinkan satu proses API berbayar di {cli} ({model})?\n{budget}\n\n{origin} · {kind} · {}\n{}",
            spec.task_id,
            spec.cwd
        );
        app.dialog()
            .message(message)
            .title(tr(
                "Mandor · Spending Guard",
                "Mandor · Penjaga Biaya",
            ))
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::YesNo)
            .show(move |approved| {
                let _ = reply.send(approved);
            });
    });
}

/// The message of a failed apply, undo or discard, for the window. The runner's text
/// follows in brackets.
pub(crate) fn explain_change_error(e: &mandor_core::MandorError) -> String {
    let m = &e.message;
    // The card names the files that clash; Git's own words say nothing more.
    if m.starts_with("cannot undo") {
        return tr(
            "Cannot undo: the files changed again after they were applied. Nothing was changed.",
            "Belum bisa diurungkan: file-nya sudah berubah lagi sejak diterapkan. Tidak ada yang diubah.",
        )
        .into();
    }
    if m.starts_with("cannot apply") {
        return tr(
            "Cannot apply yet: your folder changed in the same places. Nothing was overwritten.",
            "Belum bisa diterapkan: foldermu berubah di tempat yang sama. Tidak ada yang ditimpa.",
        )
        .into();
    }
    let plain = if m.contains("outside the scope") {
        tr(
            "Some files are outside the part this task may change. Choose Apply all if you still want them.",
            "Ada file di luar bagian yang boleh diubah. Pilih Terapkan semua kalau kamu tetap mau.",
        )
    } else if m.contains("undo them first") {
        tr(
            "These changes are already applied. Undo them before you discard them.",
            "Perubahan ini sudah diterapkan. Urungkan dulu sebelum membuangnya.",
        )
    } else if m.contains("another apply or undo") {
        tr(
            "Another apply or undo is still running. Try again in a moment.",
            "Perubahan lain masih diterapkan atau diurungkan. Coba lagi sebentar.",
        )
    } else if m.starts_with("could not finish this") {
        tr(
            "This did not work, and not because of your folder. Nothing was changed.",
            "Belum berhasil, dan penyebabnya bukan foldermu. Tidak ada yang diubah.",
        )
    } else if m.contains("behind a link to another folder") {
        tr(
            "A file goes through a link to another folder. To be safe, Mandor does not change it.",
            "Ada file yang lewat link ke folder lain. Demi keamanan, Mandor tidak mengubahnya.",
        )
    } else {
        return m.clone();
    };
    format!("{plain} ({m})")
}

/// The environment the runner sees: Mandor's own, plus stored API keys (those of the
/// providers included), the experimental adapters turned on in Settings, and the Codex
/// transport.
pub(crate) fn host_env(config: &AppConfig) -> HostEnv {
    let settings = &config.settings;
    let mut host = HostEnv::from_process();
    crate::keys::apply_stored(&mut host, &config.providers);
    if host.non_empty(mandor_adapters::EXPERIMENTAL_VAR).is_none()
        && !settings.experimental.is_empty()
    {
        let list = settings
            .experimental
            .iter()
            .map(|c| c.as_str())
            .collect::<Vec<_>>()
            .join(",");
        host.set(mandor_adapters::EXPERIMENTAL_VAR, list);
    }
    if settings.codex_app_server
        && host
            .non_empty(mandor_adapters::codex_app::APP_SERVER_VAR)
            .is_none()
    {
        host.set(mandor_adapters::codex_app::APP_SERVER_VAR, "1");
    }
    host
}

/// The environment of a terminal session. Only an API key is passed, and only that of
/// the CLI it runs; a subscription login reads its own credentials.
pub(crate) fn session_env(cli: CliId, auth: AuthMode) -> HostEnv {
    let mut host = HostEnv::from_process();
    if auth == AuthMode::ApiKey {
        crate::keys::apply_cli(&mut host, cli);
    }
    host
}

/// A runner whose providers and keys come from the same config.
fn new_runner(config: &AppConfig) -> Runner {
    Runner::open(host_env(config), config.providers.clone())
}

/// Today and the CI flag, as the runner sees them.
pub(crate) fn policy_ctx(runner: &Runner) -> PolicyCtx {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default();
    let host = runner.host();
    PolicyCtx {
        today: Ymd::from_days_since_epoch(now.div_euclid(86_400)),
        in_ci: host.flag("CI") || host.flag("GITHUB_ACTIONS"),
    }
}

/// The scope of a reply to task `id`: that of the task itself. Only its own agent goes on with
/// it, and not with changes outside the scope or ones that a verification left to the user.
fn reply_scope(
    runner: &Runner,
    id: &str,
    helper: &team::Helper,
    team: &Team,
    index: usize,
) -> Result<Vec<String>, String> {
    let gone = || {
        tr!(
            "The earlier task is no longer there. Send yours as a new task",
            "Tugas sebelumnya sudah tidak ada. Kirim sebagai tugas baru"
        )
    };
    let old = runner.load_spec(id).ok_or_else(gone)?;
    runner.load_result(id).ok_or_else(gone)?;
    let name = team::helper_mentions(team).get(index).cloned();
    if old.agent != name || old.kind != helper.task_kind() {
        return Err(tr!(
            "Only the agent that made these changes can go on with them, and it is not in this team any more",
            "Hanya agen yang membuat perubahan ini yang bisa melanjutkannya, dan agen itu sudah tidak ada di Tim ini"
        ));
    }
    if runner.awaits_user(id) {
        return Err(tr!(
            "These changes come from Verification: ask for a revision there",
            "Perubahan ini berasal dari Verifikasi: minta perbaikannya di sana"
        ));
    }
    if runner.write_record(id).is_some_and(|w| {
        matches!(w.state, ApplyState::Pending | ApplyState::Conflict)
            && !w.out_of_scope().is_empty()
    }) {
        return Err(tr!(
            "This task changed files it may not change. Apply or discard its changes first",
            "Tugas ini mengubah file di luar bagian yang boleh diubah. Terapkan atau buang dulu perubahannya"
        ));
    }
    Ok(old.scope)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn wait_unpaused_waits_while_paused_and_returns_after_resume() {
        let engine = Arc::new(Engine::new(&AppConfig::default()));
        engine.paused.send_replace(true);
        let waiting = tokio::spawn({
            let engine = engine.clone();
            async move { engine.wait_unpaused().await }
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!waiting.is_finished(), "a paused queue must hold the task");
        engine.paused.send_replace(false);
        tokio::time::timeout(Duration::from_secs(5), waiting)
            .await
            .expect("the task must start after resume")
            .expect("the waiter must not panic");
    }

    #[tokio::test]
    async fn a_task_that_waits_for_another_goes_on_only_when_that_one_ended_well() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(&AppConfig::default());
        *engine.runner.write().unwrap() = Arc::new(mandor_runner::Runner::open(
            mandor_adapters::HostEnv::from_pairs([(
                "MANDOR_DATA_DIR".to_string(),
                dir.path().to_string_lossy().into_owned(),
            )]),
            Vec::new(),
        ));
        assert!(ended_well(None).await);
        assert!(!ended_well(Some(engine.end_of("gone"))).await);
        for (id, status, expected) in [
            ("01TESTTASK00000000000000OK", RunStatus::Ok, true),
            ("01TESTTASK000000000000FAIL", RunStatus::Failed, false),
        ] {
            let run_dir = dir.path().join("runs").join(id);
            std::fs::create_dir_all(&run_dir).unwrap();
            let result = WorkerResult {
                schema: mandor_core::result::RESULT_SCHEMA.into(),
                task_id: id.into(),
                cli: CliId::Codex,
                model: None,
                auth_mode: AuthMode::ApiKey,
                status,
                error: None,
                summary: String::new(),
                summary_source: mandor_core::result::SummarySource::None,
                final_text: None,
                session_id: None,
                files_changed: Vec::new(),
                warnings: Vec::new(),
                usage: mandor_core::event::Usage::default(),
                usage_by_model: Vec::new(),
                exit: None,
                started_at: String::new(),
                finished_at: String::new(),
                duration_ms: 0,
                write: None,
                route: None,
                attempts: Vec::new(),
                total_cost_usd: None,
                provider: None,
                receipt: None,
            };
            std::fs::write(
                run_dir.join("result.json"),
                serde_json::to_string(&result).unwrap(),
            )
            .unwrap();
            assert!(engine.runner().load_result(id).is_some(), "{id}");
            assert_eq!(ended_well(Some(engine.end_of(id))).await, expected, "{id}");
        }
        for ok in [Some(true), Some(false), None] {
            let first = waiting_task(&engine, dir.path(), "first", "q");
            let end = engine.end_of(&first.task_id);
            let waits = tokio::spawn(ended_well(Some(end)));
            tokio::time::sleep(Duration::from_millis(30)).await;
            assert!(!waits.is_finished(), "the first one still runs");
            let live = engine.live.lock().unwrap().remove(&first.task_id).unwrap();
            if ok.is_some() {
                live.ended.send_replace(ok);
            }
            drop(live);
            let went_on = tokio::time::timeout(Duration::from_secs(5), waits).await;
            assert_eq!(went_on.unwrap().unwrap(), ok == Some(true));
        }
    }

    #[test]
    fn next_run_moves_the_live_task_to_its_new_worker() {
        let mut info = TaskInfo {
            task_id: "t1".into(),
            project: String::new(),
            team_id: String::new(),
            agent: "reviewer".into(),
            cli: "claude".into(),
            cli_name: "Claude Code",
            auth: "api_key".into(),
            model: Some("haiku".into()),
            effort: None,
            provider: Some("My GW".into()),
            kind: "review".into(),
            goal: String::new(),
            scope: vec![],
            apply: None,
            accept: None,
            phase: Phase::Running,
            result: None,
            earlier: 0,
            limit_ms: 0,
            ask: None,
            origin: "app",
        };
        info.take_next_run(CliId::Codex, Some("gpt-5".into()), AuthMode::Subscription);
        assert_eq!(info.cli, "codex");
        assert_eq!(info.cli_name, CliId::Codex.display_name());
        assert_eq!(info.auth, "subscription");
        assert_eq!(info.model.as_deref(), Some("gpt-5"));
        assert_eq!(info.provider, None);
        assert_eq!(info.agent, "reviewer", "the @ name stays with the task");
    }

    #[test]
    fn next_run_keeps_the_provider_for_the_same_worker_only() {
        let run = |cli: CliId, model: &str, auth: AuthMode| {
            let mut info = TaskInfo {
                task_id: "t1".into(),
                project: "C:/p".into(),
                team_id: "team".into(),
                agent: "coder".into(),
                cli: "codex".into(),
                cli_name: "Codex",
                auth: "api_key".into(),
                model: Some("acme/m1".into()),
                effort: None,
                provider: Some("Acme".into()),
                kind: "edit".into(),
                goal: "add".into(),
                scope: vec![],
                apply: Some("manual"),
                accept: None,
                phase: Phase::Running,
                result: None,
                earlier: 0,
                limit_ms: 0,
                ask: None,
                origin: "app",
            };
            info.take_next_run(cli, Some(model.into()), auth);
            info.provider
        };
        let same = run(CliId::Codex, "acme/m1", AuthMode::ApiKey);
        assert_eq!(same.as_deref(), Some("Acme"));
        for other in [
            run(CliId::Claude, "acme/m1", AuthMode::ApiKey),
            run(CliId::Codex, "gpt-5", AuthMode::ApiKey),
            run(CliId::Codex, "acme/m1", AuthMode::Subscription),
        ] {
            assert_eq!(other, None);
        }
    }

    #[test]
    fn only_a_window_task_that_writes_with_a_check_gets_the_rounds() {
        let got = |origin, writes, check, verification| {
            task_rounds(Some(8), origin, writes, check, verification)
        };
        assert_eq!(got(Origin::App, true, true, false), Some(8));
        assert_eq!(got(Origin::App, false, true, false), None, "reads");
        assert_eq!(got(Origin::App, true, false, false), None, "no check");
        assert_eq!(got(Origin::App, true, true, true), None, "verification");
        assert_eq!(got(Origin::Mcp, true, true, false), None, "MCP");
        assert_eq!(task_rounds(None, Origin::App, true, true, false), None);
    }

    #[test]
    fn a_folder_limit_replaces_the_total_and_caps_the_idle_limit() {
        let minute = 60 * 1000;
        for kind in [TaskKind::Review, TaskKind::Edit] {
            assert_eq!(task_timeouts(kind, None), Timeouts::for_kind(kind));
        }
        let t = task_timeouts(TaskKind::Edit, Some(90));
        assert_eq!((t.total_ms, t.idle_ms), (90 * minute, 10 * minute));
        let t = task_timeouts(TaskKind::Review, Some(90));
        assert_eq!((t.total_ms, t.idle_ms), (90 * minute, 5 * minute));
        let t = task_timeouts(TaskKind::Edit, Some(3));
        assert_eq!((t.total_ms, t.idle_ms), (3 * minute, 3 * minute));
        assert_eq!(t.grace_ms, Timeouts::for_kind(TaskKind::Edit).grace_ms);
    }

    #[test]
    fn only_a_subscription_login_shares_a_queue_between_agents() {
        let key = |team, index, cli, auth| queue_key(team, index, cli, auth);
        let sub = key("t1", 0, CliId::Codex, AuthMode::Subscription);
        assert_eq!(key("t2", 1, CliId::Codex, AuthMode::Subscription), sub);
        assert_ne!(key("t1", 0, CliId::Agy, AuthMode::Subscription), sub);
        assert_ne!(
            key("t1", 0, CliId::Codex, AuthMode::ApiKey),
            key("t1", 1, CliId::Codex, AuthMode::ApiKey)
        );
        assert_ne!(
            key("t1", 0, CliId::Codex, AuthMode::ApiKey),
            key("t2", 0, CliId::Codex, AuthMode::ApiKey)
        );
    }

    fn waiting_task(engine: &Engine, dir: &Path, goal: &str, queue: &str) -> Box<Waiting> {
        let mut host = HostEnv::from_process();
        host.set(mandor_runner::DATA_DIR_VAR, dir.to_string_lossy());
        let runner = Arc::new(Runner::with_providers(host, vec![]));
        let mut task = runner.prepare(TaskRequest {
            goal: goal.into(),
            kind: TaskKind::Review,
            cli: CliId::Codex,
            model: None,
            effort: None,
            auth: AuthMode::ApiKey,
            cwd: Some(dir.to_path_buf()),
            timeouts: Timeouts::for_kind(TaskKind::Review),
            origin: Origin::App,
            allow_experimental: false,
            scope: vec![],
            accept: None,
            apply: ApplyMode::default(),
            setup: None,
            route: None,
            budget_usd: None,
            spending: mandor_core::SpendingGuard::default(),
            context: vec![],
            role: None,
            provider: None,
        });
        let info = TaskInfo {
            task_id: task.task_id().to_string(),
            project: String::new(),
            team_id: "team".into(),
            agent: "reviewer".into(),
            cli: "codex".into(),
            cli_name: "Codex",
            auth: "api_key".into(),
            model: None,
            effort: None,
            provider: None,
            kind: "review".into(),
            goal: goal.into(),
            scope: vec![],
            apply: None,
            accept: None,
            phase: Phase::Queued,
            result: None,
            earlier: 0,
            limit_ms: 0,
            ask: None,
            origin: "app",
        };
        let (tx, cancel) = watch::channel(false);
        engine.register(&info, tx, task.live_input(), queue.into());
        Box::new(Waiting {
            task_id: info.task_id,
            runner,
            task,
            cancel,
            answers: None,
        })
    }

    #[test]
    fn an_edited_message_takes_the_place_of_the_waiting_one_once() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(&AppConfig::default());
        let old = waiting_task(&engine, dir.path(), "old", "q");
        let edited = waiting_task(&engine, dir.path(), "edited", "q");
        let late = waiting_task(&engine, dir.path(), "late", "q");
        let edited_id = edited.task_id.clone();
        assert_eq!(engine.editable(&old.task_id).as_deref(), Some("q"));
        engine.replace(&old.task_id, edited).unwrap();
        assert!(*old.cancel.borrow(), "the old one is woken up");
        assert_eq!(engine.editable(&old.task_id), None);
        let late = engine.replace(&old.task_id, late).unwrap_err();
        let Turn::Replaced(next) = engine.take_turn(&old.task_id) else {
            panic!("the old message must not run");
        };
        assert_eq!(next.task_id, edited_id);
        assert!(!*next.cancel.borrow());
        // The edited one can be edited again until it runs.
        engine.replace(&edited_id, late).unwrap();
        assert!(matches!(engine.take_turn(&edited_id), Turn::Replaced(_)));
    }

    #[tokio::test]
    async fn only_the_agent_of_a_finished_task_goes_on_with_its_changes() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(&AppConfig::default());
        let mut old = waiting_task(&engine, dir.path(), "old", "q");
        old.task.set_agent("reviewer".into());
        old.task.cancel_before_start();
        let id = old.task_id.clone();
        let runner = old.runner.clone();
        let team = |role: &str| -> Team {
            serde_json::from_value(serde_json::json!({
                "schema": "mandor.team/v0", "id": "t", "name": "T",
                "main": { "cli": "claude", "auth": "subscription" },
                "helpers": [{ "role": role, "cli": "codex", "auth": "api_key" }],
            }))
            .unwrap()
        };
        let reviewer = team("reviewer");
        let scope = |t: &Team, id: &str| reply_scope(&runner, id, &t.helpers[0], t, 0);
        assert!(scope(&reviewer, &id).is_err(), "it has no result yet");
        runner
            .execute_observed(old.task, std::future::pending(), |_| {})
            .await;
        assert_eq!(scope(&reviewer, &id), Ok(vec![]));
        assert!(scope(&team("coder"), &id).is_err());
        assert!(scope(&reviewer, "unknown").is_err());
    }

    #[test]
    fn a_task_that_has_started_or_was_cancelled_cannot_be_edited() {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(&AppConfig::default());
        let started = waiting_task(&engine, dir.path(), "started", "q");
        let edited = waiting_task(&engine, dir.path(), "edited", "q");
        assert!(matches!(engine.take_turn(&started.task_id), Turn::Run));
        assert_eq!(engine.editable(&started.task_id), None);
        assert!(!engine.withdraw(&started.task_id));
        let edited = engine.replace(&started.task_id, edited).unwrap_err();
        assert!(!*started.cancel.borrow(), "it goes on");

        // Withdrawn for another queue: it is cancelled, once.
        assert!(engine.withdraw(&edited.task_id));
        assert!(*edited.cancel.borrow());
        assert!(!engine.withdraw(&edited.task_id));
        assert_eq!(engine.editable(&edited.task_id), None);
        assert_eq!(engine.editable("unknown"), None);
    }

    #[test]
    fn closing_flag_flips_once_set() {
        let engine = Engine::new(&AppConfig::default());
        assert!(!engine.is_closing());
        engine.set_closing(true);
        assert!(engine.is_closing());
        engine.set_closing(false);
        assert!(!engine.is_closing());
    }
}
