//! The host environment snapshot and the worker environment allowlist.
//!
//! A worker starts from an empty environment. It gets only the base variables a program
//! needs to run (paths, locale, temp folders, proxy settings), the variables its own CLI
//! needs, and `MANDOR_DEPTH=1`. Login tokens and other CLIs' keys are never passed.

use std::path::Path;
use std::sync::RwLock;

/// Folders with programs that are not in the PATH this process started with.
static FOUND: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// Adds folders to the end of the PATH of every later [`HostEnv::from_process`]. Those that do
/// not exist or are known already are left out. True when there was a new one.
pub fn add_program_folders(folders: impl IntoIterator<Item = String>) -> bool {
    let path = HostEnv::from_process();
    let mut known: Vec<String> = split_path(path.get("PATH").unwrap_or_default());
    let mut new = Vec::new();
    for folder in folders {
        let folder = folder.trim().to_string();
        if Path::new(&folder).is_absolute()
            && Path::new(&folder).is_dir()
            && !known.iter().any(|k| same_folder(k, &folder))
        {
            known.push(folder.clone());
            new.push(folder);
        }
    }
    let any = !new.is_empty();
    FOUND.write().unwrap_or_else(|e| e.into_inner()).extend(new);
    any
}

const PATH_SEPARATOR: char = if cfg!(windows) { ';' } else { ':' };

/// The folders of a PATH, without quotes.
pub fn split_path(path: &str) -> Vec<String> {
    path.split(PATH_SEPARATOR)
        .map(|f| f.trim().trim_matches('"').to_string())
        .filter(|f| !f.is_empty())
        .collect()
}

fn same_folder(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.trim_end_matches(['/', '\\']).to_string();
    names_equal(&plain(a), &plain(b))
}

/// A snapshot of Mandor's own environment, passed around explicitly so tests can
/// build one without touching the process environment.
#[derive(Debug, Clone, Default)]
pub struct HostEnv {
    vars: Vec<(String, String)>,
}

impl HostEnv {
    pub fn from_process() -> Self {
        let mut host = Self {
            vars: std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                .collect(),
        };
        let found = FOUND.read().unwrap_or_else(|e| e.into_inner());
        if !found.is_empty() {
            let mut path = host.get("PATH").unwrap_or_default().to_string();
            for folder in found.iter() {
                if !path.is_empty() {
                    path.push(PATH_SEPARATOR);
                }
                path.push_str(folder);
            }
            host.set("PATH", path);
        }
        host
    }

    pub fn from_pairs<I, K, V>(pairs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        Self {
            vars: pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }

    /// Looks up a variable. Names are case-insensitive on Windows, like the OS.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars
            .iter()
            .rev()
            .find(|(k, _)| names_equal(k, name))
            .map(|(_, v)| v.as_str())
    }

    /// The value if it is set and not empty.
    pub fn non_empty(&self, name: &str) -> Option<&str> {
        self.get(name).filter(|v| !v.trim().is_empty())
    }

    /// True for `1`, `true`, `yes` and any other non-empty value except `0`/`false`/`no`.
    pub fn flag(&self, name: &str) -> bool {
        match self.non_empty(name) {
            None => false,
            Some(v) => !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no"),
        }
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.vars.push((name.into(), value.into()));
    }

    pub fn remove(&mut self, name: &str) {
        self.vars.retain(|(k, _)| !names_equal(k, name));
    }

    /// Every variable, the last value of each name.
    pub fn vars(&self) -> Vec<(&str, &str)> {
        let mut out: Vec<(&str, &str)> = Vec::new();
        for (k, v) in &self.vars {
            out.retain(|(ok, _)| !names_equal(ok, k));
            out.push((k.as_str(), v.as_str()));
        }
        out
    }
}

fn names_equal(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// The environment of a program, which may hold an API key: `Debug` shows the names only.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct EnvVars(pub Vec<(String, String)>);

impl std::fmt::Debug for EnvVars {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(name, _)| name))
            .finish()
    }
}

/// Variables every worker gets when the host has them.
pub const BASE_ALLOW: &[&str] = &[
    // Unix
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "TMPDIR",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_STATE_HOME",
    "XDG_RUNTIME_DIR",
    // Windows
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "USERNAME",
    "APPDATA",
    "LOCALAPPDATA",
    "HOMEDRIVE",
    "HOMEPATH",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "CommonProgramFiles",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
    // Network and certificates, for machines behind a proxy
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "NO_PROXY",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
];

