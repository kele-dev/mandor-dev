//! Providers the user added themselves: an address, an API format and a name. The key is
//! never here; it is found by the variable name [`Provider::key_var`].

use std::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

use crate::error::{ErrorKind, MandorError};
use crate::spec::CliId;
use crate::tr;

/// Ids of the official providers and of Mandor, which a custom provider cannot take.
pub const RESERVED_IDS: [&str; 5] = ["anthropic", "openai", "google", "openrouter", "mandor"];

const MAX_ID: usize = 32;
const MAX_NAME: usize = 40;
const MAX_URL_BYTES: usize = 300;

const KEY_PREFIX: &str = "MANDOR_PROVIDER_";
const KEY_SUFFIX: &str = "_KEY";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderApi {
    Anthropic,
    OpenaiResponses,
    OpenaiChat,
}

impl ProviderApi {
    /// Whether `cli` can talk this format.
    pub fn runs_on(self, cli: CliId) -> bool {
        match cli {
            CliId::Claude => self == ProviderApi::Anthropic,
            CliId::Codex => self == ProviderApi::OpenaiResponses,
            CliId::Omp => true,
            CliId::Agy | CliId::Opencode => false,
        }
    }
}

/// A provider the user added. It never holds the key.
// No deny_unknown_fields: an unknown field must not cost the user the whole app.json.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub api: ProviderApi,
    pub base_url: String,
}

/// The parts of a base URL that matter here.
struct Url<'a> {
    https: bool,
    /// Lower case, without the brackets of IPv6.
    host: String,
    ipv6: bool,
    port: Option<u16>,
    path: &'a str,
}

impl Url<'_> {
    fn is_local(&self) -> bool {
        if self.ipv6 {
            self.host.parse::<Ipv6Addr>().is_ok_and(|a| a.is_loopback())
        } else {
            // `Ipv4Addr` reads only four full numbers, so `127.1` is not taken for local.
            self.host == "localhost" || self.host.parse::<Ipv4Addr>().is_ok_and(|a| a.is_loopback())
        }
    }
}

/// Parsed by hand: the crate takes no URL dependency, and only a narrow form is allowed.
fn parse(url: &str) -> Result<Url<'_>, &'static str> {
    let scheme_error = || {
        tr(
            "it must start with https://",
            "alamat harus diawali https://",
        )
    };
    let (scheme, rest) = url.split_once("://").ok_or_else(scheme_error)?;
    let https = scheme.eq_ignore_ascii_case("https");
    if !https && !scheme.eq_ignore_ascii_case("http") {
        return Err(scheme_error());
    }
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (host, port, ipv6) = if let Some(inner) = authority.strip_prefix('[') {
        let (host, after) = inner
            .split_once(']')
            .ok_or(tr("the [ has no matching ]", "[ tidak punya pasangan ]"))?;
        let address: Ipv6Addr = host.parse().map_err(|_| {
            tr(
                "only an IPv6 address can be written between [ and ]",
                "hanya alamat IPv6 yang boleh ditulis di antara [ dan ]",
            )
        })?;
        let port = match after.strip_prefix(':') {
            Some(port) => Some(port),
            None if after.is_empty() => None,
            None => return Err(tr("there is text after the ]", "ada teks setelah ]")),
        };
        (address.to_string(), port, true)
    } else {
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        if !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        {
            return Err(tr(
                "the host has a character that a host name cannot have",
                "host punya karakter yang tidak boleh ada di nama host",
            ));
        }
        (host.to_ascii_lowercase(), port, false)
    };
    if host.is_empty() {
        return Err(tr("the host is empty", "host kosong"));
    }
    let port = match port {
        None => None,
        Some(p) => Some(
            p.parse::<u16>()
                .ok()
                .filter(|n| *n != 0 && p.bytes().all(|b| b.is_ascii_digit()))
                .ok_or(tr(
                    "the port must be a number from 1 to 65535",
                    "port harus angka 1 sampai 65535",
                ))?,
        ),
    };
    if path.contains(['[', ']']) {
        return Err(tr(
            "[ and ] are only for an IPv6 host",
            "[ dan ] hanya untuk host IPv6",
        ));
    }
    if path.split('/').any(|segment| segment == "..") {
        return Err(tr(
            "the path must not have a .. part",
            "path tidak boleh punya bagian ..",
        ));
    }
    Ok(Url {
        https,
        host,
        ipv6,
        port,
        path,
    })
}

