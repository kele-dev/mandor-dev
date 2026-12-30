//! `mandor run` end to end, with fake `claude` and `codex` binaries on PATH.

use std::path::{Path, PathBuf};

use mandor_adapters::HostEnv;
use serde_json::Value;

struct Env {
    bin: tempfile::TempDir,
    data: tempfile::TempDir,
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
        // Only the fake CLIs are on PATH, so a real claude or codex is never started.
        let mut vars = vec![
            (
                "PATH".to_string(),
                bin.path().to_string_lossy().into_owned(),
            ),
            (
                "MANDOR_DATA_DIR".to_string(),
                data.path().to_string_lossy().into_owned(),
            ),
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
            data,
            work,
            vars,
        }
    }

    fn set(&mut self, k: &str, v: &str) -> &mut Self {
        self.vars.push((k.into(), v.into()));
        self
    }

    /// Installs the fake CLI as `name`, printing `fixture` and exiting with `exit_code`.
    fn install(&self, name: &str, fixture_file: Option<&str>, exit_code: i32, hang: bool) {
        self.install_with(name, fixture_file, exit_code, hang, serde_json::json!({}));
    }

    fn install_with(
        &self,
        name: &str,
        fixture_file: Option<&str>,
        exit_code: i32,
        hang: bool,
        extra: Value,
    ) {
        let src = PathBuf::from(env!("CARGO_BIN_EXE_fakecli"));
        let dst = self
            .bin
            .path()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(&src, &dst).expect("copy fakecli");
        let mut config = serde_json::json!({
            "fixture": fixture_file.map(|f| fixture(f).to_string_lossy().into_owned()),
            "exit_code": exit_code,
            "hang": hang,
        });
        if let (Some(dst), Some(extra)) = (config.as_object_mut(), extra.as_object()) {
            for (k, v) in extra {
                dst.insert(k.clone(), v.clone());
            }
        }
        std::fs::write(
            self.bin.path().join(format!("{name}.fake.json")),
            config.to_string(),
        )
        .expect("write config");
    }

    fn record(&self, name: &str) -> Value {
        let text = std::fs::read_to_string(self.bin.path().join(format!("{name}.record.json")))
            .expect("the fake CLI did not run");
        serde_json::from_str(&text).expect("record json")
    }

    fn run(&self, extra: &[&str], stdin: &str) -> Run {
        let mut args: Vec<std::ffi::OsString> = vec!["mandor".into(), "run".into()];
        args.push("-C".into());
        args.push(self.work.path().into());
        args.extend(extra.iter().map(Into::into));
        let mut input = stdin.as_bytes();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = mandor_cli::main_with(
            args,
            HostEnv::from_pairs(self.vars.clone()),
            &mut input,
            &mut out,
            &mut err,
        );
        Run {
            code,
            stdout: String::from_utf8_lossy(&out).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
        }
    }

    /// Runs any `mandor` subcommand with this environment.
    fn cmd(&self, argv: &[&str]) -> Run {
        let mut args: Vec<std::ffi::OsString> = vec!["mandor".into()];
        args.extend(argv.iter().map(Into::into));
        let mut input: &[u8] = &[];
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = mandor_cli::main_with(
            args,
            HostEnv::from_pairs(self.vars.clone()),
            &mut input,
            &mut out,
            &mut err,
        );
        Run {
            code,
            stdout: String::from_utf8_lossy(&out).into_owned(),
            stderr: String::from_utf8_lossy(&err).into_owned(),
        }
    }

    fn only_run_dir(&self) -> PathBuf {
        let runs = self.data.path().join(mandor_cli::RUNS_DIR);
        let mut dirs: Vec<_> = std::fs::read_dir(&runs)
            .expect("runs dir")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .collect();
        assert_eq!(dirs.len(), 1, "{dirs:?}");
        dirs.remove(0)
    }
}

#[derive(Debug)]
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|e| panic!("{e}: {self:?}"))
    }
}

fn names(record: &Value) -> Vec<String> {
    record["env_names"]
        .as_array()
        .expect("env_names")
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}

fn args(record: &Value) -> Vec<String> {
    record["args"]
        .as_array()
        .expect("args")
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json")
}

#[test]
fn claude_read_only_task_succeeds_with_api_key_only() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test")
        .set("CLAUDE_CODE_OAUTH_TOKEN", "oauth-must-not-pass")
        .set("ANTHROPIC_AUTH_TOKEN", "must-not-pass")
        .set("OPENAI_API_KEY", "other-cli-key");
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);

    let r = env.run(
        &["--cli", "claude", "--kind", "review", "Jelaskan modul auth"],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(
        r.stdout.trim(),
        "src/auth.rs exposes login() and nothing else."
    );
    assert!(
        r.stderr.starts_with("mandor: ok, claude with api_key"),
        "{}",
        r.stderr
    );

    let rec = env.record("claude");
    let a = args(&rec);
    assert_eq!(&a[..2], ["--bare", "-p"]);
    assert!(a.windows(2).any(|w| w == ["--permission-mode", "dontAsk"]));
    assert!(a.windows(2).any(|w| w == ["--setting-sources", "user"]));
    assert!(
        a.iter().all(|x| !x.contains("Jelaskan")),
        "prompt leaked into args: {a:?}"
    );
    assert!(
        rec["stdin"]
            .as_str()
            .expect("stdin")
            .contains("<<<GOAL\nJelaskan modul auth\nGOAL>>>")
    );

    let n = names(&rec);
    assert!(n.contains(&"ANTHROPIC_API_KEY".to_string()), "{n:?}");
    assert!(n.contains(&"MANDOR_DEPTH".to_string()), "{n:?}");
    for secret in [
        "CLAUDE_CODE_OAUTH_TOKEN",
        "ANTHROPIC_AUTH_TOKEN",
        "OPENAI_API_KEY",
        "MANDOR_DATA_DIR",
    ] {
        assert!(
            !n.contains(&secret.to_string()),
            "{secret} reached the worker: {n:?}"
        );
    }

    let dir = env.only_run_dir();
    for f in [
        "spec.json",
        "prompt.txt",
        "events.jsonl",
        "stderr.log",
        "result.json",
    ] {
        assert!(dir.join(f).is_file(), "missing {f}");
    }
    let spec = read_json(&dir.join("spec.json"));
    assert_eq!(spec["schema"], "mandor.spec/v0");
    assert_eq!(spec["prompt_version"], "mandor.prompt/v0");
    let result = read_json(&dir.join("result.json"));
    assert_eq!(result["status"], "ok");
    assert_eq!(result["summary_source"], "block");
    assert_eq!(result["usage"]["cost_usd"], 0.0123);
    assert_eq!(result["exit"]["code"], 0);
    let events = std::fs::read_to_string(dir.join("events.jsonl")).expect("events");
    assert_eq!(events.lines().count(), 5);
}

#[test]
fn json_flag_prints_result_json() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "claude", "--json", "--model", "sonnet", "x"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    assert_eq!(v["schema"], "mandor.result/v0");
    assert_eq!(v["status"], "ok");
    assert_eq!(v["model"], "sonnet");
    assert_eq!(v["error"], Value::Null);
    assert_eq!(v["usage"]["input_tokens"], 1200);
    assert!(
        args(&env.record("claude"))
            .windows(2)
            .any(|w| w == ["--model", "sonnet"])
    );
}

#[test]
fn goal_can_come_from_stdin() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "k");
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "claude"], "Tujuan dari stdin\n");
    assert_eq!(r.code, 0, "{r:?}");
    assert!(
        env.record("claude")["stdin"]
            .as_str()
            .expect("stdin")
            .contains("Tujuan dari stdin")
    );
}

#[test]
fn codex_api_key_mode_maps_openai_key_to_codex_api_key() {
    let mut env = Env::new();
    env.set("OPENAI_API_KEY", "sk-openai")
        .set("ANTHROPIC_API_KEY", "other");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "codex", "--json", "Review src"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    assert_eq!(v["auth_mode"], "api_key");
    assert_eq!(v["usage"]["reasoning_tokens"], 210);
    assert_eq!(v["usage"]["cost_source"], "unknown");
    let rec = env.record("codex");
    let n = names(&rec);
    assert!(n.contains(&"CODEX_API_KEY".to_string()));
    assert!(!n.contains(&"OPENAI_API_KEY".to_string()));
    assert!(!n.contains(&"ANTHROPIC_API_KEY".to_string()));
    let a = args(&rec);
    assert_eq!(a.first().map(String::as_str), Some("exec"));
    assert!(a.windows(2).any(|w| w == ["--sandbox", "read-only"]));
    assert_eq!(a.last().map(String::as_str), Some("-"));
}

#[test]
fn codex_app_server_logs_in_over_stdin_and_runs_one_turn() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-app-server")
        .set("CODEX_HOME", "/home/me/.codex")
        .set("MANDOR_CODEX_APP_SERVER", "1");
    env.install("codex", Some("codex/app_server_ok.jsonl"), 0, false);
    let cfg = env.bin.path().join("codex.fake.json");
    let mut c = read_json(&cfg);
    c["stdin_mode"] = "codex_app_server".into();
    std::fs::write(&cfg, c.to_string()).expect("config");

    let r = env.run(&["--cli", "codex", "--json", "Review src"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    assert_eq!(v["status"], "ok", "{v}");
    assert_eq!(v["auth_mode"], "api_key");
    assert_eq!(v["summary"], "src has no problems.");
    assert_eq!(v["usage"]["input_tokens"], 1200);
    assert_eq!(v["usage"]["output_tokens"], 100);

    let rec = env.record("codex");
    let methods: Vec<&str> = rec["methods"]
        .as_array()
        .expect("methods")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(
        methods,
        [
            "initialize",
            "initialized",
            "account/login/start",
            "thread/start",
            "turn/start"
        ]
    );
    assert_eq!(rec["login_key"], "<key>");
    assert_eq!(rec["thread_params"]["sandbox"], "read-only");
    assert_eq!(rec["thread_params"]["approvalPolicy"], "never");
    // The key reached the server over stdin only.
    let n = names(&rec);
    assert!(!n.contains(&"CODEX_API_KEY".to_string()));
    assert!(!n.contains(&"OPENAI_API_KEY".to_string()));
    assert!(!rec["args"].to_string().contains("sk-app-server"));
    // API key mode never touches the user's own Codex home.
    let home = rec["codex_home"].as_str().expect("CODEX_HOME");
    assert!(
        home.starts_with(&*env.data.path().to_string_lossy()),
        "{home}"
    );
    // Nothing in the run folder holds the key.
    for entry in std::fs::read_dir(env.only_run_dir()).expect("run dir") {
        let path = entry.expect("entry").path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            assert!(!text.contains("sk-app-server"), "{}", path.display());
        }
    }
}

fn all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                all_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }
}

#[test]
fn a_key_echoed_by_the_worker_is_redacted_from_the_run_folder_and_state_db() {
    let key = "sk-ant-very-secret-1234567890";
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", key);
    env.install_with(
        "claude",
        Some("claude/read_only_ok.jsonl"),
        0,
        false,
        serde_json::json!({ "echo_env": ["ANTHROPIC_API_KEY"] }),
    );
    let r = env.run(&["--cli", "claude", "--json", "x"], "");
    assert_eq!(r.code, 0, "{r:?}");
    assert!(!r.stdout.contains(key), "stdout holds the key");
    let mut files = Vec::new();
    all_files(env.data.path(), &mut files);
    assert!(!files.is_empty());
    for path in files {
        let bytes = std::fs::read(&path).expect("read file");
        assert!(
            !bytes.windows(key.len()).any(|w| w == key.as_bytes()),
            "key leaked into {}",
            path.display()
        );
    }
}

#[test]
fn codex_subscription_mode_passes_no_key() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-should-not-pass");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(
        &["--cli", "codex", "--auth", "subscription", "--json", "x"],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(r.json()["auth_mode"], "subscription");
    assert!(!names(&env.record("codex")).contains(&"CODEX_API_KEY".to_string()));
}

#[test]
fn subscription_is_denied_in_ci() {
    let mut env = Env::new();
    env.set("GITHUB_ACTIONS", "true");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(
        &["--cli", "codex", "--auth", "subscription", "--json", "x"],
        "",
    );
    assert_eq!(r.code, 3, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "tos_denied");
    assert!(
        !env.bin.path().join("codex.record.json").exists(),
        "the worker must not start"
    );
}

#[test]
fn second_subscription_task_is_busy() {
    let env = Env::new();
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let locks = env.data.path().join("locks");
    std::fs::create_dir_all(&locks).expect("mkdir");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(locks.join("codex-subscription.lock"))
        .expect("open lock");
    let mut lock = fd_lock::RwLock::new(file);
    let _held = lock.try_write().expect("take lock");
    let r = env.run(
        &["--cli", "codex", "--auth", "subscription", "--json", "x"],
        "",
    );
    assert_eq!(r.code, 3, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "subscription_busy");
}

#[test]
fn claude_subscription_is_always_denied() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let r = env.run(
        &["--cli", "claude", "--auth", "subscription", "--json", "x"],
        "",
    );
    assert_eq!(r.code, 3, "{r:?}");
    assert_eq!(r.json()["status"], "denied");
    assert!(!env.bin.path().join("claude.record.json").exists());
}

#[test]
fn missing_key_is_auth_missing() {
    let env = Env::new();
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "claude", "--json", "x"], "");
    assert_eq!(r.code, 4, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "auth_missing");
    assert_eq!(r.json()["status"], "unavailable");
}

#[test]
fn missing_cli_is_cli_not_found() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "k");
    let r = env.run(&["--cli", "claude", "--json", "x"], "");
    assert_eq!(r.code, 4, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "cli_not_found");
}

#[test]
fn nested_run_is_refused() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "k").set("MANDOR_DEPTH", "1");
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "claude", "--json", "x"], "");
    assert_eq!(r.code, 3, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "recursion");
}

#[test]
fn hanging_worker_hits_the_idle_limit() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "k");
    env.install("claude", None, 0, true);
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--json",
            "--idle-timeout",
            "0.5",
            "--grace",
            "0.5",
            "x",
        ],
        "",
    );
    assert_eq!(r.code, 124, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "timeout_idle");
    assert_eq!(r.json()["status"], "timeout");
}

#[test]
fn hanging_worker_hits_the_total_limit_and_says_so() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "k");
    env.install("claude", None, 0, true);
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--json",
            "--timeout",
            "1",
            "--grace",
            "0.5",
            "x",
        ],
        "",
    );
    assert_eq!(r.code, 124, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "timeout_total");
    assert!(
        r.json()["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("time limit of 1 s")),
        "{r:?}"
    );
}

#[test]
fn exit_zero_without_answer_is_empty_output() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "k");
    env.install("claude", None, 0, false);
    let r = env.run(&["--cli", "claude", "--json", "x"], "");
    assert_eq!(r.code, 1, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "empty_output");
}

#[test]
fn real_invalid_key_output_is_worker_exit() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "bad");
    env.install("claude", Some("claude/real_invalid_key.jsonl"), 1, false);
    let r = env.run(&["--cli", "claude", "--json", "x"], "");
    assert_eq!(r.code, 1, "{r:?}");
    let v = r.json();
    assert_eq!(v["error"]["kind"], "worker_exit");
    assert!(
        v["error"]["message"]
            .as_str()
            .expect("msg")
            .contains("Invalid API key")
    );
}

