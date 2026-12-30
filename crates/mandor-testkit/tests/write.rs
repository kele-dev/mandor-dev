//! "Tulis aman" end to end: `mandor run --kind edit|test` with a fake worker that edits
//! files, in a real git repository, then `mandor apply`, `undo`, `discard` and `diff`.

use std::path::{Path, PathBuf};
use std::process::Command;

use mandor_adapters::HostEnv;
use mandor_core::{
    ApplyMode, ApplyState, AuthMode, CliId, ErrorKind, RunStatus, TaskKind, Timeouts,
};
use mandor_runner::{Action, PatchInputs, Runner, Side, TaskRequest, TryEvent};
use serde_json::{Value, json};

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

fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_out(dir, args);
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// As [`git`], for a command that may fail. It does not need an identity of the computer.
fn git_out(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args([
            "-c",
            "user.name=Mandor Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git")
}

impl Env {
    /// A repository with `src/a.txt` ("one") and `README.md` committed, and a fake
    /// `claude` and `codex` on PATH next to git and, on Unix, the programs in `/bin`.
    fn new() -> Self {
        let bin = tempfile::tempdir().expect("tempdir");
        let data = tempfile::tempdir().expect("tempdir");
        let work = tempfile::tempdir().expect("tempdir");
        let git_dir = which::which("git")
            .expect("git on PATH for the tests")
            .parent()
            .expect("git folder")
            .to_path_buf();
        let process = HostEnv::from_process();
        let mut dirs = vec![bin.path().to_path_buf(), git_dir];
        // The commands that the tests give to the shell need the system's own programs, such
        // as `cat` on Unix or `ping` on Windows. Git is often in another folder, for example
        // Homebrew's on macOS.
        if cfg!(unix) {
            dirs.push(PathBuf::from("/bin"));
        }
        if cfg!(windows) {
            let root = process.get("SystemRoot").unwrap_or(r"C:\Windows");
            dirs.push(PathBuf::from(root).join("System32"));
        }
        let path = std::env::join_paths(dirs)
            .expect("PATH")
            .to_string_lossy()
            .into_owned();
        let mut vars = vec![
            ("PATH".to_string(), path),
            (
                "MANDOR_DATA_DIR".to_string(),
                data.path().to_string_lossy().into_owned(),
            ),
            ("ANTHROPIC_API_KEY".to_string(), "sk-ant-test".to_string()),
            ("CODEX_API_KEY".to_string(), "sk-codex-test".to_string()),
        ];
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
        let w = work.path();
        git(w, &["init", "-q"]);
        // Keep line endings as written, so the checks below are the same on Windows, where
        // git often converts them.
        git(w, &["config", "core.autocrlf", "false"]);
        std::fs::create_dir_all(w.join("src")).expect("mkdir");
        std::fs::write(w.join("src").join("a.txt"), "one\n").expect("write");
        std::fs::write(w.join("README.md"), "# readme\n").expect("write");
        git(w, &["add", "-A"]);
        git(w, &["commit", "-q", "-m", "first"]);
        Self {
            bin,
            data,
            work,
            vars,
        }
    }

    /// Installs the fake CLI `name` with extra config (for example `write_files`).
    fn install(&self, name: &str, extra: Value) {
        let src = PathBuf::from(env!("CARGO_BIN_EXE_fakecli"));
        let dst = self
            .bin
            .path()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(&src, &dst).expect("copy fakecli");
        let mut config = json!({
            "fixture": fixture(&format!("{name}/read_only_ok.jsonl")).to_string_lossy(),
            "exit_code": 0,
            "hang": false,
        });
        if let (Some(c), Some(e)) = (config.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                c.insert(k.clone(), v.clone());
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

    /// `mandor run --json -C <work> ...`; returns the run and the parsed result.
    fn run(&self, extra: &[&str]) -> (Run, Value) {
        let work = self.work.path().to_string_lossy().into_owned();
        let mut argv = vec!["run", "--json", "-C", work.as_str()];
        argv.extend_from_slice(extra);
        let r = self.cmd(&argv);
        let v: Value = serde_json::from_str(&r.stdout).unwrap_or_else(|e| panic!("{e}: {r:?}"));
        (r, v)
    }

    fn read(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.work.path().join(rel)).ok()
    }

    fn worktrees_left(&self) -> usize {
        std::fs::read_dir(self.data.path().join("wt"))
            .map(|d| d.count())
            .unwrap_or(0)
    }

    /// `git worktree list` of the user's repository, which must show only the repo.
    fn git_worktrees(&self) -> usize {
        git(self.work.path(), &["worktree", "list", "--porcelain"])
            .lines()
            .filter(|l| l.starts_with("worktree "))
            .count()
    }
}

#[derive(Debug)]
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

fn id(v: &Value) -> String {
    v["task_id"].as_str().expect("task_id").to_string()
}

/// The accept command that exits with `code`, through the test worker.
fn accept_exit(code: i32) -> String {
    format!("\"{}\" exit {code}", env!("CARGO_BIN_EXE_testworker"))
}

#[test]
fn an_edit_is_applied_and_undone() {
    let env = Env::new();
    env.install(
        "claude",
        json!({ "write_files": { "src/a.txt": "two\n", "src/new.txt": "new\n" } }),
    );
    let (r, v) = env.run(&[
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--scope",
        "src",
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert_eq!(v["write"]["files"].as_array().expect("files").len(), 2);
    assert_eq!(env.read("src/a.txt").as_deref(), Some("two\n"));
    assert_eq!(env.read("src/new.txt").as_deref(), Some("new\n"));

    // The worker ran in a worktree in the data folder, not in the user's folder.
    let rec = env.record("claude");
    let cwd = rec["cwd"].as_str().expect("cwd");
    assert!(!Path::new(cwd).starts_with(env.work.path()), "{cwd}");
    let args: Vec<&str> = rec["args"]
        .as_array()
        .expect("args")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(
        args.windows(2)
            .any(|w| w == ["--permission-mode", "acceptEdits"])
    );
    // The worktree is gone and git no longer lists it; nothing is staged in the repo.
    assert_eq!(env.worktrees_left(), 0);
    assert_eq!(env.git_worktrees(), 1);
    assert_eq!(
        git(env.work.path(), &["diff", "--cached", "--name-only"]),
        ""
    );

    let task = id(&v);
    let d = env.cmd(&["diff", &task]);
    assert_eq!(d.code, 0, "{d:?}");
    assert!(d.stdout.contains("+two"), "{}", d.stdout);

    let u = env.cmd(&["undo", &task]);
    assert_eq!(u.code, 0, "{u:?}");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    assert_eq!(env.read("src/new.txt"), None);
    let again = env.cmd(&["undo", &task]);
    assert_eq!(again.code, 2, "{again:?}");

    // Applied again after the undo, from the saved patch.
    let a = env.cmd(&["apply", &task]);
    assert_eq!(a.code, 0, "{a:?}");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("two\n"));
    let res = env.cmd(&["result", &task, "--json"]);
    let res: Value = serde_json::from_str(&res.stdout).expect("result json");
    assert_eq!(res["write"]["state"], "applied");
    assert_eq!(res["write"]["apply_mode"], "manual");
}

/// The window asks nothing before such a task in *write automatically*, because of this.
#[test]
fn an_edit_of_the_whole_folder_is_undone_as_a_whole() {
    let env = Env::new();
    env.install(
        "claude",
        json!({ "write_files": { "src/a.txt": "two\n", "README.md": "new words\n", "deep/er/b.txt": "b\n" } }),
    );
    let (r, v) = env.run(&["--cli", "claude", "--kind", "edit", "Ubah semuanya"]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert_eq!(env.read("deep/er/b.txt").as_deref(), Some("b\n"));
    assert_ne!(git(env.work.path(), &["status", "--porcelain"]), "");

    let u = env.cmd(&["undo", &id(&v)]);
    assert_eq!(u.code, 0, "{u:?}");
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), "");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    assert!(!env.work.path().join("deep").exists());
}

#[tokio::test]
async fn a_part_is_applied_the_rest_waits_and_undo_takes_back_the_part() {
    let env = Env::new();
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    env.install(
        "claude",
        json!({"write_files":{"src/a.txt":"two\n","src/b c.txt":"new\n","notes.txt":"note\n"}}),
    );
    let mut request = verification_task(&env, TaskKind::Edit, "");
    request.accept = Some("git --version".into());
    let id = runner
        .execute(runner.prepare(request), std::future::pending())
        .await
        .result
        .task_id;
    let apply = Action::Apply { force: false };
    let names = |files: &[mandor_core::write::FileDiff]| -> Vec<String> {
        files.iter().map(|f| f.path.clone()).collect()
    };
    let some = |files: &[&str]| -> Vec<String> { files.iter().map(|f| f.to_string()).collect() };

    for bad in [some(&[]), some(&["README.md"])] {
        assert!(runner.act_on_files(&id, apply, Some(&bad)).await.is_err());
    }
    let w = runner
        .act_on_files(&id, apply, Some(&some(&["src/b c.txt"])))
        .await
        .expect("apply a part");
    assert_eq!((w.state, w.part_unchecked()), (ApplyState::Applied, true));
    assert_eq!(names(&w.files), ["src/b c.txt"]);
    assert_eq!(names(&w.left_out), ["notes.txt", "src/a.txt"]);
    assert_eq!(env.read("src/b c.txt").as_deref(), Some("new\n"));
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    assert_eq!(env.read("notes.txt"), None);

    // The rest does not fit: nothing of it is written, and the part stays applied.
    std::fs::write(env.work.path().join("src/a.txt"), "mine\n").expect("write");
    assert!(runner.act_on_changes(&id, apply).await.is_err());
    let w = runner.write_record(&id).expect("record");
    assert_eq!((w.state, w.left_out.len()), (ApplyState::Applied, 2));
    assert_eq!(
        w.conflicts,
        ["src/a.txt"],
        "only what was tried and clashes"
    );
    assert_eq!(env.read("notes.txt"), None);
    let w = runner
        .act_on_files(&id, apply, Some(&some(&["notes.txt"])))
        .await
        .expect("one more");
    assert_eq!(names(&w.files), ["notes.txt", "src/b c.txt"]);

    // Undo leaves alone what was never applied, and all of it waits again.
    let w = runner
        .act_on_changes(&id, Action::Undo)
        .await
        .expect("undo");
    assert_eq!((w.state, w.files.len()), (ApplyState::Undone, 3));
    assert!(w.left_out.is_empty() && !w.part_unchecked());
    assert_eq!(env.read("src/a.txt").as_deref(), Some("mine\n"));
    assert_eq!(
        (env.read("notes.txt"), env.read("src/b c.txt")),
        (None, None)
    );
    std::fs::write(env.work.path().join("src/a.txt"), "one\n").expect("write");
    let w = runner.act_on_changes(&id, apply).await.expect("all of it");
    assert_eq!((w.files.len(), w.left_out.len()), (3, 0));
    assert_eq!(env.read("src/a.txt").as_deref(), Some("two\n"));
}

#[tokio::test]
async fn discarded_changes_can_be_brought_back_and_applied() {
    let env = Env::new();
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    env.install("claude", json!({"write_files":{"src/a.txt":"two\n"}}));
    let id = runner
        .execute(
            runner.prepare(verification_task(&env, TaskKind::Edit, "")),
            std::future::pending(),
        )
        .await
        .result
        .task_id;
    assert!(
        runner.act_on_changes(&id, Action::Restore).await.is_err(),
        "nothing was discarded"
    );
    let w = runner
        .act_on_changes(&id, Action::Discard)
        .await
        .expect("discard");
    assert_eq!(w.state, ApplyState::Discarded);
    let apply = Action::Apply { force: false };
    assert!(runner.act_on_changes(&id, apply).await.is_err());
    let w = runner
        .act_on_changes(&id, Action::Restore)
        .await
        .expect("restore");
    assert_eq!(w.state, ApplyState::Pending);
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    let w = runner.act_on_changes(&id, apply).await.expect("apply");
    assert_eq!(w.state, ApplyState::Applied);
    assert_eq!(env.read("src/a.txt").as_deref(), Some("two\n"));
}

#[tokio::test]
async fn files_inside_the_scope_are_applied_without_those_outside() {
    let env = Env::new();
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    env.install(
        "claude",
        json!({"write_files":{"src/a.txt":"two\n","notes.txt":"note\n"}}),
    );
    let task = runner.prepare(verification_task(&env, TaskKind::Edit, "src"));
    let id = runner
        .execute(task, std::future::pending())
        .await
        .result
        .task_id;
    let apply = Action::Apply { force: false };
    assert!(runner.act_on_changes(&id, apply).await.is_err());
    let outside = ["notes.txt".to_string()];
    assert!(
        runner
            .act_on_files(&id, apply, Some(&outside))
            .await
            .is_err()
    );
    let inside = ["src/a.txt".to_string()];
    let w = runner
        .act_on_files(&id, apply, Some(&inside))
        .await
        .expect("inside the scope");
    assert_eq!((w.state, w.left_out.len()), (ApplyState::Applied, 1));
    // The rest is still outside the scope.
    assert!(runner.act_on_changes(&id, apply).await.is_err());
    assert_eq!(env.read("notes.txt"), None);
}

fn verification_task(env: &Env, kind: TaskKind, scope: &str) -> TaskRequest {
    TaskRequest {
        goal: "Check the change independently".into(),
        kind,
        cli: CliId::Claude,
        model: None,
        effort: None,
        auth: AuthMode::ApiKey,
        cwd: Some(env.work.path().to_owned()),
        timeouts: Timeouts::for_kind(kind),
        origin: mandor_store::Origin::App,
        allow_experimental: false,
        scope: if scope.is_empty() {
            vec![]
        } else {
            vec![scope.to_owned()]
        },
        accept: None,
        apply: ApplyMode::Manual,
        setup: None,
        route: None,
        budget_usd: None,
        spending: Default::default(),
        context: vec![],
        role: None,
        provider: None,
    }
}

#[tokio::test]
async fn independent_patches_prove_a_regression_and_review_the_checked_tree() {
    let env = Env::new();
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let work = env.work.path();
    env.install("claude", json!({"write_files":{"test.txt":"two\n"}}));
    let tester = runner.prepare(verification_task(&env, TaskKind::Test, "test.txt"));
    let test = runner.execute(tester, std::future::pending()).await.result;
    env.install("claude", json!({"write_files":{"src/a.txt":"two\n"}}));
    let coder = runner.prepare(verification_task(&env, TaskKind::Edit, "src"));
    let edit = runner.execute(coder, std::future::pending()).await.result;
    let ids = vec![test.task_id, edit.task_id];
    assert_eq!(env.read("test.txt"), None);
    assert!(
        !env.record("claude")["stdin"]
            .as_str()
            .unwrap()
            .contains("test.txt")
    );
    // A real check of both files, including the negative control. Exit 1 means the mismatch.
    let check = "git diff --no-index -- test.txt src/a.txt";
    let evidence = runner
        .rehearse(
            work,
            ids.clone(),
            None,
            check,
            Some("+one"),
            std::future::pending(),
        )
        .await
        .unwrap();
    assert_eq!(evidence.before.unwrap().exit_code, Some(1));
    assert!(evidence.after.unwrap().passed);
    for (cmd, marker) in [
        (check.to_string(), "wrong symptom"),
        (accept_exit(0), "anything"),
    ] {
        let failed = runner
            .rehearse(
                work,
                ids.clone(),
                None,
                &cmd,
                Some(marker),
                std::future::pending(),
            )
            .await
            .unwrap();
        assert!(failed.after.is_none() && failed.tree.is_none());
    }
    let merged = runner
        .rehearse(work, ids.clone(), None, check, None, std::future::pending())
        .await
        .unwrap();
    assert!(merged.before.is_none() && merged.after.unwrap().passed);
    assert_eq!(merged.tree, evidence.tree);
    let failed = runner
        .rehearse(
            work,
            ids.clone(),
            None,
            &accept_exit(2),
            None,
            std::future::pending(),
        )
        .await
        .unwrap();
    assert_eq!(failed.after.unwrap().exit_code, Some(2));
    let error = runner
        .rehearse(
            work,
            ids.clone(),
            Some(&accept_exit(3)),
            check,
            None,
            std::future::pending(),
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::SetupFailed);
    let error = runner
        .rehearse(work, ids.clone(), None, check, None, std::future::ready(()))
        .await
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Cancelled);
    // A reviewer sees both patches in its private folder. Even a misbehaving one cannot edit the originals there.
    env.install("claude", json!({"record_paths":["test.txt", "src/a.txt"], "write_files":{"README.md":"not the original"}}));
    let inputs = PatchInputs {
        tasks: ids.clone(),
        expected_tree: evidence.tree,
    };
    let mut review = runner.prepare(verification_task(&env, TaskKind::Review, ""));
    review.use_patches(inputs.clone());
    let reviewed = runner.execute(review, std::future::pending()).await.result;
    assert_eq!(reviewed.status, RunStatus::Ok, "{:?}", reviewed.error);
    assert!(reviewed.write.is_none());
    assert_eq!(env.record("claude")["read"], json!(["two\n", "two\n"]));
    assert_eq!(env.read("README.md").as_deref(), Some("# readme\n"));
    std::fs::write(work.join("new.txt"), "user change").unwrap();
    let mut stale = runner.prepare(verification_task(&env, TaskKind::Review, ""));
    stale.use_patches(inputs);
    let stale = runner.execute(stale, std::future::pending()).await.result;
    assert!(
        stale
            .error
            .unwrap()
            .message
            .contains("checked files changed")
    );
    env.install(
        "claude",
        json!({"record_paths":["src/a.txt"], "write_files":{"src/b.txt":"third\n"}}),
    );
    let mut revision = runner.prepare(verification_task(&env, TaskKind::Edit, "src"));
    revision.use_patches(PatchInputs {
        tasks: vec![ids[1].clone()],
        expected_tree: None,
    });
    let revised = runner
        .execute(revision, std::future::pending())
        .await
        .result;
    assert_eq!(env.record("claude")["read"], json!(["two\n"]));
    let w = revised.write.unwrap();
    assert_eq!(w.state, ApplyState::Pending);
    assert_eq!(
        w.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
        ["src/a.txt", "src/b.txt"]
    );
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    assert_eq!(env.read("src/b.txt"), None);
    assert_eq!(env.read("test.txt"), None);
    assert_eq!(env.read("new.txt").as_deref(), Some("user change"));
    assert_eq!(git(work, &["diff", "--cached", "--name-only"]), "");
    for task in &ids {
        assert_eq!(
            runner.write_record(task).unwrap().state,
            ApplyState::Pending
        );
    }
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
}

#[tokio::test]
async fn rehearsal_rejects_duplicates_conflicts_foreign_and_out_of_scope_patches() {
    let env = Env::new();
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let mut ids = Vec::new();
    for (contents, allowed) in [("first", "src"), ("second", "src"), ("third", "other")] {
        env.install("claude", json!({"write_files":{"src/a.txt":contents}}));
        let task = runner.prepare(verification_task(&env, TaskKind::Edit, allowed));
        ids.push(
            runner
                .execute(task, std::future::pending())
                .await
                .result
                .task_id,
        );
    }
    let (a, b, c) = (&ids[0], &ids[1], &ids[2]);
    let foreign = Env::new();
    for (folder, pair, why) in [
        (env.work.path(), [a, a], "distinct"),
        (env.work.path(), [a, b], "does not fit"),
        (env.work.path(), [a, c], "outside the scope"),
        (foreign.work.path(), [a, b], "project folder"),
    ] {
        let error = runner
            .rehearse(
                folder,
                pair.map(Clone::clone).to_vec(),
                None,
                &accept_exit(0),
                None,
                std::future::pending(),
            )
            .await
            .unwrap_err();
        assert!(error.message.contains(why), "{error}");
    }
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
}

#[test]
fn changes_outside_the_scope_are_held() {
    let env = Env::new();
    env.install(
        "claude",
        json!({ "write_files": { "src/a.txt": "two\n", "README.md": "# hacked\n" } }),
    );
    let (r, v) = env.run(&[
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--scope",
        "src",
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 1, "{r:?}");
    assert_eq!(v["error"]["kind"], "out_of_scope", "{v}");
    assert_eq!(v["write"]["state"], "pending");
    assert_eq!(v["write"]["held"], "out_of_scope");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    assert_eq!(env.read("README.md").as_deref(), Some("# readme\n"));
    assert!(r.stderr.contains("OUTSIDE THE SCOPE"), "{}", r.stderr);

    let task = id(&v);
    let a = env.cmd(&["apply", &task]);
    assert_eq!(a.code, 2, "{a:?}");
    assert!(a.stderr.contains("--force"), "{}", a.stderr);
    let a = env.cmd(&["apply", "--force", &task]);
    assert_eq!(a.code, 0, "{a:?}");
    assert_eq!(env.read("README.md").as_deref(), Some("# hacked\n"));
}

#[test]
fn a_failed_accept_check_holds_the_changes_and_a_passing_one_applies() {
    let env = Env::new();
    env.install("claude", json!({ "write_files": { "src/a.txt": "two\n" } }));
    let failing = accept_exit(3);
    let (r, v) = env.run(&[
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--accept",
        &failing,
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 1, "{r:?}");
    assert_eq!(v["error"]["kind"], "accept_failed", "{v}");
    assert_eq!(v["write"]["accept"]["passed"], false);
    assert_eq!(v["write"]["accept"]["exit_code"], 3);
    assert_eq!(v["write"]["held"], "accept_failed");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));

    let passing = accept_exit(0);
    let (r, v) = env.run(&[
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--accept",
        &passing,
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["accept"]["passed"], true, "{v}");
    assert_eq!(v["write"]["state"], "applied");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("two\n"));
}

#[test]
fn a_failed_setup_command_stops_the_task_before_the_worker() {
    let env = Env::new();
    env.install("claude", json!({ "write_files": { "src/a.txt": "two\n" } }));
    let setup = accept_exit(4);
    let (r, v) = env.run(&[
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--setup",
        &setup,
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 1, "{r:?}");
    assert_eq!(v["error"]["kind"], "setup_failed", "{v}");
    assert_eq!(v["write"]["setup"]["passed"], false);
    assert_eq!(v["write"]["setup"]["exit_code"], 4);
    assert!(
        !env.bin.path().join("claude.record.json").exists(),
        "the worker ran after a failed setup"
    );
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    assert_eq!(env.worktrees_left(), 0);
}

#[test]
fn what_the_setup_command_makes_is_not_the_workers_change() {
    let env = Env::new();
    env.install("claude", json!({ "write_files": { "src/a.txt": "two\n" } }));
    let setup = format!(
        "\"{}\" write deps/installed.txt ok",
        env!("CARGO_BIN_EXE_testworker")
    );
    let (r, v) = env.run(&[
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--setup",
        &setup,
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["setup"]["passed"], true, "{v}");
    let files: Vec<&str> = v["write"]["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|f| f["path"].as_str())
        .collect();
    assert_eq!(files, ["src/a.txt"], "{v}");
    assert_eq!(v["write"]["state"], "applied");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("two\n"));
    assert_eq!(env.read("deps/installed.txt"), None);
}

#[test]
fn the_accept_check_gets_no_keys() {
    let env = Env::new();
    env.install("claude", json!({ "write_files": { "src/a.txt": "two\n" } }));
    let cmd = format!("\"{}\" env", env!("CARGO_BIN_EXE_testworker"));
    let (r, v) = env.run(&["--cli", "claude", "--kind", "edit", "--accept", &cmd, "x"]);
    assert_eq!(r.code, 0, "{r:?}");
    let tail = v["write"]["accept"]["output_tail"].as_str().expect("tail");
    assert!(tail.contains("MANDOR_DEPTH"), "{tail}");
    assert!(tail.contains("PATH"), "{tail}");
    assert!(!tail.contains("ANTHROPIC_API_KEY"), "{tail}");
    assert!(!tail.contains("CODEX_API_KEY"), "{tail}");
}

#[test]
fn manual_mode_waits_and_discard_throws_away() {
    let env = Env::new();
    env.install("codex", json!({ "write_files": { "src/a.txt": "two\n" } }));
    let (r, v) = env.run(&[
        "--cli",
        "codex",
        "--kind",
        "edit",
        "--apply",
        "manual",
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["state"], "pending", "{v}");
    assert_eq!(v["write"]["held"], "manual_mode");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
    let args: Vec<String> = env.record("codex")["args"]
        .as_array()
        .expect("args")
        .iter()
        .filter_map(|a| a.as_str().map(String::from))
        .collect();
    assert!(
        args.windows(2)
            .any(|w| w == ["--sandbox", "workspace-write"])
    );

    let task = id(&v);
    let d = env.cmd(&["discard", &task]);
    assert_eq!(d.code, 0, "{d:?}");
    let a = env.cmd(&["apply", &task]);
    assert_eq!(a.code, 2, "{a:?}");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("one\n"));
}

#[test]
fn a_test_task_never_applies_by_itself() {
    let env = Env::new();
    env.install(
        "claude",
        json!({ "write_files": { "src/a_test.txt": "test\n" } }),
    );
    let (r, v) = env.run(&["--cli", "claude", "--kind", "test", "Jalankan tes"]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["state"], "pending", "{v}");
    assert_eq!(v["write"]["held"], "test_task");
    assert_eq!(env.read("src/a_test.txt"), None);
}

#[test]
fn a_conflict_overwrites_nothing() {
    let env = Env::new();
    // The "user" edits the same file while the worker runs.
    let user_file = env.work.path().join("src").join("a.txt");
    env.install(
        "claude",
        json!({
            "write_files": { "src/a.txt": "worker\n" },
            "write_file": user_file.to_string_lossy(),
        }),
    );
    let (r, v) = env.run(&["--cli", "claude", "--kind", "edit", "Ubah a.txt"]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["state"], "conflict", "{v}");
    assert_eq!(v["write"]["conflicts"], json!(["src/a.txt"]), "{v}");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("changed\n"));
    assert!(
        v["warnings"].as_array().expect("warnings").iter().any(|w| w
            .as_str()
            .is_some_and(|w| w.contains("nothing was overwritten"))),
        "{v}"
    );
}

#[test]
fn uncommitted_work_is_the_base_and_stays() {
    let env = Env::new();
    std::fs::write(env.work.path().join("src").join("a.txt"), "dirty\n").expect("write");
    env.install("claude", json!({ "write_files": { "src/b.txt": "bee\n" } }));
    let (r, v) = env.run(&["--cli", "claude", "--kind", "edit", "Tambah b.txt"]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["state"], "applied", "{v}");
    // Only b.txt is in the patch, because the worktree started from the dirty a.txt.
    let files = v["write"]["files"].as_array().expect("files");
    assert_eq!(files.len(), 1, "{v}");
    assert_eq!(files[0]["path"], "src/b.txt");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("dirty\n"));
    assert_eq!(env.read("src/b.txt").as_deref(), Some("bee\n"));
    // The stash list is untouched.
    assert_eq!(git(env.work.path(), &["stash", "list"]), "");
}

#[test]
fn a_subfolder_task_scopes_relative_to_it() {
    let env = Env::new();
    env.install(
        "claude",
        json!({ "write_files": { "a.txt": "two\n", "x/y.txt": "y\n" } }),
    );
    let sub = env.work.path().join("src").to_string_lossy().into_owned();
    let r = env.cmd(&[
        "run",
        "--json",
        "-C",
        &sub,
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--scope",
        "a.txt",
        "Ubah a.txt",
    ]);
    let v: Value = serde_json::from_str(&r.stdout).expect("json");
    assert_eq!(r.code, 1, "{r:?}");
    assert_eq!(v["write"]["prefix"], "src/");
    let files = v["write"]["files"].as_array().expect("files");
    let by_path = |p: &str| files.iter().find(|f| f["path"] == p).expect(p).clone();
    assert_eq!(by_path("src/a.txt")["in_scope"], true);
    assert_eq!(by_path("src/x/y.txt")["in_scope"], false);
}

#[test]
fn writing_needs_a_repository_and_a_known_cli() {
    let env = Env::new();
    env.install("claude", json!({}));
    let plain = tempfile::tempdir().expect("tempdir");
    let p = plain.path().to_string_lossy().into_owned();
    let r = env.cmd(&[
        "run", "--json", "-C", &p, "--cli", "claude", "--kind", "edit", "x",
    ]);
    assert_eq!(r.code, 2, "{r:?}");
    assert!(r.stdout.contains("git"), "{}", r.stdout);

    let r = env.cmd(&[
        "run", "--json", "-C", &p, "--cli", "claude", "--kind", "review", "--scope", "src", "x",
    ]);
    assert_eq!(r.code, 2, "{r:?}");
    assert!(r.stdout.contains("scope"), "{}", r.stdout);

    let w = env.work.path().to_string_lossy().into_owned();
    let r = env.cmd(&[
        "run",
        "--json",
        "-C",
        &w,
        "--cli",
        "opencode",
        "--experimental",
        "--model",
        "anthropic/x",
        "--kind",
        "edit",
        "x",
    ]);
    assert_ne!(r.code, 0, "{r:?}");
    assert_eq!(env.worktrees_left(), 0);
    assert_eq!(env.git_worktrees(), 1);
}

#[test]
fn a_repository_with_its_files_elsewhere_is_refused() {
    let env = Env::new();
    env.install("claude", json!({}));
    let elsewhere = tempfile::tempdir().expect("tempdir");
    std::fs::write(elsewhere.path().join("keep.txt"), "untouched\n").expect("write");
    let before = std::fs::read(elsewhere.path().join("keep.txt")).expect("read");
    git(
        env.work.path(),
        &[
            "config",
            "core.worktree",
            &elsewhere.path().to_string_lossy(),
        ],
    );

    let w = env.work.path().to_string_lossy().into_owned();
    let r = env.cmd(&[
        "run",
        "--json",
        "-C",
        &w,
        "--cli",
        "claude",
        "--kind",
        "edit",
        "Ubah a.txt",
    ]);
    assert_ne!(r.code, 0, "{r:?}");
    let text = format!("{}{}", r.stdout, r.stderr);
    assert!(text.contains("keeps its files in another folder"), "{text}");

    let after = std::fs::read(elsewhere.path().join("keep.txt")).expect("read");
    assert_eq!(before, after);
    let entries = std::fs::read_dir(elsewhere.path()).expect("dir").count();
    assert_eq!(entries, 1);
}

/// Points `link` at `target`: a junction on Windows (no administrator needed), a symlink
/// elsewhere.
fn make_link(link: &Path, target: &Path) {
    #[cfg(windows)]
    {
        let out = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .expect("cmd");
        assert!(
            out.status.success(),
            "mklink: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("symlink");
}

#[test]
fn a_write_behind_a_link_to_another_folder_is_held_and_never_applied() {
    let env = Env::new();
    let outside = tempfile::tempdir().expect("tempdir");
    let work = env.work.path();
    make_link(&work.join("link"), outside.path());
    env.install(
        "claude",
        json!({ "write_files": { "link/x.txt": "escaped\n" } }),
    );
    let (r, v) = env.run(&["--cli", "claude", "--kind", "edit", "Write link/x.txt"]);
    assert_eq!(v["write"]["state"], "pending", "{r:?} {v}");
    assert_eq!(v["write"]["held"], "out_of_scope", "{v}");
    assert_eq!(std::fs::read_dir(outside.path()).expect("read").count(), 0);

    let task = id(&v);
    let a = env.cmd(&["apply", "--force", &task]);
    assert_eq!(a.code, 2, "{a:?}");
    assert!(a.stderr.contains("behind a link"), "{}", a.stderr);
    assert_eq!(std::fs::read_dir(outside.path()).expect("read").count(), 0);
}

#[test]
fn a_link_to_a_sibling_folder_of_the_same_repository_is_held_too() {
    let env = Env::new();
    let work = env.work.path().to_path_buf();
    std::fs::create_dir_all(work.join("app")).expect("mkdir");
    std::fs::create_dir_all(work.join("ro")).expect("mkdir");
    std::fs::write(work.join("app").join("a.txt"), "app\n").expect("write");
    std::fs::write(work.join("ro").join("a.txt"), "read only\n").expect("write");
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "folders"]);
    // Inside the task's folder, a link to the read-only sibling of the same repository.
    make_link(&work.join("app").join("link"), &work.join("ro"));

    env.install(
        "claude",
        json!({ "write_files": { "link/x.txt": "escaped\n" } }),
    );
    let app = work.join("app").to_string_lossy().into_owned();
    let r = env.cmd(&[
        "run",
        "--json",
        "-C",
        &app,
        "--cli",
        "claude",
        "--kind",
        "edit",
        "Write link/x.txt",
    ]);
    let v: Value = serde_json::from_str(&r.stdout).unwrap_or_else(|e| panic!("{e}: {r:?}"));
    assert_eq!(v["write"]["state"], "pending", "{r:?} {v}");
    assert_eq!(v["write"]["held"], "out_of_scope", "{v}");
    assert!(!work.join("ro").join("x.txt").exists());
    assert_eq!(
        std::fs::read_to_string(work.join("ro").join("a.txt")).expect("read"),
        "read only\n"
    );

    let task = id(&v);
    let a = env.cmd(&["apply", "--force", &task]);
    assert_eq!(a.code, 2, "{a:?}");
    assert!(a.stderr.contains("behind a link"), "{}", a.stderr);
    assert!(!work.join("ro").join("x.txt").exists());
}

#[test]
fn a_claim_that_is_not_in_the_patch_is_named() {
    let env = Env::new();
    // `dist/` is ignored, so a change there is not in the patch.
    std::fs::write(env.work.path().join(".gitignore"), "dist/\n").expect("write");
    git(env.work.path(), &["add", "-A"]);
    git(env.work.path(), &["commit", "-q", "-m", "ignore dist"]);

    let answer = "<mandor-result>\nstatus: done\nsummary: ok\n\
                  files: src/a.txt (edited), ./src/missing.txt, dist/out.js, n/a\n</mandor-result>";
    let fixture = env.bin.path().join("claim.jsonl");
    let output = json!({
        "type": "result",
        "subtype": "success",
        "is_error": false,
        "result": answer,
    });
    std::fs::write(&fixture, format!("{output}\n")).expect("fixture");
    env.install(
        "claude",
        json!({
            "fixture": fixture.to_string_lossy(),
            "write_files": { "src/a.txt": "two\n", "dist/out.js": "built\n" }
        }),
    );
    let (r, v) = env.run(&[
        "--cli",
        "claude",
        "--kind",
        "edit",
        "--scope",
        "src",
        "Ubah a.txt",
    ]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(v["write"]["state"], "applied", "{v}");
    assert_eq!(env.read("src/a.txt").as_deref(), Some("two\n"));

    let warnings: Vec<&str> = v["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(
        warnings,
        [
            "the worker says it changed src/missing.txt, but the patch has no change there",
            "the worker says it changed dist/out.js, but git ignores that, so the change is not in the patch",
        ],
        "{v}"
    );
}

/// The check of the culprit tests: `src/state.txt` must still say `ok`.
const STATE_CHECK: &str = "git grep -q -e \"^ok$\" -- src/state.txt";

/// Commits `src/state.txt` ("ok"), which `STATE_CHECK` reads.
fn commit_state(env: &Env) {
    std::fs::write(env.work.path().join("src").join("state.txt"), "ok\n").expect("write");
    git(env.work.path(), &["add", "-A"]);
    git(env.work.path(), &["commit", "-q", "-m", "state"]);
}

/// Applies one edit that writes `files` through the fake `claude`; returns its task id.
fn apply_edit(env: &Env, files: Value) -> String {
    // The CLI starts its own runtime, which an async test may not do on its thread.
    std::thread::scope(|s| {
        s.spawn(|| {
            env.install("claude", json!({ "write_files": files }));
            let (r, v) = env.run(&["--cli", "claude", "--kind", "edit", "Change it"]);
            assert_eq!(r.code, 0, "{r:?}");
            assert_eq!(v["write"]["state"], "applied", "{v}");
            id(&v)
        })
        .join()
        .expect("edit")
    })
}

/// Entries left in the data folder's `verification` folder.
fn verification_left(env: &Env) -> usize {
    std::fs::read_dir(env.data.path().join("verification"))
        .map(|d| d.count())
        .unwrap_or(0)
}

#[tokio::test]
async fn culprit_is_the_applied_task_that_broke_the_check() {
    let env = Env::new();
    commit_state(&env);
    let first = apply_edit(&env, json!({"src/one.txt": "one edit\n"}));
    let second = apply_edit(&env, json!({"src/state.txt": "broken\n"}));
    let third = apply_edit(&env, json!({"src/three.txt": "three\n"}));
    let status = git(env.work.path(), &["status", "--porcelain"]);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let search = runner
        .find_culprit(env.work.path(), None, STATE_CHECK, std::future::pending())
        .await
        .expect("search");
    assert_eq!(
        search.culprit.as_deref(),
        Some(second.as_str()),
        "{search:?}"
    );
    assert_eq!(search.tried, vec![third, second, first], "{search:?}");
    assert!(search.stuck.is_empty(), "{search:?}");
    assert!(!search.check.passed, "{search:?}");
    assert_eq!(env.read("src/state.txt").as_deref(), Some("broken\n"));
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), status);
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&env), 0);
}

