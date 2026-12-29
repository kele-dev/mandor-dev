//! OpenCode adapter (experimental).
//!
//! `opencode run --format json` writes one JSON event per line and, with no message
//! argument, reads the whole message from piped stdin. Neither the event schema nor the
//! stdin behaviour is in the OpenCode docs; both come from the `opencode run` source
//! (version 2.6.6, commit fc2a107, read 2026-12-21), which is why this adapter is
//! experimental. The limit error types come from recordings of version 2.6.7 against a local
//! server and from its source (`to-session-error.ts`).
//!
//! OpenCode always runs with an API key (ToS table). Mandor makes sure it cannot find a
//! saved login: `OPENCODE_DB=:memory:` (no stored credentials, and the old auth.json is not
//! imported), XDG folders and `OPENCODE_CONFIG_DIR` point to empty Mandor-owned folders (no
//! user config or login plugins), project config is off, and free hosted models are off.
//! Read-only tasks use the built-in `plan` agent, which denies edits, and `--auto` is never
//! passed, so other permission requests are refused.

use mandor_core::event::CostSource;
use mandor_core::{
    AgentEvent, AuthMode, CliId, ErrorKind, MandorError, TaskSpec, ToolOutput, Usage,
};
use serde_json::Value;

use crate::env::build_env;
use crate::provider::{KeyTable, key_for, refuse_custom};
use crate::{Adapter, BuildCtx, Decoder, SpawnSpec, parse_line, short, str_field, u64_field};

const KEYS: KeyTable = &[
    ("anthropic", "ANTHROPIC_API_KEY"),
    ("openai", "OPENAI_API_KEY"),
    ("google", "GOOGLE_GENERATIVE_AI_API_KEY"),
    ("openrouter", "OPENROUTER_API_KEY"),
];

const KEY_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GOOGLE_GENERATIVE_AI_API_KEY",
    "OPENROUTER_API_KEY",
];

#[derive(Debug, Clone, Copy, Default)]
pub struct OpencodeAdapter;

impl Adapter for OpencodeAdapter {
    fn id(&self) -> CliId {
        CliId::Opencode
    }

    fn program(&self) -> &'static str {
        "opencode"
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        KEY_VARS
    }

    fn experimental(&self) -> bool {
        true
    }

    fn build(
        &self,
        spec: &TaskSpec,
        prompt: &str,
        ctx: &BuildCtx<'_>,
    ) -> Result<SpawnSpec, MandorError> {
        refuse_custom(spec, CliId::Opencode)?;
        if spec.auth != AuthMode::ApiKey {
            return Err(MandorError::new(
                ErrorKind::TosDenied,
                "OpenCode: a worker started by Mandor only runs with an API key",
            ));
        }
        if !spec.kind.is_read_only() {
            return Err(MandorError::new(
                ErrorKind::Usage,
                format!(
                    "task kind {} needs Claude Code or Codex; this adapter runs read-only tasks only",
                    spec.kind
                ),
            ));
        }
        if spec.effort.is_some() {
            return Err(MandorError::new(
                ErrorKind::Usage,
                "OpenCode names its efforts per model, so Mandor cannot set one",
            ));
        }
        let model = spec.model.as_deref();
        let (var, key) = key_for(CliId::Opencode, model, KEYS, ctx.host)?;

        let root = ctx.data_dir.join("isolated").join("opencode");
        let dirs = ["config", "data", "state", "cache", "opencode-config"].map(|d| root.join(d));
        let path = |i: usize| dirs[i].to_string_lossy().into_owned();
        let set = vec![
            (var, key),
            ("OPENCODE_DB".into(), ":memory:".into()),
            ("XDG_CONFIG_HOME".into(), path(0)),
            ("XDG_DATA_HOME".into(), path(1)),
            ("XDG_STATE_HOME".into(), path(2)),
            ("XDG_CACHE_HOME".into(), path(3)),
            ("OPENCODE_CONFIG_DIR".into(), path(4)),
            ("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into()),
            ("OPENCODE_DISABLE_CLAUDE_CODE".into(), "1".into()),
            ("OPENCODE_DISABLE_FREE_MODELS".into(), "1".into()),
            ("OPENCODE_DISABLE_AUTOUPDATE".into(), "1".into()),
        ];
        let mut args = vec!["run".to_string()];
        args.extend(
            spec.images
                .iter()
                .flat_map(|path| ["--file".to_string(), path.clone()]),
        );
        args.extend(
            [
                "--format",
                "json",
                "--agent",
                "plan",
                "--model",
                model.unwrap_or_default(),
            ]
            .map(String::from),
        );
        Ok(SpawnSpec {
            program: self.program(),
            args,
            env: build_env(ctx.host, &[], set),
            stdin: prompt.as_bytes().to_vec(),
            keep_stdin_open: false,
            files: vec![],
            create_dirs: dirs.to_vec(),
        })
    }

    fn decoder(&self) -> Box<dyn Decoder> {
        Box::new(OpencodeDecoder::default())
    }
}