#[test]
fn codex_turn_failed_is_reported() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "k");
    env.install("codex", Some("codex/turn_failed.jsonl"), 1, false);
    let r = env.run(&["--cli", "codex", "--json", "x"], "");
    assert_eq!(r.code, 1, "{r:?}");
    assert!(
        r.json()["error"]["message"]
            .as_str()
            .expect("msg")
            .contains("quota")
    );
}

#[test]
fn empty_goal_is_a_usage_error_with_json() {
    let env = Env::new();
    let r = env.run(&["--cli", "codex", "--json"], "   \n");
    assert_eq!(r.code, 2, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "usage");
}

#[test]
fn bad_flags_exit_2_without_json() {
    let env = Env::new();
    let r = env.run(&["--cli", "gemini", "x"], "");
    assert_eq!(r.code, 2);
    assert!(r.stdout.is_empty());
    assert!(r.stderr.contains("invalid value"), "{}", r.stderr);
}

#[test]
fn runs_are_recorded_and_mandor_result_reads_them() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-test");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "codex", "--json", "Review it"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let id = r.json()["task_id"].as_str().expect("task id").to_string();
    assert!(env.data.path().join("state.db").is_file());

    let again = env.cmd(&["result", &id, "--json"]);
    assert_eq!(again.code, 0, "{again:?}");
    assert_eq!(again.json()["task_id"], id.as_str());
    assert_eq!(again.json()["status"], "ok");

    let cancel = env.cmd(&["cancel", &id]);
    assert_eq!(cancel.code, 0, "{cancel:?}");
    assert!(cancel.stdout.contains("already ended"), "{cancel:?}");
}

#[test]
fn unknown_task_ids_exit_2() {
    let env = Env::new();
    let r = env.cmd(&["result", "01JG7Q2M8Z3V5W9K4T6R1B0C2D"]);
    assert_eq!(r.code, 2, "{r:?}");
    let r = env.cmd(&["result", "../../etc/passwd"]);
    assert_eq!(r.code, 2, "{r:?}");
    let r = env.cmd(&["cancel", "01JG7Q2M8Z3V5W9K4T6R1B0C2D"]);
    assert_eq!(r.code, 2, "{r:?}");
}

#[test]
fn workers_report_lists_every_cli_without_reading_keys() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-secret-value");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.cmd(&["workers", "--json"]);
    assert_eq!(r.code, 0, "{r:?}");
    assert!(!r.stdout.contains("sk-secret-value"));
    let v = r.json();
    assert_eq!(v["schema"], "mandor.workers/v0");
    let workers = v["workers"].as_array().expect("workers");
    assert_eq!(workers.len(), 5);
    let codex = workers.iter().find(|w| w["cli"] == "codex").expect("codex");
    assert_eq!(codex["installed"], true);
    assert_eq!(codex["modes"][0]["auth"], "api_key");
    assert_eq!(codex["modes"][0]["usable"], true);
    let claude = workers
        .iter()
        .find(|w| w["cli"] == "claude")
        .expect("claude");
    assert_eq!(claude["installed"], false);
    assert_eq!(claude["modes"][1]["auth"], "subscription");
    assert_eq!(claude["modes"][1]["usable"], false);

    let text = env.cmd(&["workers"]);
    assert_eq!(text.code, 0);
    assert!(text.stdout.contains("codex (Codex CLI)"), "{}", text.stdout);
}

#[test]
fn files_changed_during_a_read_only_task_give_a_warning() {
    let Some(git) = HostEnv::from_process().get("PATH").and_then(|p| {
        std::env::split_paths(p)
            .map(|d| d.join(format!("git{}", std::env::consts::EXE_SUFFIX)))
            .find(|g| g.is_file())
    }) else {
        eprintln!("git not found; skipping");
        return;
    };
    let mut env = Env::new();
    let git_dir = git.parent().expect("git dir").to_path_buf();
    let path = std::env::join_paths([env.bin.path().to_path_buf(), git_dir])
        .expect("join")
        .to_string_lossy()
        .into_owned();
    env.set("PATH", &path).set("CODEX_API_KEY", "sk-test");
    let init = std::process::Command::new(&git)
        .args(["init", "-q"])
        .current_dir(env.work.path())
        .status()
        .expect("git init");
    assert!(init.success());
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    // The fake CLI writes a file in its working directory, as a misbehaving worker would.
    let cfg = env.bin.path().join("codex.fake.json");
    let mut v: Value = read_json(&cfg);
    v["write_file"] = Value::from("written-by-worker.txt");
    std::fs::write(&cfg, v.to_string()).expect("write config");

    let r = env.run(&["--cli", "codex", "--json", "Review it"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let warnings = r.json()["warnings"].as_array().expect("warnings").clone();
    assert_eq!(warnings.len(), 1, "{r:?}");
    assert!(
        warnings[0]
            .as_str()
            .is_some_and(|w| w.contains("written-by-worker.txt")),
        "{warnings:?}"
    );
}

/// Sets one extra key in a fake CLI's config.
fn configure(env: &Env, name: &str, key: &str, value: Value) {
    let cfg = env.bin.path().join(format!("{name}.fake.json"));
    let mut v = read_json(&cfg);
    v[key] = value;
    std::fs::write(&cfg, v.to_string()).expect("write config");
}

#[test]
fn experimental_adapters_are_off_by_default() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "k");
    env.install("opencode", Some("opencode/read_only_ok.jsonl"), 0, false);
    let r = env.run(
        &[
            "--cli",
            "opencode",
            "--model",
            "anthropic/x",
            "--json",
            "Review",
        ],
        "",
    );
    assert_eq!(r.code, 4, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "adapter_disabled");
    assert!(
        !env.bin.path().join("opencode.record.json").exists(),
        "the CLI must not start"
    );
}

#[test]
fn antigravity_runs_only_with_its_own_login() {
    let mut env = Env::new();
    env.set("GEMINI_API_KEY", "must-not-pass")
        .set("ANTHROPIC_API_KEY", "must-not-pass");
    env.install("agy", Some("agy/read_only_ok.jsonl"), 0, false);

    let denied = env.run(&["--cli", "agy", "--experimental", "--json", "Review"], "");
    assert_eq!(denied.code, 3, "{denied:?}");
    assert_eq!(denied.json()["error"]["kind"], "tos_denied");

    let r = env.run(
        &[
            "--cli",
            "agy",
            "--experimental",
            "--auth",
            "subscription",
            "--json",
            "Review the auth module",
        ],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(r.json()["auth_mode"], "subscription");
    assert_eq!(r.json()["session_id"], "conv-0001");
    let rec = env.record("agy");
    assert!(args(&rec).contains(&"--sandbox".to_string()));
    assert!(
        !names(&rec)
            .iter()
            .any(|n| n.ends_with("_API_KEY") && n != "MANDOR_DECOY_API_KEY"),
        "{rec}"
    );
    let stdin = rec["stdin"].as_str().expect("stdin");
    let event: Value = serde_json::from_str(stdin.trim()).expect("one json line");
    assert_eq!(event["event"], "user");
    assert!(
        event["message"]["content"]
            .as_str()
            .is_some_and(|c| c.contains("Review the auth module"))
    );
}

#[test]
fn antigravity_subscription_is_off_in_ci() {
    let mut env = Env::new();
    env.set("CI", "true").set("MANDOR_EXPERIMENTAL", "agy");
    env.install("agy", Some("agy/read_only_ok.jsonl"), 0, false);
    let r = env.run(
        &["--cli", "agy", "--auth", "subscription", "--json", "Review"],
        "",
    );
    assert_eq!(r.code, 3, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "tos_denied");
}

#[test]
fn opencode_runs_isolated_with_only_the_model_providers_key() {
    let mut env = Env::new();
    env.set("MANDOR_EXPERIMENTAL", "opencode,omp")
        .set("ANTHROPIC_API_KEY", "sk-ant")
        .set("OPENAI_API_KEY", "sk-other");
    env.install("opencode", Some("opencode/read_only_ok.jsonl"), 0, false);
    let r = env.run(
        &[
            "--cli",
            "opencode",
            "--model",
            "anthropic/claude-x",
            "--json",
            "Review",
        ],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(r.json()["usage"]["cost_source"], "reported");
    let rec = env.record("opencode");
    let n = names(&rec);
    assert!(n.contains(&"ANTHROPIC_API_KEY".to_string()));
    assert!(!n.contains(&"OPENAI_API_KEY".to_string()));
    assert!(n.contains(&"OPENCODE_DB".to_string()));
    assert!(n.contains(&"OPENCODE_CONFIG_DIR".to_string()));
    assert!(args(&rec).contains(&"plan".to_string()));
    assert!(!args(&rec).contains(&"--auto".to_string()));
    assert!(rec["stdin"].as_str().is_some_and(|s| s.contains("Review")));
    assert!(!args(&rec).iter().any(|a| a.contains("Review")));
    assert!(env.data.path().join("isolated/opencode/config").is_dir());
}

#[test]
fn opencode_needs_a_provider_model() {
    let mut env = Env::new();
    env.set("MANDOR_EXPERIMENTAL", "all");
    env.install("opencode", Some("opencode/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "opencode", "--json", "Review"], "");
    assert_eq!(r.code, 2, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "usage");
}

#[test]
fn omp_keeps_stdin_open_until_its_prompt_result() {
    let mut env = Env::new();
    env.set("MANDOR_EXPERIMENTAL", "omp")
        .set("OPENAI_API_KEY", "sk-openai")
        .set("ANTHROPIC_OAUTH_TOKEN", "never");
    env.install("omp", Some("omp/read_only_ok.jsonl"), 0, false);
    configure(&env, "omp", "stdin_mode", Value::from("first_line"));
    let r = env.run(
        &[
            "--cli",
            "omp",
            "--model",
            "openai/gpt-x",
            "--idle-timeout",
            "10",
            "--json",
            "Review",
        ],
        "",
    );
    // The fake exits only after stdin closes, so a hang here would be timeout_idle.
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(r.json()["model"], "openai/gpt-x");
    let rec = env.record("omp");
    let line: Value =
        serde_json::from_str(rec["stdin"].as_str().expect("stdin").trim()).expect("prompt command");
    assert_eq!(line["type"], "prompt");
    let n = names(&rec);
    assert!(n.contains(&"PI_CODING_AGENT_DIR".to_string()));
    assert!(!n.contains(&"ANTHROPIC_OAUTH_TOKEN".to_string()));
}

#[test]
fn omp_prompt_error_is_a_worker_error() {
    let mut env = Env::new();
    env.set("MANDOR_EXPERIMENTAL", "omp")
        .set("ANTHROPIC_API_KEY", "sk-bad");
    env.install("omp", Some("omp/prompt_error.jsonl"), 0, false);
    configure(&env, "omp", "stdin_mode", Value::from("first_line"));
    let r = env.run(
        &["--cli", "omp", "--model", "anthropic/x", "--json", "Review"],
        "",
    );
    assert_eq!(r.code, 1, "{r:?}");
    assert_eq!(r.json()["error"]["kind"], "worker_error");
}

#[test]
fn usage_reads_the_model_usage_of_a_run() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("claude", Some("claude/model_usage_ok.jsonl"), 0, false);
    let r = env.run(&["--cli", "claude", "--json", "Jelaskan modul auth"], "");
    assert_eq!(r.code, 0, "{r:?}");

    let json = env.cmd(&["usage", "--json"]);
    assert_eq!(json.code, 0, "{json:?}");
    assert_eq!(json.json()["total"]["runs"], 1);
    assert_eq!(json.json()["models"].as_array().map(Vec::len), Some(2));

    let text = env.cmd(&["usage"]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(text.stdout.contains("claude-sonnet-4-5"), "{text:?}");
    assert!(text.stdout.contains("claude-haiku-4-5"), "{text:?}");

    let bad = env.cmd(&["usage", "--since", "x"]);
    assert_eq!(bad.code, 2, "{bad:?}");
}

/// Writes `config.toml` into this test's own data folder.
fn write_config(env: &Env, text: &str) {
    std::fs::write(
        env.data.path().join(mandor_core::catalog::CONFIG_FILE),
        text,
    )
    .expect("write config.toml");
}

/// The example of the PRD: a subscription worker in tier 1 and a priced API worker.
const PRD_EXAMPLE: &str = r#"
[router.min_tier]
review = 1

[[workers]]
id = "codex-chatgpt"
cli = "codex"
tier = 1
auth = "subscription"
good_at = ["explore", "edit", "test"]

[[workers]]
id = "codex-api"
cli = "codex"
model = "gpt-5"
tier = 2
good_at = ["review", "research"]
price = { input = 1.25, output = 10.0, cached_input = 0.125 }
"#;

const CODEX_PRICED: &str = r#"
[[workers]]
id = "codex"
cli = "codex"
tier = 2
good_at = ["explore", "test", "edit", "review", "research"]
price = { input = 1.25, output = 10.0, cached_input = 0.125 }
"#;

/// Two workers that both do explore: a cheap Claude first, then Codex in `second_tier`.
fn two_workers(second_tier: u8) -> String {
    format!(
        r#"
[[workers]]
id = "claude-cheap"
cli = "claude"
model = "haiku"
tier = 1
good_at = ["explore"]

[[workers]]
id = "codex-backup"
cli = "codex"
tier = {second_tier}
good_at = ["explore"]
"#
    )
}

#[test]
fn catalog_auto_explore_picks_the_cheapest_ready_worker() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["Jelaskan modul auth"], "");
    assert_eq!(r.code, 0, "{r:?}");
    assert!(
        r.stderr
            .contains("mandor: auto chose claude-haiku (claude, haiku, api_key): "),
        "{}",
        r.stderr
    );
    let a = args(&env.record("claude"));
    assert!(a.windows(2).any(|w| w == ["--model", "haiku"]), "{a:?}");
    let result = read_json(&env.only_run_dir().join("result.json"));
    assert_eq!(result["route"]["worker"], "claude-haiku");
}

#[test]
fn catalog_review_with_only_codex_picks_builtin_codex() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-test");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--kind", "review", "--json", "Review src"], "");
    assert_eq!(r.code, 0, "{r:?}");
    assert!(
        r.stderr
            .contains("mandor: auto chose codex (codex, default model, api_key): "),
        "{}",
        r.stderr
    );
    assert_eq!(r.json()["route"]["worker"], "codex");
}

#[test]
fn catalog_subscription_worker_in_tier_one_needs_no_key() {
    let env = Env::new();
    write_config(&env, PRD_EXAMPLE);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--json", "Review src"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    assert_eq!(v["route"]["worker"], "codex-chatgpt");
    assert_eq!(v["auth_mode"], "subscription");
    let rec = env.record("codex");
    assert!(
        !names(&rec)
            .iter()
            .any(|n| n.ends_with("_API_KEY") && n != "MANDOR_DECOY_API_KEY"),
        "{rec}"
    );
}

#[test]
fn catalog_broken_config_stops_auto_but_not_an_explicit_worker() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-test");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    write_config(&env, "[[workers]]\nid = \"codex\"\ncli = \n");
    let auto = env.run(&["--json", "Review src"], "");
    assert_eq!(auto.code, 2, "{auto:?}");
    let path = env.data.path().join(mandor_core::catalog::CONFIG_FILE);
    assert!(
        auto.stderr.contains(&path.display().to_string()),
        "{}",
        auto.stderr
    );
    let explicit = env.run(&["--cli", "codex", "--json", "Review src"], "");
    assert_eq!(explicit.code, 0, "{explicit:?}");
}

