//! The files of a project folder, for `@` completion in the message box.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use mandor_core::scope;
use serde::Serialize;

use crate::worktree::{Git, looks_secret};
use crate::{Runner, dunce_canonicalize};

/// Punctuation the window takes off the end of an `@word`, so a path that ends with one
/// cannot reach a scope as it is.
const CUT_BY_THE_WINDOW: [char; 10] = [',', ';', ':', '!', '?', ')', ']', '"', '\'', '.'];

/// Why a dropped file is not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyNot {
    Missing,
    /// Not under the project folder, and not a picture.
    Outside,
    /// Git ignores it or does not know it, so `@` does not offer it either.
    Ignored,
    /// Its name is one that keys and passwords usually have, also when git knows it.
    Secret,
    /// Its name has a character that a scope does not support.
    Name,
}

/// What a dropped file is for a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dropped {
    pub name: String,
    /// Relative to the project folder, with `/`; a folder ends with `/`.
    pub path: Option<String>,
    /// The kept copy, when the file is a picture.
    pub image: Option<String>,
    pub why: Option<WhyNot>,
}

impl Runner {
    /// What each dropped file is for a message about `cwd`. Inside the folder it passes the
    /// same filter as `@`: only what git knows or would add. From outside only pictures count.
    pub async fn dropped(&self, cwd: &Path, files: &[PathBuf]) -> Vec<Dropped> {
        let root = dunce_canonicalize(cwd);
        let mut known: Option<HashSet<String>> = None;
        let mut out = Vec::new();
        for file in files {
            let name = file
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into());
            let mut found = Dropped {
                name,
                path: None,
                image: None,
                why: None,
            };
            // The real place counts: a link must not bring in what lies elsewhere as a project file.
            let Ok(real) = dunce_canonicalize(file) else {
                found.why = Some(WhyNot::Missing);
                out.push(found);
                continue;
            };
            let inside = root
                .as_ref()
                .ok()
                .and_then(|root| real.strip_prefix(root).ok());
            if let Some(rel) = inside {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if known.is_none() {
                    known = Some(self.known_paths(cwd).await);
                }
                let wanted = if real.is_dir() {
                    format!("{rel}/")
                } else {
                    rel
                };
                match known.iter().flatten().find(|path| same_path(path, &wanted)) {
                    None => found.why = Some(WhyNot::Ignored),
                    Some(path) if looks_secret(path) => found.why = Some(WhyNot::Secret),
                    Some(path) if !fits_in_quotes(path) => found.why = Some(WhyNot::Name),
                    Some(path) => found.path = Some(path.clone()),
                }
            }
            if found.why.is_none() && real.is_file() {
                found.image = self.keep_image_file(&real);
            }
            if inside.is_none() && found.image.is_none() {
                found.why = Some(WhyNot::Outside);
            }
            out.push(found);
        }
        out
    }

    /// Every file and folder of `cwd` that git knows or would add.
    async fn known_paths(&self, cwd: &Path) -> HashSet<String> {
        let raw = self.listed(cwd).await.unwrap_or_default();
        paths_of(&raw).into_iter().map(str::to_string).collect()
    }

    /// The output of `git ls-files -z` for the folder.
    async fn listed(&self, cwd: &Path) -> Option<Vec<u8>> {
        let data_dir = self.data_dir.as_ref()?;
        // The worktree git: a repository's own config cannot make it run a program.
        let git = Git::find(&self.host, cwd, data_dir).ok()?;
        let args = [
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ];
        let out = git.run(cwd, &args).await.ok()?;
        out.ok.then_some(out.stdout)
    }

    /// Files and folders under `cwd` that git does not ignore and that match `query`,
    /// relative to `cwd`, with `/`; a folder ends with `/`. At most `limit`. Empty when
    /// `cwd` is not in a repository or git fails.
    pub async fn project_files(&self, cwd: &Path, query: &str, limit: usize) -> Vec<String> {
        match self.listed(cwd).await {
            Some(raw) => rank(&raw, query, limit),
            None => vec![],
        }
    }
}

