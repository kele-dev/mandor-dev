//! Codex through `codex app-server` (opt-in with `MANDOR_CODEX_APP_SERVER=1`).
//!
//! The app server speaks JSON-RPC over stdio (one message per line, no `jsonrpc` field
//! on the server's side). Unlike `codex exec`, it keeps a session: Mandor can answer the
//! worker's requests while it runs, which approvals, steering and a clean interrupt need.
//! Protocol read from the Codex sources (`codex-rs/app-server-protocol`, Apache-2.0) and
//! checked with Codex 0.180.0 on 2026-12-23.
//!
//! One run:
//! 1. stdin starts with `initialize` (id 1); Mandor sends `initialized` after its answer.
//! 2. API key mode: `account/login/start` with the key (id 2). Codex keeps it in memory
//!    only (`cli_auth_credentials_store="ephemeral"`) under a Mandor-owned `CODEX_HOME`,
//!    so the user's own Codex login and config are never read or written. The key never
//!    goes on the command line or into a file.
//!    Subscription mode (opt-in, see the ToS table): no login call; Codex uses its own
//!    saved login in the user's `CODEX_HOME`, which Mandor never reads.
//! 3. `thread/start` (id 3), or `thread/resume` for a task that goes on in a session: the
//!    thread, ephemeral unless an agent has the task, and the sandbox of the task kind. Approval
//!    policy `on-request` when someone can answer (a task from the app): Codex may ask to
//!    go past the sandbox, and each request becomes an [`AgentEvent::ApprovalRequest`]
//!    that waits for the user's [`ApprovalAnswer`]. Otherwise `never`: Codex asks for
//!    nothing and stays inside the sandbox.
//! 4. `turn/start` (id 4) with the prompt.
//! 5. `turn/completed` ends the run: stdin closes and the server exits.
//!
//! While the turn runs, a message from the user can be added to it (`turn/steer`).
//!
//! Any other request from the server is declined (approvals nobody can answer) or
//! answered with an error, so a run never waits on an answer nobody can give.

use std::collections::HashMap;

use mandor_core::{
    AgentEvent, ApprovalAnswer, ApprovalDecision, ApprovalKind, AuthMode, Effort, FileChangeKind,
    TaskSpec, ToolOutput, Usage, tr,
};
use serde_json::{Value, json};

use crate::{Decoder, DiffLines, HostEnv, parse_line, short, str_field, u64_field};

/// Turns the app server transport on for Codex workers.
pub const APP_SERVER_VAR: &str = "MANDOR_CODEX_APP_SERVER";

const ID_INITIALIZE: u64 = 1;
const ID_LOGIN: u64 = 2;
const ID_THREAD: u64 = 3;
const ID_TURN: u64 = 4;
/// Steering requests count up from here.
const ID_STEER_FIRST: u64 = 100;

/// Whether Codex workers run through `codex app-server`.
pub fn enabled(host: &HostEnv) -> bool {
    host.flag(APP_SERVER_VAR)
}

/// How much of one window of a ChatGPT plan is used, as Codex says it.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitWindow {
    pub used_percent: f64,
    /// How long the window is: 300 for five hours, 10080 for a week.
    pub minutes: Option<i64>,
    /// When it starts again, in seconds since 1970.
    pub resets_unix: Option<i64>,
}

/// What comes after a line of the server while it is asked for the limits.
#[derive(Debug, PartialEq)]
pub enum LimitsStep {
    /// Something else; the next line may be it.
    Wait,
    /// Send this.
    Send(Vec<u8>),
    Done(Result<Vec<LimitWindow>, String>),
}

/// The question how much of the plan is used (`account/rateLimits/read`). It starts no thread,
/// so it costs nothing, and Codex uses its own login, which Mandor does not read.
pub mod limits {
    use super::*;

    const ID_LIMITS: u64 = 2;

    /// The arguments of the program and the environment it gets.
    pub fn command(host: &HostEnv) -> (Vec<String>, Vec<(String, String)>) {
        (
            args(AuthMode::Subscription, None),
            crate::env::build_env(host, &["CODEX_HOME"], vec![]),
        )
    }

    pub fn first(version: &str) -> Vec<u8> {
        first_input(version)
    }

    pub fn step(said: &[u8]) -> LimitsStep {
        let Ok(v) = serde_json::from_slice::<Value>(said) else {
            return LimitsStep::Wait;
        };
        let id = v.get("id").and_then(Value::as_u64);
        if v.get("method").is_some() || !matches!(id, Some(ID_INITIALIZE | ID_LIMITS)) {
            return LimitsStep::Wait;
        }
        if let Some(err) = v.get("error") {
            let why = str_field(err, "message").unwrap_or_else(|| err.to_string());
            return LimitsStep::Done(Err(why));
        }
        if id == Some(ID_INITIALIZE) {
            let mut out = line(&json!({ "jsonrpc": "2.0", "method": "initialized" }));
            out.extend(line(&json!({
                "jsonrpc": "2.0", "id": ID_LIMITS, "method": "account/rateLimits/read",
            })));
            return LimitsStep::Send(out);
        }
        let limits = v.get("result").and_then(|r| r.get("rateLimits"));
        LimitsStep::Done(Ok(windows(limits)))
    }

