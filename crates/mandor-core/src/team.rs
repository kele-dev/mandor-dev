//! A Tim (team): one main agent and up to three helper agents, each with a CLI, a login
//! mode, a model and (for helpers) a role. The desktop app keeps one Tim per project
//! folder.
//!
//! The ToS table is checked here, when the Tim is put together, so a refused combination
//! never reaches a running task. The checks only add to [`crate::policy`]; they never
//! loosen it, and the runner checks the policy again when a task starts.
//!
//! The messages are in the language of [`crate::lang`] because they are shown in the
//! app's window.

use serde::{Deserialize, Serialize};

use crate::policy::{self, DenyReason, PolicyCtx};
use crate::provider::Provider;
pub use crate::role::Role;
use crate::role::{CustomRole, RoleBrief, confines};
use crate::spec::{AuthMode, CliId, Effort, TaskKind, validate_model};
use crate::tr;

pub const TEAM_SCHEMA: &str = "mandor.team/v0";

/// A Tim has at most this many helper agents (agen 2, 3 and 4).
pub const MAX_HELPERS: usize = 3;

/// One agent: which CLI, how it logs in, and which model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSpec {
    pub cli: CliId,
    pub auth: AuthMode,
    /// Passed to the CLI; `None` uses the CLI's own default.
    #[serde(default)]
    pub model: Option<String>,
    /// `None` is the CLI's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
    /// Id of a provider the user added; `None` is the CLI's official one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

/// A helper agent (agen 2, 3 or 4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Helper {
    pub role: Role,
    /// Set when `role` is [`Role::Custom`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<CustomRole>,
    /// Gets its tasks in an interactive terminal of its CLI instead of a background run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_terminal: bool,
    #[serde(flatten)]
    pub agent: AgentSpec,
}

impl Helper {
    /// The written role, when this helper has one.
    fn own_role(&self) -> Option<&CustomRole> {
        self.custom.as_ref().filter(|_| self.role == Role::Custom)
    }