/// Variables that must never reach a worker, even if an adapter lists them by mistake.
pub const NEVER_PASS: &[&str] = &[
    "CLAUDE_CODE_OAUTH_TOKEN",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_OAUTH_TOKEN",
    "OMP_AUTH_BROKER_URL",
    "OMP_AUTH_BROKER_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
];

/// Marks a worker so a nested `mandor run` refuses to start.
pub const DEPTH_VAR: &str = "MANDOR_DEPTH";

/// Builds a worker environment: base allowlist + `extra_allow` copied from the host,
/// then `set` (already resolved values such as the API key), then `MANDOR_DEPTH=1`.
pub fn build_env(
    host: &HostEnv,
    extra_allow: &[&str],
    set: Vec<(String, String)>,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut push = |k: &str, v: &str| {
        if NEVER_PASS.iter().any(|n| names_equal(n, k)) {
            return;
        }
        out.retain(|(ek, _)| !names_equal(ek, k));
        out.push((k.to_string(), v.to_string()));
    };
    for name in BASE_ALLOW.iter().chain(extra_allow) {
        if let Some(v) = host.get(name) {
            push(name, v);
        }
    }
    for (k, v) in &set {
        push(k, v);
    }
    push(DEPTH_VAR, "1");
    out
}

/// The environment of the acceptance check (the user's own command, which may run code
/// the worker wrote): the host environment without login tokens, keys and secrets, plus
/// `MANDOR_DEPTH=1`. Build tools keep their own variables (for example `JAVA_HOME`).
pub fn build_check_env(host: &HostEnv) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = host
        .vars()
        .into_iter()
        .filter(|(k, v)| !is_secret_name(k) && !is_url_with_password(k, v))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    out.retain(|(k, _)| !names_equal(k, DEPTH_VAR));
    out.push((DEPTH_VAR.to_string(), "1".to_string()));
    out
}

/// Names that look like they hold a credential.
fn is_secret_name(name: &str) -> bool {
    if NEVER_PASS.iter().any(|n| names_equal(n, name)) {
        return true;
    }
    let up = name.to_ascii_uppercase();
    up.ends_with("_KEY")
        || up.ends_with("_KEYS")
        || up.contains("ACCESS_KEY")
        || up.contains("TOKEN")
        || up.contains("SECRET")
        || up.contains("PASSWORD")
        || up.contains("PASSWD")
        || up.contains("CREDENTIAL")
        || up.ends_with("_AUTH")
        || up.ends_with("_DSN")
        || up.ends_with("_PAT")
        || matches!(
            up.as_str(),
            "KUBECONFIG" | "SSH_AUTH_SOCK" | "DOCKER_AUTH_CONFIG"
        )
}

