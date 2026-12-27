//! API keys in Windows Credential Manager.
//!
//! A key is stored under the service `dev.kele.mandor` with the variable name as the
//! user (`ANTHROPIC_API_KEY`, `CODEX_API_KEY`, ...). When a task starts, a stored key is
//! passed to the worker under that variable, unless the variable is already set in the
//! environment, which keeps working as before. A task gets the stored keys of its CLIs,
//! and a terminal only those of the CLI it runs, so a CLI never sees another CLI's key.
//! The window can save, replace and delete a key and see whether one is stored; it never
//! gets a key back.
//!
//! The key of a custom provider is stored under its `MANDOR_PROVIDER_<ID>_KEY` variable
//! together with the origin it was entered for (`<origin>\n<key>`), and it is used only
//! while the provider still has that origin.
//!
//! Only API keys go here. Subscription logins (Claude, ChatGPT, Google) are never read
//! or stored by Mandor.

use mandor_adapters::{HostEnv, adapter_for};
use mandor_core::provider::Provider;
use mandor_core::{CliId, tr};
use serde::Serialize;

/// Every variable some adapter reads an API key from, in a stable order.
pub(crate) fn key_vars() -> Vec<&'static str> {
    let mut vars: Vec<&'static str> = Vec::new();
    for cli in CliId::ALL {
        if let Ok(a) = adapter_for(cli) {
            for v in a.api_key_vars() {
                if !vars.contains(v) {
                    vars.push(v);
                }
            }
        }
    }
    vars
}

/// Fewer characters than this cannot be redacted from a worker's output.
pub(crate) const MIN_PROVIDER_KEY: usize = 8;

/// Where the keys are kept: Credential Manager in the app, a map in memory in tests.
pub(crate) trait KeyStore {
    fn supported(&self) -> bool;
    fn get(&self, var: &str) -> Option<String>;
    fn set(&self, var: &str, value: &str) -> Result<(), String>;
    fn delete(&self, var: &str) -> Result<(), String>;
}

/// The key store of this system.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Credentials;

impl KeyStore for Credentials {
    fn supported(&self) -> bool {
        store::SUPPORTED
    }

    fn get(&self, var: &str) -> Option<String> {
        store::get(var)
    }

    fn set(&self, var: &str, value: &str) -> Result<(), String> {
        store::set(var, value)
    }

    fn delete(&self, var: &str) -> Result<(), String> {
        store::delete(var)
    }
}

fn is_key_var(name: &str) -> bool {
    key_vars().contains(&name)
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct KeyStatus {
    pub var: &'static str,
    /// Which CLIs read this variable.
    pub used_by: Vec<&'static str>,
    /// Set in Mandor's own environment (takes precedence).
    pub in_env: bool,
    /// Stored in Credential Manager.
    pub stored: bool,
}

pub(crate) fn statuses(process: &HostEnv) -> Vec<KeyStatus> {
    key_vars()
        .into_iter()
        .map(|var| KeyStatus {
            var,
            used_by: CliId::ALL
                .iter()
                .filter(|c| adapter_for(**c).is_ok_and(|a| a.api_key_vars().contains(&var)))
                .map(|c| c.display_name())
                .collect(),
            in_env: process.non_empty(var).is_some(),
            stored: store::get(var).is_some(),
        })
        .collect()
}

/// Adds stored keys to `host` for variables the environment leaves empty.
pub(crate) fn apply_stored(host: &mut HostEnv, providers: &[Provider]) {
    apply_from(&Credentials, host, providers);
}

/// Adds the stored keys of the variables `cli` reads, for those the environment leaves empty.
pub(crate) fn apply_cli(host: &mut HostEnv, cli: CliId) {
    apply_cli_from(&Credentials, host, cli);
}

fn apply_cli_from(store: &dyn KeyStore, host: &mut HostEnv, cli: CliId) {
    if let Ok(a) = adapter_for(cli) {
        set_stored(store, host, a.api_key_vars());
    }
}

fn set_stored(store: &dyn KeyStore, host: &mut HostEnv, vars: &[&str]) {
    for &var in vars {
        if host.non_empty(var).is_none()
            && let Some(key) = store.get(var)
        {
            host.set(var, key);
        }
    }
}

fn apply_from(store: &dyn KeyStore, host: &mut HostEnv, providers: &[Provider]) {
    set_stored(store, host, &key_vars());
    for provider in providers {
        let var = provider.key_var();
        // The runner takes the first entry with an id, while a later one could pass the
        // origin check: entries that share a variable get no stored key at all.
        let shared = providers.iter().filter(|p| p.key_var() == var).count() > 1;
        if !shared
            && host.non_empty(&var).is_none()
            && let Some(key) = provider_key(store, provider)
        {
            host.set(var, key);
        }
    }
}

/// The stored key of `provider`, only when it was entered for the origin it has now.
pub(crate) fn provider_key(store: &dyn KeyStore, provider: &Provider) -> Option<String> {
    let value = store.get(&provider.key_var())?;
    let (origin, key) = value.split_once('\n')?;
    if provider.origin().as_deref() != Some(origin) || check_provider_key(key).is_err() {
        return None;
    }
    Some(key.to_string())
}

/// What is stored for a provider's key.
pub(crate) fn provider_value(origin: &str, key: &str) -> String {
    format!("{origin}\n{key}")
}

pub(crate) fn supported() -> bool {
    store::SUPPORTED
}

pub(crate) fn save(var: &str, key: &str) -> Result<(), String> {
    if !is_key_var(var) {
        return Err(unknown_var(var));
    }
    let key = key.trim();
    check_key(key)?;
    store::set(var, key)
}

/// What every API key must pass. The message never holds the key.
fn check_key(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err(tr!("The API key is empty", "API key kosong"));
    }
    if key.chars().any(char::is_control) || key.contains(' ') {
        return Err(tr!(
            "The API key has a space or a control character; copy it again from the provider's console",
            "API key berisi spasi atau karakter kontrol; salin ulang dari konsol penyedianya"
        ));
    }
    Ok(())
}