    /// The name of the role shown in the window.
    pub fn label(&self) -> String {
        match self.own_role().map(|c| c.name.trim()) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => self.role.label().to_string(),
        }
    }

    /// The stored name of the agent, before [`helper_mentions`] numbers it.
    pub fn mention(&self) -> String {
        match self.own_role().map(CustomRole::mention) {
            Some(mention) if !mention.is_empty() => mention,
            _ => self.role.mention().to_string(),
        }
    }

    pub fn task_kind(&self) -> TaskKind {
        match self.own_role() {
            Some(c) if c.writes => TaskKind::Edit,
            _ => self.role.task_kind(),
        }
    }

    pub fn writes(&self) -> bool {
        !self.task_kind().is_read_only()
    }

    /// See [`Role::runs_on`].
    pub fn runs_on(&self, cli: CliId) -> bool {
        !self.writes() || confines(cli)
    }

    /// What the worker is told about the role: the English name and steps, or the user's.
    pub fn brief(&self) -> RoleBrief {
        match self.own_role() {
            Some(c) => RoleBrief {
                name: c.name.trim().to_string(),
                steps: c.steps(),
            },
            None => RoleBrief {
                name: self.role.english_name().to_string(),
                steps: self.role.steps().iter().map(|s| s.0.to_string()).collect(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub schema: String,
    /// Stable id, used by project folders to remember their Tim.
    pub id: String,
    pub name: String,
    pub main: AgentSpec,
    #[serde(default)]
    pub helpers: Vec<Helper>,
}

/// Which agent of a Tim an issue is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "index", rename_all = "snake_case")]
pub enum Slot {
    Team,
    Main,
    /// Index into [`Team::helpers`].
    Helper(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The Tim cannot be saved like this.
    Error,
    /// Allowed, with a condition the user should know about.
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamIssue {
    pub slot: Slot,
    pub severity: Severity,
    pub message: String,
    /// What Mandor suggests instead, for errors.
    pub suggestion: Option<String>,
}

impl TeamIssue {
    fn error(slot: Slot, message: impl Into<String>, suggestion: impl Into<String>) -> Self {
        Self {
            slot,
            severity: Severity::Error,
            message: message.into(),
            suggestion: Some(suggestion.into()),
        }
    }

    fn note(slot: Slot, message: impl Into<String>) -> Self {
        Self {
            slot,
            severity: Severity::Note,
            message: message.into(),
            suggestion: None,
        }
    }
}

/// True when no issue is an error.
pub fn is_valid(issues: &[TeamIssue]) -> bool {
    issues.iter().all(|i| i.severity != Severity::Error)
}

/// Checks a Tim against the ToS table and the limits of this version. `providers` are the
/// ones the user added.
pub fn check_team(team: &Team, providers: &[Provider], ctx: PolicyCtx) -> Vec<TeamIssue> {
    let mut issues = Vec::new();

    if team.name.trim().is_empty() {
        issues.push(TeamIssue::error(
            Slot::Team,
            tr("The team has no name", "Tim belum punya nama"),
            tr(
                "Give it a name, for example the project's name",
                "Beri nama, misalnya nama proyeknya",
            ),
        ));
    }
    if team.helpers.is_empty() {
        issues.push(TeamIssue::error(
            Slot::Team,
            tr(
                "The team has only its main agent",
                "Tim baru punya agen utama",
            ),
            tr(
                "Add at least one helper, for example a Reviewer or a Coder",
                "Tambah minimal satu agen lagi, misalnya Reviewer atau Penulis kode",
            ),
        ));
    }
    if team.helpers.len() > MAX_HELPERS {
        issues.push(TeamIssue::error(
            Slot::Team,
            tr!(
                "The team has {} helpers",
                "Tim punya {} agen selain agen utama",
                team.helpers.len()
            ),
            tr!(
                "Use at most {MAX_HELPERS} helpers (agents 2, 3 and 4)",
                "Maksimal {MAX_HELPERS} (agen 2, 3 dan 4)"
            ),
        ));
    }

    check_main(&team.main, ctx, &mut issues);
    let main_is_claude_sub =
        team.main.cli == CliId::Claude && team.main.auth == AuthMode::Subscription;
    for (i, helper) in team.helpers.iter().enumerate() {
        check_helper(i, helper, providers, main_is_claude_sub, ctx, &mut issues);
    }

    issues
}

/// A program with a login that can fill one place of a new team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub cli: CliId,
    pub auth: AuthMode,
    pub in_terminal: bool,
}

/// What a new team can be made of without filling in anything else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choices {
    pub main: Vec<Choice>,
    pub writer: Vec<Choice>,
    pub checker: Vec<Choice>,
}

/// Every combination goes through [`check_team`], so a refused login is never offered.
pub fn choices(ctx: PolicyCtx) -> Choices {
    let agent = |c: Choice| AgentSpec {
        cli: c.cli,
        auth: c.auth,
        model: None,
        effort: None,
        provider: None,
    };
    let all: Vec<Choice> = CliId::ALL
        .into_iter()
        .flat_map(|cli| {
            [AuthMode::ApiKey, AuthMode::Subscription]
                .into_iter()
                .flat_map(move |auth| {
                    [false, true].map(|in_terminal| Choice {
                        cli,
                        auth,
                        in_terminal,
                    })
                })
        })
        .collect();
    let passes = |slot: Slot, main: AgentSpec, helper: Helper| {
        let team = Team {
            schema: TEAM_SCHEMA.into(),
            id: String::new(),
            name: "-".into(),
            main,
            helpers: vec![helper],
        };
        !check_team(&team, &[], ctx)
            .iter()
            .any(|i| i.slot == slot && i.severity == Severity::Error)
    };
    let any = Choice {
        cli: CliId::Codex,
        auth: AuthMode::ApiKey,
        in_terminal: false,
    };
    let helper = |role, c: Choice| Helper {
        role,
        custom: None,
        in_terminal: c.in_terminal,
        agent: agent(c),
    };
    let of = |role| {
        all.iter()
            .copied()
            .filter(|c| passes(Slot::Helper(0), agent(any), helper(role, *c)))
            .collect()
    };
    Choices {
        main: all
            .iter()
            .copied()
            .filter(|c| {
                !c.in_terminal && passes(Slot::Main, agent(*c), helper(Role::Reviewer, any))
            })
            .collect(),
        writer: of(Role::Coder),
        checker: of(Role::Reviewer),
    }
}

fn check_main(main: &AgentSpec, ctx: PolicyCtx, issues: &mut Vec<TeamIssue>) {
    let slot = Slot::Main;
    // The terminal session could fall back to the claude.ai login, which would then go to
    // the custom address.
    if main.provider.is_some() {
        issues.push(TeamIssue::error(
            slot,
            tr(
                "The main agent cannot use a custom provider",
                "Agen utama belum bisa memakai penyedia sendiri",
            ),
            tr(
                "Choose the official login for the main agent; helpers can use your provider",
                "Pilih login resmi untuk agen utama; agen lain bisa memakai penyediamu",
            ),
        ));
    }
    if !matches!(main.cli, CliId::Claude | CliId::Codex) {
        issues.push(TeamIssue::error(
            slot,
            tr!(
                "{} cannot be the main agent yet",
                "{} belum bisa menjadi agen utama",
                main.cli.display_name()
            ),
            tr(
                "Choose Claude Code or Codex as the main agent; other CLIs can be helpers",
                "Pilih Claude Code atau Codex sebagai agen utama; program lain bisa jadi agen berikutnya",
            ),
        ));
        return;
    }
    check_model(slot, main, issues);

    match (main.cli, main.auth) {
        // Path 1: the user's own interactive Claude Code session. Mandor never types into
        // it and never runs claude -p with the subscription, so the worker policy (which
        // denies a Claude subscription worker) does not apply to this slot.
        (CliId::Claude, AuthMode::Subscription) => {
            if let Err(reason) = subscription_freshness(ctx) {
                issues.push(deny_issue(slot, main.cli, reason));
                return;
            }
            issues.push(TeamIssue::note(
                slot,
                tr(
                    "You type in the real Claude Code yourself, in the Terminal tab. Mandor never \
                     types into that session, so Mandor's message box cannot be used for this \
                     agent",
                    "Kamu mengetik sendiri di Claude Code asli, di tab Terminal. Mandor tidak \
                     pernah mengetik ke sesi itu, jadi kotak perintah Mandor tidak bisa dipakai \
                     untuk agen ini",
                ),
            ));
        }
        (cli, auth) => match policy::decide(cli, auth, ctx) {
            Err(reason) => issues.push(deny_issue(slot, cli, reason)),
            Ok(_) if auth == AuthMode::Subscription => issues.push(TeamIssue::note(
                slot,
                tr(
                    "Opt-in, for personal use. Uses the CLI's own login, which Mandor never reads",
                    "Opt-in, untuk pemakaian pribadi. Memakai login CLI itu sendiri, yang tidak \
                     pernah dibaca Mandor",
                ),
            )),
            Ok(_) => {}
        },
    }
}

fn check_helper(
    index: usize,
    helper: &Helper,
    providers: &[Provider],
    main_is_claude_sub: bool,
    ctx: PolicyCtx,
    issues: &mut Vec<TeamIssue>,
) {
    let slot = Slot::Helper(index);
    let agent = &helper.agent;

    if !helper.role.available() {
        issues.push(TeamIssue::error(
            slot,
            tr!(
                "The {} role works from {} (safe writes)",
                "Peran {} bisa dipakai mulai {} (Tulis aman)",
                helper.label(),
                helper.role.since()
            ),
            tr(
                "Choose Researcher or Reviewer for now",
                "Pilih Peneliti atau Reviewer untuk sekarang",
            ),
        ));
    } else if !helper.runs_on(agent.cli) {
        issues.push(TeamIssue::error(
            slot,
            tr!(
                "{1} cannot run the {0} role yet",
                "Peran {0} belum bisa dijalankan {1}",
                helper.label(),
                agent.cli.display_name()
            ),
            tr(
                "Choose Claude Code or Codex for a role that changes files",
                "Pilih Claude Code atau Codex untuk peran yang mengubah file",
            ),
        ));
    }
    if helper.role == Role::Custom {
        let problem = match &helper.custom {
            Some(custom) => custom.problem(),
            None => Some((
                tr!(
                    "The custom role has no name or procedure",
                    "Peran kustom belum punya nama dan prosedur"
                ),
                tr!(
                    "Write them, or choose another role",
                    "Isi keduanya, atau pilih peran lain"
                ),
            )),
        };
        if let Some((message, suggestion)) = problem {
            issues.push(TeamIssue::error(slot, message, suggestion));
        }
    }
    if agent.cli == CliId::Opencode && agent.effort.is_some() {
        issues.push(TeamIssue::error(
            slot,
            tr(
                "OpenCode names its efforts per model, so Mandor cannot set one",
                "OpenCode menamai tingkat berpikir per model, jadi Mandor tidak bisa mengaturnya",
            ),
            tr("Use the default effort", "Pakai tingkat bawaan"),
        ));
    }
    // The interactive screen of Codex with a key may use the saved login instead, and Claude
    // Code does not report the end of a turn to Mandor. Only omp takes a custom provider.
    if helper.in_terminal
        && (agent.cli.terminal_auth() != Some(agent.auth)
            || (agent.provider.is_some() && agent.cli != CliId::Omp))
    {
        issues.push(TeamIssue::error(
            slot,
            tr(
                "Only Codex and Antigravity with their subscription login, or OpenCode and omp with an API key, can work in a terminal",
                "Hanya Codex dan Antigravity dengan login langganan, atau OpenCode dan omp dengan API key, yang bisa bekerja di terminal",
            ),
            tr(
                "Turn off \"Works in a terminal\", or choose Codex or Antigravity with the subscription, or OpenCode or omp with an API key",
                "Matikan \"Bekerja di terminal\", atau pilih Codex atau Antigravity dengan langganan, atau OpenCode atau omp dengan API key",
            ),
        ));
    }
    if let Some(id) = &agent.provider {
        check_provider(slot, agent, id, providers, issues);
        if agent.auth != AuthMode::ApiKey {
            return;
        }
    } else {
        check_model(slot, agent, issues);
    }

    if agent.cli == CliId::Claude && agent.auth == AuthMode::Subscription {
        let suggestion = if main_is_claude_sub {
            tr(
                "Use an API key. Your main agent is Claude Code on your subscription, so this \
                 role can also run as a built-in Claude Code subagent in your own session",
                "Pakai API key. Karena agen utamanya Claude Code langganan, peran ini juga bisa \
                 dijalankan sebagai subagen bawaan Claude Code di sesimu sendiri",
            )
        } else {
            tr("Use an API key", "Pakai API key")
        };
        issues.push(TeamIssue::error(
            slot,
            tr(
                "Mandor must not run a Claude subscription as a helper",
                "Claude langganan hanya boleh jadi agen utama yang kamu ketik sendiri",
            ),
            suggestion,
        ));
        return;
    }

    match policy::decide(agent.cli, agent.auth, ctx) {
        Err(reason) => issues.push(deny_issue(slot, agent.cli, reason)),
        Ok(decision) if agent.auth == AuthMode::Subscription => {
            issues.push(TeamIssue::note(
                slot,
                tr!(
                    "Opt-in, for personal use on your computer, at most {} at a time. Uses the \
                     CLI's own login, which Mandor never reads",
                    "Opt-in, untuk pemakaian pribadi di komputermu, maksimal {} tugas sekaligus. \
                     Memakai login CLI itu sendiri, yang tidak pernah dibaca Mandor",
                    decision.max_concurrent.unwrap_or(1)
                ),
            ));
        }
        Ok(_) => {}
    }
}

/// A helper that uses a provider the user added.
fn check_provider(
    slot: Slot,
    agent: &AgentSpec,
    id: &str,
    providers: &[Provider],
    issues: &mut Vec<TeamIssue>,
) {
    let provider = providers.iter().find(|p| p.id == id);
    match provider {
        None => issues.push(TeamIssue::error(
            slot,
            tr!(
                "The provider {id} no longer exists",
                "Penyedia {id} sudah tidak ada"
            ),
            tr(
                "Choose another login, or add it again in Settings",
                "Pilih login lain, atau tambahkan lagi di Pengaturan",
            ),
        )),
        Some(p) if !p.api.runs_on(agent.cli) => {
            let names: Vec<&str> = CliId::ALL
                .into_iter()
                .filter(|c| p.api.runs_on(*c))
                .map(CliId::display_name)
                .collect();
            issues.push(TeamIssue::error(
                slot,
                tr!(
                    "{} cannot use the API format of the provider {}",
                    "{} tidak bisa memakai format API penyedia {}",
                    agent.cli.display_name(),
                    p.name
                ),
                tr!(
                    "Choose {} for this provider",
                    "Pilih {} untuk penyedia ini",
                    names.join(tr(" or ", " atau "))
                ),
            ));
        }
        Some(_) => {}
    }
    if agent.auth != AuthMode::ApiKey {
        issues.push(TeamIssue::error(
            slot,
            tr(
                "A custom provider only works with an API key",
                "Penyedia sendiri hanya bisa dipakai dengan API key",
            ),
            tr("Use an API key", "Pakai API key"),
        ));
    }
    // No `provider/` prefix here, also for omp: the provider is already chosen.
    match agent.model.as_deref().map(str::trim) {
        Some(m) if !m.is_empty() => check_model_name(slot, m, issues),
        _ => issues.push(TeamIssue::error(
            slot,
            tr(
                "A custom provider needs a model",
                "Penyedia sendiri butuh nama model",
            ),
            tr(
                "Write the model's name at this provider",
                "Tulis nama model di penyedia ini",
            ),
        )),
    }
    if agent.cli == CliId::Claude {
        issues.push(TeamIssue::note(
            slot,
            tr(
                "Anthropic does not support Claude Code with models of other companies; they may \
                 work poorly",
                "Anthropic tidak mendukung Claude Code dengan model perusahaan lain; hasilnya \
                 bisa kurang baik",
            ),
        ));
    }
    // The provider writes the tool calls, and these CLIs read outside the folder.
    if matches!(agent.cli, CliId::Codex | CliId::Omp) {
        issues.push(TeamIssue::note(
            slot,
            tr(
                "Use only a provider you trust: this helper can read any file your account can \
                 read, and what it reads goes to the provider",
                "Pakai hanya provider yang kamu percaya: agen ini bisa membaca semua file yang \
                 bisa dibaca akunmu, dan yang dibacanya dikirim ke provider",
            ),
        ));
    }
    if cfg!(windows) && agent.cli == CliId::Codex {
        issues.push(TeamIssue::note(
            slot,
            tr(
                "On Windows, Codex's sandbox does not protect folders that Everyone may write to, \
                 as on some second drives: there it can change files outside its task",
                "Di Windows, sandbox Codex tidak melindungi folder yang boleh ditulis Everyone, \
                 misalnya di sebagian drive kedua: di sana Codex bisa mengubah file di luar tugasnya",
            ),
        ));
    }
}

/// True when the name can be passed to a CLI; says why when it cannot.
fn check_model_name(slot: Slot, model: &str, issues: &mut Vec<TeamIssue>) {
    if let Err(e) = validate_model(model) {
        issues.push(TeamIssue::error(
            slot,
            tr!(
                "Invalid model name: {}",
                "Nama model tidak valid: {}",
                e.message
            ),
            tr(
                "Write only the model name, without spaces or quotes",
                "Tulis nama model saja, tanpa spasi atau tanda kutip",
            ),
        ));
    }
}

fn check_model(slot: Slot, agent: &AgentSpec, issues: &mut Vec<TeamIssue>) {
    match agent.model.as_deref().map(str::trim) {
        Some(m) if !m.is_empty() => {
            if validate_model(m).is_err() {
                check_model_name(slot, m, issues);
            } else if matches!(agent.cli, CliId::Opencode | CliId::Omp) && !m.contains('/') {
                issues.push(provider_model_issue(slot, agent.cli));
            }
        }
        _ => {
            if matches!(agent.cli, CliId::Opencode | CliId::Omp) {
                issues.push(provider_model_issue(slot, agent.cli));
            }
        }
    }
}

fn provider_model_issue(slot: Slot, cli: CliId) -> TeamIssue {
    TeamIssue::error(
        slot,
        tr!(
            "{} needs a model written as provider/model",
            "{} butuh model dalam bentuk provider/model",
            cli.display_name()
        ),
        tr(
            "For example anthropic/claude-sonnet or openai/gpt, so Mandor knows which API key to use",
            "Misalnya anthropic/claude-sonnet atau openai/gpt, supaya Mandor tahu API key mana yang dipakai",
        ),
    )
}

/// The age and CI rules of the table, for the main Claude subscription slot.
fn subscription_freshness(ctx: PolicyCtx) -> Result<(), DenyReason> {
    // Codex is opt-in, so deciding for it applies only the age and CI rules.
    match policy::decide(CliId::Codex, AuthMode::Subscription, ctx) {
        Err(r @ (DenyReason::TableTooOld { .. } | DenyReason::InCi)) => Err(r),
        _ => Ok(()),
    }
}

fn deny_issue(slot: Slot, cli: CliId, reason: DenyReason) -> TeamIssue {
    let name = cli.display_name();
    match reason {
        DenyReason::NoApiKeyLogin => TeamIssue::error(
            slot,
            tr!(
                "{name} has no API key login",
                "{name} tidak punya login API key"
            ),
            tr!(
                "{name} only uses its own login. Choose subscription mode (opt-in), or another CLI",
                "{name} hanya memakai login bawaannya. Pilih mode langganan (opt-in), atau pilih CLI lain"
            ),
        ),
        DenyReason::SubscriptionDenied => TeamIssue::error(
            slot,
            tr!(
                "Mandor must not run {name} on a subscription",
                "{name} dengan langganan tidak boleh dijalankan Mandor"
            ),
            tr("Use an API key", "Pakai API key"),
        ),
        DenyReason::TableTooOld { age_days } => TeamIssue::error(
            slot,
            tr!(
                "The ToS table was last checked {age_days} days ago, more than {} days, so subscription mode is off",
                "Tabel ToS terakhir dicek {age_days} hari lalu, lebih dari {} hari, jadi mode langganan mati",
                policy::POLICY_MAX_AGE_DAYS
            ),
            "Update Mandor",
        ),
        DenyReason::InCi => TeamIssue::error(
            slot,
            tr(
                "Subscription mode is off because the CI variable is set",
                "Mode langganan mati karena variabel CI menyala",
            ),
            tr(
                "Use an API key, or run Mandor outside CI",
                "Pakai API key, atau jalankan Mandor di luar CI",
            ),
        ),
    }
}

/// A ready-made Tim.
#[derive(Debug, Clone, Serialize)]
pub struct Template {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub team: Team,
}

fn agent(cli: CliId, auth: AuthMode) -> AgentSpec {
    AgentSpec {
        cli,
        auth,
        model: None,
        effort: None,
        provider: None,
    }
}

fn helper(role: Role, cli: CliId, auth: AuthMode) -> Helper {
    Helper {
        role,
        custom: None,
        in_terminal: false,
        agent: agent(cli, auth),
    }
}

fn team(name: &str, main: AgentSpec, helpers: Vec<Helper>) -> Team {
    Team {
        schema: TEAM_SCHEMA.into(),
        id: String::new(),
        name: name.into(),
        main,
        helpers,
    }
}

/// Templates for the Tim editor.
pub fn templates() -> Vec<Template> {
    use AuthMode::{ApiKey, Subscription};
    use CliId::{Claude, Codex};
    vec![
        Template {
            id: "three-terminals",
            name: tr(
                "Three terminals: Claude main + Codex coder + Codex reviewer",
                "Tiga terminal: Claude utama + Codex penulis kode + Codex reviewer",
            ),
            description: tr(
                "Every agent uses your own subscription; the helpers work in terminals you can watch and type in",
                "Semua agen memakai langgananmu sendiri; agen lainnya bekerja di terminal yang bisa kamu lihat dan ketik",
            ),
            team: team(
                tr("Three terminals", "Tiga terminal"),
                agent(Claude, Subscription),
                vec![
                    Helper {
                        in_terminal: true,
                        ..helper(Role::Coder, Codex, Subscription)
                    },
                    Helper {
                        in_terminal: true,
                        ..helper(Role::Reviewer, Codex, Subscription)
                    },
                ],
            ),
        },
        Template {
            id: "claude-codex",
            name: tr(
                "Claude main + Codex reviewer",
                "Claude utama + Codex reviewer",
            ),
            description: tr(
                "You use Claude Code on your own subscription; Codex (API key) reviews",
                "Kamu memakai Claude Code dengan langgananmu sendiri; Codex (API key) mereview",
            ),
            team: team(
                "Claude + Codex",
                agent(Claude, Subscription),
                vec![helper(Role::Reviewer, Codex, ApiKey)],
            ),
        },
        Template {
            id: "claude-codex-claude",
            name: tr(
                "Claude main + Codex reviewer + Claude researcher",
                "Claude utama + Codex reviewer + Claude peneliti",
            ),
            description: tr(
                "Codex (API key) reviews, Claude Code (API key) searches code and documents",
                "Codex (API key) mereview, Claude Code (API key) menelusuri kode dan dokumen",
            ),
            team: team(
                tr("Claude + Codex + researcher", "Claude + Codex + peneliti"),
                agent(Claude, Subscription),
                vec![
                    helper(Role::Reviewer, Codex, ApiKey),
                    helper(Role::Researcher, Claude, ApiKey),
                ],
            ),
        },
        Template {
            id: "codex-claude",
            name: tr(
                "Codex main + Claude reviewer",
                "Codex utama + Claude reviewer",
            ),
            description: tr(
                "You use Codex on your ChatGPT subscription; Claude Code (API key) reviews",
                "Kamu memakai Codex dengan langganan ChatGPT; Claude Code (API key) mereview",
            ),
            team: team(
                "Codex + Claude",
                agent(Codex, Subscription),
                vec![helper(Role::Reviewer, Claude, ApiKey)],
            ),
        },
        Template {
            id: "claude-coder-tester",
            name: tr(
                "Claude main + Codex coder + Claude tester",
                "Claude utama + Codex penulis kode + Claude penguji",
            ),
            description: tr(
                "Codex (API key) changes code in a separate copy, Claude Code (API key) runs the tests, another Codex reviews",
                "Codex (API key) mengubah kode di salinan terpisah, Claude Code (API key) menjalankan tes, Codex lain mereview",
            ),
            team: team(
                tr("Coder + tester", "Penulis + penguji"),
                agent(Claude, Subscription),
                vec![
                    helper(Role::Coder, Codex, ApiKey),
                    helper(Role::Tester, Claude, ApiKey),
                    helper(Role::Reviewer, Codex, ApiKey),
                ],
            ),
        },
        Template {
            id: "api-only",
            name: tr("API keys only", "Semua API key"),
            description: tr(
                "Every agent is billed per use through an API key",
                "Semua agen dibayar per pemakaian lewat API key",
            ),
            team: team(
                "API key",
                agent(Claude, ApiKey),
                vec![
                    helper(Role::Reviewer, Codex, ApiKey),
                    helper(Role::Researcher, Claude, ApiKey),
                ],
            ),
        },
        Template {
            id: "feature",
            name: tr(
                "New feature: planner + coder + reviewer",
                "Fitur baru: perencana + penulis kode + reviewer",
            ),
            description: tr(
                "Claude Code (API key) plans, Codex (API key) writes the code, Claude Code reviews it",
                "Claude Code (API key) merencanakan, Codex (API key) menulis kodenya, Claude Code mereview",
            ),
            team: team(
                tr(
                    "Planner + coder + reviewer",
                    "Perencana + penulis + reviewer",
                ),
                agent(Claude, Subscription),
                vec![
                    helper(Role::Planner, Claude, ApiKey),
                    helper(Role::Coder, Codex, ApiKey),
                    helper(Role::Reviewer, Claude, ApiKey),
                ],
            ),
        },
        Template {
            id: "bugfix",
            name: tr(
                "Bug fix: debugger + tester + reviewer",
                "Perbaikan bug: debugger + penguji + reviewer",
            ),
            description: tr(
                "Codex (API key) finds and fixes the cause, Claude Code (API key) tests and reviews",
                "Codex (API key) mencari dan memperbaiki penyebabnya, Claude Code (API key) menguji dan mereview",
            ),
            team: team(
                tr(
                    "Debugger + tester + reviewer",
                    "Debugger + penguji + reviewer",
                ),
                agent(Claude, Subscription),
                vec![
                    helper(Role::Debugger, Codex, ApiKey),
                    helper(Role::Tester, Claude, ApiKey),
                    helper(Role::Reviewer, Claude, ApiKey),
                ],
            ),
        },
        Template {
            id: "release",
            name: tr(
                "Before a release: security auditor + tester + reviewer",
                "Sebelum rilis: auditor keamanan + penguji + reviewer",
            ),
            description: tr(
                "Codex (API key) audits security and reviews, Claude Code (API key) runs the tests",
                "Codex (API key) mengaudit keamanan dan mereview, Claude Code (API key) menjalankan tes",
            ),
            team: team(
                tr("Release check", "Cek rilis"),
                agent(Claude, Subscription),
                vec![
                    helper(Role::Security, Codex, ApiKey),
                    helper(Role::Tester, Claude, ApiKey),
                    helper(Role::Reviewer, Codex, ApiKey),
                ],
            ),
        },
    ]
}

/// What `@name` in the prompt box points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Main,
    Helper(usize),
}

/// The `@` names of a Tim's helpers: the role (`reviewer`), with a number when two
/// helpers share a name (`reviewer`, `reviewer2`).
pub fn helper_mentions(team: &Team) -> Vec<String> {
    let names: Vec<String> = team.helpers.iter().map(Helper::mention).collect();
    names
        .iter()
        .enumerate()
        .map(
            |(i, name)| match names[..i].iter().filter(|o| *o == name).count() {
                0 => name.clone(),
                before => format!("{name}{}", before + 1),
            },
        )
        .collect()
}

/// Stored agent names and their English forms. The stored ones are the Indonesian names,
/// so that old tasks, picks and Tim files keep working.
pub(crate) const AGENT_NAMES: [(&str, &str); 9] = [
    ("perencana", "planner"),
    ("peneliti", "researcher"),
    ("desainer", "designer"),
    ("debugger", "debugger"),
    ("auditor", "auditor"),
    ("reviewer", "reviewer"),
    ("penguji", "tester"),
    ("penulis", "coder"),
    ("utama", "main"),
];

/// `coder2` as `("coder", "2")`.
fn split_number(name: &str) -> (&str, &str) {
    name.split_at(name.trim_end_matches(|c: char| c.is_ascii_digit()).len())
}

/// The name shown for a stored agent name (`penulis2` is `coder2` in English). Any other
/// name, such as a CLI id, is shown as it is.
pub fn mention_label(stored: &str) -> String {
    let (base, number) = split_number(stored);
    match AGENT_NAMES.iter().find(|(id, _)| *id == base) {
        Some((id, en)) => format!("{}{number}", tr(en, id)),
        None => stored.to_string(),
    }
}

/// The stored form of a name typed in either language.
fn stored_name(name: &str) -> String {
    let (base, number) = split_number(name);
    match AGENT_NAMES.iter().find(|(_, en)| *en == base) {
        Some((id, _)) => format!("{id}{number}"),
        None => name.to_string(),
    }
}

/// Resolves `@name`: a helper's mention or the main agent, in English or Indonesian, or
/// a CLI id (`codex`, `claude`) when exactly one helper uses that CLI. Case does not
/// matter.
pub fn resolve_mention(team: &Team, name: &str) -> Option<Target> {
    let name = stored_name(&name.trim().trim_start_matches('@').to_ascii_lowercase());
    if name == "utama" {
        return Some(Target::Main);
    }
    let mentions = helper_mentions(team);
    if let Some(i) = mentions.iter().position(|m| *m == name) {
        return Some(Target::Helper(i));
    }
    let by_cli: Vec<usize> = team
        .helpers
        .iter()
        .enumerate()
        .filter(|(_, h)| h.agent.cli.as_str() == name)
        .map(|(i, _)| i)
        .collect();
    match by_cli.as_slice() {
        [only] => Some(Target::Helper(*only)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::Ymd;
    use crate::policy::POLICY_CHECKED_ON;

    fn ctx() -> PolicyCtx {
        PolicyCtx {
            today: POLICY_CHECKED_ON,
            in_ci: false,
        }
    }

    fn errors(team: &Team) -> Vec<(Slot, String)> {
        check_team(team, &[], ctx())
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .map(|i| (i.slot, i.message))
            .collect()
    }

    #[test]
    fn every_template_is_valid() {
        for t in templates() {
            let issues = check_team(&t.team, &[], ctx());
            assert!(is_valid(&issues), "{}: {issues:?}", t.id);
            assert!(
                t.team.helpers.iter().all(|h| h.role.available()),
                "{}",
                t.id
            );
        }
    }

    #[test]
    fn a_new_team_offers_only_what_the_rules_allow() {
        let c = choices(ctx());
        let has = |list: &[Choice], cli, auth| list.iter().any(|x| x.cli == cli && x.auth == auth);
        assert!(has(&c.main, CliId::Claude, AuthMode::Subscription));
        assert!(c.main.iter().all(|x| !x.in_terminal));
        for list in [&c.writer, &c.checker] {
            assert!(!has(list, CliId::Claude, AuthMode::Subscription));
            assert!(has(list, CliId::Claude, AuthMode::ApiKey));
        }
        // Agy cannot be kept out of files it must not change, so it never writes.
        assert!(has(&c.checker, CliId::Agy, AuthMode::Subscription));
        assert!(c.writer.iter().all(|x| confines(x.cli)));
        // Subscriptions are off in CI, everywhere.
        let ci = choices(PolicyCtx {
            in_ci: true,
            ..ctx()
        });
        assert!(
            [ci.main, ci.writer, ci.checker]
                .iter()
                .flatten()
                .all(|x| x.auth == AuthMode::ApiKey)
        );
    }

    fn gateway() -> Provider {
        Provider {
            id: "gw".into(),
            name: "Gateway".into(),
            api: crate::ProviderApi::Anthropic,
            base_url: "https://a.example".into(),
        }
    }

    fn with_provider(cli: CliId, auth: AuthMode, id: &str, model: Option<&str>) -> Team {
        let mut h = helper(Role::Reviewer, cli, auth);
        h.agent.provider = Some(id.into());
        h.agent.model = model.map(str::to_string);
        team("x", agent(CliId::Codex, AuthMode::ApiKey), vec![h])
    }

    #[test]
    fn a_codex_helper_with_a_provider_notes_the_sandbox_on_windows() {
        let providers = [Provider {
            id: "gw".into(),
            name: "Gateway".into(),
            api: crate::ProviderApi::OpenaiResponses,
            base_url: "https://a.example".into(),
        }];
        let issues = check_team(
            &with_provider(CliId::Codex, AuthMode::ApiKey, "gw", Some("m1")),
            &providers,
            ctx(),
        );
        assert!(is_valid(&issues), "{issues:?}");
        let notes = issues
            .iter()
            .filter(|i| i.severity == Severity::Note)
            .count();
        assert_eq!(notes, 1 + usize::from(cfg!(windows)), "{issues:?}");
        let trust = |issues: &[TeamIssue]| {
            issues
                .iter()
                .any(|i| i.message.starts_with("Use only a provider you trust"))
        };
        assert!(trust(&issues), "{issues:?}");
        let omp = with_provider(CliId::Omp, AuthMode::ApiKey, "gw", Some("m1"));
        assert!(trust(&check_team(&omp, &providers, ctx())));
        let claude = with_provider(CliId::Claude, AuthMode::ApiKey, "gw", Some("m1"));
        assert!(!trust(&check_team(&claude, &[gateway()], ctx())));
    }

    #[test]
    fn a_helper_with_a_provider() {
        let providers = [gateway()];
        let check = |t: &Team| check_team(t, &providers, ctx());
        for (cli, model) in [(CliId::Claude, "m1"), (CliId::Omp, "m1")] {
            let issues = check(&with_provider(cli, AuthMode::ApiKey, "gw", Some(model)));
            assert!(is_valid(&issues), "{cli}: {issues:?}");
            assert_eq!(
                issues
                    .iter()
                    .any(|i| i.message.contains("does not support")),
                cli == CliId::Claude
            );
        }
        let errors = |t: Team| -> Vec<String> {
            check(&t)
                .into_iter()
                .filter(|i| i.severity == Severity::Error)
                .map(|i| format!("{} | {}", i.message, i.suggestion.unwrap_or_default()))
                .collect()
        };
        for (team, want) in [
            (
                with_provider(CliId::Claude, AuthMode::ApiKey, "gone", Some("m")),
                "gone no longer exists",
            ),
            (
                with_provider(CliId::Codex, AuthMode::ApiKey, "gw", Some("m")),
                "Choose Claude Code or omp",
            ),
            (
                with_provider(CliId::Claude, AuthMode::Subscription, "gw", Some("m")),
                "only works with an API key",
            ),
            (
                with_provider(CliId::Claude, AuthMode::ApiKey, "gw", None),
                "needs a model",
            ),
            (
                with_provider(CliId::Claude, AuthMode::ApiKey, "gw", Some("a b")),
                "Invalid model name",
            ),
        ] {
            let found = errors(team);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains(want), "{found:?}");
        }
        let mut main = with_provider(CliId::Claude, AuthMode::ApiKey, "gw", Some("m"));
        main.main.provider = Some("gw".into());
        let found = errors(main);
        assert!(found[0].contains("main agent cannot use"), "{found:?}");
    }

    #[test]
    fn a_team_without_a_provider_field_loads_and_saves_as_before() {
        let a: AgentSpec =
            serde_json::from_str(r#"{"cli":"codex","auth":"api_key"}"#).expect("an old team loads");
        assert_eq!(a.provider, None);
        assert!(
            !serde_json::to_string(&a)
                .expect("json")
                .contains("provider")
        );
    }

    #[test]
    fn claude_subscription_main_is_allowed_with_a_note() {
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::Subscription),
            vec![helper(Role::Reviewer, CliId::Codex, AuthMode::ApiKey)],
        );
        let issues = check_team(&t, &[], ctx());
        assert!(is_valid(&issues));
        assert!(
            issues
                .iter()
                .any(|i| i.slot == Slot::Main && i.message.contains("in the Terminal tab"))
        );
    }

    #[test]
    fn claude_subscription_helper_is_refused() {
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::Subscription),
            vec![helper(
                Role::Reviewer,
                CliId::Claude,
                AuthMode::Subscription,
            )],
        );
        let issues = check_team(&t, &[], ctx());
        let e = issues
            .iter()
            .find(|i| i.slot == Slot::Helper(0) && i.severity == Severity::Error)
            .expect("refused");
        assert!(
            e.suggestion
                .as_deref()
                .unwrap_or("")
                .contains("built-in Claude Code subagent")
        );

        // With another main agent, the suggestion is just the API key.
        let t = team(
            "x",
            agent(CliId::Codex, AuthMode::ApiKey),
            vec![helper(
                Role::Reviewer,
                CliId::Claude,
                AuthMode::Subscription,
            )],
        );
        let issues = check_team(&t, &[], ctx());
        let e = issues
            .iter()
            .find(|i| i.slot == Slot::Helper(0))
            .expect("refused");
        assert_eq!(e.suggestion.as_deref(), Some("Use an API key"));
    }

    #[test]
    fn several_codex_subscriptions_are_valid() {
        let t = team(
            "x",
            agent(CliId::Codex, AuthMode::Subscription),
            vec![
                helper(Role::Reviewer, CliId::Codex, AuthMode::Subscription),
                helper(Role::Researcher, CliId::Codex, AuthMode::Subscription),
            ],
        );
        assert_eq!(errors(&t), vec![]);
    }

    #[test]
    fn opencode_and_omp_subscriptions_and_agy_api_key_are_refused() {
        for (cli, auth) in [
            (CliId::Opencode, AuthMode::Subscription),
            (CliId::Omp, AuthMode::Subscription),
            (CliId::Agy, AuthMode::ApiKey),
        ] {
            let mut h = helper(Role::Researcher, cli, auth);
            h.agent.model = Some("openai/gpt".into());
            let t = team("x", agent(CliId::Claude, AuthMode::ApiKey), vec![h]);
            let errs = errors(&t);
            assert_eq!(errs.len(), 1, "{cli} {auth:?}: {errs:?}");
            assert_eq!(errs[0].0, Slot::Helper(0));
        }
        // agy with its own (subscription) login is an opt-in.
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::ApiKey),
            vec![helper(Role::Researcher, CliId::Agy, AuthMode::Subscription)],
        );
        assert!(errors(&t).is_empty());
    }

    #[test]
    fn subscriptions_turn_off_when_the_table_is_old_or_in_ci() {
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::Subscription),
            vec![helper(Role::Reviewer, CliId::Codex, AuthMode::Subscription)],
        );
        let old = PolicyCtx {
            today: Ymd::new(2027, 6, 1),
            in_ci: false,
        };
        let issues = check_team(&t, &[], old);
        let errs: Vec<_> = issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .collect();
        assert_eq!(errs.len(), 2, "{errs:?}");
        assert!(
            errs.iter()
                .all(|e| e.suggestion.as_deref() == Some("Update Mandor"))
        );

        let ci = PolicyCtx {
            in_ci: true,
            ..ctx()
        };
        assert_eq!(
            check_team(&t, &[], ci)
                .iter()
                .filter(|i| i.severity == Severity::Error)
                .count(),
            2
        );
    }

    #[test]
    fn write_roles_need_claude_or_codex() {
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::ApiKey),
            vec![
                helper(Role::Tester, CliId::Codex, AuthMode::ApiKey),
                helper(Role::Coder, CliId::Claude, AuthMode::ApiKey),
            ],
        );
        assert!(errors(&t).is_empty(), "{:?}", errors(&t));
        let mut h = helper(Role::Coder, CliId::Opencode, AuthMode::ApiKey);
        h.agent.model = Some("anthropic/claude-sonnet".into());
        let t = team("x", agent(CliId::Claude, AuthMode::ApiKey), vec![h]);
        let errs = errors(&t);
        assert_eq!(errs.len(), 1, "{errs:?}");
        assert!(errs[0].1.contains("Coder"), "{errs:?}");
        assert!(Role::Coder.runs_on(CliId::Codex));
        assert!(!Role::Tester.runs_on(CliId::Agy));
        assert!(Role::Reviewer.runs_on(CliId::Agy));
    }

    #[test]
    fn limits_on_the_team_itself() {
        let mut t = team("  ", agent(CliId::Agy, AuthMode::Subscription), vec![]);
        let errs = errors(&t);
        assert!(
            errs.iter()
                .any(|(s, m)| *s == Slot::Team && m.contains("name"))
        );
        assert!(
            errs.iter()
                .any(|(s, m)| *s == Slot::Team && m.contains("main agent"))
        );
        assert!(errs.iter().any(|(s, _)| *s == Slot::Main));

        t.name = "x".into();
        t.main = agent(CliId::Codex, AuthMode::ApiKey);
        t.helpers = vec![helper(Role::Reviewer, CliId::Claude, AuthMode::ApiKey); 4];
        assert!(
            errors(&t)
                .iter()
                .any(|(s, m)| *s == Slot::Team && m.contains("4 helpers"))
        );
    }

    #[test]
    fn provider_models_are_required_for_opencode_and_omp() {
        let mut h = helper(Role::Researcher, CliId::Opencode, AuthMode::ApiKey);
        let t = team("x", agent(CliId::Claude, AuthMode::ApiKey), vec![h.clone()]);
        assert_eq!(errors(&t).len(), 1);
        h.agent.model = Some("anthropic/claude-sonnet".into());
        let t = team("x", agent(CliId::Claude, AuthMode::ApiKey), vec![h]);
        assert!(errors(&t).is_empty());
    }

    #[test]
    fn mentions_number_shared_roles_and_resolve_cli_names() {
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::Subscription),
            vec![
                helper(Role::Reviewer, CliId::Codex, AuthMode::ApiKey),
                helper(Role::Reviewer, CliId::Claude, AuthMode::ApiKey),
                helper(Role::Researcher, CliId::Claude, AuthMode::ApiKey),
            ],
        );
        assert_eq!(helper_mentions(&t), ["reviewer", "reviewer2", "peneliti"]);
        assert_eq!(resolve_mention(&t, "@Reviewer2"), Some(Target::Helper(1)));
        assert_eq!(resolve_mention(&t, "codex"), Some(Target::Helper(0)));
        // Two helpers use Claude Code, so @claude is ambiguous.
        assert_eq!(resolve_mention(&t, "claude"), None);
        assert_eq!(resolve_mention(&t, "utama"), Some(Target::Main));
        assert_eq!(resolve_mention(&t, "penguji"), None);
    }

    #[test]
    fn mentions_work_in_both_languages() {
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::Subscription),
            vec![
                helper(Role::Coder, CliId::Codex, AuthMode::ApiKey),
                helper(Role::Coder, CliId::Claude, AuthMode::ApiKey),
                helper(Role::Researcher, CliId::Claude, AuthMode::ApiKey),
            ],
        );
        for (name, index) in [
            ("coder", 0),
            ("penulis", 0),
            ("@Coder2", 1),
            ("penulis2", 1),
            ("RESEARCHER", 2),
            ("peneliti", 2),
        ] {
            assert_eq!(
                resolve_mention(&t, name),
                Some(Target::Helper(index)),
                "{name}"
            );
        }
        assert_eq!(resolve_mention(&t, "@Main"), Some(Target::Main));
        assert_eq!(resolve_mention(&t, "tester"), None);
        assert_eq!(resolve_mention(&t, "coder3"), None);
        for (stored, shown) in [
            ("penulis2", "coder2"),
            ("peneliti", "researcher"),
            ("penguji", "tester"),
            ("utama", "main"),
            ("reviewer", "reviewer"),
            ("codex", "codex"),
        ] {
            assert_eq!(mention_label(stored), shown);
        }
    }

    fn custom_helper(name: &str, writes: bool, cli: CliId) -> Helper {
        let mut h = helper(Role::Custom, cli, AuthMode::ApiKey);
        h.custom = Some(CustomRole {
            name: name.into(),
            writes,
            procedure: "1. Read\n2. Check".into(),
        });
        if matches!(cli, CliId::Opencode | CliId::Omp) {
            h.agent.model = Some("openai/gpt".into());
        }
        if cli == CliId::Agy {
            h.agent.auth = AuthMode::Subscription;
        }
        h
    }

    #[test]
    fn equal_custom_names_are_numbered_and_planner_has_two_names() {
        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::Subscription),
            vec![
                custom_helper("Rilis", false, CliId::Codex),
                custom_helper("rilis", false, CliId::Claude),
                helper(Role::Planner, CliId::Claude, AuthMode::ApiKey),
            ],
        );
        assert_eq!(helper_mentions(&t), ["rilis", "rilis2", "perencana"]);
        assert_eq!(resolve_mention(&t, "@rilis"), Some(Target::Helper(0)));
        assert_eq!(resolve_mention(&t, "@Rilis2"), Some(Target::Helper(1)));
        assert_eq!(resolve_mention(&t, "@planner"), Some(Target::Helper(2)));
        assert_eq!(resolve_mention(&t, "@perencana"), Some(Target::Helper(2)));
    }

    #[test]
    fn old_team_json_loads_and_a_custom_role_round_trips() {
        let old = r#"{"role":"reviewer","cli":"codex","auth":"api_key"}"#;
        let h: Helper = serde_json::from_str(old).expect("parse");
        assert_eq!(h.custom, None);
        assert!(!serde_json::to_string(&h).expect("json").contains("custom"));

        let t = team(
            "x",
            agent(CliId::Claude, AuthMode::ApiKey),
            vec![custom_helper("Release manager", true, CliId::Codex)],
        );
        let json = serde_json::to_string(&t).expect("json");
        let back: Team = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, t);
        let brief = back.helpers[0].brief();
        assert_eq!(brief.name, "Release manager");
        assert_eq!(brief.steps, ["Read", "Check"]);
        assert_eq!(back.helpers[0].task_kind(), TaskKind::Edit);
    }

    #[test]
    fn a_custom_role_that_writes_needs_claude_or_codex() {
        for cli in [CliId::Agy, CliId::Opencode, CliId::Omp] {
            let of = |writes| {
                team(
                    "x",
                    agent(CliId::Claude, AuthMode::ApiKey),
                    vec![custom_helper("Rilis", writes, cli)],
                )
            };
            assert!(errors(&of(false)).is_empty(), "{cli}");
            let errs = errors(&of(true));
            assert_eq!(errs.len(), 1, "{cli}: {errs:?}");
            assert!(errs[0].1.contains("Rilis"), "{errs:?}");
        }
    }

    #[test]
    fn a_custom_role_without_its_texts_is_an_error() {
        let h = helper(Role::Custom, CliId::Codex, AuthMode::ApiKey);
        assert_eq!(h.label(), "Custom");
        assert_eq!(h.mention(), "custom");
        assert!(!h.writes());
        let t = team("x", agent(CliId::Claude, AuthMode::ApiKey), vec![h]);
        assert_eq!(errors(&t)[0].0, Slot::Helper(0));
    }

    #[test]
    fn team_json_round_trips() {
        let t = templates().remove(2).team;
        let json = serde_json::to_string(&t).expect("json");
        assert!(
            json.contains(r#""role":"reviewer","cli":"codex","auth":"api_key""#),
            "{json}"
        );
        let back: Team = serde_json::from_str(&json).expect("parse");
        assert_eq!(back, t);
    }

    #[test]
    fn a_team_without_an_effort_loads_and_saves_as_before() {
        let a: AgentSpec =
            serde_json::from_str(r#"{"cli":"codex","auth":"api_key"}"#).expect("an old team loads");
        assert_eq!(a.effort, None);
        assert!(!serde_json::to_string(&a).expect("json").contains("effort"));
        let b: AgentSpec =
            serde_json::from_str(r#"{"cli":"codex","auth":"api_key","effort":"xhigh"}"#)
                .expect("an effort loads");
        assert_eq!(b.effort, Some(crate::Effort::Xhigh));
    }

    #[test]
    fn an_effort_for_opencode_is_an_error() {
        let mut t = templates().remove(1).team;
        t.helpers[0].agent = AgentSpec {
            model: Some("openai/gpt".into()),
            effort: Some(crate::Effort::High),
            ..agent(CliId::Opencode, AuthMode::ApiKey)
        };
        let found: Vec<String> = check_team(&t, &[], ctx())
            .into_iter()
            .map(|i| i.message)
            .filter(|m| m.contains("effort"))
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
    }

    #[test]
    fn each_cli_works_in_a_terminal_with_its_own_login_only() {
        let ctx = PolicyCtx {
            today: crate::Ymd::from_days_since_epoch(20_000),
            in_ci: false,
        };
        let errors = |cli, auth, in_terminal| {
            let mut helper = helper(Role::Reviewer, cli, auth);
            helper.in_terminal = in_terminal;
            let mut issues = Vec::new();
            check_helper(0, &helper, &[], false, ctx, &mut issues);
            issues
                .iter()
                .filter(|i| i.message.contains("work in a terminal"))
                .count()
        };
        assert_eq!(errors(CliId::Codex, AuthMode::Subscription, true), 0);
        assert_eq!(errors(CliId::Codex, AuthMode::ApiKey, true), 1);
        assert_eq!(errors(CliId::Claude, AuthMode::ApiKey, true), 1);
        assert_eq!(errors(CliId::Agy, AuthMode::Subscription, true), 0);
        assert_eq!(errors(CliId::Agy, AuthMode::ApiKey, true), 1);
        assert_eq!(errors(CliId::Claude, AuthMode::Subscription, true), 1);
        assert_eq!(errors(CliId::Opencode, AuthMode::Subscription, true), 1);
        assert_eq!(errors(CliId::Opencode, AuthMode::ApiKey, true), 0);
        assert_eq!(errors(CliId::Omp, AuthMode::ApiKey, true), 0);
        assert_eq!(errors(CliId::Omp, AuthMode::Subscription, true), 1);
        assert_eq!(errors(CliId::Agy, AuthMode::Subscription, false), 0);

        let mut custom = helper(Role::Reviewer, CliId::Codex, AuthMode::Subscription);
        custom.agent.provider = Some("gw".into());
        custom.in_terminal = true;
        let mut issues = Vec::new();
        check_helper(0, &custom, &[], false, ctx, &mut issues);
        assert!(
            issues
                .iter()
                .any(|i| i.message.contains("work in a terminal"))
        );
    }

    #[test]
    fn the_terminal_option_is_stored_only_when_it_is_on() {
        let mut one = helper(Role::Reviewer, CliId::Codex, AuthMode::Subscription);
        let off = serde_json::to_string(&one).expect("json");
        assert!(!off.contains("in_terminal"), "{off}");
        assert_eq!(serde_json::from_str::<Helper>(&off).expect("back"), one);
        one.in_terminal = true;
        let on = serde_json::to_string(&one).expect("json");
        assert!(on.contains(r#""in_terminal":true"#), "{on}");
        assert_eq!(serde_json::from_str::<Helper>(&on).expect("back"), one);
    }
}