#[tokio::test]
async fn culprit_is_found_when_the_check_was_red_earlier_too() {
    let env = Env::new();
    commit_state(&env);
    std::fs::write(
        env.work.path().join("src").join("state.txt"),
        "red before all of them\n",
    )
    .expect("write");
    git(env.work.path(), &["commit", "-qam", "red"]);
    apply_edit(&env, json!({"src/one.txt": "one edit\n"}));
    apply_edit(&env, json!({"src/state.txt": "ok\n"}));
    apply_edit(&env, json!({"src/three.txt": "three\n"}));
    let broke = apply_edit(&env, json!({"src/state.txt": "broken again\n"}));
    apply_edit(&env, json!({"src/five.txt": "five\n"}));
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let search = runner
        .find_culprit(env.work.path(), None, STATE_CHECK, std::future::pending())
        .await
        .expect("search");
    assert_eq!(
        search.culprit.as_deref(),
        Some(broke.as_str()),
        "{search:?}"
    );
    assert_eq!((env.worktrees_left(), verification_left(&env)), (0, 0));
}

#[test]
fn an_open_merge_is_named_as_the_reason() {
    let env = Env::new();
    commit_state(&env);
    let file = env.work.path().join("src").join("state.txt");
    git(env.work.path(), &["checkout", "-q", "-b", "side"]);
    std::fs::write(&file, "side\n").expect("write");
    git(env.work.path(), &["commit", "-qam", "side"]);
    git(env.work.path(), &["checkout", "-q", "-"]);
    std::fs::write(&file, "main\n").expect("write");
    git(env.work.path(), &["commit", "-qam", "main"]);
    // It ends with an error, because both changed the same line.
    let merge = git_out(env.work.path(), &["merge", "side"]);
    assert!(!merge.status.success(), "{merge:?}");
    assert!(git(env.work.path(), &["status", "--porcelain"]).contains("UU src/state.txt"));
    env.install("claude", json!({ "write_files": {"src/one.txt": "x"} }));
    let (_, v) = env.run(&["--cli", "claude", "--kind", "edit", "Change it"]);
    assert_eq!(v["error"]["kind"], "usage", "{v}");
    let message = v["error"]["message"].as_str().expect("message");
    assert!(message.contains("src/state.txt"), "{message}");
    assert!(!message.contains("unmerged"), "{message}");
}