/// Error types that mean the account or key reached a quota or rate limit.
const LIMIT_TYPES: &[&str] = &[
    "provider.rate-limit",
    "provider.quota",
    "provider.free-limit",
    "provider.go-limit",
    "provider.budget-limit",
    "provider.model-budget-limit",
    "provider.chatgpt-limit",
    "provider.chatgpt-workspace-limit",
];

fn is_limit(error: &Value) -> bool {
    str_field(error, "type").is_some_and(|t| LIMIT_TYPES.contains(&t.as_str()))
}

/// The events of an `error` (or a limit `retry`): a limit first, then the message.
fn error_events(v: &Value, resets_unix: Option<i64>) -> Vec<AgentEvent> {
    let error = v.get("error");
    let mut out = Vec::new();
    if error.is_some_and(is_limit) {
        out.push(AgentEvent::LimitReached { resets_unix });
    }
    out.push(AgentEvent::Error {
        message: error
            .and_then(|e| {
                str_field(e, "message")
                    .or_else(|| e.get("data").and_then(|d| str_field(d, "message")))
            })
            .unwrap_or_else(|| "OpenCode reported an error".into()),
    });
    out
}

/// When a limit `retry` says the limit ends, in seconds since 1970.
fn retry_reset(v: &Value) -> Option<i64> {
    let after = v.get("error").and_then(|e| e.get("retryAfterMs"));
    let from_delay = v
        .get("timestamp")
        .and_then(Value::as_i64)
        .zip(after.and_then(Value::as_i64))
        .and_then(|(at, after)| at.checked_add(after));
    from_delay
        .or_else(|| v.get("nextRetryAt").and_then(Value::as_i64))
        .map(|ms| ms / 1000)
}

/// Decodes `opencode run --format json`: `{type, timestamp, sessionID, part | error}`.
#[derive(Debug, Default)]
pub struct OpencodeDecoder {
    /// Text of the message being written, and its id. Text events carry deltas.
    message_id: Option<String>,
    text: String,
}

