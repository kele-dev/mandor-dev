//! Picking the API key for CLIs that talk to several providers (OpenCode, omp): the model
//! is given as `provider/model`, and only that provider's key is passed on. And what the
//! adapters share for the providers the user added.

use mandor_core::{AuthMode, CliId, ErrorKind, MandorError, Provider, TaskSpec};

use crate::HostEnv;

/// `(provider prefix, variable the CLI reads)`.
pub(crate) type KeyTable = &'static [(&'static str, &'static str)];

/// The variable Codex and omp are told to read the custom key from.
pub(crate) const CUSTOM_KEY_VAR: &str = "MANDOR_PROVIDER_KEY";

/// Shorter values are not redacted from the run folder.
const MIN_KEY: usize = 8;

/// The key for a custom provider: from the host, or the word `none` for one on this computer.
pub(crate) fn custom_key(provider: &Provider, host: &HostEnv) -> Result<String, MandorError> {
    let var = provider.key_var();
    match host.non_empty(&var) {
        Some(key) if key.len() >= MIN_KEY => Ok(key.to_string()),
        Some(_) => Err(MandorError::new(
            ErrorKind::Usage,
            format!("the key in {var} is shorter than {MIN_KEY} characters"),
        )),
        None if provider.is_local() => Ok("none".to_string()),
        None => Err(MandorError::new(
            ErrorKind::AuthMissing,
            format!(
                "the provider {} has no key: save it in Settings, or set {var}",
                provider.name
            ),
        )),
    }
}

/// What every adapter that can run `provider` checks, and the model to ask it for.
pub(crate) fn check_custom<'a>(
    spec: &'a TaskSpec,
    provider: &Provider,
    cli: CliId,
) -> Result<&'a str, MandorError> {
    let usage = |message: String| MandorError::new(ErrorKind::Usage, message);
    // Again here: the address becomes part of a command line.
    provider.validate()?;
    if !provider.api.runs_on(cli) {
        return Err(usage(format!(
            "{} cannot use the API format of the provider {}",
            cli.display_name(),
            provider.name
        )));
    }
    if spec.auth != AuthMode::ApiKey {
        return Err(usage("a custom provider only works with an API key".into()));
    }
    spec.model
        .as_deref()
        .ok_or_else(|| usage(format!("the provider {} needs a model", provider.name)))
}

/// For the CLIs that cannot use any custom provider.
pub(crate) fn refuse_custom(spec: &TaskSpec, cli: CliId) -> Result<(), MandorError> {
    match &spec.provider {
        None => Ok(()),
        Some(p) => Err(MandorError::new(
            ErrorKind::Usage,
            format!(
                "{} cannot use the custom provider {}",
                cli.display_name(),
                p.name
            ),
        )),
    }
}

/// The CLIs send even a request to this computer to the proxy, key included, unless
/// `NO_PROXY` names the host. Nothing for a remote address.
pub(crate) fn no_proxy(provider: &Provider, host: &HostEnv) -> Vec<(String, String)> {
    if !provider.is_local() {
        return Vec::new();
    }
    let mut local = vec!["localhost", "127.0.0.1", "::1"];
    let address = provider.host().unwrap_or_default();
    if !local.contains(&address.as_str()) {
        local.push(&address);
    }
    let local = local.join(",");
    [("NO_PROXY", "no_proxy"), ("no_proxy", "NO_PROXY")]
        .into_iter()
        .map(|(name, other)| {
            let value = match host.non_empty(name).or_else(|| host.non_empty(other)) {
                Some(own) => format!("{own},{local}"),
                None => local.clone(),
            };
            (name.to_string(), value)
        })
        .collect()
}

/// The provider part of `provider/model`.
fn provider_of(model: &str) -> Option<&str> {
    let (provider, rest) = model.split_once('/')?;
    (!provider.is_empty() && !rest.is_empty()).then_some(provider)
}