#[tokio::test]
async fn culprit_is_not_guessed() {
    let env = Env::new();
    commit_state(&env);
    let first = apply_edit(&env, json!({"src/one.txt": "one edit\n"}));
    let second = apply_edit(&env, json!({"src/state.txt": "broken\n"}));
    let third = apply_edit(&env, json!({"src/three.txt": "three\n"}));
    // The user changes the same line after the task, so its changes no longer come out.
    std::fs::write(
        env.work.path().join("src").join("state.txt"),
        "broken by hand\n",
    )
    .expect("write");
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let search = runner
        .find_culprit(env.work.path(), None, STATE_CHECK, std::future::pending())
        .await
        .expect("search");
    assert_eq!(search.culprit, None, "{search:?}");
    assert_eq!(search.stuck, vec![second], "{search:?}");
    assert_eq!(search.tried, vec![third, first], "{search:?}");
    assert!(!search.check.passed, "{search:?}");
    // A check that always fails gives no culprit either.
    let always = runner
        .find_culprit(
            env.work.path(),
            None,
            &accept_exit(1),
            std::future::pending(),
        )
        .await
        .expect("search");
    assert_eq!(always.culprit, None, "{always:?}");
    assert_eq!(
        env.read("src/state.txt").as_deref(),
        Some("broken by hand\n")
    );
    assert_eq!((env.worktrees_left(), verification_left(&env)), (0, 0));
}

