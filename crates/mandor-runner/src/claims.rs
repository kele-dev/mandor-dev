//! What the worker says it changed. The `files:` line of its result block is free text, so
//! a file that it names but that is not in the patch is reported only when it is surely a
//! path. In doubt, nothing is said.

use mandor_core::prompt::parse_result_block;
use mandor_core::tr;
use mandor_core::write::FileDiff;

use crate::safe::list;
use crate::worktree::Worktree;

/// The entries without the rest of a remark: the line was split at every comma, so
/// "a.rs (uses b.rs, c.rs)" gives an entry "c.rs)" that is not a claim.
fn outside_brackets(entries: &[String]) -> Vec<&str> {
    let mut depth = 0usize;
    let mut kept = Vec::new();
    for entry in entries {
        if depth == 0 {
            kept.push(entry.as_str());
        }
        for c in entry.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    kept
}

/// Warnings about files that the worker says it changed and that are not in its patch.
pub(crate) async fn warnings(
    answer: Option<&str>,
    wt: &Worktree,
    files: &[FileDiff],
) -> Vec<String> {
    let Some(block) = answer.and_then(parse_result_block) else {
        return vec![];
    };
    let root = wt.path.to_string_lossy().replace('\\', "/");
    let mut missing: Vec<(String, String)> = Vec::new();
    // A comma inside a remark in brackets splits it into entries that are not files.
    for entry in outside_brackets(&block.files) {
        let Some(path) = path_of(entry, &root) else {
            continue;
        };
        if files.iter().any(|f| same_file(&path, &f.path)) {
            continue;
        }
        let in_copy = if wt.worker_cwd().join(&path).exists() {
            Some(format!("{}{path}", wt.prefix))
        } else if wt.path.join(&path).exists() {
            Some(path.clone())
        } else {
            None
        };
        if in_copy.is_none() && !surely_path(&path) {
            continue;
        }
        // Git compares repository paths, so the name is taken from the copy's root.
        let repo_path = in_copy.unwrap_or_else(|| format!("{}{path}", wt.prefix));
        if missing.iter().all(|(p, _)| *p != path) {
            missing.push((path, repo_path));
        }
    }

    let mut unchanged = Vec::new();
    let mut ignored = Vec::new();
    for (path, repo_path) in missing {
        let args = vec![
            "check-ignore".into(),
            "-q".into(),
            "--".into(),
            repo_path.into(),
        ];
        // Exit 0 says git ignores it; 1 (not ignored) and errors are treated the same.
        let is_ignored =
            matches!(wt.git.run_os(&wt.path, args).await, Ok(out) if out.code == Some(0));
        if is_ignored {
            ignored.push(path);
        } else {
            unchanged.push(path);
        }
    }

    let mut out = Vec::new();
    if !unchanged.is_empty() {
        out.push(tr!(
            "the worker says it changed {}, but the patch has no change there",
            "agen bilang mengubah {}, tetapi tidak ada perubahan di sana",
            list(&unchanged)
        ));
    }
    if !ignored.is_empty() {
        out.push(tr!(
            "the worker says it changed {}, but git ignores that, so the change is not in the patch",
            "agen bilang mengubah {}, tetapi Git mengabaikan file itu, jadi perubahannya tidak ikut",
            list(&ignored)
        ));
    }
    out
}

/// The path that an entry of the `files:` line names, relative to the copy's root, or
/// `None` when it is not a path.
fn path_of(entry: &str, root: &str) -> Option<String> {
    let s = entry.split(" (").next().unwrap_or("").trim();
    let s = s.strip_prefix("- ").unwrap_or(s);
    let s = s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '*'));
    let s = s.replace('\\', "/");
    let s = match s.get(..root.len()) {
        Some(head) if head.eq_ignore_ascii_case(root) => match s[root.len()..].strip_prefix('/') {
            Some(rest) => rest.to_string(),
            None => s.clone(),
        },
        _ => s.clone(),
    };
    let s = s.strip_prefix("./").unwrap_or(&s);
    let s = s.strip_suffix('/').unwrap_or(s);
    if s.is_empty() || s.contains(['*', '?', '{', '}', '<', '>', '|']) || s.contains("://") {
        return None;
    }
    Some(s.to_string())
}

/// Whether `entry` (relative to the task's folder, or absolute) names the changed file, or a
/// folder around it. Case does not count.
fn same_file(entry: &str, changed: &str) -> bool {
    let entry = entry.to_lowercase();
    let changed = changed.to_lowercase();
    entry == changed
        || changed.ends_with(&format!("/{entry}"))
        || entry.ends_with(&format!("/{changed}"))
        || changed.starts_with(&format!("{entry}/"))
        || changed.contains(&format!("/{entry}/"))
}

/// Whether a name that no changed file matches still looks like a file: no white space and
/// an extension of 1 to 10 letters or digits, with a letter in it.
fn surely_path(path: &str) -> bool {
    if path.contains(char::is_whitespace) {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, ext)) => {
            !stem.is_empty()
                && (1..=10).contains(&ext.len())
                && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                && ext.bytes().any(|b| b.is_ascii_alphabetic())
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "C:/data/wt/abc";

    #[test]
    fn path_of_cleans_an_entry() {
        let cases = [
            ("src/a.rs (edited)", Some("src/a.rs")),
            ("`src/a.rs`", Some("src/a.rs")),
            ("\"src/a.rs\"", Some("src/a.rs")),
            ("- src/a.rs", Some("src/a.rs")),
            ("src\\a.rs", Some("src/a.rs")),
            ("C:/data/wt/abc/src/a.rs", Some("src/a.rs")),
            ("c:\\DATA\\wt\\ABC\\src\\a.rs", Some("src/a.rs")),
            ("./src/a.rs", Some("src/a.rs")),
            ("src/docs/", Some("src/docs")),
            ("src/*.rs", None),
            ("src/{a,b}.rs", None),
            ("https://example.com/a.rs", None),
            ("", None),
            (" ` ", None),
        ];
        for (entry, want) in cases {
            assert_eq!(path_of(entry, ROOT).as_deref(), want, "{entry}");
        }
    }

    #[test]
    fn outside_brackets_skips_a_remark_split_over_commas() {
        let entries = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        let split = entries(&["src/a.rs (uses b.rs", "c.rs", "d.rs)", "src/e.rs"]);
        assert_eq!(
            outside_brackets(&split),
            vec!["src/a.rs (uses b.rs", "src/e.rs"]
        );
        let both = entries(&["app/(group)/page.tsx", "src/a.rs"]);
        assert_eq!(
            outside_brackets(&both),
            vec!["app/(group)/page.tsx", "src/a.rs"]
        );
        let open = entries(&["src/a.rs (uses b.rs", "c.rs", "d.rs", "src/e.rs"]);
        assert_eq!(outside_brackets(&open), vec!["src/a.rs (uses b.rs"]);
    }

    #[test]
    fn same_file_matches_a_file_or_a_folder_around_it() {
        let cases = [
            ("src/a.rs", "src/a.rs", true),
            ("SRC/A.rs", "src/a.rs", true),
            ("a.rs", "app/src/a.rs", true),
            ("/abs/app/src/a.rs", "app/src/a.rs", true),
            ("src", "src/a.rs", true),
            ("app", "app/src/a.rs", true),
            ("b.rs", "ab.rs", false),
            ("src/a", "src/ab/c.rs", false),
        ];
        for (entry, changed, want) in cases {
            assert_eq!(same_file(entry, changed), want, "{entry} / {changed}");
        }
    }
}
