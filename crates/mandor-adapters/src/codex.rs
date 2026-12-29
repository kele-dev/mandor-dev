//! Codex CLI adapter.
//!
//! `codex exec --json` reads the prompt from stdin (`-`) and writes JSONL events. In
//! API key mode Mandor passes `CODEX_API_KEY`, which `codex exec` uses for that run
//! instead of the saved login. In subscription mode (opt-in, see the ToS table) Mandor
//! passes no key and Codex uses its own saved login; Mandor never reads it.
//!
//! With `MANDOR_CODEX_APP_SERVER=1` the worker runs through `codex app-server` instead
//! (see [`crate::codex_app`]).

use mandor_core::{
    AgentEvent, AuthMode, CliId, ErrorKind, FileChangeKind, MandorError, TaskSpec, ToolOutput,
    Usage,
};
use serde_json::Value;

use crate::codex_app::{self, AppServerDecoder};
use crate::env::build_env;
use crate::provider::{CUSTOM_KEY_VAR, check_custom, custom_key, no_proxy};
use crate::{
    Adapter, BuildCtx, Decoder, HostEnv, SpawnSpec, parse_line, short, str_field, u64_field,
};

/// The variable `codex exec` reads a per-run API key from.
pub const API_KEY_VAR: &str = "CODEX_API_KEY";
/// Accepted on the host as a fallback for [`API_KEY_VAR`].
pub const OPENAI_KEY_VAR: &str = "OPENAI_API_KEY";

/// `CODEX_HOME` is where Codex keeps its own config and saved login.
const EXTRA_ALLOW: &[&str] = &["CODEX_HOME"];

#[derive(Debug, Clone, Copy, Default)]
pub struct CodexAdapter;

/// The API key for API key mode, from either variable.
fn api_key(host: &HostEnv) -> Result<String, MandorError> {
    host.non_empty(API_KEY_VAR)
        .or_else(|| host.non_empty(OPENAI_KEY_VAR))
        .map(str::to_string)
        .ok_or_else(|| {
            MandorError::new(
                ErrorKind::AuthMissing,
                format!(
                    "Codex worker in api_key mode needs {API_KEY_VAR} or {OPENAI_KEY_VAR}; \
                     subscription login is opt-in with --auth subscription"
                ),
            )
        })
}

/// `--image` for every picture. Codex reads a comma as the start of the next path.
pub fn image_args(images: &[String]) -> Result<Vec<String>, MandorError> {
    if images.iter().any(|path| path.contains(',')) {
        return Err(MandorError::new(
            ErrorKind::Usage,
            "Codex cannot open a picture from a data folder with a comma in its path",
        ));
    }
    Ok(images
        .iter()
        .flat_map(|path| ["--image".to_string(), path.clone()])
        .collect())
}

/// The `-c` settings for a custom provider. The validated address has no quote, so TOML
/// literal strings hold it.
fn provider_settings(base_url: &str) -> Vec<String> {
    vec![
        "model_provider='mandor'".to_string(),
        "model_providers.mandor.name='mandor'".to_string(),
        format!("model_providers.mandor.base_url='{base_url}'"),
        format!("model_providers.mandor.env_key='{CUSTOM_KEY_VAR}'"),
        "model_providers.mandor.wire_api='responses'".to_string(),
        "model_providers.mandor.requires_openai_auth=false".to_string(),
    ]
}

impl CodexAdapter {
    /// `codex app-server`: the key goes to the server over stdin, never into the
    /// environment. In API key mode Codex gets an empty, Mandor-owned home.
    fn build_app_server(
        &self,
        spec: &TaskSpec,
        ctx: &BuildCtx<'_>,
    ) -> Result<SpawnSpec, MandorError> {
        let mut set = Vec::new();
        let mut create_dirs = Vec::new();
        if spec.auth == AuthMode::ApiKey {
            api_key(ctx.host)?;
            let home = ctx.data_dir.join("isolated").join("codex");
            set.push((
                "CODEX_HOME".to_string(),
                home.to_string_lossy().into_owned(),
            ));
            create_dirs.push(home);
        }
        Ok(SpawnSpec {
            program: self.program(),
            args: codex_app::args(spec.auth, spec.effort),
            env: build_env(ctx.host, EXTRA_ALLOW, set),
            stdin: codex_app::first_input(env!("CARGO_PKG_VERSION")),
            keep_stdin_open: true,
            create_dirs,
            files: vec![],
        })
    }
}