/// The files and their folders in the output of `git ls-files -z`.
fn paths_of(raw: &[u8]) -> HashSet<&str> {
    // A set, because git lists an unmerged file once per side.
    let mut paths = HashSet::new();
    for entry in raw.split(|b| *b == 0) {
        let Ok(path) = std::str::from_utf8(entry) else {
            continue;
        };
        paths.extend(path.match_indices('/').map(|(i, _)| &path[..=i]));
        if !path.is_empty() {
            paths.insert(path);
        }
    }
    paths
}

/// Windows and macOS keep the case of a name but do not tell names apart by it.
fn same_path(listed: &str, real: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        listed.to_lowercase() == real.to_lowercase()
    } else {
        listed == real
    }
}

/// True when `@"path"` in a message can name this path; the quotes take spaces and `@`.
fn fits_in_quotes(path: &str) -> bool {
    !path.contains(['"', '*', '?', '\r', '\n']) && scope::normalize(path).is_ok()
}

/// Picks and orders the matches from the output of `git ls-files -z`: first the names
/// that start with the query, then the names that contain it, then the paths that do;
/// shorter first, then by name. Case does not matter.
fn rank(raw: &[u8], query: &str, limit: usize) -> Vec<String> {
    let query = query.replace('\\', "/").to_lowercase();
    let mut found: Vec<(u8, usize, String, &str)> = paths_of(raw)
        .into_iter()
        .filter(|p| fits_a_scope(p))
        .filter_map(|path| {
            let lower = path.to_lowercase();
            let trimmed = lower.trim_end_matches('/');
            let name = trimmed.rsplit('/').next().unwrap_or(trimmed);
            let class = if name.starts_with(&query) {
                0
            } else if name.contains(&query) {
                1
            } else if lower.contains(&query) {
                2
            } else {
                return None;
            };
            Some((class, path.chars().count(), lower, path))
        })
        .collect();
    found.sort_unstable();
    found
        .into_iter()
        .take(limit)
        .map(|(.., path)| path.to_string())
        .collect()
}

