//! How much of the ChatGPT plan is used, as Codex itself says it: `codex app-server`, the
//! interface that Codex has for programs like this one, answers `account/rateLimits/read`.
//!
//! Only for a user whose team has Codex with the subscription login. Mandor opens no page and
//! reads no login, and the question starts no task, so it uses nothing of the plan.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use mandor_adapters::codex_app::{LimitWindow, LimitsStep, limits};
use mandor_core::{AuthMode, CliId, tr};
use mandor_runner::Runner;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::config::AppConfig;

/// One window of the plan, for the Usage page.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Window {
    used_percent: f64,
    minutes: Option<i64>,
    resets_unix: Option<i64>,
}

impl From<LimitWindow> for Window {
    fn from(w: LimitWindow) -> Self {
        Self {
            used_percent: w.used_percent,
            minutes: w.minutes,
            resets_unix: w.resets_unix,
        }
    }
}

/// Codex asks its server, so it takes longer than a version.
const LIMIT: Duration = Duration::from_secs(20);
/// How long Codex may take to end once it has nothing more to read.
const END: Duration = Duration::from_secs(3);

/// Whether some team gives Codex tasks with the subscription.
pub(crate) fn uses_subscription(config: &AppConfig) -> bool {
    config
        .teams
        .iter()
        .flat_map(|t| std::iter::once(&t.main).chain(t.helpers.iter().map(|h| &h.agent)))
        .any(|a| a.cli == CliId::Codex && a.auth == AuthMode::Subscription)
}

/// Asks Codex. An empty list is an account without such windows.
pub(crate) async fn read(runner: &Runner) -> Result<Vec<Window>, String> {
    let report = runner.workers_report();
    let program = report
        .workers
        .iter()
        .find(|w| w.cli == CliId::Codex && w.installed)
        .and_then(|w| w.path.clone())
        .ok_or_else(|| tr("Codex is not installed", "Codex belum terpasang").to_string())?;
    let (args, env) = limits::command(runner.host());
    let mut cmd = tokio::process::Command::new(Path::new(&program));
    cmd.args(args)
        .env_clear()
        .envs(env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let pid = child.id();
    let answer = tokio::time::timeout(LIMIT, ask(&mut child)).await;
    // Its input has ended with the question, so it goes by itself. What does not is stopped, with
    // the real program behind the script that npm puts on the PATH.
    if tokio::time::timeout(END, child.wait()).await.is_err()
        && let Some(pid) = pid
    {
        mandor_proc::kill_tree(pid);
    }
    let late = |_| {
        tr(
            "Codex gave no answer in time",
            "Codex tidak menjawab tepat waktu",
        )
    };
    let windows = answer.map_err(late)??;
    Ok(windows.into_iter().map(Window::from).collect())
}

async fn ask(child: &mut tokio::process::Child) -> Result<Vec<LimitWindow>, String> {
    let gone = || {
        tr(
            "Codex ended without an answer",
            "Codex berhenti tanpa jawaban",
        )
        .to_string()
    };
    let mut stdin = child.stdin.take().ok_or_else(gone)?;
    let mut lines = BufReader::new(child.stdout.take().ok_or_else(gone)?).lines();
    let version = env!("CARGO_PKG_VERSION");
    let mut next = Some(limits::first(version));
    loop {
        if let Some(words) = next.take() {
            stdin.write_all(&words).await.map_err(|_| gone())?;
            stdin.flush().await.map_err(|_| gone())?;
        }
        let line = lines
            .next_line()
            .await
            .map_err(|_| gone())?
            .ok_or_else(gone)?;
        match limits::step(line.as_bytes()) {
            LimitsStep::Wait => {}
            LimitsStep::Send(words) => next = Some(words),
            LimitsStep::Done(answer) => return answer,
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use mandor_adapters::HostEnv;
    use std::os::unix::fs::PermissionsExt;

    async fn with(script: &str) -> Result<Vec<Window>, String> {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("codex");
        std::fs::write(&program, format!("#!/bin/sh\n{script}")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:/usr/bin:/bin", dir.path().display());
        read(&Runner::new(HostEnv::from_pairs([("PATH", path.as_str())]))).await
    }

    #[tokio::test]
    async fn codex_is_asked_and_its_answer_is_passed_on() {
        let found = with(
            r#"read a; echo '{"id":1,"result":{}}'; read b; read c
case "$c" in *account/rateLimits/read*) echo '{"method":"x"}'
echo '{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":40,"windowDurationMins":300}}}}';; esac"#,
        )
        .await
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].used_percent, 40.0);
    }

    #[tokio::test]
    async fn a_codex_that_ends_or_refuses_is_an_error() {
        assert!(with("exit 1").await.is_err());
        let said = with(r#"read a; echo '{"id":1,"error":{"message":"too old"}}'"#).await;
        assert_eq!(said.unwrap_err(), "too old");
    }
}
