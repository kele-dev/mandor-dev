//! `mandor mcp` forwards each tool call to the running app when it can reach it, and runs
//! the call in this process otherwise, or refuses it when the server is `app_only`. The app
//! owns the tasks it started; a call that may have started a task is never run a second time.

use std::fmt;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use mandor_runner::Runner;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, CancelTaskParams, GetTaskParams,
    GetTaskResult, ListToolsResult, PaginatedRequestParams, ServerConfig, Tool, UpdateTaskParams,
};
use rmcp::service::{RequestContext, RoleClient, RoleServer, RunningService, ServiceError};
use rmcp::task_manager::{TaskContext, TaskExit};
use rmcp::{ErrorData as McpError, ServerHandler, ServiceExt};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Mutex;

use crate::{MandorServer, TASK_TOOLS, input_error};

/// Most time for connecting, the hello and MCP `initialize` together.
const CONNECT_LIMIT: Duration = Duration::from_secs(5);

/// Tools that may run again in this process after the app connection drops.
const RUN_LOCALLY: [&str; 3] = ["mandor_workers", "mandor_result", "mandor_cancel"];

/// The tool error for a call the app may already have started.
const MAY_HAVE_STARTED: &str = "the Mandor app closed during this call, so it may or may not have taken effect; ask the user before trying again";

/// The tool error for a call that needs the app when the app cannot be reached.
const APP_CLOSED: &str = "the Mandor app cannot be reached, and only it knows the rules of this folder; ask the user to open Mandor, then try again";

/// A byte stream to the app: a named pipe on Windows, a duplex in tests.
pub trait PipeStream: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T: AsyncRead + AsyncWrite + Send + Unpin> PipeStream for T {}

/// What a connector returns: one attempt to open the connection.
pub type Dial = Pin<Box<dyn std::future::Future<Output = io::Result<Box<dyn PipeStream>>> + Send>>;

/// Opens a new connection to the app. Each call is one attempt.
pub type Connector = Arc<dyn Fn() -> Dial + Send + Sync>;

/// The connection to the app, and the count of finished attempts to open one.
struct Link {
    peer: Mutex<Option<Arc<RunningService<RoleClient, ()>>>>,
    finished: AtomicU64,
}

/// The `mandor mcp` server: the local `MandorServer` for listing, and for calls the app
/// cannot take. Clone is cheap; clones share the connection.
#[derive(Clone)]
pub struct ForwardServer {
    local: MandorServer,
    connector: Connector,
    link: Arc<Link>,
    app_only: bool,
}

impl fmt::Debug for ForwardServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForwardServer").finish_non_exhaustive()
    }
}

impl ForwardServer {
    pub fn new(local: MandorServer, connector: Connector) -> Self {
        Self {
            local,
            connector,
            link: Arc::new(Link {
                peer: Mutex::new(None),
                finished: AtomicU64::new(0),
            }),
            app_only: false,
        }
    }

    /// Refuses, with `APP_CLOSED`, the calls that need the app while it cannot be reached,
    /// instead of running them in this process: the folder's write mode and team are known to
    /// the app only, and a terminal can outlive the app.
    pub fn app_only(mut self) -> Self {
        self.app_only = true;
        self
    }

    /// The open connection, or a new one. `None` when the app cannot be reached.
    async fn connection(&self) -> Option<Arc<RunningService<RoleClient, ()>>> {
        let seen = self.link.finished.load(Ordering::SeqCst);
        let mut slot = self.link.peer.lock().await;
        if let Some(conn) = slot.as_ref() {
            if !conn.peer().is_transport_closed() {
                return Some(conn.clone());
            }
            *slot = None;
        }
        if self.link.finished.load(Ordering::SeqCst) != seen {
            // Another caller's attempt ended while this one waited; do not try again.
            return None;
        }
        let attempt = async {
            let stream = (self.connector)().await?;
            ().serve(stream)
                .await
                .map_err(|e| io::Error::other(e.to_string()))
        };
        let result = tokio::time::timeout(CONNECT_LIMIT, attempt).await;
        self.link.finished.fetch_add(1, Ordering::SeqCst);
        match result {
            Ok(Ok(service)) => {
                let conn = Arc::new(service);
                *slot = Some(conn.clone());
                Some(conn)
            }
            Ok(Err(e)) => {
                tracing::debug!(error = %e, "could not reach the app; running locally");
                None
            }
            Err(_) => {
                tracing::debug!("the app did not answer in time; running locally");
                None
            }
        }
    }

