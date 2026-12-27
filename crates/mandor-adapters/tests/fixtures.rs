//! Decoder tests from recorded CLI output in `fixtures/`.

use std::path::PathBuf;

use mandor_adapters::agy::AgyDecoder;
use mandor_adapters::codex::CodexAdapter;
use mandor_adapters::omp::OmpDecoder;
use mandor_adapters::opencode::OpencodeDecoder;
use mandor_adapters::{
    Adapter, BuildCtx, Decoder, HostEnv, claude::ClaudeDecoder, codex::CodexDecoder,
};
use mandor_core::event::CostSource;
use mandor_core::{
    AgentEvent, Decoded, ErrorKind, ExitInfo, StopReason, SummarySource, ToolOutput, classify,
};
use mandor_core::{CliId, TaskKind};

fn fixture(path: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(path);
    std::fs::read(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

fn decode(mut decoder: impl Decoder, bytes: &[u8]) -> (Vec<AgentEvent>, Decoded) {
    let mut events = Vec::new();
    let mut decoded = Decoded::default();
    for line in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        for e in decoder.feed(line) {
            decoded.apply(&e);
            events.push(e);
        }
    }
    (events, decoded)
}

/// A successful tool result with this call id and, if any, output and line count.
fn result(call_id: &str, output: Option<(&str, u32)>) -> AgentEvent {
    AgentEvent::ToolResult {
        ok: true,
        call_id: Some(call_id.into()),
        output: output.map(|(text, lines)| ToolOutput {
            text: text.into(),
            lines,
        }),
    }
}

/// The diffs of the tool calls and file changes, in order.
fn diffs(events: &[AgentEvent]) -> Vec<Option<&str>> {
    events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::ToolCall { diff, .. } | AgentEvent::FileChange { diff, .. } => {
                Some(diff.as_deref())
            }
            _ => None,
        })
        .collect()
}

const EXIT_0: ExitInfo = ExitInfo {
    code: Some(0),
    signal: None,
};

#[test]
fn claude_read_only_ok() {
    let (events, d) = decode(ClaudeDecoder, &fixture("claude/read_only_ok.jsonl"));
    assert_eq!(
        d.session_id.as_deref(),
        Some("5d3c1a0e-7f1b-4f5e-9a51-0c4f0a6b2d11")
    );
    assert_eq!(d.model.as_deref(), Some("claude-sonnet-4-5"));
    assert!(events.iter().any(|e| matches!(
        e,
        AgentEvent::ToolCall { name, detail: Some(p), .. } if name == "Read" && p == "/repo/src/auth.rs"
    )));
    assert!(events.contains(&result("toolu_01", Some(("pub fn login() {}", 1)))));
    assert_eq!(d.usage.input_tokens, Some(1200));
    assert_eq!(d.usage.cache_read_tokens, Some(9000));
    assert_eq!(d.usage.cache_write_tokens, Some(300));
    assert_eq!(d.usage.output_tokens, Some(210));
    assert_eq!(d.usage.cost_usd, Some(0.0123));
    assert_eq!(d.usage.cost_source, CostSource::Reported);

    let c = classify(&d, EXIT_0, StopReason::Exited);
    assert_eq!(c.error, None);
    assert_eq!(c.summary, "src/auth.rs exposes login() and nothing else.");
    assert_eq!(c.summary_source, SummarySource::Block);
}

#[test]
fn claude_model_usage_ok() {
    let (events, d) = decode(ClaudeDecoder, &fixture("claude/model_usage_ok.jsonl"));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::ModelUsage { .. }))
    );
    // The run's total is the sum of its models, subagent included.
    assert_eq!(d.usage.input_tokens, Some(3700));
    assert_eq!(d.usage.output_tokens, Some(310));
    assert_eq!(d.usage.cache_read_tokens, Some(9000));
    assert_eq!(d.usage.cache_write_tokens, Some(300));
    assert!((d.usage.cost_usd.unwrap_or(0.0) - 0.0153).abs() < 1e-9);
    assert_eq!(d.usage.cost_source, CostSource::Reported);

    assert_eq!(d.usage_by_model.len(), 2);
    let haiku = &d.usage_by_model[0];
    assert_eq!(haiku.model, "claude-haiku-4-5");
    assert_eq!(haiku.usage.input_tokens, Some(2500));
    assert_eq!(haiku.usage.output_tokens, Some(100));
    assert_eq!(haiku.usage.cache_read_tokens, Some(0));
    assert_eq!(haiku.usage.cache_write_tokens, Some(0));
    assert!((haiku.usage.cost_usd.unwrap_or(0.0) - 0.0030).abs() < 1e-9);
    let sonnet = &d.usage_by_model[1];
    assert_eq!(sonnet.model, "claude-sonnet-4-5");
    assert_eq!(sonnet.usage.input_tokens, Some(1200));
    assert_eq!(sonnet.usage.output_tokens, Some(210));
    assert_eq!(sonnet.usage.cache_read_tokens, Some(9000));
    assert_eq!(sonnet.usage.cache_write_tokens, Some(300));
    assert!((sonnet.usage.cost_usd.unwrap_or(0.0) - 0.0123).abs() < 1e-9);
}

