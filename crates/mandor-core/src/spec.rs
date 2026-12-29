//! The task spec (`spec.json`).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::context::PastTask;
use crate::error::{ErrorKind, MandorError};
use crate::provider::Provider;
use crate::role::RoleBrief;
use crate::write::ApplyMode;

pub const SPEC_SCHEMA: &str = "mandor.spec/v0";

/// Largest goal accepted, in bytes. The rendered prompt stays well under the 10 MB
/// stdin cap of Claude Code.
pub const MAX_GOAL_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CliId {
    Claude,
    Codex,
    Agy,
    Opencode,
    Omp,
}

impl CliId {
    pub const ALL: [CliId; 5] = [
        CliId::Claude,
        CliId::Codex,
        CliId::Agy,
        CliId::Opencode,
        CliId::Omp,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            CliId::Claude => "claude",
            CliId::Codex => "codex",
            CliId::Agy => "agy",
            CliId::Opencode => "opencode",
            CliId::Omp => "omp",
        }
    }

    /// The login with which the CLI's interactive screen can do a task for Mandor: it takes the
    /// task as an argument and reports the end of a turn. `None` when it cannot.
    pub fn terminal_auth(self) -> Option<AuthMode> {
        match self {
            CliId::Codex | CliId::Agy => Some(AuthMode::Subscription),
            CliId::Opencode | CliId::Omp => Some(AuthMode::ApiKey),
            CliId::Claude => None,
        }
    }

    /// Whether the CLI takes pictures in a way its own documentation describes: an option of
    /// Codex and OpenCode, a path in the message for Claude Code.
    pub fn takes_images(self) -> bool {
        matches!(self, CliId::Codex | CliId::Opencode | CliId::Claude)
    }

    /// Name people know the CLI by.
    pub fn display_name(self) -> &'static str {
        match self {
            CliId::Claude => "Claude Code",
            CliId::Codex => "Codex CLI",
            CliId::Agy => "Antigravity CLI",
            CliId::Opencode => "OpenCode",
            CliId::Omp => "omp",
        }
    }
}

impl fmt::Display for CliId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    ApiKey,
    Subscription,
}

impl AuthMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AuthMode::ApiKey => "api_key",
            AuthMode::Subscription => "subscription",
        }
    }
}

impl fmt::Display for AuthMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Explore,
    Review,
    Research,
    Edit,
    Test,
}

impl TaskKind {
    pub fn is_read_only(self) -> bool {
        matches!(
            self,
            TaskKind::Explore | TaskKind::Review | TaskKind::Research
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TaskKind::Explore => "explore",
            TaskKind::Review => "review",
            TaskKind::Research => "research",
            TaskKind::Edit => "edit",
            TaskKind::Test => "test",
        }
    }
}

impl TaskKind {
    /// Every kind, in the order the catalog lists them.
    pub const ALL: [TaskKind; 5] = [
        TaskKind::Explore,
        TaskKind::Test,
        TaskKind::Edit,
        TaskKind::Review,
        TaskKind::Research,
    ];
}

impl fmt::Display for TaskKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Time limits for one task, in milliseconds so tests can use short limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timeouts {
    /// Whole run.
    pub total_ms: u64,
    /// Longest stretch without output.
    pub idle_ms: u64,
    /// Wait between the soft stop and the hard kill (10 seconds for every kind).
    pub grace_ms: u64,
}

impl Timeouts {
    /// Limits for a task of this kind. Reading tasks get 15 minutes in all and
    /// 5 minutes without output; writing tasks (`edit`, `test`) get 60 and 10,
    /// because a change and its checks take longer.
    pub fn for_kind(kind: TaskKind) -> Self {
        let (total_min, idle_min) = if kind.is_read_only() {
            (15, 5)
        } else {
            (60, 10)
        };
        Self {
            total_ms: total_min * 60 * 1000,
            idle_ms: idle_min * 60 * 1000,
            grace_ms: 10 * 1000,
        }
    }
}

impl Default for Timeouts {
    /// The reading values, the same as `for_kind(TaskKind::Explore)`.
    fn default() -> Self {
        Self::for_kind(TaskKind::Explore)
    }
}

