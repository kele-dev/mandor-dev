//! The custom providers of the user: adding, changing and deleting one. The entry goes
//! to `app.json`, its key to the key store (see `keys`). The rules are here without
//! Tauri state: the config, the key store and the write of `app.json` are passed in.

use mandor_adapters::HostEnv;
use mandor_core::provider::{Provider, ProviderApi, RESERVED_IDS, provider_id};
use mandor_core::{CliId, tr};
use serde::Serialize;

use crate::config::AppConfig;
use crate::keys::{self, KeyStore};

/// What the window sends. It holds the key, so it has no `Debug`.
pub(crate) struct ProviderInput {
    /// None for a new provider.
    pub id: Option<String>,
    pub name: String,
    pub api: ProviderApi,
    pub base_url: String,
    /// None or empty keeps the stored key.
    pub key: Option<String>,
}

/// A provider as the window shows it. It never holds the key.
#[derive(Debug, Serialize)]
pub(crate) struct ProviderView {
    #[serde(flatten)]
    pub provider: Provider,
    pub key_var: String,
    pub local: bool,
    /// The key is set in Mandor's own environment (takes precedence).
    pub in_env: bool,
    /// A key for the provider's present address is stored.
    pub stored: bool,
    pub clis: Vec<CliId>,
    /// The names of the teams that use it.
    pub teams: Vec<String>,
}

pub(crate) fn view(
    config: &AppConfig,
    store: &dyn KeyStore,
    env: &HostEnv,
    provider: &Provider,
) -> ProviderView {
    let key_var = provider.key_var();
    ProviderView {
        local: provider.is_local(),
        in_env: env.non_empty(&key_var).is_some(),
        stored: keys::provider_key(store, provider).is_some(),
        clis: CliId::ALL
            .into_iter()
            .filter(|cli| provider.api.runs_on(*cli))
            .collect(),
        teams: teams_using(config, &provider.id),
        key_var,
        provider: provider.clone(),
    }
}

fn teams_using(config: &AppConfig, id: &str) -> Vec<String> {
    config
        .teams
        .iter()
        .filter(|team| {
            std::iter::once(&team.main)
                .chain(team.helpers.iter().map(|h| &h.agent))
                .any(|agent| agent.provider.as_deref() == Some(id))
        })
        .map(|team| team.name.clone())
        .collect()
}