impl Decoder for OpencodeDecoder {
    fn feed(&mut self, line: &[u8]) -> Vec<AgentEvent> {
        let v = match parse_line(line) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let ty = str_field(&v, "type").unwrap_or_default();
        let part = v.get("part").unwrap_or(&Value::Null);
        match ty.as_str() {
            "step_start" => vec![AgentEvent::Started {
                session_id: str_field(&v, "sessionID"),
                model: None,
            }],
            "text" => {
                let delta = str_field(part, "text").unwrap_or_default();
                let id = str_field(part, "messageID");
                if id != self.message_id {
                    self.message_id = id;
                    self.text.clear();
                }
                self.text.push_str(&delta);
                vec![AgentEvent::Message {
                    text: delta,
                    part_of: self.message_id.clone(),
                }]
            }
            "reasoning" => vec![AgentEvent::Reasoning {
                text: str_field(part, "text").unwrap_or_default(),
            }],
            "tool_use" => {
                let state = part.get("state").unwrap_or(&Value::Null);
                // A shell call reads best as its command.
                let detail = state.get("input").filter(|i| !i.is_null()).map(|i| {
                    match i.get("command").and_then(Value::as_str) {
                        Some(command) => short(command),
                        None => short(&i.to_string()),
                    }
                });
                vec![
                    AgentEvent::ToolCall {
                        name: str_field(part, "tool").unwrap_or_else(|| "tool".into()),
                        detail,
                        call_id: str_field(part, "id"),
                        diff: None,
                    },
                    AgentEvent::ToolResult {
                        ok: str_field(state, "status").as_deref() != Some("error"),
                        call_id: str_field(part, "id"),
                        output: state
                            .get("output")
                            .and_then(Value::as_str)
                            .and_then(ToolOutput::from_raw),
                    },
                ]
            }
            "step_finish" => {
                let mut out = Vec::new();
                let tokens = part.get("tokens");
                let cache = tokens.and_then(|t| t.get("cache"));
                let cost = part.get("cost").and_then(Value::as_f64);
                if tokens.is_some() || cost.is_some() {
                    out.push(AgentEvent::Usage {
                        usage: Usage {
                            input_tokens: tokens.and_then(|t| u64_field(t, "input")),
                            output_tokens: tokens.and_then(|t| u64_field(t, "output")),
                            cache_read_tokens: cache.and_then(|c| u64_field(c, "read")),
                            cache_write_tokens: cache.and_then(|c| u64_field(c, "write")),
                            reasoning_tokens: tokens.and_then(|t| u64_field(t, "reasoning")),
                            cost_usd: cost,
                            cost_source: if cost.is_some() {
                                CostSource::Reported
                            } else {
                                CostSource::Unknown
                            },
                        },
                        cumulative: false,
                    });
                }
                // The last step's text is the answer. A step that ends in tool calls is not the
                // end: calling its text final would make a running worker look finished.
                if str_field(part, "reason").as_deref() != Some("tool-calls")
                    && !self.text.trim().is_empty()
                {
                    out.push(AgentEvent::Final {
                        text: self.text.clone(),
                        is_error: false,
                    });
                }
                if out.is_empty() {
                    out.push(AgentEvent::Other {
                        raw_type: "step_finish".into(),
                    });
                }
                out
            }
            "error" => error_events(&v, None),
            // OpenCode waits in silence for the time the provider asks, up to 15 minutes, so
            // Mandor's idle limit can stop it while it waits.
            "retry" if v.get("error").is_some_and(is_limit) => error_events(&v, retry_reset(&v)),
            other => vec![AgentEvent::Other {
                raw_type: if other.is_empty() {
                    "unknown".into()
                } else {
                    other.into()
                },
            }],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HostEnv;
    use mandor_core::TaskKind;

    fn spec(model: Option<&str>) -> TaskSpec {
        let mut s = mandor_core::spec::test_spec(CliId::Opencode, TaskKind::Review);
        s.model = model.map(String::from);
        s
    }

    #[test]
    fn builds_an_isolated_api_key_command() {
        let host = HostEnv::from_pairs([
            ("PATH", "/bin"),
            ("HOME", "/home/k"),
            ("XDG_DATA_HOME", "/home/k/.local/share"),
            ("ANTHROPIC_API_KEY", "sk-ant"),
            ("OPENAI_API_KEY", "sk-openai"),
            ("CLAUDE_CODE_OAUTH_TOKEN", "never"),
        ]);
        let data = std::path::Path::new("/data");
        let sp = OpencodeAdapter
            .build(
                &spec(Some("anthropic/claude-sonnet")),
                "prompt",
                &BuildCtx::new(&host, data),
            )
            .expect("build");
        assert_eq!(
            sp.args,
            [
                "run",
                "--format",
                "json",
                "--agent",
                "plan",
                "--model",
                "anthropic/claude-sonnet"
            ]
        );
        assert!(!sp.args.iter().any(|a| a == "--auto" || a == "prompt"));
        let get = |k: &str| sp.env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("ANTHROPIC_API_KEY"), Some("sk-ant"));
        assert_eq!(get("OPENAI_API_KEY"), None, "only the model's provider key");
        assert_eq!(get("CLAUDE_CODE_OAUTH_TOKEN"), None);
        assert_eq!(get("OPENCODE_DB"), Some(":memory:"));
        assert!(get("XDG_DATA_HOME").is_some_and(|v| v.starts_with("/data")));
        assert_eq!(get("OPENCODE_DISABLE_PROJECT_CONFIG"), Some("1"));
        assert_eq!(sp.stdin, b"prompt");
        assert_eq!(sp.create_dirs.len(), 5);
    }

    #[test]
    fn a_shell_call_is_named_by_its_command() {
        let mut d = OpencodeDecoder::default();
        let mut detail = |input: &str| {
            let line = format!(r#"{{"type":"tool_use","part":{{"state":{{"input":{input}}}}}}}"#);
            match d.feed(line.as_bytes()).remove(0) {
                AgentEvent::ToolCall { detail, .. } => detail,
                other => panic!("{other:?}"),
            }
        };
        let command = detail(r#"{"command":"npm test","description":"run"}"#);
        assert_eq!(command.as_deref(), Some("npm test"));
        let other = detail(r#"{"command":["a"]}"#);
        assert_eq!(other.as_deref(), Some(r#"{"command":["a"]}"#));
    }

    #[test]
    fn needs_a_provider_model() {
        let host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "k")]);
        let ctx = BuildCtx::new(&host, std::path::Path::new("."));
        assert_eq!(
            OpencodeAdapter
                .build(&spec(None), "p", &ctx)
                .unwrap_err()
                .kind,
            ErrorKind::Usage
        );
        assert_eq!(
            OpencodeAdapter
                .build(&spec(Some("openai/gpt")), "p", &ctx)
                .unwrap_err()
                .kind,
            ErrorKind::AuthMissing
        );
    }

    #[test]
    fn a_step_that_calls_tools_is_not_the_final_answer() {
        let mut d = OpencodeDecoder::default();
        d.feed(br#"{"type":"text","part":{"messageID":"m1","text":"Let me look."}}"#);
        let step = d.feed(
            br#"{"type":"step_finish","part":{"reason":"tool-calls","cost":0.01,"tokens":{"input":5,"output":2}}}"#,
        );
        assert!(
            matches!(step.as_slice(), [AgentEvent::Usage { .. }]),
            "{step:?}"
        );
        d.feed(br#"{"type":"text","part":{"messageID":"m2","text":"Found it."}}"#);
        let last = d.feed(
            br#"{"type":"step_finish","part":{"reason":"stop","cost":0.01,"tokens":{"input":5,"output":2}}}"#,
        );
        assert!(
            last.iter().any(
                |e| matches!(e, AgentEvent::Final { text, is_error: false } if text == "Found it.")
            ),
            "{last:?}"
        );
    }

    #[test]
    fn text_deltas_become_the_final_answer() {
        let mut d = OpencodeDecoder::default();
        let mut events = Vec::new();
        for line in [
            r#"{"type":"step_start","sessionID":"ses_1","part":{}}"#,
            r#"{"type":"text","sessionID":"ses_1","part":{"messageID":"m1","text":"Hello "}}"#,
            r#"{"type":"text","sessionID":"ses_1","part":{"messageID":"m1","text":"world"}}"#,
            r#"{"type":"step_finish","sessionID":"ses_1","part":{"reason":"stop","cost":0.01,"tokens":{"input":5,"output":2,"reasoning":0,"cache":{"read":1,"write":0}}}}"#,
        ] {
            events.extend(d.feed(line.as_bytes()));
        }
        assert!(events.iter().any(
            |e| matches!(e, AgentEvent::Final { text, is_error: false } if text == "Hello world")
        ));
        assert!(events.iter().any(|e| matches!(
            e,
            AgentEvent::Usage { usage, .. } if usage.cost_usd == Some(0.01) && usage.input_tokens == Some(5)
        )));
    }

    #[test]
    fn an_effort_is_refused() {
        let host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "k")]);
        let ctx = BuildCtx::new(&host, std::path::Path::new("."));
        let mut s = spec(Some("anthropic/claude-sonnet"));
        s.effort = Some(mandor_core::Effort::High);
        let err = OpencodeAdapter.build(&s, "p", &ctx).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Usage);
    }
}
