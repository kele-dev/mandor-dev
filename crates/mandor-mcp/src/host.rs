//! What a `MandorServer` asks of the app that runs it, and what it tells that app.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use mandor_core::PastTask;
use mandor_core::{AgentEvent, AuthMode, CliId, Effort, RoleBrief, TaskKind, WriteOutcome};
use mandor_runner::{Finished, Runner, Task, TaskRequest};
use serde::Serialize;
use tokio::sync::watch;

/// Why an agent cannot be named when there is no app to resolve it.
pub const NO_TEAM: &str = "agents of a team can be named only while the Mandor app is open; \
ask the user to open it, or name a worker instead";

/// Why a note cannot be kept when there is no app to keep it.
pub const NO_NOTES: &str = "notes are kept by the Mandor app; ask the user to open it";

/// A helper of the team of a folder, as the main agent may name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TeamAgent {
    /// The name to use, as the window shows it: `reviewer2`.
    pub name: String,
    /// The stored name and the team's id, for the host.
    #[serde(skip)]
    pub id: String,
    #[serde(skip)]
    pub team_id: String,
    /// The English name of the helper's role, and its procedure.
    pub role: String,
    #[serde(skip)]
    pub brief: RoleBrief,
    pub kind: TaskKind,
    pub cli: CliId,
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    pub auth: AuthMode,
    /// Id of the custom provider the helper uses.
    #[serde(skip)]
    pub provider: Option<String>,
}

/// Runs the tasks of a `MandorServer` and is told about them.
pub trait TaskHost: Send + Sync + 'static {
    fn runner(&self) -> Arc<Runner>;
    /// Checks a request and may tighten it. `Err` is shown to the caller.
    fn admit(&self, _req: &mut TaskRequest) -> Result<(), String> {
        Ok(())
    }
    fn may_apply(&self, _task_id: &str) -> Result<(), String> {
        Ok(())
    }
    /// The helpers of the folder's team; empty when there is none. May read files.
    fn team(&self, _cwd: &Path) -> Vec<TeamAgent> {
        vec![]
    }
    /// The helper that `name` means in the folder's team. `Err` is shown to the caller.
    /// May read files.
    fn agent(&self, _cwd: &Path, _name: &str) -> Result<TeamAgent, String> {
        Err(NO_TEAM.into())
    }
    /// The earlier tasks of the topic of `cwd`, oldest first. May read files.
    fn context(&self, _cwd: &Path) -> Result<Vec<PastTask>, String> {
        Ok(vec![])
    }
    /// The notes of the folder of `cwd`, oldest first. May read files.
    fn notes(&self, _cwd: &Path) -> Vec<String> {
        vec![]
    }
    /// Keeps a note of the main agent for the folder of `cwd`; it never edits or removes one.
    /// `Err` is shown to the caller. May write files.
    fn add_note(&self, _cwd: &Path, _text: &str) -> Result<(), String> {
        Err(NO_NOTES.into())
    }
    /// Prepared and waiting for a slot. The host may call `task.live_input()` here.
    /// `agent` is the helper the caller named, if any.
    fn queued(&self, _task: &mut Task, _cancel: watch::Sender<bool>, _agent: Option<&TeamAgent>) {}
    /// Resolves when the queue is not paused.
    fn may_start(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(std::future::ready(()))
    }
    fn running(&self, _task_id: &str) {}
    fn event(&self, _task_id: &str, _event: &AgentEvent) {}
    fn done(&self, _task_id: &str, _finished: &Finished) {}
    /// Apply or discard changed the task's record.
    fn changed(&self, _task_id: &str, _write: &WriteOutcome) {}
}

/// The host of `MandorServer::new`: runs tasks with the given runner and no hooks.
pub(crate) struct LocalHost(pub(crate) Arc<Runner>);

impl TaskHost for LocalHost {
    fn runner(&self) -> Arc<Runner> {
        self.0.clone()
    }
}
