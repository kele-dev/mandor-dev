//! Some of the files of a task's patch. The saved patch always stays whole; what is applied
//! or taken back is cut out of it, file by file.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use mandor_core::write::FileDiff;

use crate::PATCH_FILE;

/// The cut-out part, for git; made again each time.
const PART_FILE: &str = "part.patch";

/// The patch file that changes exactly `files`, of a task whose patch also changes `others`.
pub(crate) fn patch_file(
    run_dir: &Path,
    files: &[FileDiff],
    others: &[FileDiff],
) -> Result<PathBuf, String> {
    let whole = run_dir.join(PATCH_FILE);
    if others.is_empty() {
        return Ok(whole);
    }
    let bytes = fs::read(&whole).map_err(|e| format!("cannot read {}: {e}", whole.display()))?;
    let keep: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let known: HashSet<&str> = (files.iter().chain(others))
        .map(|f| f.path.as_str())
        .collect();
    let part = cut(&bytes, &keep, &known).ok_or("the patch does not split into its files")?;
    let path = run_dir.join(PART_FILE);
    fs::write(&path, part).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path)
}

/// The sections of `patch` for the paths in `keep`. `None` unless the patch holds exactly the
/// paths in `known`, so no file is ever applied or left out without a word.
fn cut(patch: &[u8], keep: &HashSet<&str>, known: &HashSet<&str>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for section in sections(patch)? {
        let header = section.split(|b| *b == b'\n').next()?;
        let path = path_of(header)?;
        if !known.contains(path.as_str()) {
            return None;
        }
        if keep.contains(path.as_str()) {
            out.extend_from_slice(section);
        }
        // A file that became a link has two sections: it goes away and comes back.
        *seen.entry(path).or_default() += 1;
    }
    (seen.len() == known.len()).then_some(out)
}

const START: &[u8] = b"diff --git ";

/// A section starts at a line `diff --git`. No line inside one can: those start with a space,
/// `+`, `-`, `\`, `@`, or are a header or base85 text without spaces.
fn sections(patch: &[u8]) -> Option<Vec<&[u8]>> {
    if !patch.starts_with(START) {
        return None;
    }
    let mut starts = vec![0];
    for (i, b) in patch.iter().enumerate() {
        if *b == b'\n'
            && patch
                .get(i + 1..)
                .is_some_and(|rest| rest.starts_with(START))
        {
            starts.push(i + 1);
        }
    }
    let ends = starts.iter().skip(1).copied().chain([patch.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(a, b)| patch.get(*a..b))
        .collect()
}

/// The path of `diff --git a/PATH b/PATH`. Without renames both are the same, so the middle of
/// the line parts them, whatever spaces the path has.
fn path_of(header: &[u8]) -> Option<String> {
    let names = header.strip_prefix(START)?;
    let half = names.len().checked_sub(1)? / 2;
    let (one, two) = (names.get(..half)?, names.get(half + 1..)?);
    if names.get(half) != Some(&b' ') {
        return None;
    }
    let bare = |name: &[u8], side: &[u8]| -> Option<Vec<u8>> {
        let name = match name.strip_prefix(b"\"") {
            Some(quoted) => unquote(quoted.strip_suffix(b"\"")?)?,
            None => name.to_vec(),
        };
        name.strip_prefix(side).map(<[u8]>::to_vec)
    };
    let path = bare(one, b"a/")?;
    (bare(two, b"b/")? == path).then(|| String::from_utf8_lossy(&path).into_owned())
}

/// Undoes git's C-style quoting of a name.
fn unquote(name: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = name.iter().copied();
    while let Some(b) = rest.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        out.push(match rest.next()? {
            b'a' => 7,
            b'b' => 8,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 11,
            b'f' => 12,
            b'r' => b'\r',
            c @ (b'"' | b'\\') => c,
            c @ b'0'..=b'3' => {
                let (d, e) = (rest.next()?, rest.next()?);
                let digit = |x: u8| (b'0'..=b'7').contains(&x).then(|| x - b'0');
                (c - b'0') * 64 + digit(d)? * 8 + digit(e)?
            }
            _ => return None,
        });
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const PATCH: &str = "diff --git a/a b.txt b/a b.txt\nindex 1..2 100644\n--- a/a b.txt\t\n+++ b/a b.txt\t\n@@ -1 +1 @@\n-x\n+diff --git a/no b/no\ndiff --git \"a/caf\\303\\251.txt\" \"b/caf\\303\\251.txt\"\nnew file mode 100644\n@@ -0,0 +1 @@\n+y\n";

    #[test]
    fn a_patch_splits_at_its_files_and_nowhere_else() {
        let known = HashSet::from(["a b.txt", "café.txt"]);
        let one = cut(PATCH.as_bytes(), &HashSet::from(["a b.txt"]), &known).unwrap();
        let two = cut(PATCH.as_bytes(), &HashSet::from(["café.txt"]), &known).unwrap();
        assert!(one.ends_with(b"+diff --git a/no b/no\n"));
        assert_eq!([one, two].concat(), PATCH.as_bytes());
    }

    #[test]
    fn a_patch_with_another_file_is_refused() {
        let keep = HashSet::from(["a b.txt"]);
        assert!(cut(PATCH.as_bytes(), &keep, &keep).is_none());
        let more = HashSet::from(["a b.txt", "café.txt", "gone.txt"]);
        assert!(cut(PATCH.as_bytes(), &keep, &more).is_none());
        assert!(cut(b"", &keep, &keep).is_none());
        assert!(cut(b"diff --git a/x b/y\n", &keep, &keep).is_none());
    }
}
