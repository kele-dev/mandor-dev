//! First-run detection: which worker CLIs are installed, their versions, and whether a
//! saved login is present, without reading any credential.
//!
//! "Saved login present" only checks that a CLI's own login file exists, by path. Mandor
//! never opens it. Where a CLI keeps its login somewhere Mandor cannot see without
//! reading it (the macOS keychain, an unknown path), the answer is "unknown".
//! Antigravity says it itself, with the exit code of `agy login --status`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mandor_adapters::env::build_env;
use mandor_adapters::{HostEnv, adapter_for};
use mandor_core::policy::{self, DenyReason, POLICY_MAX_AGE_DAYS, PolicyCtx};
use mandor_core::spec::validate_model;
use mandor_core::{AuthMode, CliId, is_provider_key_var, tr};
use mandor_runner::{Runner, WorkersReport};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Detection {
    pub report: WorkersReport,
    pub clis: Vec<CliExtra>,
    /// The CLIs that can be installed from the window.
    pub installers: Vec<InstallerView>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct InstallerView {
    pub cli: CliId,
    /// What the window shows, and runs when the user asks for it.
    pub command: &'static str,
    /// The page of the maker.
    pub page: &'static str,
}

/// Looks for folders with programs that Mandor did not get in its PATH: those that an installer
/// added to the user's PATH after Mandor started, and the folder of Claude Code's own
/// installer, which leaves PATH to the user. True when there is a new one.
pub(crate) fn find_program_folders() -> bool {
    let mut folders = mandor_proc::user_path()
        .map(|p| mandor_adapters::env::split_path(&p))
        .unwrap_or_default();
    if cfg!(windows)
        && let Some(home) = HostEnv::from_process().non_empty("USERPROFILE")
    {
        folders.push(format!("{home}\\.local\\bin"));
    }
    mandor_adapters::env::add_program_folders(folders)
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct CliExtra {
    pub cli: CliId,
    /// Each login mode with an explanation for the window.
    pub modes: Vec<ModeText>,
    /// First line of `<program> --version`, when the program is installed.
    pub version: Option<String>,
    /// `Some(true)` when the CLI's own login file exists or, for Antigravity, when it says
    /// so itself; `None` when Mandor cannot tell.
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
        let (version, saved_login) = match &w.path {
            Some(p) if w.installed && w.cli == CliId::Agy => {
                tokio::join!(
                    version_of(Path::new(p), w.cli, &host),
                    agy_login(Path::new(p), &host)
                )
            }
            Some(p) if w.installed => (
                version_of(Path::new(p), w.cli, &host).await,
                saved_login(w.cli, &host),
            ),
            _ => (None, saved_login(w.cli, &host)),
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
            saved_login,
        });
    }
    let installers = mandor_term::installers()
        .iter()
        .map(|i| InstallerView {
            cli: i.cli,
            command: i.command,
            page: i.page,
        })
        .collect();
    Detection {
        report,
        clis,
        installers,
    }
}

/// One model a CLI takes: `id` goes to the CLI, `name` is what the window shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ModelChoice {
    pub id: String,
    pub name: String,
}

/// The aliases Claude Code takes as its model; it has no command that lists its models.
const CLAUDE_ALIASES: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

/// The models a CLI can run, read from the CLI's own list. Claude Code is not asked at all.
pub(crate) async fn models(runner: &Runner, cli: CliId) -> Result<Vec<ModelChoice>, String> {
    let args: &[&str] = match cli {
        CliId::Claude => {
            return Ok(CLAUDE_ALIASES
                .iter()
                .map(|m| ModelChoice {
                    id: m.to_string(),
                    name: m.to_string(),
                })
                .collect());
        }
        CliId::Codex => &["debug", "models"],
        CliId::Agy | CliId::Opencode => &["models"],
        CliId::Omp => &["models", "--json", "--no-extensions"],
    };
    let report = runner.workers_report();
    let program = report
        .workers
        .iter()
        .find(|w| w.cli == cli && w.installed)
        .and_then(|w| w.path.as_ref())
        .ok_or_else(|| unreadable(cli))?;
    let host = runner.host().clone();
    let mut cmd = probe(Path::new(program), cli, &host);
    cmd.args(args);
    let out = tokio::time::timeout(PROBE_LIMIT, cmd.output())
        .await
        .map_err(|_| unreadable(cli))?
        .map_err(|_| unreadable(cli))?;
    let list = if out.status.success() {
        parse_models(cli, &String::from_utf8_lossy(&out.stdout))
    } else {
        Vec::new()
    };
    if list.is_empty() {
        Err(unreadable(cli))
    } else {
        Ok(list)
    }
}

/// Why the model list of a CLI cannot be shown, in the window's language.
fn unreadable(cli: CliId) -> String {
    let name = cli.display_name();
    tr!(
        "Mandor could not read the model list of {name}",
        "Mandor tidak bisa membaca daftar model {name}"
    )
}