#[tokio::test]
async fn culprit_search_ends_early() {
    let env = Env::new();
    commit_state(&env);
    apply_edit(&env, json!({"src/one.txt": "one edit\n"}));
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let search = runner
        .find_culprit(env.work.path(), None, STATE_CHECK, std::future::pending())
        .await
        .expect("search");
    assert_eq!(search.culprit, None, "{search:?}");
    assert!(
        search.tried.is_empty() && search.stuck.is_empty(),
        "{search:?}"
    );
    assert!(search.check.passed, "{search:?}");

    let cancelled = runner
        .find_culprit(env.work.path(), None, STATE_CHECK, std::future::ready(()))
        .await
        .unwrap_err();
    assert_eq!(cancelled.kind, ErrorKind::Cancelled);
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));

    // Another folder has no applied changes of its own.
    let bare = Env::new();
    let bare_runner = Runner::new(HostEnv::from_pairs(bare.vars.clone()));
    let none = bare_runner
        .find_culprit(bare.work.path(), None, STATE_CHECK, std::future::pending())
        .await
        .unwrap_err();
    assert_eq!(none.kind, ErrorKind::Usage);
    assert!(none.message.contains("no applied changes"), "{none}");
}

/// The PNG signature, which is not UTF-8: the picture command copies it from `sig.bin`.
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The picture command: `sig.bin` (the signature) and `word.txt` (a letter) make the PNG.
#[cfg(windows)]
const PICTURE_CMD: &str = "copy /b sig.bin+word.txt \"%MANDOR_PICTURE%\"";
#[cfg(not(windows))]
const PICTURE_CMD: &str = "cat sig.bin word.txt > \"$MANDOR_PICTURE\"";