/// True when `@path` in a message can become a scope that names this path.
fn fits_a_scope(path: &str) -> bool {
    !path.contains(|c: char| c.is_whitespace() || c == '@')
        && !path.ends_with(CUT_BY_THE_WINDOW)
        && scope::normalize(path).is_ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use mandor_adapters::HostEnv;

    use super::*;
    use crate::DATA_DIR_VAR;

    fn listed(paths: &[&str], query: &str) -> Vec<String> {
        let raw: Vec<u8> = paths
            .iter()
            .flat_map(|p| p.bytes().chain(std::iter::once(0)))
            .collect();
        rank(&raw, query, 20)
    }

    #[test]
    fn names_come_before_paths_and_shorter_before_longer() {
        let files = [
            "docs/app/notes.md",
            "src/my_app.rs",
            "src/application.rs",
            "src/App.svelte",
            "README.md",
        ];
        assert_eq!(
            listed(&files, "aPP"),
            [
                "docs/app/",
                "src/App.svelte",
                "src/application.rs",
                "src/my_app.rs",
                "docs/app/notes.md",
            ]
        );
        assert_eq!(listed(&["b.rs", "a.rs"], "rs"), ["a.rs", "b.rs"]);
    }

    #[test]
    fn folders_are_listed_and_each_path_once() {
        assert_eq!(
            listed(&["src/a/b.rs", "src/a/b.rs", "src/a/b.rs", "nested/"], ""),
            ["src/", "src/a/", "nested/", "src/a/b.rs"]
        );
        assert_eq!(listed(&["src/a/b.rs"], r"src\a\b"), ["src/a/b.rs"]);
        assert_eq!(listed(&["src/a/b.rs"], "zzz"), Vec::<String>::new());
    }

    #[test]
    fn paths_a_scope_cannot_hold_are_left_out() {
        let files = [
            "my file.txt",
            "a\tb.txt",
            "icon@2x.png",
            "src/[id]/page.ts",
            "src/{x}.ts",
            "copy(1)",
            "ok/(auth)/page.ts",
        ];
        assert_eq!(
            listed(&files, ""),
            ["ok/", "src/", "ok/(auth)/", "ok/(auth)/page.ts"]
        );
        assert_eq!(rank(b"bad\xff.rs\0good.rs\0", "", 20), ["good.rs"]);
    }

    #[test]
    fn the_list_stops_at_the_limit() {
        assert_eq!(rank(b"a\0b\0c\0", "", 2), ["a", "b"]);
    }

    #[tokio::test]
    async fn git_lists_new_files_but_not_ignored_ones_relative_to_the_folder() {
        let data = tempfile::tempdir().expect("tempdir");
        let repo = tempfile::tempdir().expect("tempdir");
        let mut host = HostEnv::from_process();
        host.set(DATA_DIR_VAR, data.path().to_string_lossy().into_owned());
        let runner = Runner::new(host);
        let sub = repo.path().join("app");
        std::fs::create_dir_all(sub.join("src")).expect("mkdir");
        std::fs::write(sub.join("src/new.rs"), "x").expect("write");
        std::fs::write(sub.join("skip.log"), "x").expect("write");
        std::fs::write(repo.path().join(".gitignore"), "*.log\n").expect("write");
        std::fs::write(repo.path().join("outside.rs"), "x").expect("write");
        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(repo.path())
            .status()
            .expect("git init");
        assert!(init.success());
        assert_eq!(
            runner.project_files(&sub, "", 20).await,
            ["src/", "src/new.rs"]
        );
    }

    #[tokio::test]
    async fn a_dropped_file_passes_the_filter_of_the_list_and_a_picture_may_come_from_outside() {
        let data = tempfile::tempdir().expect("tempdir");
        let repo = tempfile::tempdir().expect("tempdir");
        let other = tempfile::tempdir().expect("tempdir");
        let mut host = HostEnv::from_process();
        host.set(DATA_DIR_VAR, data.path().to_string_lossy().into_owned());
        let runner = Runner::new(host);
        let png = b"\x89PNG\r\n\x1a\nrest";
        std::fs::create_dir_all(repo.path().join("src")).expect("mkdir");
        for (name, bytes) in [
            (".gitignore", &b".env\n*.png\n!logo.png\n"[..]),
            (".env", b"API_KEY=1"),
            ("src/my file.rs", b"x"),
            ("src/[id].ts", b"x"),
            ("server.pem", b"x"),
            ("shot.png", png),
            ("logo.png", png),
        ] {
            std::fs::write(repo.path().join(name), bytes).expect("write");
        }
        std::fs::write(other.path().join("shot.png"), png).expect("write");
        std::fs::write(other.path().join("fake.png"), "API_KEY=1").expect("write");
        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(repo.path())
            .status()
            .expect("git init");
        assert!(init.success());

        let inside = |name: &str| repo.path().join(name);
        let files = [
            inside("src/my file.rs"),
            inside("src"),
            inside("logo.png"),
            inside(".env"),
            inside("shot.png"),
            inside("src/[id].ts"),
            inside("server.pem"),
            inside("gone.rs"),
            other.path().join("shot.png"),
            other.path().join("fake.png"),
            repo.path().to_path_buf(),
        ];
        let found = runner.dropped(repo.path(), &files).await;
        let seen: Vec<_> = found
            .iter()
            .map(|f| (f.path.as_deref(), f.image.is_some(), f.why))
            .collect();
        assert_eq!(
            seen,
            [
                (Some("src/my file.rs"), false, None),
                (Some("src/"), false, None),
                (Some("logo.png"), true, None),
                (None, false, Some(WhyNot::Ignored)),
                (None, false, Some(WhyNot::Ignored)),
                (None, false, Some(WhyNot::Name)),
                (None, false, Some(WhyNot::Secret)),
                (None, false, Some(WhyNot::Missing)),
                (None, true, None),
                (None, false, Some(WhyNot::Outside)),
                (None, false, Some(WhyNot::Ignored)),
            ]
        );
        let kept = found[8].image.as_deref().unwrap();
        assert_eq!(runner.kept_image(kept).unwrap(), png);
    }
}