#[test]
fn claude_without_model_usage_has_no_per_model_rows() {
    for f in ["claude/read_only_ok.jsonl", "claude/real_invalid_key.jsonl"] {
        let (events, d) = decode(ClaudeDecoder, &fixture(f));
        assert!(d.usage_by_model.is_empty(), "{f}");
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AgentEvent::ModelUsage { .. })),
            "{f}"
        );
    }
}

#[test]
fn claude_auth_error_is_worker_error() {
    let (_, d) = decode(ClaudeDecoder, &fixture("claude/auth_error.jsonl"));
    assert!(d.final_is_error);
    let c = classify(&d, EXIT_0, StopReason::Exited);
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::WorkerError);
    assert_eq!(e.message, "Invalid API key");
}

#[test]
fn claude_real_invalid_key_recording() {
    // Real output of Claude Code 2.1.353 with a bad key: exit code 1, is_error result.
    let (events, d) = decode(ClaudeDecoder, &fixture("claude/real_invalid_key.jsonl"));
    assert!(matches!(events.first(), Some(AgentEvent::Started { .. })));
    assert!(d.final_is_error);
    assert_eq!(
        d.final_text.as_deref(),
        Some("Invalid API key \u{b7} Fix external API key")
    );
    assert_eq!(d.usage.cost_usd, Some(0.0));
    let c = classify(
        &d,
        ExitInfo {
            code: Some(1),
            signal: None,
        },
        StopReason::Exited,
    );
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::WorkerExit);
    assert!(e.message.contains("Invalid API key"));
}

#[test]
fn codex_read_only_ok() {
    let (events, d) = decode(
        CodexDecoder::default(),
        &fixture("codex/read_only_ok.jsonl"),
    );
    assert_eq!(
        d.session_id.as_deref(),
        Some("0199a213-81c0-7800-8aa1-bbab2a035a53")
    );
    assert!(events.iter().any(|e| matches!(
        e,
        AgentEvent::ToolCall { name, detail: Some(c), .. } if name == "shell" && c.contains("rg -n login")
    )));
    assert!(events.contains(&result(
        "item_0",
        Some(("src/auth.rs:1:pub fn login() {}", 1))
    )));
    assert_eq!(d.usage.input_tokens, Some(18200));
    assert_eq!(d.usage.cache_read_tokens, Some(12000));
    assert_eq!(d.usage.output_tokens, Some(640));
    assert_eq!(d.usage.reasoning_tokens, Some(210));
    assert_eq!(d.usage.cost_usd, None);
    assert_eq!(d.usage.cost_source, CostSource::Unknown);

    let c = classify(&d, EXIT_0, StopReason::Exited);
    assert_eq!(c.error, None);
    assert_eq!(
        c.summary,
        "The auth module is one function, login(), in src/auth.rs."
    );
}

#[test]
fn codex_turn_failed_reports_the_last_error() {
    let (_, d) = decode(CodexDecoder::default(), &fixture("codex/turn_failed.jsonl"));
    assert_eq!(d.final_text, None);
    // Codex exits non-zero after turn.failed; the message carries the reason.
    let c = classify(
        &d,
        ExitInfo {
            code: Some(1),
            signal: None,
        },
        StopReason::Exited,
    );
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::WorkerExit);
    assert!(
        e.message.contains("exceeded your current quota"),
        "{}",
        e.message
    );
    // Even with exit 0 it is not a success.
    let c = classify(&d, EXIT_0, StopReason::Exited);
    assert_eq!(c.error.map(|e| e.kind), Some(ErrorKind::WorkerError));
}

