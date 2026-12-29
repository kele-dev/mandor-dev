//! Tasks in a terminal with a stand-in stage: what the runner does before and after the step
//! that a terminal takes over.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mandor_adapters::HostEnv;
use mandor_core::{
    AgentEvent, ApplyMode, ApplyState, AuthMode, CliId, ErrorKind, RunStatus, TaskKind, Timeouts,
};
use mandor_runner::{
    Finished, PATCH_FILE, Runner, StageEnd, StageError, StageFuture, StageRun, TERMINAL_TOTAL,
    Task, TaskRequest, TerminalStage,
};
use mandor_store::Origin;
use serde_json::json;

const SECRET: &str = "sk-secret-of-the-user";

struct Env {
    bin: tempfile::TempDir,
    data: tempfile::TempDir,
    work: tempfile::TempDir,
}

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args([
            "-c",
            "user.name=Mandor Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git");
    assert!(done.status.success(), "git {args:?}");
}

impl Env {
    /// A repository with `a.txt` ("one"), and a fake `codex` on PATH next to git.
    fn new() -> Self {
        let env = Self {
            bin: tempfile::tempdir().expect("tempdir"),
            data: tempfile::tempdir().expect("tempdir"),
            work: tempfile::tempdir().expect("tempdir"),
        };
        let fake = env
            .bin
            .path()
            .join(format!("codex{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(env!("CARGO_BIN_EXE_fakecli"), &fake).expect("copy fakecli");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/codex/read_only_ok.jsonl");
        env.fake(json!({ "fixture": fixture, "exit_code": 0, "hang": false }));
        let work = env.work.path();
        git(work, &["init", "-q"]);
        git(work, &["config", "core.autocrlf", "false"]);
        std::fs::write(work.join("a.txt"), "one\n").expect("write");
        git(work, &["add", "-A"]);
        git(work, &["commit", "-q", "-m", "first"]);
        env
    }

    fn fake(&self, config: serde_json::Value) {
        std::fs::write(self.bin.path().join("codex.fake.json"), config.to_string())
            .expect("config");
    }

    fn runner(&self) -> Runner {
        let git_dir = which::which("git")
            .expect("git on PATH for the tests")
            .parent()
            .expect("git folder")
            .to_path_buf();
        let path = std::env::join_paths([self.bin.path().to_path_buf(), git_dir]).expect("PATH");
        let mut vars = vec![
            ("PATH".to_string(), path.to_string_lossy().into_owned()),
            (
                "MANDOR_DATA_DIR".to_string(),
                self.data.path().to_string_lossy().into_owned(),
            ),
            ("OPENAI_API_KEY".to_string(), SECRET.to_string()),
        ];
        let process = HostEnv::from_process();
        for name in [
            "SystemRoot",
            "ComSpec",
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
        Runner::new(HostEnv::from_pairs(vars))
    }

    fn request(&self, kind: TaskKind, goal: &str) -> TaskRequest {
        TaskRequest {
            goal: goal.into(),
            kind,
            cli: CliId::Codex,
            model: Some("gpt-x".into()),
            effort: None,
            auth: AuthMode::Subscription,
            cwd: Some(self.work.path().to_path_buf()),
            timeouts: Timeouts::for_kind(kind),
            origin: Origin::App,
            allow_experimental: false,
            scope: vec![],
            accept: None,
            apply: ApplyMode::Auto,
            setup: None,
            route: None,
            spending: Default::default(),
            budget_usd: None,
            context: vec![],
            role: None,
            provider: None,
        }
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.work.path().join(name)).unwrap_or_default()
    }

    fn copies(&self) -> usize {
        std::fs::read_dir(self.data.path().join("wt"))
            .map(|d| {
                d.filter_map(Result::ok)
                    .filter(|e| e.path().is_dir())
                    .count()
            })
            .unwrap_or(0)
    }
}

type Script = Box<dyn Fn(&StageRun, usize) -> Result<StageEnd, StageError> + Send + Sync>;

struct Stand {
    runs: Mutex<Vec<StageRun>>,
    /// Ends only after it is told to cancel.
    until_cancelled: bool,
    script: Script,
}

impl TerminalStage for Stand {
    fn run<'a>(
        &'a self,
        run: StageRun,
        started: Box<dyn FnOnce(u32) + Send + 'a>,
        cancel: Pin<&'a mut (dyn Future<Output = ()> + Send)>,
    ) -> StageFuture<'a> {
        Box::pin(async move {
            let number = {
                let mut runs = self.runs.lock().expect("lock");
                runs.push(run.clone());
                runs.len()
            };
            // A stage that cannot start says so without reporting a pid.
            let mut end = (self.script)(&run, number);
            if end.is_ok() {
                started(4_000_000);
                // What the script saw of a started run, such as a closed input.
                end = (self.script)(&run, number);
            }
            if self.until_cancelled {
                cancel.await;
            }
            end
        })
    }
}