/// A `*_URL` or `*_URI` whose authority carries a user name or password (`scheme://user:pass@host`).
fn is_url_with_password(name: &str, value: &str) -> bool {
    let up = name.to_ascii_uppercase();
    if !(up.ends_with("_URL") || up.ends_with("_URI")) {
        return false;
    }
    let Some((_, rest)) = value.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.contains('@')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_found_later_go_to_the_end_of_path_once() {
        let dir = tempfile_dir("found-later");
        let new = dir.join("bin").to_string_lossy().into_owned();
        std::fs::create_dir_all(&new).expect("folder");
        let missing = dir.join("missing").to_string_lossy().into_owned();
        assert!(add_program_folders([
            new.clone(),
            format!("{new}/"),
            missing,
            "relative".into(),
            String::new()
        ]));
        assert!(!add_program_folders([new.clone()]), "known already");
        let host = HostEnv::from_process();
        let path = split_path(host.get("PATH").unwrap_or_default());
        assert_eq!(path.last(), Some(&new));
        assert_eq!(path.iter().filter(|f| **f == new).count(), 1);
        assert_eq!(
            split_path(std::env::var("PATH").unwrap_or_default().as_str()),
            path[..path.len() - 1],
            "what was there stays in front"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    fn tempfile_dir(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("mandor-{name}-{}", std::process::id()))
    }

    #[test]
    fn copies_only_allowed_names() {
        let host = HostEnv::from_pairs([
            ("PATH", "/bin"),
            ("HOME", "/home/k"),
            ("OPENAI_API_KEY", "sk-secret"),
            ("CLAUDE_CODE_OAUTH_TOKEN", "oauth-secret"),
            ("RANDOM_THING", "x"),
        ]);
        let env = build_env(&host, &[], vec![]);
        let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"PATH"));
        assert!(names.contains(&"HOME"));
        assert!(names.contains(&"MANDOR_DEPTH"));
        assert!(!names.contains(&"OPENAI_API_KEY"));
        assert!(!names.contains(&"CLAUDE_CODE_OAUTH_TOKEN"));
        assert!(!names.contains(&"RANDOM_THING"));
    }

    #[test]
    fn never_pass_wins_over_set() {
        let env = build_env(
            &HostEnv::default(),
            &["CLAUDE_CODE_OAUTH_TOKEN"],
            vec![("ANTHROPIC_AUTH_TOKEN".into(), "x".into())],
        );
        assert!(env.iter().all(|(k, _)| k != "ANTHROPIC_AUTH_TOKEN"));
        assert_eq!(env, vec![("MANDOR_DEPTH".to_string(), "1".to_string())]);
    }

    #[test]
    fn check_env_drops_secrets_and_keeps_tools() {
        let host = HostEnv::from_pairs([
            ("PATH", "/bin"),
            ("JAVA_HOME", "/jdk"),
            ("OPENAI_API_KEY", "sk"),
            ("ANTHROPIC_API_KEY", "sk"),
            ("GITHUB_TOKEN", "t"),
            ("CLAUDE_CODE_OAUTH_TOKEN", "o"),
            ("DB_PASSWORD", "p"),
            ("AWS_SECRET_ACCESS_KEY", "s"),
            ("MANDOR_DEPTH", "0"),
        ]);
        let env = build_check_env(&host);
        let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"PATH"));
        assert!(names.contains(&"JAVA_HOME"));
        for gone in [
            "OPENAI_API_KEY",
            "ANTHROPIC_API_KEY",
            "GITHUB_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "DB_PASSWORD",
            "AWS_SECRET_ACCESS_KEY",
        ] {
            assert!(!names.contains(&gone), "{gone}");
        }
        assert_eq!(
            env.last(),
            Some(&("MANDOR_DEPTH".to_string(), "1".to_string()))
        );
        assert_eq!(names.iter().filter(|n| **n == "MANDOR_DEPTH").count(), 1);
    }

    #[test]
    fn check_env_drops_more_credentials_but_keeps_plain_urls() {
        let host = HostEnv::from_pairs([
            ("PATH", "/bin"),
            ("AWS_ACCESS_KEY_ID", "AKIA"),
            ("DATABASE_URL", "postgres://u:p@db/x"),
            ("API_URL", "https://example.test/api"),
            ("KUBECONFIG", "/home/k/.kube/config"),
            ("SSH_AUTH_SOCK", "/tmp/ssh.sock"),
            ("DOCKER_AUTH_CONFIG", "{}"),
            ("NPM_PAT", "npm_x"),
            ("APP_DSN", "dsn"),
        ]);
        let env = build_check_env(&host);
        let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"PATH"));
        assert!(names.contains(&"API_URL"));
        for gone in [
            "AWS_ACCESS_KEY_ID",
            "DATABASE_URL",
            "KUBECONFIG",
            "SSH_AUTH_SOCK",
            "DOCKER_AUTH_CONFIG",
            "NPM_PAT",
            "APP_DSN",
        ] {
            assert!(!names.contains(&gone), "{gone}");
        }
    }

    #[test]
    fn check_env_drops_the_key_of_a_custom_provider() {
        let host = HostEnv::from_pairs([("MANDOR_PROVIDER_GW_KEY", "secret-key")]);
        let env = build_check_env(&host);
        assert!(env.iter().all(|(k, _)| k != "MANDOR_PROVIDER_GW_KEY"));
    }

    #[test]
    fn flag_values() {
        let host = HostEnv::from_pairs([("A", "true"), ("B", "false"), ("C", ""), ("D", "1")]);
        assert!(host.flag("A"));
        assert!(!host.flag("B"));
        assert!(!host.flag("C"));
        assert!(host.flag("D"));
        assert!(!host.flag("E"));
    }

    #[test]
    fn later_values_win() {
        let mut host = HostEnv::from_pairs([("X", "1")]);
        host.set("X", "2");
        assert_eq!(host.get("X"), Some("2"));
        host.remove("X");
        assert_eq!(host.get("X"), None);
    }
}
