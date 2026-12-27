//! Antigravity CLI adapter (experimental).
//!
//! `agy --input-format stream-json --output-format stream-json` reads one user event per
//! stdin line and writes NDJSON events (`init`, `step_update`, `result`), as described in
//! the Antigravity CLI headless docs (read 2026-12-21). Those docs describe only the CLI's
//! own cached login, not an API key, so a worker always runs in subscription mode, which
//! the ToS table allows as opt-in with one task at a time. Mandor passes no key and never
//! reads the cached login.
//!
//! There is no documented read-only flag. Headless mode refuses actions that need approval
//! unless the user's own settings allow them, `--sandbox` limits the terminal, and Mandor
//! never passes `--dangerously-skip-permissions`. Stdin is closed after the one prompt,
//! and exit 0 without a `result` event counts as empty output (issue #76).

use mandor_core::{
    AgentEvent, AuthMode, CliId, ErrorKind, MandorError, TaskSpec, ToolOutput, Usage,
};
use serde_json::{Value, json};

use crate::env::build_env;
use crate::provider::refuse_custom;
use crate::{Adapter, BuildCtx, Decoder, SpawnSpec, parse_line, str_field, u64_field};

#[derive(Debug, Clone, Copy, Default)]
pub struct AgyAdapter;

impl Adapter for AgyAdapter {
    fn id(&self) -> CliId {
        CliId::Agy
    }

    fn program(&self) -> &'static str {
        "agy"
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &[]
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
        refuse_custom(spec, CliId::Agy)?;
        if spec.auth != AuthMode::Subscription {
            return Err(MandorError::new(
                ErrorKind::TosDenied,
                "Antigravity CLI has no documented API key login; it runs only with its own login, which is opt-in (auth subscription)",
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
        let mut args: Vec<String> = [
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--sandbox",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        if let Some(model) = &spec.model {
            args.push("--model".into());
            args.push(model.clone());
        }
        if let Some(effort) = spec.effort {
            args.extend(["--effort".into(), effort.as_str().into()]);
        }
        let mut stdin = json!({ "event": "user", "message": { "content": prompt } }).to_string();
        stdin.push('\n');
        Ok(SpawnSpec {
            program: self.program(),
            args,
            // HOME / USERPROFILE come from the base allowlist so agy finds its own login.
            env: build_env(ctx.host, &[], vec![]),
            stdin: stdin.into_bytes(),
            keep_stdin_open: false,
            files: vec![],
            create_dirs: vec![],
        })
    }

    fn decoder(&self) -> Box<dyn Decoder> {
        Box::new(AgyDecoder::default())
    }
}

/// Decodes `--output-format stream-json`.
#[derive(Debug, Default)]
pub struct AgyDecoder {
    text: String,
    tool_steps: Vec<u64>,
    /// Counts the messages of the answer that are over; it names the one being written.
    message: u32,
}

/// An event's fields may sit under a key named after the event or at the top level.
fn payload<'a>(v: &'a Value, key: &str) -> &'a Value {
    match v.get(key) {
        Some(inner) if inner.is_object() => inner,
        _ => v,
    }
}

