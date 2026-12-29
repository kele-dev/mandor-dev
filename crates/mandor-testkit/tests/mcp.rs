//! The MCP server end to end, over an in-memory transport, with fake worker CLIs on PATH.
//!
//! The v0.1 pass condition is that Claude Code and Codex can ask each other for a review
//! through `mandor mcp`. Real CLIs need paid API keys, so here both directions run against
//! fake `claude` and `codex` binaries that print recorded output.

use std::path::PathBuf;
use std::time::Duration;

use mandor_adapters::HostEnv;
use mandor_mcp::MandorServer;
use mandor_runner::Runner;
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{RoleClient, RunningService};
use serde_json::{Value, json};

struct Env {
    bin: tempfile::TempDir,
    _data: tempfile::TempDir,
    work: tempfile::TempDir,
    vars: Vec<(String, String)>,
}

fn fixture(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(path)
}

impl Env {
    fn new() -> Self {
        let bin = tempfile::tempdir().expect("tempdir");
        let data = tempfile::tempdir().expect("tempdir");
        let work = tempfile::tempdir().expect("tempdir");
        let mut vars = vec![
            (
                "PATH".to_string(),
                bin.path().to_string_lossy().into_owned(),
            ),
            (
                "MANDOR_DATA_DIR".to_string(),
                data.path().to_string_lossy().into_owned(),
            ),
            ("ANTHROPIC_API_KEY".to_string(), "sk-ant-test".to_string()),
            ("CODEX_API_KEY".to_string(), "sk-codex-test".to_string()),
        ];
        let process = HostEnv::from_process();
        for name in [
            "SystemRoot",
            "PATHEXT",
            "TEMP",
            "TMP",
            "USERPROFILE",
            "HOME",
        ] {
            if let Some(v) = process.get(name) {
                vars.push((name.to_string(), v.to_string()));
            }
        }
        Self {
            bin,
            _data: data,
            work,
            vars,
        }
    }

    fn install(&self, name: &str, fixture_file: Option<&str>, exit_code: i32, hang: bool) {
        let src = PathBuf::from(env!("CARGO_BIN_EXE_fakecli"));
        let dst = self
            .bin
            .path()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(&src, &dst).expect("copy fakecli");
        let config = json!({
            "fixture": fixture_file.map(|f| fixture(f).to_string_lossy().into_owned()),
            "exit_code": exit_code,
            "hang": hang,
        });
        std::fs::write(
            self.bin.path().join(format!("{name}.fake.json")),
            config.to_string(),
        )
        .expect("write config");
    }

    async fn connect(
        &self,
        extra: &[(&str, &str)],
    ) -> (MandorServer, RunningService<RoleClient, ()>) {
        let mut vars = self.vars.clone();
        vars.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        let runner = Runner::new(HostEnv::from_pairs(vars));
        let server = MandorServer::new(runner, self.work.path().to_path_buf());
        let (server_io, client_io) = tokio::io::duplex(64 * 1024);
        let s = server.clone();
        tokio::spawn(async move {
            if let Ok(running) = s.serve(server_io).await {
                let _ = running.waiting().await;
            }
        });
        let client = ().serve(client_io).await.expect("client");
        (server, client)
    }
}

async fn call(
    client: &RunningService<RoleClient, ()>,
    tool: &'static str,
    args: Value,
) -> CallToolResult {
    client
        .call_tool(
            CallToolRequestParams::new(tool)
                .with_arguments(args.as_object().cloned().unwrap_or_default()),
        )
        .await
        .expect("tool call")
}

fn structured(r: &CallToolResult) -> Value {
    r.structured_content.clone().expect("structured content")
}