/// How hard the model thinks, as the CLI names it. No effort is the CLI's own default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub const ALL: [Effort; 5] = [
        Effort::Low,
        Effort::Medium,
        Effort::High,
        Effort::Xhigh,
        Effort::Max,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSpec {
    pub schema: String,
    pub task_id: String,
    pub goal: String,
    pub kind: TaskKind,
    pub cli: CliId,
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    pub auth: AuthMode,
    pub cwd: String,
    /// Path globs the task may touch. Empty means the whole working directory.
    pub scope: Vec<String>,
    /// Command that checks the work. Not run by read-only tasks.
    pub accept: Option<String>,
    /// When the changes of an `edit` task reach the working directory.
    #[serde(default)]
    pub apply: ApplyMode,
    pub timeouts: Timeouts,
    pub prompt_version: String,
    /// The session of the CLI that this task goes on in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    /// What the task may cost in USD, all runs together. `None` is no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    /// The earlier tasks of the conversation, oldest first; filled right before the
    /// first prompt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<PastTask>,
    /// The role of the helper the task was sent to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<RoleBrief>,
    /// The stored mention of the helper the task was given to, such as `writer2`; it tells
    /// a later task whose answer it reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The notes of the folder, oldest first: what the user and the main agent wrote down.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// The rules files in the worker's folder, such as `AGENTS.md`; filled right before a
    /// prompt, in the worker's spec only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// The user's own provider the worker talks to; `None` is the official one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    /// Pictures the user sent along: files in the run folder of the task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

impl TaskSpec {
    /// Checks what can be checked without touching the system.
    pub fn validate(&self) -> Result<(), MandorError> {
        if self.goal.trim().is_empty() {
            return Err(MandorError::new(ErrorKind::Usage, "goal is empty"));
        }
        if self.goal.len() > MAX_GOAL_BYTES {
            return Err(MandorError::new(
                ErrorKind::Usage,
                format!(
                    "goal is {} bytes, the limit is {MAX_GOAL_BYTES}",
                    self.goal.len()
                ),
            ));
        }
        if let Some(model) = &self.model {
            validate_model(model)?;
        }
        if let Some(id) = &self.resume {
            validate_resume(id)?;
        }
        if let Some(provider) = &self.provider {
            provider.validate()?;
            let wrong = if self.auth != AuthMode::ApiKey {
                Some("a custom provider only works with an API key".to_string())
            } else if !provider.api.runs_on(self.cli) {
                Some(format!(
                    "{} cannot use the API format of the provider {}",
                    self.cli.display_name(),
                    provider.name
                ))
            } else if self.model.is_none() {
                Some(format!("the provider {} needs a model", provider.name))
            } else {
                None
            };
            if let Some(message) = wrong {
                return Err(MandorError::new(ErrorKind::Usage, message));
            }
        }
        if self.kind.is_read_only() && !self.scope.is_empty() {
            return Err(MandorError::new(
                ErrorKind::Usage,
                "a scope is only for tasks that write (edit, test)",
            ));
        }
        crate::scope::normalize_all(&self.scope)?;
        if let Some(accept) = &self.accept {
            validate_accept(accept)?;
        }
        if self.timeouts.total_ms == 0 || self.timeouts.idle_ms == 0 {
            return Err(MandorError::new(
                ErrorKind::Usage,
                "time limits must be greater than zero",
            ));
        }
        if self.budget_usd.is_some_and(|b| !(b.is_finite() && b > 0.0)) {
            return Err(MandorError::new(
                ErrorKind::Usage,
                "budget must be more than 0",
            ));
        }
        Ok(())
    }

    /// The model as it is recorded: `<provider id>/<model>` with a custom provider, so it
    /// does not mix with the history of the official workers.
    pub fn model_label(&self) -> Option<String> {
        let model = self.model.as_deref()?;
        Some(match &self.provider {
            Some(p) => format!("{}/{model}", p.id),
            None => model.to_string(),
        })
    }
}

/// A plain read-only spec for tests in this and other crates.
#[doc(hidden)]
pub fn test_spec(cli: CliId, kind: TaskKind) -> TaskSpec {
    TaskSpec {
        schema: SPEC_SCHEMA.into(),
        task_id: "01TESTTASK".into(),
        goal: "Explain the auth module".into(),
        kind,
        cli,
        model: None,
        effort: None,
        auth: AuthMode::ApiKey,
        cwd: ".".into(),
        scope: vec![],
        accept: None,
        apply: ApplyMode::Auto,
        timeouts: Timeouts::default(),
        prompt_version: crate::prompt::PROMPT_VERSION.into(),
        resume: None,
        budget_usd: None,
        context: vec![],
        role: None,
        agent: None,
        notes: vec![],
        rules: vec![],
        provider: None,
        images: vec![],
    }
}

/// Longest acceptance command, in bytes.
pub const MAX_ACCEPT_BYTES: usize = 4096;

/// The acceptance command is the user's own shell command; it only has to be one
/// non-empty line of reasonable length.
pub fn validate_accept(accept: &str) -> Result<(), MandorError> {
    validate_command("accept", accept)
}

/// The same limits for the setup command run before the worker of a task that writes.
pub fn validate_setup(setup: &str) -> Result<(), MandorError> {
    validate_command("setup", setup)
}

fn validate_command(what: &str, cmd: &str) -> Result<(), MandorError> {
    let a = cmd.trim();
    if a.is_empty() {
        return Err(MandorError::new(
            ErrorKind::Usage,
            format!("the {what} command is empty"),
        ));
    }
    if a.len() > MAX_ACCEPT_BYTES || a.contains(['\n', '\r', '\0']) {
        return Err(MandorError::new(
            ErrorKind::Usage,
            format!("the {what} command must be one line of at most {MAX_ACCEPT_BYTES} bytes"),
        ));
    }
    Ok(())
}

/// A session id goes on a command line, so only a plain character set is allowed.
fn validate_resume(id: &str) -> Result<(), MandorError> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(MandorError::new(
            ErrorKind::Usage,
            format!("session id {id:?} has characters Mandor does not pass to a CLI"),
        ))
    }
}

