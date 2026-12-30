//! Opens a file of a project in the user's code editor, at a line. Only programs of the list here
//! start, and a file is always handed to them as a name: Mandor never opens one by its type, which
//! would run a script.

use std::ffi::OsStr;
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
    /// Native executable preferred over `.cmd`/`.bat` shims on Windows.
    windows_exe: Option<&'static str>,
    /// Where it is on Windows when it is not on PATH: a variable, and the path below it.
    places: &'static [(&'static str, &'static str)],
    at: At,
}

const EDITORS: [Editor; 6] = [
    Editor {
        id: "vscode",
        name: "VS Code",
        program: "code",
        windows_exe: Some("Code.exe"),
        places: &[
            ("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"),
            ("ProgramFiles", r"Microsoft VS Code\Code.exe"),
        ],
        at: At::Goto,
    },
    Editor {
        id: "cursor",
        name: "Cursor",
        program: "cursor",
        windows_exe: Some("Cursor.exe"),
        places: &[("LOCALAPPDATA", r"Programs\cursor\Cursor.exe")],
        at: At::Goto,
    },
    Editor {
        id: "windsurf",
        name: "Windsurf",
        program: "windsurf",
        windows_exe: Some("Windsurf.exe"),
        places: &[("LOCALAPPDATA", r"Programs\Windsurf\Windsurf.exe")],
        at: At::Goto,
    },
    Editor {
        id: "zed",
        name: "Zed",
        program: "zed",
        windows_exe: None,
        places: &[],
        at: At::Colon,
    },
    Editor {
        id: "sublime",
        name: "Sublime Text",
        program: "subl",
        windows_exe: Some("subl.exe"),
        places: &[("ProgramFiles", r"Sublime Text\subl.exe")],
        at: At::Colon,
    },
    Editor {
        id: "notepad++",
        name: "Notepad++",
        program: "notepad++",
        windows_exe: Some("notepad++.exe"),
        places: &[("ProgramFiles", r"Notepad++\notepad++.exe")],
        at: At::Number,
    },
];

impl Editor {
    fn find(&self) -> Option<PathBuf> {
        // Search absolute PATH entries only, never the current folder or temp_dir.
        find_in_path(
            self.program,
            std::env::var_os("PATH").as_deref(),
            std::env::var_os("PATHEXT").as_deref(),
        )
        .map(|found| prefer_native_exe(found, self.windows_exe))
        .or_else(|| {
            self.places.iter().find_map(|(var, below)| {
                let found = PathBuf::from(std::env::var_os(var)?).join(below);
                found.is_file().then_some(found)
            })
        })
    }
}

