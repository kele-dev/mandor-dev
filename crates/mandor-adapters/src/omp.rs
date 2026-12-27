//! omp adapter (experimental), one process per task in RPC mode.
//!
//! `omp --mode rpc` reads NDJSON commands on stdin and writes response and event frames on
//! stdout (docs/rpc.md in the oh-my-pi repository, commit db511cf, read 2026-12-21).
//! Mandor sends one `prompt` command and keeps stdin open until the matching
//! `prompt_result` arrives, because omp ends the session when stdin closes. Then stdin is
//! closed and omp exits.
//!
//! omp always runs with an API key (ToS table). Its saved logins live in agent.db in its
//! agent folder, so `PI_CODING_AGENT_DIR` and the XDG folders point to empty Mandor-owned
//! folders, and `ANTHROPIC_OAUTH_TOKEN` and the auth-broker variables are never passed.
//! Read-only tasks get only the `read`, `grep` and `glob` tools (`--no-tools` also keeps
//! out MCP servers, extensions and hooks). omp 19 uses the name `find` for another tool,
//! and refuses to start when it is asked for and not available.

use mandor_core::event::CostSource;
use mandor_core::{
    AgentEvent, AuthMode, CliId, ErrorKind, MandorError, Provider, ProviderApi, TaskSpec, Usage,
};
use serde_json::{Value, json};

use crate::env::build_env;
use crate::provider::{CUSTOM_KEY_VAR, KeyTable, check_custom, custom_key, key_for, no_proxy};
use crate::{Adapter, BuildCtx, Decoder, SpawnSpec, parse_line, str_field, u64_field};

/// Id of the one prompt command Mandor sends.
pub const PROMPT_ID: &str = "mandor-1";

const KEYS: KeyTable = &[
    ("anthropic", "ANTHROPIC_API_KEY"),
    ("openai", "OPENAI_API_KEY"),
    ("google", "GEMINI_API_KEY"),
    ("openrouter", "OPENROUTER_API_KEY"),
];

const KEY_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GEMINI_API_KEY",
    "OPENROUTER_API_KEY",
];

/// What omp calls each API format.
fn api_name(api: ProviderApi) -> &'static str {
    match api {
        ProviderApi::Anthropic => "anthropic-messages",
        ProviderApi::OpenaiResponses => "openai-responses",
        ProviderApi::OpenaiChat => "openai-completions",
    }
}

/// `models.yml` for one custom provider (JSON text is valid YAML). `apiKey` names the
/// variable; the key itself is never written.
fn models_file(provider: &Provider, model: &str) -> Vec<u8> {
    json!({ "providers": { "mandor": {
        "baseUrl": provider.base_url,
        "apiKey": CUSTOM_KEY_VAR,
        "api": api_name(provider.api),
        "models": [{ "id": model }],
    } } })
    .to_string()
    .into_bytes()
}