impl Adapter for CodexAdapter {
    fn id(&self) -> CliId {
        CliId::Codex
    }

    fn program(&self) -> &'static str {
        "codex"
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &[API_KEY_VAR, OPENAI_KEY_VAR]
    }

    fn build(
        &self,
        spec: &TaskSpec,
        prompt: &str,
        ctx: &BuildCtx<'_>,
    ) -> Result<SpawnSpec, MandorError> {
        let host = ctx.host;
        // A custom provider always runs through `codex exec`.
        if codex_app::enabled(host) && spec.provider.is_none() {
            return self.build_app_server(spec, ctx);
        }
        let mut create_dirs = Vec::new();
        let mut extra_allow = EXTRA_ALLOW;
        let mut settings = Vec::new();
        let set = match &spec.provider {
            Some(provider) => {
                check_custom(spec, provider, CliId::Codex)?;
                let home = ctx.data_dir.join("isolated").join("codex-provider");
                let mut set = vec![
                    (CUSTOM_KEY_VAR.to_string(), custom_key(provider, host)?),
                    (
                        "CODEX_HOME".to_string(),
                        home.to_string_lossy().into_owned(),
                    ),
                ];
                set.extend(no_proxy(provider, host));
                create_dirs.push(home);
                extra_allow = &[];
                settings = provider_settings(&provider.base_url);
                set
            }
            None => match spec.auth {
                AuthMode::ApiKey => vec![(API_KEY_VAR.to_string(), api_key(host)?)],
                AuthMode::Subscription => vec![],
            },
        };

        // Tasks that write run in their own git worktree with the workspace-write sandbox:
        // Codex may change files there and run commands, but not touch other folders.
        let sandbox = if spec.kind.is_read_only() {
            "read-only"
        } else {
            "workspace-write"
        };
        let mut args = vec!["exec".to_string()];
        // The option takes every value up to the next one, so another option follows it.
        // A resumed session has the option of its own.
        if spec.resume.is_none() {
            args.extend(image_args(&spec.images)?);
        }
        args.extend(
            [
                "--json",
                "--sandbox",
                sandbox,
                "--skip-git-repo-check",
                "--ignore-user-config",
                // Without it Codex may run a refused command again outside the sandbox.
                "-c",
                "approval_policy='never'",
            ]
            .map(String::from),
        );
        args.extend(settings.into_iter().flat_map(|s| ["-c".to_string(), s]));
        // Codex on Windows refuses every command when the user config is ignored unless
        // the sandbox is unelevated; the sandbox stays on.
        if cfg!(windows) {
            args.extend(["-c".to_string(), "windows.sandbox='unelevated'".to_string()]);
        }
        if let Some(model) = &spec.model {
            args.push("--model".into());
            args.push(model.clone());
        }
        if let Some(effort) = spec.effort {
            args.extend(["-c".into(), codex_app::effort_setting(effort)]);
        }
        if let Some(id) = &spec.resume {
            // Without `-C` a resumed session works in the folder of the old one.
            args.extend(["-C", &spec.cwd, "resume"].map(String::from));
            if !spec.images.is_empty() {
                args.extend(image_args(&spec.images)?);
                args.push("--".into());
            }
            args.push(id.clone());
        }
        args.push("-".into());

        Ok(SpawnSpec {
            program: self.program(),
            args,
            env: build_env(host, extra_allow, set),
            stdin: prompt.as_bytes().to_vec(),
            keep_stdin_open: false,
            create_dirs,
            files: vec![],
        })
    }

    fn decoder(&self) -> Box<dyn Decoder> {
        Box::new(CodexDecoder::default())
    }

    fn session_decoder(
        &self,
        spec: &TaskSpec,
        prompt: &str,
        ctx: &BuildCtx<'_>,
    ) -> Result<Box<dyn Decoder>, MandorError> {
        if !codex_app::enabled(ctx.host) || spec.provider.is_some() {
            return Ok(Box::new(CodexDecoder {
                resumed: spec.resume.is_some(),
                ..CodexDecoder::default()
            }));
        }
        let key = match spec.auth {
            AuthMode::ApiKey => Some(api_key(ctx.host)?),
            AuthMode::Subscription => None,
        };
        Ok(Box::new(AppServerDecoder::new(
            spec,
            prompt,
            key,
            ctx.interactive,
        )))
    }
}

