//! Opens a file of a project in the user's code editor, at a line. Only programs of the list here
//! start, and a file is always handed to them as a name: Mandor never opens one by its type, which
//! would run a script.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use mandor_core::tr;
use serde::Serialize;

/// How an editor takes a file and a line.
#[derive(Debug, Clone, Copy)]
enum At {
    /// `-g file:line`
    Goto,
    /// `file:line`
    Colon,
    /// `-n12 file`
    Number,
}

struct Editor {
    id: &'static str,
    name: &'static str,
    /// The command its installer puts on PATH.
    program: &'static str,
    /// Where it is on Windows when it is not on PATH: a variable, and the path below it.
    place: Option<(&'static str, &'static str)>,
    at: At,
}

const EDITORS: [Editor; 6] = [
    Editor {
        id: "vscode",
        name: "VS Code",
        program: "code",
        place: Some(("LOCALAPPDATA", r"Programs\Microsoft VS Code\bin\code.cmd")),
        at: At::Goto,
    },
    Editor {
        id: "cursor",
        name: "Cursor",
        program: "cursor",
        place: None,
        at: At::Goto,
    },
    Editor {
        id: "windsurf",
        name: "Windsurf",
        program: "windsurf",
        place: None,
        at: At::Goto,
    },
    Editor {
        id: "zed",
        name: "Zed",
        program: "zed",
        place: None,
        at: At::Colon,
    },
    Editor {
        id: "sublime",
        name: "Sublime Text",
        program: "subl",
        place: Some(("ProgramFiles", r"Sublime Text\subl.exe")),
        at: At::Colon,
    },
    Editor {
        id: "notepad++",
        name: "Notepad++",
        program: "notepad++",
        place: Some(("ProgramFiles", r"Notepad++\notepad++.exe")),
        at: At::Number,
    },
];

impl Editor {
    fn find(&self) -> Option<PathBuf> {
        // Never from the folder of a project: only from PATH.
        let path = std::env::var("PATH").ok();
        mandor_proc::resolve_program(self.program, path.as_deref(), &std::env::temp_dir()).or_else(
            || {
                let (var, below) = self.place?;
                let found = PathBuf::from(std::env::var_os(var)?).join(below);
                found.is_file().then_some(found)
            },
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct FoundEditor {
    id: &'static str,
    name: &'static str,
}

/// The editors of this computer, the best known first.
#[tauri::command(async)]
pub(crate) fn editors() -> Vec<FoundEditor> {
    EDITORS
        .iter()
        .filter(|e| e.find().is_some())
        .map(|e| FoundEditor {
            id: e.id,
            name: e.name,
        })
        .collect()
}

/// Opens `file` of the project in `editor`, at `line` when it is known.
#[tauri::command(async)]
pub(crate) fn open_in_editor(
    state: tauri::State<'_, crate::AppState>,
    project: String,
    file: String,
    line: Option<u32>,
    editor: String,
) -> Result<(), String> {
    let folder = state
        .config()
        .project(&project)
        .map(|p| PathBuf::from(&p.path))
        .ok_or_else(crate::commands::folder_gone)?;
    let path = file_of(&folder, &file).ok_or_else(|| {
        tr!(
            "{file} is not in this folder right now",
            "{file} sedang tidak ada di folder ini"
        )
    })?;
    let editor = EDITORS.iter().find(|e| e.id == editor);
    let (editor, program) = editor.and_then(|e| Some((e, e.find()?))).ok_or_else(|| {
        tr!(
            "That editor is not on this computer any more. Choose another one in Settings",
            "Editor itu sudah tidak ada di komputer ini. Pilih yang lain di Pengaturan"
        )
    })?;
    let mut cmd = Command::new(program);
    cmd.args(args(editor.at, &path, line))
        .current_dir(&folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        // The command of an editor is often a script, which would show a console window.
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| {
        tr!(
            "{} could not be started: {e}",
            "{} tidak bisa dijalankan: {e}",
            editor.name
        )
    })?;
    // It ends by itself, when its window took the file or when it is closed.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// The file that `name` means: below the folder, or named from the repository above it, as Git
/// does. `None` when there is none, or when it is outside of the folder.
fn file_of(folder: &Path, name: &str) -> Option<PathBuf> {
    // `join` would go to it alone.
    if Path::new(name).has_root() || name.contains(':') {
        return None;
    }
    let root = folder.canonicalize().ok()?;
    folder.ancestors().find_map(|above| {
        let path = above.join(name).canonicalize().ok()?;
        (path.is_file() && path.starts_with(&root)).then(|| plain(&path))
    })
}

/// Without the `\\?\` that Windows puts before a full path: editors do not know it.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

fn args(at: At, path: &Path, line: Option<u32>) -> Vec<String> {
    let file = path.to_string_lossy().into_owned();
    match (at, line) {
        (At::Goto, Some(n)) => vec!["-g".into(), format!("{file}:{n}")],
        (At::Colon, Some(n)) => vec![format!("{file}:{n}")],
        (At::Number, Some(n)) => vec![format!("-n{n}"), file],
        (_, None) => vec![file],
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_files_of_the_folder_open() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("web");
        std::fs::create_dir_all(folder.join("src")).unwrap();
        std::fs::write(folder.join("src/a.js"), "").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "").unwrap();
        let real = plain(&folder.join("src/a.js").canonicalize().unwrap());
        assert_eq!(file_of(&folder, "src/a.js"), Some(real.clone()));
        // Git names the files of a folder inside a repository from the top.
        assert_eq!(file_of(&folder, "web/src/a.js"), Some(real.clone()));
        for name in [
            "../secret.txt",
            "secret.txt",
            "src",
            "src/gone.js",
            "",
            "C:\\Windows\\win.ini",
        ] {
            assert_eq!(file_of(&folder, name), None, "{name}");
        }
        assert_eq!(file_of(&folder, &real.to_string_lossy()), None);
    }

    #[test]
    fn each_editor_gets_the_line_in_its_own_way() {
        let path = Path::new("a b.js");
        assert_eq!(args(At::Goto, path, Some(3)), ["-g", "a b.js:3"]);
        assert_eq!(args(At::Colon, path, Some(3)), ["a b.js:3"]);
        assert_eq!(args(At::Number, path, Some(3)), ["-n3", "a b.js"]);
        assert_eq!(args(At::Goto, path, None), ["a b.js"]);
    }

    #[test]
    fn a_long_windows_path_is_shortened_for_the_editor() {
        assert_eq!(plain(Path::new(r"\\?\C:\a\b.js")), Path::new(r"C:\a\b.js"));
        assert_eq!(
            plain(Path::new(r"\\?\UNC\server\b.js")),
            Path::new(r"\\?\UNC\server\b.js")
        );
    }
}