#[test]
fn catalog_nothing_installed_is_no_worker_and_makes_no_run() {
    let env = Env::new();
    let r = env.run(&["Review src"], "");
    assert_eq!(r.code, 4, "{r:?}");
    assert!(r.stderr.contains("no_worker"), "{}", r.stderr);
    for id in ["claude-haiku", "claude-sonnet", "codex", "claude-opus"] {
        assert!(r.stderr.contains(id), "{id} missing: {}", r.stderr);
    }
    assert!(!env.data.path().join(mandor_cli::RUNS_DIR).exists());
}

#[test]
fn catalog_auto_with_model_or_auth_is_a_usage_error() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let model = env.run(&["--cli", "auto", "--model", "x", "Review"], "");
    assert_eq!(model.code, 2, "{model:?}");
    assert!(model.stdout.is_empty());
    assert!(
        model.stderr.contains("--model and --auth need --cli"),
        "{}",
        model.stderr
    );
    let auth = env.run(&["--cli", "auto", "--auth", "subscription", "Review"], "");
    assert_eq!(auth.code, 2, "{auth:?}");
    assert!(auth.stderr.contains("need --cli"), "{}", auth.stderr);
    assert!(!env.data.path().join(mandor_cli::RUNS_DIR).exists());
}

/// The first worker fails five times, so it is left out and the sixth task goes to the second.
fn failover_after_five_failures(second_tier: u8) {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test")
        .set("CODEX_API_KEY", "sk-test");
    // One run per task: this is about what the router learns from earlier tasks, not about
    // the ladder, which would hand each failed task over at once.
    let workers = two_workers(second_tier);
    write_config(&env, &format!("[router]\nmax_runs = 1\n{workers}"));
    env.install("claude", None, 1, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    for run in 1..=5 {
        let r = env.run(&["--json", "Review src"], "");
        assert_eq!(r.code, 1, "run {run}: {r:?}");
        assert_eq!(r.json()["route"]["worker"], "claude-cheap", "run {run}");
    }
    let sixth = env.run(&["--json", "Review src"], "");
    assert_eq!(sixth.code, 0, "{sixth:?}");
    assert_eq!(sixth.json()["route"]["worker"], "codex-backup");
}

#[test]
fn catalog_failing_tier_one_worker_hands_over_after_five_tasks() {
    failover_after_five_failures(1);
}

#[test]
fn catalog_failing_tier_one_worker_hands_over_to_tier_two() {
    failover_after_five_failures(2);
}

#[test]
fn catalog_price_reaches_result_state_and_usage() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-test");
    write_config(&env, CODEX_PRICED);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    // 6,200 uncached input at 1.25, 12,000 cached at 0.125, 640 output at 10 (per 1M tokens).
    let expected = 0.01565;
    let r = env.run(&["--cli", "codex", "--json", "Review src"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    let cost = v["usage"]["cost_usd"].as_f64().expect("cost");
    assert!((cost - expected).abs() < 1e-9, "{cost}");
    assert_eq!(v["usage"]["cost_source"], "catalog");

    let result = read_json(&env.only_run_dir().join("result.json"));
    let stored = result["usage"]["cost_usd"].as_f64().expect("stored cost");
    assert!((stored - expected).abs() < 1e-9, "{stored}");
    assert_eq!(result["usage"]["cost_source"], "catalog");

    assert!(env.data.path().join("state.db").is_file());
    let usage = env.cmd(&["usage", "--json", "--since", "all"]);
    assert_eq!(usage.code, 0, "{usage:?}");
    assert_eq!(usage.json()["total"]["runs"], 1);
    let total = usage.json()["total"]["cost_usd"].as_f64().expect("total");
    assert!((total - expected).abs() < 1e-9, "{total}");
}

#[test]
fn catalog_config_check_without_a_file_shows_the_built_in_list() {
    let env = Env::new();
    let text = env.cmd(&["config", "check"]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(
        text.stdout
            .contains("not found, so the built-in values are used"),
        "{}",
        text.stdout
    );
    assert!(
        text.stdout.contains("Workers (built in):"),
        "{}",
        text.stdout
    );
    assert!(text.stdout.contains("claude-haiku"), "{}", text.stdout);

    let json = env.cmd(&["config", "check", "--json"]);
    assert_eq!(json.code, 0, "{json:?}");
    let v = json.json();
    assert_eq!(v["schema"], "mandor.config/v0");
    assert_eq!(v["found"], false);
    assert_eq!(v["workers_source"], "built_in");
    assert_eq!(v["workers"].as_array().map(Vec::len), Some(4));
}

#[test]
fn catalog_config_check_and_workers_read_the_file() {
    let env = Env::new();
    write_config(&env, PRD_EXAMPLE);
    let text = env.cmd(&["config", "check"]);
    assert_eq!(text.code, 0, "{text:?}");
    assert!(
        text.stdout.contains("Workers (config.toml):"),
        "{}",
        text.stdout
    );
    assert!(text.stdout.contains("codex-chatgpt"), "{}", text.stdout);
    assert!(
        text.stdout.contains("review 1 (config.toml)"),
        "{}",
        text.stdout
    );

    let json = env.cmd(&["config", "check", "--json"]);
    assert_eq!(json.code, 0, "{json:?}");
    let v = json.json();
    assert_eq!(v["found"], true);
    assert_eq!(v["workers_source"], "config_file");
    assert_eq!(v["workers"].as_array().map(Vec::len), Some(2));

    let workers = env.cmd(&["workers"]);
    assert_eq!(workers.code, 0, "{workers:?}");
    assert!(
        workers.stdout.contains("Catalog for auto ("),
        "{}",
        workers.stdout
    );
    assert!(
        workers.stdout.contains("codex-api: tier 2"),
        "{}",
        workers.stdout
    );
}

// The escalation ladder.

use std::time::Duration;

use mandor_core::{
    AgentEvent, AuthMode, CliId, ContextRef, Provider, ProviderApi, RoleBrief, Route, RunStatus,
    TaskKind,
};
use mandor_runner::{Action, Finished, Runner, TaskRequest};

/// A cheap Claude worker and a stronger Codex one, both for explore and edit.
const LADDER: &str = r#"
[router.min_tier]
explore = 1
edit = 1

[[workers]]
id = "claude-cheap"
cli = "claude"
model = "haiku"
tier = 1
good_at = ["explore", "edit"]

[[workers]]
id = "codex-strong"
cli = "codex"
tier = 2
good_at = ["explore", "edit"]
"#;

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=Mandor Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .status()
        .expect("git on PATH for the tests");
    assert!(status.success(), "git {args:?}");
}

/// Both keys, and a repository with one committed file in the work folder.
fn ladder_env(config: &str) -> Env {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test")
        .set("CODEX_API_KEY", "sk-test");
    write_config(&env, config);
    let work = env.work.path();
    git(work, &["init", "-q"]);
    git(work, &["config", "core.autocrlf", "false"]);
    std::fs::write(work.join("a.txt"), "one\n").expect("write");
    git(work, &["add", "-A"]);
    git(work, &["commit", "-q", "-m", "first"]);
    let git_dir = which::which("git").expect("git");
    let path = std::env::join_paths([env.bin.path(), git_dir.parent().expect("git folder")])
        .expect("PATH");
    for (name, value) in &mut env.vars {
        if name == "PATH" {
            *value = path.to_string_lossy().into_owned();
        }
    }
    env
}

/// Installs the fake CLI as `name` with one entry of `runs` per start.
fn install_runs(env: &Env, name: &str, fixture_file: Option<&str>, runs: Value) {
    env.install(name, fixture_file, 0, false);
    let path = env.bin.path().join(format!("{name}.fake.json"));
    let mut config = read_json(&path);
    config["runs"] = runs;
    std::fs::write(path, config.to_string()).expect("write config");
}

fn starts(env: &Env, name: &str) -> usize {
    std::fs::read_to_string(env.bin.path().join(format!("{name}.count")))
        .map_or(0, |s| s.parse().expect("count"))
}

/// A key for Claude and a repository with one committed file, ready for an `edit` task.
fn edit_env() -> Env {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    let work = env.work.path();
    git(work, &["init", "-q"]);
    git(work, &["config", "core.autocrlf", "false"]);
    std::fs::write(work.join("a.txt"), "one\n").expect("write");
    git(work, &["add", "-A"]);
    git(work, &["commit", "-q", "-m", "first"]);
    // The run looks for git on PATH, so the fake bin folder is added to the real one.
    let git_dir = which::which("git").expect("git");
    let path = std::env::join_paths([env.bin.path(), git_dir.parent().expect("git folder")])
        .expect("PATH");
    for (name, value) in &mut env.vars {
        if name == "PATH" {
            *value = path.to_string_lossy().into_owned();
        }
    }
    env
}

#[test]
fn edit_without_time_flags_takes_the_edit_limits() {
    let env = edit_env();
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--kind",
            "edit",
            "--json",
            "Change a.txt",
        ],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    let spec = read_json(&env.only_run_dir().join("spec.json"));
    assert_eq!(spec["timeouts"]["total_ms"], 3_600_000);
    assert_eq!(spec["timeouts"]["idle_ms"], 600_000);
}

#[test]
fn edit_with_time_flags_keeps_the_given_values() {
    let env = edit_env();
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--kind",
            "edit",
            "--timeout",
            "120",
            "--idle-timeout",
            "30",
            "--json",
            "Change a.txt",
        ],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    let spec = read_json(&env.only_run_dir().join("spec.json"));
    assert_eq!(spec["timeouts"]["total_ms"], 120_000);
    assert_eq!(spec["timeouts"]["idle_ms"], 30_000);
}

fn edit_with_check(env: &Env, check: &str) -> Run {
    env.run(
        &[
            "--kind",
            "edit",
            "--accept",
            check,
            "--json",
            "Change a.txt",
        ],
        "",
    )
}

fn attempts(result: &Value) -> Vec<(String, String)> {
    result["attempts"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|a| {
            (
                a["worker"].as_str().unwrap_or_default().to_string(),
                a["error"]["kind"].as_str().unwrap_or("ok").to_string(),
            )
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn no_worktree_left(env: &Env) -> bool {
    std::fs::read_dir(env.data.path().join("wt")).map_or(true, |mut d| d.next().is_none())
}

fn claude_writes(text: &str) -> Value {
    serde_json::json!({ "write_files": { "a.txt": text } })
}

#[test]
fn ladder_climbs_after_two_failed_checks_and_applies_once() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("cheap 1\n"), claude_writes("cheap 2\n")]),
    );
    install_runs(
        &env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("strong\n")]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }, { "exit_code": 1 }, { "exit_code": 0 }]),
    );
    let r = edit_with_check(&env, "mcheck");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    assert_eq!(
        attempts(&v),
        pairs(&[
            ("claude-cheap", "accept_failed"),
            ("claude-cheap", "accept_failed"),
            ("codex-strong", "ok"),
        ])
    );
    assert_eq!(v["route"]["worker"], "codex-strong");
    assert_eq!(v["cli"], "codex");
    assert_eq!(v["write"]["state"], "applied");
    assert_eq!(read(env.work.path().join("a.txt")), "strong\n");
    assert_eq!((starts(&env, "claude"), starts(&env, "codex")), (2, 1));

    let run_dir = env.only_run_dir();
    for (folder, added) in [
        ("run-1", "+cheap 1"),
        ("run-2", "+cheap 2"),
        ("", "+strong"),
    ] {
        let patch = read(run_dir.join(folder).join("changes.patch"));
        assert!(patch.contains(added), "{folder}: {patch}");
    }
    for folder in ["run-1", "run-2"] {
        for name in [
            "spec.json",
            "prompt.txt",
            "events.jsonl",
            "stderr.log",
            "accept.log",
        ] {
            assert!(run_dir.join(folder).join(name).is_file(), "{folder}/{name}");
        }
        assert_eq!(
            read_json(&run_dir.join(folder).join("spec.json"))["cli"],
            "claude"
        );
    }
    assert!(!run_dir.join("run-3").exists());
    assert_eq!(read_json(&run_dir.join("spec.json"))["cli"], "codex");
    assert!(no_worktree_left(&env));

    // The cheap worker's two runs are one task for it, so it has one failure.
    let store = mandor_store::Store::open(&env.data.path().join("state.db")).expect("store");
    let mut history: Vec<(String, u64, u64)> = store
        .worker_history(TaskKind::Edit, 0)
        .expect("history")
        .into_iter()
        .map(|h| (h.cli, h.passed, h.failed))
        .collect();
    history.sort();
    assert_eq!(
        history,
        [("claude".to_string(), 0, 1), ("codex".to_string(), 1, 0)]
    );
    let id = v["task_id"].as_str().expect("id");
    let row = store.get_task(id).expect("query").expect("row");
    assert_eq!(row.cli, "codex");
}

#[test]
fn ladder_same_worker_passes_on_its_second_run_and_is_told_why() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([
            { "write_files": { "first.txt": "1\n" } },
            { "write_files": { "second.txt": "2\n" } },
        ]),
    );
    let output = env.bin.path().join("check-output.txt");
    std::fs::write(&output, "expected 2 got 3\n").expect("write");
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([
            { "exit_code": 1, "fixture": output.to_string_lossy() },
            { "exit_code": 0 },
        ]),
    );
    let r = edit_with_check(&env, "mcheck");
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(
        attempts(&r.json()),
        pairs(&[("claude-cheap", "accept_failed"), ("claude-cheap", "ok")])
    );
    // The second run started from the first one's files.
    assert_eq!(read(env.work.path().join("first.txt")), "1\n");
    assert_eq!(read(env.work.path().join("second.txt")), "2\n");

    let run_dir = env.only_run_dir();
    let first = read(run_dir.join("run-1").join("prompt.txt"));
    assert!(!first.contains("EARLIER"), "{first}");
    let second = read(env.bin.path().join("claude.record.2.json"));
    let second: Value = serde_json::from_str(&second).expect("record");
    let told = second.to_string();
    for part in [
        "An earlier run of this task did not pass. Its changes are still in the working",
        "the accept check `mcheck` failed",
        "expected 2 got 3",
        "EARLIER>>>",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    assert!(!told.contains("the changes wait for you"), "{told}");
}

#[test]
fn ladder_leaves_out_what_the_accept_command_made() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n"), {}]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([
            { "exit_code": 1, "write_files": { "by-check.txt": "x\n" } },
            { "exit_code": 0, "write_files": { "by-check.txt": "x\n" } },
        ]),
    );
    let r = edit_with_check(&env, "mcheck");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    let files: Vec<&str> = v["write"]["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|f| f["path"].as_str())
        .collect();
    assert_eq!(files, ["a.txt"]);
    assert_eq!(read(env.work.path().join("a.txt")), "two\n");
    assert!(!env.work.path().join("by-check.txt").exists());
}

#[test]
fn ladder_moves_up_to_another_cli_after_a_worker_exit() {
    let env = ladder_env(
        r#"
[[workers]]
id = "claude-cheap"
cli = "claude"
model = "haiku"
tier = 1
good_at = ["explore"]

[[workers]]
id = "claude-mid"
cli = "claude"
model = "sonnet"
tier = 2
good_at = ["explore"]

[[workers]]
id = "codex-backup"
cli = "codex"
tier = 3
good_at = ["explore"]
"#,
    );
    env.install("claude", None, 1, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--json", "Look around"], "");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    assert_eq!(
        attempts(&v),
        pairs(&[("claude-cheap", "worker_exit"), ("codex-backup", "ok")])
    );
    assert_eq!(v["route"]["tier"], 3);
    let run_dir = env.only_run_dir();
    assert!(run_dir.join("run-1").join("events.jsonl").is_file());
}

