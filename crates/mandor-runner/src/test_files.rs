//! Which changed files are tests, judged by their names. Tests inside a source file, as in Rust,
//! are not seen.

use mandor_core::write::{ChangeKind, FileDiff};

use crate::safe::list;

/// The changed or deleted test files that were there before. Deleted ones come first. A new
/// test file is not a change to an old one.
pub(crate) fn old_tests(files: &[FileDiff]) -> Vec<&FileDiff> {
    let (deleted, changed): (Vec<&FileDiff>, Vec<&FileDiff>) = files
        .iter()
        .filter(|f| f.change != ChangeKind::Added && is_test_file(&f.path))
        .partition(|f| f.change == ChangeKind::Deleted);
    deleted.into_iter().chain(changed).collect()
}

/// The warning for a passed check whose patch changed or deleted old tests. `passes_with_old`
/// tells whether the check still passes with those tests back, when Mandor could run it.
pub(crate) fn warning(tests: &[&FileDiff], passes_with_old: Option<bool>) -> String {
    let names: Vec<String> = tests
        .iter()
        .map(|f| match f.change {
            ChangeKind::Deleted => format!("{} (deleted)", f.path),
            _ => f.path.clone(),
        })
        .collect();
    let end = match passes_with_old {
        Some(true) => "with the old tests the check passes too",
        Some(false) => "with the old tests the check fails, so look at what changed in them",
        None => "make sure they still check the same things",
    };
    format!(
        "the check passed, but the worker also changed tests that were there before: {}; {end}",
        list(&names)
    )
}

/// True when the path looks like a test file, by its folders and its name (`/` separated).
pub(crate) fn is_test_file(path: &str) -> bool {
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
    fn old_tests_skip_added_and_other_files() {
        assert!(old_tests(&[file("tests/new.rs", ChangeKind::Added)]).is_empty());
        assert!(old_tests(&[file("src/a.rs", ChangeKind::Modified)]).is_empty());
        let files = [
            file("tests/a.rs", ChangeKind::Modified),
            file("tests/b.rs", ChangeKind::Deleted),
        ];
        let paths: Vec<&str> = old_tests(&files).iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["tests/b.rs", "tests/a.rs"]);
    }

    #[test]
    fn warning_says_how_the_old_tests_went() {
        let files = [
            file("tests/a.rs", ChangeKind::Modified),
            file("tests/b.rs", ChangeKind::Deleted),
        ];
        let tests = old_tests(&files);
        let head = "the check passed, but the worker also changed tests that were there before: tests/b.rs (deleted), tests/a.rs; ";
        assert_eq!(
            warning(&tests, Some(true)),
            format!("{head}with the old tests the check passes too")
        );
        assert_eq!(
            warning(&tests, Some(false)),
            format!("{head}with the old tests the check fails, so look at what changed in them")
        );
        assert_eq!(
            warning(&tests, None),
            format!("{head}make sure they still check the same things")
        );
    }
}
