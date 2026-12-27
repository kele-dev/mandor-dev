//! The session run in the console this process is in. `mandor-terminal run` uses it, so the
//! CLI runs in the console of the helper and the window's terminal shows its output.

use std::process::Command;

#[cfg(windows)]
use tokio::signal::windows::{ctrl_break, ctrl_c};

use mandor_core::tr;

use crate::TermSpec;

/// Runs the session in the console this process is in, waits for it and returns its exit code.
pub fn run_here(spec: &TermSpec) -> Result<i32, String> {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args).current_dir(&spec.cwd).env_clear();
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    // Ctrl+C goes to every program of the console. The CLI handles it itself; without a
    // listener this process would end too and take the terminal with it. The listeners
    // stay alive until the session has ended.
    #[cfg(windows)]
    let _listeners = ctrl_c().and_then(|c| Ok((c, ctrl_break()?))).map_err(|e| {
        tr!(
            "cannot listen for Ctrl+C: {e}",
            "tidak bisa mendengar Ctrl+C: {e}"
        )
    })?;
    let status = cmd.status().map_err(|e| {
        tr!(
            "cannot start {}: {e}",
            "tidak bisa memulai {}: {e}",
            spec.program.display()
        )
    })?;
    // A program ended by a signal has no code on Unix.
    Ok(status.code().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// Ends with the code of `CODE` only when `here.txt` is in the folder and the test
    /// runner's `CARGO_MANIFEST_DIR` is not in the environment; otherwise ends with 1.
    #[cfg(windows)]
    const SCRIPT: &str =
        "if exist here.txt if not defined CARGO_MANIFEST_DIR exit /b %CODE% & exit /b 1";
    #[cfg(not(windows))]
    const SCRIPT: &str =
        r#"if [ -f here.txt ] && [ -z "$CARGO_MANIFEST_DIR" ]; then exit "$CODE"; fi; exit 1"#;

    fn shell_spec(cwd: &Path, program: PathBuf, args: Vec<String>, code: &str) -> TermSpec {
        #[cfg(windows)]
        let env = {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            vec![
                ("CODE".to_string(), code.to_string()),
                ("SystemRoot".to_string(), root),
            ]
        };
        #[cfg(not(windows))]
        let env = vec![("CODE".to_string(), code.to_string())];
        TermSpec {
            program,
            args,
            cwd: cwd.to_path_buf(),
            env,
            cols: 80,
            rows: 24,
        }
    }

    fn shell() -> (PathBuf, Vec<String>) {
        if cfg!(windows) {
            let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
            (
                PathBuf::from(root).join("System32").join("cmd.exe"),
                vec!["/D".into(), "/C".into(), SCRIPT.into()],
            )
        } else {
            (PathBuf::from("/bin/sh"), vec!["-c".into(), SCRIPT.into()])
        }
    }

    #[test]
    fn the_session_ends_with_its_own_code() {
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(dir.path().join("here.txt"), "").expect("write");
        let (program, args) = shell();
        let spec = shell_spec(dir.path(), program, args, "7");
        assert_eq!(run_here(&spec), Ok(7));
    }

    #[test]
    fn a_program_that_does_not_exist_is_named() {
        let dir = tempfile::tempdir().expect("tmp");
        let missing = dir.path().join("missing-program");
        let spec = shell_spec(dir.path(), missing.clone(), Vec::new(), "7");
        let err = run_here(&spec).expect_err("must fail");
        assert!(err.contains("missing-program"), "{err}");
    }
}