fn text(r: &CallToolResult) -> String {
    r.content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lists_ten_tools() {
    let env = Env::new();
    let (_server, client) = env.connect(&[]).await;
    let mut names: Vec<String> = client
        .list_all_tools()
        .await
        .expect("tools")
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "mandor_apply",
            "mandor_cancel",
            "mandor_context",
            "mandor_delegate",
            "mandor_discard",
            "mandor_fanout",
            "mandor_note",
            "mandor_reply",
            "mandor_result",
            "mandor_workers"
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_and_codex_review_each_other() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;

    // Claude Code as the main CLI asks Codex for a review...
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "Review the auth module", "kind": "review", "worker": "codex" }),
    )
    .await;
    assert_ne!(r.is_error, Some(true), "{}", text(&r));
    let v = structured(&r);
    assert_eq!(v["done"], true, "{v}");
    assert_eq!(v["status"], "ok", "{v}");
    assert_eq!(v["result"]["worker"], "codex");
    assert!(!v["result"]["summary"].as_str().unwrap_or("").is_empty());
    assert!(text(&r).contains("<worker-summary>"), "{}", text(&r));

    // ...and Codex as the main CLI asks Claude Code for one.
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "Review the parser", "kind": "review", "worker": "claude" }),
    )
    .await;
    let v = structured(&r);
    assert_eq!(v["status"], "ok", "{v}");
    assert_eq!(v["result"]["worker"], "claude");
    assert_eq!(v["result"]["auth_mode"], "api_key");

    // The result can be read again by id.
    let id = v["task_id"].as_str().expect("id").to_string();
    let again = structured(&call(&client, "mandor_result", json!({ "task_id": id })).await);
    assert_eq!(again["status"], "ok");
    assert_eq!(again["result"]["task_id"], id.as_str());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_main_cli_gets_no_tool_output_or_diff() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    for worker in ["claude", "codex"] {
        let done = call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": worker }),
        )
        .await;
        let id = structured(&done)["task_id"].clone();
        let read = call(&client, "mandor_result", json!({ "task_id": id })).await;
        for result in [done, read] {
            let sent = serde_json::to_string(&result).expect("serialize");
            // Both fixtures hold this line only in what their tool printed.
            assert!(!sent.contains("pub fn login()"), "{sent}");
            let v = structured(&result);
            assert_eq!(v["status"], "ok", "{v}");
            assert!(v["result"].get("output").is_none(), "{v}");
            assert!(v["result"].get("diff").is_none(), "{v}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn empty_output_is_a_failure() {
    let env = Env::new();
    env.install("codex", None, 0, false);
    let (_server, client) = env.connect(&[]).await;
    let v = structured(
        &call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": "codex" }),
        )
        .await,
    );
    assert_eq!(v["status"], "failed", "{v}");
    assert_eq!(v["result"]["error"]["kind"], "empty_output");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hanging_worker_is_stopped_by_the_idle_limit() {
    let env = Env::new();
    env.install("codex", None, 0, true);
    let (_server, client) = env.connect(&[]).await;
    let v = structured(
        &call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": "codex",
                    "idle_timeout_secs": 1, "wait_secs": 0 }),
        )
        .await,
    );
    assert_eq!(v["done"], false, "{v}");
    let id = v["task_id"].as_str().expect("id").to_string();
    let v = structured(
        &call(
            &client,
            "mandor_result",
            json!({ "task_id": id, "wait_secs": 60 }),
        )
        .await,
    );
    assert_eq!(v["status"], "timeout", "{v}");
    assert_eq!(v["result"]["error"]["kind"], "timeout_idle");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel_stops_a_running_task() {
    let env = Env::new();
    env.install("codex", None, 0, true);
    let (_server, client) = env.connect(&[]).await;
    let v = structured(
        &call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": "codex", "wait_secs": 1 }),
        )
        .await,
    );
    let id = v["task_id"].as_str().expect("id").to_string();
    let c = structured(&call(&client, "mandor_cancel", json!({ "task_id": id })).await);
    assert_eq!(c["cancelled"], true, "{c}");
    assert_eq!(c["status"], "cancelled", "{c}");
}

/// The spec.json that a task wrote, found anywhere under the data folder.
fn find_spec(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_spec(&path) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|n| n == "spec.json") {
            return Some(path);
        }
    }
    None
}