/// Decodes `codex exec --json`.
#[derive(Debug, Default)]
pub struct CodexDecoder {
    last_message: Option<String>,
    /// The run goes on in an earlier session.
    resumed: bool,
}

impl Decoder for CodexDecoder {
    fn feed(&mut self, line: &[u8]) -> Vec<AgentEvent> {
        let v = match parse_line(line) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let ty = str_field(&v, "type").unwrap_or_default();
        match ty.as_str() {
            "thread.started" => vec![AgentEvent::Started {
                session_id: str_field(&v, "thread_id"),
                model: None,
            }],
            "item.started" => match v.get("item") {
                Some(item) if item_type(item).as_deref() == Some("command_execution") => {
                    vec![AgentEvent::ToolCall {
                        name: "shell".into(),
                        detail: str_field(item, "command").map(|c| short(&c)),
                        call_id: str_field(item, "id"),
                        diff: None,
                    }]
                }
                _ => vec![other(&ty)],
            },
            "item.completed" => match v.get("item") {
                Some(item) => self.completed_item(item),
                None => vec![other(&ty)],
            },
            "turn.completed" => {
                let u = v.get("usage");
                // shortcut: exec gives only the total of the whole session, so the usage of
                // a reply is unknown; subtract the earlier total when a custom provider needs
                // it.
                let mut out = Vec::new();
                if !self.resumed {
                    out.push(AgentEvent::Usage {
                        usage: Usage {
                            input_tokens: u.and_then(|u| u64_field(u, "input_tokens")),
                            output_tokens: u.and_then(|u| u64_field(u, "output_tokens")),
                            cache_read_tokens: u.and_then(|u| u64_field(u, "cached_input_tokens")),
                            cache_write_tokens: None,
                            reasoning_tokens: u
                                .and_then(|u| u64_field(u, "reasoning_output_tokens")),
                            cost_usd: None,
                            cost_source: Default::default(),
                        },
                        cumulative: false,
                    });
                }
                if let Some(text) = self.last_message.take() {
                    out.push(AgentEvent::Final {
                        text,
                        is_error: false,
                    });
                }
                out
            }
            "turn.failed" => {
                let message = v
                    .get("error")
                    .and_then(|e| str_field(e, "message"))
                    .unwrap_or_else(|| "turn failed".into());
                // `codex exec` gives no error code, so the text tells a limit apart.
                let mut out = Vec::new();
                if message.contains("hit your usage limit")
                    || message.contains("last status: 429 Too Many Requests")
                {
                    out.push(AgentEvent::LimitReached { resets_unix: None });
                }
                out.push(AgentEvent::Error { message });
                out
            }
            "error" => vec![AgentEvent::Error {
                message: str_field(&v, "message").unwrap_or_else(|| "error".into()),
            }],
            _ => vec![other(&ty)],
        }
    }
}