    fn windows(limits: Option<&Value>) -> Vec<LimitWindow> {
        let mut out: Vec<LimitWindow> = ["primary", "secondary"]
            .iter()
            .filter_map(|k| limits?.get(k))
            .filter_map(|w| {
                let used = w.get("usedPercent")?.as_f64()?;
                Some(LimitWindow {
                    used_percent: used.clamp(0.0, 100.0),
                    minutes: w.get("windowDurationMins").and_then(Value::as_i64),
                    resets_unix: w.get("resetsAt").and_then(Value::as_i64),
                })
            })
            .collect();
        out.sort_by_key(|w| w.minutes);
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_question_starts_no_thread_and_reads_every_window() {
            let start = String::from_utf8(first("1")).unwrap();
            assert!(start.contains("\"initialize\""), "{start}");
            let LimitsStep::Send(next) = step(br#"{"id":1,"result":{"userAgent":"x"}}"#) else {
                panic!("no question");
            };
            let next = String::from_utf8(next).unwrap();
            assert!(next.contains("initialized") && next.contains("account/rateLimits/read"));
            assert!(!next.contains("thread"));
            let note = br#"{"method":"account/rateLimits/updated","params":{}}"#;
            assert_eq!(step(note), LimitsStep::Wait);
            assert_eq!(step(b"not json"), LimitsStep::Wait);
            let said = br#"{"id":2,"result":{"rateLimits":{"limitId":"codex",
                "primary":{"usedPercent":31,"windowDurationMins":10080,"resetsAt":1798000000},
                "secondary":{"usedPercent":82.5,"windowDurationMins":300,"resetsAt":null}}}}"#;
            let LimitsStep::Done(Ok(windows)) = step(said) else {
                panic!("no answer");
            };
            assert_eq!(windows[0].minutes, Some(300));
            assert_eq!(windows[0].used_percent, 82.5);
            assert_eq!(windows[1].resets_unix, Some(1_798_000_000));
        }

        #[test]
        fn no_window_is_no_figure_and_a_refusal_keeps_its_words() {
            let none = br#"{"id":2,"result":{"rateLimits":{"primary":null,"secondary":null}}}"#;
            assert_eq!(step(none), LimitsStep::Done(Ok(vec![])));
            let no =
                br#"{"id":2,"error":{"code":-32600,"message":"chatgpt authentication required"}}"#;
            let want = "chatgpt authentication required".to_string();
            assert_eq!(step(no), LimitsStep::Done(Err(want)));
        }
    }
}

/// The fixed arguments. In API key mode the login lives only in the server's memory.
pub(crate) fn args(auth: AuthMode, effort: Option<Effort>) -> Vec<String> {
    let mut args = vec!["app-server".to_string()];
    // Complete, so that it is valid without an entry of the user; off, so that a worker cannot hand out tasks.
    args.extend([
        "-c".into(),
        "mcp_servers.mandor={command='mandor',args=['mcp'],enabled=false}".into(),
    ]);
    if auth == AuthMode::ApiKey {
        args.push("-c".into());
        args.push("cli_auth_credentials_store=\"ephemeral\"".into());
    }
    // On Windows, Codex refuses commands when the user config is empty unless the
    // sandbox is unelevated; the sandbox stays on.
    if cfg!(windows) {
        args.extend(["-c".into(), "windows.sandbox='unelevated'".into()]);
    }
    if let Some(effort) = effort {
        args.extend(["-c".into(), effort_setting(effort)]);
    }
    args
}

/// The `-c` setting of an effort, for `codex exec` too.
pub(crate) fn effort_setting(effort: Effort) -> String {
    format!("model_reasoning_effort='{}'", effort.as_str())
}

/// The first line on stdin: `initialize`.
pub(crate) fn first_input(version: &str) -> Vec<u8> {
    line(&json!({
        "jsonrpc": "2.0",
        "id": ID_INITIALIZE,
        "method": "initialize",
        "params": {
            "clientInfo": { "name": "mandor", "title": "Mandor", "version": version },
            "capabilities": { "experimentalApi": false, "requestAttestation": false },
        },
    }))
}

fn line(v: &Value) -> Vec<u8> {
    let mut out = v.to_string().into_bytes();
    out.push(b'\n');
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Initializing,
    LoggingIn,
    StartingThread,
    StartingTurn,
    Running,
    Done,
}

/// Drives one app server session and decodes its notifications.
pub struct AppServerDecoder {
    api_key: Option<String>,
    prompt: String,
    images: Vec<String>,
    sandbox: &'static str,
    model: Option<String>,
    cwd: String,
    /// The thread to go on in.
    resume: Option<String>,
    /// An ephemeral thread cannot be resumed, and only a task of an agent gets a reply.
    ephemeral: bool,
    phase: Phase,
    thread_id: Option<String>,
    writes: Vec<Vec<u8>>,
    last_message: Option<String>,
    interactive: bool,
    /// Approval requests waiting for the user, by Mandor's id: the server's request id.
    pending: HashMap<String, Value>,
    /// Answers sent, until the server says the request is resolved.
    answered: HashMap<String, ApprovalDecision>,
    turn_id: Option<String>,
    next_steer: u64,
    /// Steering messages sent, by request id, until the server answers.
    steers: HashMap<u64, String>,
    /// When the full rate limit windows reset, from the latest report of them.
    limit_resets_unix: Option<i64>,
}

impl std::fmt::Debug for AppServerDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the key.
        f.debug_struct("AppServerDecoder")
            .field("phase", &self.phase)
            .field("thread_id", &self.thread_id)
            .finish_non_exhaustive()
    }
}