#[test]
fn claude_limit_reached_is_a_limit_with_the_clis_words() {
    let (_, d) = decode(ClaudeDecoder, &fixture("claude/limit_reached.jsonl"));
    assert!(d.limit_reached);
    let c = classify(
        &d,
        ExitInfo {
            code: Some(1),
            signal: None,
        },
        StopReason::Exited,
    );
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::LimitReached);
    assert!(e.message.contains("resets 4:04pm"), "{}", e.message);
    assert_eq!(e.resets_unix, Some(1_798_362_245));
}

#[test]
fn codex_limit_reached_is_a_limit_with_the_clis_words() {
    let (_, d) = decode(
        CodexDecoder::default(),
        &fixture("codex/limit_reached.jsonl"),
    );
    assert!(d.limit_reached);
    let c = classify(
        &d,
        ExitInfo {
            code: Some(1),
            signal: None,
        },
        StopReason::Exited,
    );
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::LimitReached);
    assert!(e.message.contains("try again at 4:05 PM"), "{}", e.message);
    assert_eq!(e.resets_unix, None);
}

#[test]
fn codex_app_server_limit_is_a_limit_even_with_exit_zero() {
    let spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Review);
    let host = HostEnv::from_pairs([
        ("CODEX_API_KEY", "sk-test"),
        ("MANDOR_CODEX_APP_SERVER", "1"),
    ]);
    let ctx = BuildCtx::new(&host, std::path::Path::new("unused")).interactive(true);
    let mut decoder = CodexAdapter
        .session_decoder(&spec, "Review", &ctx)
        .expect("decoder");
    let mut d = Decoded::default();
    for line in fixture("codex/app_server_limit_reached.jsonl")
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
    {
        for e in decoder.feed(line) {
            d.apply(&e);
        }
    }
    let c = classify(&d, EXIT_0, StopReason::Exited);
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::LimitReached);
    assert!(e.message.contains("try again at 4:05 PM"), "{}", e.message);
    assert_eq!(e.resets_unix, Some(1_798_362_305));
}

#[test]
fn opencode_quota_reached_is_a_limit_with_the_clis_words() {
    let (_, d) = decode(
        OpencodeDecoder::default(),
        &fixture("opencode/quota_reached.jsonl"),
    );
    assert!(d.limit_reached);
    let exit_1 = ExitInfo {
        code: Some(1),
        signal: None,
    };
    let c = classify(&d, exit_1, StopReason::Exited);
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::LimitReached);
    assert_eq!(
        e.message,
        "You exceeded your current quota, please check your plan and billing details."
    );
    assert_eq!(e.resets_unix, None);
}

#[test]
fn opencode_rate_limit_retry_is_a_limit_when_the_idle_limit_stops_it() {
    let (_, d) = decode(
        OpencodeDecoder::default(),
        &fixture("opencode/rate_limit_retry.jsonl"),
    );
    assert!(d.limit_reached);
    let c = classify(&d, EXIT_0, StopReason::TimeoutIdle);
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::LimitReached);
    assert_eq!(e.message, "Rate limit reached for requests");
    assert_eq!(e.resets_unix, Some(1_798_357_288));
}

#[test]
fn every_fixture_line_is_json() {
    for f in [
        "claude/read_only_ok.jsonl",
        "claude/auth_error.jsonl",
        "claude/real_invalid_key.jsonl",
        "claude/limit_reached.jsonl",
        "codex/read_only_ok.jsonl",
        "codex/turn_failed.jsonl",
        "codex/limit_reached.jsonl",
        "codex/app_server_limit_reached.jsonl",
    ] {
        for line in fixture(f).split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            serde_json::from_slice::<serde_json::Value>(line)
                .unwrap_or_else(|e| panic!("{f}: {e}"));
        }
    }
}

#[test]
fn agy_read_only_ok() {
    let (events, d) = decode(AgyDecoder::default(), &fixture("agy/read_only_ok.jsonl"));
    assert_eq!(d.session_id.as_deref(), Some("conv-0001"));
    assert_eq!(d.model.as_deref(), Some("gemini-example"));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::ToolCall { name, .. } if name == "read_file"))
    );
    assert!(events.contains(&result("1", Some(("pub fn login() {}", 1)))));
    assert_eq!(d.usage.input_tokens, Some(30384));
    assert_eq!(d.usage.reasoning_tokens, Some(120));
    assert_eq!(d.usage.cost_usd, None);
    let c = classify(&d, EXIT_0, StopReason::Exited);
    assert!(c.error.is_none(), "{:?}", c.error);
    assert_eq!(c.summary_source, SummarySource::Block);
    assert!(c.summary.contains("login()"));
}