/// Commits the signature and the letter `a` that the picture command reads.
fn picture_repo(env: &Env) {
    std::fs::write(env.work.path().join("sig.bin"), PNG_SIGNATURE).expect("write");
    std::fs::write(env.work.path().join("word.txt"), "a").expect("write");
    git(env.work.path(), &["add", "-A"]);
    git(env.work.path(), &["commit", "-q", "-m", "picture"]);
}

/// The bytes of a picture that shows `letter`.
fn picture_of(letter: &str) -> Vec<u8> {
    [PNG_SIGNATURE, letter.as_bytes()].concat()
}

/// Makes a change that waits for the user through the fake `claude`; returns its task id.
fn pending_edit(env: &Env, files: Value) -> String {
    // The CLI starts its own runtime, which an async test may not do on its thread.
    std::thread::scope(|s| {
        s.spawn(|| {
            env.install("claude", json!({ "write_files": files }));
            let (r, v) = env.run(&[
                "--cli",
                "claude",
                "--kind",
                "edit",
                "--apply",
                "manual",
                "Change it",
            ]);
            assert_eq!(r.code, 0, "{r:?}");
            assert_eq!(v["write"]["state"], "pending", "{v}");
            id(&v)
        })
        .join()
        .expect("edit")
    })
}

#[tokio::test]
async fn picture_of_a_waiting_change_shows_both_sides_and_leaves_the_user_alone() {
    let env = Env::new();
    picture_repo(&env);
    let task = pending_edit(&env, json!({"word.txt": "b"}));
    let status = git(env.work.path(), &["status", "--porcelain"]);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    runner
        .make_pictures(
            env.work.path(),
            &task,
            None,
            PICTURE_CMD,
            std::future::pending(),
        )
        .await
        .expect("pictures");
    assert_eq!(runner.picture(&task, Side::Before), Some(picture_of("a")));
    assert_eq!(runner.picture(&task, Side::After), Some(picture_of("b")));
    assert_eq!(env.read("word.txt").as_deref(), Some("a"));
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), status);
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&env), 0);
}