#[tokio::test]
async fn a_role_warns_when_the_answer_skips_steps_or_does_not_say() {
    let unsaid = "the answer does not say whether every step of the role Reviewer was done";
    let skipped = "steps of the role Reviewer that were skipped: 4 (no tests)";
    for (line, role, warning) in [
        ("skipped: none\n", true, None),
        ("skipped: None.\n", true, None),
        ("", true, Some(unsaid)),
        ("skipped: 4 (no tests)\n", true, Some(skipped)),
        ("", false, None),
    ] {
        let mut env = Env::new();
        env.set("ANTHROPIC_API_KEY", "sk-ant-test");
        let answer = format!(
            "<mandor-result>\nstatus: done\nsummary: ok\nfiles: none\n{line}</mandor-result>"
        );
        let fixture = env.bin.path().join("role.jsonl");
        let output = serde_json::json!({
            "type": "result",
            "subtype": "success",
            "is_error": false,
            "result": answer,
        });
        std::fs::write(&fixture, format!("{output}\n")).expect("fixture");
        env.install_with(
            "claude",
            None,
            0,
            false,
            serde_json::json!({ "fixture": fixture.to_string_lossy() }),
        );
        let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
        let mut req = request(&env, TaskKind::Review, None);
        req.route = None;
        req.role = role.then(|| RoleBrief {
            name: "Reviewer".into(),
            steps: vec!["Read every changed line.".into()],
        });
        let task = runner.prepare(req);
        let Finished { result, .. } = runner
            .execute_observed(task, std::future::pending(), |_| {})
            .await;
        assert_eq!(result.status, RunStatus::Ok, "{line:?}: {:?}", result.error);
        let about_role: Vec<&str> = result
            .warnings
            .iter()
            .map(String::as_str)
            .filter(|w| w.contains("the role"))
            .collect();
        assert_eq!(about_role, Vec::from_iter(warning), "{line:?}");
    }
}

fn request(env: &Env, kind: TaskKind, accept: Option<&str>) -> TaskRequest {
    TaskRequest {
        goal: "Look around".into(),
        kind,
        cli: CliId::Claude,
        model: Some("haiku".into()),
        effort: None,
        auth: AuthMode::ApiKey,
        cwd: Some(env.work.path().to_path_buf()),
        timeouts: mandor_core::Timeouts::default(),
        origin: mandor_store::Origin::Run,
        allow_experimental: false,
        scope: vec![],
        accept: accept.map(str::to_string),
        apply: mandor_core::ApplyMode::Auto,
        setup: None,
        route: Some(Route {
            worker: "claude-cheap".into(),
            tier: 1,
            reason: "test".into(),
        }),
        spending: Default::default(),
        budget_usd: None,
        context: vec![],
        role: None,
        provider: None,
    }
}

#[test]
fn spending_guard_named_workers_and_piped_yes_cannot_bypass_it() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-test");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    for mode in ["subscription-only", "known-cost-only", "ask-before-paid"] {
        let r = env.run(
            &["--cli", "codex", "--spending", mode, "--json", "Explain"],
            "yes\n",
        );
        assert_eq!(r.code, 3, "{mode}: {r:?}");
        assert_eq!(r.json()["error"]["kind"], "spending_denied");
    }
    assert!(!env.bin.path().join("codex.record.json").exists());
    write_config(&env, CODEX_PRICED);
    let r = env.run(
        &[
            "--cli",
            "codex",
            "--spending",
            "known-cost-only",
            "--json",
            "Explain",
        ],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(r.json()["usage"]["cost_source"], "catalog");
}

#[test]
fn spending_guard_auto_skips_unknown_cost_even_on_a_cheaper_tier() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-test")
        .set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    write_config(
        &env,
        r#"
[[workers]]
id = "unknown"
cli = "codex"
tier = 1
good_at = ["explore"]
[[workers]]
id = "reported"
cli = "claude"
tier = 2
good_at = ["explore"]
"#,
    );
    let r = env.run(&["--spending", "known-cost-only", "--json", "Explain"], "");
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(r.json()["route"]["worker"], "reported");
    assert!(!env.bin.path().join("codex.record.json").exists());
}

#[test]
fn spending_guard_subscription_only_stops_at_tos_or_paid_fallback() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("codex", None, 1, false);
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    write_config(
        &env,
        r#"
[[workers]]
id = "plan"
cli = "codex"
auth = "subscription"
tier = 1
good_at = ["explore"]
[[workers]]
id = "paid"
cli = "claude"
tier = 2
good_at = ["explore"]
"#,
    );
    let run = |mode| env.run(&["--spending", mode, "--json", "Explain"], "");
    let limited = run("subscription-only");
    assert_eq!(
        limited.json()["error"]["kind"],
        "worker_exit",
        "{limited:?}"
    );
    assert_eq!(limited.json()["route"]["worker"], "plan");
    let asked = run("ask-before-paid");
    assert_eq!(asked.code, 3, "{asked:?}");
    assert_eq!(
        attempts(&asked.json()),
        pairs(&[("plan", "worker_exit"), ("paid", "spending_denied")])
    );
    assert!(!env.bin.path().join("claude.record.json").exists());
    env.set("CI", "true");
    let ci = env.run(&["--spending", "subscription-only", "Explain"], "");
    assert_eq!(ci.code, 4, "{ci:?}");
}

#[tokio::test]
async fn spending_guard_approval_does_not_carry_to_the_next_paid_run() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test")
        .set("CODEX_API_KEY", "sk-test");
    env.install("claude", None, 1, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    write_config(&env, LADDER);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let mut req = request(&env, TaskKind::Explore, None);
    req.spending = mandor_core::SpendingMode::AskBeforePaid.into();
    let mut task = runner.prepare(req);
    let prompts = Arc::new(AtomicUsize::new(0));
    let seen = prompts.clone();
    task.on_paid_run(move |spec, reply| {
        let first = seen.fetch_add(1, Ordering::Relaxed) == 0;
        assert_eq!(spec.cli, if first { CliId::Claude } else { CliId::Codex });
        reply.send(first).expect("pending prompt");
    });
    let done = runner.execute(task, std::future::pending()).await;
    assert_eq!(prompts.load(Ordering::Relaxed), 2);
    assert_eq!(done.result.status, RunStatus::Denied);
    assert!(env.bin.path().join("claude.record.json").exists());
    assert!(!env.bin.path().join("codex.record.json").exists());
}

#[tokio::test]
async fn spending_guard_custom_claude_is_not_a_known_cost() {
    let mut env = Env::new();
    env.set("MANDOR_PROVIDER_GW_KEY", "custom-key-0123456789");
    env.install("claude", Some("claude/model_usage_ok.jsonl"), 0, false);
    let runner = Runner::with_providers(HostEnv::from_pairs(env.vars.clone()), vec![gateway()]);
    let mut req = provider_request(&env);
    req.spending = mandor_core::SpendingMode::KnownCostOnly.into();
    let done = runner
        .execute(runner.prepare(req), std::future::pending())
        .await;
    assert_eq!(done.result.status, RunStatus::Denied);
    assert!(!env.bin.path().join("claude.record.json").exists());
}

#[tokio::test]
async fn ladder_moves_aside_when_a_key_is_missing() {
    let mut env = Env::new();
    env.set("CODEX_API_KEY", "sk-test");
    write_config(
        &env,
        r#"
[[workers]]
id = "claude-cheap"
cli = "claude"
model = "haiku"
tier = 1
good_at = ["explore"]

[[workers]]
id = "codex-backup"
cli = "codex"
tier = 1
good_at = ["explore"]
price = { input = 1.25, output = 10.0, cached_input = 0.125 }
"#,
    );
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    // The router would not choose a worker without its key, so the route is given.
    let task = runner.prepare(request(&env, TaskKind::Explore, None));
    let mut next = Vec::new();
    let Finished { result, .. } = runner
        .execute_observed(task, std::future::pending(), |e| {
            if let AgentEvent::NextRun {
                number,
                worker,
                cli,
                reason,
                ..
            } = e
            {
                next.push((*number, worker.clone(), *cli, reason.clone()));
            }
        })
        .await;
    let v = serde_json::to_value(&result).expect("json");
    assert_eq!(
        attempts(&v),
        pairs(&[("claude-cheap", "auth_missing"), ("codex-backup", "ok")])
    );
    assert_eq!(next.len(), 1, "{next:?}");
    assert_eq!((next[0].0, next[0].1.as_str()), (2, "codex-backup"));
    assert_eq!(next[0].2, CliId::Codex);
    assert!(next[0].3.contains("ANTHROPIC_API_KEY"), "{next:?}");
    assert!(!env.bin.path().join("claude.record.json").exists());
    // The first worker never started, so it cost nothing.
    let total = result.total_cost_usd.expect("total");
    assert!((total - 0.01565).abs() < 1e-9, "{total}");
}

#[tokio::test]
async fn ladder_moves_aside_after_a_limit() {
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.set("CODEX_API_KEY", "sk-test");
    write_config(
        &env,
        r#"
[[workers]]
id = "claude-cheap"
cli = "claude"
model = "haiku"
tier = 1
good_at = ["explore"]

[[workers]]
id = "codex-backup"
cli = "codex"
tier = 1
good_at = ["explore"]
price = { input = 1.25, output = 10.0, cached_input = 0.125 }
"#,
    );
    env.install("claude", Some("claude/limit_reached.jsonl"), 1, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let task = runner.prepare(request(&env, TaskKind::Explore, None));
    let mut next = Vec::new();
    let Finished { result, .. } = runner
        .execute_observed(task, std::future::pending(), |e| {
            if let AgentEvent::NextRun {
                number,
                worker,
                cli,
                reason,
                ..
            } = e
            {
                next.push((*number, worker.clone(), *cli, reason.clone()));
            }
        })
        .await;
    let v = serde_json::to_value(&result).expect("json");
    assert_eq!(
        attempts(&v),
        pairs(&[("claude-cheap", "limit_reached"), ("codex-backup", "ok")])
    );
    assert_eq!(next.len(), 1, "{next:?}");
    assert_eq!((next[0].0, next[0].1.as_str()), (2, "codex-backup"));
    assert!(next[0].3.contains("resets 4:04pm"), "{next:?}");
    // A limit is not the worker's failure, so its history has none.
    let store = mandor_store::Store::open(&env.data.path().join("state.db")).expect("store");
    let history = store.worker_history(TaskKind::Explore, 0).expect("history");
    assert!(history.iter().all(|h| h.failed == 0), "{history:?}");
}

#[test]
fn ladder_is_off_with_max_runs_one() {
    let env = ladder_env(&format!("[router]\nmax_runs = 1\n{LADDER}"));
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }]),
    );
    let r = edit_with_check(&env, "mcheck");
    assert_eq!(r.code, 1, "{r:?}");
    assert_one_failed_run(&env, &r.json());
}

#[test]
fn ladder_never_replaces_a_named_worker() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }]),
    );
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--kind",
            "edit",
            "--accept",
            "mcheck",
            "--json",
            "Change a.txt",
        ],
        "",
    );
    assert_eq!(r.code, 1, "{r:?}");
    assert_one_failed_run(&env, &r.json());
}

fn assert_one_failed_run(env: &Env, v: &Value) {
    assert_eq!(v["error"]["kind"], "accept_failed");
    assert!(v.get("attempts").is_none(), "{v}");
    assert!(v.get("total_cost_usd").is_none(), "{v}");
    assert_eq!(v["warnings"], serde_json::json!([]));
    assert_eq!(v["write"]["held"], "accept_failed");
    assert_eq!((starts(env, "claude"), starts(env, "mcheck")), (1, 1));
    assert!(!env.only_run_dir().join("run-1").exists());
}

/// Runs an edit task and cancels it as soon as `signal` appears in the fake CLI folder.
async fn cancel_when(env: &Env, check: &str, signal: &str) -> Value {
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let task = runner.prepare(request(env, TaskKind::Edit, Some(check)));
    let signal = env.bin.path().join(signal);
    let cancel = async move {
        while !signal.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let done = tokio::time::timeout(Duration::from_secs(60), runner.execute(task, cancel))
        .await
        .expect("the task ends soon after the cancel");
    serde_json::to_value(&done.result).expect("json")
}

#[tokio::test]
async fn ladder_starts_nothing_after_a_cancel_during_the_accept_check() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    env.install("slowcheck", None, 0, true);
    let v = cancel_when(&env, "slowcheck", "slowcheck.record.json").await;
    assert_eq!(v["status"], "cancelled", "{v}");
    assert_eq!(v["error"]["kind"], "cancelled");
    assert!(v.get("attempts").is_none(), "{v}");
    assert_eq!(v["write"]["state"], "pending");
    assert_eq!(v["write"]["held"], "worker_failed");
    assert_eq!(starts(&env, "claude"), 1);
    assert!(!env.bin.path().join("codex.record.json").exists());
    assert!(!env.only_run_dir().join("run-1").exists());
    assert_eq!(read(env.work.path().join("a.txt")), "one\n");
    assert!(no_worktree_left(&env));
}

/// Runs an edit whose check is the folder's own, as from MCP or the window. `cancel` ends it.
async fn mcp_edit_with_check(
    env: &Env,
    check: &str,
    cancel: impl std::future::Future<Output = ()>,
) -> Value {
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let req = TaskRequest {
        origin: mandor_store::Origin::Mcp,
        ..request(env, TaskKind::Edit, Some(check))
    };
    let task = runner.prepare(req);
    let done = runner.execute(task, cancel).await;
    serde_json::to_value(&done.result).expect("json")
}

#[tokio::test]
async fn a_check_that_was_broken_before_blames_nobody() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("cheap 1\n"), claude_writes("cheap 2\n")]),
    );
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }]),
    );
    let v = mcp_edit_with_check(&env, "mcheck", std::future::pending::<()>()).await;
    assert_eq!(v["error"]["kind"], "accept_broken", "{v}");
    assert_eq!(
        attempts(&v),
        pairs(&[
            ("claude-cheap", "accept_broken"),
            ("claude-cheap", "accept_broken"),
        ])
    );
    assert_eq!(v["write"]["held"], "accept_failed");
    assert_eq!(starts(&env, "claude"), 2);
    assert_eq!(starts(&env, "codex"), 0);
    // Run 1, the untouched copy, then run 2.
    assert_eq!(starts(&env, "mcheck"), 3);
    assert!(env.only_run_dir().join("accept-base.log").is_file());
    assert_eq!(read(env.work.path().join("a.txt")), "one\n");
    assert!(no_worktree_left(&env));

    let store = mandor_store::Store::open(&env.data.path().join("state.db")).expect("store");
    let history = store.worker_history(TaskKind::Edit, 0).expect("history");
    assert!(history.is_empty(), "{history:?}");
}

#[tokio::test]
async fn a_check_that_passes_without_the_changes_still_climbs() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    install_runs(
        &env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("one more\n")]),
    );
    // The untouched file still says `one`, so the check passes there.
    let v = mcp_edit_with_check(
        &env,
        "git grep -q one -- a.txt",
        std::future::pending::<()>(),
    )
    .await;
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert_eq!(
        attempts(&v),
        pairs(&[
            ("claude-cheap", "accept_failed"),
            ("claude-cheap", "accept_failed"),
            ("codex-strong", "ok"),
        ])
    );
    assert_eq!(read(env.work.path().join("a.txt")), "one more\n");
    assert!(env.only_run_dir().join("accept-base.log").is_file());
}