#[test]
fn agy_auth_required_is_an_error() {
    let (_, d) = decode(AgyDecoder::default(), &fixture("agy/auth_required.jsonl"));
    let exit_1 = ExitInfo {
        code: Some(1),
        signal: None,
    };
    let c = classify(&d, exit_1, StopReason::Exited);
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::WorkerExit);
    assert!(
        e.message.contains("authentication required"),
        "{}",
        e.message
    );
    // Exit 0 with the same output is still a worker error.
    let c = classify(&d, EXIT_0, StopReason::Exited);
    assert_eq!(c.error.expect("error").kind, ErrorKind::WorkerError);
}

#[test]
fn opencode_read_only_ok() {
    let (events, d) = decode(
        OpencodeDecoder::default(),
        &fixture("opencode/read_only_ok.jsonl"),
    );
    assert_eq!(d.session_id.as_deref(), Some("ses_0001"));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::ToolCall { name, .. } if name == "read"))
    );
    assert!(events.contains(&result("call_1", Some(("pub fn login() {}", 1)))));
    assert_eq!(d.usage.input_tokens, Some(9120));
    assert_eq!(d.usage.output_tokens, Some(100));
    assert_eq!(d.usage.cache_read_tokens, Some(9000));
    assert_eq!(d.usage.cache_write_tokens, Some(9000));
    assert_eq!(d.usage.cost_source, CostSource::Reported);
    assert!((d.usage.cost_usd.unwrap_or(0.0) - 0.003).abs() < 1e-9);
    let c = classify(&d, EXIT_0, StopReason::Exited);
    assert!(c.error.is_none(), "{:?}", c.error);
    assert_eq!(c.summary_source, SummarySource::Block);
}

#[test]
fn omp_read_only_ok_and_error() {
    let (events, d) = decode(OmpDecoder::default(), &fixture("omp/read_only_ok.jsonl"));
    assert_eq!(d.model.as_deref(), Some("gpt-example"));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AgentEvent::ToolCall { name, .. } if name == "read"))
    );
    assert!(events.contains(&result("tc_1", None)));
    assert_eq!(d.usage.input_tokens, Some(4000));
    assert_eq!(d.usage.cost_usd, Some(0.0048));
    let c = classify(&d, EXIT_0, StopReason::Exited);
    assert!(c.error.is_none(), "{:?}", c.error);
    assert!(c.summary.contains("login()"));

    let (_, d) = decode(OmpDecoder::default(), &fixture("omp/prompt_error.jsonl"));
    let c = classify(&d, EXIT_0, StopReason::Exited);
    let e = c.error.expect("error");
    assert_eq!(e.kind, ErrorKind::WorkerError);
    assert!(e.message.contains("401"), "{}", e.message);
}

#[test]
fn claude_tools_side_by_side_are_paired_by_id() {
    let lines = concat!(
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"a","name":"Bash","input":{"command":"ls"}},{"type":"tool_use","id":"b","name":"mcp__x__y","input":{}}]}}"#,
        "\n",
        r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"b","content":[{"type":"text","text":"one"},{"type":"image","text":"no"},{"type":"text","text":"two"}]}]}}"#,
        "\n",
        r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","content":"\u001b[31msrc\u001b[0m\n"}]}}"#,
    );
    let (events, _) = decode(ClaudeDecoder, lines.as_bytes());
    let ids: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::ToolCall { call_id, .. } => call_id.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(events[2], result("b", Some(("one\ntwo", 2))));
    assert_eq!(events[3], result("a", Some(("src", 1))));
}