/// Model names go into process arguments, so only a plain character set is allowed.
pub fn validate_model(model: &str) -> Result<(), MandorError> {
    let ok = !model.is_empty()
        && model.len() <= 128
        && !model.starts_with('-')
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '/' | '@'));
    if ok {
        Ok(())
    } else {
        Err(MandorError::new(
            ErrorKind::Usage,
            format!("model name {model:?} has characters Mandor does not pass to a CLI"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> TaskSpec {
        TaskSpec {
            schema: SPEC_SCHEMA.into(),
            task_id: "01TEST".into(),
            goal: "Explain the auth module".into(),
            kind: TaskKind::Explore,
            cli: CliId::Codex,
            model: None,
            effort: None,
            auth: AuthMode::ApiKey,
            cwd: ".".into(),
            scope: vec![],
            accept: None,
            apply: ApplyMode::Auto,
            timeouts: Timeouts::default(),
            prompt_version: "mandor.prompt/v0".into(),
            resume: None,
            budget_usd: None,
            context: vec![],
            role: None,
            agent: None,
            notes: vec![],
            rules: vec![],
            provider: None,
            images: vec![],
        }
    }

    #[test]
    fn a_provider_needs_an_api_key_a_fitting_cli_and_a_model() {
        let good = TaskSpec {
            model: Some("gpt-x".into()),
            provider: Some(Provider {
                id: "gw".into(),
                name: "Gateway".into(),
                api: crate::ProviderApi::OpenaiResponses,
                base_url: "https://a.example/v1".into(),
            }),
            ..spec()
        };
        assert!(good.validate().is_ok());
        assert_eq!(good.model_label().as_deref(), Some("gw/gpt-x"));
        let mut bad_url = good.clone();
        bad_url.provider.as_mut().expect("provider").base_url = "http://a.example".into();
        for bad in [
            TaskSpec {
                auth: AuthMode::Subscription,
                ..good.clone()
            },
            TaskSpec {
                cli: CliId::Claude,
                ..good.clone()
            },
            TaskSpec {
                model: None,
                ..good.clone()
            },
            bad_url,
        ] {
            assert_eq!(bad.validate().expect_err("refused").kind, ErrorKind::Usage);
        }
        assert!(
            !serde_json::to_string(&spec())
                .expect("json")
                .contains("provider")
        );
    }

    #[test]
    fn a_budget_must_be_finite_and_above_zero() {
        let with = |budget| TaskSpec {
            budget_usd: Some(budget),
            ..spec()
        };
        assert!(with(0.000_001).validate().is_ok());
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let e = with(bad).validate().expect_err("refused");
            assert_eq!(e.kind, ErrorKind::Usage);
            assert_eq!(e.message, "budget must be more than 0");
        }
    }

    #[test]
    fn accepts_a_plain_spec() {
        assert!(spec().validate().is_ok());
    }

    #[test]
    fn a_session_to_resume_is_a_plain_id() {
        let with = |id: &str| TaskSpec {
            resume: Some(id.into()),
            ..spec()
        };
        assert!(
            with("019a2b3c-4d5e-7f00-8a9b-0c1d2e3f4a5b")
                .validate()
                .is_ok()
        );
        for bad in ["", "-x", "a b", &"a".repeat(65)] {
            let e = with(bad).validate().expect_err("refused");
            assert_eq!(e.kind, ErrorKind::Usage, "{bad}");
        }
    }

    #[test]
    fn rejects_empty_and_huge_goals() {
        let mut s = spec();
        s.goal = "  \n".into();
        assert_eq!(s.validate().unwrap_err().kind, ErrorKind::Usage);
        s.goal = "x".repeat(MAX_GOAL_BYTES + 1);
        assert_eq!(s.validate().unwrap_err().kind, ErrorKind::Usage);
    }

    #[test]
    fn model_names_are_restricted() {
        for ok in [
            "sonnet",
            "gpt-5.1-codex",
            "claude-sonnet-4-5@2025",
            "openai/gpt-5",
        ] {
            assert!(validate_model(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "--dangerously-skip-permissions",
            "a b",
            "x;rm",
            "x\"y",
            "x&y",
        ] {
            assert!(validate_model(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn spec_round_trips_through_json() {
        let s = spec();
        let json = serde_json::to_string(&s).expect("serialize");
        assert!(json.contains("\"kind\":\"explore\""));
        assert!(json.contains("\"auth\":\"api_key\""));
        let back: TaskSpec = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, s);
    }

    #[test]
    fn scope_and_accept_rules() {
        let mut s = spec();
        s.scope = vec!["src".into()];
        assert_eq!(
            s.validate().unwrap_err().kind,
            ErrorKind::Usage,
            "read-only with scope"
        );
        s.kind = TaskKind::Edit;
        assert!(s.validate().is_ok());
        s.scope = vec!["../x".into()];
        assert!(s.validate().is_err());
        s.scope = vec![];
        s.accept = Some("cargo test\nrm -rf /".into());
        assert!(s.validate().is_err());
        s.accept = Some("cargo test -p auth".into());
        assert!(s.validate().is_ok());
    }

    #[test]
    fn old_specs_without_apply_still_load() {
        let mut v = serde_json::to_value(spec()).expect("json");
        v.as_object_mut().expect("object").remove("apply");
        let back: TaskSpec = serde_json::from_value(v).expect("parse");
        assert_eq!(back.apply, ApplyMode::Auto);
    }

    #[test]
    fn timeouts_follow_the_kind() {
        let minute = 60 * 1000;
        for kind in [TaskKind::Explore, TaskKind::Review, TaskKind::Research] {
            let t = Timeouts::for_kind(kind);
            assert_eq!(
                (t.total_ms, t.idle_ms, t.grace_ms),
                (15 * minute, 5 * minute, 10_000)
            );
        }
        for kind in [TaskKind::Edit, TaskKind::Test] {
            let t = Timeouts::for_kind(kind);
            assert_eq!(
                (t.total_ms, t.idle_ms, t.grace_ms),
                (60 * minute, 10 * minute, 10_000)
            );
        }
        assert_eq!(Timeouts::default(), Timeouts::for_kind(TaskKind::Explore));
    }

    #[test]
    fn read_only_kinds() {
        assert!(TaskKind::Explore.is_read_only());
        assert!(TaskKind::Review.is_read_only());
        assert!(TaskKind::Research.is_read_only());
        assert!(!TaskKind::Edit.is_read_only());
        assert!(!TaskKind::Test.is_read_only());
    }

    #[test]
    fn a_spec_without_an_effort_serializes_as_before() {
        let mut s = spec();
        let old = serde_json::to_string(&s).expect("json");
        assert!(!old.contains("effort"));
        let back: TaskSpec = serde_json::from_str(&old).expect("an old spec loads");
        assert_eq!(back.effort, None);
        s.effort = Some(Effort::Max);
        assert!(
            serde_json::to_string(&s)
                .expect("json")
                .contains(r#""effort":"max""#)
        );
    }
}