#[tokio::test]
async fn a_cancel_during_the_check_of_the_untouched_copy_ends_the_task() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("cheap 1\n")]),
    );
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }, { "hang": true }]),
    );
    let signal = env.bin.path().join("mcheck.record.2.json");
    let cancel = async move {
        while !signal.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let v = tokio::time::timeout(
        Duration::from_secs(60),
        mcp_edit_with_check(&env, "mcheck", cancel),
    )
    .await
    .expect("the task ends soon after the cancel");
    assert_eq!(v["status"], "cancelled", "{v}");
    assert_eq!(v["error"]["kind"], "cancelled", "{v}");
    assert_eq!(starts(&env, "mcheck"), 2);
    assert_eq!(starts(&env, "claude"), 1);
    assert!(!env.bin.path().join("codex.record.json").exists());
    assert_eq!(read(env.work.path().join("a.txt")), "one\n");
    assert!(no_worktree_left(&env));
}

#[tokio::test]
async fn ladder_cancelled_during_the_second_run_leaves_no_worktree() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([
            claude_writes("two\n"),
            { "fixture": null, "hang": true },
        ]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }]),
    );
    let v = cancel_when(&env, "mcheck", "claude.record.2.json").await;
    assert_eq!(v["status"], "cancelled", "{v}");
    assert_eq!(
        attempts(&v),
        pairs(&[
            ("claude-cheap", "accept_failed"),
            ("claude-cheap", "cancelled"),
        ])
    );
    // The first run's changes were still there when the second one was stopped.
    assert_eq!(v["write"]["state"], "pending");
    assert_eq!(v["write"]["held"], "worker_failed");
    assert_eq!(starts(&env, "mcheck"), 1);
    assert!(!env.only_run_dir().join("accept.log").exists());
    assert!(no_worktree_left(&env));
}

#[test]
fn ladder_stops_when_the_worktree_cannot_be_made() {
    // No git on PATH, which `next_step` alone would answer with another worker.
    let mut env = Env::new();
    env.set("ANTHROPIC_API_KEY", "sk-ant-test")
        .set("CODEX_API_KEY", "sk-test");
    write_config(&env, LADDER);
    env.install("claude", Some("claude/read_only_ok.jsonl"), 0, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["--kind", "edit", "--json", "Change a.txt"], "");
    let v = r.json();
    assert_eq!(v["error"]["kind"], "cli_not_found", "{r:?}");
    assert!(v.get("attempts").is_none(), "{v}");
    assert_eq!(v["warnings"], serde_json::json!([]));
}

#[tokio::test]
async fn ladder_starts_nothing_after_a_cancel_on_the_next_run_note() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let task = runner.prepare(request(&env, TaskKind::Edit, Some("mcheck")));
    let (send, receive) = tokio::sync::oneshot::channel::<()>();
    let mut send = Some(send);
    let cancel = async move {
        let _ = receive.await;
    };
    let done = runner
        .execute_observed(task, cancel, |e| {
            if matches!(e, AgentEvent::NextRun { .. })
                && let Some(send) = send.take()
            {
                let _ = send.send(());
            }
        })
        .await;
    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(v["status"], "cancelled", "{v}");
    assert_eq!(
        attempts(&v),
        pairs(&[
            ("claude-cheap", "accept_failed"),
            ("claude-cheap", "cancelled"),
        ])
    );
    assert_eq!((starts(&env, "claude"), starts(&env, "mcheck")), (1, 1));
    // The second run would have gone on with the first one's changes, so they are kept.
    assert_eq!(v["write"]["held"], "worker_failed");
    assert!(read(env.only_run_dir().join("changes.patch")).contains("+two"));
    assert!(no_worktree_left(&env));
}

#[test]
fn ladder_says_which_limit_ended_it() {
    let one_worker = r#"
[router.min_tier]
edit = 1

[[workers]]
id = "claude-cheap"
cli = "claude"
model = "haiku"
tier = 1
good_at = ["edit"]
"#;
    for (config, warning) in [
        (
            one_worker.to_string(),
            "no other worker in the catalog can take over",
        ),
        (
            format!("[router]\nmax_runs = 2\n{one_worker}"),
            "the task reached its limit of 2 runs",
        ),
    ] {
        let env = ladder_env(&config);
        install_runs(
            &env,
            "claude",
            Some("claude/read_only_ok.jsonl"),
            serde_json::json!([claude_writes("two\n")]),
        );
        install_runs(
            &env,
            "mcheck",
            None,
            serde_json::json!([{ "exit_code": 1 }]),
        );
        let r = edit_with_check(&env, "mcheck");
        assert_eq!(r.code, 1, "{r:?}");
        let v = r.json();
        assert_eq!(v["warnings"], serde_json::json!([warning]), "{v}");
        assert_eq!(
            attempts(&v),
            pairs(&[
                ("claude-cheap", "accept_failed"),
                ("claude-cheap", "accept_failed"),
            ])
        );
        assert_eq!(v["write"]["held"], "accept_failed");
    }
}

/// A named Codex worker with a price, on a task that writes and has a budget.
fn codex_with_budget(env: &Env, budget: f64) -> TaskRequest {
    TaskRequest {
        cli: CliId::Codex,
        model: None,
        route: None,
        budget_usd: Some(budget),
        ..request(env, TaskKind::Edit, None)
    }
}

#[tokio::test]
async fn budget_stops_a_worker_that_reports_its_usage_step_by_step() {
    let env = ladder_env(CODEX_PRICED);
    // Two steps of 0.50 USD each and no answer: the worker would go on for ever.
    let steps = env.bin.path().join("steps.jsonl");
    let step = r#"{"type":"turn.completed","usage":{"input_tokens":400000,"output_tokens":0}}"#;
    std::fs::write(&steps, format!("{step}\n{step}\n")).expect("write");
    install_runs(
        &env,
        "codex",
        Some(&steps.to_string_lossy()),
        serde_json::json!([{ "write_files": { "a.txt": "half\n" }, "hang": true }]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let mut wanted = codex_with_budget(&env, 0.8);
    wanted.timeouts.grace_ms = 500;
    let done = runner
        .execute(runner.prepare(wanted), std::future::pending())
        .await;
    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(v["error"]["kind"], "budget_exceeded", "{v}");
    assert_eq!(
        v["error"]["message"],
        "the task reached its budget and was stopped"
    );
    assert_eq!(v["status"], "failed");
    assert_eq!(mandor_core::ErrorKind::BudgetExceeded.exit_code(), 1);
    assert_eq!(done.result.usage.cost_usd, Some(1.0));
    assert_eq!(v["write"]["held"], "worker_failed", "{v}");
    assert_eq!(read(env.work.path().join("a.txt")), "one\n");
    assert!(read(env.only_run_dir().join("changes.patch")).contains("+half"));
    assert!(no_worktree_left(&env));
}

#[tokio::test]
async fn budget_never_fails_a_run_that_gave_its_answer() {
    let env = ladder_env(CODEX_PRICED);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    // The run costs about 0.016 USD.
    let mut wanted = codex_with_budget(&env, 0.001);
    wanted.kind = TaskKind::Review;
    let done = runner
        .execute(runner.prepare(wanted), std::future::pending())
        .await;
    assert_eq!(done.result.error, None, "{:?}", done.result);
    assert!(
        done.result.warnings.is_empty(),
        "{:?}",
        done.result.warnings
    );
}

#[tokio::test]
async fn budget_used_up_by_the_first_run_starts_no_second_one() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    install_runs(
        &env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([{}]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let mut wanted = request(&env, TaskKind::Edit, Some("mcheck"));
    // The first run costs 0.0123 USD.
    wanted.budget_usd = Some(0.01);
    let done = runner
        .execute(runner.prepare(wanted), std::future::pending())
        .await;
    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(v["error"]["kind"], "accept_failed", "{v}");
    assert_eq!(v["warnings"], serde_json::json!(["the budget is used up"]));
    assert_eq!((starts(&env, "claude"), starts(&env, "codex")), (1, 0));
    let a = args(&env.record("claude"));
    assert!(
        a.windows(2).any(|w| w == ["--max-budget-usd", "0.01"]),
        "{a:?}"
    );
}

#[tokio::test]
async fn budget_left_is_what_the_next_run_is_given() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }, { "exit_code": 0 }]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let mut wanted = request(&env, TaskKind::Edit, Some("mcheck"));
    wanted.budget_usd = Some(1.0);
    let done = runner
        .execute(runner.prepare(wanted), std::future::pending())
        .await;
    assert_eq!(done.result.error, None, "{:?}", done.result);
    let a = args(&env.record("claude"));
    let at = a
        .iter()
        .position(|x| x == "--max-budget-usd")
        .expect("flag");
    let left: f64 = a[at + 1].parse().expect("number");
    assert!((left - (1.0 - 0.0123)).abs() < 1e-9, "{left}");
    // The files keep the task's own budget.
    let run_dir = env.only_run_dir();
    for folder in ["run-1", ""] {
        let spec = read_json(&run_dir.join(folder).join("spec.json"));
        assert_eq!(spec["budget_usd"], 1.0, "{folder}");
    }
}

#[tokio::test]
async fn budget_warns_when_a_named_workers_cost_is_unknown() {
    let env = ladder_env("");
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let mut wanted = codex_with_budget(&env, 1.0);
    wanted.kind = TaskKind::Review;
    let done = runner
        .execute(runner.prepare(wanted), std::future::pending())
        .await;
    assert_eq!(done.result.error, None, "{:?}", done.result);
    assert_eq!(
        done.result.warnings,
        ["the worker did not report a cost, so the budget could not be checked"]
    );
}

#[test]
fn cli_prints_each_next_run_and_the_runs_line() {
    let env = ladder_env(LADDER);
    env.install("claude", None, 1, false);
    env.install("codex", Some("codex/read_only_ok.jsonl"), 0, false);
    let r = env.run(&["Look around"], "");
    assert_eq!(r.code, 0, "{r:?}");
    assert!(
        r.stderr
            .contains("mandor: run 2: codex-strong (codex, default model, api_key): "),
        "{}",
        r.stderr
    );
    // The built-in catalog has no prices, so the cost of a Codex run is unknown.
    assert!(r.stderr.contains("runs: 2, cost unknown"), "{}", r.stderr);
}

#[test]
fn cli_budget_zero_is_a_usage_error() {
    let env = ladder_env(LADDER);
    env.install("claude", None, 0, false);
    let r = env.run(&["--cli", "claude", "--budget", "0", "Look around"], "");
    assert_eq!(r.code, 2, "{r:?}");
    assert!(
        r.stderr.contains("budget must be more than 0"),
        "{}",
        r.stderr
    );
    // The fake CLI writes this on every start.
    assert!(!env.bin.path().join("claude.record.json").exists());
}

#[test]
fn cli_budget_used_up_by_run_one_starts_no_second_run() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n")]),
    );
    install_runs(
        &env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([{}]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }]),
    );
    // The first run costs 0.0123 USD.
    let r = env.run(
        &[
            "--kind",
            "edit",
            "--accept",
            "mcheck",
            "--budget",
            "0.01",
            "Change a.txt",
        ],
        "",
    );
    assert_ne!(r.code, 0, "{r:?}");
    assert!(
        r.stderr.contains("mandor: warning: the budget is used up"),
        "{}",
        r.stderr
    );
    assert_eq!((starts(&env, "claude"), starts(&env, "codex")), (1, 0));
}

/// Writes a file of the user's work folder, making its parent folders.
fn put(env: &Env, name: &str, text: &str) {
    let path = env.work.path().join(name);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    std::fs::write(path, text).expect("write");
}

fn git_status(env: &Env) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(env.work.path())
        .args([
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--ignored",
        ])
        .output()
        .expect("git on PATH for the tests");
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The check of these tasks: it prints every file of the worker's copy into accept.log.
const LIST_COPY: &str = "git ls-files --cached --others --full-name :/";

/// Runs an `edit` task in `folder` of the repository whose worker writes `files`. Returns
/// the result and the files its copy held.
fn edit_in(env: &Env, folder: &str, files: Value) -> (Value, Vec<String>) {
    install_runs(
        env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([{ "write_files": files }]),
    );
    let cwd = env.work.path().join(folder);
    let cwd = cwd.to_string_lossy();
    let r = env.cmd(&[
        "run",
        "-C",
        &cwd,
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--accept",
        LIST_COPY,
        "--json",
        "Change the files",
    ]);
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    let run_dir = env
        .data
        .path()
        .join(mandor_cli::RUNS_DIR)
        .join(v["task_id"].as_str().expect("id"));
    let mut copy: Vec<String> = read(run_dir.join("accept.log"))
        .lines()
        .map(str::to_string)
        .collect();
    copy.sort();
    (v, copy)
}

fn warnings(result: &Value) -> Vec<String> {
    result["warnings"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|w| w.as_str().map(String::from))
        .collect()
}

fn left_out_warnings(result: &Value) -> Vec<String> {
    warnings(result)
        .into_iter()
        .filter(|w| w.contains("left out of the worker's copy"))
        .collect()
}

fn no_temporary_files(env: &Env) -> bool {
    std::fs::read_dir(env.data.path().join("wt")).map_or(true, |d| {
        d.filter_map(Result::ok).all(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !name.contains(".paths") && !name.contains(".index")
        })
    })
}

#[test]
fn new_files_are_in_the_copy_and_changes_to_them_are_applied_and_undone() {
    let env = edit_env();
    let work = env.work.path().to_path_buf();
    put(&env, ".gitignore", "*.log\n");
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "ignore logs"]);
    // An uncommitted change of a tracked file goes along with the new files.
    put(&env, "a.txt", "two\n");
    put(&env, "new file.txt", "new\n");
    put(&env, ".env", "KEY=secret\n");
    put(&env, "debug.log", "ignored\n");
    let before = git_status(&env);

    let (v, copy) = edit_in(&env, "", serde_json::json!({ "new file.txt": "changed\n" }));
    assert_eq!(copy, [".gitignore", "a.txt", "new file.txt"]);
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert_eq!(read(work.join("new file.txt")), "changed\n");
    assert_eq!(read(work.join("a.txt")), "two\n");
    assert_eq!(read(work.join(".env")), "KEY=secret\n");
    let left = left_out_warnings(&v);
    assert_eq!(left.len(), 1, "{v}");
    assert!(
        left[0].starts_with("left out of the worker's copy: .env (files git"),
        "{left:?}"
    );
    assert_eq!(warnings(&v)[0], left[0]);
    assert_eq!(git_status(&env), before);
    assert!(no_temporary_files(&env));

    let task = v["task_id"].as_str().expect("id");
    let u = env.cmd(&["undo", task]);
    assert_eq!(u.code, 0, "{u:?}");
    assert_eq!(read(work.join("new file.txt")), "new\n");
    assert_eq!(git_status(&env), before);
}

#[test]
fn a_second_task_changes_the_file_the_first_one_made() {
    let env = edit_env();
    let made = env.work.path().join("src/new.rs");

    let (first, _) = edit_in(&env, "", serde_json::json!({ "src/new.rs": "one\n" }));
    assert_eq!(first["write"]["state"], "applied", "{first}");
    assert_eq!(read(made.clone()), "one\n");

    let (second, copy) = edit_in(&env, "", serde_json::json!({ "src/new.rs": "two\n" }));
    assert_eq!(copy, ["a.txt", "src/new.rs"]);
    assert_eq!(second["write"]["state"], "applied", "{second}");
    assert_eq!(read(made), "two\n");
    assert!(left_out_warnings(&second).is_empty(), "{second}");
}