impl AppServerDecoder {
    /// `api_key` is set in API key mode only. `interactive`: someone answers approvals.
    pub fn new(spec: &TaskSpec, prompt: &str, api_key: Option<String>, interactive: bool) -> Self {
        Self {
            api_key,
            prompt: prompt.to_string(),
            images: spec.images.clone(),
            sandbox: if spec.kind.is_read_only() {
                "read-only"
            } else {
                "workspace-write"
            },
            model: spec.model.clone(),
            cwd: spec.cwd.clone(),
            resume: spec.resume.clone(),
            ephemeral: spec.agent.is_none(),
            phase: Phase::Initializing,
            thread_id: None,
            writes: Vec::new(),
            last_message: None,
            interactive,
            pending: HashMap::new(),
            answered: HashMap::new(),
            turn_id: None,
            next_steer: ID_STEER_FIRST,
            steers: HashMap::new(),
            limit_resets_unix: None,
        }
    }

    fn send(&mut self, v: Value) {
        self.writes.push(line(&v));
    }

    fn request(&mut self, id: u64, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
    }

    fn start_thread(&mut self) {
        let mut params = json!({
            "sandbox": self.sandbox,
            "approvalPolicy": if self.interactive { "on-request" } else { "never" },
        });
        let method = self.thread_method();
        match &self.resume {
            Some(id) => {
                params["threadId"] = json!(id);
                params["cwd"] = json!(self.cwd);
                // A long session would come back as one huge line.
                params["excludeTurns"] = json!(true);
            }
            None => params["ephemeral"] = json!(self.ephemeral),
        }
        if let Some(model) = &self.model {
            params["model"] = json!(model);
        }
        self.phase = Phase::StartingThread;
        self.request(ID_THREAD, method, params);
    }

