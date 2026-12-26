//! First-run detection: which worker CLIs are installed, their versions, and whether a
//! saved login is present, without reading any credential.
//!
//! "Saved login present" only checks that a CLI's own login file exists, by path. Mandor
//! never opens it. Where a CLI keeps its login somewhere Mandor cannot see without
//! reading it (the macOS keychain, an unknown path), the answer is "unknown".

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mandor_adapters::{HostEnv, adapter_for};
use mandor_core::policy::{self, DenyReason, POLICY_MAX_AGE_DAYS, PolicyCtx};
use mandor_core::{AuthMode, CliId, is_provider_key_var, tr};
use mandor_runner::{Runner, WorkersReport};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Detection {
    pub report: WorkersReport,
    pub clis: Vec<CliExtra>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct CliExtra {
    pub cli: CliId,
    /// Each login mode with an explanation for the window.
    pub modes: Vec<ModeText>,
    /// First line of `<program> --version`, when the program is installed.
    pub version: Option<String>,
    /// `Some(true)` when the CLI's own login file exists, `None` when Mandor cannot tell.
    pub saved_login: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ModeText {
    pub auth: AuthMode,
    pub usable: bool,
    pub text: Option<String>,
}

pub(crate) async fn detect(runner: &Runner) -> Detection {
    let report = runner.workers_report();
    let host = runner.host().clone();
    let ctx = crate::engine::policy_ctx(runner);
    let mut clis = Vec::new();
    for w in &report.workers {
        let version = match &w.path {
            Some(p) if w.installed => version_of(Path::new(p)).await,
            _ => None,
        };
        let modes = w
            .modes
            .iter()
            .map(|m| mode_text(w.cli, m.auth, m.usable, &key_vars(w.cli), ctx))
            .collect();
        clis.push(CliExtra {
            cli: w.cli,
            modes,
            version,
            saved_login: saved_login(w.cli, &host),
        });
    }
    Detection { report, clis }
}

/// Runs `<program> --version` with a short time limit. Only the first line is kept.
async fn version_of(program: &Path) -> Option<String> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.arg("--version")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    drop_provider_keys(&mut cmd, std::env::vars_os().map(|(name, _)| name));
    #[cfg(windows)]
    {
        // No console window flashes up from a GUI app.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = tokio::time::timeout(Duration::from_secs(10), cmd.output())
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(80).collect())
}

/// A CLI asked for its version gets no key of a custom provider.
fn drop_provider_keys(cmd: &mut tokio::process::Command, names: impl Iterator<Item = OsString>) {
    for name in names {
        if name.to_str().is_some_and(is_provider_key_var) {
            cmd.env_remove(name);
        }
    }
}

fn key_vars(cli: CliId) -> Vec<&'static str> {
    adapter_for(cli)
        .map(|a| a.api_key_vars().to_vec())
        .unwrap_or_default()
}

/// Why a login mode can or cannot be used, in the window's language.
pub(crate) fn mode_text(
    cli: CliId,
    auth: AuthMode,
    usable: bool,
    key_vars: &[&str],
    ctx: PolicyCtx,
) -> ModeText {
    let text = match (auth, policy::decide(cli, auth, ctx)) {
        (_, Err(DenyReason::NoApiKeyLogin)) => Some(tr!(
            "No API key login; this CLI only uses its own login (opt-in)",
            "Tidak punya login API key; CLI ini hanya memakai login bawaannya (opt-in)"
        )),
        (_, Err(DenyReason::SubscriptionDenied)) if cli == CliId::Claude => Some(tr!(
            "Mandor must not run it as a helper. As the main agent, you type in the real Claude \
             Code yourself, in the Terminal tab",
            "Tidak boleh dijalankan Mandor sebagai agen pembantu. Sebagai agen utama, kamu \
             mengetik sendiri di Claude Code asli, di tab Terminal"
        )),
        (_, Err(DenyReason::SubscriptionDenied)) => Some(tr!(
            "Mandor must not run it; use an API key",
            "Tidak boleh dijalankan Mandor; pakai API key"
        )),
        (_, Err(DenyReason::TableTooOld { age_days })) => Some(tr!(
            "The ToS table was checked {age_days} days ago (limit {POLICY_MAX_AGE_DAYS}); update Mandor",
            "Tabel ToS dicek {age_days} hari lalu (batas {POLICY_MAX_AGE_DAYS}); update Mandor"
        )),
        (_, Err(DenyReason::InCi)) => Some(tr!(
            "Off because the CI variable is set",
            "Mati karena variabel CI menyala"
        )),
        (AuthMode::ApiKey, Ok(_)) if !usable => Some(tr!(
            "No key yet: save {} in Settings, or set it in the environment",
            "Belum ada key: simpan {} di Pengaturan, atau set di environment",
            key_vars.join(tr(" or ", " atau "))
        )),
        (AuthMode::ApiKey, Ok(_)) => None,
        (AuthMode::Subscription, Ok(d)) => Some(tr!(
            "Opt-in, for personal use, at most {} at a time. Uses the CLI's own login, which \
             Mandor never reads",
            "Opt-in, untuk pemakaian pribadi, maksimal {} tugas sekaligus. Memakai login CLI \
             itu sendiri, yang tidak pernah dibaca Mandor",
            d.max_concurrent.unwrap_or(1)
        )),
    };
    ModeText { auth, usable, text }
}

fn home(host: &HostEnv) -> Option<PathBuf> {
    host.non_empty("USERPROFILE")
        .or_else(|| host.non_empty("HOME"))
        .map(PathBuf::from)
}

/// Whether the CLI's own login file exists. Only the path is checked.
fn saved_login(cli: CliId, host: &HostEnv) -> Option<bool> {
    let path = match cli {
        CliId::Codex => host
            .non_empty("CODEX_HOME")
            .map(PathBuf::from)
            .or_else(|| home(host).map(|h| h.join(".codex")))?
            .join("auth.json"),
        CliId::Claude => {
            // On macOS Claude Code keeps its login in the keychain.
            if cfg!(target_os = "macos") {
                return None;
            }
            host.non_empty("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .or_else(|| home(host).map(|h| h.join(".claude")))?
                .join(".credentials.json")
        }
        CliId::Agy | CliId::Opencode | CliId::Omp => return None,
    };
    Some(path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_probe_loses_provider_keys_only() {
        let mut cmd = tokio::process::Command::new("unused");
        let names = ["MANDOR_PROVIDER_MY_GW_KEY", "PATH"].map(OsString::from);
        drop_provider_keys(&mut cmd, names.into_iter());
        let changed: Vec<_> = cmd.as_std().get_envs().collect();
        assert_eq!(
            changed,
            [(std::ffi::OsStr::new("MANDOR_PROVIDER_MY_GW_KEY"), None)]
        );
    }

    #[test]
    fn saved_login_checks_only_that_the_file_exists() {
        let dir = tempfile::tempdir().expect("tempdir");
        let host = HostEnv::from_pairs([("CODEX_HOME", dir.path().to_string_lossy())]);
        assert_eq!(saved_login(CliId::Codex, &host), Some(false));
        std::fs::write(dir.path().join("auth.json"), "{}").expect("write");
        assert_eq!(saved_login(CliId::Codex, &host), Some(true));
        assert_eq!(saved_login(CliId::Omp, &host), None);
    }
}