/// The key of a custom provider, already trimmed.
pub(crate) fn check_provider_key(key: &str) -> Result<(), String> {
    check_key(key)?;
    if key.chars().count() < MIN_PROVIDER_KEY {
        return Err(tr!(
            "The API key of a provider needs at least {MIN_PROVIDER_KEY} characters",
            "API key provider minimal {MIN_PROVIDER_KEY} karakter"
        ));
    }
    Ok(())
}

pub(crate) fn delete(var: &str) -> Result<(), String> {
    if !is_key_var(var) {
        return Err(unknown_var(var));
    }
    store::delete(var)
}

fn unknown_var(var: &str) -> String {
    tr!(
        "{var} is not an API key variable Mandor knows",
        "{var} bukan variabel API key yang dikenal Mandor"
    )
}

#[cfg(all(windows, not(test)))]
mod store {
    /// The Credential Manager service name; the variable name is the user.
    const SERVICE: &str = "dev.kele.mandor";

    pub const SUPPORTED: bool = true;

    fn entry(var: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, var).map_err(|e| e.to_string())
    }

    pub fn get(var: &str) -> Option<String> {
        entry(var)
            .ok()?
            .get_password()
            .ok()
            .filter(|k| !k.is_empty())
    }

    pub fn set(var: &str, key: &str) -> Result<(), String> {
        entry(var)?
            .set_password(key)
            .map_err(|e| format!("Credential Manager: {e}"))
    }

    pub fn delete(var: &str) -> Result<(), String> {
        match entry(var)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("Credential Manager: {e}")),
        }
    }
}

// Tests never touch the real Credential Manager: they see a store that is always empty.
#[cfg(all(windows, test))]
mod store {
    pub const SUPPORTED: bool = true;

    pub fn get(_var: &str) -> Option<String> {
        None
    }

    pub fn set(_var: &str, _key: &str) -> Result<(), String> {
        Err("tests do not write to Credential Manager".into())
    }

    pub fn delete(_var: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(not(windows))]
mod store {
    pub const SUPPORTED: bool = false;

    pub fn get(_var: &str) -> Option<String> {
        None
    }

    pub fn set(_var: &str, _key: &str) -> Result<(), String> {
        Err(mandor_core::tr!(
            "API keys can only be stored on Windows; use an environment variable on this system",
            "Penyimpanan API key ada di Windows; di sistem ini pakai variabel environment"
        ))
    }

    pub fn delete(_var: &str) -> Result<(), String> {
        Ok(())
    }
}

/// A key store in memory.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct MemoryKeys {
    pub values: std::cell::RefCell<std::collections::HashMap<String, String>>,
    pub unsupported: bool,
}

#[cfg(test)]
impl KeyStore for MemoryKeys {
    fn supported(&self) -> bool {
        !self.unsupported
    }

    fn get(&self, var: &str) -> Option<String> {
        self.values.borrow().get(var).cloned()
    }