    fn thread_method(&self) -> &'static str {
        if self.resume.is_some() {
            "thread/resume"
        } else {
            "thread/start"
        }
    }

    fn fail(&mut self, message: String) -> Vec<AgentEvent> {
        self.phase = Phase::Done;
        vec![AgentEvent::Error { message }]
    }

    fn on_response(&mut self, id: u64, v: &Value) -> Vec<AgentEvent> {
        if let Some(text) = self.steers.remove(&id) {
            let message = v
                .get("error")
                .map(|e| str_field(e, "message").unwrap_or_else(|| e.to_string()));
            return vec![AgentEvent::Steered {
                text,
                accepted: message.is_none(),
                message,
            }];
        }
        if let Some(err) = v.get("error") {
            let what = match id {
                ID_INITIALIZE => "initialize",
                ID_LOGIN => "login with the API key",
                ID_THREAD => self.thread_method(),
                ID_TURN => "turn/start",
                _ => "request",
            };
            let msg = str_field(err, "message").unwrap_or_else(|| err.to_string());
            return self.fail(format!("Codex app server refused {what}: {msg}"));
        }
        let result = v.get("result").cloned().unwrap_or(Value::Null);
        match (id, self.phase) {
            (ID_INITIALIZE, Phase::Initializing) => {
                self.send(json!({ "jsonrpc": "2.0", "method": "initialized" }));
                match self.api_key.take() {
                    Some(key) => {
                        self.phase = Phase::LoggingIn;
                        self.request(
                            ID_LOGIN,
                            "account/login/start",
                            json!({ "type": "apiKey", "apiKey": key }),
                        );
                    }
                    None => self.start_thread(),
                }
                vec![]
            }
            (ID_LOGIN, Phase::LoggingIn) => {
                self.start_thread();
                vec![]
            }
            (ID_THREAD, Phase::StartingThread) => {
                let thread = result.get("thread");
                let Some(id) = thread.and_then(|t| str_field(t, "id")) else {
                    return self.fail("Codex app server started a thread without an id".into());
                };
                self.thread_id = Some(id.clone());
                self.phase = Phase::StartingTurn;
                let mut input =
                    vec![json!({ "type": "text", "text": self.prompt, "text_elements": [] })];
                input.extend(
                    self.images
                        .iter()
                        .map(|path| json!({ "type": "localImage", "path": path })),
                );
                self.request(
                    ID_TURN,
                    "turn/start",
                    json!({ "threadId": id, "input": input }),
                );
                vec![AgentEvent::Started {
                    session_id: Some(id),
                    model: thread.and_then(|t| str_field(t, "model")),
                }]
            }
            (ID_TURN, Phase::StartingTurn) => {
                self.phase = Phase::Running;
                if let Some(id) = result.get("turn").and_then(|t| str_field(t, "id")) {
                    self.turn_id = Some(id);
                }
                vec![]
            }
            _ => vec![other("response")],
        }
    }

    /// A request from the server. With someone to answer, approvals wait for the user;
    /// otherwise they are declined. Anything else gets a "method not found" error.
    fn on_server_request(&mut self, id: &Value, method: &str, params: &Value) -> Vec<AgentEvent> {
        let kind = match method {
            "item/commandExecution/requestApproval" => Some(ApprovalKind::Command),
            "item/fileChange/requestApproval" => Some(ApprovalKind::FileChange),
            _ => None,
        };
        if let Some(kind) = kind {
            if self.interactive && self.phase != Phase::Done {
                let approval_id = match id {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                self.pending.insert(approval_id.clone(), id.clone());
                return vec![AgentEvent::ApprovalRequest {
                    approval_id,
                    kind,
                    command: str_field(params, "command").map(|c| short(&c)),
                    cwd: str_field(params, "cwd"),
                    reason: str_field(params, "reason").or_else(|| {
                        str_field(params, "grantRoot")
                            .map(|r| tr!("writes in {r}", "menulis di {r}"))
                    }),
                }];
            }
            self.send(json!({ "jsonrpc": "2.0", "id": id, "result": { "decision": "decline" } }));
        } else if matches!(method, "applyPatchApproval" | "execCommandApproval") {
            // The older approval shape.
            self.send(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "decision": { "denied": { "rejection": "Mandor does not allow this" } } },
            }));
        } else {
            self.send(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Mandor does not handle {method}") },
            }));
        }
        vec![AgentEvent::Other {
            raw_type: format!("request/{method}"),
        }]
    }

    /// Withdraws requests nobody answered (the turn ended).
    fn withdraw_pending(&mut self) -> Vec<AgentEvent> {
        let mut ids: Vec<String> = self.pending.drain().map(|(k, _)| k).collect();
        ids.sort();
        ids.into_iter()
            .map(|approval_id| AgentEvent::ApprovalResolved {
                approval_id,
                decision: None,
            })
            .collect()
    }

    fn on_notification(&mut self, method: &str, p: &Value) -> Vec<AgentEvent> {
        match method {
            "item/started" => match p.get("item") {
                Some(item) if str_field(item, "type").as_deref() == Some("commandExecution") => {
                    vec![AgentEvent::ToolCall {
                        name: "shell".into(),
                        detail: str_field(item, "command").map(|c| short(&c)),
                        call_id: str_field(item, "id"),
                        diff: None,
                    }]
                }
                _ => vec![other(method)],
            },
            "item/completed" => match p.get("item") {
                Some(item) => self.completed_item(item),
                None => vec![other(method)],
            },
            "account/rateLimits/updated" => {
                self.remember_reset(p);
                vec![other(method)]
            }
            "thread/tokenUsage/updated" => {
                // The total of a resumed thread holds the earlier turns, and Codex repeats it
                // before ours starts: only the steps of our turn count then.
                let resumed = self.resume.is_some();
                if resumed && (self.turn_id.is_none() || str_field(p, "turnId") != self.turn_id) {
                    return vec![other(method)];
                }
                let counted = if resumed { "last" } else { "total" };
                let counted = p.get("tokenUsage").and_then(|u| u.get(counted));
                let f = |k: &str| counted.and_then(|t| u64_field(t, k));
                vec![AgentEvent::Usage {
                    usage: Usage {
                        input_tokens: f("inputTokens"),
                        output_tokens: f("outputTokens"),
                        cache_read_tokens: f("cachedInputTokens"),
                        cache_write_tokens: f("cacheWriteInputTokens"),
                        reasoning_tokens: f("reasoningOutputTokens"),
                        cost_usd: None,
                        cost_source: Default::default(),
                    },
                    // The thread's running total replaces earlier reports.
                    cumulative: !resumed,
                }]
            }
            "error" => {
                let retry = p.get("willRetry").and_then(Value::as_bool).unwrap_or(false);
                if retry {
                    vec![other("error/retry")]
                } else {
                    let error = p.get("error");
                    let msg = error
                        .and_then(|e| str_field(e, "message"))
                        .unwrap_or_else(|| "error".into());
                    let mut out = Vec::new();
                    if error.is_some_and(is_limit_error) {
                        out.push(AgentEvent::LimitReached {
                            resets_unix: self.limit_resets_unix,
                        });
                    }
                    out.push(AgentEvent::Error { message: msg });
                    out
                }
            }
            "serverRequest/resolved" => {
                let approval_id = match p.get("requestId") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => return vec![other(method)],
                };
                let decision = self.answered.remove(&approval_id);
                let was_pending = self.pending.remove(&approval_id).is_some();
                if decision.is_none() && !was_pending {
                    return vec![other(method)];
                }
                vec![AgentEvent::ApprovalResolved {
                    approval_id,
                    decision,
                }]
            }
            "turn/completed" => {
                self.phase = Phase::Done;
                let mut out = self.withdraw_pending();
                let turn = p.get("turn");
                let status = turn
                    .and_then(|t| str_field(t, "status"))
                    .unwrap_or_default();
                let error = turn
                    .and_then(|t| t.get("error"))
                    .and_then(|e| str_field(e, "message"));
                out.extend(match status.as_str() {
                    "completed" => match self.last_message.take() {
                        Some(text) => vec![AgentEvent::Final {
                            text,
                            is_error: false,
                        }],
                        None => vec![],
                    },
                    "interrupted" => vec![AgentEvent::Error {
                        message: error.unwrap_or_else(|| "turn interrupted".into()),
                    }],
                    _ => {
                        let mut failed = Vec::new();
                        if turn
                            .and_then(|t| t.get("error"))
                            .is_some_and(is_limit_error)
                        {
                            failed.push(AgentEvent::LimitReached {
                                resets_unix: self.limit_resets_unix,
                            });
                        }
                        failed.push(AgentEvent::Error {
                            message: error.unwrap_or_else(|| "turn failed".into()),
                        });
                        failed
                    }
                });
                out
            }
            _ => vec![other(method)],
        }
    }

    /// The latest reset among the full windows. A report without windows says nothing.
    fn remember_reset(&mut self, p: &Value) {
        let limits = p.get("rateLimits");
        let windows: Vec<&Value> = ["primary", "secondary"]
            .iter()
            .filter_map(|k| limits.and_then(|l| l.get(k)))
            .filter(|w| w.is_object())
            .collect();
        if windows.is_empty() {
            return;
        }
        self.limit_resets_unix = windows
            .iter()
            .filter(|w| {
                w.get("usedPercent")
                    .and_then(Value::as_f64)
                    .is_some_and(|used| used >= 100.0)
            })
            .filter_map(|w| w.get("resetsAt").and_then(Value::as_i64))
            .max();
    }

    fn completed_item(&mut self, item: &Value) -> Vec<AgentEvent> {
        let ty = str_field(item, "type").unwrap_or_default();
        match ty.as_str() {
            "agentMessage" => {
                let text = str_field(item, "text").unwrap_or_default();
                self.last_message = Some(text.clone());
                vec![AgentEvent::Message {
                    part_of: None,
                    text,
                }]
            }
            "reasoning" => {
                let parts = |k: &str| {
                    item.get(k)
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_default()
                };
                let summary = parts("summary");
                let text = if summary.is_empty() {
                    parts("content")
                } else {
                    summary
                };
                if text.is_empty() {
                    vec![]
                } else {
                    vec![AgentEvent::Reasoning { text }]
                }
            }
            "commandExecution" => {
                let ok = match item.get("exitCode").and_then(Value::as_i64) {
                    Some(code) => code == 0,
                    None => str_field(item, "status").as_deref() == Some("completed"),
                };
                let output = item
                    .get("aggregatedOutput")
                    .and_then(Value::as_str)
                    .and_then(ToolOutput::from_raw);
                vec![AgentEvent::ToolResult {
                    ok,
                    call_id: str_field(item, "id"),
                    output,
                }]
            }
            "fileChange" => item
                .get("changes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    let path = str_field(c, "path")?;
                    let kind = c.get("kind").and_then(|k| str_field(k, "type"));
                    let change = match kind.as_deref() {
                        Some("add") => FileChangeKind::Add,
                        Some("delete") => FileChangeKind::Delete,
                        _ => FileChangeKind::Update,
                    };
                    let diff = c
                        .get("diff")
                        .and_then(Value::as_str)
                        .and_then(|d| change_diff(change, d));
                    Some(AgentEvent::FileChange { path, change, diff })
                })
                .collect(),
            "mcpToolCall" => vec![AgentEvent::ToolCall {
                name: format!(
                    "{}/{}",
                    str_field(item, "server").unwrap_or_default(),
                    str_field(item, "tool").unwrap_or_default()
                ),
                detail: None,
                call_id: str_field(item, "id"),
                diff: None,
            }],
            "webSearch" => vec![AgentEvent::ToolCall {
                name: "web_search".into(),
                detail: str_field(item, "query").map(|q| short(&q)),
                call_id: str_field(item, "id"),
                diff: None,
            }],
            "userMessage" => vec![],
            _ => vec![AgentEvent::Other {
                raw_type: format!("item/{ty}"),
            }],
        }
    }
}

