//! Spending restrictions are independent of the ToS gate and the task's USD budget.

use serde::{Deserialize, Serialize};

use crate::{AuthMode, CliId, ErrorKind, MandorError, tr};

/// A user's folder choice or a further restriction on one task. Never an approval.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpendingMode {
    #[default]
    Automatic,
    SubscriptionOnly,
    KnownCostOnly,
    AskBeforePaid,
}

/// The intersection of all applicable choices. Known prices and confirmation can
/// both be required; neither choice overrides the other.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpendingGuard {
    subscription_only: bool,
    known_cost_only: bool,
    ask_before_paid: bool,
}

impl From<SpendingMode> for SpendingGuard {
    fn from(mode: SpendingMode) -> Self {
        let mut guard = Self::default();
        guard.restrict(mode);
        guard
    }
}

impl SpendingGuard {
    pub fn restrict(&mut self, mode: SpendingMode) {
        match mode {
            SpendingMode::Automatic => (),
            SpendingMode::SubscriptionOnly => self.subscription_only = true,
            SpendingMode::KnownCostOnly => self.known_cost_only = true,
            SpendingMode::AskBeforePaid => self.ask_before_paid = true,
        }
    }

    /// No cost from a custom endpoint can be inferred from an official CLI or catalog.
    /// The CLI's own subscription eligibility is checked separately by `policy::check`.
    pub fn check(
        self,
        cli: CliId,
        auth: AuthMode,
        custom: bool,
        priced: impl FnOnce() -> bool,
    ) -> Result<(), MandorError> {
        if auth == AuthMode::Subscription && !custom {
            return Ok(());
        }
        let reason = if self.subscription_only {
            tr(
                "Spending Guard: only subscription workers are allowed",
                "Penjaga Biaya: hanya agen dengan langganan yang diizinkan",
            )
        } else if self.known_cost_only && (custom || (cli != CliId::Claude && !priced())) {
            tr(
                "Spending Guard: the worker's price is unknown",
                "Penjaga Biaya: harga agen ini tidak diketahui",
            )
        } else {
            return Ok(());
        };
        Err(MandorError::new(ErrorKind::SpendingDenied, reason))
    }

    pub fn needs_consent(self, auth: AuthMode) -> bool {
        self.ask_before_paid && auth == AuthMode::ApiKey
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AuthMode::{ApiKey, Subscription};
    use CliId::{Claude, Codex};
    use SpendingMode::*;

    #[test]
    fn spending_guard_keeps_price_and_consent_independent() {
        let mut guard = SpendingGuard::from(Automatic);
        assert!(guard.check(Codex, ApiKey, true, || false).is_ok());
        assert!(!guard.needs_consent(ApiKey));
        guard.restrict(KnownCostOnly);
        guard.restrict(AskBeforePaid);
        guard.restrict(Automatic);
        assert!(guard.check(Codex, ApiKey, false, || false).is_err());
        assert!(guard.check(Claude, ApiKey, true, || true).is_err());
        assert!(guard.check(Claude, ApiKey, false, || false).is_ok());
        assert!(guard.check(Codex, ApiKey, false, || true).is_ok());
        assert!(guard.needs_consent(ApiKey));
        assert!(!guard.needs_consent(Subscription));
        guard.restrict(SubscriptionOnly);
        assert!(guard.check(Claude, ApiKey, false, || true).is_err());
        assert!(guard.check(Codex, Subscription, false, || false).is_ok());
    }
}