/// Reads a model list in the CLI's own format. Ids that Mandor would not pass to a CLI are
/// dropped; text that does not parse gives an empty list.
fn parse_models(cli: CliId, out: &str) -> Vec<ModelChoice> {
    #[derive(Deserialize)]
    struct Codex {
        models: Vec<CodexModel>,
    }
    #[derive(Deserialize)]
    struct CodexModel {
        slug: String,
        display_name: String,
        visibility: String,
        priority: i64,
    }
    #[derive(Deserialize)]
    struct Omp {
        models: Vec<OmpModel>,
    }
    #[derive(Deserialize)]
    struct OmpModel {
        kind: String,
        selector: String,
    }

    let list: Vec<ModelChoice> = match cli {
        CliId::Claude => Vec::new(),
        CliId::Codex => match serde_json::from_str::<Codex>(out) {
            Ok(catalog) => {
                let mut shown: Vec<CodexModel> = catalog
                    .models
                    .into_iter()
                    .filter(|m| m.visibility == "list")
                    .collect();
                shown.sort_by_key(|m| m.priority);
                shown
                    .into_iter()
                    .map(|m| ModelChoice {
                        id: m.slug,
                        name: m.display_name,
                    })
                    .collect()
            }
            Err(_) => Vec::new(),
        },
        CliId::Agy => out
            .lines()
            .filter_map(|line| {
                let (id, name) = line.split_once('\t')?;
                Some(ModelChoice {
                    id: id.trim().to_string(),
                    name: name.trim().to_string(),
                })
            })
            .collect(),
        CliId::Opencode => out
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| ModelChoice {
                id: l.to_string(),
                name: l.to_string(),
            })
            .collect(),
        CliId::Omp => match serde_json::from_str::<Omp>(out) {
            Ok(catalog) => catalog
                .models
                .into_iter()
                .filter(|m| m.kind == "chat")
                .map(|m| ModelChoice {
                    id: m.selector.clone(),
                    name: m.selector,
                })
                .collect(),
            Err(_) => Vec::new(),
        },
    };
    // The window keys the list by id, so a repeated id keeps only its first place.
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|m| validate_model(&m.id).is_ok() && seen.insert(m.id.clone()))
        .collect()
}

/// Runs `<program> --version` with a short time limit. Only the first line is kept.
async fn version_of(program: &Path, cli: CliId, host: &HostEnv) -> Option<String> {
    let mut cmd = probe(program, cli, host);
    cmd.arg("--version");
    let out = tokio::time::timeout(PROBE_LIMIT, cmd.output())
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.chars().take(80).collect())
}

/// Whether the user is signed in to Antigravity, by its own answer; what it prints is ignored.
async fn agy_login(program: &Path, host: &HostEnv) -> Option<bool> {
    let mut cmd = probe(program, CliId::Agy, host);
    cmd.args(["login", "--status"])
        .stdout(std::process::Stdio::null());
    let status = tokio::time::timeout(PROBE_LIMIT, cmd.status())
        .await
        .ok()?
        .ok()?;
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

/// How long a CLI may take to answer a question.
const PROBE_LIMIT: Duration = Duration::from_secs(10);

/// A question to a CLI: no input, no error output, no window and no key of a custom provider.
/// Antigravity is asked in the environment of its tasks, which holds no API key, so that its
/// answer is the one that counts for them.
fn probe(program: &Path, cli: CliId, host: &HostEnv) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    cmd.stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    if cli == CliId::Agy {
        cmd.env_clear().envs(build_env(host, &[], vec![]));
    } else {
        drop_provider_keys(&mut cmd, std::env::vars_os().map(|(name, _)| name));
    }
    #[cfg(windows)]
    {
        // No console window flashes up from a GUI app.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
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
    fn antigravity_is_asked_in_the_environment_of_its_tasks() {
        let host = HostEnv::from_pairs([
            ("PATH", "p"),
            ("GEMINI_API_KEY", "sk-g"),
            ("MANDOR_PROVIDER_MY_GW_KEY", "sk-p"),
        ]);
        let cmd = probe(Path::new("unused"), CliId::Agy, &host);
        let mut names: Vec<_> = cmd.as_std().get_envs().map(|(name, _)| name).collect();
        names.sort_unstable();
        assert_eq!(names, ["MANDOR_DEPTH", "PATH"]);
    }

    #[test]
    fn model_lists_are_read_in_each_format() {
        let choice = |id: &str, name: &str| ModelChoice {
            id: id.into(),
            name: name.into(),
        };
        let codex = r#"{"models":[
            {"slug":"gpt-5","display_name":"GPT-5","visibility":"list","priority":2},
            {"slug":"old","display_name":"Old","visibility":"hide","priority":0},
            {"slug":"gpt-5-mini","display_name":"GPT-5 mini","visibility":"list","priority":1},
            {"slug":"-bad","display_name":"Bad","visibility":"list","priority":3}]}"#;
        assert_eq!(
            parse_models(CliId::Codex, codex),
            [choice("gpt-5-mini", "GPT-5 mini"), choice("gpt-5", "GPT-5")]
        );
        assert_eq!(
            parse_models(CliId::Agy, "gemini-3\tGemini 3 (High)\n"),
            [choice("gemini-3", "Gemini 3 (High)")]
        );
        assert_eq!(
            parse_models(
                CliId::Opencode,
                "openai/gpt-5\n\nanthropic/sonnet\nopenai/gpt-5\n"
            ),
            [
                choice("openai/gpt-5", "openai/gpt-5"),
                choice("anthropic/sonnet", "anthropic/sonnet")
            ]
        );
        let omp = r#"{"models":[{"kind":"chat","selector":"anthropic/sonnet"},{"kind":"image","selector":"img/x"}]}"#;
        assert_eq!(
            parse_models(CliId::Omp, omp),
            [choice("anthropic/sonnet", "anthropic/sonnet")]
        );
        assert!(parse_models(CliId::Omp, "not json").is_empty());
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