/// Adds or changes a provider. The key is stored first and `app.json` written after it;
/// when that write fails, the old key and the old list are put back.
pub(crate) fn save(
    config: &mut AppConfig,
    store: &dyn KeyStore,
    env: &HostEnv,
    input: ProviderInput,
    write: impl FnOnce(&AppConfig) -> Result<(), String>,
) -> Result<Provider, String> {
    let index = match &input.id {
        Some(id) => Some(position(config, id)?),
        None => None,
    };
    let id = match input.id {
        Some(id) => id,
        None => new_id(config, &input.name),
    };
    let provider = Provider {
        id,
        name: input.name,
        api: input.api,
        base_url: input.base_url,
    }
    .cleaned();
    provider.validate().map_err(|e| e.message)?;
    let name = provider.name.to_lowercase();
    if config
        .providers
        .iter()
        .any(|p| p.id != provider.id && p.name.to_lowercase() == name)
    {
        return Err(tr!(
            "Another provider is already called {}",
            "Sudah ada provider lain bernama {}",
            provider.name
        ));
    }

    let key = input
        .key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty());
    if let Some(key) = key {
        keys::check_provider_key(key)?;
    }
    let var = provider.key_var();
    let origin = provider.origin().unwrap_or_default();
    let from_env = env.non_empty(&var);
    let in_env = from_env.is_some();
    if from_env.is_some_and(|k| k.chars().count() < keys::MIN_PROVIDER_KEY) {
        let min = keys::MIN_PROVIDER_KEY;
        return Err(tr!(
            "The environment variable {var} holds fewer than {min} characters, which is too short for an API key. Correct or remove it, then start Mandor again",
            "Variabel environment {var} isinya kurang dari {min} karakter, terlalu pendek untuk API key. Betulkan atau hapus, lalu jalankan ulang Mandor"
        ));
    }
    let moved = index.is_some_and(|i| config.providers[i].origin() != provider.origin());
    if moved && in_env {
        return Err(tr!(
            "The key comes from the environment variable {var}, so the address cannot change. Remove the variable, start Mandor again, then change the address",
            "Key berasal dari variabel environment {var}, jadi alamatnya tidak bisa diubah. Hapus variabelnya, jalankan ulang Mandor, lalu ubah alamatnya"
        ));
    }
    if key.is_none() && !provider.is_local() && !in_env {
        if (moved || index.is_none()) && !store.supported() {
            return Err(set_the_variable(&var));
        }
        if moved {
            return Err(tr!(
                "Enter the key again: the address changed",
                "Isi key lagi: alamatnya berubah"
            ));
        }
        if index.is_none() {
            return Err(tr!("Enter the API key", "Isi API key-nya"));
        }
    }
    if key.is_some() && !store.supported() {
        return Err(set_the_variable(&var));
    }

    let previous = store.get(&var);
    if let Some(key) = key {
        store.set(&var, &keys::provider_value(&origin, key))?;
    }
    let old = config.providers.clone();
    match index {
        Some(i) => config.providers[i] = provider.clone(),
        None => config.providers.push(provider.clone()),
    }
    if let Err(error) = write(config) {
        config.providers = old;
        let restored = match key {
            Some(_) => put_back(store, &var, previous),
            None => Ok(()),
        };
        return Err(both_errors(error, restored));
    }
    // The key of the old address is of no use now. It would not be used anyway, so a
    // failure here does not undo the saved change.
    if key.is_none() && moved && previous.is_some() {
        let _ = store.delete(&var);
    }
    Ok(provider)
}

/// Removes a provider and its stored key, unless a team uses it.
pub(crate) fn delete(
    config: &mut AppConfig,
    store: &dyn KeyStore,
    env: &HostEnv,
    id: &str,
    write: impl FnOnce(&AppConfig) -> Result<(), String>,
) -> Result<(), String> {
    let index = position(config, id)?;
    let teams = teams_using(config, id);
    if !teams.is_empty() {
        let teams = teams.join(", ");
        return Err(tr!(
            "The provider is used by these teams: {teams}. Choose another login there first",
            "Provider ini dipakai oleh Tim: {teams}. Pilih login lain di sana dulu"
        ));
    }
    let var = config.providers[index].key_var();
    // A provider added later under the same name would take this key to its address.
    if env.non_empty(&var).is_some() {
        return Err(tr!(
            "The key comes from the environment variable {var}, so the provider cannot be deleted. Remove the variable, start Mandor again, then delete it",
            "Key berasal dari variabel environment {var}, jadi providernya tidak bisa dihapus. Hapus variabelnya, jalankan ulang Mandor, lalu hapus providernya"
        ));
    }
    let previous = store.get(&var);
    store.delete(&var)?;
    let old = config.providers.clone();
    config.providers.remove(index);
    if let Err(error) = write(config) {
        config.providers = old;
        return Err(both_errors(error, put_back(store, &var, previous)));
    }
    Ok(())
}

pub(crate) fn delete_key(config: &AppConfig, store: &dyn KeyStore, id: &str) -> Result<(), String> {
    let index = position(config, id)?;
    store.delete(&config.providers[index].key_var())
}

fn position(config: &AppConfig, id: &str) -> Result<usize, String> {
    config
        .providers
        .iter()
        .position(|p| p.id == id)
        .ok_or_else(|| {
            tr!(
                "That provider no longer exists",
                "Provider itu sudah tidak ada"
            )
        })
}