/// Runs one edit task through MCP and returns the limits its spec.json recorded.
async fn edit_limits(env: &Env, extra: Value) -> Value {
    let repo = env.work.path();
    for args in [
        vec!["init", "-q"],
        vec![
            "-c",
            "user.name=Mandor Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-q",
            "-m",
            "first",
        ],
    ] {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(&args)
            .status()
            .expect("git on PATH for the tests");
        assert!(status.success(), "git {args:?}");
    }
    env.install("codex", None, 0, false);
    let (_server, client) = env.connect(&[]).await;
    let mut input =
        json!({ "goal": "Change a.txt", "kind": "edit", "worker": "codex", "wait_secs": 60 });
    input
        .as_object_mut()
        .expect("object")
        .extend(extra.as_object().expect("object").clone());
    let v = structured(&call(&client, "mandor_delegate", input).await);
    assert!(v["task_id"].is_string(), "{v}");
    let spec = read_json_value(&find_spec(env._data.path()).expect("spec.json"));
    spec["timeouts"].clone()
}

fn read_json_value(path: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_without_time_limits_takes_the_edit_defaults() {
    let env = Env::new();
    let t = edit_limits(&env, json!({})).await;
    assert_eq!(t["total_ms"], 3_600_000, "{t}");
    assert_eq!(t["idle_ms"], 600_000, "{t}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn edit_given_time_limits_win_over_the_kind() {
    let env = Env::new();
    let t = edit_limits(
        &env,
        json!({ "timeout_secs": 120, "idle_timeout_secs": 30 }),
    )
    .await;
    assert_eq!(t["total_ms"], 120_000, "{t}");
    assert_eq!(t["idle_ms"], 30_000, "{t}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bad_input_is_a_tool_error() {
    let env = Env::new();
    let (_server, client) = env.connect(&[]).await;
    let r = call(&client, "mandor_result", json!({ "task_id": "nope" })).await;
    assert_eq!(r.is_error, Some(true));
    let r = call(
        &client,
        "mandor_result",
        json!({ "task_id": "01JG7Q2M8Z3V5W9K4T6R1B0C2D" }),
    )
    .await;
    assert_eq!(r.is_error, Some(true));
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "x", "kind": "review", "worker": "codex", "cwd": "relative/dir" }),
    )
    .await;
    assert_eq!(r.is_error, Some(true), "{}", text(&r));
    // "auto" is a worker now: with no CLI installed the catalog has nobody to pick, so the
    // call is a tool error (no_worker).
    let auto = client
        .call_tool(
            CallToolRequestParams::new("mandor_delegate").with_arguments(
                json!({ "goal": "x", "kind": "review", "worker": "auto" })
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            ),
        )
        .await;
    assert!(
        auto.is_err() || auto.as_ref().is_ok_and(|r| r.is_error == Some(true)),
        "{auto:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_inside_a_worker_refuses_to_delegate() {
    let env = Env::new();
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[("MANDOR_DEPTH", "1")]).await;
    let v = structured(
        &call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": "codex" }),
        )
        .await,
    );
    assert_eq!(v["status"], "denied", "{v}");
    assert_eq!(v["result"]["error"]["kind"], "recursion");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn subscription_for_claude_is_denied_through_mcp_too() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let v = structured(
        &call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": "claude", "auth": "subscription" }),
        )
        .await,
    );
    assert_eq!(v["status"], "denied", "{v}");
    assert_eq!(v["result"]["error"]["kind"], "tos_denied");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workers_tool_reports_every_cli() {
    let env = Env::new();
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let r = call(&client, "mandor_workers", json!({})).await;
    let v = structured(&r);
    assert_eq!(v["workers"].as_array().map(Vec::len), Some(5), "{v}");
    assert!(
        text(&r).contains("codex (Codex CLI): installed"),
        "{}",
        text(&r)
    );
    assert!(!r.content.iter().any(|c| {
        c.as_text()
            .is_some_and(|t| t.text.contains("sk-codex-test"))
    }));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_cancels_running_tasks() {
    let env = Env::new();
    env.install("codex", None, 0, true);
    let (server, client) = env.connect(&[]).await;
    let v = structured(
        &call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": "codex", "wait_secs": 0 }),
        )
        .await,
    );
    let id = v["task_id"].as_str().expect("id").to_string();
    tokio::time::timeout(Duration::from_secs(60), server.shutdown())
        .await
        .expect("shutdown in time");
    let v = structured(&call(&client, "mandor_result", json!({ "task_id": id })).await);
    assert_eq!(v["status"], "cancelled", "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_cli_does_a_review_through_mcp() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    env.install("agy", Some("agy/read_only_ok.jsonl"), 0, false);
    env.install("opencode", Some("opencode/read_only_ok.jsonl"), 0, false);
    env.install("omp", Some("omp/read_only_ok.jsonl"), 0, false);
    let cfg = env.bin.path().join("omp.fake.json");
    let mut v: Value =
        serde_json::from_str(&std::fs::read_to_string(&cfg).expect("read")).expect("json");
    v["stdin_mode"] = Value::from("first_line");
    std::fs::write(&cfg, v.to_string()).expect("write");

    let (_server, client) = env
        .connect(&[
            ("MANDOR_EXPERIMENTAL", "all"),
            ("OPENAI_API_KEY", "sk-openai"),
        ])
        .await;
    let cases = [
        json!({ "worker": "claude" }),
        json!({ "worker": "codex" }),
        json!({ "worker": "agy", "auth": "subscription" }),
        json!({ "worker": "opencode", "model": "anthropic/claude-x" }),
        json!({ "worker": "omp", "model": "openai/gpt-x", "idle_timeout_secs": 10 }),
    ];
    for case in cases {
        let mut args = case.clone();
        args["goal"] = Value::from("Review the auth module");
        args["kind"] = Value::from("review");
        let v = structured(&call(&client, "mandor_delegate", args).await);
        assert_eq!(v["status"], "ok", "{case}: {v}");
        assert!(
            v["result"]["summary"]
                .as_str()
                .is_some_and(|s| s.contains("login()")),
            "{case}: {v}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn experimental_workers_stay_off_without_the_variable() {
    let env = Env::new();
    env.install("opencode", Some("opencode/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let v = structured(
        &call(
            &client,
            "mandor_delegate",
            json!({ "goal": "Review", "kind": "review", "worker": "opencode", "model": "anthropic/x" }),
        )
        .await,
    );
    assert_eq!(v["status"], "unavailable", "{v}");
    assert_eq!(v["result"]["error"]["kind"], "adapter_disabled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_delegate_without_worker_runs_the_catalog_worker() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "Explain the auth module", "kind": "explore" }),
    )
    .await;
    assert_ne!(r.is_error, Some(true), "{}", text(&r));
    let v = structured(&r);
    assert_eq!(v["status"], "ok", "{v}");
    assert_eq!(v["result"]["worker"], "claude", "{v}");
    assert_eq!(v["result"]["route"]["worker"], "claude-haiku", "{v}");
    assert!(
        text(&r).contains("(auto: claude-haiku, tier 1, "),
        "{}",
        text(&r)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auto_with_model_or_auth_is_a_tool_error() {
    let env = Env::new();
    let (_server, client) = env.connect(&[]).await;
    for args in [
        json!({ "goal": "x", "kind": "review", "model": "sonnet" }),
        json!({ "goal": "x", "kind": "review", "worker": "auto", "auth": "subscription" }),
    ] {
        let r = call(&client, "mandor_delegate", args.clone()).await;
        assert_eq!(r.is_error, Some(true), "{args}: {}", text(&r));
        let v = structured(&r);
        assert_eq!(v["error"]["kind"], "usage", "{args}: {v}");
        assert!(
            text(&r).contains(
                "model and auth need a named worker; with auto they come from the catalog"
            ),
            "{args}: {}",
            text(&r)
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auto_without_an_installed_cli_is_no_worker() {
    let env = Env::new();
    let (_server, client) = env.connect(&[]).await;
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "x", "kind": "review" }),
    )
    .await;
    assert_eq!(r.is_error, Some(true), "{}", text(&r));
    assert_eq!(structured(&r)["error"]["kind"], "no_worker");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auto_inside_a_worker_is_a_recursion_error() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[("MANDOR_DEPTH", "1")]).await;
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "x", "kind": "review" }),
    )
    .await;
    assert_eq!(r.is_error, Some(true), "{}", text(&r));
    assert_eq!(structured(&r)["error"]["kind"], "recursion");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fanout_of_two_auto_tasks_runs_both() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let r = call(
        &client,
        "mandor_fanout",
        json!({ "tasks": [
            { "goal": "Review the auth module", "kind": "review" },
            { "goal": "Review the parser", "kind": "review", "worker": "auto" }
        ] }),
    )
    .await;
    assert_ne!(r.is_error, Some(true), "{}", text(&r));
    let v = structured(&r);
    let tasks = v["tasks"].as_array().cloned().unwrap_or_default();
    assert_eq!(tasks.len(), 2, "{v}");
    for t in &tasks {
        assert_eq!(t["status"], "ok", "{t}");
        assert_eq!(t["result"]["worker"], "claude", "{t}");
        assert!(t["result"]["route"]["worker"].is_string(), "{t}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workers_tool_reports_the_catalog_for_auto() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let r = call(&client, "mandor_workers", json!({})).await;
    assert!(
        text(&r).contains("Catalog for auto: claude-haiku ready"),
        "{}",
        text(&r)
    );
    assert!(
        structured(&r)["catalog"]["workers"]
            .as_array()
            .is_some_and(|w| !w.is_empty()),
        "{}",
        structured(&r)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_delegate_without_worker_shows_every_run() {
    let env = Env::new();
    std::fs::write(
        env._data.path().join(mandor_core::catalog::CONFIG_FILE),
        r#"
[router.min_tier]
explore = 1

[[workers]]
id = "claude-cheap"
cli = "claude"
model = "haiku"
tier = 1
good_at = ["explore"]

[[workers]]
id = "codex-strong"
cli = "codex"
tier = 2
good_at = ["explore"]
"#,
    )
    .expect("write config.toml");
    env.install("claude", None, 1, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "Explain the auth module", "kind": "explore" }),
    )
    .await;
    assert_ne!(r.is_error, Some(true), "{}", text(&r));
    let v = structured(&r);
    assert_eq!(v["status"], "ok", "{v}");
    let attempts = v["result"]["attempts"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(attempts.len(), 2, "{v}");
    assert_eq!(attempts[0]["worker"], "claude-cheap", "{v}");
    assert_eq!(attempts[0]["error"]["kind"], "worker_exit", "{v}");
    assert_eq!(attempts[1]["worker"], "codex-strong", "{v}");
    assert!(attempts[1]["error"].is_null(), "{v}");
    let t = text(&r);
    assert!(
        t.contains("Run 1: claude-cheap (tier 1): worker_exit."),
        "{t}"
    );
    assert!(t.contains("Run 2: codex-strong (tier 2): ok."), "{t}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_budget_of_zero_is_a_usage_error_and_starts_no_task() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let (_server, client) = env.connect(&[]).await;
    let r = call(
        &client,
        "mandor_delegate",
        json!({ "goal": "Explain the auth module", "kind": "explore", "worker": "claude", "budget_usd": 0 }),
    )
    .await;
    assert_eq!(r.is_error, Some(true), "{}", text(&r));
    assert_eq!(structured(&r)["error"]["kind"], "usage", "{}", text(&r));
    assert!(
        text(&r).contains("budget must be more than 0"),
        "{}",
        text(&r)
    );
    // The fake CLI writes this on every start.
    assert!(!env.bin.path().join("claude.record.json").exists());
}
