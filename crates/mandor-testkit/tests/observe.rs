//! `Runner::execute_observed`: the desktop app shows a task live from these events.

use std::path::PathBuf;

use mandor_adapters::HostEnv;
use mandor_core::{
    AgentEvent, ApprovalAnswer, ApprovalDecision, AuthMode, CliId, RunStatus, TaskKind, Timeouts,
};
use mandor_runner::{LiveInput, Runner, TaskRequest};
use mandor_store::Origin;
use serde_json::json;

fn fixture(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(path)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn events_reach_the_observer_and_the_result() {
    let bin = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let work = tempfile::tempdir().expect("tempdir");

    let dst = bin
        .path()
        .join(format!("codex{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_fakecli"), &dst).expect("copy fakecli");
    let config = json!({
        "fixture": fixture("codex/read_only_ok.jsonl").to_string_lossy(),
        "exit_code": 0,
        "hang": false,
    });
    std::fs::write(bin.path().join("codex.fake.json"), config.to_string()).expect("config");

    let mut vars = vec![
        (
            "PATH".to_string(),
            bin.path().to_string_lossy().into_owned(),
        ),
        (
            "MANDOR_DATA_DIR".to_string(),
            data.path().to_string_lossy().into_owned(),
        ),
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
    let runner = Runner::new(HostEnv::from_pairs(vars));

    let task = runner.prepare(TaskRequest {
        goal: "Review the README".into(),
        kind: TaskKind::Review,
        cli: CliId::Codex,
        model: None,
        effort: None,
        auth: AuthMode::ApiKey,
        cwd: Some(work.path().to_path_buf()),
        timeouts: Timeouts::default(),
        origin: Origin::App,
        allow_experimental: false,
        scope: vec![],
        accept: None,
        apply: mandor_core::ApplyMode::Auto,
        setup: None,
        route: None,
        spending: Default::default(),
        budget_usd: None,
        context: vec![],
        role: None,
        provider: None,
    });
    let id = task.task_id().to_string();

    let mut seen = Vec::new();
    let fin = runner
        .execute_observed(task, std::future::pending(), |e| seen.push(e.clone()))
        .await;

    assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    assert!(!seen.is_empty());
    assert!(
        seen.iter().any(|e| matches!(e, AgentEvent::Final { .. }))
            || seen.iter().any(|e| matches!(e, AgentEvent::Message { .. })),
        "{seen:?}"
    );
    assert_eq!(runner.task_row(&id).expect("row").origin, "app");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_approval_waits_for_the_answer_from_the_app() {
    let bin = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let work = tempfile::tempdir().expect("tempdir");
    let dst = bin
        .path()
        .join(format!("codex{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_fakecli"), &dst).expect("copy fakecli");
    let config = json!({
        "fixture": fixture("codex/app_server_ok.jsonl").to_string_lossy(),
        "stdin_mode": "codex_app_server",
        "approval": "npm test",
    });
    std::fs::write(bin.path().join("codex.fake.json"), config.to_string()).expect("config");

    let mut vars = vec![
        (
            "PATH".to_string(),
            bin.path().to_string_lossy().into_owned(),
        ),
        (
            "MANDOR_DATA_DIR".to_string(),
            data.path().to_string_lossy().into_owned(),
        ),
        ("CODEX_API_KEY".to_string(), "sk-codex-test".to_string()),
        ("MANDOR_CODEX_APP_SERVER".to_string(), "1".to_string()),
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
    let runner = Runner::new(HostEnv::from_pairs(vars));
    let mut task = runner.prepare(TaskRequest {
        goal: "Review the README".into(),
        kind: TaskKind::Review,
        cli: CliId::Codex,
        model: None,
        effort: None,
        auth: AuthMode::ApiKey,
        cwd: Some(work.path().to_path_buf()),
        // A short idle limit: waiting for the user must not count as idle.
        timeouts: Timeouts {
            idle_ms: 300,
            ..Timeouts::default()
        },
        origin: Origin::App,
        allow_experimental: false,
        scope: vec![],
        accept: None,
        apply: mandor_core::ApplyMode::Auto,
        setup: None,
        route: None,
        spending: Default::default(),
        budget_usd: None,
        context: vec![],
        role: None,
        provider: None,
    });
    let answers = task.live_input();

    let mut seen = Vec::new();
    let fin = runner
        .execute_observed(task, std::future::pending(), |e| {
            if let AgentEvent::ApprovalRequest { approval_id, .. } = e {
                // Answer later than the idle limit, like a person would.
                let answers = answers.clone();
                let approval_id = approval_id.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    let _ = answers.send(LiveInput::Approval(ApprovalAnswer {
                        approval_id,
                        decision: ApprovalDecision::Accept,
                    }));
                });
            }
            seen.push(e.clone());
        })
        .await;

    assert_eq!(
        fin.result.status,
        RunStatus::Ok,
        "{:?} {seen:?}",
        fin.result.error
    );
    assert!(seen.iter().any(|e| matches!(
        e,
        AgentEvent::ApprovalRequest { command: Some(c), .. } if c == "npm test"
    )));
    assert!(seen.contains(&AgentEvent::ApprovalResolved {
        approval_id: "ap1".into(),
        decision: Some(ApprovalDecision::Accept),
    }));
    let record: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(bin.path().join("codex.record.json")).expect("record"),
    )
    .expect("json");
    assert_eq!(record["decision"], "accept");
    assert_eq!(record["thread_params"]["approvalPolicy"], "on-request");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_reaches_the_running_turn() {
    let bin = tempfile::tempdir().expect("tempdir");
    let data = tempfile::tempdir().expect("tempdir");
    let work = tempfile::tempdir().expect("tempdir");
    let dst = bin
        .path()
        .join(format!("codex{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(env!("CARGO_BIN_EXE_fakecli"), &dst).expect("copy fakecli");
    // The approval keeps the turn open long enough to steer it.
    let config = json!({
        "fixture": fixture("codex/app_server_ok.jsonl").to_string_lossy(),
        "stdin_mode": "codex_app_server",
        "approval": "npm test",
    });
    std::fs::write(bin.path().join("codex.fake.json"), config.to_string()).expect("config");
    let mut vars = vec![
        (
            "PATH".to_string(),
            bin.path().to_string_lossy().into_owned(),
        ),
        (
            "MANDOR_DATA_DIR".to_string(),
            data.path().to_string_lossy().into_owned(),
        ),
        ("CODEX_API_KEY".to_string(), "sk-codex-test".to_string()),
        ("MANDOR_CODEX_APP_SERVER".to_string(), "1".to_string()),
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
    let runner = Runner::new(HostEnv::from_pairs(vars));
    let mut task = runner.prepare(TaskRequest {
        goal: "Review the README".into(),
        kind: TaskKind::Review,
        cli: CliId::Codex,
        model: None,
        effort: None,
        auth: AuthMode::ApiKey,
        cwd: Some(work.path().to_path_buf()),
        timeouts: Timeouts::default(),
        origin: Origin::App,
        allow_experimental: false,
        scope: vec![],
        accept: None,
        apply: mandor_core::ApplyMode::Auto,
        setup: None,
        route: None,
        spending: Default::default(),
        budget_usd: None,
        context: vec![],
        role: None,
        provider: None,
    });
    let input = task.live_input();
    let (took_tx, took_rx) = std::sync::mpsc::channel::<bool>();

    let mut seen = Vec::new();
    let fin = runner
        .execute_observed(task, std::future::pending(), |e| {
            if let AgentEvent::ApprovalRequest { approval_id, .. } = e {
                let input = input.clone();
                let approval_id = approval_id.clone();
                let took_tx = took_tx.clone();
                tokio::spawn(async move {
                    let (reply, answer) = tokio::sync::oneshot::channel();
                    let _ = input.send(LiveInput::Steer {
                        text: "pakai tabel yang sudah ada".into(),
                        reply,
                    });
                    let _ = took_tx.send(answer.await.unwrap_or(false));
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    let _ = input.send(LiveInput::Approval(ApprovalAnswer {
                        approval_id,
                        decision: ApprovalDecision::Decline,
                    }));
                });
            }
            seen.push(e.clone());
        })
        .await;

    assert_eq!(
        fin.result.status,
        RunStatus::Ok,
        "{:?} {seen:?}",
        fin.result.error
    );
    assert_eq!(took_rx.recv().ok(), Some(true));
    assert!(seen.contains(&AgentEvent::Steered {
        text: "pakai tabel yang sudah ada".into(),
        accepted: true,
        message: None,
    }));
    let record: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(bin.path().join("codex.record.json")).expect("record"),
    )
    .expect("json");
    assert_eq!(record["steers"][0], "pakai tabel yang sudah ada");
    assert_eq!(record["decision"], "decline");
}