/// Finds the key variable for `model` and its value on the host. Never falls back to
/// another provider's key or to a saved login.
pub(crate) fn key_for(
    cli: CliId,
    model: Option<&str>,
    table: KeyTable,
    host: &HostEnv,
) -> Result<(String, String), MandorError> {
    let providers: Vec<&str> = table.iter().map(|(p, _)| *p).collect();
    let model = model.ok_or_else(|| {
        MandorError::new(
            ErrorKind::Usage,
            format!(
                "{} needs a model as provider/model ({}) so Mandor knows which API key to pass",
                cli.display_name(),
                providers.join(", ")
            ),
        )
    })?;
    let provider = provider_of(model).ok_or_else(|| {
        MandorError::new(
            ErrorKind::Usage,
            format!(
                "{}: model {model:?} must be written as provider/model ({})",
                cli.display_name(),
                providers.join(", ")
            ),
        )
    })?;
    let var = table
        .iter()
        .find(|(p, _)| *p == provider)
        .map(|(_, v)| *v)
        .ok_or_else(|| {
            MandorError::new(
                ErrorKind::Usage,
                format!(
                    "{}: provider {provider:?} is not supported yet; use one of {}",
                    cli.display_name(),
                    providers.join(", ")
                ),
            )
        })?;
    let key = host.non_empty(var).ok_or_else(|| {
        MandorError::new(
            ErrorKind::AuthMissing,
            format!(
                "{} worker with a {provider} model needs {var}; Mandor never uses a saved login for this CLI",
                cli.display_name()
            ),
        )
    })?;
    Ok((var.to_string(), key.to_string()))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mandor_core::{ProviderApi, TaskKind};

    use super::*;
    use crate::{BuildCtx, SpawnSpec, adapter_for, codex_app};

    /// What the host holds that a task with a custom provider must never see.
    const HOST_SECRETS: [(&str, &str); 5] = [
        ("ANTHROPIC_API_KEY", "host-anthropic"),
        ("OPENAI_API_KEY", "host-openai"),
        ("CODEX_API_KEY", "host-codex"),
        ("CLAUDE_CONFIG_DIR", "host-claude-dir"),
        ("CODEX_HOME", "host-codex-home"),
    ];

    fn provider(api: ProviderApi, url: &str) -> Provider {
        Provider {
            id: "gw".into(),
            name: "Gateway".into(),
            api,
            base_url: url.into(),
        }
    }

    fn spec(cli: CliId, provider: Provider) -> TaskSpec {
        let mut s = mandor_core::spec::test_spec(cli, TaskKind::Review);
        s.model = Some("m-1".into());
        s.budget_usd = Some(1.0);
        s.provider = Some(provider);
        s
    }

    fn build(spec: &TaskSpec, extra: &[(&str, &str)]) -> Result<SpawnSpec, MandorError> {
        let host = HostEnv::from_pairs(HOST_SECRETS.iter().chain(extra).copied());
        let built = adapter_for(spec.cli)?.build(spec, "hi", &BuildCtx::new(&host, Path::new("d")));
        if let Ok(sp) = &built {
            let all = format!(
                "{:?}{:?}{:?}",
                sp.args,
                sp.env,
                sp.files
                    .iter()
                    .map(|(p, b)| (p, String::from_utf8_lossy(b)))
                    .collect::<Vec<_>>()
            );
            for (_, value) in HOST_SECRETS {
                assert!(!all.contains(value), "{value} in {all}");
            }
        }
        built
    }

    fn isolated(name: &str) -> String {
        Path::new("d")
            .join("isolated")
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    fn env(sp: &SpawnSpec) -> Vec<(&str, &str)> {
        sp.env
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect()
    }

    const KEY: (&str, &str) = ("MANDOR_PROVIDER_GW_KEY", "custom-key-123");

    #[test]
    fn claude_with_a_provider() {
        let p = provider(ProviderApi::Anthropic, "https://a.example/gw");
        let sp = build(&spec(CliId::Claude, p), &[KEY]).expect("build");
        assert_eq!(
            sp.args,
            [
                "--bare",
                "-p",
                "--setting-sources",
                "user",
                "--output-format",
                "stream-json",
                "--verbose",
                "--permission-mode",
                "dontAsk",
                "--permission-prompts",
                "none",
                "--disallowedTools",
                "Edit,Write,NotebookEdit",
                "--model",
                "m-1",
            ]
        );
        let dir = isolated("claude-provider");
        assert_eq!(
            env(&sp),
            [
                ("ANTHROPIC_API_KEY", KEY.1),
                ("ANTHROPIC_BASE_URL", "https://a.example/gw"),
                ("CLAUDE_CONFIG_DIR", dir.as_str()),
                ("ANTHROPIC_DEFAULT_HAIKU_MODEL", "m-1"),
                ("ANTHROPIC_DEFAULT_SONNET_MODEL", "m-1"),
                ("ANTHROPIC_DEFAULT_OPUS_MODEL", "m-1"),
                ("ANTHROPIC_DEFAULT_FABLE_MODEL", "m-1"),
                ("CLAUDE_CODE_SUBAGENT_MODEL", "m-1"),
                ("CLAUDE_CODE_PROVIDER_MANAGED_BY_HOST", "1"),
                ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
                ("CLAUDE_CODE_DISABLE_EXPERIMENTAL_BETAS", "1"),
                ("MANDOR_DEPTH", "1"),
            ]
        );
        assert_eq!(sp.create_dirs, [std::path::PathBuf::from(dir)]);
        assert!(sp.files.is_empty());
    }

    #[test]
    fn codex_with_a_provider_uses_exec_even_with_the_app_server_on() {
        let p = provider(ProviderApi::OpenaiResponses, "https://a.example/v1");
        let s = spec(CliId::Codex, p);
        let flag = (codex_app::APP_SERVER_VAR, "1");
        let sp = build(&s, &[KEY, flag]).expect("build");
        let mut want = vec![
            "exec",
            "--json",
            "--sandbox",
            "read-only",
            "--skip-git-repo-check",
            "--ignore-user-config",
            "-c",
            "approval_policy='never'",
            "-c",
            "model_provider='mandor'",
            "-c",
            "model_providers.mandor.name='mandor'",
            "-c",
            "model_providers.mandor.base_url='https://a.example/v1'",
            "-c",
            "model_providers.mandor.env_key='MANDOR_PROVIDER_KEY'",
            "-c",
            "model_providers.mandor.wire_api='responses'",
            "-c",
            "model_providers.mandor.requires_openai_auth=false",
        ];
        if cfg!(windows) {
            want.extend(["-c", "windows.sandbox='unelevated'"]);
        }
        want.extend(["--model", "m-1", "-"]);
        assert_eq!(sp.args, want);
        let home = isolated("codex-provider");
        assert_eq!(
            env(&sp),
            [
                ("MANDOR_PROVIDER_KEY", KEY.1),
                ("CODEX_HOME", home.as_str()),
                ("MANDOR_DEPTH", "1"),
            ]
        );
        assert!(!sp.keep_stdin_open);

        let host = HostEnv::from_pairs([KEY, flag]);
        let ctx = BuildCtx::new(&host, Path::new("d"));
        let adapter = adapter_for(CliId::Codex).expect("adapter");
        let decoder = adapter.session_decoder(&s, "hi", &ctx).expect("decoder");
        assert!(!decoder.input_done());
        assert_eq!(sp.stdin, b"hi");
    }

    #[test]
    fn omp_with_a_provider() {
        let p = provider(ProviderApi::OpenaiChat, "https://a.example/v1");
        let s = spec(CliId::Omp, p.clone());
        let sp = build(&s, &[KEY]).expect("build");
        assert!(sp.args.windows(2).any(|w| w == ["--model", "mandor/m-1"]));
        let (path, bytes) = &sp.files[0];
        assert_eq!(path, &sp.create_dirs[0].join("models.yml"));
        let file: serde_json::Value = serde_json::from_slice(bytes).expect("json");
        assert_eq!(
            file,
            serde_json::json!({ "providers": { "mandor": {
                "baseUrl": "https://a.example/v1",
                "apiKey": "MANDOR_PROVIDER_KEY",
                "api": "openai-completions",
                "models": [{ "id": "m-1" }],
            } } })
        );
        let names: Vec<&str> = sp.env.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            [
                "MANDOR_PROVIDER_KEY",
                "PI_CODING_AGENT_DIR",
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME",
                "XDG_STATE_HOME",
                "XDG_CACHE_HOME",
                "MANDOR_DEPTH",
            ]
        );
        let folder = |s: &TaskSpec| {
            let dirs = build(s, &[KEY]).expect("build").create_dirs;
            dirs[0]
                .parent()
                .and_then(Path::file_name)
                .expect("folder")
                .to_string_lossy()
                .into_owned()
        };
        let first = folder(&s);
        assert!(first.starts_with("gw-") && first.len() == "gw-".len() + 16);
        assert_eq!(first, folder(&s));
        let mut other = s.clone();
        other.model = Some("m-2".into());
        assert_ne!(first, folder(&other));
    }

    fn all_three() -> [TaskSpec; 3] {
        let url = "http://127.0.0.5:9/v1";
        [
            spec(
                CliId::Claude,
                provider(ProviderApi::Anthropic, "http://127.0.0.5:9"),
            ),
            spec(CliId::Codex, provider(ProviderApi::OpenaiResponses, url)),
            spec(CliId::Omp, provider(ProviderApi::OpenaiChat, url)),
        ]
    }

    #[test]
    fn a_missing_key_is_auth_missing_unless_the_address_is_local() {
        for mut s in all_three() {
            let sp = build(&s, &[]).expect("local");
            assert!(
                sp.env
                    .iter()
                    .any(|(k, v)| k.ends_with("_KEY") && v == "none")
            );
            let p = s.provider.as_mut().expect("provider");
            p.base_url = "https://a.example".into();
            let e = build(&s, &[]).expect_err("remote");
            assert_eq!(e.kind, ErrorKind::AuthMissing, "{}", s.cli);
            assert!(
                e.message.contains("MANDOR_PROVIDER_GW_KEY"),
                "{}",
                e.message
            );
            let short = build(&s, &[(KEY.0, "abc")]).expect_err("short");
            assert_eq!(short.kind, ErrorKind::Usage);
        }
    }

    #[test]
    fn no_proxy_is_set_for_a_local_address_only() {
        for mut s in all_three() {
            for (host, want) in [
                (vec![KEY], "localhost,127.0.0.1,::1,127.0.0.5"),
                (
                    vec![KEY, ("NO_PROXY", "corp")],
                    "corp,localhost,127.0.0.1,::1,127.0.0.5",
                ),
            ] {
                let sp = build(&s, &host).expect("build");
                let values: Vec<&str> = sp
                    .env
                    .iter()
                    .filter(|(k, _)| k.eq_ignore_ascii_case("no_proxy"))
                    .map(|(_, v)| v.as_str())
                    .collect();
                assert!(
                    !values.is_empty() && values.iter().all(|v| *v == want),
                    "{values:?}"
                );
            }
            let p = s.provider.as_mut().expect("provider");
            p.base_url = "https://a.example".into();
            let sp = build(&s, &[KEY]).expect("remote");
            assert!(
                sp.env
                    .iter()
                    .all(|(k, _)| !k.eq_ignore_ascii_case("no_proxy"))
            );
        }
    }

    #[test]
    fn a_cli_that_cannot_use_the_provider_refuses() {
        for (cli, api) in [
            (CliId::Claude, ProviderApi::OpenaiChat),
            (CliId::Codex, ProviderApi::Anthropic),
            (CliId::Agy, ProviderApi::Anthropic),
            (CliId::Opencode, ProviderApi::OpenaiChat),
        ] {
            let e =
                build(&spec(cli, provider(api, "https://a.example")), &[KEY]).expect_err("refused");
            assert_eq!(e.kind, ErrorKind::Usage, "{cli}");
        }
    }

    const TABLE: KeyTable = &[
        ("anthropic", "ANTHROPIC_API_KEY"),
        ("openai", "OPENAI_API_KEY"),
    ];

    #[test]
    fn picks_only_the_model_providers_key() {
        let host = HostEnv::from_pairs([("ANTHROPIC_API_KEY", "a"), ("OPENAI_API_KEY", "o")]);
        let (var, key) = key_for(CliId::Opencode, Some("openai/gpt-x"), TABLE, &host).expect("key");
        assert_eq!((var.as_str(), key.as_str()), ("OPENAI_API_KEY", "o"));
    }

    #[test]
    fn errors_are_specific() {
        let host = HostEnv::from_pairs([("OPENAI_API_KEY", "o")]);
        let kind = |m: Option<&str>| key_for(CliId::Omp, m, TABLE, &host).unwrap_err().kind;
        assert_eq!(kind(None), ErrorKind::Usage);
        assert_eq!(kind(Some("sonnet")), ErrorKind::Usage);
        assert_eq!(kind(Some("/x")), ErrorKind::Usage);
        assert_eq!(kind(Some("mistral/large")), ErrorKind::Usage);
        assert_eq!(kind(Some("anthropic/sonnet")), ErrorKind::AuthMissing);
    }
}