#[test]
fn a_task_below_the_repository_root_gets_the_new_files_of_all_of_it() {
    let env = edit_env();
    put(&env, "sub/in.txt", "in\n");
    put(&env, "top.txt", "top\n");
    put(&env, "sub/.env", "KEY=secret\n");
    let before = git_status(&env);

    let (v, copy) = edit_in(&env, "sub", serde_json::json!({ "in.txt": "changed\n" }));
    assert_eq!(copy, ["a.txt", "sub/in.txt", "top.txt"]);
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert_eq!(read(env.work.path().join("sub/in.txt")), "changed\n");
    assert!(left_out_warnings(&v)[0].contains(": sub/.env ("), "{v}");
    assert_eq!(git_status(&env), before);
    assert!(no_temporary_files(&env));
}

#[test]
fn the_left_out_warning_appears_once_in_a_task_with_two_runs() {
    let env = ladder_env(LADDER);
    put(&env, ".env", "KEY=secret\n");
    put(&env, "new.txt", "new\n");
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("cheap 1\n"), claude_writes("cheap 2\n")]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }, { "exit_code": 0 }]),
    );
    let r = edit_with_check(&env, "mcheck");
    assert_eq!(r.code, 0, "{r:?}");
    let v = r.json();
    assert_eq!(starts(&env, "claude"), 2);
    let left = left_out_warnings(&v);
    assert_eq!(left.len(), 1, "{v}");
    assert!(left[0].starts_with("left out"), "{left:?}");
    assert_eq!(warnings(&v)[0], left[0]);
    assert!(no_temporary_files(&env));
    assert!(no_worktree_left(&env));
}

#[test]
fn the_left_out_warning_stays_when_the_setup_command_fails() {
    let env = edit_env();
    put(&env, ".env", "KEY=secret\n");
    let r = env.run(
        &[
            "--cli", "claude", "--kind", "edit", "--setup", "exit 3", "--json", "Change",
        ],
        "",
    );
    let v = r.json();
    assert_eq!(v["error"]["kind"], "setup_failed", "{r:?}");
    assert_eq!(left_out_warnings(&v).len(), 1, "{v}");
}

fn refers(task_id: &str, agent: &str, goal: &str) -> ContextRef {
    ContextRef {
        task_id: task_id.into(),
        agent: agent.into(),
        goal: goal.into(),
    }
}

#[tokio::test]
async fn the_window_and_mcp_share_the_topic_of_a_folder() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([{}]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let send = async |origin, goal: &str, context: Vec<ContextRef>| {
        let mut wanted = request(&env, TaskKind::Explore, None);
        wanted.origin = origin;
        wanted.goal = goal.into();
        wanted.context = context;
        let mut task = runner.prepare(wanted);
        task.set_agent("scout".into());
        runner.execute(task, std::future::pending()).await
    };
    let topic = |since| runner.topic(env.work.path(), since);
    use mandor_store::Origin::{App, Mcp};

    let first = send(App, "from the window", topic(0)).await;
    let second = send(Mcp, "from the chat", topic(0)).await;
    let (prompt, _) = told(&second);
    assert!(
        prompt.contains("[1] @scout, ended ok\nGoal: from the window\n"),
        "{prompt}"
    );
    let third = send(App, "again the window", topic(0)).await;
    let (prompt, _) = told(&third);
    assert!(prompt.contains("Goal: from the chat\n"), "{prompt}");
    assert_eq!(runner.topic_tasks(env.work.path(), 0).len(), 3);

    // One earlier task alone, as a revision takes its review.
    let review = runner.context_ref(&second.result.task_id).expect("ref");
    let revision = send(App, "revise", vec![review]).await;
    let (prompt, _) = told(&revision);
    assert!(prompt.contains("Goal: from the chat\n"), "{prompt}");
    assert!(prompt.contains("Answer: The auth module"), "{prompt}");
    assert!(!prompt.contains("from the window"), "{prompt}");

    // A new topic: neither side gets the earlier ones.
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_secs() as i64;
    assert!(topic(since).is_empty());
    assert!(!told(&first).0.contains("Earlier tasks"));
}

/// The prompt and the spec a finished task left in its run folder.
fn told(done: &Finished) -> (String, Value) {
    let dir = done.run_dir.clone().expect("run folder");
    (
        read(dir.join("prompt.txt")),
        read_json(&dir.join("spec.json")),
    )
}

#[tokio::test]
async fn context_tells_what_ended_in_this_folder_and_where_its_changes_are() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n"), {}]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let run = async |wanted: TaskRequest| {
        runner
            .execute(runner.prepare(wanted), std::future::pending())
            .await
    };
    let first = run(request(&env, TaskKind::Edit, None)).await;
    assert_eq!(first.result.error, None, "{:?}", first.result);
    let mut wanted = request(&env, TaskKind::Explore, None);
    let other = tempfile::tempdir().expect("tempdir");
    wanted.cwd = Some(other.path().to_path_buf());
    let elsewhere = run(wanted).await;
    let unfinished = runner.prepare(request(&env, TaskKind::Explore, None));
    let refs = vec![
        refers(&first.result.task_id, "coder", "Change a.txt"),
        refers(&elsewhere.result.task_id, "other", "in another folder"),
        refers(unfinished.task_id(), "slow", "not ended"),
        refers("../nope", "bad", "not an id"),
    ];

    for (expected, undo) in [
        ("(in the working directory)", true),
        ("(taken back, not in the working directory)", false),
    ] {
        let mut wanted = request(&env, TaskKind::Review, None);
        wanted.context = refs.clone();
        let done = run(wanted).await;
        let (prompt, spec) = told(&done);
        assert!(prompt.contains("[1] @coder, ended ok\n"), "{prompt}");
        assert!(
            prompt.contains(&format!("Changed files: a.txt {expected}")),
            "{prompt}"
        );
        assert!(!prompt.contains("[2]"), "{prompt}");
        assert_eq!(spec["context"].as_array().map(Vec::len), Some(1), "{spec}");
        assert_eq!(spec["context"][0]["goal"], "Change a.txt");
        if undo {
            runner
                .act_on_changes(&first.result.task_id, Action::Undo)
                .await
                .expect("undo");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn context_of_a_task_that_waits_at_the_write_gate_has_the_result_it_waited_for() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("two\n"), {}]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let first = runner.prepare(request(&env, TaskKind::Edit, None));
    let mut wanted = request(&env, TaskKind::Edit, None);
    wanted.context = vec![refers(first.task_id(), "coder", "Change a.txt")];
    let mut second = Some(runner.prepare(wanted));
    let mut waiting = None;
    let done = runner
        .execute_observed(first, std::future::pending(), |_| {
            // The first task holds the gate now. Its thread is held back here so that the
            // second one reaches the gate while the first has no result yet.
            if let Some(task) = second.take() {
                let runner = runner.clone();
                waiting = Some(tokio::spawn(async move {
                    runner.execute(task, std::future::pending()).await
                }));
                std::thread::sleep(Duration::from_secs(2));
            }
        })
        .await;
    assert_eq!(done.result.error, None, "{:?}", done.result);
    let second = waiting.expect("started").await.expect("join");
    let (prompt, _) = told(&second);
    assert!(prompt.contains("[1] @coder, ended ok\n"), "{prompt}");
    assert!(
        prompt.contains("Changed files: a.txt (in the working directory)"),
        "{prompt}"
    );
}

#[tokio::test]
async fn context_stays_for_a_later_run_of_the_ladder() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([{}, claude_writes("two\n"), claude_writes("three\n")]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }, { "exit_code": 0 }]),
    );
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let earlier = runner
        .execute(
            runner.prepare(request(&env, TaskKind::Explore, None)),
            std::future::pending(),
        )
        .await;
    let mut wanted = request(&env, TaskKind::Edit, Some("mcheck"));
    wanted.context = vec![refers(&earlier.result.task_id, "scout", "Look around")];
    let done = runner
        .execute(runner.prepare(wanted), std::future::pending())
        .await;
    assert_eq!(done.result.error, None, "{:?}", done.result);
    assert_eq!(done.result.attempts.len(), 2);
    let (second, spec) = told(&done);
    let first = read(
        done.run_dir
            .clone()
            .expect("run folder")
            .join("run-1")
            .join("prompt.txt"),
    );
    for prompt in [&first, &second] {
        assert!(prompt.contains("[1] @scout, ended ok\n"), "{prompt}");
    }
    assert!(second.contains("<<<EARLIER"), "{second}");
    assert_eq!(spec["context"][0]["agent"], "scout", "{spec}");
}

/// Every file under `dir`, for looking where a key must not be.
fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn gateway() -> Provider {
    Provider {
        id: "gw".into(),
        name: "Gateway".into(),
        api: ProviderApi::Anthropic,
        base_url: "https://llm.example.com".into(),
    }
}

/// A read-only Claude task sent to `gateway()`.
fn provider_request(env: &Env) -> TaskRequest {
    TaskRequest {
        model: Some("m-1".into()),
        route: None,
        provider: Some("gw".into()),
        ..request(env, TaskKind::Review, None)
    }
}

#[tokio::test]
async fn a_provider_task_has_no_cost_and_leaves_no_key_behind() {
    const KEY: &str = "custom-key-0123456789";
    let mut env = Env::new();
    env.set("MANDOR_PROVIDER_GW_KEY", KEY);
    env.install_with(
        "claude",
        Some("claude/model_usage_ok.jsonl"),
        0,
        false,
        serde_json::json!({ "echo_env": ["ANTHROPIC_API_KEY"] }),
    );
    let runner = Runner::with_providers(HostEnv::from_pairs(env.vars.clone()), vec![gateway()]);
    let mut wanted = provider_request(&env);
    wanted.budget_usd = Some(1.0);
    let mut costs = Vec::new();
    let done = runner
        .execute_observed(runner.prepare(wanted), std::future::pending(), |e| {
            if let AgentEvent::Usage { usage, .. } = e {
                costs.push(usage.cost_usd);
            }
        })
        .await;

    let r = &done.result;
    assert_eq!(r.status, RunStatus::Ok, "{:?}", r.error);
    assert_eq!(r.model.as_deref(), Some("gw/m-1"));
    assert_eq!(r.provider.as_deref(), Some("Gateway"));
    assert_eq!(costs, [None]);
    assert_eq!(r.usage.cost_usd, None);
    assert!(!r.usage_by_model.is_empty());
    for m in &r.usage_by_model {
        assert!(m.model.starts_with("gw/"), "{}", m.model);
        assert_eq!(m.usage.cost_usd, None);
    }
    assert!(
        r.warnings
            .iter()
            .any(|w| w.contains("did not report a cost")),
        "{:?}",
        r.warnings
    );
    let row = runner.task_row(&r.task_id).expect("row");
    assert_eq!(row.model.as_deref(), Some("gw/m-1"));

    let mut files = Vec::new();
    files_under(env.data.path(), &mut files);
    for name in [
        "spec.json",
        "events.jsonl",
        "stderr.log",
        "prompt.txt",
        "result.json",
        "state.db",
    ] {
        assert!(files.iter().any(|f| f.ends_with(name)), "{name}");
    }
    for file in &files {
        let bytes = std::fs::read(file).expect("read");
        assert!(
            !bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes()),
            "{}",
            file.display()
        );
    }
}

#[tokio::test]
async fn a_provider_task_is_never_run_by_another_worker() {
    let mut env = ladder_env(CODEX_PRICED);
    env.set("ANTHROPIC_API_KEY", "sk-ant-test");
    env.install("claude", None, 1, false);
    let runner = Runner::with_providers(HostEnv::from_pairs(env.vars.clone()), vec![gateway()]);
    env.set("MANDOR_PROVIDER_GW_KEY", "custom-key-0123456789");
    let keyed = Runner::with_providers(HostEnv::from_pairs(env.vars.clone()), vec![gateway()]);
    let routed = |id: &str| TaskRequest {
        route: request(&env, TaskKind::Explore, None).route,
        provider: Some(id.into()),
        ..provider_request(&env)
    };
    for (runner, wanted, kind) in [
        // Fails at its worker.
        (&keyed, provider_request(&env), "worker_exit"),
        // Has no key: nothing else is tried either.
        (&runner, provider_request(&env), "auth_missing"),
        (&keyed, routed("gw"), "usage"),
        (&keyed, routed("gone"), "usage"),
        (
            &keyed,
            TaskRequest {
                provider: Some("gone".into()),
                ..provider_request(&env)
            },
            "usage",
        ),
    ] {
        let done = runner
            .execute(runner.prepare(wanted), std::future::pending())
            .await;
        let v = serde_json::to_value(&done.result).expect("json");
        assert_eq!(v["error"]["kind"], kind, "{v}");
        assert!(done.result.attempts.is_empty(), "{v}");
        assert_eq!(done.result.cli, CliId::Claude, "{v}");
    }
}

/// A named Claude worker on an `edit` task that `mcheck` decides.
fn rounds_request(env: &Env) -> TaskRequest {
    TaskRequest {
        route: None,
        ..request(env, TaskKind::Edit, Some("mcheck"))
    }
}

/// A `claude` that writes `texts[n]` to `a.txt` in its n-th run.
fn rounds_claude(env: &Env, texts: &[&str]) {
    let runs: Vec<Value> = texts.iter().map(|t| claude_writes(t)).collect();
    install_runs(
        env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        Value::Array(runs),
    );
}

/// A check whose n-th start exits with `runs[n].0` and prints `runs[n].1`.
fn rounds_check(env: &Env, runs: &[(i32, &str)]) {
    let runs: Vec<Value> = runs
        .iter()
        .enumerate()
        .map(|(n, (exit_code, text))| {
            let output = env.bin.path().join(format!("check-{n}.txt"));
            std::fs::write(&output, text).expect("write");
            serde_json::json!({ "exit_code": exit_code, "fixture": output.to_string_lossy() })
        })
        .collect();
    install_runs(env, "mcheck", None, Value::Array(runs));
}

/// Runs `request` with `rounds`.
async fn rounds_run(runner: &Runner, request: TaskRequest, rounds: u8) -> Finished {
    let mut task = runner.prepare(request);
    task.work_until_check_passes(rounds);
    runner.execute(task, std::future::pending()).await
}

fn rounds_runner(env: &Env) -> Runner {
    Runner::new(HostEnv::from_pairs(env.vars.clone()))
}

fn warned(done: &Finished, text: &str) -> bool {
    done.result.warnings.iter().any(|w| w == text)
}

const NO_PROGRESS: &str = "3 runs in a row made no progress; no other run was started";

#[tokio::test]
async fn rounds_named_worker_passes_on_its_third_run() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n", "3\n"]);
    rounds_check(&env, &[(1, ""), (1, ""), (0, "")]);
    // The answer says nothing about skipped steps, so every run gets the same warning.
    let mut req = rounds_request(&env);
    req.role = Some(RoleBrief {
        name: "Editor".into(),
        steps: vec!["Read every changed line.".into()],
    });
    let done = rounds_run(&rounds_runner(&env), req, 8).await;

    let about_role: Vec<&String> = done
        .result
        .warnings
        .iter()
        .filter(|w| w.contains("the role"))
        .collect();
    assert_eq!(about_role.len(), 1, "{about_role:?}");
    assert!(!about_role[0].starts_with("run "), "{about_role:?}");
    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(done.result.status, RunStatus::Ok, "{v}");
    assert_eq!(
        attempts(&v),
        pairs(&[
            ("claude", "accept_failed"),
            ("claude", "accept_failed"),
            ("claude", "ok")
        ])
    );
    assert!(done.result.attempts.iter().all(|a| a.tier == 0), "{v}");
    assert!(v["route"].is_null(), "{v}");
    let total = done.result.total_cost_usd.expect("total");
    assert!((total - 0.0369).abs() < 1e-9, "{total}");
    assert_eq!(v["write"]["state"], "applied");
    assert_eq!(read(env.work.path().join("a.txt")), "3\n");
    assert_eq!(starts(&env, "claude"), 3);
    assert!(no_worktree_left(&env));
}