fn valid_id(id: &str) -> bool {
    id.len() <= MAX_ID
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && !id.ends_with('-')
        && !id.contains("--")
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Provider {
    /// The environment variable that holds this provider's key.
    pub fn key_var(&self) -> String {
        let id = self.id.to_ascii_uppercase().replace('-', "_");
        format!("{KEY_PREFIX}{id}{KEY_SUFFIX}")
    }

    /// True when the address is this computer.
    pub fn is_local(&self) -> bool {
        parse(&self.base_url).is_ok_and(|u| u.is_local())
    }

    /// The host of the address, lower case, IPv6 without brackets.
    pub fn host(&self) -> Option<String> {
        parse(&self.base_url).ok().map(|u| u.host)
    }

    /// Scheme, host and port, lower case, the default port left out.
    pub fn origin(&self) -> Option<String> {
        let u = parse(&self.base_url).ok()?;
        let (scheme, default) = if u.https {
            ("https", 443)
        } else {
            ("http", 80)
        };
        let host = if u.ipv6 {
            format!("[{}]", u.host)
        } else {
            u.host
        };
        Some(match u.port.filter(|p| *p != default) {
            Some(port) => format!("{scheme}://{host}:{port}"),
            None => format!("{scheme}://{host}"),
        })
    }

    /// The name and the address trimmed, without a trailing `/`.
    pub fn cleaned(mut self) -> Self {
        self.name = self.name.trim().to_string();
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        self
    }

    pub fn validate(&self) -> Result<(), MandorError> {
        let usage = |message: String| Err(MandorError::new(ErrorKind::Usage, message));
        if !valid_id(&self.id) {
            return usage(format!(
                "provider id {:?} must be 1 to {MAX_ID} characters of a-z, 0-9 and single -, \
                 starting with a letter",
                self.id
            ));
        }
        if RESERVED_IDS.contains(&self.id.as_str()) {
            return usage(format!("provider id {:?} is reserved", self.id));
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control)
        {
            return usage(tr!(
                "the provider name must be 1 to {MAX_NAME} characters without control characters",
                "nama provider harus 1 sampai {MAX_NAME} karakter tanpa karakter kontrol"
            ));
        }
        let url = self.base_url.as_str();
        if url.len() > MAX_URL_BYTES {
            return usage(tr!(
                "the base URL is longer than {MAX_URL_BYTES} bytes",
                "alamat lebih panjang dari {MAX_URL_BYTES} byte"
            ));
        }
        // The URL becomes part of a command-line argument, so no quote, space, %, user
        // name, query or shell character gets through.
        if !url
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_~:/[]".contains(c))
        {
            return usage(
                tr(
                    "the base URL may only have letters, digits and . - _ ~ : / [ ] \
                     (no user name, query, fragment or space)",
                    "alamat hanya boleh berisi huruf, angka dan . - _ ~ : / [ ] \
                     (tanpa nama pengguna, query, fragment atau spasi)",
                )
                .into(),
            );
        }
        let parsed = match parse(url) {
            Ok(parsed) => parsed,
            Err(why) => {
                return usage(tr!(
                    "the base URL is not usable: {why}",
                    "alamat tidak bisa dipakai: {why}"
                ));
            }
        };
        if !parsed.https && !parsed.is_local() {
            return usage(
                tr(
                    "the base URL must use https; http is only for this computer \
                     (localhost, 127.x.x.x, [::1])",
                    "alamat harus memakai https; http hanya untuk komputer ini \
                     (localhost, 127.x.x.x, [::1])",
                )
                .into(),
            );
        }
        let path = parsed.path.trim_end_matches('/').to_ascii_lowercase();
        for end in ["/messages", "/chat/completions", "/responses"] {
            if path.ends_with(end) {
                return usage(tr!(
                    "the base URL must not end with {end}; the CLI adds it",
                    "alamat tidak boleh diakhiri {end}; CLI menambahkannya sendiri"
                ));
            }
        }
        if self.api == ProviderApi::Anthropic && path.ends_with("/v1") {
            return usage(
                tr(
                    "the base URL must not end with /v1; the CLI adds /v1/messages",
                    "alamat tidak boleh diakhiri /v1; CLI menambahkan /v1/messages",
                )
                .into(),
            );
        }
        Ok(())
    }
}

/// An id made from a name: `My Gateway 2` is `my-gateway-2`. It starts with a letter and
/// leaves room for a `-2` ending; a name without letters gives `provider`.
pub fn provider_id(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if !id.is_empty() || c.is_ascii_alphabetic() {
                id.push(c.to_ascii_lowercase());
            }
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.truncate(MAX_ID - 3);
    let id = id.trim_end_matches('-');
    if id.is_empty() {
        "provider".into()
    } else {
        id.into()
    }
}

/// Whether a variable is the key of a custom provider. ASCII case is ignored.
pub fn is_provider_key_var(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    up.starts_with(KEY_PREFIX) && up.ends_with(KEY_SUFFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(api: ProviderApi, url: &str) -> Provider {
        Provider {
            id: "my-gw".into(),
            name: "My gateway".into(),
            api,
            base_url: url.into(),
        }
    }

    #[test]
    fn good_urls() {
        for url in [
            "https://llm.example.com",
            "https://LLM.Example.com:8443/gw/v1",
            "HTTPS://llm.example.com/a_b~c",
            "http://localhost:4000/v1",
            "http://LocalHost",
            "http://127.0.0.1:8799/gw",
            "http://127.9.8.7",
            "http://[::1]:11434/v1",
            "https://[2001:db8::1]/v1",
        ] {
            let p = provider(ProviderApi::OpenaiResponses, url);
            assert!(p.validate().is_ok(), "{url}: {:?}", p.validate());
        }
    }

    #[test]
    fn bad_urls() {
        let long = format!("https://a.example/{}", "x".repeat(300));
        for url in [
            "",
            "llm.example.com",
            "ftp://llm.example.com",
            "https://",
            "https:///v1",
            "http://llm.example.com",
            "http://localhost.evil.com",
            "http://127.0.0.1.evil.com",
            "http://127.1",
            "http://[2001:db8::1]",
            "https://user:pass@llm.example.com",
            "https://llm.example.com/%2e",
            "https://llm.example.com/a\"b",
            "https://llm.example.com/a'b",
            "https://llm.example.com/a&b",
            "https://llm.example.com/a b",
            "https://llm.example.com?k=1",
            "https://llm.example.com#x",
            "https://llm.example.com:0",
            "https://llm.example.com:65536",
            "https://llm.example.com:",
            "https://llm.example.com:8a",
            "https://llm.example.com/a/../b",
            "https://llm.example.com/[x]",
            "https://[llm.example.com]",
            "https://[::1",
            "https://[::1]x",
            "https://llm~x.example.com",
            "https://llm.example.com/v1/messages",
            "https://llm.example.com/v1/chat/completions",
            "https://llm.example.com/v1/responses/",
            long.as_str(),
        ] {
            let e = provider(ProviderApi::OpenaiChat, url)
                .validate()
                .expect_err(url);
            assert_eq!(e.kind, ErrorKind::Usage, "{url}");
        }
    }

    #[test]
    fn only_anthropic_refuses_v1() {
        let url = "https://llm.example.com/v1";
        assert!(provider(ProviderApi::Anthropic, url).validate().is_err());
        assert!(provider(ProviderApi::OpenaiChat, url).validate().is_ok());
    }

    #[test]
    fn ids_and_names() {
        let ok = provider(ProviderApi::Anthropic, "https://a.example");
        for bad in [
            "",
            "My",
            "1a",
            "-a",
            "a-",
            "a--b",
            "a_b",
            "openai",
            "mandor",
            &"a".repeat(33),
        ] {
            let p = Provider {
                id: bad.into(),
                ..ok.clone()
            };
            assert!(p.validate().is_err(), "{bad}");
        }
        for bad in ["", "  ", "a\nb", &"n".repeat(41)] {
            let p = Provider {
                name: bad.into(),
                ..ok.clone()
            };
            assert!(p.validate().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn origins() {
        let origin = |url| provider(ProviderApi::Anthropic, url).origin();
        for (url, want) in [
            ("https://LLM.Example.com:443/a", "https://llm.example.com"),
            (
                "https://llm.example.com:8443",
                "https://llm.example.com:8443",
            ),
            ("http://localhost:80/v1", "http://localhost"),
            ("http://[0:0::1]:5/x", "http://[::1]:5"),
        ] {
            assert_eq!(origin(url).as_deref(), Some(want), "{url}");
        }
        assert_eq!(origin("nonsense"), None);
    }

    #[test]
    fn key_variables() {
        let p = provider(ProviderApi::Anthropic, "https://a.example");
        assert_eq!(p.key_var(), "MANDOR_PROVIDER_MY_GW_KEY");
        assert!(is_provider_key_var(&p.key_var()));
        assert!(is_provider_key_var("mandor_provider_x_key"));
        assert!(!is_provider_key_var("OPENAI_API_KEY"));
        assert!(!is_provider_key_var("MANDOR_PROVIDER_X"));
    }

    #[test]
    fn ids_from_names() {
        for (name, id) in [
            ("My Gateway 2", "my-gateway-2"),
            ("  --LiteLLM (local)--", "litellm-local"),
            ("3M gateway", "m-gateway"),
            ("123", "provider"),
            ("", "provider"),
        ] {
            assert_eq!(provider_id(name), id, "{name:?}");
        }
        assert!(provider_id(&"ab ".repeat(30)).len() <= 29);
    }

    #[test]
    fn formats_per_cli() {
        use ProviderApi::{Anthropic, OpenaiChat, OpenaiResponses};
        for api in [Anthropic, OpenaiResponses, OpenaiChat] {
            assert_eq!(api.runs_on(CliId::Claude), api == Anthropic);
            assert_eq!(api.runs_on(CliId::Codex), api == OpenaiResponses);
            assert!(api.runs_on(CliId::Omp));
            assert!(!api.runs_on(CliId::Opencode));
            assert!(!api.runs_on(CliId::Agy));
        }
    }

    #[test]
    fn cleaned_and_unknown_fields() {
        let p: Provider = serde_json::from_str(
            r#"{"id":"a","name":" A ","api":"openai_chat","base_url":" https://a.example/v1/ ","new":1}"#,
        )
        .expect("an unknown field still loads");
        let p = p.cleaned();
        assert_eq!(
            (p.name.as_str(), p.base_url.as_str()),
            ("A", "https://a.example/v1")
        );
    }
}