impl CodexDecoder {
    fn completed_item(&mut self, item: &Value) -> Vec<AgentEvent> {
        let ty = item_type(item).unwrap_or_default();
        match ty.as_str() {
            "agent_message" => {
                let text = str_field(item, "text").unwrap_or_default();
                self.last_message = Some(text.clone());
                vec![AgentEvent::Message {
                    part_of: None,
                    text,
                }]
            }
            "reasoning" => vec![AgentEvent::Reasoning {
                text: str_field(item, "text").unwrap_or_default(),
            }],
            "command_execution" => {
                let ok = match v_i64(item, "exit_code") {
                    Some(code) => code == 0,
                    None => str_field(item, "status").as_deref() == Some("completed"),
                };
                let output = item
                    .get("aggregated_output")
                    .and_then(Value::as_str)
                    .and_then(ToolOutput::from_raw);
                vec![AgentEvent::ToolResult {
                    ok,
                    call_id: str_field(item, "id"),
                    output,
                }]
            }
            "file_change" => item
                .get("changes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|c| {
                    let path = str_field(c, "path")?;
                    let change = match str_field(c, "kind").as_deref() {
                        Some("add") => FileChangeKind::Add,
                        Some("delete") => FileChangeKind::Delete,
                        _ => FileChangeKind::Update,
                    };
                    // `exec` reports only the path of a changed file.
                    Some(AgentEvent::FileChange {
                        path,
                        change,
                        diff: None,
                    })
                })
                .collect(),
            "mcp_tool_call" => vec![AgentEvent::ToolCall {
                name: format!(
                    "{}/{}",
                    str_field(item, "server").unwrap_or_default(),
                    str_field(item, "tool").unwrap_or_default()
                ),
                detail: None,
                call_id: str_field(item, "id"),
                diff: None,
            }],
            "web_search" => vec![AgentEvent::ToolCall {
                name: "web_search".into(),
                detail: str_field(item, "query").map(|q| short(&q)),
                call_id: str_field(item, "id"),
                diff: None,
            }],
            "error" => vec![AgentEvent::Error {
                message: str_field(item, "message").unwrap_or_else(|| "error".into()),
            }],
            _ => vec![AgentEvent::Other {
                raw_type: format!("item/{ty}"),
            }],
        }
    }
}

/// Item kind; older Codex releases used `item_type`.
fn item_type(item: &Value) -> Option<String> {
    str_field(item, "type").or_else(|| str_field(item, "item_type"))
}