#[tokio::test]
async fn picture_of_an_applied_change_shows_the_pair_before_it_was_applied() {
    let env = Env::new();
    picture_repo(&env);
    let task = apply_edit(&env, json!({"word.txt": "b"}));
    assert_eq!(env.read("word.txt").as_deref(), Some("b"));
    let status = git(env.work.path(), &["status", "--porcelain"]);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    runner
        .make_pictures(
            env.work.path(),
            &task,
            None,
            PICTURE_CMD,
            std::future::pending(),
        )
        .await
        .expect("pictures");
    assert_eq!(runner.picture(&task, Side::Before), Some(picture_of("a")));
    assert_eq!(runner.picture(&task, Side::After), Some(picture_of("b")));
    assert_eq!(env.read("word.txt").as_deref(), Some("b"));
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), status);
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&env), 0);
}

/// The program prints what the copy holds, then goes on like a server until it is stopped.
#[tokio::test]
async fn a_program_runs_with_the_waiting_change_until_it_is_stopped() {
    let env = Env::new();
    picture_repo(&env);
    let task = pending_edit(&env, json!({"word.txt": "b"}));
    let status = git(env.work.path(), &["status", "--porcelain"]);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let command = if cfg!(windows) {
        "type word.txt&& echo.&& echo http://localhost:5173/& echo oops 1>&2& ping -n 60 127.0.0.1"
    } else {
        "cat word.txt; echo; echo http://localhost:5173/; echo oops >&2; sleep 60"
    };
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let mut stop = Some(stop);
    let mut said = vec![];
    let began = std::time::Instant::now();
    let code = runner
        .try_out(
            env.work.path(),
            &task,
            Some(if cfg!(windows) { "ver" } else { "true" }),
            command,
            |event| {
                said.push(event);
                let has = |w: &str| {
                    said.iter()
                        .any(|e| matches!(e, TryEvent::Output { line } if line.trim() == w))
                };
                if has("b") && has("http://localhost:5173/") && has("oops") {
                    let _ = stop.take().map(|s| s.send(()));
                }
            },
            async {
                let _ = stopped.await;
            },
        )
        .await
        .expect("try");
    assert_eq!(code, None, "{said:?}");
    assert_eq!(said[..2], [TryEvent::Setup, TryEvent::Running]);
    assert!(began.elapsed().as_secs() < 40, "it was stopped");
    // The folder of the user is as it was, and the copy is gone.
    assert_eq!(env.read("word.txt").as_deref(), Some("a"));
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), status);
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&env), 0);
}

