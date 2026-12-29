//! Claude Code adapter.
//!
//! A Claude Code worker always runs with `--bare` and `ANTHROPIC_API_KEY` (ToS policy):
//! in bare mode Claude Code does not use the claude.ai login, the Console login or
//! `CLAUDE_CODE_OAUTH_TOKEN`, and it skips the project's hooks and MCP servers.
//! It reads only the user's settings (`--setting-sources user`), because a project's
//! settings could send the key to another server.
//! Read-only tasks run in `dontAsk` mode, which denies every call that would need approval.
//! Tasks that write (`edit`, `test`) run in `acceptEdits` mode inside their own git
//! worktree: file edits in the worktree are accepted, and anything else that would need
//! approval (shell commands, files outside the worktree) is refused because nobody is there
//! to answer. Mandor runs the acceptance check itself afterwards.

use mandor_core::event::CostSource;
use mandor_core::{
    AgentEvent, AuthMode, CliId, ErrorKind, MandorError, ModelUsage, TaskSpec, ToolOutput, Usage,
};
use serde_json::Value;

use crate::env::build_env;
use crate::provider::{check_custom, custom_key, no_proxy};
use crate::{
    Adapter, BuildCtx, Decoder, DiffLines, SpawnSpec, parse_line, short, str_field, u64_field,
};

pub const API_KEY_VAR: &str = "ANTHROPIC_API_KEY";

/// Variables Claude Code may need besides the base allowlist.
const EXTRA_ALLOW: &[&str] = &["CLAUDE_CONFIG_DIR"];

/// The variables that name a model Claude Code would pick by itself.
const MODEL_VARS: &[&str] = &[
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
];

#[derive(Debug, Clone, Copy, Default)]
pub struct ClaudeAdapter;

impl Adapter for ClaudeAdapter {
    fn id(&self) -> CliId {
        CliId::Claude
    }

    fn program(&self) -> &'static str {
        "claude"
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &[API_KEY_VAR]
    }

    fn build(
        &self,
        spec: &TaskSpec,
        prompt: &str,
        ctx: &BuildCtx<'_>,
    ) -> Result<SpawnSpec, MandorError> {
        let host = ctx.host;
        if spec.auth != AuthMode::ApiKey {
            return Err(MandorError::new(
                ErrorKind::TosDenied,
                "Claude Code: a worker started by Mandor only runs with an API key",
            ));
        }
        // With a custom provider the host's own Anthropic key is not even read.
        let custom = match &spec.provider {
            Some(p) => Some((
                p,
                check_custom(spec, p, CliId::Claude)?,
                custom_key(p, host)?,
            )),
            None => None,
        };
        let key = match &custom {
            Some((_, _, key)) => key.as_str(),
            None => host.non_empty(API_KEY_VAR).ok_or_else(|| {
                MandorError::new(
                    ErrorKind::AuthMissing,
                    format!(
                        "Claude Code worker needs {API_KEY_VAR} (an Anthropic Console key); \
                         Mandor never uses your claude.ai login"
                    ),
                )
            })?,
        };

        let mut args: Vec<String> = [
            "--bare",
            "-p",
            // A project's settings can set ANTHROPIC_BASE_URL and so send the key to another server.
            "--setting-sources",
            "user",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-mode",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        if spec.kind.is_read_only() {
            args.extend(
                [
                    "dontAsk",
                    "--permission-prompts",
                    "none",
                    "--disallowedTools",
                    "Edit,Write,NotebookEdit",
                ]
                .map(String::from),
            );
        } else {
            args.extend(["acceptEdits", "--permission-prompts", "none"].map(String::from));
        }
        // The pictures of the message are outside the working directory.
        if let Some(dir) = spec
            .images
            .first()
            .and_then(|path| std::path::Path::new(path).parent())
        {
            args.push("--add-dir".into());
            args.push(dir.to_string_lossy().into_owned());
        }
        if let Some(model) = &spec.model {
            args.push("--model".into());
            args.push(model.clone());
        }
        if let Some(effort) = spec.effort {
            args.extend(["--effort".into(), effort.as_str().into()]);
        }
        // A custom provider has no known price, so the CLI must not count one against it.
        if let Some(left) = spec.budget_usd.filter(|_| custom.is_none()) {
            // `{}` of an f64 never uses an exponent, which the CLI might not read.
            args.push("--max-budget-usd".into());
            args.push(format!("{left}"));
        }

        let mut set = vec![(API_KEY_VAR.to_string(), key.to_string())];
        let mut create_dirs = Vec::new();
        let mut extra_allow = EXTRA_ALLOW;
        if let Some((provider, model, _)) = &custom {
            // An empty folder: no saved login, and no settings that change the address.
            let dir = ctx.data_dir.join("isolated").join("claude-provider");
            extra_allow = &[];
            set.push(("ANTHROPIC_BASE_URL".into(), provider.base_url.clone()));
            set.push((
                "CLAUDE_CONFIG_DIR".into(),
                dir.to_string_lossy().into_owned(),
            ));
            // Background calls must not ask the gateway for another model.
            for name in MODEL_VARS {
                set.push(((*name).into(), (*model).into()));
            }
            for name in [
                "CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST",
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
                "CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS",
            ] {
                set.push((name.into(), "1".into()));
            }
            set.extend(no_proxy(provider, host));
            create_dirs.push(dir);
        }
        Ok(SpawnSpec {
            program: self.program(),
            args,
            env: build_env(host, extra_allow, set),
            stdin: prompt.as_bytes().to_vec(),
            keep_stdin_open: false,
            files: vec![],
            create_dirs,
        })
    }

    fn decoder(&self) -> Box<dyn Decoder> {
        Box::new(ClaudeDecoder)
    }
}