impl Decoder for AgyDecoder {
    fn feed(&mut self, line: &[u8]) -> Vec<AgentEvent> {
        let v = match parse_line(line) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let ty = str_field(&v, "event")
            .or_else(|| str_field(&v, "type"))
            .unwrap_or_default();
        match ty.as_str() {
            "init" => {
                let p = payload(&v, "init");
                vec![AgentEvent::Started {
                    session_id: str_field(p, "conversation_id"),
                    model: str_field(p, "model"),
                }]
            }
            "step_update" => self.step(payload(&v, "step_update")),
            "result" => self.result(payload(&v, "result")),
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

impl AgyDecoder {
    fn step(&mut self, p: &Value) -> Vec<AgentEvent> {
        let step_type = str_field(p, "step_type").unwrap_or_default();
        let state = str_field(p, "state").unwrap_or_default();
        let index = u64_field(p, "step_index").unwrap_or(u64::MAX);
        let mut out = Vec::new();
        if let Some(delta) = str_field(p, "text_delta")
            && step_type == "agent_response"
        {
            self.text.push_str(&delta);
            out.push(AgentEvent::Message {
                text: delta,
                part_of: Some(self.message.to_string()),
            });
        }
        if step_type == "agent_response" && state == "DONE" {
            self.message += 1;
        }
        if step_type == "tool" {
            let name = str_field(p, "tool_name")
                .or_else(|| p.get("tool_info").and_then(|t| str_field(t, "name")))
                .unwrap_or_else(|| "tool".into());
            // agy gives a tool call no id of its own; its step number is one per call.
            let call_id = u64_field(p, "step_index").map(|i| i.to_string());
            if !self.tool_steps.contains(&index) {
                self.tool_steps.push(index);
                out.push(AgentEvent::ToolCall {
                    name,
                    detail: None,
                    call_id: call_id.clone(),
                    diff: None,
                });
            }
            if state == "DONE" {
                let failed = p
                    .get("tool_info")
                    .and_then(|t| t.get("error"))
                    .is_some_and(|e| !e.is_null());
                let output = p
                    .get("tool_info")
                    .and_then(|t| t.get("output"))
                    .and_then(Value::as_str)
                    .and_then(ToolOutput::from_raw);
                out.push(AgentEvent::ToolResult {
                    ok: !failed,
                    call_id,
                    output,
                });
            }
        }
        if out.is_empty() {
            out.push(AgentEvent::Other {
                raw_type: format!("step_update/{step_type}"),
            });
        }
        out
    }

    fn result(&mut self, r: &Value) -> Vec<AgentEvent> {
        let mut out = vec![AgentEvent::Started {
            session_id: str_field(r, "conversation_id"),
            model: None,
        }];
        if let Some(u) = r.get("usage") {
            out.push(AgentEvent::Usage {
                usage: Usage {
                    input_tokens: u64_field(u, "input_tokens"),
                    output_tokens: u64_field(u, "output_tokens"),
                    cache_read_tokens: u64_field(u, "cache_read_tokens"),
                    cache_write_tokens: None,
                    reasoning_tokens: u64_field(u, "thinking_tokens"),
                    cost_usd: None,
                    cost_source: Default::default(),
                },
                // Usage in `result` covers the whole session.
                cumulative: true,
            });
        }
        let status = str_field(r, "status").unwrap_or_default();
        let response = str_field(r, "response")
            .filter(|s| !s.trim().is_empty())
            .or_else(|| (!self.text.trim().is_empty()).then(|| self.text.clone()));
        if status == "SUCCESS" {
            if let Some(text) = response {
                out.push(AgentEvent::Final {
                    text,
                    is_error: false,
                });
            }
        } else {
            let message = r
                .get("error")
                .and_then(|e| {
                    e.as_str()
                        .map(str::to_string)
                        .or_else(|| str_field(e, "message"))
                })
                .unwrap_or_else(|| format!("Antigravity reported status {status}"));
            out.push(AgentEvent::Error {
                message: message.clone(),
            });
            out.push(AgentEvent::Final {
                text: response.unwrap_or(message),
                is_error: true,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HostEnv;
    use mandor_core::TaskKind;

    fn spec(auth: AuthMode) -> TaskSpec {
        let mut s = mandor_core::spec::test_spec(CliId::Agy, TaskKind::Review);
        s.auth = auth;
        s
    }

    #[test]
    fn api_key_mode_is_refused() {
        let host = HostEnv::default();
        let err = AgyAdapter
            .build(
                &spec(AuthMode::ApiKey),
                "p",
                &BuildCtx::new(&host, std::path::Path::new(".")),
            )
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::TosDenied);
    }

    #[test]
    fn builds_stream_json_command_without_keys() {
        let host = HostEnv::from_pairs([
            ("HOME", "/home/k"),
            ("GEMINI_API_KEY", "must-not-pass"),
            ("ANTHROPIC_API_KEY", "must-not-pass"),
        ]);
        let sp = AgyAdapter
            .build(
                &spec(AuthMode::Subscription),
                "say \"hi\"\nnow",
                &BuildCtx::new(&host, std::path::Path::new(".")),
            )
            .expect("build");
        assert_eq!(sp.program, "agy");
        assert!(sp.args.contains(&"--sandbox".to_string()));
        assert!(!sp.args.iter().any(|a| a.contains("dangerously")));
        let names: Vec<&str> = sp.env.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"HOME"));
        assert!(!names.iter().any(|n| n.ends_with("_API_KEY")));
        let line = String::from_utf8(sp.stdin).expect("utf8");
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1, "one event line");
        let v: Value = serde_json::from_str(line.trim()).expect("json");
        assert_eq!(v["event"], "user");
        assert_eq!(v["message"]["content"], "say \"hi\"\nnow");
        assert!(!sp.keep_stdin_open);
    }

    #[test]
    fn decodes_success_and_error_results() {
        let mut d = AgyDecoder::default();
        let ok = d.feed(br#"{"event":"result","result":{"conversation_id":"c1","status":"SUCCESS","response":"done","usage":{"input_tokens":10,"output_tokens":2,"thinking_tokens":1,"cache_read_tokens":0,"total_tokens":13}}}"#);
        assert!(ok.iter().any(|e| matches!(
            e,
            AgentEvent::Final {
                is_error: false,
                ..
            }
        )));
        let mut d = AgyDecoder::default();
        let err = d.feed(
            br#"{"event":"result","result":{"status":"ERROR","error":"authentication required"}}"#,
        );
        assert!(err.iter().any(
            |e| matches!(e, AgentEvent::Error { message } if message.contains("authentication"))
        ));
        assert!(
            err.iter()
                .any(|e| matches!(e, AgentEvent::Final { is_error: true, .. }))
        );
    }

    #[test]
    fn the_effort_is_passed_only_when_set() {
        let host = HostEnv::default();
        let ctx = BuildCtx::new(&host, std::path::Path::new("."));
        let mut s = spec(AuthMode::Subscription);
        let without = AgyAdapter.build(&s, "p", &ctx).expect("build");
        assert!(!without.args.iter().any(|a| a == "--effort"));
        s.effort = Some(mandor_core::Effort::Low);
        let with = AgyAdapter.build(&s, "p", &ctx).expect("build");
        assert!(with.args.windows(2).any(|w| w == ["--effort", "low"]));
    }
}