fn v_i64(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

fn other(ty: &str) -> AgentEvent {
    AgentEvent::Other {
        raw_type: if ty.is_empty() {
            "unknown".into()
        } else {
            ty.into()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HostEnv;
    use mandor_core::TaskKind;

    fn spec() -> TaskSpec {
        mandor_core::spec::test_spec(CliId::Codex, TaskKind::Review)
    }

    #[test]
    fn api_key_mode_passes_codex_api_key_from_either_var() {
        for var in [API_KEY_VAR, OPENAI_KEY_VAR] {
            let host = HostEnv::from_pairs([(var, "sk-test"), ("ANTHROPIC_API_KEY", "other")]);
            let sp = CodexAdapter
                .build(
                    &spec(),
                    "p",
                    &BuildCtx::new(&host, std::path::Path::new(".")),
                )
                .expect("build");
            assert!(
                sp.env
                    .contains(&(API_KEY_VAR.to_string(), "sk-test".to_string()))
            );
            assert!(
                sp.env
                    .iter()
                    .all(|(k, _)| k != "ANTHROPIC_API_KEY" && k != OPENAI_KEY_VAR)
            );
        }
    }

    #[test]
    fn pictures_go_to_exec_and_to_a_resumed_session() {
        let mut host = HostEnv::default();
        host.set(API_KEY_VAR, "sk-test");
        let ctx = BuildCtx::new(&host, std::path::Path::new("."));
        let mut s = spec();
        s.images = vec!["/r/1.png".into(), "/r/2.jpg".into()];
        let args = CodexAdapter.build(&s, "p", &ctx).expect("build").args;
        let first = [
            "exec", "--image", "/r/1.png", "--image", "/r/2.jpg", "--json",
        ];
        assert!(args.starts_with(&first.map(String::from)), "{args:?}");
        s.resume = Some("t1".into());
        let args = CodexAdapter.build(&s, "p", &ctx).expect("build").args;
        let last = [
            "resume", "--image", "/r/1.png", "--image", "/r/2.jpg", "--", "t1", "-",
        ];
        assert!(args.ends_with(&last.map(String::from)), "{args:?}");
        s.images = vec!["/a,b/1.png".into()];
        assert!(CodexAdapter.build(&s, "p", &ctx).is_err());
    }

    #[test]
    fn api_key_mode_without_key_is_auth_missing() {
        let err = CodexAdapter
            .build(
                &spec(),
                "p",
                &BuildCtx::new(&HostEnv::default(), std::path::Path::new(".")),
            )
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::AuthMissing);
    }

    #[test]
    fn subscription_mode_passes_no_key() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "sk-test"), ("CODEX_HOME", "/c")]);
        let mut s = spec();
        s.auth = AuthMode::Subscription;
        let sp = CodexAdapter
            .build(&s, "p", &BuildCtx::new(&host, std::path::Path::new(".")))
            .expect("build");
        assert!(sp.env.iter().all(|(k, _)| k != API_KEY_VAR));
        assert!(sp.env.iter().any(|(k, _)| k == "CODEX_HOME"));
    }

    #[test]
    fn command_is_read_only_and_prompt_goes_to_stdin() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "k")]);
        let sp = CodexAdapter
            .build(
                &spec(),
                "do it",
                &BuildCtx::new(&host, std::path::Path::new(".")),
            )
            .expect("build");
        assert_eq!(sp.program, "codex");
        assert_eq!(sp.args.first().map(String::as_str), Some("exec"));
        assert!(sp.args.windows(2).any(|w| w == ["--sandbox", "read-only"]));
        assert_eq!(sp.args.last().map(String::as_str), Some("-"));
        assert_eq!(sp.stdin, b"do it");
    }

    #[test]
    fn normal_exec_uses_the_unelevated_sandbox_on_windows() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "k")]);
        let sp = CodexAdapter
            .build(
                &spec(),
                "p",
                &BuildCtx::new(&host, std::path::Path::new(".")),
            )
            .expect("build");
        let count = sp
            .args
            .windows(2)
            .filter(|w| w == &["-c", "windows.sandbox='unelevated'"])
            .count();
        assert_eq!(count, usize::from(cfg!(windows)));
    }

    #[test]
    fn write_kinds_use_the_workspace_write_sandbox() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "k")]);
        for kind in [mandor_core::TaskKind::Edit, mandor_core::TaskKind::Test] {
            let s = mandor_core::spec::test_spec(CliId::Codex, kind);
            let sp = CodexAdapter
                .build(&s, "p", &BuildCtx::new(&host, std::path::Path::new(".")))
                .expect("build");
            assert!(
                sp.args
                    .windows(2)
                    .any(|w| w == ["--sandbox", "workspace-write"])
            );
            assert!(
                !sp.args
                    .iter()
                    .any(|a| a.contains("danger") || a == "--full-auto")
            );
        }
    }

    #[test]
    fn exec_never_asks_to_leave_the_sandbox() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "k")]);
        for kind in [TaskKind::Review, TaskKind::Edit] {
            let s = mandor_core::spec::test_spec(CliId::Codex, kind);
            let sp = CodexAdapter
                .build(&s, "p", &BuildCtx::new(&host, std::path::Path::new(".")))
                .expect("build");
            assert!(
                sp.args
                    .windows(2)
                    .any(|w| w == ["-c", "approval_policy='never'"]),
                "{:?}",
                sp.args
            );
        }
    }

    #[test]
    fn exec_resumes_a_session_in_the_folder_of_the_task() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "k")]);
        let mut s = spec();
        s.cwd = "/copy".into();
        s.resume = Some("t1".into());
        let sp = CodexAdapter
            .build(&s, "p", &BuildCtx::new(&host, std::path::Path::new(".")))
            .expect("build");
        assert!(
            sp.args
                .ends_with(&["-C", "/copy", "resume", "t1", "-"].map(String::from)),
            "{:?}",
            sp.args
        );
    }

    #[test]
    fn a_resumed_exec_run_has_no_usage() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "k")]);
        let ctx = BuildCtx::new(&host, std::path::Path::new("."));
        let mut s = spec();
        for (resume, events) in [(None, 1), (Some("t1".to_string()), 0)] {
            s.resume = resume;
            let mut d = CodexAdapter
                .session_decoder(&s, "p", &ctx)
                .expect("decoder");
            let ev = d.feed(br#"{"type":"turn.completed","usage":{"input_tokens":900}}"#);
            assert_eq!(ev.len(), events, "{ev:?}");
        }
    }

    #[test]
    fn app_server_mode_keeps_the_key_out_of_env_and_args() {
        let host = HostEnv::from_pairs([
            (API_KEY_VAR, "sk-test"),
            (codex_app::APP_SERVER_VAR, "1"),
            ("CODEX_HOME", "/home/me/.codex"),
        ]);
        let data = std::path::Path::new("/data");
        let ctx = BuildCtx::new(&host, data);
        let sp = CodexAdapter.build(&spec(), "do it", &ctx).expect("build");
        assert_eq!(sp.args.first().map(String::as_str), Some("app-server"));
        assert!(sp.keep_stdin_open);
        assert!(sp.args.iter().all(|a| !a.contains("sk-test")));
        assert!(sp.env.iter().all(|(_, v)| !v.contains("sk-test")));
        assert!(!String::from_utf8_lossy(&sp.stdin).contains("sk-test"));
        assert!(!String::from_utf8_lossy(&sp.stdin).contains("do it"));
        // A Mandor-owned home, not the user's own.
        let home = data.join("isolated").join("codex");
        assert!(
            sp.env
                .contains(&("CODEX_HOME".into(), home.to_string_lossy().into_owned()))
        );
        assert_eq!(sp.create_dirs, vec![home]);
        assert!(sp.args.iter().any(|a| a.contains("ephemeral")));

        let mut d = CodexAdapter
            .session_decoder(&spec(), "do it", &ctx)
            .expect("decoder");
        d.feed(br#"{"id":1,"result":{}}"#);
        let w = d.take_writes();
        assert!(String::from_utf8_lossy(&w[1]).contains("sk-test"));
    }

    #[test]
    fn app_server_subscription_mode_uses_the_users_codex_home() {
        let host = HostEnv::from_pairs([(codex_app::APP_SERVER_VAR, "1"), ("CODEX_HOME", "/c")]);
        let mut s = spec();
        s.auth = AuthMode::Subscription;
        let sp = CodexAdapter
            .build(
                &s,
                "p",
                &BuildCtx::new(&host, std::path::Path::new("/data")),
            )
            .expect("build");
        assert!(sp.env.contains(&("CODEX_HOME".into(), "/c".into())));
        assert!(sp.create_dirs.is_empty());
        let mut want = vec![
            "app-server".to_string(),
            "-c".to_string(),
            "mcp_servers.mandor={command='mandor',args=['mcp'],enabled=false}".to_string(),
        ];
        if cfg!(windows) {
            want.extend(["-c".to_string(), "windows.sandbox='unelevated'".to_string()]);
        }
        assert_eq!(sp.args, want);
    }

    #[test]
    fn app_server_api_key_mode_without_key_is_auth_missing() {
        let host = HostEnv::from_pairs([(codex_app::APP_SERVER_VAR, "1")]);
        let err = CodexAdapter
            .build(
                &spec(),
                "p",
                &BuildCtx::new(&host, std::path::Path::new(".")),
            )
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::AuthMissing);
    }

    #[test]
    fn decodes_old_item_type_field() {
        let mut d = CodexDecoder::default();
        let ev = d.feed(br#"{"type":"item.completed","item":{"id":"item_0","item_type":"agent_message","text":"hi"}}"#);
        assert_eq!(
            ev,
            vec![AgentEvent::Message {
                part_of: None,
                text: "hi".into()
            }]
        );
    }

    #[test]
    fn the_effort_is_a_config_setting_for_exec_and_the_app_server() {
        for app_server in ["0", "1"] {
            let host =
                HostEnv::from_pairs([(API_KEY_VAR, "k"), (codex_app::APP_SERVER_VAR, app_server)]);
            let ctx = BuildCtx::new(&host, std::path::Path::new("/data"));
            let mut s = spec();
            let without = CodexAdapter.build(&s, "p", &ctx).expect("build");
            assert!(!without.args.iter().any(|a| a.contains("reasoning")));
            s.effort = Some(mandor_core::Effort::High);
            let with = CodexAdapter.build(&s, "p", &ctx).expect("build");
            assert!(
                with.args
                    .windows(2)
                    .any(|w| w == ["-c", "model_reasoning_effort='high'"]),
                "{:?}",
                with.args
            );
            assert_eq!(with.args.len(), without.args.len() + 2);
        }
    }
}
