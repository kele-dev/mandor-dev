//! The check that a folder's own files name, such as `npm test`, for the question above the message
//! box. Nothing here runs: the user reads the command and decides.

use std::path::Path;

use serde::Serialize;

/// A `package.json` that is larger is not read.
const MAX_BYTES: u64 = 1024 * 1024;

/// The scripts that are looked for, the most telling one first.
const SCRIPTS: [&str; 3] = ["test", "check", "lint"];

/// A lock file, the program that it belongs to, and how that installs exactly what it names.
const LOCKS: [(&str, &str, &str); 6] = [
    ("package-lock.json", "npm", "npm ci"),
    ("npm-shrinkwrap.json", "npm", "npm ci"),
    ("pnpm-lock.yaml", "pnpm", "pnpm install --frozen-lockfile"),
    ("yarn.lock", "yarn", "yarn install"),
    ("bun.lock", "bun", "bun install"),
    ("bun.lockb", "bun", "bun install"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CheckIdea {
    /// The command for `/check`.
    pub check: String,
    /// The private copy starts without packages, so the check needs this first (`/setup`).
    pub setup: Option<String>,
    /// What the command starts, where the project's own file says it.
    pub about: Option<String>,
}

/// The check of the project in `dir`; `None` when its files name none.
pub(crate) fn idea(dir: &Path) -> Option<CheckIdea> {
    let plain = |file: &str, check: &str| {
        dir.join(file).is_file().then(|| CheckIdea {
            check: check.to_string(),
            setup: None,
            about: None,
        })
    };
    from_package(dir)
        .or_else(|| plain("Cargo.toml", "cargo test"))
        .or_else(|| plain("go.mod", "go test ./..."))
}

fn from_package(dir: &Path) -> Option<CheckIdea> {
    let path = dir.join("package.json");
    if std::fs::metadata(&path).ok()?.len() > MAX_BYTES {
        return None;
    }
    let package: serde_json::Value = serde_json::from_str(
        std::fs::read_to_string(&path)
            .ok()?
            .trim_start_matches('\u{feff}'),
    )
    .ok()?;
    let (name, script) = SCRIPTS.iter().find_map(|name| {
        let script = package.get("scripts")?.get(name)?.as_str()?.trim();
        ends(script).then_some((*name, script))
    })?;
    let lock = LOCKS.iter().find(|(file, ..)| dir.join(file).is_file());
    let program = lock.map_or("npm", |(_, program, _)| program);
    let needs_packages = ["dependencies", "devDependencies"].iter().any(|list| {
        package
            .get(list)
            .and_then(|l| l.as_object())
            .is_some_and(|l| !l.is_empty())
    });
    Some(CheckIdea {
        // `bun test` is a program of Bun's own, not the script.
        check: match (program, name) {
            ("npm", "test") => "npm test".to_string(),
            ("npm" | "bun", _) => format!("{program} run {name}"),
            _ => format!("{program} {name}"),
        },
        setup: needs_packages.then(|| {
            lock.map_or("npm install", |(.., install)| install)
                .to_string()
        }),
        about: Some(script.to_string()),
    })
}

/// Whether a script says something and comes to an end by itself.
fn ends(script: &str) -> bool {
    !script.is_empty()
        && !script.contains("no test specified")
        && !script
            .split(|c: char| c.is_whitespace() || c == '=')
            .any(|word| matches!(word, "watch" | "--watch" | "--watchAll" | "-w" | "--ui"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        dir
    }

    fn check(files: &[(&str, &str)]) -> Option<String> {
        idea(folder(files).path()).map(|i| i.check)
    }

    #[test]
    fn a_package_names_its_test_and_what_it_needs_first() {
        let package = r#"{"scripts":{"lint":"eslint .","test":"vitest run"},"devDependencies":{"vitest":"4"}}"#;
        let found = idea(folder(&[("package.json", package), ("package-lock.json", "{}")]).path());
        assert_eq!(
            found,
            Some(CheckIdea {
                check: "npm test".into(),
                setup: Some("npm ci".into()),
                about: Some("vitest run".into()),
            })
        );
        let found = idea(folder(&[("package.json", package), ("pnpm-lock.yaml", "")]).path());
        assert_eq!(found.map(|i| i.check), Some("pnpm test".into()));
        let found = idea(folder(&[("package.json", package), ("bun.lock", "")]).path());
        assert_eq!(found.map(|i| i.check), Some("bun run test".into()));
    }

    #[test]
    fn without_packages_nothing_is_installed() {
        let found =
            idea(folder(&[("package.json", r#"{"scripts":{"test":"node --test"}}"#)]).path());
        assert_eq!(found.and_then(|i| i.setup), None);
    }

    #[test]
    fn a_test_that_is_none_or_never_ends_gives_way_to_the_next_script() {
        for test in [
            r#"echo \"Error: no test specified\" && exit 1"#,
            "jest --watch",
            "vitest watch",
            "",
        ] {
            let both = format!(r#"{{"scripts":{{"test":"{test}","check":"tsc --noEmit"}}}}"#);
            assert_eq!(
                check(&[("package.json", &both)]),
                Some("npm run check".into()),
                "{test}"
            );
            let alone = format!(r#"{{"scripts":{{"test":"{test}"}}}}"#);
            assert_eq!(check(&[("package.json", &alone)]), None, "{test}");
        }
    }

    #[test]
    fn other_projects_have_their_own_command() {
        assert_eq!(check(&[("Cargo.toml", "")]), Some("cargo test".into()));
        assert_eq!(check(&[("go.mod", "")]), Some("go test ./...".into()));
        assert_eq!(
            check(&[("package.json", "not json"), ("Cargo.toml", "")]),
            Some("cargo test".into())
        );
        assert_eq!(check(&[("README.md", "")]), None);
    }
}