/// Finds `program` in absolute directories from `path_var`.
/// On Windows, `.exe` is checked before `.cmd`/`.bat` shims in each directory.
fn find_in_path(
    program: &str,
    path_var: Option<&OsStr>,
    pathext: Option<&OsStr>,
) -> Option<PathBuf> {
    let path_var = path_var?;
    #[cfg(windows)]
    let exts = windows_extensions(pathext);
    #[cfg(not(windows))]
    let _ = pathext;

    for dir in std::env::split_paths(path_var) {
        if !dir.is_absolute() {
            continue;
        }
        #[cfg(windows)]
        {
            if Path::new(program).extension().is_some() {
                let candidate = dir.join(program);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            for ext in &exts {
                let candidate = dir.join(format!("{program}{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let candidate = dir.join(program);
            if candidate
                .metadata()
                .is_ok_and(|m| m.is_file() && (m.permissions().mode() & 0o111 != 0))
            {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(windows)]
fn windows_extensions(pathext: Option<&OsStr>) -> Vec<String> {
    let raw = pathext
        .and_then(OsStr::to_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(".COM;.EXE;.BAT;.CMD");
    let mut exe = Vec::new();
    let mut other = Vec::new();
    let mut batch = Vec::new();
    for ext in raw.split(';').map(str::trim).filter(|e| e.starts_with('.')) {
        if ext.eq_ignore_ascii_case(".exe") {
            exe.push(ext.to_owned());
        } else if ext.eq_ignore_ascii_case(".cmd") || ext.eq_ignore_ascii_case(".bat") {
            batch.push(ext.to_owned());
        } else {
            other.push(ext.to_owned());
        }
    }
    exe.extend(other);
    exe.extend(batch);
    exe
}

/// Upgrades a `.cmd`/`.bat` shim to the editor's native `.exe` within three parent directories.
fn prefer_native_exe(found: PathBuf, exe_name: Option<&str>) -> PathBuf {
    let Some(exe) = exe_name else {
        return found;
    };
    let is_batch = found
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    if !is_batch {
        return found;
    }
    found
        .parent()
        .and_then(|parent| {
            parent
                .ancestors()
                .skip(1)
                .take(3)
                .map(|ancestor| ancestor.join(exe))
                .find(|candidate| candidate.is_file())
        })
        .unwrap_or(found)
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
        // Closing the process handle on Windows does not stop the editor or leave zombies.
        let _child = cmd.spawn().map_err(|e| {
            tr!(
                "{} could not be started: {e}",
                "{} tidak bisa dijalankan: {e}",
                editor.name
            )
        })?;
    }
    #[cfg(not(windows))]
    {
        let mut cmd = tokio::process::Command::from(cmd);
        let mut child = cmd.spawn().map_err(|e| {
            tr!(
                "{} could not be started: {e}",
                "{} tidak bisa dijalankan: {e}",
                editor.name
            )
        })?;
        tauri::async_runtime::spawn(async move {
            let _ = child.wait().await;
        });
    }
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

    #[test]
    fn find_in_path_ignores_relative_dirs_and_prefers_exe() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let rel = OsStr::new(".");
        assert_eq!(find_in_path("code", Some(rel), None), None);

        #[cfg(windows)]
        {
            let cmd = bin.join("code.cmd");
            let exe = bin.join("code.exe");
            std::fs::write(&cmd, "").unwrap();
            std::fs::write(&exe, "").unwrap();
            let path = std::env::join_paths([Path::new("."), bin.as_path()]).unwrap();
            let found = find_in_path("code", Some(&path), Some(OsStr::new(".CMD;.EXE"))).unwrap();
            assert_eq!(found.parent(), Some(bin.as_path()));
            assert!(
                found
                    .extension()
                    .and_then(OsStr::to_str)
                    .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            );
            assert!(found.exists());
            let _ = exe;
        }
    }

    #[test]
    fn prefer_native_exe_upgrades_batch_shims_only_when_exe_exists() {
        let dir = tempfile::tempdir().unwrap();
        let vscode_shim = dir.path().join("vscode").join("bin").join("code.cmd");
        let vscode_exe = dir.path().join("vscode").join("Code.exe");
        std::fs::create_dir_all(vscode_shim.parent().unwrap()).unwrap();
        std::fs::write(&vscode_shim, "").unwrap();
        std::fs::write(&vscode_exe, "").unwrap();
        assert_eq!(
            prefer_native_exe(vscode_shim.clone(), Some("Code.exe")),
            vscode_exe
        );

        let cursor_shim = dir
            .path()
            .join("cursor")
            .join("resources")
            .join("app")
            .join("bin")
            .join("cursor.cmd");
        let cursor_exe = dir.path().join("cursor").join("Cursor.exe");
        std::fs::create_dir_all(cursor_shim.parent().unwrap()).unwrap();
        std::fs::write(&cursor_shim, "").unwrap();
        std::fs::write(&cursor_exe, "").unwrap();
        assert_eq!(
            prefer_native_exe(cursor_shim, Some("Cursor.exe")),
            cursor_exe
        );

        let missing_exe_shim = dir.path().join("other").join("bin").join("code.bat");
        std::fs::create_dir_all(missing_exe_shim.parent().unwrap()).unwrap();
        std::fs::write(&missing_exe_shim, "").unwrap();
        assert_eq!(
            prefer_native_exe(missing_exe_shim.clone(), Some("Code.exe")),
            missing_exe_shim
        );
        assert_eq!(
            prefer_native_exe(vscode_exe.clone(), Some("Code.exe")),
            vscode_exe
        );
    }

    #[test]
    fn args_keep_batch_metacharacters_intact() {
        let path = Path::new("src/a&b (1).ts");
        assert_eq!(args(At::Goto, path, Some(7)), ["-g", "src/a&b (1).ts:7"]);
    }
}