/// An id from the name that no provider has and that is not reserved.
fn new_id(config: &AppConfig, name: &str) -> String {
    let base = provider_id(name);
    let mut id = base.clone();
    let mut n = 1;
    while RESERVED_IDS.contains(&id.as_str()) || config.providers.iter().any(|p| p.id == id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    id
}

fn put_back(store: &dyn KeyStore, var: &str, previous: Option<String>) -> Result<(), String> {
    match previous {
        Some(value) => store.set(var, &value),
        None => store.delete(var),
    }
}

/// The error of the failed write, with that of putting the key back when it failed too.
fn both_errors(error: String, restored: Result<(), String>) -> String {
    match restored {
        Ok(()) => error,
        Err(second) => tr!(
            "{error}. The stored key could not be put back either: {second}",
            "{error}. Key yang tersimpan juga gagal dikembalikan: {second}"
        ),
    }
}

fn set_the_variable(var: &str) -> String {
    tr!(
        "Keys cannot be stored on this system: set the environment variable {var} and start Mandor again",
        "Key tidak bisa disimpan di sistem ini: atur variabel environment {var} lalu jalankan ulang Mandor"
    )
}

#[cfg(test)]
mod tests {
    use mandor_core::team::Team;

    use super::*;
    use crate::keys::MemoryKeys;

    const VAR: &str = "MANDOR_PROVIDER_MY_GW_KEY";
    const KEY: &str = "fake-key-1234";

    fn input(id: Option<&str>, name: &str, url: &str, key: Option<&str>) -> ProviderInput {
        ProviderInput {
            id: id.map(str::to_string),
            name: name.into(),
            api: ProviderApi::Anthropic,
            base_url: url.into(),
            key: key.map(str::to_string),
        }
    }

    /// Saves with an empty environment and a write that works.
    fn put(
        config: &mut AppConfig,
        store: &MemoryKeys,
        input: ProviderInput,
    ) -> Result<Provider, String> {
        save(config, store, &HostEnv::default(), input, |_| Ok(()))
    }

    /// A config with `my-gw` at `https://a.example` and its stored key.
    fn with_gateway() -> (AppConfig, MemoryKeys) {
        let (mut config, store) = (AppConfig::default(), MemoryKeys::default());
        let new = input(None, "My GW", "https://a.example/gw/", Some(KEY));
        put(&mut config, &store, new).expect("save");
        (config, store)
    }

    fn stored(store: &MemoryKeys) -> Option<String> {
        store.get(VAR)
    }

    #[test]
    fn a_new_remote_provider_needs_a_key_or_its_variable() {
        let (mut config, store) = (AppConfig::default(), MemoryKeys::default());
        let new = || input(None, "My GW", "https://a.example", None);
        assert!(put(&mut config, &store, new()).is_err());
        let short = input(None, "My GW", "https://a.example", Some("1234567"));
        assert!(put(&mut config, &store, short).is_err());
        assert!(config.providers.is_empty() && stored(&store).is_none());

        let env = HostEnv::from_pairs([(VAR, KEY)]);
        let saved = save(&mut config, &store, &env, new(), |_| Ok(())).expect("env key");
        assert_eq!(saved.id, "my-gw");
        assert!(stored(&store).is_none());

        let local = input(None, "Local", "http://127.0.0.1:4000", None);
        put(&mut config, &store, local).expect("a local address needs no key");
        assert_eq!(config.providers.len(), 2);
    }

    #[test]
    fn a_change_of_origin_needs_the_key_again() {
        let (mut config, store) = with_gateway();
        let moved = |key| input(Some("my-gw"), "My GW", "https://b.example", key);
        assert_eq!(
            put(&mut config, &store, moved(None)),
            Err("Enter the key again: the address changed".into())
        );
        assert_eq!(config.providers[0].base_url, "https://a.example/gw");
        put(&mut config, &store, moved(Some("fake-key-5678"))).expect("with a key");
        assert_eq!(
            stored(&store).as_deref(),
            Some("https://b.example\nfake-key-5678")
        );

        // To this computer without a key: the old one is deleted.
        let local = input(Some("my-gw"), "My GW", "http://localhost:4000", None);
        put(&mut config, &store, local).expect("local");
        assert!(stored(&store).is_none());
    }

    #[test]
    fn an_environment_key_blocks_a_change_of_origin() {
        let (mut config, store) = with_gateway();
        let env = HostEnv::from_pairs([(VAR, "from-env-1234")]);
        let moved = input(Some("my-gw"), "My GW", "https://b.example", Some(KEY));
        let refused = save(&mut config, &store, &env, moved, |_| Ok(())).expect_err("refused");
        assert!(refused.contains(VAR), "{refused}");
        assert!(!refused.contains("from-env") && !refused.contains(KEY));
        assert_eq!(config.providers[0].base_url, "https://a.example/gw");
        assert_eq!(
            stored(&store).as_deref(),
            Some("https://a.example\nfake-key-1234")
        );
    }

    #[test]
    fn the_same_origin_keeps_the_key_and_another_one_is_not_shown() {
        let (mut config, store) = with_gateway();
        let same = input(
            Some("my-gw"),
            "Renamed",
            "https://A.example:443/v2",
            Some(""),
        );
        let saved = put(&mut config, &store, same).expect("same origin");
        assert_eq!(
            (saved.id.as_str(), saved.name.as_str()),
            ("my-gw", "Renamed")
        );
        assert!(view(&config, &store, &HostEnv::default(), &saved).stored);

        store
            .set(VAR, "https://other.example\nfake-key-1234")
            .expect("set");
        assert!(!view(&config, &store, &HostEnv::default(), &saved).stored);
        assert_eq!(keys::provider_key(&store, &saved), None);
    }

    #[test]
    fn a_failed_write_puts_back_the_key_and_the_list() {
        let (mut config, store) = with_gateway();
        let before = (config.providers.clone(), stored(&store));
        let env = HostEnv::default();
        let fail = |_: &AppConfig| Err("disk full".to_string());
        for change in [
            input(
                Some("my-gw"),
                "Other",
                "https://b.example",
                Some("fake-key-5678"),
            ),
            input(None, "Second", "https://c.example", Some(KEY)),
        ] {
            let failed = save(&mut config, &store, &env, change, fail);
            assert_eq!(failed, Err("disk full".into()));
        }
        assert_eq!(
            delete(&mut config, &store, &HostEnv::default(), "my-gw", fail),
            Err("disk full".into())
        );
        assert_eq!((config.providers.clone(), stored(&store)), before);
        assert_eq!(store.values.borrow().len(), 1);
    }

    #[test]
    fn ids_are_unique_and_names_are_not_shared() {
        let (mut config, store) = with_gateway();
        for (name, id) in [
            ("my gw!", "my-gw-2"),
            ("My_GW", "my-gw-3"),
            ("OpenAI", "openai-2"),
        ] {
            let new = input(None, name, "https://a.example", Some(KEY));
            assert_eq!(put(&mut config, &store, new).expect("save").id, id);
        }
        let taken = input(None, " my gw ", "https://a.example", Some(KEY));
        assert!(put(&mut config, &store, taken).is_err());
        let renamed = input(Some("my-gw-2"), "My GW", "https://a.example", None);
        assert!(put(&mut config, &store, renamed).is_err());
        assert_eq!(config.providers.len(), 4);
    }

    #[test]
    fn an_unknown_id_is_an_error() {
        let (mut config, store) = with_gateway();
        let unknown = input(Some("gone"), "Gone", "https://a.example", Some(KEY));
        assert!(put(&mut config, &store, unknown).is_err());
        assert!(delete(&mut config, &store, &HostEnv::default(), "gone", |_| Ok(())).is_err());
        assert!(delete_key(&config, &store, "gone").is_err());
        assert_eq!(config.providers.len(), 1);
    }

    #[test]
    fn a_provider_a_team_uses_is_not_deleted() {
        let (mut config, store) = with_gateway();
        let team: Team = serde_json::from_value(serde_json::json!({
            "schema": mandor_core::team::TEAM_SCHEMA,
            "id": "t1",
            "name": "Web",
            "main": { "cli": "claude", "auth": "subscription" },
            "helpers": [{
                "role": "reviewer",
                "cli": "claude",
                "auth": "api_key",
                "model": "m",
                "provider": "my-gw"
            }]
        }))
        .expect("team");
        config.upsert_team(team);
        let refused = delete(
            &mut config,
            &store,
            &HostEnv::default(),
            "my-gw",
            |_| Ok(()),
        )
        .expect_err("in use");
        assert!(refused.contains("Web"), "{refused}");
        assert!(stored(&store).is_some());
        let view = view(&config, &store, &HostEnv::default(), &config.providers[0]);
        assert_eq!(view.teams, ["Web"]);
        assert_eq!(view.clis, [CliId::Claude, CliId::Omp]);

        config.delete_team("t1");
        delete_key(&config, &store, "my-gw").expect("delete the key");
        assert!(stored(&store).is_none());
        delete(
            &mut config,
            &store,
            &HostEnv::default(),
            "my-gw",
            |_| Ok(()),
        )
        .expect("delete");
        assert!(config.providers.is_empty());
    }

    #[test]
    fn a_provider_with_a_key_in_the_environment_is_not_deleted() {
        let (mut config, store) = with_gateway();
        let env = HostEnv::from_pairs([(VAR, "from-env-1234")]);
        let refused = delete(&mut config, &store, &env, "my-gw", |_| Ok(())).expect_err("refused");
        assert!(
            refused.contains(VAR) && !refused.contains("from-env"),
            "{refused}"
        );
        assert_eq!(config.providers.len(), 1);
        assert!(stored(&store).is_some());
    }

    #[test]
    fn a_too_short_key_in_the_environment_is_refused() {
        let (mut config, store) = (AppConfig::default(), MemoryKeys::default());
        let env = HostEnv::from_pairs([(VAR, "zq9zq9z")]);
        let new = input(None, "My GW", "https://a.example", None);
        let refused = save(&mut config, &store, &env, new, |_| Ok(())).expect_err("refused");
        assert!(
            refused.contains(VAR) && !refused.contains("zq9"),
            "{refused}"
        );
        assert!(config.providers.is_empty());
    }

    /// Stores once, then fails.
    struct SetsOnce {
        keys: MemoryKeys,
        sets: std::cell::Cell<u32>,
    }

    impl KeyStore for SetsOnce {
        fn supported(&self) -> bool {
            true
        }

        fn get(&self, var: &str) -> Option<String> {
            self.keys.get(var)
        }

        fn set(&self, var: &str, value: &str) -> Result<(), String> {
            self.sets.set(self.sets.get() + 1);
            if self.sets.get() > 1 {
                return Err("store locked".into());
            }
            self.keys.set(var, value)
        }

        fn delete(&self, var: &str) -> Result<(), String> {
            self.keys.delete(var)
        }
    }

    #[test]
    fn a_failed_write_and_a_failed_restore_are_both_reported() {
        let (mut config, keys) = with_gateway();
        let store = SetsOnce {
            keys,
            sets: std::cell::Cell::new(0),
        };
        let change = input(Some("my-gw"), "My GW", "https://a.example", Some(KEY));
        let failed = save(&mut config, &store, &HostEnv::default(), change, |_| {
            Err("disk full".into())
        })
        .expect_err("both fail");
        assert!(
            failed.contains("disk full") && failed.contains("store locked"),
            "{failed}"
        );
        assert!(!failed.contains(KEY));
    }

    #[test]
    fn without_a_key_store_the_message_names_the_variable() {
        let mut config = AppConfig::default();
        let store = MemoryKeys {
            unsupported: true,
            ..MemoryKeys::default()
        };
        for key in [None, Some(KEY)] {
            let new = input(None, "My GW", "https://a.example", key);
            let refused = put(&mut config, &store, new).expect_err("refused");
            assert!(refused.contains(VAR) && !refused.contains(KEY), "{refused}");
        }
        assert!(config.providers.is_empty());
    }
}
