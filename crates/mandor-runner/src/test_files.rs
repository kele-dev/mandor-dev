//! Which changed files are tests, judged by their names. Tests inside a source file, as in Rust,
//! are not seen.

use mandor_core::write::{ChangeKind, FileDiff};

use crate::safe::list;

/// The warning for a passed check whose patch changed or deleted a test that was there before.
/// Deleted tests come first. A new test file is not a change to an old one.
pub(crate) fn warning(files: &[FileDiff]) -> Option<String> {
    let (deleted, changed): (Vec<&FileDiff>, Vec<&FileDiff>) = files
        .iter()
        .filter(|f| f.change != ChangeKind::Added && is_test_file(&f.path))
        .partition(|f| f.change == ChangeKind::Deleted);
    let names: Vec<String> = deleted
        .iter()
        .map(|f| format!("{} (deleted)", f.path))
        .chain(changed.iter().map(|f| f.path.clone()))
        .collect();
    if names.is_empty() {
        return None;
    }
    Some(format!(
        "the check passed, but the worker also changed tests that were there before: {}; make sure they still check the same things",
        list(&names)
    ))
}

/// True when the path looks like a test file, by its folders and its name (`/` separated).
fn is_test_file(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let Some((name, folders)) = parts.split_last() else {
        return false;
    };
    if name.to_ascii_lowercase().ends_with(".md") {
        return false;
    }
    let test_folder = folders.iter().any(|folder| {
        let lower = folder.to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "test" | "tests" | "__tests__" | "spec" | "specs" | "e2e" | "__snapshots__"
        ) || lower.ends_with(".test")
            || lower.ends_with(".tests")
    });
    if test_folder || *name == "conftest.py" || name.ends_with(".snap") {
        return true;
    }
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) => stem,
        None => name,
    };
    if stem.ends_with("Test") || stem.ends_with("Tests") || stem.ends_with("Spec") {
        return true;
    }
    let words: Vec<String> = stem
        .split(['.', '_', '-'])
        .map(|word| word.to_ascii_lowercase())
        .collect();
    let is_marker = |word: &String| matches!(word.as_str(), "test" | "tests" | "spec" | "specs");
    words.first().is_some_and(is_marker) || words.last().is_some_and(is_marker)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, change: ChangeKind) -> FileDiff {
        FileDiff {
            path: path.into(),
            change,
            in_scope: true,
            additions: Some(1),
            deletions: Some(0),
        }
    }

    #[test]
    fn is_test_file_by_name() {
        for path in [
            "tests/a.rs",
            "tests.rs",
            "src/test/java/A.java",
            "App.Tests/Foo.cs",
            "ui/__snapshots__/a.snap",
            "test_foo.py",
            "foo_test.go",
            "foo.test.ts",
            "foo.spec.tsx",
            "FooTest.java",
            "FooTests.cs",
            "conftest.py",
        ] {
            assert!(is_test_file(path), "{path}");
        }
        for path in [
            "src/latest.rs",
            "src/contest.ts",
            "tests/README.md",
            "src/attestation.go",
            "src/Latest.java",
            "src/testing_tools/a.rs",
        ] {
            assert!(!is_test_file(path), "{path}");
        }
    }

    #[test]
    fn warning_names_changed_then_deleted_tests() {
        assert_eq!(warning(&[file("tests/new.rs", ChangeKind::Added)]), None);
        assert_eq!(warning(&[file("src/a.rs", ChangeKind::Modified)]), None);
        let files = [
            file("tests/a.rs", ChangeKind::Modified),
            file("tests/b.rs", ChangeKind::Deleted),
        ];
        assert_eq!(
            warning(&files).as_deref(),
            Some(
                "the check passed, but the worker also changed tests that were there before: tests/b.rs (deleted), tests/a.rs; make sure they still check the same things"
            )
        );
    }
}
