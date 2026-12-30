//! The ToS policy table, compiled into the binary.
//!
//! It changes only with a release. Each row says which login modes Mandor may use when
//! it starts that CLI as a worker. When the table is older than [`POLICY_MAX_AGE_DAYS`],
//! subscription mode is off for every CLI until Mandor is updated. Nothing in config,
//! flags or `allow_unsafe` can loosen it.

use crate::date::Ymd;
use crate::error::{ErrorKind, MandorError};
use crate::spec::{AuthMode, CliId};

/// When the provider terms behind this table were last read.
pub const POLICY_CHECKED_ON: Ymd = Ymd::new(2026, 12, 21);

/// After this many days without a new check, subscription mode turns off.
pub const POLICY_MAX_AGE_DAYS: i64 = 90;

/// Warn this many days before the ToS policy table expires.
pub const POLICY_WARN_BEFORE_DAYS: i64 = 14;

/// Whole days left before the ToS table expires (negative once expired).
pub fn days_until_expiry(today: Ymd) -> i64 {
    POLICY_MAX_AGE_DAYS - POLICY_CHECKED_ON.days_until(today)
}

/// Warning text when the ToS table is within [`POLICY_WARN_BEFORE_DAYS`] days of expiring.
pub fn expiry_warning(today: Ymd) -> Option<String> {
    let left = days_until_expiry(today);
    if left > POLICY_WARN_BEFORE_DAYS {
        return None;
    }
    let msg = if left > 1 {
        format!(
            "the ToS table (checked {POLICY_CHECKED_ON}) expires in {left} days; update Mandor to keep subscription mode enabled"
        )
    } else if left == 1 {
        format!(
            "the ToS table (checked {POLICY_CHECKED_ON}) expires in 1 day; update Mandor to keep subscription mode enabled"
        )
    } else if left == 0 {
        format!(
            "the ToS table (checked {POLICY_CHECKED_ON}) expires after today; update Mandor to keep subscription mode enabled"
        )
    } else {
        let ago = POLICY_CHECKED_ON.days_until(today);
        format!(
            "the ToS table (checked {POLICY_CHECKED_ON}) expired ({ago} days old, limit {POLICY_MAX_AGE_DAYS}); subscription mode is off until Mandor is updated"
        )
    };
    Some(msg)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionRule {
    /// Subscription login may never be used when Mandor starts this CLI.
    Denied,
    /// The user may turn it on, for personal use on their own machine only.
    OptIn { max_concurrent: u32 },
}

#[derive(Debug, Clone, Copy)]
pub struct CliPolicy {
    pub cli: CliId,
    /// API key login is always allowed; how the key is passed is up to the adapter.
    pub api_key: bool,
    pub subscription: SubscriptionRule,
    pub checked_on: Ymd,
    /// Why, in one sentence.
    pub basis: &'static str,
    pub sources: &'static [&'static str],
}