impl Decoder for AppServerDecoder {
    fn feed(&mut self, raw: &[u8]) -> Vec<AgentEvent> {
        let v = match parse_line(raw) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let method = str_field(&v, "method");
        match (v.get("id"), method) {
            // A request from the server: it has both an id and a method.
            (Some(id), Some(method)) => {
                let id = id.clone();
                let params = v.get("params").cloned().unwrap_or(Value::Null);
                self.on_server_request(&id, &method, &params)
            }
            (Some(id), None) => match id.as_u64() {
                Some(id) => self.on_response(id, &v),
                None => vec![other("response")],
            },
            (None, Some(method)) => {
                let params = v.get("params").cloned().unwrap_or(Value::Null);
                self.on_notification(&method, &params)
            }
            (None, None) => vec![other("unknown")],
        }
    }

    fn input_done(&self) -> bool {
        self.phase == Phase::Done
    }

    fn take_writes(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.writes)
    }

    fn answer(&mut self, answer: &ApprovalAnswer) -> bool {
        let Some(id) = self.pending.remove(&answer.approval_id) else {
            return false;
        };
        let decision = match answer.decision {
            ApprovalDecision::Accept => "accept",
            ApprovalDecision::AcceptForSession => "acceptForSession",
            ApprovalDecision::Decline => "decline",
        };
        self.send(json!({ "jsonrpc": "2.0", "id": id, "result": { "decision": decision } }));
        self.answered
            .insert(answer.approval_id.clone(), answer.decision);
        true
    }

    fn waiting_for_user(&self) -> bool {
        !self.pending.is_empty()
    }

    fn steer(&mut self, text: &str) -> bool {
        let (Phase::Running, Some(thread), Some(turn)) =
            (self.phase, self.thread_id.clone(), self.turn_id.clone())
        else {
            return false;
        };
        let id = self.next_steer;
        self.next_steer += 1;
        self.steers.insert(id, text.to_string());
        let input = json!([{ "type": "text", "text": text, "text_elements": [] }]);
        self.request(
            id,
            "turn/steer",
            json!({ "threadId": thread, "input": input, "expectedTurnId": turn }),
        );
        true
    }
}

fn other(ty: &str) -> AgentEvent {
    AgentEvent::Other {
        raw_type: ty.into(),
    }
}