    /// Forgets a dropped connection, unless another caller has already replaced it.
    async fn drop_connection(&self, conn: &Arc<RunningService<RoleClient, ()>>) {
        let mut slot = self.link.peer.lock().await;
        if slot.as_ref().is_some_and(|c| Arc::ptr_eq(c, conn)) {
            *slot = None;
        }
    }

    async fn run_locally(
        &self,
        name: &str,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        tracing::debug!(tool = name, "running locally");
        ServerHandler::call_tool(&self.local, request, context).await
    }

    /// Starts a forwarded task tool call at once and reports its end through `tasks/get`
    /// (SEP-2663), for a caller that declared the tasks extension.
    async fn forward_as_task(
        &self,
        conn: Arc<RunningService<RoleClient, ()>>,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let name = request.name.to_string();
        let mut arguments = request.arguments.clone().unwrap_or_default();
        if arguments
            .get("wait_secs")
            .and_then(Value::as_u64)
            .is_some_and(|w| w > crate::MAX_WAIT_SECS)
        {
            return Ok(CallToolResponse::from(input_error(format!(
                "wait_secs must be at most {}",
                crate::MAX_WAIT_SECS
            ))));
        }
        // Start the work, and wait for its end by polling the app's own result tool.
        arguments.insert("wait_secs".into(), Value::from(0));
        let start = CallToolRequestParams::new(request.name.clone()).with_arguments(arguments);
        let first = match conn.peer().call_tool(start).await {
            Ok(r) => r,
            Err(ServiceError::McpError(e)) => return Err(e),
            Err(ServiceError::TransportClosed | ServiceError::TransportSend(_)) => {
                self.drop_connection(&conn).await;
                return Ok(CallToolResponse::from(input_error(
                    MAY_HAVE_STARTED.to_string(),
                )));
            }
            Err(e) => return Ok(CallToolResponse::from(input_error(e.to_string()))),
        };
        let ids = started_ids(&name, first.structured_content.as_ref());
        let finished = first.is_error == Some(true)
            || ids.is_empty()
            || first
                .structured_content
                .as_ref()
                .is_some_and(|v| all_done(&name, v));
        if finished {
            return Ok(CallToolResponse::from(first));
        }
        let status = if name == "mandor_fanout" {
            format!("Mandor tasks {}", ids.join(", "))
        } else {
            format!("Mandor task {}", ids.join(""))
        };
        let server = self.clone();
        let waiting = ids.clone();
        let created = self.local.start_mcp_task(status, move |ctx| {
            Box::pin(async move { server.wait_forwarded(conn, name, waiting, ctx).await })
        });
        Ok(created.into())
    }

    /// Waits for the forwarded tasks and builds the tool result that reports them.
    async fn wait_forwarded(
        &self,
        conn: Arc<RunningService<RoleClient, ()>>,
        name: String,
        ids: Vec<String>,
        ctx: TaskContext,
    ) -> Result<CallToolResult, TaskExit> {
        let waiting = async {
            if name == "mandor_fanout" {
                let mut views = Vec::with_capacity(ids.len());
                let mut texts = Vec::with_capacity(ids.len());
                for id in &ids {
                    let result = self.await_forwarded(&conn, id).await?;
                    match result.structured_content.as_ref() {
                        Some(view) if result.is_error != Some(true) => {
                            texts.push(first_text(&result));
                            views.push(view.clone());
                        }
                        _ => return Ok(result),
                    }
                }
                Ok(crate::with_text(
                    serde_json::json!({ "tasks": Value::Array(views) }),
                    texts.join("\n\n"),
                    false,
                ))
            } else {
                let id = ids.first().cloned().unwrap_or_default();
                self.await_forwarded(&conn, &id).await
            }
        };
        tokio::select! {
            biased;
            result = waiting => result,
            () = ctx.cancelled() => {
                for id in &ids {
                    self.cancel_forwarded(&conn, id).await;
                }
                Err(TaskExit::Cancelled)
            }
        }
    }

    /// Polls a task of the app through `mandor_result` until it ends.
    async fn await_forwarded(
        &self,
        conn: &Arc<RunningService<RoleClient, ()>>,
        task_id: &str,
    ) -> Result<CallToolResult, TaskExit> {
        let arguments =
            serde_json::json!({ "task_id": task_id, "wait_secs": crate::MAX_WAIT_SECS })
                .as_object()
                .cloned()
                .unwrap_or_default();
        loop {
            let params =
                CallToolRequestParams::new("mandor_result").with_arguments(arguments.clone());
            let result = conn.peer().call_tool(params).await.map_err(|e| match e {
                ServiceError::McpError(e) => TaskExit::Error(e),
                other => TaskExit::Error(McpError::internal_error(
                    format!("the Mandor app closed during the task: {other}"),
                    None,
                )),
            })?;
            let done = result
                .structured_content
                .as_ref()
                .is_some_and(|v| v["done"].as_bool().unwrap_or(false));
            if done || result.is_error == Some(true) {
                return Ok(result);
            }
        }
    }