fn stand(
    script: impl Fn(&StageRun, usize) -> Result<StageEnd, StageError> + Send + Sync + 'static,
) -> Arc<Stand> {
    Arc::new(Stand {
        runs: Mutex::new(Vec::new()),
        until_cancelled: false,
        script: Box::new(script),
    })
}

fn turn(message: &str) -> Result<StageEnd, StageError> {
    Ok(StageEnd::Turn {
        message: message.into(),
        thread_id: "thread-1".into(),
    })
}

async fn run(runner: &Runner, mut task: Task, stage: &Arc<Stand>) -> Finished {
    task.use_terminal(stage.clone(), None);
    runner.execute(task, std::future::pending()).await
}

fn error(fin: &Finished) -> Option<ErrorKind> {
    fin.result.error.as_ref().map(|e| e.kind)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_is_the_result_and_its_changes_are_collected_after_the_end() {
    let env = Env::new();
    let runner = env.runner();
    let mut task = runner.prepare(env.request(TaskKind::Edit, "Change a.txt"));
    let input = task.live_input();
    let dir = task.run_dir().expect("run dir").to_path_buf();
    let patch = dir.join(PATCH_FILE);
    let id = task.task_id().to_string();
    let steer = input.clone();
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let stage = stand(move |run, _| {
        if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 1 {
            assert!(steer.is_closed(), "steering is refused at once");
        }
        std::fs::write(run.cwd.join("a.txt"), "two\n").expect("write");
        std::fs::write(&run.turn_file, "{}").expect("turn file");
        assert!(!patch.exists(), "nothing is collected while it runs");
        turn(&format!("Done. The key is {SECRET}."))
    });
    task.use_terminal(stage.clone(), None);
    let mut seen = Vec::new();
    let fin = runner
        .execute_observed(task, std::future::pending(), |e| seen.push(e.clone()))
        .await;

    assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    let text = "Done. The key is [key].";
    assert_eq!(fin.result.final_text.as_deref(), Some(text));
    assert_eq!(fin.result.session_id.as_deref(), Some("thread-1"));
    assert_eq!(fin.result.usage.input_tokens, None, "unknown, never 0");
    assert!(matches!(seen.last(), Some(AgentEvent::Final { .. })));
    assert!(input.is_closed());
    let events = std::fs::read_to_string(dir.join("events.jsonl")).expect("events");
    assert!(events.contains("[key]") && !events.contains(SECRET));
    assert_eq!(
        std::fs::read_to_string(dir.join("stderr.log")).expect("stderr"),
        ""
    );
    let write = fin.result.write.expect("write");
    assert_eq!(write.state, ApplyState::Applied);
    assert_eq!(env.read("a.txt"), "two\n");
    assert_eq!(env.copies(), 0);

    let runs = stage.runs.lock().expect("lock");
    let asked = &runs[0];
    assert_eq!(asked.task_id, id);
    assert!(asked.writes && asked.prompt.contains("Change a.txt"));
    assert_eq!(asked.model.as_deref(), Some("gpt-x"));
    assert_eq!(asked.total, TERMINAL_TOTAL);
    assert!(!asked.turn_file.exists(), "the turn file is deleted");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_turn_or_past_the_limit_the_task_fails_and_nothing_is_applied() {
    let env = Env::new();
    let runner = env.runner();
    for (end, kind, words) in [
        (
            StageEnd::NoTurn { code: Some(0) },
            ErrorKind::WorkerExit,
            "code 0",
        ),
        (
            StageEnd::NoTurn { code: None },
            ErrorKind::WorkerExit,
            "without a message",
        ),
        (StageEnd::TimedOut, ErrorKind::TimeoutTotal, "90 s"),
        (StageEnd::Cancelled, ErrorKind::Cancelled, "cancelled"),
    ] {
        let mut task = runner.prepare(env.request(TaskKind::Edit, "Change a.txt"));
        let answer = end.clone();
        let stage = stand(move |run, _| {
            std::fs::write(run.cwd.join("a.txt"), "two\n").expect("write");
            Ok(answer.clone())
        });
        task.use_terminal(stage.clone(), Some(Duration::from_secs(90)));
        let fin = runner.execute(task, std::future::pending()).await;
        assert_eq!(error(&fin), Some(kind), "{end:?}");
        let message = &fin.result.error.as_ref().expect("error").message;
        assert!(message.contains(words), "{message}");
        assert_eq!(fin.result.write.expect("write").state, ApplyState::Pending);
        assert_eq!(env.read("a.txt"), "one\n");
        assert_eq!(
            stage.runs.lock().expect("lock")[0].total,
            Duration::from_secs(90)
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_reaches_the_stage_and_wins_over_a_turn() {
    let env = Env::new();
    let runner = env.runner();
    let mut task = runner.prepare(env.request(TaskKind::Edit, "Change a.txt"));
    let (tell, told) = tokio::sync::oneshot::channel::<()>();
    let tell = Mutex::new(Some(tell));
    let stage = Arc::new(Stand {
        runs: Mutex::new(Vec::new()),
        until_cancelled: true,
        script: Box::new(move |run, _| {
            std::fs::write(run.cwd.join("a.txt"), "two\n").expect("write");
            if let Some(tell) = tell.lock().expect("lock").take() {
                let _ = tell.send(());
            }
            turn("Done.")
        }),
    });
    task.use_terminal(stage, None);
    let fin = runner
        .execute(task, async move {
            let _ = told.await;
        })
        .await;
    assert_eq!(error(&fin), Some(ErrorKind::Cancelled));
    assert_eq!(env.read("a.txt"), "one\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn when_the_programs_do_not_end_nothing_is_collected_and_the_copy_stays() {
    let env = Env::new();
    let runner = env.runner();
    let mut request = env.request(TaskKind::Edit, "Change a.txt");
    request.accept = Some("git grep -q two -- a.txt".into());
    let mut task = runner.prepare(request);
    task.work_until_check_passes(3);
    let dir = task.run_dir().expect("run dir").to_path_buf();
    let stage = stand(|run, _| {
        std::fs::write(run.cwd.join("a.txt"), "two\n").expect("write");
        Ok(StageEnd::StillRunning)
    });
    let fin = run(&runner, task, &stage).await;

    assert_eq!(error(&fin), Some(ErrorKind::WorkerExit));
    assert!(fin.result.write.is_none());
    assert!(!dir.join(PATCH_FILE).exists());
    assert_eq!(env.copies(), 1);
    assert_eq!(env.read("a.txt"), "one\n");
    assert!(fin.result.warnings.iter().any(|w| w.contains("kept at")));
    assert_eq!(stage.runs.lock().expect("lock").len(), 1, "no other round");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_round_gets_its_own_turn_file_and_the_terminal_limit() {
    let env = Env::new();
    let runner = env.runner();
    let mut request = env.request(TaskKind::Edit, "Change a.txt");
    request.accept = Some("git grep -q three -- a.txt".into());
    let mut task = runner.prepare(request);
    task.work_until_check_passes(3);
    let stage = stand(|run, number| {
        let text = if number == 1 { "two\n" } else { "three\n" };
        std::fs::write(run.cwd.join("a.txt"), text).expect("write");
        turn(&format!("Run {number}."))
    });
    let fin = run(&runner, task, &stage).await;

    assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    assert_eq!(env.read("a.txt"), "three\n");
    let runs = stage.runs.lock().expect("lock");
    assert_eq!(runs.len(), 2);
    assert_ne!(runs[0].turn_file, runs[1].turn_file);
    // Not the hour that a background task that writes gets.
    assert!(runs[1].total > Duration::from_secs(60 * 60));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_that_cannot_use_the_terminal_runs_in_the_background_and_says_why() {
    let env = Env::new();
    let runner = env.runner();

    // The stage could not start.
    let task = runner.prepare(env.request(TaskKind::Review, "Review"));
    let stage = stand(|_, _| Err(StageError("no terminal today".into())));
    let fin = run(&runner, task, &stage).await;
    assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    assert!(
        fin.result
            .warnings
            .iter()
            .any(|w| w.contains("background") && w.contains("no terminal today")),
        "{:?}",
        fin.result.warnings
    );

    // A prompt too long for `notify` is not even offered.
    let task = runner.prepare(env.request(TaskKind::Review, &"review ".repeat(2500)));
    let stage = stand(|_, _| turn("unused"));
    let fin = run(&runner, task, &stage).await;
    assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    assert!(fin.result.warnings.iter().any(|w| w.contains("too long")));
    assert!(stage.runs.lock().expect("lock").is_empty());

    // The background run keeps the limit of the task, not the two hours of a terminal.
    env.fake(json!({ "hang": true }));
    let mut request = env.request(TaskKind::Review, "Review");
    request.timeouts.total_ms = 3000;
    request.timeouts.grace_ms = 500;
    let task = runner.prepare(request);
    let stage = stand(|_, _| Err(StageError("no terminal today".into())));
    let fin = run(&runner, task, &stage).await;
    assert_eq!(error(&fin), Some(ErrorKind::TimeoutTotal));
    let message = &fin.result.error.as_ref().expect("error").message;
    assert!(message.contains("3 s"), "{message}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cli_with_an_api_key_gets_a_folder_of_its_own_which_the_run_loses() {
    let env = Env::new();
    let runner = env.runner();
    for (cli, name, folder) in [
        (CliId::Opencode, "opencode", "OPENCODE_CONFIG_DIR"),
        (CliId::Omp, "omp", "PI_CODING_AGENT_DIR"),
    ] {
        let fake = format!("{name}{}", std::env::consts::EXE_SUFFIX);
        std::fs::copy(env!("CARGO_BIN_EXE_fakecli"), env.bin.path().join(fake)).expect("copy");
        std::fs::write(
            env.bin.path().join(format!("{name}.fake.json")),
            json!({ "exit_code": 1, "hang": false }).to_string(),
        )
        .expect("config");
        // A run that ends with a turn, and one that does not start.
        for starts in [true, false] {
            let mut request = env.request(TaskKind::Review, "Review");
            request.cli = cli;
            request.model = Some("openai/gpt-x".into());
            request.auth = AuthMode::ApiKey;
            request.allow_experimental = true;
            // The background run of omp waits for an answer that the fake never gives.
            request.timeouts.total_ms = 3000;
            request.timeouts.grace_ms = 500;
            let task = runner.prepare(request);
            let home = task.run_dir().expect("run dir").join("cli");
            // What an earlier round left, such as a sign-in.
            std::fs::create_dir_all(&home).expect("mkdir");
            std::fs::write(home.join("old-login"), "x").expect("write");
            let inside = home.clone();
            let stage = stand(move |run, _| {
                let value = |name: &str| {
                    run.env
                        .0
                        .iter()
                        .find(|(k, _)| k == name)
                        .map(|(_, v)| PathBuf::from(v))
                        .expect("variable")
                };
                assert_eq!(value("OPENAI_API_KEY"), Path::new(SECRET));
                let own = value(folder);
                assert!(own.starts_with(&inside) && own.is_dir(), "{own:?}");
                let shared_cache = !value("XDG_CACHE_HOME").starts_with(&inside);
                assert_eq!(shared_cache, cli == CliId::Opencode);
                assert!(!format!("{run:?}").contains(SECRET));
                assert!(!inside.join("old-login").exists());
                assert!(value("HOME").starts_with(&inside));
                std::fs::write(own.join("saved-login"), "x").expect("write");
                if starts {
                    turn(&format!("The key is {SECRET}."))
                } else {
                    Err(StageError("no terminal today".into()))
                }
            });
            let fin = run(&runner, task, &stage).await;
            assert!(!stage.runs.lock().expect("lock").is_empty(), "{fin:?}");
            assert!(!home.exists(), "{cli:?} {starts}");
            if starts {
                assert_eq!(fin.result.final_text.as_deref(), Some("The key is [key]."));
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_that_needs_a_known_cost_does_not_go_to_the_terminal() {
    let env = Env::new();
    let runner = env.runner();
    let fake = format!("opencode{}", std::env::consts::EXE_SUFFIX);
    std::fs::copy(env!("CARGO_BIN_EXE_fakecli"), env.bin.path().join(fake)).expect("copy");
    std::fs::write(
        env.bin.path().join("opencode.fake.json"),
        json!({ "exit_code": 1, "hang": false }).to_string(),
    )
    .expect("config");
    // A price, so that the guard lets the background run happen.
    std::fs::write(
        env.data.path().join("config.toml"),
        r#"
[[workers]]
id = "oc"
cli = "opencode"
model = "openai/gpt-x"
tier = 1
good_at = ["review"]
price = { input = 1.25, output = 10.0, cached_input = 0.125 }
"#,
    )
    .expect("catalog");
    let mut request = env.request(TaskKind::Review, "Review");
    request.cli = CliId::Opencode;
    request.model = Some("openai/gpt-x".into());
    request.auth = AuthMode::ApiKey;
    request.allow_experimental = true;
    request.spending = mandor_core::SpendingMode::KnownCostOnly.into();
    let task = runner.prepare(request);
    let stage = stand(|_, _| turn("unused"));
    let fin = run(&runner, task, &stage).await;
    assert_ne!(fin.result.status, RunStatus::Denied, "{fin:?}");
    assert!(stage.runs.lock().expect("lock").is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_task_with_an_api_key_never_goes_to_the_terminal() {
    let env = Env::new();
    let runner = env.runner();
    let mut request = env.request(TaskKind::Review, "Review");
    request.auth = AuthMode::ApiKey;
    let task = runner.prepare(request);
    let stage = stand(|_, _| turn("unused"));
    let fin = run(&runner, task, &stage).await;
    assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    assert!(stage.runs.lock().expect("lock").is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn five_long_earlier_answers_still_fit_a_terminal_and_hold_no_key() {
    let env = Env::new();
    let runner = env.runner();
    let long = stand(|_, _| turn(&format!("The key is {SECRET}. {}", "word ".repeat(1400))));
    for number in 0..5 {
        let goal = format!("Review part {number}");
        let task = runner.prepare(env.request(TaskKind::Review, &goal));
        let fin = run(&runner, task, &long).await;
        assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    }

    let mut request = env.request(TaskKind::Review, "Sum up");
    request.context = runner.topic(env.work.path(), 0);
    let task = runner.prepare(request);
    let stage = stand(|_, _| turn("Summed."));
    let fin = run(&runner, task, &stage).await;

    assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
    let warnings = &fin.result.warnings;
    assert!(
        !warnings.iter().any(|w| w.contains("background")),
        "{warnings:?}"
    );
    let runs = stage.runs.lock().expect("lock");
    let prompt = &runs[0].prompt;
    assert!(prompt.contains("Review part 0") && prompt.contains("Review part 4"));
    assert!(prompt.len() > 8_000, "{}", prompt.len());
    assert!(prompt.contains("[key]") && !prompt.contains(SECRET));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_resumed_session_counts_its_earlier_prompts() {
    let env = Env::new();
    let runner = env.runner();
    for (earlier, goal, fits) in [
        ("review ".repeat(10), "go on".to_string(), true),
        ("review ".repeat(1900), "x".repeat(2500), false),
    ] {
        let mut first = runner.prepare(env.request(TaskKind::Review, &earlier));
        first.set_agent("writer".into());
        let id = first.task_id().to_string();
        let stage = stand(|_, _| turn("Which one?"));
        run(&runner, first, &stage).await;
        assert_eq!(stage.runs.lock().expect("lock").len(), 1);

        let mut reply = runner.prepare(env.request(TaskKind::Review, &goal));
        runner.reply(&mut reply, &id);
        assert_eq!(reply.spec().resume.as_deref(), Some("thread-1"));
        let stage = stand(|_, _| turn("done"));
        let fin = run(&runner, reply, &stage).await;
        assert_eq!(fin.result.status, RunStatus::Ok, "{:?}", fin.result.error);
        assert_eq!(
            stage.runs.lock().expect("lock").len(),
            usize::from(fits),
            "{:?}",
            fin.result.warnings
        );
        assert_eq!(
            fin.result.warnings.iter().any(|w| w.contains("too long")),
            !fits
        );
    }
}