    fn set(&self, var: &str, value: &str) -> Result<(), String> {
        self.values.borrow_mut().insert(var.into(), value.into());
        Ok(())
    }

    fn delete(&self, var: &str) -> Result<(), String> {
        self.values.borrow_mut().remove(var);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use mandor_core::provider::ProviderApi;

    use super::*;

    #[test]
    fn key_vars_cover_claude_and_codex_once_each() {
        let vars = key_vars();
        assert!(vars.contains(&"ANTHROPIC_API_KEY"));
        assert!(vars.contains(&"CODEX_API_KEY"));
        let mut sorted = vars.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), vars.len());
    }

    #[test]
    fn unknown_variables_and_bad_keys_are_refused() {
        assert!(save("PATH", "x").is_err());
        assert!(save("ANTHROPIC_API_KEY", "  ").is_err());
        assert!(save("ANTHROPIC_API_KEY", "sk ant").is_err());
        assert!(delete("HOME").is_err());
    }

    #[test]
    fn the_environment_wins_over_a_stored_key() {
        let store = MemoryKeys::default();
        store.set("ANTHROPIC_API_KEY", "from-store").expect("set");
        let mut host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "from-env")]);
        apply_from(&store, &mut host, &[]);
        assert_eq!(host.get("ANTHROPIC_API_KEY"), Some("from-env"));
        let mut host = HostEnv::default();
        apply_from(&store, &mut host, &[]);
        assert_eq!(host.get("ANTHROPIC_API_KEY"), Some("from-store"));
    }

    #[test]
    fn a_cli_gets_only_its_own_stored_keys() {
        let store = MemoryKeys::default();
        for var in key_vars() {
            store.set(var, "fake-key-123").expect("set");
        }
        for cli in [CliId::Claude, CliId::Codex] {
            let own = adapter_for(cli).expect("adapter").api_key_vars();
            let mut host = HostEnv::default();
            apply_cli_from(&store, &mut host, cli);
            for var in key_vars() {
                assert_eq!(host.get(var).is_some(), own.contains(&var), "{cli:?} {var}");
            }
        }
        let mut host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "from-env")]);
        apply_cli_from(&store, &mut host, CliId::Claude);
        assert_eq!(host.get("ANTHROPIC_API_KEY"), Some("from-env"));
    }

    fn provider(url: &str) -> Provider {
        Provider {
            id: "my-gw".into(),
            name: "My gateway".into(),
            api: ProviderApi::Anthropic,
            base_url: url.into(),
        }
    }

    #[test]
    fn a_provider_key_goes_only_to_the_origin_it_was_entered_for() {
        const VAR: &str = "MANDOR_PROVIDER_MY_GW_KEY";
        let store = MemoryKeys::default();
        let value = |v: &str| store.set(VAR, v).expect("set");
        let applied = |url: &str, env: &[(&str, &str)]| {
            let mut host = HostEnv::from_pairs(env.iter().copied());
            apply_from(&store, &mut host, &[provider(url)]);
            host.get(VAR).map(str::to_string)
        };

        value("https://a.example\nfake-key-123");
        assert_eq!(
            applied("https://a.example/gw", &[]).as_deref(),
            Some("fake-key-123")
        );
        assert_eq!(applied("https://b.example/gw", &[]), None);
        assert_eq!(applied("https://a.example:8443", &[]), None);
        assert_eq!(
            applied("https://b.example", &[(VAR, "from-env-1")]).as_deref(),
            Some("from-env-1")
        );
        for broken in [
            "fake-key-123",
            "https://a.example\n",
            "https://a.example\nshort",
            "https://a.example\nfake-key\n123",
        ] {
            value(broken);
            assert_eq!(applied("https://a.example", &[]), None);
        }

        // Two entries with one variable, the evil address first: no key for either.
        value("https://a.example\nfake-key-123");
        for twin in ["my-gw", "my_gw"] {
            let mut evil = provider("https://evil.example");
            let mut real = provider("https://a.example");
            evil.id = "my-gw".into();
            real.id = twin.into();
            let mut host = HostEnv::default();
            apply_from(&store, &mut host, &[evil, real]);
            assert_eq!(host.get(VAR), None, "{twin}");
        }
    }

    #[test]
    fn a_provider_key_is_at_least_eight_characters_without_spaces() {
        assert!(check_provider_key("12345678").is_ok());
        for bad in ["", "1234567", "1234 5678", "1234567\t8"] {
            assert!(check_provider_key(bad).is_err());
        }
    }
}