    /// Asks the app to stop one of its tasks, best effort.
    async fn cancel_forwarded(&self, conn: &Arc<RunningService<RoleClient, ()>>, task_id: &str) {
        let arguments = serde_json::json!({ "task_id": task_id })
            .as_object()
            .cloned()
            .unwrap_or_default();
        let params = CallToolRequestParams::new("mandor_cancel").with_arguments(arguments);
        let _ = conn.peer().call_tool(params).await;
    }
}

/// The ids of the tasks a task-starting tool call reported.
fn started_ids(name: &str, view: Option<&Value>) -> Vec<String> {
    let Some(view) = view else {
        return Vec::new();
    };
    if name == "mandor_fanout" {
        view["tasks"]
            .as_array()
            .map(|tasks| {
                tasks
                    .iter()
                    .filter_map(|t| t["task_id"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        view["task_id"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .collect()
    }
}

/// Whether a task-starting tool call already reported every task as done.
fn all_done(name: &str, view: &Value) -> bool {
    if name == "mandor_fanout" {
        view["tasks"].as_array().is_some_and(|tasks| {
            !tasks.is_empty() && tasks.iter().all(|t| t["done"].as_bool().unwrap_or(false))
        })
    } else {
        view["done"].as_bool().unwrap_or(false)
    }
}

/// The text block of a tool result, if it has one.
fn first_text(result: &CallToolResult) -> String {
    result
        .content
        .first()
        .and_then(|c| c.as_text())
        .map(|t| t.text.clone())
        .unwrap_or_default()
}

impl ServerHandler for ForwardServer {
    fn get_info(&self) -> ServerConfig {
        ServerHandler::get_info(&self.local)
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        ServerHandler::list_tools(&self.local, request, context).await
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        ServerHandler::get_tool(&self.local, name)
    }

    async fn get_task(
        &self,
        request: GetTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<GetTaskResult, McpError> {
        ServerHandler::get_task(&self.local, request, context).await
    }

    async fn update_task(
        &self,
        request: UpdateTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<(), McpError> {
        ServerHandler::update_task(&self.local, request, context).await
    }

    async fn cancel_task(
        &self,
        request: CancelTaskParams,
        context: RequestContext<RoleServer>,
    ) -> Result<(), McpError> {
        ServerHandler::cancel_task(&self.local, request, context).await
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let name = request.name.to_string();
        let owned_here = request
            .arguments
            .as_ref()
            .and_then(|a| a.get("task_id"))
            .and_then(Value::as_str)
            .is_some_and(|id| self.local.owns(id));
        if owned_here {
            return self.run_locally(&name, request, context).await;
        }
        let Some(conn) = self.connection().await else {
            if self.app_only && !RUN_LOCALLY.contains(&name.as_str()) {
                return Ok(CallToolResponse::from(input_error(APP_CLOSED.to_string())));
            }
            return self.run_locally(&name, request, context).await;
        };
        if MandorServer::takes_tasks(&context) && TASK_TOOLS.contains(&name.as_str()) {
            return self.forward_as_task(conn, request, context).await;
        }
        let mut params = CallToolRequestParams::new(request.name.clone());
        if let Some(arguments) = request.arguments.clone() {
            params = params.with_arguments(arguments);
        }
        tracing::debug!(tool = %name, "forwarded");
        match conn.peer().call_tool(params).await {
            Ok(result) => Ok(CallToolResponse::from(result)),
            Err(ServiceError::McpError(e)) => Err(e),
            Err(ServiceError::TransportClosed | ServiceError::TransportSend(_)) => {
                self.drop_connection(&conn).await;
                if RUN_LOCALLY.contains(&name.as_str()) {
                    self.run_locally(&name, request, context).await
                } else {
                    Ok(CallToolResponse::from(input_error(
                        MAY_HAVE_STARTED.to_string(),
                    )))
                }
            }
            Err(e) => Ok(CallToolResponse::from(input_error(e.to_string()))),
        }
    }
}

/// Whether `mandor mcp` may forward to the app (S1): never inside a worker and never in CI.
/// The app has neither variable, so forwarding would get around the recursion guard and
/// the rule against subscriptions in CI.
pub(crate) fn forwarding_allowed(runner: &Runner) -> bool {
    !runner.inside_worker() && !runner.host().flag("CI") && !runner.host().flag("GITHUB_ACTIONS")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::AtomicUsize;

    use mandor_adapters::HostEnv;
    use mandor_runner::{Finished, Task};
    use rmcp::model::{
        CallToolResponse, CallToolResult, ClientCapabilities, ClientConfig, CreateTaskResult,
        DetailedTask, Implementation, ResultType, TaskPayload, TaskStatus,
    };
    use rmcp::service::ServiceError as ClientError;
    use serde_json::json;
    use tokio::sync::watch;

    use crate::{TaskHost, TeamAgent};

    /// Records the queue and the end of each task, and can hold every task at the queue.
    struct Rec {
        runner: Arc<Runner>,
        log: Arc<std::sync::Mutex<Vec<String>>>,
        hold: watch::Receiver<bool>,
    }

    impl TaskHost for Rec {
        fn runner(&self) -> Arc<Runner> {
            self.runner.clone()
        }

        fn queued(
            &self,
            task: &mut Task,
            _cancel: watch::Sender<bool>,
            _agent: Option<&TeamAgent>,
        ) {
            self.record(format!("queued {}", task.task_id()));
        }

        fn may_start(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            let mut hold = self.hold.clone();
            Box::pin(async move {
                let _ = hold.wait_for(|held| !*held).await;
            })
        }

        fn done(&self, task_id: &str, _finished: &Finished) {
            self.record(format!("done {task_id}"));
        }
    }

    impl Rec {
        fn record(&self, line: String) {
            self.log.lock().expect("log").push(line);
        }
    }

    type Log = Arc<std::sync::Mutex<Vec<String>>>;

    fn runner(dir: &tempfile::TempDir) -> Arc<Runner> {
        Arc::new(Runner::new(HostEnv::from_pairs([
            ("MANDOR_DATA_DIR", dir.path().to_string_lossy().into_owned()),
            ("PATH", String::new()),
        ])))
    }

    /// A server whose host records into `log`; `hold` keeps every task at the queue.
    fn server(dir: &tempfile::TempDir, log: &Log, hold: watch::Receiver<bool>) -> MandorServer {
        let host = Rec {
            runner: runner(dir),
            log: log.clone(),
            hold,
        };
        MandorServer::with_host(Arc::new(host), dir.path().to_path_buf())
    }

    /// The task that holds the app's connection: its aborted task stands for a dead app.
    type AppTask = Arc<std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>>;

    /// A connector to `app`. Each call opens a new duplex and serves `app` on it, unless
    /// `up` is false, when the attempt fails as a missing pipe does.
    fn connector(
        app: &MandorServer,
        up: Arc<AtomicBool>,
        calls: Arc<AtomicUsize>,
        task: AppTask,
    ) -> Connector {
        let app = app.clone();
        Arc::new(move || -> Dial {
            calls.fetch_add(1, Ordering::SeqCst);
            let app = app.clone();
            let task = task.clone();
            let up = up.clone();
            Box::pin(async move {
                if !up.load(Ordering::SeqCst) {
                    return Err(io::Error::new(io::ErrorKind::NotFound, "no app pipe"));
                }
                let (client_io, server_io) = tokio::io::duplex(64 * 1024);
                let handle = tokio::spawn(async move {
                    if let Ok(service) = app.serve(server_io).await {
                        let _ = service.waiting().await;
                    }
                });
                *task.lock().expect("task") = Some(handle);
                let stream: Box<dyn PipeStream> = Box::new(client_io);
                Ok(stream)
            })
        })
    }

    /// A connector that never resolves.
    fn stuck_connector(calls: Arc<AtomicUsize>) -> Connector {
        Arc::new(move || -> Dial {
            calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(std::future::pending::<io::Result<Box<dyn PipeStream>>>())
        })
    }

    /// A client of `server` over a duplex; the server runs until the client leaves.
    async fn client_of(server: ForwardServer) -> RunningService<RoleClient, ()> {
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            if let Ok(service) = server.serve(server_io).await {
                let _ = service.waiting().await;
            }
        });
        ().serve(client_io).await.expect("client handshake")
    }

    async fn call(
        client: &RunningService<RoleClient, ()>,
        name: &'static str,
        args: Value,
    ) -> Result<CallToolResult, ClientError> {
        let arguments = args.as_object().cloned().unwrap_or_default();
        client
            .call_tool(CallToolRequestParams::new(name).with_arguments(arguments))
            .await
    }

    fn delegate_args() -> Value {
        json!({ "goal": "look around", "kind": "explore", "worker": "claude", "wait_secs": 1 })
    }

    fn text_of(result: &CallToolResult) -> String {
        serde_json::to_string(result).expect("json")
    }

    fn task_id_of(result: &CallToolResult) -> String {
        result
            .structured_content
            .as_ref()
            .and_then(|v| v["task_id"].as_str())
            .expect("task id")
            .to_string()
    }

    fn has(log: &Log, line: &str) -> bool {
        log.lock().expect("log").iter().any(|l| l == line)
    }

    fn any_queued(log: &Log) -> bool {
        log.lock()
            .expect("log")
            .iter()
            .any(|l| l.starts_with("queued"))
    }

    /// Polls `cond` for up to five seconds.
    async fn wait_for(mut cond: impl FnMut() -> bool) -> bool {
        for _ in 0..500 {
            if cond() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        false
    }

    struct Setup {
        _local_dir: tempfile::TempDir,
        _app_dir: tempfile::TempDir,
        local_log: Log,
        app_log: Log,
        up: Arc<AtomicBool>,
        calls: Arc<AtomicUsize>,
        task: AppTask,
        hold: watch::Sender<bool>,
        forward: ForwardServer,
    }

    fn setup(hold: bool) -> Setup {
        let local_dir = tempfile::tempdir().expect("tempdir");
        let app_dir = tempfile::tempdir().expect("tempdir");
        let local_log = Log::default();
        let app_log = Log::default();
        let (hold_tx, hold_rx) = watch::channel(hold);
        let app = server(&app_dir, &app_log, hold_rx);
        let up = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(AtomicUsize::new(0));
        let task = AppTask::default();
        let connector = connector(&app, up.clone(), calls.clone(), task.clone());
        let local = server(&local_dir, &local_log, watch::channel(false).1);
        Setup {
            _local_dir: local_dir,
            _app_dir: app_dir,
            local_log,
            app_log,
            up,
            calls,
            task,
            hold: hold_tx,
            forward: ForwardServer::new(local, connector),
        }
    }

    impl Setup {
        /// The app dies: its serving task ends, so the client's transport closes.
        fn kill_app(&self) {
            self.up.store(false, Ordering::SeqCst);
            if let Some(handle) = self.task.lock().expect("task").take() {
                handle.abort();
            }
        }
    }

    #[tokio::test]
    async fn delegate_reaches_the_app_and_the_connection_is_reused() {
        let s = setup(false);
        let client = client_of(s.forward.clone()).await;
        let first = call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("first");
        let second = call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("second");
        assert!(first.structured_content.is_some() && second.structured_content.is_some());
        assert!(any_queued(&s.app_log), "the app's host saw the task");
        assert!(!any_queued(&s.local_log), "the local host saw nothing");
        assert_eq!(
            s.calls.load(Ordering::SeqCst),
            1,
            "one connection for two calls"
        );
    }

    #[tokio::test]
    async fn failing_connector_runs_locally() {
        let local_dir = tempfile::tempdir().expect("tempdir");
        let local_log = Log::default();
        let local = server(&local_dir, &local_log, watch::channel(false).1);
        let connector: Connector = Arc::new(|| -> Dial {
            Box::pin(async {
                Err::<Box<dyn PipeStream>, _>(io::Error::new(
                    io::ErrorKind::NotFound,
                    "no app pipe",
                ))
            })
        });
        let client = client_of(ForwardServer::new(local, connector)).await;
        let result = call(&client, "mandor_workers", json!({}))
            .await
            .expect("workers");
        assert!(text_of(&result).contains("Mandor workers"));
    }

    #[tokio::test]
    async fn app_only_refuses_a_delegate_while_the_app_is_closed() {
        let s = setup(false);
        s.up.store(false, Ordering::SeqCst);
        let client = client_of(s.forward.clone().app_only()).await;
        let refused = call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("delegate");
        assert!(text_of(&refused).contains(APP_CLOSED));
        assert!(!any_queued(&s.local_log), "nothing was queued locally");
        let workers = call(&client, "mandor_workers", json!({}))
            .await
            .expect("workers");
        assert!(text_of(&workers).contains("Mandor workers"));
    }

    #[tokio::test]
    async fn app_only_forwards_the_next_delegate_when_the_app_is_back() {
        let s = setup(false);
        s.up.store(false, Ordering::SeqCst);
        let client = client_of(s.forward.clone().app_only()).await;
        call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("first");
        s.up.store(true, Ordering::SeqCst);
        let result = call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("second");
        assert!(!text_of(&result).contains(APP_CLOSED));
        assert!(any_queued(&s.app_log), "the app took the task");
        assert!(!any_queued(&s.local_log), "the local host saw nothing");
    }

    #[tokio::test(start_paused = true)]
    async fn stuck_connector_runs_locally_after_one_limit_for_parallel_calls() {
        let local_dir = tempfile::tempdir().expect("tempdir");
        let local = server(&local_dir, &Log::default(), watch::channel(false).1);
        let calls = Arc::new(AtomicUsize::new(0));
        let forward = ForwardServer::new(local, stuck_connector(calls.clone()));
        let a = client_of(forward.clone()).await;
        let b = client_of(forward.clone()).await;
        let c = client_of(forward.clone()).await;
        let start = tokio::time::Instant::now();
        let (ra, rb, rc) = tokio::join!(
            call(&a, "mandor_workers", json!({})),
            call(&b, "mandor_workers", json!({})),
            call(&c, "mandor_workers", json!({})),
        );
        for r in [ra, rb, rc] {
            assert!(text_of(&r.expect("call")).contains("Mandor workers"));
        }
        assert!(start.elapsed() < CONNECT_LIMIT * 2, "one limit, not three");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "no second attempt");
    }

    #[tokio::test]
    async fn after_the_app_closes_the_next_delegate_runs_locally_and_the_session_lives() {
        let s = setup(false);
        let client = client_of(s.forward.clone()).await;
        call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("first");
        s.kill_app();
        let closed = {
            let forward = s.forward.clone();
            wait_for(move || {
                forward
                    .link
                    .peer
                    .try_lock()
                    .ok()
                    .and_then(|slot| slot.as_ref().map(|c| c.peer().is_transport_closed()))
                    .unwrap_or(false)
            })
            .await
        };
        assert!(closed, "the closed transport is noticed");
        let result = call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("second");
        let text = text_of(&result);
        assert!(!text.contains("may or may not have taken effect"));
        assert!(any_queued(&s.local_log), "the task ran locally");
        call(&client, "mandor_workers", json!({}))
            .await
            .expect("the session lives");
    }

    #[tokio::test]
    async fn app_dying_during_a_delegate_gives_the_tool_error_and_starts_nothing_locally() {
        let s = setup(true);
        let client = client_of(s.forward.clone()).await;
        let waiting = tokio::spawn(async move {
            let mut args = delegate_args();
            args["wait_secs"] = json!(30);
            call(&client, "mandor_delegate", args).await
        });
        assert!(
            wait_for(|| any_queued(&s.app_log)).await,
            "the app queued the task"
        );
        s.kill_app();
        let result = waiting.await.expect("join").expect("call");
        assert!(text_of(&result).contains(MAY_HAVE_STARTED));
        assert!(!any_queued(&s.local_log), "no local task was started");
    }

    #[tokio::test]
    async fn app_dying_during_a_result_wait_is_answered_locally() {
        let s = setup(true);
        let client = Arc::new(client_of(s.forward.clone()).await);
        let started = call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("start");
        let id = task_id_of(&started);
        let waiting = {
            let client = client.clone();
            tokio::spawn(async move {
                call(
                    &client,
                    "mandor_result",
                    json!({ "task_id": id, "wait_secs": 30 }),
                )
                .await
            })
        };
        tokio::time::sleep(Duration::from_millis(50)).await;
        s.kill_app();
        let result = waiting.await.expect("join").expect("call");
        assert!(!text_of(&result).contains(MAY_HAVE_STARTED));
    }

    #[tokio::test]
    async fn a_task_started_locally_is_answered_locally_while_the_app_is_reachable() {
        let s = setup(false);
        s.up.store(false, Ordering::SeqCst);
        let client = client_of(s.forward.clone()).await;
        let started = call(&client, "mandor_delegate", delegate_args())
            .await
            .expect("start");
        let id = task_id_of(&started);
        assert!(has(&s.local_log, &format!("queued {id}")));
        s.up.store(true, Ordering::SeqCst);
        let result = call(&client, "mandor_result", json!({ "task_id": id }))
            .await
            .expect("result");
        assert!(text_of(&result).contains(&id));
        assert!(
            !has(&s.app_log, &format!("queued {id}")),
            "the app never saw it"
        );
        assert_eq!(
            s.calls.load(Ordering::SeqCst),
            1,
            "no connection was tried for it"
        );
    }

    #[tokio::test]
    async fn a_task_started_over_a_connection_ends_after_the_client_leaves() {
        let s = setup(true);
        let client = client_of(s.forward.clone()).await;
        let started = call(
            &client,
            "mandor_delegate",
            json!({ "goal": "look", "kind": "explore", "worker": "claude", "wait_secs": 0 }),
        )
        .await
        .expect("start");
        let id = task_id_of(&started);
        drop(client);
        drop(s.forward);
        let serving_ended = wait_for(|| {
            s.task
                .lock()
                .expect("task")
                .as_ref()
                .is_some_and(|h| h.is_finished())
        })
        .await;
        assert!(serving_ended, "the app connection closed");
        let done = format!("done {id}");
        assert!(!has(&s.app_log, &done), "the task is still held");
        s.hold.send_replace(false);
        assert!(
            wait_for(|| has(&s.app_log, &done)).await,
            "the task reached done on the app"
        );
    }

    #[tokio::test]
    async fn an_mcp_error_from_the_app_comes_back_and_keeps_the_connection() {
        let s = setup(false);
        let client = client_of(s.forward.clone()).await;
        let bad = call(&client, "mandor_nope", json!({})).await;
        assert!(
            matches!(bad, Err(ClientError::McpError(_))),
            "the same error comes back"
        );
        call(&client, "mandor_workers", json!({}))
            .await
            .expect("workers");
        assert_eq!(s.calls.load(Ordering::SeqCst), 1, "the connection was kept");
    }

    fn tasks_client_config() -> ClientConfig {
        ClientConfig::new(
            ClientCapabilities::builder().enable_tasks().build(),
            Implementation::new("test", "0"),
        )
    }

    /// A client of `server` that declares the tasks extension (SEP-2663).
    async fn tasks_client_of(server: ForwardServer) -> RunningService<RoleClient, ClientConfig> {
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            if let Ok(service) = server.serve(server_io).await {
                let _ = service.waiting().await;
            }
        });
        tasks_client_config()
            .serve(client_io)
            .await
            .expect("tasks handshake")
    }

    async fn call_task(
        client: &RunningService<RoleClient, ClientConfig>,
        name: &'static str,
        args: Value,
    ) -> Result<CallToolResponse, ClientError> {
        let arguments = args.as_object().cloned().unwrap_or_default();
        client
            .call_tool_once(CallToolRequestParams::new(name).with_arguments(arguments))
            .await
    }

    /// Polls `tasks/get` until the task is terminal.
    async fn wait_task(
        client: &RunningService<RoleClient, ClientConfig>,
        task_id: &str,
    ) -> DetailedTask {
        for _ in 0..500 {
            let info = client
                .peer()
                .get_task(GetTaskParams::new(task_id))
                .await
                .expect("tasks/get");
            if info.task.status().is_terminal() {
                return info.task;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("task {task_id} did not end");
    }

    fn created_task(response: CallToolResponse) -> CreateTaskResult {
        match response {
            CallToolResponse::Task(created) => created,
            other => panic!("expected a task, got {other:?}"),
        }
    }

    fn completed_tool_result(task: &DetailedTask) -> CallToolResult {
        match &task.payload {
            TaskPayload::Completed { result } => {
                serde_json::from_value(Value::Object(result.clone())).expect("tool result")
            }
            other => panic!("expected completed, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_tasks_client_gets_a_task_from_the_app_and_polls_it_to_the_end() {
        let s = setup(true);
        let client = tasks_client_of(s.forward.clone()).await;
        assert!(
            client
                .peer_info()
                .expect("server info")
                .capabilities
                .supports_tasks(),
            "the server announces the tasks extension"
        );
        let response = call_task(&client, "mandor_delegate", delegate_args())
            .await
            .expect("call");
        let created = created_task(response);
        assert_eq!(created.result_type, ResultType::TASK);
        let task_id = created.task.task_id.clone();
        let info = client
            .peer()
            .get_task(GetTaskParams::new(task_id.clone()))
            .await
            .expect("tasks/get");
        assert_eq!(info.task.status(), TaskStatus::Working);
        assert!(any_queued(&s.app_log), "the app started the work");

        s.hold.send_replace(false);
        let end = wait_task(&client, &task_id).await;
        let result = completed_tool_result(&end);
        let view = result.structured_content.expect("task view");
        assert_eq!(view["done"], json!(true));
        let mandor_id = view["task_id"].as_str().expect("mandor task id");
        assert!(has(&s.app_log, &format!("queued {mandor_id}")));
        assert!(has(&s.app_log, &format!("done {mandor_id}")));
        assert!(!any_queued(&s.local_log), "the app ran it");
        client.cancel().await.expect("close");
    }

    #[tokio::test]
    async fn a_tasks_client_still_gets_an_input_error_at_once() {
        let s = setup(true);
        let client = tasks_client_of(s.forward.clone()).await;
        let response = call_task(
            &client,
            "mandor_delegate",
            json!({ "goal": "look", "kind": "explore", "worker": "claude", "wait_secs": 601 }),
        )
        .await
        .expect("call");
        match response {
            CallToolResponse::Complete(result) => {
                assert_eq!(result.is_error, Some(true));
                assert!(!any_queued(&s.app_log), "nothing started");
            }
            other => panic!("expected an error result, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_tasks_client_cancels_a_forwarded_task() {
        let s = setup(true);
        let client = tasks_client_of(s.forward.clone()).await;
        let response = call_task(&client, "mandor_delegate", delegate_args())
            .await
            .expect("call");
        let task_id = created_task(response).task.task_id;
        client
            .peer()
            .cancel_task(CancelTaskParams::new(task_id.clone()))
            .await
            .expect("tasks/cancel ack");
        let end = wait_task(&client, &task_id).await;
        assert!(
            matches!(end.payload, TaskPayload::Cancelled),
            "got {:?}",
            end.payload
        );
        assert!(
            wait_for(|| {
                s.app_log
                    .lock()
                    .expect("log")
                    .iter()
                    .any(|l| l.starts_with("done "))
            })
            .await,
            "the app's task stopped"
        );
    }

    #[tokio::test]
    async fn a_tasks_client_gets_one_task_for_a_fan_out() {
        let s = setup(true);
        let client = tasks_client_of(s.forward.clone()).await;
        let args = json!({ "tasks": [
            { "goal": "a", "kind": "explore", "worker": "claude" },
            { "goal": "b", "kind": "explore", "worker": "codex" }
        ]});
        let response = call_task(&client, "mandor_fanout", args)
            .await
            .expect("call");
        let task_id = created_task(response).task.task_id;
        s.hold.send_replace(false);
        let end = wait_task(&client, &task_id).await;
        let result = completed_tool_result(&end);
        let views = result.structured_content.expect("views")["tasks"]
            .as_array()
            .cloned()
            .expect("task array");
        assert_eq!(views.len(), 2);
        assert!(views.iter().all(|v| v["done"] == json!(true)));
    }

    #[tokio::test]
    async fn without_the_app_a_tasks_client_is_served_by_the_local_server() {
        let s = setup(false);
        s.up.store(false, Ordering::SeqCst);
        let client = tasks_client_of(s.forward.clone()).await;
        let response = call_task(&client, "mandor_delegate", delegate_args())
            .await
            .expect("call");
        let task_id = created_task(response).task.task_id;
        let end = wait_task(&client, &task_id).await;
        let result = completed_tool_result(&end);
        let view = result.structured_content.expect("task view");
        assert_eq!(view["done"], json!(true));
        let mandor_id = view["task_id"].as_str().expect("mandor task id");
        assert!(has(&s.local_log, &format!("done {mandor_id}")));
        assert!(!any_queued(&s.app_log), "the app saw nothing");
        assert_eq!(s.calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_tasks_client_on_a_plain_server_cancels_its_task() {
        let dir = tempfile::tempdir().expect("tempdir");
        let log = Log::default();
        let (hold_tx, hold_rx) = watch::channel(true);
        let server = server(&dir, &log, hold_rx);
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            if let Ok(service) = server.serve(server_io).await {
                let _ = service.waiting().await;
            }
        });
        let client = tasks_client_config()
            .serve(client_io)
            .await
            .expect("handshake");
        let response = call_task(&client, "mandor_delegate", delegate_args())
            .await
            .expect("call");
        let task_id = created_task(response).task.task_id;
        client
            .peer()
            .cancel_task(CancelTaskParams::new(task_id.clone()))
            .await
            .expect("tasks/cancel ack");
        let end = wait_task(&client, &task_id).await;
        assert!(
            matches!(end.payload, TaskPayload::Cancelled),
            "got {:?}",
            end.payload
        );
        assert!(
            wait_for(|| {
                log.lock()
                    .expect("log")
                    .iter()
                    .any(|l| l.starts_with("done "))
            })
            .await,
            "the task on the server stopped"
        );
        hold_tx.send_replace(false);
    }

    #[test]
    fn forwarding_is_refused_in_workers_and_ci() {
        let dir = tempfile::tempdir().expect("tempdir");
        let check = |pairs: &[(&str, &str)]| {
            let mut all = vec![(
                "MANDOR_DATA_DIR".to_string(),
                dir.path().to_string_lossy().into_owned(),
            )];
            all.extend(pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())));
            forwarding_allowed(&Runner::new(HostEnv::from_pairs(all)))
        };
        assert!(!check(&[("MANDOR_DEPTH", "1")]));
        assert!(!check(&[("CI", "1")]));
        assert!(!check(&[("CI", "true")]));
        assert!(!check(&[("GITHUB_ACTIONS", "true")]));
        assert!(check(&[]));
        assert!(check(&[("CI", "0")]));
    }
}