#[test]
fn claude_edit_and_write_carry_their_changed_lines() {
    let call = |name: &str, input: serde_json::Value| {
        serde_json::json!({
            "type": "assistant",
            "message": {"content": [{"type": "tool_use", "id": "t", "name": name, "input": input}]}
        })
        .to_string()
    };
    let many: String = (1..=30).map(|n| format!("line {n}\n")).collect();
    let lines = [
        call(
            "Edit",
            serde_json::json!({"file_path": "a", "old_string": "x\r\ny", "new_string": "\u{1b}[1mz\u{1b}[0m\u{7}"}),
        ),
        call(
            "MultiEdit",
            serde_json::json!({"file_path": "a", "edits": [
                {"old_string": "a", "new_string": "b"},
                {"old_string": "c", "new_string": ""},
            ]}),
        ),
        call("Write", serde_json::json!({"file_path": "a", "content": many})),
        call("Write", serde_json::json!({"file_path": "a", "content": "\u{e9}".repeat(9_000)})),
        call("Read", serde_json::json!({"file_path": "a"})),
    ]
    .join("\n");
    let (events, _) = decode(ClaudeDecoder, lines.as_bytes());
    let d = diffs(&events);
    assert_eq!(d[0], Some("-x\n-y\n+z"));
    assert_eq!(d[1], Some("-a\n+b\n-c"));
    let written = d[2].expect("diff");
    assert_eq!(written.lines().count(), 20);
    assert!(written.starts_with("+line 1\n") && written.ends_with("\n+line 20"));
    assert_eq!(d[3].expect("diff").chars().count(), 2_000);
    assert_eq!(d[4], None);
}

#[test]
fn codex_app_server_output_and_diffs() {
    let spec = mandor_core::spec::test_spec(CliId::Codex, TaskKind::Review);
    let host = HostEnv::from_pairs([
        ("CODEX_API_KEY", "sk-test"),
        ("MANDOR_CODEX_APP_SERVER", "1"),
    ]);
    let ctx = BuildCtx::new(&host, std::path::Path::new("unused")).interactive(true);
    let mut decoder = CodexAdapter
        .session_decoder(&spec, "Review", &ctx)
        .expect("decoder");
    let done = |item: serde_json::Value| {
        serde_json::json!({"method": "item/completed", "params": {"item": item}}).to_string()
    };
    let command = done(serde_json::json!({
        "type": "commandExecution", "id": "c1", "exitCode": 0,
        "aggregatedOutput": "a\nb\n"
    }));
    assert_eq!(
        decoder.feed(command.as_bytes()),
        [result("c1", Some(("a\nb", 2)))]
    );
    let silent = done(serde_json::json!({
        "type": "commandExecution", "id": "c2", "exitCode": 0, "aggregatedOutput": null
    }));
    assert_eq!(decoder.feed(silent.as_bytes()), [result("c2", None)]);
    let change = done(
        serde_json::json!({"type": "fileChange", "id": "f", "changes": [
            {"path": "a", "kind": {"type": "update"}, "diff": "@@ -1 +1 @@\n-old\n+new\n"},
            {"path": "b", "kind": {"type": "add"}, "diff": "fresh\n"},
            {"path": "c", "kind": {"type": "delete"}, "diff": "gone\n"},
            {"path": "d", "kind": {"type": "update"}, "diff": null},
        ]}),
    );
    let events = decoder.feed(change.as_bytes());
    assert_eq!(
        diffs(&events),
        [
            Some("@@ -1 +1 @@\n-old\n+new"),
            Some("+fresh"),
            Some("-gone"),
            None
        ]
    );
}

/// The ids of the pieces of streamed messages, in order.
fn parts(events: &[AgentEvent]) -> Vec<Option<&str>> {
    events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::Message { part_of, .. } => Some(part_of.as_deref()),
            _ => None,
        })
        .collect()
}

#[test]
fn pieces_of_one_message_carry_one_id() {
    let (events, _) = decode(
        OpencodeDecoder::default(),
        &fixture("opencode/read_only_ok.jsonl"),
    );
    assert_eq!(parts(&events), [Some("msg_2"), Some("msg_2")]);

    let (events, _) = decode(AgyDecoder::default(), &fixture("agy/read_only_ok.jsonl"));
    assert_eq!(parts(&events), [Some("0"), Some("0")]);
    let step = |state: &str, text: &str| {
        serde_json::json!({"event": "step_update", "step_update": {
            "step_type": "agent_response", "state": state, "text_delta": text,
        }})
        .to_string()
    };
    let lines = [step("ACTIVE", "a"), step("DONE", "b"), step("ACTIVE", "c")].join("\n");
    let (events, _) = decode(AgyDecoder::default(), lines.as_bytes());
    assert_eq!(parts(&events), [Some("0"), Some("0"), Some("1")]);
}