#[tokio::test]
async fn a_program_that_ends_by_itself_gives_its_code_and_leaves_no_copy() {
    let env = Env::new();
    picture_repo(&env);
    let task = pending_edit(&env, json!({"word.txt": "b"}));
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let mut lines = vec![];
    let code = runner
        .try_out(
            env.work.path(),
            &task,
            None,
            "echo no port& exit 3"
                .replace('&', if cfg!(windows) { "&" } else { ";" })
                .as_str(),
            |event| {
                if let TryEvent::Output { line } = event {
                    lines.push(line.trim().to_string());
                }
            },
            std::future::pending(),
        )
        .await
        .expect("try");
    assert_eq!((code, lines), (Some(3), vec!["no port".to_string()]));
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
}

#[tokio::test]
async fn a_command_that_writes_no_picture_names_the_side_and_keeps_the_pair() {
    let env = Env::new();
    picture_repo(&env);
    let task = pending_edit(&env, json!({"word.txt": "b"}));
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    runner
        .make_pictures(
            env.work.path(),
            &task,
            None,
            PICTURE_CMD,
            std::future::pending(),
        )
        .await
        .expect("pictures");
    let kept = (
        runner.picture(&task, Side::Before),
        runner.picture(&task, Side::After),
    );
    let err = runner
        .make_pictures(
            env.work.path(),
            &task,
            None,
            "echo done",
            std::future::pending(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Usage);
    assert!(
        err.message
            .contains("the picture before the change wrote no file"),
        "{err}"
    );
    assert_eq!(
        (
            runner.picture(&task, Side::Before),
            runner.picture(&task, Side::After)
        ),
        kept
    );
    assert_eq!(env.worktrees_left(), 0);
    assert_eq!(verification_left(&env), 0);
}

/// Commits the files the proof tests change. The check needs `src/state.txt` to say `ok`, so
/// it passes only with a change that makes it so.
fn proof_repo(env: &Env) {
    std::fs::create_dir_all(env.work.path().join("src")).expect("mkdir");
    for (path, text) in [
        ("src/state.txt", "old\n"),
        ("src/one.txt", "one\n"),
        ("src/gone.txt", "gone\n"),
    ] {
        std::fs::write(env.work.path().join(path), text).expect("write");
    }
    git(env.work.path(), &["add", "-A"]);
    git(env.work.path(), &["commit", "-q", "-m", "proof"]);
}

/// Applies one edit that writes `files` and deletes `deletes` through the fake `claude`.
fn apply_edit_and_delete(env: &Env, files: Value, deletes: Value) -> String {
    // The CLI starts its own runtime, which an async test may not do on its thread.
    std::thread::scope(|s| {
        s.spawn(|| {
            env.install(
                "claude",
                json!({ "write_files": files, "delete_files": deletes }),
            );
            let (r, v) = env.run(&["--cli", "claude", "--kind", "edit", "Change it"]);
            assert_eq!(r.code, 0, "{r:?}");
            assert_eq!(v["write"]["state"], "applied", "{v}");
            id(&v)
        })
        .join()
        .expect("edit")
    })
}

#[tokio::test]
async fn proof_names_the_waiting_changes_the_check_does_not_need() {
    let env = Env::new();
    proof_repo(&env);
    let task = pending_edit(
        &env,
        json!({"src/state.txt": "ok\n", "src/one.txt": "one edit\n", "src/new.txt": "new\n", "tests/a.txt": "a\n"}),
    );
    let status = git(env.work.path(), &["status", "--porcelain"]);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let proof = runner
        .prove_changes(
            env.work.path(),
            &task,
            None,
            STATE_CHECK,
            std::future::pending(),
        )
        .await
        .expect("proof");
    assert!(proof.check.passed, "{proof:?}");
    assert_eq!(proof.needed, ["src/state.txt"], "{proof:?}");
    let mut unneeded = proof.unneeded.clone();
    unneeded.sort();
    assert_eq!(unneeded, ["src/new.txt", "src/one.txt"], "{proof:?}");
    assert!(proof.unknown.is_empty(), "{proof:?}");
    assert_eq!(env.read("src/state.txt").as_deref(), Some("old\n"));
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), status);
    assert!(
        runner
            .write_record(&task)
            .is_some_and(|w| w.state == ApplyState::Pending)
    );
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&env), 0);
}