pub static POLICY: [CliPolicy; 5] = [
    CliPolicy {
        cli: CliId::Claude,
        api_key: true,
        subscription: SubscriptionRule::Denied,
        checked_on: POLICY_CHECKED_ON,
        basis: "Anthropic's Consumer Terms forbid scripted access except with an API key or \
                explicit permission; a separate Claude Code worker always runs with --bare and \
                ANTHROPIC_API_KEY. Subscription use stays inside the user's own interactive session.",
        sources: &[
            "Anthropic Consumer Terms, effective 2025-10-08",
            "Claude Code: Legal and compliance",
            "Claude Code: Run Claude Code programmatically (bare mode)",
            "Claude Agent SDK overview (note on claude.ai login)",
        ],
    },
    CliPolicy {
        cli: CliId::Codex,
        api_key: true,
        subscription: SubscriptionRule::OptIn { max_concurrent: 1 },
        checked_on: POLICY_CHECKED_ON,
        basis: "Codex docs allow ChatGPT login for personal automation on a trusted machine; \
                their CI/CD page says one auth.json must not serve concurrent jobs, so Mandor runs \
                one subscription task at a time. Terminals the user types in are not limited.",
        sources: &[
            "Codex: Authentication",
            "Codex: CI/CD authentication",
            "OpenAI Terms of Use, effective 2026-01-01",
        ],
    },
    CliPolicy {
        cli: CliId::Agy,
        // The headless docs describe only the CLI's own cached login; no API key login.
        api_key: false,
        subscription: SubscriptionRule::OptIn { max_concurrent: 1 },
        checked_on: POLICY_CHECKED_ON,
        basis: "Antigravity terms section 6 allow unmodified agy headless as a tool of another \
                harness; tokens in third-party software, raw model proxying and sharing are forbidden.",
        sources: &[
            "Antigravity Terms",
            "Antigravity FAQ",
            "Antigravity CLI: Headless (authentication uses cached credentials)",
        ],
    },
    CliPolicy {
        cli: CliId::Opencode,
        api_key: true,
        subscription: SubscriptionRule::Denied,
        checked_on: POLICY_CHECKED_ON,
        basis: "No provider has confirmed subscription use of OpenCode when another program runs it.",
        sources: &[
            "OpenCode PR #18186 (merged 2026-03-19)",
            "Using your ChatGPT plan in other apps and sites",
        ],
    },
    CliPolicy {
        cli: CliId::Omp,
        api_key: true,
        subscription: SubscriptionRule::Denied,
        checked_on: POLICY_CHECKED_ON,
        basis: "omp offers third-party OAuth logins that the providers do not allow.",
        sources: &["omp README"],
    },
];

pub fn policy_for(cli: CliId) -> &'static CliPolicy {
    POLICY
        .iter()
        .find(|p| p.cli == cli)
        .unwrap_or_else(|| unreachable!("every CliId has a policy row"))
}

/// Facts about the environment that the policy depends on.
#[derive(Debug, Clone, Copy)]
pub struct PolicyCtx {
    pub today: Ymd,
    /// True when `CI` or `GITHUB_ACTIONS` is set: not personal, local use.
    pub in_ci: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyDecision {
    pub mode: AuthMode,
    /// How many tasks of this CLI may run at once in this mode, if limited.
    pub max_concurrent: Option<u32>,
}

/// Why the ToS table refuses a CLI and login mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DenyReason {
    /// The CLI has no documented API key login (Antigravity).
    NoApiKeyLogin,
    /// Subscription login may never be used when Mandor starts this CLI.
    SubscriptionDenied,
    /// The table is older than [`POLICY_MAX_AGE_DAYS`]; subscription is off until an update.
    TableTooOld { age_days: i64 },
    /// Subscription login is for personal, local use and is off when CI is set.
    InCi,
}

/// The rule behind a refusal, or the decision when the mode is allowed.
pub fn decide(
    cli: CliId,
    requested: AuthMode,
    ctx: PolicyCtx,
) -> Result<PolicyDecision, DenyReason> {
    let row = policy_for(cli);
    match requested {
        AuthMode::ApiKey => {
            if row.api_key {
                Ok(PolicyDecision {
                    mode: AuthMode::ApiKey,
                    max_concurrent: None,
                })
            } else {
                Err(DenyReason::NoApiKeyLogin)
            }
        }
        AuthMode::Subscription => {
            let max_concurrent = match row.subscription {
                SubscriptionRule::Denied => return Err(DenyReason::SubscriptionDenied),
                SubscriptionRule::OptIn { max_concurrent } => max_concurrent,
            };
            let age_days = row.checked_on.days_until(ctx.today);
            if age_days > POLICY_MAX_AGE_DAYS {
                return Err(DenyReason::TableTooOld { age_days });
            }
            if ctx.in_ci {
                return Err(DenyReason::InCi);
            }
            Ok(PolicyDecision {
                mode: AuthMode::Subscription,
                max_concurrent: Some(max_concurrent),
            })
        }
    }
}

/// Decides whether `cli` may run with the requested login mode.
pub fn check(
    cli: CliId,
    requested: AuthMode,
    ctx: PolicyCtx,
) -> Result<PolicyDecision, MandorError> {
    decide(cli, requested, ctx).map_err(|reason| {
        let why = match reason {
            DenyReason::NoApiKeyLogin => "has no documented API key login; it runs only with its own login, which is opt-in (auth subscription)".to_string(),
            DenyReason::SubscriptionDenied => "subscription login is not allowed when Mandor starts this CLI; use an API key".to_string(),
            DenyReason::TableTooOld { age_days } => format!(
                "the ToS table was checked on {} ({age_days} days ago, limit {POLICY_MAX_AGE_DAYS}); \
                 update Mandor to use subscription login again",
                policy_for(cli).checked_on
            ),
            DenyReason::InCi => "subscription login is for personal, local use and is off when CI is set".to_string(),
        };
        denied(cli, &why)
    })
}