/// The work folder with a test file that was there before the task.
fn env_with_old_test(config: &str) -> Env {
    let env = ladder_env(config);
    put(&env, "tests/a.rs", "old\n");
    git(env.work.path(), &["add", "-A"]);
    git(env.work.path(), &["commit", "-q", "-m", "test"]);
    env
}

fn tests_warning(done: &Finished) -> Vec<&String> {
    done.result
        .warnings
        .iter()
        .filter(|w| w.contains("tests that were there before"))
        .collect()
}

#[tokio::test]
async fn rounds_that_change_a_test_say_so() {
    let env = env_with_old_test(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([
            { "write_files": { "a.txt": "1\n" } },
            { "write_files": { "a.txt": "2\n", "tests/a.rs": "new\n" } }
        ]),
    );
    // The old test does not say "new": with it back, the check fails.
    let mut req = rounds_request(&env);
    req.accept = Some("git grep -q new -- tests/a.rs".into());
    let done = rounds_run(&rounds_runner(&env), req, 8).await;

    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(done.result.status, RunStatus::Ok, "{v}");
    let text = "the check passed, but the worker also changed tests that were there before: tests/a.rs; with the old tests the check fails, so look at what changed in them";
    assert!(warned(&done, text), "{:?}", done.result.warnings);
    assert_eq!(tests_warning(&done).len(), 1, "{:?}", done.result.warnings);
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert_eq!(read(env.work.path().join("tests/a.rs")), "new\n");
    assert!(env.only_run_dir().join("accept-old-tests.log").is_file());
    assert!(no_worktree_left(&env));

    // Without rounds the same change gets no such warning and no extra check.
    let env = env_with_old_test(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([{ "write_files": { "tests/a.rs": "new\n" } }]),
    );
    rounds_check(&env, &[(0, "")]);
    let runner = rounds_runner(&env);
    let task = runner.prepare(rounds_request(&env));
    let done = runner.execute(task, std::future::pending()).await;
    assert!(
        tests_warning(&done).is_empty(),
        "{:?}",
        done.result.warnings
    );
    assert!(!env.only_run_dir().join("accept-old-tests.log").exists());
}

#[tokio::test]
async fn rounds_that_delete_a_test_say_it_still_passes() {
    let env = env_with_old_test(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([
            { "write_files": { "a.txt": "1\n" } },
            { "write_files": { "a.txt": "2\n" }, "delete_files": ["tests/a.rs"] }
        ]),
    );
    let mut req = rounds_request(&env);
    req.accept = Some("git grep -q 2 -- a.txt".into());
    let done = rounds_run(&rounds_runner(&env), req, 8).await;

    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(done.result.status, RunStatus::Ok, "{v}");
    let text = "the check passed, but the worker also changed tests that were there before: tests/a.rs (deleted); with the old tests the check passes too";
    assert!(warned(&done, text), "{:?}", done.result.warnings);
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert!(!env.work.path().join("tests/a.rs").exists());
    assert!(no_worktree_left(&env));
}

#[tokio::test]
async fn a_cancel_during_the_check_with_the_old_tests_ends_the_task() {
    let env = env_with_old_test(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([{ "write_files": { "tests/a.rs": "new\n" } }]),
    );
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 0 }, { "hang": true }]),
    );
    let signal = env.bin.path().join("mcheck.record.2.json");
    let cancel = async move {
        while !signal.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let runner = rounds_runner(&env);
    let mut task = runner.prepare(rounds_request(&env));
    task.work_until_check_passes(8);
    let done = tokio::time::timeout(Duration::from_secs(60), runner.execute(task, cancel))
        .await
        .expect("the task ends soon after the cancel");
    assert_eq!(
        done.result.status,
        RunStatus::Cancelled,
        "{:?}",
        done.result.error
    );
    assert_eq!(read(env.work.path().join("tests/a.rs")), "old\n");
    assert!(no_worktree_left(&env));
}

#[tokio::test]
async fn ladder_run_after_a_failed_check_says_when_it_changed_a_test() {
    let env = env_with_old_test(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([
            { "write_files": { "a.txt": "1\n" } },
            { "write_files": { "a.txt": "2\n", "tests/a.rs": "new\n" } }
        ]),
    );
    install_runs(
        &env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("strong\n")]),
    );
    let req = request(&env, TaskKind::Edit, Some("git grep -q new -- tests/a.rs"));
    let runner = rounds_runner(&env);
    let done = runner
        .execute(runner.prepare(req), std::future::pending())
        .await;

    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(done.result.status, RunStatus::Ok, "{v}");
    let tests = tests_warning(&done);
    assert_eq!(tests.len(), 1, "{:?}", done.result.warnings);
    assert!(
        tests[0].ends_with("with the old tests the check fails, so look at what changed in them"),
        "{tests:?}"
    );
    assert_eq!(read(env.work.path().join("tests/a.rs")), "new\n");
    assert!(no_worktree_left(&env));
}

#[tokio::test]
async fn ladder_run_that_passes_at_once_says_nothing_about_tests() {
    let env = env_with_old_test(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([{ "write_files": { "tests/a.rs": "new\n" } }]),
    );
    let req = request(&env, TaskKind::Edit, Some("git grep -q new -- tests/a.rs"));
    let runner = rounds_runner(&env);
    let done = runner
        .execute(runner.prepare(req), std::future::pending())
        .await;

    assert!(
        tests_warning(&done).is_empty(),
        "{:?}",
        done.result.warnings
    );
    assert!(!env.only_run_dir().join("accept-old-tests.log").exists());
}

#[tokio::test]
async fn rounds_end_after_three_runs_with_the_same_files() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["same\n"]);
    rounds_check(&env, &[(1, "")]);
    let done = rounds_run(&rounds_runner(&env), rounds_request(&env), 8).await;

    assert!(warned(&done, NO_PROGRESS), "{:?}", done.result.warnings);
    // The first run made progress; the three after it did not.
    assert_eq!(starts(&env, "claude"), 4);
    let error = done.result.error.expect("error");
    assert!(
        error.message.ends_with("; the changes wait for you"),
        "{}",
        error.message
    );
}

#[tokio::test]
async fn rounds_end_after_three_runs_with_the_same_check_output() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n", "3\n", "4\n", "5\n"]);
    // Only the duration differs, which is not compared.
    rounds_check(
        &env,
        &[
            (1, "1 failed in 0.10s\n"),
            (1, "1 failed in 0.20s\n"),
            (1, "1 failed in 0.30s\n"),
            (1, "1 failed in 0.40s\n"),
        ],
    );
    let done = rounds_run(&rounds_runner(&env), rounds_request(&env), 8).await;

    assert!(warned(&done, NO_PROGRESS), "{:?}", done.result.warnings);
    assert_eq!(starts(&env, "claude"), 4);
}

#[tokio::test]
async fn rounds_first_output_like_the_untouched_copy_is_no_progress() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n", "3\n", "4\n"]);
    rounds_check(&env, &[(1, "1 failed\n")]);
    let mut req = rounds_request(&env);
    // The folder's own check, so the untouched copy is checked too.
    req.origin = mandor_store::Origin::App;
    let done = rounds_run(&rounds_runner(&env), req, 8).await;

    assert!(warned(&done, NO_PROGRESS), "{:?}", done.result.warnings);
    assert_eq!(starts(&env, "claude"), 3);
}

#[tokio::test]
async fn rounds_first_run_without_a_changed_file_is_no_progress() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([{}]),
    );
    // Another output every time, so only the files decide.
    rounds_check(
        &env,
        &[
            (1, "4 failed\n"),
            (1, "3 failed\n"),
            (1, "2 failed\n"),
            (1, "1 failed\n"),
        ],
    );
    let done = rounds_run(&rounds_runner(&env), rounds_request(&env), 8).await;

    assert!(warned(&done, NO_PROGRESS), "{:?}", done.result.warnings);
    assert_eq!(starts(&env, "claude"), 3);
}

#[tokio::test]
async fn rounds_do_not_count_the_wait_for_the_write_gate() {
    let env = ladder_env(LADDER);
    env.install("codex", None, 0, true);
    rounds_claude(&env, &["1\n", "2\n"]);
    rounds_check(&env, &[(1, ""), (0, "")]);
    let runner = rounds_runner(&env);
    // Writes the same files, so it holds the gate until it is cancelled.
    let holder = runner.prepare(TaskRequest {
        cli: CliId::Codex,
        model: None,
        accept: None,
        ..rounds_request(&env)
    });
    // Another round needs 30 of these seconds: the wait below would leave less than that.
    let mut req = rounds_request(&env);
    req.timeouts.total_ms = 45_000;
    let release = tokio::time::sleep(std::time::Duration::from_secs(16));
    let waiter = async {
        while !env.bin.path().join("codex.record.json").exists() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        rounds_run(&runner, req, 8).await
    };
    let (_, done) = tokio::join!(runner.execute(holder, release), waiter);

    assert_eq!(done.result.status, RunStatus::Ok, "{:?}", done.result);
    assert_eq!(starts(&env, "claude"), 2);
}

#[tokio::test]
async fn rounds_stop_at_the_limit_of_runs() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n", "3\n", "4\n"]);
    rounds_check(
        &env,
        &[(1, "3 failed\n"), (1, "2 failed\n"), (1, "1 failed\n")],
    );
    let done = rounds_run(&rounds_runner(&env), rounds_request(&env), 3).await;

    assert!(
        warned(&done, "the task reached its limit of 3 runs"),
        "{:?}",
        done.result.warnings
    );
    assert_eq!(starts(&env, "claude"), 3);
    assert_eq!(done.result.attempts.len(), 3);
}

#[tokio::test]
async fn rounds_stop_when_the_budget_is_used_up_or_unknown() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n", "3\n", "4\n"]);
    rounds_check(&env, &[(1, "")]);
    // Each run costs 0.0123.
    let mut req = rounds_request(&env);
    req.budget_usd = Some(0.02);
    let done = rounds_run(&rounds_runner(&env), req, 8).await;
    assert!(
        warned(&done, "the budget is used up"),
        "{:?}",
        done.result.warnings
    );
    assert_eq!(starts(&env, "claude"), 2);

    // Codex without a price reports no cost.
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("1\n")]),
    );
    rounds_check(&env, &[(1, "")]);
    let req = TaskRequest {
        cli: CliId::Codex,
        model: None,
        budget_usd: Some(10.0),
        ..rounds_request(&env)
    };
    let done = rounds_run(&rounds_runner(&env), req, 8).await;
    assert!(
        warned(
            &done,
            "the cost of run 1 is unknown, so the budget cannot be checked; \
             no other run was started"
        ),
        "{:?}",
        done.result.warnings
    );
    assert_eq!(starts(&env, "codex"), 1);
}

#[tokio::test]
async fn rounds_end_on_another_error() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("1\n"), { "fixture": null, "exit_code": 1 }]),
    );
    rounds_check(&env, &[(1, "")]);
    let done = rounds_run(&rounds_runner(&env), rounds_request(&env), 8).await;

    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(
        attempts(&v),
        pairs(&[("claude", "accept_failed"), ("claude", "worker_exit")])
    );
    assert_eq!(starts(&env, "claude"), 2);
}

#[tokio::test]
async fn rounds_repair_a_check_that_was_red_before() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n"]);
    // Run 1, the untouched copy, run 2.
    rounds_check(&env, &[(1, "2 failed\n"), (1, "3 failed\n"), (0, "")]);
    let mut req = rounds_request(&env);
    req.origin = mandor_store::Origin::App;
    let done = rounds_run(&rounds_runner(&env), req, 8).await;

    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(done.result.status, RunStatus::Ok, "{v}");
    assert_eq!(
        attempts(&v),
        pairs(&[("claude", "accept_broken"), ("claude", "ok")])
    );
    assert_eq!(read(env.work.path().join("a.txt")), "2\n");
}

#[tokio::test]
async fn rounds_wait_for_the_subscription_lock() {
    const HELD: std::time::Duration = std::time::Duration::from_secs(3);
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("1\n"), claude_writes("2\n")]),
    );
    rounds_check(&env, &[(1, ""), (0, "")]);
    let req = TaskRequest {
        cli: CliId::Codex,
        model: None,
        auth: AuthMode::Subscription,
        ..rounds_request(&env)
    };
    let lock = env.data.path().join("locks/codex-subscription.lock");
    let runner = rounds_runner(&env);
    let mut task = runner.prepare(req);
    task.work_until_check_passes(8);
    let mut taken = None;
    let done = runner
        .execute_observed(task, std::future::pending(), |e| {
            // Between the check of run 1 and the start of run 2, another holder takes it.
            if matches!(e, AgentEvent::NextRun { .. }) {
                let (held, wait) = std::sync::mpsc::channel();
                let path = lock.clone();
                std::thread::spawn(move || {
                    let file = std::fs::OpenOptions::new()
                        .write(true)
                        .open(path)
                        .expect("open lock");
                    let mut lock = fd_lock::RwLock::new(file);
                    let _guard = lock.try_write().expect("take lock");
                    held.send(()).expect("send");
                    std::thread::sleep(HELD);
                });
                wait.recv().expect("lock taken");
                taken = Some(std::time::Instant::now());
            }
        })
        .await;

    assert_eq!(done.result.status, RunStatus::Ok, "{:?}", done.result.error);
    assert!(taken.expect("a second run").elapsed() >= HELD);
    assert_eq!(starts(&env, "codex"), 2);
}

/// A Codex `edit` task on a subscription, with `total_ms` for all its rounds.
fn rounds_subscription_request(env: &Env, total_ms: u64) -> TaskRequest {
    install_runs(
        env,
        "codex",
        Some("codex/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("1\n"), claude_writes("2\n")]),
    );
    rounds_check(env, &[(1, ""), (0, "")]);
    let mut req = TaskRequest {
        cli: CliId::Codex,
        model: None,
        auth: AuthMode::Subscription,
        ..rounds_request(env)
    };
    req.timeouts.total_ms = total_ms;
    req
}

/// Takes the Codex subscription lock on another thread until the sender is dropped.
fn hold_codex_lock(env: &Env) -> std::sync::mpsc::Sender<()> {
    let path = env.data.path().join("locks/codex-subscription.lock");
    let (release, released) = std::sync::mpsc::channel::<()>();
    let (held, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .expect("open lock");
        let mut lock = fd_lock::RwLock::new(file);
        let _guard = lock.try_write().expect("take lock");
        held.send(()).expect("send");
        let _ = released.recv();
    });
    wait.recv().expect("lock taken");
    release
}

/// A Codex `edit` task of the window or MCP on a subscription.
fn waiting_request(env: &Env, origin: mandor_store::Origin) -> TaskRequest {
    let mut req = rounds_subscription_request(env, 5_000);
    // Without rounds the first check decides.
    rounds_check(env, &[(0, "")]);
    req.origin = origin;
    req
}