#[tokio::test]
async fn proof_of_an_applied_change_names_a_deleted_file_the_check_does_not_need() {
    let env = Env::new();
    proof_repo(&env);
    let task = apply_edit_and_delete(
        &env,
        json!({"src/state.txt": "ok\n"}),
        json!(["src/gone.txt"]),
    );
    assert_eq!(env.read("src/gone.txt"), None);
    let status = git(env.work.path(), &["status", "--porcelain"]);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let proof = runner
        .prove_changes(
            env.work.path(),
            &task,
            None,
            STATE_CHECK,
            std::future::pending(),
        )
        .await
        .expect("proof");
    assert!(proof.check.passed, "{proof:?}");
    assert_eq!(proof.needed, ["src/state.txt"], "{proof:?}");
    assert_eq!(proof.unneeded, ["src/gone.txt"], "{proof:?}");
    assert!(proof.unknown.is_empty(), "{proof:?}");
    assert_eq!(env.read("src/state.txt").as_deref(), Some("ok\n"));
    assert_eq!(env.read("src/gone.txt"), None);
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), status);
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&env), 0);
}

/// `STATE_CHECK` that adds a line to a file in `dir` each time it starts, and that file.
fn counted_check(dir: &Path) -> (String, PathBuf) {
    let log = dir.join("runs.txt");
    (
        format!("echo run>>\"{}\" && {STATE_CHECK}", log.display()),
        log,
    )
}

fn check_runs(log: &Path) -> usize {
    std::fs::read_to_string(log).map_or(0, |text| text.lines().count())
}

#[tokio::test]
async fn proof_of_a_failing_check_lists_no_file() {
    let env = Env::new();
    proof_repo(&env);
    let task = pending_edit(
        &env,
        json!({"src/state.txt": "broken\n", "src/one.txt": "one edit\n"}),
    );
    let status = git(env.work.path(), &["status", "--porcelain"]);
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let logs = tempfile::tempdir().expect("logs");
    let (check, log) = counted_check(logs.path());
    let proof = runner
        .prove_changes(env.work.path(), &task, None, &check, std::future::pending())
        .await
        .expect("proof");
    assert_eq!(check_runs(&log), 1);
    assert!(!proof.check.passed, "{proof:?}");
    assert!(
        proof.unneeded.is_empty() && proof.needed.is_empty() && proof.unknown.is_empty(),
        "{proof:?}"
    );
    assert_eq!(git(env.work.path(), &["status", "--porcelain"]), status);
    assert_eq!((env.worktrees_left(), env.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&env), 0);
}

#[tokio::test]
async fn proof_needs_a_change_that_is_not_a_test_and_a_cancel_leaves_nothing() {
    let env = Env::new();
    proof_repo(&env);
    let tests_only = pending_edit(&env, json!({"tests/a.txt": "a\n"}));
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let err = runner
        .prove_changes(
            env.work.path(),
            &tests_only,
            None,
            STATE_CHECK,
            std::future::pending(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Usage);
    assert!(err.message.contains("only test files changed"), "{err}");

    let other = Env::new();
    proof_repo(&other);
    let task = pending_edit(
        &other,
        json!({"src/state.txt": "ok\n", "src/one.txt": "one edit\n"}),
    );
    let status = git(other.work.path(), &["status", "--porcelain"]);
    let other_runner = Runner::new(HostEnv::from_pairs(other.vars.clone()));
    // Fires once the check has started for the second time, so for the first file left out.
    let logs = tempfile::tempdir().expect("logs");
    let (check, log) = counted_check(logs.path());
    let cancel = std::future::poll_fn(move |cx| {
        if check_runs(&log) >= 2 {
            return std::task::Poll::Ready(());
        }
        cx.waker().wake_by_ref();
        std::task::Poll::Pending
    });
    let cancelled = other_runner
        .prove_changes(other.work.path(), &task, None, &check, cancel)
        .await
        .unwrap_err();
    assert_eq!(cancelled.kind, ErrorKind::Cancelled, "{cancelled}");
    assert_eq!(git(other.work.path(), &["status", "--porcelain"]), status);
    assert_eq!((other.worktrees_left(), other.git_worktrees()), (0, 1));
    assert_eq!(verification_left(&other), 0);
}

#[tokio::test]
async fn installed_packages_stay_for_the_next_task_but_not_of_a_cancelled_one() {
    let env = Env::new();
    let work = env.work.path();
    std::fs::write(work.join(".gitignore"), "node_modules/\n").expect("write");
    std::fs::write(work.join("package.json"), "{}\n").expect("write");
    std::fs::write(work.join("package-lock.json"), "{}\n").expect("write");
    git(work, &["add", "-A"]);
    git(work, &["commit", "-q", "-m", "packages"]);
    let installs = json!({"node_modules/x/index.js": "x\n"});

    env.install("claude", json!({"write_files": installs, "hang": true}));
    let runner = Runner::new(HostEnv::from_pairs(env.vars.clone()));
    let task = runner.prepare(verification_task(&env, TaskKind::Edit, ""));
    let copies = env.data.path().join("wt");
    let cancel = async {
        let installed = |copy: std::fs::DirEntry| copy.path().join("node_modules/x/index.js");
        while !std::fs::read_dir(&copies)
            .is_ok_and(|d| d.flatten().any(|copy| installed(copy).is_file()))
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    let cancelled = runner.execute(task, cancel).await.result;
    assert_eq!(cancelled.status, RunStatus::Cancelled, "{cancelled:?}");
    assert_eq!(env.worktrees_left(), 0);

    env.install("claude", json!({"write_files": installs}));
    let task = runner.prepare(verification_task(&env, TaskKind::Edit, ""));
    let first = runner.execute(task, std::future::pending()).await.result;
    assert_eq!(first.status, RunStatus::Ok, "{first:?}");
    assert_eq!(env.worktrees_left(), 1, "the kept packages");

    env.install(
        "claude",
        json!({"record_paths": ["node_modules/x/index.js"]}),
    );
    let task = runner.prepare(verification_task(&env, TaskKind::Edit, ""));
    let second = runner.execute(task, std::future::pending()).await.result;
    assert_eq!(second.status, RunStatus::Ok, "{second:?}");
    assert_eq!(env.record("claude")["read"], json!(["x\n"]));
    assert_eq!(env.worktrees_left(), 1);
}