fn denied(cli: CliId, why: &str) -> MandorError {
    MandorError::new(
        ErrorKind::TosDenied,
        format!("{}: {why}", cli.display_name()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> PolicyCtx {
        PolicyCtx {
            today: POLICY_CHECKED_ON,
            in_ci: false,
        }
    }

    #[test]
    fn every_cli_has_exactly_one_row() {
        for cli in CliId::ALL {
            assert_eq!(POLICY.iter().filter(|p| p.cli == cli).count(), 1, "{cli}");
        }
    }

    #[test]
    fn api_key_is_allowed_everywhere_but_antigravity() {
        for cli in CliId::ALL {
            let r = check(cli, AuthMode::ApiKey, ctx());
            if cli == CliId::Agy {
                let err = r.unwrap_err();
                assert_eq!(err.kind, ErrorKind::TosDenied);
                assert!(err.message.contains("no documented API key login"));
            } else {
                let d = r.expect("api key allowed");
                assert_eq!(d.mode, AuthMode::ApiKey);
                assert_eq!(d.max_concurrent, None);
            }
        }
    }

    #[test]
    fn subscription_only_for_codex_and_agy() {
        for cli in CliId::ALL {
            let r = check(cli, AuthMode::Subscription, ctx());
            match cli {
                CliId::Codex | CliId::Agy => {
                    let d = r.expect("opt-in allowed");
                    assert_eq!(d.max_concurrent, Some(1));
                }
                CliId::Claude | CliId::Opencode | CliId::Omp => {
                    assert_eq!(r.unwrap_err().kind, ErrorKind::TosDenied, "{cli}");
                }
            }
        }
    }

    #[test]
    fn subscription_expires_after_90_days() {
        let mut c = ctx();
        c.today = Ymd::new(2027, 3, 21); // exactly 90 days
        assert!(check(CliId::Codex, AuthMode::Subscription, c).is_ok());
        c.today = Ymd::new(2027, 3, 22); // 91 days
        let err = check(CliId::Codex, AuthMode::Subscription, c).unwrap_err();
        assert_eq!(err.kind, ErrorKind::TosDenied);
        assert!(err.message.contains("91 days"));
        // API keys do not expire.
        assert!(check(CliId::Codex, AuthMode::ApiKey, c).is_ok());
    }

    #[test]
    fn subscription_is_off_in_ci() {
        let c = PolicyCtx {
            in_ci: true,
            ..ctx()
        };
        let err = check(CliId::Codex, AuthMode::Subscription, c).unwrap_err();
        assert_eq!(err.kind, ErrorKind::TosDenied);
        assert!(check(CliId::Codex, AuthMode::ApiKey, c).is_ok());
    }

    #[test]
    fn claude_worker_subscription_is_never_allowed() {
        // Even with a fresh table, outside CI.
        let err = check(CliId::Claude, AuthMode::Subscription, ctx()).unwrap_err();
        assert_eq!(err.kind, ErrorKind::TosDenied);
        assert!(err.message.starts_with("Claude Code:"));
    }

    #[test]
    fn expiry_warning_triggers_at_fourteen_days_or_fewer() {
        let day = |age: i64| Ymd::from_days_since_epoch(POLICY_CHECKED_ON.days_since_epoch() + age);
        assert_eq!(days_until_expiry(day(75)), 15);
        assert_eq!(expiry_warning(day(75)), None);
        assert!(expiry_warning(day(76)).unwrap().contains("14 days"));
        assert!(expiry_warning(day(89)).unwrap().contains("1 day"));
        assert!(
            expiry_warning(day(90))
                .unwrap()
                .contains("expires after today")
        );
        assert!(expiry_warning(day(91)).unwrap().contains("91 days old"));
    }
}