/// Decodes `--output-format stream-json --verbose`.
#[derive(Debug, Default)]
pub struct ClaudeDecoder;

impl Decoder for ClaudeDecoder {
    fn feed(&mut self, line: &[u8]) -> Vec<AgentEvent> {
        let v = match parse_line(line) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let ty = str_field(&v, "type").unwrap_or_default();
        match ty.as_str() {
            "system" => {
                let sub = str_field(&v, "subtype").unwrap_or_default();
                if sub == "init" {
                    vec![AgentEvent::Started {
                        session_id: str_field(&v, "session_id"),
                        model: str_field(&v, "model"),
                    }]
                } else {
                    vec![AgentEvent::Other {
                        raw_type: format!("system/{sub}"),
                    }]
                }
            }
            "assistant" => {
                let mut out: Vec<AgentEvent> = content_blocks(&v)
                    .filter_map(|b| match str_field(b, "type").as_deref() {
                        Some("text") => str_field(b, "text").map(|text| AgentEvent::Message {
                            part_of: None,
                            text,
                        }),
                        Some("thinking") => {
                            str_field(b, "thinking").map(|text| AgentEvent::Reasoning { text })
                        }
                        Some("tool_use") => {
                            let name = str_field(b, "name").unwrap_or_else(|| "unknown".into());
                            let diff = tool_diff(&name, b.get("input"));
                            Some(AgentEvent::ToolCall {
                                detail: tool_detail(b.get("input")),
                                call_id: str_field(b, "id"),
                                diff,
                                name,
                            })
                        }
                        _ => None,
                    })
                    .collect();
                // After the messages: a message means the worker is past a limit.
                if let Some(at) = limit_reset(&v) {
                    out.push(AgentEvent::LimitReached {
                        resets_unix: Some(at),
                    });
                }
                out
            }
            "user" => content_blocks(&v)
                .filter(|b| str_field(b, "type").as_deref() == Some("tool_result"))
                .map(|b| AgentEvent::ToolResult {
                    ok: !b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                    call_id: str_field(b, "tool_use_id"),
                    output: tool_output(b.get("content")),
                })
                .collect(),
            "result" => decode_result(&v),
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

/// The reset time on the synthetic `assistant` event of a limit.
fn limit_reset(v: &Value) -> Option<i64> {
    if str_field(v, "error").as_deref() != Some("rate_limit") {
        return None;
    }
    v.get("api_error_params")?
        .get("rate_limit_info")?
        .get("resetsAt")?
        .as_i64()
}

fn content_blocks(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn tool_detail(input: Option<&Value>) -> Option<String> {
    let input = input?;
    ["command", "file_path", "pattern", "path", "url", "query"]
        .iter()
        .find_map(|k| input.get(*k).and_then(Value::as_str))
        .map(short)
}

/// The changed lines of a call of one of the editing tools, from its input.
fn tool_diff(name: &str, input: Option<&Value>) -> Option<String> {
    fn replace(diff: &mut DiffLines, edit: &Value) {
        let text = |key| edit.get(key).and_then(Value::as_str).unwrap_or_default();
        diff.replace(text("old_string"), text("new_string"));
    }
    let input = input?;
    let mut diff = DiffLines::default();
    match name {
        "Edit" => replace(&mut diff, input),
        "MultiEdit" => {
            for edit in input.get("edits").and_then(Value::as_array)? {
                replace(&mut diff, edit);
            }
        }
        "Write" => diff.add(Some('+'), input.get("content")?.as_str()?),
        _ => return None,
    }
    diff.finish()
}

/// A tool result's output: `content` is a text or a list of blocks, of which only the
/// `text` ones count.
fn tool_output(content: Option<&Value>) -> Option<ToolOutput> {
    match content? {
        Value::String(text) => ToolOutput::from_raw(text),
        Value::Array(blocks) => {
            let text = blocks
                .iter()
                .filter(|b| str_field(b, "type").as_deref() == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n");
            ToolOutput::from_raw(&text)
        }
        _ => None,
    }
}

/// The run's usage per model, from `modelUsage`, sorted by model name. Empty when the field
/// is missing, not an object, or `{}`. Entries with no readable number are left out, so the
/// top-level `usage` is used when none are left.
fn model_usages(v: &Value) -> Vec<ModelUsage> {
    let Some(models) = v.get("modelUsage").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out: Vec<ModelUsage> = models
        .iter()
        .filter(|(_, m)| m.is_object())
        .map(|(name, m)| {
            let cost = m.get("costUSD").and_then(Value::as_f64);
            ModelUsage {
                model: name.clone(),
                usage: Usage {
                    input_tokens: u64_field(m, "inputTokens"),
                    output_tokens: u64_field(m, "outputTokens"),
                    cache_read_tokens: u64_field(m, "cacheReadInputTokens"),
                    cache_write_tokens: u64_field(m, "cacheCreationInputTokens"),
                    reasoning_tokens: u64_field(m, "thinkingTokens"),
                    cost_usd: cost,
                    cost_source: if cost.is_some() {
                        CostSource::Reported
                    } else {
                        CostSource::Unknown
                    },
                },
            }
        })
        .filter(|m| m.usage != Usage::default())
        .collect();
    out.sort_by(|a, b| a.model.cmp(&b.model));
    out
}

fn decode_result(v: &Value) -> Vec<AgentEvent> {
    let subtype = str_field(v, "subtype").unwrap_or_default();
    let is_error =
        v.get("is_error").and_then(Value::as_bool).unwrap_or(false) || subtype != "success";
    let mut out = Vec::new();

    let u = v.get("usage");
    let cost = v.get("total_cost_usd").and_then(Value::as_f64);
    let top = Usage {
        input_tokens: u.and_then(|u| u64_field(u, "input_tokens")),
        output_tokens: u.and_then(|u| u64_field(u, "output_tokens")),
        cache_read_tokens: u.and_then(|u| u64_field(u, "cache_read_input_tokens")),
        cache_write_tokens: u.and_then(|u| u64_field(u, "cache_creation_input_tokens")),
        reasoning_tokens: None,
        cost_usd: cost,
        cost_source: if cost.is_some() {
            CostSource::Reported
        } else {
            CostSource::Unknown
        },
    };
    // The top-level `usage` leaves out subagents, `modelUsage` includes them. When it is
    // there, the run's total is the sum of its entries.
    let mut models = model_usages(v);
    // One entry gets the run's cost when it has none of its own. With several, the cost
    // cannot be split without guessing, so they stay unknown.
    if let ([only], Some(c)) = (models.as_mut_slice(), cost)
        && only.usage.cost_usd.is_none()
    {
        only.usage.cost_usd = Some(c);
        only.usage.cost_source = CostSource::Reported;
    }
    let usage = if models.is_empty() {
        top
    } else {
        let mut sum = Usage::default();
        for m in &models {
            sum.add(&m.usage);
        }
        if cost.is_some() {
            sum.cost_usd = cost;
            sum.cost_source = CostSource::Reported;
        }
        sum
    };
    out.push(AgentEvent::Usage {
        usage,
        cumulative: true,
    });
    if !models.is_empty() {
        out.push(AgentEvent::ModelUsage { models });
    }

    let text = str_field(v, "result").unwrap_or_else(|| {
        if is_error {
            format!("Claude Code ended with {subtype}")
        } else {
            String::new()
        }
    });
    if subtype == "error_max_budget_usd" {
        out.push(AgentEvent::BudgetReached);
    }
    if is_error {
        // A 429 is a limit of the login or key, whatever the model did.
        if u64_field(v, "api_error_status") == Some(429) {
            out.push(AgentEvent::LimitReached { resets_unix: None });
        }
        out.push(AgentEvent::Error {
            message: short(&text),
        });
    }
    out.push(AgentEvent::Final { text, is_error });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HostEnv;
    use mandor_core::TaskKind;

    fn edit(old: &str, new: &str) -> Option<String> {
        let input = serde_json::json!({"old_string": old, "new_string": new});
        tool_diff("Edit", Some(&input))
    }

    fn numbered(word: &str, n: usize) -> String {
        (1..=n).map(|i| format!("{word} {i}\n")).collect()
    }

    #[test]
    fn an_edit_leaves_out_the_lines_both_texts_share() {
        let head = numbered("head", 30);
        let tail = numbered("tail", 30);
        assert_eq!(
            edit(&format!("{head}a\n{tail}"), &format!("{head}b\n{tail}")).as_deref(),
            Some("-a\n+b")
        );
        // Only added or only removed lines, with repeated ones around them.
        assert_eq!(edit("x\ny", "x\ny\nz").as_deref(), Some("+z"));
        assert_eq!(edit("x\nx\nx", "x\nx").as_deref(), Some("-x"));
        assert_eq!(edit("x\r\ny\r\n", "x\nz\n").as_deref(), Some("-y\n+z"));
        assert_eq!(edit(&head, &head), None);
        assert_eq!(edit("", ""), None);
    }

    #[test]
    fn a_long_edit_still_shows_its_new_lines() {
        let marks = |d: &str| {
            let of = |m| d.lines().filter(|l| l.starts_with(m)).count();
            (of('-'), of('+'))
        };
        let many = numbered("line", 50);
        let d = edit(&many, &numbered("new", 50)).expect("diff");
        assert_eq!(marks(&d), (10, 10));
        // What one side does not need, the other one takes.
        let d = edit(&many, "one\ntwo").expect("diff");
        assert_eq!(marks(&d), (18, 2));
        let d = edit("one", &numbered("new", 50)).expect("diff");
        assert_eq!(marks(&d), (1, 19));

        let long = "o".repeat(9_000);
        let d = edit(&long, &"n".repeat(9_000)).expect("diff");
        assert_eq!((d.chars().count(), marks(&d)), (2_000, (1, 1)));
        assert!(d.matches('n').count() >= 990);
        let d = edit(&long, "new").expect("diff");
        assert_eq!(d.chars().count(), 2_000);
        assert!(d.ends_with("\n+new"));

        let edits: Vec<_> = (0..30)
            .map(|i| serde_json::json!({"old_string": format!("o{i}"), "new_string": format!("n{i}")}))
            .collect();
        let d = tool_diff("MultiEdit", Some(&serde_json::json!({"edits": edits}))).expect("diff");
        assert_eq!(marks(&d), (10, 10));
    }

    fn spec() -> TaskSpec {
        mandor_core::spec::test_spec(CliId::Claude, TaskKind::Explore)
    }

    #[test]
    fn needs_an_api_key_and_never_falls_back() {
        let err = ClaudeAdapter
            .build(
                &spec(),
                "p",
                &BuildCtx::new(
                    &HostEnv::from_pairs([("CLAUDE_CODE_OAUTH_TOKEN", "x")]),
                    std::path::Path::new("."),
                ),
            )
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::AuthMissing);
    }

    #[test]
    fn builds_bare_read_only_command() {
        let host = HostEnv::from_pairs([
            ("ANTHROPIC_API_KEY", "sk-ant-test"),
            ("CLAUDE_CODE_OAUTH_TOKEN", "oauth"),
            ("OPENAI_API_KEY", "sk-openai"),
            ("PATH", "/bin"),
        ]);
        let mut s = spec();
        s.model = Some("sonnet".into());
        let sp = ClaudeAdapter
            .build(
                &s,
                "the prompt",
                &BuildCtx::new(&host, std::path::Path::new(".")),
            )
            .expect("build");
        assert_eq!(sp.program, "claude");
        assert_eq!(&sp.args[..2], ["--bare", "-p"]);
        assert!(
            sp.args
                .windows(2)
                .any(|w| w == ["--setting-sources", "user"])
        );
        assert!(
            sp.args
                .windows(2)
                .any(|w| w == ["--permission-mode", "dontAsk"])
        );
        assert!(sp.args.windows(2).any(|w| w == ["--model", "sonnet"]));
        assert!(!sp.args.iter().any(|a| a.contains("the prompt")));
        assert_eq!(sp.stdin, b"the prompt");
        let names: Vec<&str> = sp.env.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"ANTHROPIC_API_KEY"));
        assert!(!names.contains(&"CLAUDE_CODE_OAUTH_TOKEN"));
        assert!(!names.contains(&"OPENAI_API_KEY"));
    }

    #[test]
    fn refuses_subscription() {
        let host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "k")]);
        let mut s = spec();
        s.auth = AuthMode::Subscription;
        assert_eq!(
            ClaudeAdapter
                .build(&s, "p", &BuildCtx::new(&host, std::path::Path::new(".")))
                .unwrap_err()
                .kind,
            ErrorKind::TosDenied
        );
    }

    #[test]
    fn write_kinds_accept_edits_only() {
        let host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "k")]);
        for kind in [TaskKind::Edit, TaskKind::Test] {
            let s = mandor_core::spec::test_spec(CliId::Claude, kind);
            let sp = ClaudeAdapter
                .build(&s, "p", &BuildCtx::new(&host, std::path::Path::new(".")))
                .expect("build");
            assert!(
                sp.args
                    .windows(2)
                    .any(|w| w == ["--permission-mode", "acceptEdits"])
            );
            assert!(
                sp.args
                    .windows(2)
                    .any(|w| w == ["--permission-prompts", "none"])
            );
            assert!(
                !sp.args
                    .iter()
                    .any(|a| a.contains("dangerously") || a == "bypassPermissions")
            );
            assert!(!sp.args.iter().any(|a| a == "--disallowedTools"));
            assert!(sp.args.contains(&"--bare".to_string()));
            assert!(
                sp.args
                    .windows(2)
                    .any(|w| w == ["--setting-sources", "user"])
            );
        }
    }

    #[test]
    fn a_budget_is_passed_as_a_plain_decimal() {
        let host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "k")]);
        let build = |budget| {
            let mut s = spec();
            s.budget_usd = budget;
            ClaudeAdapter
                .build(&s, "p", &BuildCtx::new(&host, std::path::Path::new(".")))
                .expect("build")
                .args
        };
        assert!(!build(None).iter().any(|a| a == "--max-budget-usd"));
        for (budget, text) in [(5.0, "5"), (0.25, "0.25"), (0.000_000_1, "0.0000001")] {
            let args = build(Some(budget));
            assert!(
                args.windows(2).any(|w| w == ["--max-budget-usd", text]),
                "{args:?}"
            );
        }
    }

    #[test]
    fn decodes_a_reached_budget() {
        let mut d = ClaudeDecoder;
        let ev = d.feed(
            br#"{"type":"result","subtype":"error_max_budget_usd","is_error":true,"total_cost_usd":0.5}"#,
        );
        assert!(ev.contains(&AgentEvent::BudgetReached), "{ev:?}");
    }

    #[test]
    fn decodes_error_result() {
        let mut d = ClaudeDecoder;
        let ev = d.feed(br#"{"type":"result","subtype":"success","is_error":true,"result":"Invalid API key","total_cost_usd":0}"#);
        assert!(matches!(
            ev.last(),
            Some(AgentEvent::Final { is_error: true, .. })
        ));
        assert!(ev.iter().any(|e| matches!(e, AgentEvent::Error { .. })));
    }

    #[test]
    fn empty_model_entry_falls_back_to_top_level_usage() {
        let mut d = ClaudeDecoder;
        let ev = d.feed(
            br#"{"type":"result","subtype":"success","result":"ok","usage":{"input_tokens":1200,"output_tokens":210},"modelUsage":{"claude-x":{}}}"#,
        );
        assert!(ev.iter().any(|e| matches!(
            e,
            AgentEvent::Usage { usage, cumulative: true }
                if usage.input_tokens == Some(1200) && usage.output_tokens == Some(210)
        )));
        assert!(
            !ev.iter()
                .any(|e| matches!(e, AgentEvent::ModelUsage { .. }))
        );
    }

    #[test]
    fn single_model_entry_takes_the_run_cost() {
        let mut d = ClaudeDecoder;
        let ev = d.feed(
            br#"{"type":"result","subtype":"success","result":"ok","total_cost_usd":0.05,"modelUsage":{"m":{"inputTokens":10,"outputTokens":2}}}"#,
        );
        let models = ev
            .iter()
            .find_map(|e| match e {
                AgentEvent::ModelUsage { models } => Some(models.clone()),
                _ => None,
            })
            .expect("model usage");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].usage.cost_usd, Some(0.05));
        assert_eq!(models[0].usage.cost_source, CostSource::Reported);
    }

    #[test]
    fn non_json_is_recorded_not_fatal() {
        let mut d = ClaudeDecoder;
        assert_eq!(
            d.feed(b"Waiting for background work to finish"),
            vec![AgentEvent::Other {
                raw_type: "non_json".into()
            }]
        );
    }

    #[test]
    fn the_effort_is_passed_only_when_set() {
        let host = HostEnv::from_pairs([(API_KEY_VAR, "k")]);
        let ctx = BuildCtx::new(&host, std::path::Path::new("."));
        let mut s = spec();
        let without = ClaudeAdapter.build(&s, "p", &ctx).expect("build");
        assert!(!without.args.iter().any(|a| a == "--effort"));
        s.effort = Some(mandor_core::Effort::Xhigh);
        let with = ClaudeAdapter.build(&s, "p", &ctx).expect("build");
        assert!(with.args.windows(2).any(|w| w == ["--effort", "xhigh"]));
        assert_eq!(with.args.len(), without.args.len() + 2);
    }
}