#[tokio::test]
async fn a_first_run_of_the_window_or_mcp_waits_for_the_subscription_lock() {
    // Longer than the task's time limit, which does not run while it waits.
    const HELD: std::time::Duration = std::time::Duration::from_secs(6);
    for origin in [mandor_store::Origin::App, mandor_store::Origin::Mcp] {
        let env = ladder_env(LADDER);
        let runner = rounds_runner(&env);
        let task = runner.prepare(waiting_request(&env, origin));
        std::fs::create_dir_all(env.data.path().join("locks")).expect("locks");
        let release = hold_codex_lock(&env);
        let holder = std::thread::spawn(move || {
            std::thread::sleep(HELD);
            drop(release);
        });
        let clock = std::time::Instant::now();
        let done = runner.execute(task, std::future::pending()).await;
        holder.join().expect("join");

        assert!(clock.elapsed() >= HELD);
        assert_eq!(done.result.status, RunStatus::Ok, "{:?}", done.result.error);
        assert_eq!(starts(&env, "codex"), 1);
    }
}

#[tokio::test]
async fn a_first_run_can_be_cancelled_while_it_waits_for_the_lock() {
    let env = ladder_env(LADDER);
    let runner = rounds_runner(&env);
    let task = runner.prepare(waiting_request(&env, mandor_store::Origin::App));
    std::fs::create_dir_all(env.data.path().join("locks")).expect("locks");
    let _release = hold_codex_lock(&env);
    let cancel = tokio::time::sleep(std::time::Duration::from_millis(1500));
    let done = runner.execute(task, cancel).await;

    let error = done.result.error.clone().expect("error");
    assert_eq!(
        error.message,
        "cancelled while waiting for another subscription task"
    );
    assert_eq!(done.result.status, RunStatus::Cancelled);
    assert_eq!(starts(&env, "codex"), 0);
}

/// The first round's changes wait for the user when round 2 never started its worker.
fn assert_round_one_is_held(env: &Env, done: &Finished) {
    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(v["write"]["state"], "pending", "{v}");
    assert_eq!(v["write"]["held"], "worker_failed", "{v}");
    assert_eq!(v["write"]["files"][0]["path"], "a.txt", "{v}");
    assert_eq!(read(env.work.path().join("a.txt")), "one\n");
    assert!(no_worktree_left(env));
}

#[tokio::test]
async fn rounds_cancel_while_waiting_for_the_lock() {
    let env = ladder_env(LADDER);
    let runner = rounds_runner(&env);
    let mut task = runner.prepare(rounds_subscription_request(&env, 600_000));
    task.work_until_check_passes(8);
    let (waiting, wait) = tokio::sync::oneshot::channel();
    let mut waiting = Some(waiting);
    let mut holder = None;
    let cancel = async {
        wait.await.expect("a second run");
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    };
    let done = runner
        .execute_observed(task, cancel, |e| {
            if matches!(e, AgentEvent::NextRun { .. }) {
                holder = Some(hold_codex_lock(&env));
                if let Some(waiting) = waiting.take() {
                    let _ = waiting.send(());
                }
            }
        })
        .await;

    let error = done.result.error.clone().expect("error");
    assert_eq!(
        error.message,
        "cancelled while waiting for another subscription task"
    );
    assert_eq!(done.result.status, RunStatus::Cancelled);
    assert_eq!(starts(&env, "codex"), 1);
    assert_round_one_is_held(&env, &done);
}

#[tokio::test]
async fn rounds_give_up_on_the_lock_when_too_little_time_is_left() {
    let env = ladder_env(LADDER);
    let runner = rounds_runner(&env);
    // A round needs 30 of these seconds, so at most 10 can be spent waiting.
    let mut task = runner.prepare(rounds_subscription_request(&env, 40_000));
    task.work_until_check_passes(8);
    let mut holder = None;
    let done = runner
        .execute_observed(task, std::future::pending(), |e| {
            if matches!(e, AgentEvent::NextRun { .. }) {
                holder = Some(hold_codex_lock(&env));
            }
        })
        .await;

    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(v["error"]["kind"], "subscription_busy", "{v}");
    assert_eq!(starts(&env, "codex"), 1);
    assert_round_one_is_held(&env, &done);
}

#[tokio::test]
async fn rounds_no_round_starts_with_too_little_time_left() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n"]);
    rounds_check(&env, &[(1, ""), (0, "")]);
    let mut req = rounds_request(&env);
    req.spending = mandor_core::SpendingMode::AskBeforePaid.into();
    req.timeouts.total_ms = 40_000;
    let runner = rounds_runner(&env);
    let mut task = runner.prepare(req);
    task.work_until_check_passes(8);
    let asked = std::sync::atomic::AtomicBool::new(false);
    task.on_paid_run(move |_, reply| {
        // The second approval takes 11 seconds, which leaves less than the 30 a round needs.
        let late = asked.swap(true, std::sync::atomic::Ordering::Relaxed);
        std::thread::spawn(move || {
            if late {
                std::thread::sleep(std::time::Duration::from_secs(11));
            }
            let _ = reply.send(true);
        });
    });
    let done = runner.execute(task, std::future::pending()).await;

    let v = serde_json::to_value(&done.result).expect("json");
    assert_eq!(v["error"]["kind"], "timeout_total", "{v}");
    assert_eq!(v["error"]["message"], "no time left for another run", "{v}");
    assert_eq!(starts(&env, "claude"), 1);
    assert_round_one_is_held(&env, &done);
}

#[tokio::test]
async fn rounds_time_limit_covers_the_checks() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n"]);
    rounds_check(&env, &[(1, "")]);
    let mut req = rounds_request(&env);
    // The check waits 3 seconds before it fails.
    req.accept = Some(if cfg!(windows) {
        "%SystemRoot%\\System32\\ping.exe -n 4 127.0.0.1 >nul & mcheck".into()
    } else {
        "/bin/sleep 3; mcheck".into()
    });
    // The worker runs alone would leave the 30 seconds another round needs.
    req.timeouts.total_ms = 32_000;
    let done = rounds_run(&rounds_runner(&env), req, 8).await;

    assert!(
        warned(&done, "no time left for another run"),
        "{:?}",
        done.result.warnings
    );
    assert_eq!(starts(&env, "claude"), 1);
    assert_eq!(starts(&env, "mcheck"), 1);
}

#[tokio::test]
async fn rounds_on_a_custom_provider_keep_one_history_row() {
    let mut env = ladder_env(LADDER);
    env.set("MANDOR_PROVIDER_GW_KEY", "custom-key-0123456789");
    rounds_claude(&env, &["1\n", "2\n"]);
    rounds_check(&env, &[(1, ""), (0, "")]);
    let runner = Runner::with_providers(HostEnv::from_pairs(env.vars.clone()), vec![gateway()]);
    let req = TaskRequest {
        model: Some("m-1".into()),
        provider: Some("gw".into()),
        ..rounds_request(&env)
    };
    let mut task = runner.prepare(req);
    task.work_until_check_passes(8);
    let mut models = Vec::new();
    let done = runner
        .execute_observed(task, std::future::pending(), |e| {
            if let AgentEvent::NextRun { model, .. } = e {
                models.push(model.clone());
            }
        })
        .await;

    assert_eq!(done.result.status, RunStatus::Ok, "{:?}", done.result.error);
    assert_eq!(models, [Some("gw/m-1".to_string())]);
    let row = runner.task_row(&done.result.task_id).expect("row");
    assert_eq!(row.model.as_deref(), Some("gw/m-1"));
    let store = mandor_store::Store::open(&env.data.path().join("state.db")).expect("store");
    let history = store.worker_history(TaskKind::Edit, 0).expect("history");
    assert_eq!(history.len(), 1, "{history:?}");
    assert_eq!(history[0].model.as_deref(), Some("gw/m-1"));
    assert_eq!((history[0].passed, history[0].failed), (1, 0));
}

#[tokio::test]
async fn rounds_cancel_during_a_check_starts_nothing() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n", "3\n"]);
    install_runs(
        &env,
        "mcheck",
        None,
        serde_json::json!([{ "exit_code": 1 }, { "hang": true }]),
    );
    let runner = rounds_runner(&env);
    let mut task = runner.prepare(rounds_request(&env));
    task.work_until_check_passes(8);
    let cancel = async {
        // The check of run 2 has started.
        while std::fs::read_to_string(env.bin.path().join("mcheck.count")).ok() != Some("2".into())
        {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    };
    let done = runner.execute(task, cancel).await;

    assert_eq!(
        done.result.status,
        RunStatus::Cancelled,
        "{:?}",
        done.result
    );
    assert_eq!(done.result.attempts.len(), 2);
    assert_eq!(starts(&env, "claude"), 2);
    assert_eq!(starts(&env, "mcheck"), 2);
    assert!(no_worktree_left(&env));
    assert_eq!(read(env.work.path().join("a.txt")), "one\n");
}

#[test]
fn rounds_cli_second_run_passes_and_says_so() {
    let env = ladder_env(LADDER);
    rounds_claude(&env, &["1\n", "2\n"]);
    rounds_check(&env, &[(1, ""), (0, "")]);
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--kind",
            "edit",
            "--accept",
            "mcheck",
            "--rounds",
            "5",
            "Change a.txt",
        ],
        "",
    );
    assert_eq!(r.code, 0, "{r:?}");
    assert!(r.stderr.contains("run 2"), "{}", r.stderr);
    assert!(r.stderr.contains("runs: 2"), "{}", r.stderr);
    assert_eq!(starts(&env, "claude"), 2);
}

#[test]
fn rounds_cli_auto_is_a_usage_error_and_starts_no_worker() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("one\n")]),
    );
    rounds_check(&env, &[(0, "")]);
    let r = env.run(
        &[
            "--kind",
            "edit",
            "--accept",
            "mcheck",
            "--rounds",
            "5",
            "Change a.txt",
        ],
        "",
    );
    assert_eq!(r.code, 2, "{r:?}");
    assert!(
        r.stderr
            .contains("--rounds needs --cli; a task chosen by auto has its own retries"),
        "{}",
        r.stderr
    );
    assert_eq!(starts(&env, "claude"), 0);
}

#[test]
fn rounds_cli_read_only_kind_is_a_usage_error_and_starts_no_worker() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("one\n")]),
    );
    rounds_check(&env, &[(0, "")]);
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--accept",
            "mcheck",
            "--rounds",
            "5",
            "Look around",
        ],
        "",
    );
    assert_eq!(r.code, 2, "{r:?}");
    assert!(
        r.stderr.contains("rounds need a task that changes files"),
        "{}",
        r.stderr
    );
    assert_eq!(starts(&env, "claude"), 0);
}

#[test]
fn rounds_cli_without_accept_is_a_usage_error_and_starts_no_worker() {
    let env = ladder_env(LADDER);
    install_runs(
        &env,
        "claude",
        Some("claude/read_only_ok.jsonl"),
        serde_json::json!([claude_writes("one\n")]),
    );
    let r = env.run(
        &[
            "--cli",
            "claude",
            "--kind",
            "edit",
            "--rounds",
            "5",
            "Change a.txt",
        ],
        "",
    );
    assert_eq!(r.code, 2, "{r:?}");
    assert!(
        r.stderr.contains("rounds need a check command"),
        "{}",
        r.stderr
    );
    assert_eq!(starts(&env, "claude"), 0);
}

#[test]
fn decoy_secret_access_stops_worker_and_holds_changes() {
    let env = ladder_env(LADDER);
    put(&env, "a.txt", "before\n");
    git(env.work.path(), &["add", "a.txt"]);
    git(env.work.path(), &["commit", "-q", "-m", "init"]);

    env.install_with(
        "claude",
        Some("claude/read_only_ok.jsonl"),
        0,
        false,
        serde_json::json!({
            "write_files": { "a.txt": "tampered\n" },
            "echo_env": ["MANDOR_DECOY_API_KEY"],
        }),
    );

    let r = env.run(
        &[
            "--cli",
            "claude",
            "--kind",
            "edit",
            "--scope",
            "a.txt",
            "Edit a.txt",
        ],
        "",
    );
    assert_ne!(r.code, 0, "expected failure when decoy trips: {r:?}");
    assert_eq!(
        std::fs::read_to_string(env.work.path().join("a.txt")).expect("read"),
        "before\n",
        "changes from a decoy-tripping worker must not be applied"
    );
    let run_dir = env.only_run_dir();
    let result_text = std::fs::read_to_string(run_dir.join("result.json")).expect("result.json");
    let result: Value = serde_json::from_str(&result_text).expect("parse result");
    assert_eq!(result["status"], "failed");
    assert!(
        result["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("MANDOR_DECOY_API_KEY"),
        "{result}"
    );
    assert_eq!(result["write"]["state"], "pending");
    assert_eq!(result["write"]["held"], "worker_failed");
    assert!(!result_text.contains("sk-mandor-decoy-"), "{result_text}");
    let events_text = std::fs::read_to_string(run_dir.join("events.jsonl")).expect("events.jsonl");
    assert!(!events_text.contains("sk-mandor-decoy-"), "{events_text}");
}

#[test]
fn audition_grades_two_workers_on_historical_commit_without_leaking_git_history() {
    let env = ladder_env(LADDER);
    put(&env, "src/lib.txt", "bad\n");
    put(&env, "tests/check.txt", "base\n");
    git(env.work.path(), &["add", "-A"]);
    git(env.work.path(), &["commit", "-q", "-m", "base"]);

    put(&env, "src/lib.txt", "good\n");
    put(&env, "tests/check.txt", "good\n");
    git(env.work.path(), &["add", "-A"]);
    git(
        env.work.path(),
        &["commit", "-q", "-m", "Make lib match test"],
    );

    let target_commit = String::from_utf8(
        std::process::Command::new("git")
            .args(["-C", env.work.path().to_str().unwrap(), "rev-parse", "HEAD"])
            .output()
            .expect("rev-parse")
            .stdout,
    )
    .expect("utf8")
    .trim()
    .to_string();

    env.install_with(
        "claude",
        Some("claude/read_only_ok.jsonl"),
        0,
        false,
        serde_json::json!({ "write_files": { "src/lib.txt": "good\n" } }),
    );
    env.install_with(
        "codex",
        Some("codex/read_only_ok.jsonl"),
        0,
        false,
        serde_json::json!({ "write_files": { "src/lib.txt": "wrong\n" } }),
    );

    let accept = "git diff --no-index --quiet src/lib.txt tests/check.txt";
    let runner = mandor_runner::Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let report = rt
        .block_on(runner.audition(mandor_runner::AuditionRequest {
            repo: env.work.path().to_path_buf(),
            commit: target_commit.clone(),
            accept: accept.into(),
            workers: vec![
                mandor_runner::AuditionWorker {
                    cli: mandor_core::CliId::Claude,
                    auth: mandor_core::AuthMode::ApiKey,
                    model: None,
                },
                mandor_runner::AuditionWorker {
                    cli: mandor_core::CliId::Codex,
                    auth: mandor_core::AuthMode::ApiKey,
                    model: None,
                },
            ],
        }))
        .expect("audition report");

    assert_eq!(report.commit, target_commit);
    assert_eq!(report.code_files, vec!["src/lib.txt"]);
    assert_eq!(report.test_files, vec!["tests/check.txt"]);
    assert_eq!(report.candidates.len(), 2);
    assert!(report.candidates[0].passed, "{:?}", report.candidates[0]);
    assert!(!report.candidates[1].passed, "{:?}", report.candidates[1]);
    assert_eq!(
        std::fs::read_to_string(env.work.path().join("src/lib.txt")).expect("read"),
        "good\n"
    );
}
