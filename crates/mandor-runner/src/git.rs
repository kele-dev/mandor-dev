//! Change detection for read-only tasks: `git status` before and after the run.
//!
//! This only detects changes; it never reverts them. A difference may also come from the
//! user or the main CLI editing at the same time, so it becomes a warning, not a failure.

use mandor_core::tr;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use mandor_adapters::HostEnv;

/// Longest time one `git status` may take before the check is skipped.
const GIT_TIMEOUT: Duration = Duration::from_secs(10);

/// Most paths named in the warning.
const MAX_LISTED: usize = 10;

/// A child that inherits Mandor's environment does not get the keys of custom providers.
pub(crate) fn drop_provider_keys(cmd: &mut tokio::process::Command) {
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(mandor_core::is_provider_key_var) {
            cmd.env_remove(&name);
        }
    }
}

/// `git status --porcelain -z` of `cwd`, or `None` when git is missing, `cwd` is not in
/// a repository, or git is too slow.
pub(crate) async fn status(host: &HostEnv, cwd: &Path) -> Option<Vec<u8>> {
    let git = mandor_proc::resolve_program("git", host.get("PATH"), cwd)?;
    let mut cmd = tokio::process::Command::new(git);
    // core.fsmonitor can name a program to run; a repository's own config must not make
    // Mandor run it.
    cmd.args([
        "-c",
        "core.fsmonitor=false",
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=all",
        "--ignore-submodules=all",
    ])
    .current_dir(cwd)
    .env("GIT_OPTIONAL_LOCKS", "0")
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    drop_provider_keys(&mut cmd);
    let out = tokio::time::timeout(GIT_TIMEOUT, mandor_proc::output(cmd))
        .await
        .ok()?
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// A warning when the two snapshots differ.
pub(crate) fn change_warning(before: &[u8], after: &[u8]) -> Option<String> {
    if before == after {
        return None;
    }
    let entries = |b: &[u8]| -> Vec<String> {
        b.split(|c| *c == 0)
            .filter(|e| !e.is_empty())
            .map(|e| String::from_utf8_lossy(e).into_owned())
            .collect()
    };
    let b = entries(before);
    let a = entries(after);
    let mut changed: Vec<String> = a
        .iter()
        .filter(|e| !b.contains(e))
        .chain(b.iter().filter(|e| !a.contains(e)))
        .map(|e| e.get(3..).unwrap_or(e).to_string())
        .collect();
    changed.sort();
    changed.dedup();
    let n = changed.len();
    let mut listed: Vec<String> = changed.into_iter().take(MAX_LISTED).collect();
    if n > MAX_LISTED {
        listed.push(tr!("and {} more", "dan {} lagi", n - MAX_LISTED));
    }
    Some(tr!(
        "files in the working directory changed during this read-only task ({}); \
         the worker, you or the main CLI may have changed them, and Mandor did not undo anything",
        "ada file di folder ini yang berubah selama tugas yang hanya membaca ({}). \
         Bisa agennya, kamu, atau agen utama yang mengubahnya, dan Mandor tidak mengurungkan apa pun",
        listed.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_status_gives_no_warning() {
        assert_eq!(change_warning(b" M a.rs\0", b" M a.rs\0"), None);
        assert_eq!(change_warning(b"", b""), None);
    }

    #[test]
    fn new_and_gone_entries_are_named() {
        let w = change_warning(b" M a.rs\0", b" M a.rs\0?? b.rs\0").expect("warning");
        assert!(w.contains("b.rs"), "{w}");
        assert!(!w.contains("a.rs"), "{w}");
        let w = change_warning(b" M a.rs\0", b"").expect("warning");
        assert!(w.contains("a.rs"), "{w}");
    }

    #[test]
    fn long_lists_are_cut() {
        let after: Vec<u8> = (0..15)
            .flat_map(|i| format!("?? f{i}.rs\0").into_bytes())
            .collect();
        let w = change_warning(b"", &after).expect("warning");
        assert!(w.contains("and 5 more"), "{w}");
    }

    #[tokio::test]
    async fn status_outside_a_repository_is_none() {
        let dir = tempfile::tempdir().expect("tempdir");
        let host = HostEnv::from_process();
        // A fresh temp folder is not inside a repository (unless TMPDIR is in one, in
        // which case git answers and the result is still a valid snapshot).
        let _ = status(&host, dir.path()).await;
        let empty = HostEnv::default();
        assert!(status(&empty, dir.path()).await.is_none());
    }
}