/// The bounded diff of one changed file. An update comes as a unified diff; a new or a
/// deleted file may come as its text alone, whose lines then get their mark here.
fn change_diff(change: FileChangeKind, diff: &str) -> Option<String> {
    let unified = diff.starts_with("@@") || diff.starts_with("--- ");
    let mark = match change {
        FileChangeKind::Add if !unified => Some('+'),
        FileChangeKind::Delete if !unified => Some('-'),
        _ => None,
    };
    let mut lines = DiffLines::default();
    lines.add(mark, diff);
    lines.finish()
}

/// Whether a Codex error says that the login or key reached a limit: by its code, or by an
/// HTTP 429 in a single-entry object such as `{"responseTooManyFailedAttempts":{"httpStatusCode":429}}`.
fn is_limit_error(error: &Value) -> bool {
    match error.get("codexErrorInfo") {
        Some(Value::String(code)) => matches!(
            code.as_str(),
            "usageLimitExceeded"
                | "rateLimitExceeded"
                | "apiKeySpendLimitExceeded"
                | "projectSpendLimitExceeded"
                | "organizationSpendLimitExceeded"
        ),
        Some(Value::Object(map)) if map.len() == 1 => map
            .values()
            .next()
            .is_some_and(|v| u64_field(v, "httpStatusCode") == Some(429)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandor_core::{CliId, TaskKind};

    fn decoder(key: Option<&str>) -> AppServerDecoder {
        let spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Review);
        AppServerDecoder::new(&spec, "do it", key.map(str::to_string), false)
    }

    fn writes(d: &mut AppServerDecoder) -> Vec<Value> {
        d.take_writes()
            .iter()
            .map(|l| serde_json::from_slice(l).expect("json line"))
            .collect()
    }

    #[test]
    fn api_key_session_logs_in_then_starts_a_thread_and_a_turn() {
        let mut d = decoder(Some("sk-test"));
        assert!(d.feed(br#"{"id":1,"result":{"userAgent":"x"}}"#).is_empty());
        let w = writes(&mut d);
        assert_eq!(w[0]["method"], "initialized");
        assert_eq!(w[1]["method"], "account/login/start");
        assert_eq!(w[1]["params"]["apiKey"], "sk-test");
        assert!(!format!("{d:?}").contains("sk-test"));

        d.feed(br#"{"id":2,"result":{"type":"apiKey"}}"#);
        let w = writes(&mut d);
        assert_eq!(w[0]["method"], "thread/start");
        assert_eq!(w[0]["params"]["sandbox"], "read-only");
        assert_eq!(w[0]["params"]["approvalPolicy"], "never");
        assert_eq!(w[0]["params"]["ephemeral"], true);

        let ev = d.feed(br#"{"id":3,"result":{"thread":{"id":"t1","model":"gpt-x"}}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::Started {
                session_id: Some("t1".into()),
                model: Some("gpt-x".into())
            }]
        );
        let w = writes(&mut d);
        assert_eq!(w[0]["method"], "turn/start");
        assert_eq!(w[0]["params"]["threadId"], "t1");
        assert_eq!(w[0]["params"]["input"][0]["text"], "do it");
        assert!(!d.input_done());
    }

    #[test]
    fn subscription_session_skips_the_login() {
        let mut d = decoder(None);
        d.feed(br#"{"id":1,"result":{}}"#);
        let w = writes(&mut d);
        assert_eq!(w.len(), 2);
        assert_eq!(w[1]["method"], "thread/start");
    }

    #[test]
    fn a_completed_turn_gives_the_last_message_and_ends_input() {
        let mut d = decoder(None);
        d.feed(br#"{"id":1,"result":{}}"#);
        d.feed(br#"{"id":3,"result":{"thread":{"id":"t1"}}}"#);
        d.feed(br#"{"id":4,"result":{"turn":{"id":"u1","status":"inProgress"}}}"#);
        let ev = d.feed(br#"{"method":"item/started","params":{"item":{"type":"commandExecution","id":"c","command":"ls -la"}}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::ToolCall {
                name: "shell".into(),
                detail: Some("ls -la".into()),
                call_id: Some("c".into()),
                diff: None,
            }]
        );
        let ev = d.feed(br#"{"method":"item/completed","params":{"item":{"type":"commandExecution","id":"c","exitCode":0,"status":"completed"}}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::ToolResult {
                ok: true,
                call_id: Some("c".into()),
                output: None,
            }]
        );
        let ev = d.feed(br#"{"method":"item/completed","params":{"item":{"type":"fileChange","id":"f","changes":[{"path":"a.rs","kind":{"type":"add"},"diff":""},{"path":"b.rs","kind":{"type":"update","move_path":null},"diff":""}]}}}"#);
        assert_eq!(
            ev,
            vec![
                AgentEvent::FileChange {
                    path: "a.rs".into(),
                    change: FileChangeKind::Add,
                    diff: None,
                },
                AgentEvent::FileChange {
                    path: "b.rs".into(),
                    change: FileChangeKind::Update,
                    diff: None,
                },
            ]
        );
        d.feed(br#"{"method":"item/completed","params":{"item":{"type":"agentMessage","id":"m","text":"done"}}}"#);
        let ev = d.feed(br#"{"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"total":{"inputTokens":10,"outputTokens":3,"cachedInputTokens":2,"cacheWriteInputTokens":0,"reasoningOutputTokens":1,"totalTokens":13}}}}"#);
        assert!(
            matches!(&ev[0], AgentEvent::Usage { usage, cumulative: true } if usage.input_tokens == Some(10) && usage.output_tokens == Some(3))
        );
        let ev = d.feed(br#"{"method":"turn/completed","params":{"threadId":"t1","turn":{"id":"u1","status":"completed","error":null}}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::Final {
                text: "done".into(),
                is_error: false
            }]
        );
        assert!(d.input_done());
    }

    #[test]
    fn failures_end_the_session() {
        let mut d = decoder(Some("bad"));
        d.feed(br#"{"id":1,"result":{}}"#);
        let ev = d.feed(br#"{"id":2,"error":{"code":-32000,"message":"invalid key"}}"#);
        assert!(matches!(&ev[0], AgentEvent::Error { message } if message.contains("invalid key")));
        assert!(d.input_done());

        let mut d = decoder(None);
        let ev = d.feed(br#"{"method":"error","params":{"error":{"message":"Reconnecting... 2/5"},"willRetry":true}}"#);
        assert!(matches!(&ev[0], AgentEvent::Other { .. }));
        let ev = d.feed(br#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"quota"}}}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::Error {
                message: "quota".into()
            }]
        );
        assert!(d.input_done());
    }

    #[test]
    fn a_limit_is_said_before_its_error_and_other_errors_are_not_limits() {
        let mut d = decoder(None);
        let ev = d.feed(br#"{"method":"error","params":{"error":{"message":"Too many attempts","codexErrorInfo":{"responseTooManyFailedAttempts":{"httpStatusCode":429}}},"willRetry":false}}"#);
        assert_eq!(
            ev,
            vec![
                AgentEvent::LimitReached { resets_unix: None },
                AgentEvent::Error {
                    message: "Too many attempts".into()
                }
            ]
        );

        let mut d = decoder(None);
        let ev = d.feed(br#"{"method":"error","params":{"error":{"message":"Busy","codexErrorInfo":"serverOverloaded"},"willRetry":false}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::Error {
                message: "Busy".into()
            }]
        );

        let mut d = decoder(None);
        let ev = d.feed(br#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":{"message":"quota","codexErrorInfo":"usageLimitExceeded"}}}}"#);
        assert_eq!(
            ev,
            vec![
                AgentEvent::LimitReached { resets_unix: None },
                AgentEvent::Error {
                    message: "quota".into()
                }
            ]
        );

        let mut d = decoder(None);
        let ev = d.feed(br#"{"method":"turn/completed","params":{"turn":{"status":"interrupted","error":{"message":"stopped","codexErrorInfo":"usageLimitExceeded"}}}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::Error {
                message: "stopped".into()
            }]
        );
    }

    #[test]
    fn server_requests_are_declined_or_refused() {
        let mut d = decoder(None);
        d.feed(br#"{"id":"a1","method":"item/commandExecution/requestApproval","params":{"command":"rm -rf /"}}"#);
        d.feed(br#"{"id":7,"method":"item/tool/requestUserInput","params":{}}"#);
        let w = writes(&mut d);
        assert_eq!(w[0]["id"], "a1");
        assert_eq!(w[0]["result"]["decision"], "decline");
        assert_eq!(w[1]["id"], 7);
        assert_eq!(w[1]["error"]["code"], -32601);
    }

    #[test]
    fn interactive_approvals_wait_for_the_user() {
        let spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Edit);
        let mut d = AppServerDecoder::new(&spec, "p", None, true);
        d.feed(br#"{"id":1,"result":{}}"#);
        let w = writes(&mut d);
        assert_eq!(w[1]["params"]["approvalPolicy"], "on-request");
        d.feed(br#"{"id":3,"result":{"thread":{"id":"t1"}}}"#);
        d.take_writes();

        let ev = d.feed(br#"{"id":0,"method":"item/commandExecution/requestApproval","params":{"threadId":"t1","turnId":"u","itemId":"i","command":"npm test","cwd":"/w","reason":"needs network"}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::ApprovalRequest {
                approval_id: "0".into(),
                kind: ApprovalKind::Command,
                command: Some("npm test".into()),
                cwd: Some("/w".into()),
                reason: Some("needs network".into()),
            }]
        );
        assert!(
            d.take_writes().is_empty(),
            "nothing is sent before the user answers"
        );
        assert!(d.waiting_for_user());

        assert!(!d.answer(&ApprovalAnswer {
            approval_id: "9".into(),
            decision: ApprovalDecision::Accept
        }));
        assert!(d.answer(&ApprovalAnswer {
            approval_id: "0".into(),
            decision: ApprovalDecision::AcceptForSession
        }));
        assert!(!d.waiting_for_user());
        let w = writes(&mut d);
        assert_eq!(w[0]["id"], 0);
        assert_eq!(w[0]["result"]["decision"], "acceptForSession");
        let ev = d.feed(
            br#"{"method":"serverRequest/resolved","params":{"threadId":"t1","requestId":0}}"#,
        );
        assert_eq!(
            ev,
            vec![AgentEvent::ApprovalResolved {
                approval_id: "0".into(),
                decision: Some(ApprovalDecision::AcceptForSession)
            }]
        );

        // A request still open when the turn ends is withdrawn.
        d.feed(br#"{"id":"x","method":"item/fileChange/requestApproval","params":{"grantRoot":"/etc"}}"#);
        let ev = d.feed(br#"{"method":"turn/completed","params":{"turn":{"status":"completed"}}}"#);
        assert_eq!(
            ev[0],
            AgentEvent::ApprovalResolved {
                approval_id: "x".into(),
                decision: None
            }
        );
        assert!(!d.waiting_for_user());
    }

    #[test]
    fn a_message_can_be_added_to_the_running_turn() {
        let mut d = decoder(None);
        assert!(!d.steer("too early"));
        d.feed(br#"{"id":1,"result":{}}"#);
        d.feed(br#"{"id":3,"result":{"thread":{"id":"t1"}}}"#);
        d.feed(br#"{"id":4,"result":{"turn":{"id":"u1","status":"inProgress"}}}"#);
        d.take_writes();
        assert!(d.steer("pakai tabel yang sudah ada"));
        let w = writes(&mut d);
        assert_eq!(w[0]["method"], "turn/steer");
        assert_eq!(w[0]["id"], 100);
        assert_eq!(w[0]["params"]["expectedTurnId"], "u1");
        assert_eq!(
            w[0]["params"]["input"][0]["text"],
            "pakai tabel yang sudah ada"
        );
        let ev = d.feed(br#"{"id":100,"result":{"turnId":"u1"}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::Steered {
                text: "pakai tabel yang sudah ada".into(),
                accepted: true,
                message: None
            }]
        );
        assert!(d.steer("lagi"));
        let ev = d.feed(br#"{"id":101,"error":{"code":-32600,"message":"no active turn"}}"#);
        assert!(
            matches!(&ev[0], AgentEvent::Steered { accepted: false, message: Some(m), .. } if m == "no active turn")
        );
        // The run goes on: a refused steer is not a failure.
        assert!(!d.input_done());
        d.feed(br#"{"method":"turn/completed","params":{"turn":{"status":"completed"}}}"#);
        assert!(!d.steer("after the end"));
    }

    #[test]
    fn older_approval_requests_are_denied_in_their_own_shape() {
        let mut d = decoder(None);
        d.feed(br#"{"id":5,"method":"execCommandApproval","params":{}}"#);
        let w = writes(&mut d);
        assert!(w[0]["result"]["decision"]["denied"].is_object());
    }

    #[test]
    fn a_session_is_resumed_in_the_folder_of_the_task() {
        let mut spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Edit);
        spec.cwd = "/copy".into();
        spec.agent = Some("writer".into());
        spec.resume = Some("t1".into());
        let mut d = AppServerDecoder::new(&spec, "p", None, false);
        d.feed(br#"{"id":1,"result":{}}"#);
        let w = writes(&mut d);
        assert_eq!(w[1]["method"], "thread/resume");
        assert_eq!(w[1]["id"], 3);
        assert_eq!(
            w[1]["params"],
            json!({
                "threadId": "t1",
                "cwd": "/copy",
                "sandbox": "workspace-write",
                "approvalPolicy": "never",
                "excludeTurns": true,
            })
        );
        d.feed(br#"{"id":3,"result":{"thread":{"id":"t1"}}}"#);
        let w = writes(&mut d);
        assert_eq!(w[0]["method"], "turn/start");
        assert_eq!(w[0]["params"]["threadId"], "t1");

        // The old total is repeated with the old turn, before and after our turn has an id.
        let old = br#"{"method":"thread/tokenUsage/updated","params":{"turnId":"u0","tokenUsage":{"total":{"inputTokens":900},"last":{"inputTokens":400}}}}"#;
        assert!(matches!(&d.feed(old)[0], AgentEvent::Other { .. }));
        d.feed(br#"{"id":4,"result":{"turn":{"id":"u1"}}}"#);
        assert!(matches!(&d.feed(old)[0], AgentEvent::Other { .. }));
        let ev = d.feed(br#"{"method":"thread/tokenUsage/updated","params":{"turnId":"u1","tokenUsage":{"total":{"inputTokens":910},"last":{"inputTokens":10}}}}"#);
        assert!(
            matches!(&ev[0], AgentEvent::Usage { usage, cumulative: false } if usage.input_tokens == Some(10)),
            "{ev:?}"
        );

        let mut d = AppServerDecoder::new(&spec, "p", None, false);
        d.feed(br#"{"id":1,"result":{}}"#);
        let ev = d.feed(br#"{"id":3,"error":{"code":-32600,"message":"no rollout"}}"#);
        assert!(
            matches!(&ev[0], AgentEvent::Error { message } if message.contains("thread/resume"))
        );
    }

    #[test]
    fn only_the_thread_of_an_agent_is_kept() {
        let mut spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Review);
        for (agent, ephemeral) in [(None, true), (Some("writer"), false)] {
            spec.agent = agent.map(String::from);
            let mut d = AppServerDecoder::new(&spec, "p", None, false);
            d.feed(br#"{"id":1,"result":{}}"#);
            let w = writes(&mut d);
            assert_eq!(w[1]["method"], "thread/start");
            assert_eq!(w[1]["params"]["ephemeral"], ephemeral);
        }
    }

    #[test]
    fn write_kinds_get_the_workspace_write_sandbox() {
        let spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Edit);
        let mut d = AppServerDecoder::new(&spec, "p", None, false);
        d.feed(br#"{"id":1,"result":{}}"#);
        let w = writes(&mut d);
        assert_eq!(w[1]["params"]["sandbox"], "workspace-write");
    }
}