/// FNV-1a, 64 bits: stable across versions, unlike the hasher of the standard library.
fn fnv1a(parts: &[&str]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        // The 0 keeps "ab" + "c" apart from "a" + "bc".
        for byte in part.bytes().chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OmpAdapter;

impl Adapter for OmpAdapter {
    fn id(&self) -> CliId {
        CliId::Omp
    }

    fn program(&self) -> &'static str {
        "omp"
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
        if spec.auth != AuthMode::ApiKey {
            return Err(MandorError::new(
                ErrorKind::TosDenied,
                "omp: a worker started by Mandor only runs with an API key",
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
        let isolated = ctx.data_dir.join("isolated");
        let mut extra = Vec::new();
        let (root, var, key, model) = match &spec.provider {
            Some(provider) => {
                let model = check_custom(spec, provider, CliId::Omp)?;
                let key = custom_key(provider, ctx.host)?;
                extra = no_proxy(provider, ctx.host);
                // One folder per address and model, so tasks at the same time never
                // share a file that differs.
                let hash = fnv1a(&[api_name(provider.api), &provider.base_url, model]);
                let root = isolated
                    .join("omp-provider")
                    .join(format!("{}-{hash:016x}", provider.id));
                (
                    root,
                    CUSTOM_KEY_VAR.to_string(),
                    key,
                    format!("mandor/{model}"),
                )
            }
            None => {
                let model = spec.model.as_deref();
                let (var, key) = key_for(CliId::Omp, model, KEYS, ctx.host)?;
                let model = model.unwrap_or_default().to_string();
                (isolated.join("omp"), var, key, model)
            }
        };
        let dirs = ["agent", "config", "data", "state", "cache"].map(|d| root.join(d));
        let path = |i: usize| dirs[i].to_string_lossy().into_owned();
        let files = match (&spec.provider, &spec.model) {
            (Some(p), Some(m)) => vec![(dirs[0].join("models.yml"), models_file(p, m))],
            _ => vec![],
        };
        let mut set = vec![
            (var, key),
            ("PI_CODING_AGENT_DIR".into(), path(0)),
            ("XDG_CONFIG_HOME".into(), path(1)),
            ("XDG_DATA_HOME".into(), path(2)),
            ("XDG_STATE_HOME".into(), path(3)),
            ("XDG_CACHE_HOME".into(), path(4)),
        ];
        set.extend(extra);
        let mut args: Vec<String> = [
            "--mode",
            "rpc",
            "--no-session",
            "--no-ui",
            "--no-tools",
            "--tools",
            "read,grep,glob",
            "--approval-mode",
            "always-ask",
            "--model",
            &model,
        ]
        .into_iter()
        .map(String::from)
        .collect();
        if let Some(effort) = spec.effort {
            args.extend(["--thinking".into(), effort.as_str().into()]);
        }
        let mut stdin = json!({ "id": PROMPT_ID, "type": "prompt", "message": prompt }).to_string();
        stdin.push('\n');
        Ok(SpawnSpec {
            program: self.program(),
            args,
            env: build_env(ctx.host, &[], set),
            stdin: stdin.into_bytes(),
            keep_stdin_open: true,
            files,
            create_dirs: dirs.to_vec(),
        })
    }

    fn decoder(&self) -> Box<dyn Decoder> {
        Box::new(OmpDecoder::default())
    }
}

/// Decodes omp RPC frames.
#[derive(Debug, Default)]
pub struct OmpDecoder {
    last_text: Option<String>,
    done: bool,
}

impl Decoder for OmpDecoder {
    fn feed(&mut self, line: &[u8]) -> Vec<AgentEvent> {
        let v = match parse_line(line) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let ty = str_field(&v, "type").unwrap_or_default();
        match ty.as_str() {
            "response" => {
                if v.get("success").and_then(Value::as_bool) == Some(false) {
                    vec![AgentEvent::Error {
                        message: str_field(&v, "error")
                            .unwrap_or_else(|| "omp refused a command".into()),
                    }]
                } else {
                    vec![other("response")]
                }
            }
            "message_end" => self.message_end(v.get("message").unwrap_or(&Value::Null)),
            "tool_execution_start" => vec![AgentEvent::ToolCall {
                name: str_field(&v, "toolName").unwrap_or_else(|| "tool".into()),
                detail: None,
                call_id: str_field(&v, "toolCallId"),
                diff: None,
            }],
            "tool_execution_end" => vec![AgentEvent::ToolResult {
                ok: !v.get("isError").and_then(Value::as_bool).unwrap_or(false),
                call_id: str_field(&v, "toolCallId"),
                output: None,
            }],
            "prompt_result" if str_field(&v, "id").as_deref() == Some(PROMPT_ID) => {
                self.done = true;
                let status = str_field(&v, "status").unwrap_or_default();
                if status == "completed" {
                    match self.last_text.clone() {
                        Some(text) => vec![AgentEvent::Final {
                            text,
                            is_error: false,
                        }],
                        None => vec![other("prompt_result")],
                    }
                } else {
                    let message = v
                        .get("error")
                        .and_then(|e| str_field(e, "message"))
                        .unwrap_or_else(|| format!("omp ended the prompt with status {status}"));
                    vec![
                        AgentEvent::Error {
                            message: message.clone(),
                        },
                        AgentEvent::Final {
                            text: self.last_text.clone().unwrap_or(message),
                            is_error: true,
                        },
                    ]
                }
            }
            other_type => vec![other(if other_type.is_empty() {
                "unknown"
            } else {
                other_type
            })],
        }
    }

    fn input_done(&self) -> bool {
        self.done
    }
}

impl OmpDecoder {
    fn message_end(&mut self, m: &Value) -> Vec<AgentEvent> {
        if str_field(m, "role").as_deref() != Some("assistant") {
            return vec![other("message_end")];
        }
        let mut out = Vec::new();
        if let Some(model) = str_field(m, "model") {
            out.push(AgentEvent::Started {
                session_id: None,
                model: Some(model),
            });
        }
        let text: String = m
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|b| str_field(b, "type").as_deref() == Some("text"))
            .filter_map(|b| str_field(b, "text"))
            .collect::<Vec<_>>()
            .join("");
        if !text.trim().is_empty() {
            self.last_text = Some(text.clone());
            out.push(AgentEvent::Message {
                part_of: None,
                text,
            });
        }
        if let Some(u) = m.get("usage") {
            let cost = u.get("cost").and_then(|c| {
                c.get("total")
                    .and_then(Value::as_f64)
                    .or_else(|| c.as_f64())
            });
            out.push(AgentEvent::Usage {
                usage: Usage {
                    input_tokens: u64_field(u, "input"),
                    output_tokens: u64_field(u, "output"),
                    cache_read_tokens: u64_field(u, "cacheRead"),
                    cache_write_tokens: u64_field(u, "cacheWrite"),
                    reasoning_tokens: None,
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
        if str_field(m, "stopReason").as_deref() == Some("error") {
            out.push(AgentEvent::Error {
                message: str_field(m, "errorMessage").unwrap_or_else(|| "model call failed".into()),
            });
        }
        out
    }
}

fn other(raw: &str) -> AgentEvent {
    AgentEvent::Other {
        raw_type: raw.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HostEnv;
    use mandor_core::TaskKind;

    fn spec() -> TaskSpec {
        let mut s = mandor_core::spec::test_spec(CliId::Omp, TaskKind::Review);
        s.model = Some("openai/gpt-x".into());
        s
    }

    #[test]
    fn builds_a_read_only_rpc_command() {
        let host = HostEnv::from_pairs([
            ("OPENAI_API_KEY", "sk-openai"),
            ("ANTHROPIC_OAUTH_TOKEN", "never"),
            ("ANTHROPIC_API_KEY", "not-for-this-model"),
        ]);
        let sp = OmpAdapter
            .build(
                &spec(),
                "line one\nline two",
                &BuildCtx::new(&host, std::path::Path::new("/data")),
            )
            .expect("build");
        assert!(sp.keep_stdin_open);
        assert!(
            sp.args
                .windows(2)
                .any(|w| w == ["--tools", "read,grep,glob"])
        );
        assert!(sp.args.contains(&"--no-tools".to_string()));
        let get = |k: &str| sp.env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("OPENAI_API_KEY"), Some("sk-openai"));
        assert_eq!(get("ANTHROPIC_API_KEY"), None);
        assert_eq!(get("ANTHROPIC_OAUTH_TOKEN"), None);
        assert!(get("PI_CODING_AGENT_DIR").is_some_and(|v| v.starts_with("/data")));
        let line = String::from_utf8(sp.stdin).expect("utf8");
        assert_eq!(line.matches('\n').count(), 1);
        let v: Value = serde_json::from_str(line.trim()).expect("json");
        assert_eq!(v["type"], "prompt");
        assert_eq!(v["id"], PROMPT_ID);
        assert_eq!(v["message"], "line one\nline two");
    }

    #[test]
    fn prompt_result_ends_the_input() {
        let mut d = OmpDecoder::default();
        assert!(!d.input_done());
        d.feed(br#"{"type":"message_end","message":{"role":"assistant","model":"gpt-x","content":[{"type":"text","text":"All good"}],"usage":{"input":7,"output":3,"cacheRead":0,"cacheWrite":0,"totalTokens":10,"cost":{"total":0.002}}}}"#);
        // A prompt_result for another id is not ours.
        d.feed(br#"{"type":"prompt_result","id":"other","status":"completed"}"#);
        assert!(!d.input_done());
        let ev = d.feed(br#"{"type":"prompt_result","id":"mandor-1","agentInvoked":true,"status":"completed","sessionSettled":true}"#);
        assert!(d.input_done());
        assert!(ev.iter().any(
            |e| matches!(e, AgentEvent::Final { text, is_error: false } if text == "All good")
        ));
    }

    #[test]
    fn error_status_is_an_error() {
        let mut d = OmpDecoder::default();
        let ev = d.feed(br#"{"type":"prompt_result","id":"mandor-1","status":"error","error":{"message":"401 invalid key","retryable":false}}"#);
        assert!(
            ev.iter()
                .any(|e| matches!(e, AgentEvent::Error { message } if message.contains("401")))
        );
        assert!(
            ev.iter()
                .any(|e| matches!(e, AgentEvent::Final { is_error: true, .. }))
        );
    }

    #[test]
    fn the_effort_is_the_thinking_level() {
        let host = HostEnv::from_pairs([("OPENAI_API_KEY", "k")]);
        let ctx = BuildCtx::new(&host, std::path::Path::new("/data"));
        let mut s = spec();
        let without = OmpAdapter.build(&s, "p", &ctx).expect("build");
        assert!(!without.args.iter().any(|a| a == "--thinking"));
        s.effort = Some(mandor_core::Effort::Max);
        let with = OmpAdapter.build(&s, "p", &ctx).expect("build");
        assert!(with.args.windows(2).any(|w| w == ["--thinking", "max"]));
    }
}
