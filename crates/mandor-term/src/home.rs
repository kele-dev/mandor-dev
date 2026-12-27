//! The private herdr-core of Mandor: one core for this user's Mandor, in its own session,
//! so that the terminals outlive the window but never meet the user's own herdr.
//!
//! Everything it needs lives under `<data>/terminal`. The programs run from a copy in
//! `bin-<key>`, because an installer cannot overwrite a program that is running; the key
//! changes with the source files, so a new version gets a new folder. Every call to
//! `herdr-core.exe` goes through [`CoreHome::core_command`], which clears the environment
//! first: a core started with the variables of another session would end that session's
//! programs with `server stop`.

use std::collections::hash_map::DefaultHasher;
use std::fs::{self, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{Duration, Instant, UNIX_EPOCH};

use mandor_core::tr;
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::time::{sleep, timeout};

use crate::Link;

/// The version `app/scripts/terminal-runtime.mjs` fetches.
pub const CORE_VERSION: &str = "0.1.23";

/// The session name of Mandor's core; the user's own herdr uses another.
const SESSION: &str = "mandor";
/// Longest a `herdr-core.exe` call may take. Every call returns within a second, so a
/// longer one means it is stuck and its process is killed.
const CALL_LIMIT: Duration = Duration::from_secs(15);
/// How long a new core may take to answer after `server start`.
const CONNECT_LIMIT: Duration = Duration::from_secs(3);
const CONNECT_RETRY: Duration = Duration::from_millis(100);
/// The form of every pipe name Mandor makes. A name of another form is not ours: it is
/// treated as missing, so that a damaged file cannot block a start and a foreign name never
/// reaches a session that is not Mandor's.
const PIPE_PREFIX: &str = r"\\.\pipe\mandor-terminal-";
const PIPE_HEX_LEN: usize = 32;

/// The variables a `herdr-core.exe` call receives from Mandor's environment. Nothing else
/// is passed on: no API key, no token, nothing a program of the user may read by accident.
const INHERITED_ENV: &[&str] = &[
    "SystemRoot",
    "windir",
    "SystemDrive",
    "ComSpec",
    "PATHEXT",
    "PATH",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "LOCALAPPDATA",
    "APPDATA",
    "USERNAME",
    "ProgramData",
    "ProgramFiles",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
];

/// The four programs: the path in the install folder, and the path in `bin-<key>`. The
/// layout of the copy is the one herdr-core expects beside itself.
const PROGRAMS: [(&str, &str); 4] = [
    ("runtime/herdr-core.exe", "herdr-core.exe"),
    ("conpty.dll", "conpty/conpty.dll"),
    ("x64/OpenConsole.exe", "conpty/x64/OpenConsole.exe"),
    ("mandor-terminal.exe", "mandor-terminal.exe"),
];

/// The core of one Mandor data folder.
#[derive(Debug)]
pub struct CoreHome {
    dir: PathBuf,
    install: PathBuf,
    /// Held by `ensure`, `stop` and `stop_if_idle`, so that they never overlap.
    starting: Mutex<()>,
}

impl CoreHome {
    /// `data_dir` is Mandor's data folder; `install` is the folder of the installed programs.
    pub fn new(data_dir: &Path, install: &Path) -> Self {
        Self {
            dir: data_dir.join("terminal"),
            install: install.to_path_buf(),
            starting: Mutex::new(()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Whether the four source files are there. Only Windows runs the core, so elsewhere
    /// this is false and nothing is started.
    pub fn available(&self) -> bool {
        cfg!(windows)
            && PROGRAMS
                .iter()
                .all(|(src, _)| self.install.join(src).is_file())
    }

    /// Whether the program of a terminal still runs, also when no core answers: the helper
    /// starts each one and stays until it ends, and a running program refuses a write open.
    pub fn terminals_run(&self) -> bool {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return false;
        };
        entries.flatten().any(|entry| {
            let helper = entry.path().join("mandor-terminal.exe");
            helper.is_file() && OpenOptions::new().write(true).open(&helper).is_err()
        })
    }

    /// The folder `bin-<key>` with the copies of the programs, made when it is missing.
    /// The copy is a whole folder made beside the target and renamed: a start that is cut
    /// short leaves no half copy under the final name.
    pub fn programs(&self) -> io::Result<PathBuf> {
        let key = self.key()?;
        let target = self.dir.join(format!("bin-{key}"));
        let sizes = self.source_sizes()?;
        if intact(&target, &sizes) {
            return Ok(target);
        }
        fs::create_dir_all(&self.dir)?;
        let tmp = self.dir.join(format!("bin-{key}.{}.tmp", process::id()));
        let _ = fs::remove_dir_all(&tmp);
        for (src, rel) in PROGRAMS {
            let dst = tmp.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(self.install.join(src), &dst)?;
        }
        if !intact(&tmp, &sizes) {
            let _ = fs::remove_dir_all(&tmp);
            return Err(io::Error::other("the copy of the programs is incomplete"));
        }
        // A folder that is there but not whole (antivirus took a file) is filled again.
        let _ = fs::remove_dir_all(&target);
        match fs::rename(&tmp, &target) {
            Ok(()) => Ok(target),
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp);
                // Another start may have made the same folder in the meantime.
                if intact(&target, &sizes) {
                    Ok(target)
                } else {
                    Err(e)
                }
            }
        }
    }

    /// The core that answers on the name in `terminal/pipe`, if any. Never starts one.
    pub async fn running(&self) -> Option<Link> {
        let name = self.read_pipe()?;
        Link::connect(&name).await.ok()
    }

    /// A link to a core that runs: the one that answers when its version is
    /// [`CORE_VERSION`] or it has live terminals; an idle one of another version is stopped
    /// first. Otherwise a core is started on the name in `terminal/pipe`.
    pub async fn ensure(&self) -> Result<Link, String> {
        let _lock = self.starting.lock().await;
        if let Some(mut link) = self.running().await {
            if link.version == CORE_VERSION {
                return Ok(link);
            }
            let live = link.live().await.map_err(|e| e.message)?;
            if !live.is_empty() {
                return Ok(link);
            }
            drop(link);
            self.stop_running().await?;
        }
        let bin = self.prepare()?;
        let name = self.pipe_name()?;
        self.call(&bin.join("herdr-core.exe"), &name, &["server", "start"])
            .await?;
        let deadline = Instant::now() + CONNECT_LIMIT;
        loop {
            match Link::connect(&name).await {
                Ok(link) => return Ok(link),
                Err(e) if Instant::now() >= deadline => {
                    return Err(tr!(
                        "the terminal core does not answer: {}",
                        "core terminal tidak menjawab: {}",
                        e.message
                    ));
                }
                Err(_) => sleep(CONNECT_RETRY).await,
            }
        }
    }

    /// Stops the core when no terminal is live. Nothing happens when nobody answers.
    pub async fn stop_if_idle(&self) -> Result<(), String> {
        let _lock = self.starting.lock().await;
        let Some(mut link) = self.running().await else {
            return Ok(());
        };
        match link.live().await {
            Ok(live) if live.is_empty() => {}
            _ => return Ok(()),
        }
        drop(link);
        self.stop_running().await
    }

    /// Ends every terminal of this session and the core.
    pub async fn stop(&self) -> Result<(), String> {
        let _lock = self.starting.lock().await;
        self.stop_running().await
    }

    /// Without the lock: the callers hold it.
    async fn stop_running(&self) -> Result<(), String> {
        let Some(name) = self.read_pipe() else {
            return Ok(());
        };
        if Link::connect(&name).await.is_err() {
            // Nobody answers, but a holder may still keep the programs: a core started on the
            // same name takes them over before it is stopped. A failed start is an error here
            // and keeps the pipe file: `server stop` with no core running exits with 0, so it
            // would not show the failure, and the holder's programs would be lost with the name.
            let bin = self.prepare()?;
            self.call(&bin.join("herdr-core.exe"), &name, &["server", "start"])
                .await?;
        }
        // The install folder's program stops it: the copies are the ones that run.
        let install = self.install.join("runtime").join("herdr-core.exe");
        self.call(&install, &name, &["server", "stop"]).await?;
        let _ = fs::remove_file(self.dir.join("pipe"));
        Ok(())
    }

    /// The programs, the clean-up of older copies, and the config. Nothing runs yet.
    fn prepare(&self) -> Result<PathBuf, String> {
        let bin = self.programs().map_err(prep_err)?;
        self.clean(&bin);
        let config = self
            .dir
            .join("config")
            .join("herdr-core")
            .join("config.toml");
        write_whole(&config, b"notes = false\n").map_err(prep_err)?;
        Ok(bin)
    }

    /// Removes the other copies (and the unfinished ones) of the programs, but only those
    /// no process runs: a running program refuses the write that this checks. Renaming the
    /// folder would not tell, because Windows allows a rename of a running program's folder.
    fn clean(&self, keep: &Path) {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let is_copy = entry.file_name().to_string_lossy().starts_with("bin-");
            if is_copy && path != keep && exes_free(&path) {
                let _ = fs::remove_dir_all(&path);
            }
        }
    }

    /// The name in `terminal/pipe`, or a new one written there. A name stays after a crash:
    /// the holder of the programs is found by it.
    fn pipe_name(&self) -> Result<String, String> {
        if let Some(name) = self.read_pipe() {
            return Ok(name);
        }
        let name = new_pipe_name().map_err(prep_err)?;
        write_whole(&self.dir.join("pipe"), name.as_bytes()).map_err(prep_err)?;
        Ok(name)
    }

    /// The name in `terminal/pipe` when it has the form Mandor gives. A file damaged by a
    /// power cut or a name of another form counts as missing.
    fn read_pipe(&self) -> Option<String> {
        let text = fs::read_to_string(self.dir.join("pipe")).ok()?;
        let name = text.trim();
        let hex = name.strip_prefix(PIPE_PREFIX)?;
        let ours = hex.len() == PIPE_HEX_LEN && hex.bytes().all(|b| b.is_ascii_hexdigit());
        ours.then(|| name.to_string())
    }

    /// Runs one `herdr-core.exe` call. A failed call gives its stderr as the error.
    async fn call(&self, program: &Path, pipe: &str, args: &[&str]) -> Result<(), String> {
        let out = match timeout(CALL_LIMIT, self.core_command(program, pipe, args).output()).await {
            Ok(out) => out.map_err(prep_err)?,
            Err(_) => {
                return Err(tr(
                    "herdr-core did not answer in time",
                    "herdr-core tidak menjawab tepat waktu",
                )
                .into());
            }
        };
        if out.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            out.status.to_string()
        } else {
            stderr
        })
    }

    /// The one place that builds a `herdr-core.exe` command. The environment is cleared
    /// first, then only the Windows variables and the four of the private session are set.
    /// A call without them would reach the user's own herdr session.
    fn core_command(&self, program: &Path, pipe: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(program);
        cmd.args(args).env_clear().stdin(process::Stdio::null());
        for key in INHERITED_ENV {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.env("HC_SESSION", SESSION)
            .env("HC_SOCKET", pipe)
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            // No console window flashes up from a GUI app.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    fn source_sizes(&self) -> io::Result<Vec<u64>> {
        PROGRAMS
            .iter()
            .map(|(src, _)| fs::metadata(self.install.join(src)).map(|m| m.len()))
            .collect()
    }

    /// The key of the copy: the sizes and modification times (nanoseconds) of the four
    /// source files, in a fixed order. A new build of a file gives a new key.
    fn key(&self) -> io::Result<String> {
        let mut hasher = DefaultHasher::new();
        for (src, _) in PROGRAMS {
            let meta = fs::metadata(self.install.join(src))?;
            meta.len().hash(&mut hasher);
            let nanos = meta
                .modified()?
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            nanos.hash(&mut hasher);
        }
        Ok(format!("{:016x}", hasher.finish()))
    }
}

fn prep_err(e: io::Error) -> String {
    tr!(
        "cannot prepare the terminal core: {e}",
        "core terminal tidak bisa disiapkan: {e}"
    )
}

/// Whether the folder holds all four programs with the size of their source. Antivirus
/// may have taken one, so a folder that looks there is not enough.
fn intact(dir: &Path, sizes: &[u64]) -> bool {
    PROGRAMS
        .iter()
        .zip(sizes)
        .all(|((_, rel), size)| fs::metadata(dir.join(rel)).is_ok_and(|m| m.len() == *size))
}

/// Whether no `.exe` under `dir` is held by a running program: a write open is refused
/// while one runs.
fn exes_free(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };
    entries.flatten().all(|entry| {
        let path = entry.path();
        if path.is_dir() {
            exes_free(&path)
        } else if path.extension().is_some_and(|x| x == "exe") {
            OpenOptions::new().write(true).open(&path).is_ok()
        } else {
            true
        }
    })
}

/// The name of a new core's pipe. A new random name per core: a pipe name can be listed by
/// other accounts of the computer, so a name that a stop has deleted is not reused.
fn new_pipe_name() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{PIPE_PREFIX}{hex}"))
}

/// Writes a file whole: a temporary file beside it, then a rename, so that a reader never
/// sees half of it.
fn write_whole(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", process::id()));
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A install folder with dummy files of the given content for the four programs.
    fn install_with(content: &[u8]) -> tempfile::TempDir {
        let install = tempfile::tempdir().expect("tmp");
        for (src, _) in PROGRAMS {
            let path = install.path().join(src);
            fs::create_dir_all(path.parent().expect("parent")).expect("dir");
            fs::write(path, content).expect("write");
        }
        install
    }

    #[test]
    fn programs_copy_once_and_a_changed_source_gets_a_new_folder() {
        let data = tempfile::tempdir().expect("tmp");
        let install = install_with(b"one");
        let home = CoreHome::new(data.path(), install.path());

        let first = home.programs().expect("copy");
        assert!(first.join("conpty/x64/OpenConsole.exe").is_file());
        assert_eq!(home.programs().expect("again"), first);

        // A longer file changes the size, so the key changes too.
        let install2 = install_with(b"two two");
        let home2 = CoreHome::new(data.path(), install2.path());
        let second = home2.programs().expect("new copy");
        assert_ne!(second, first);

        // The next start cleans the old copy away, since no process runs it.
        home2.clean(&second);
        assert!(!first.exists());
        assert!(second.is_dir());
    }

    #[test]
    fn an_incomplete_folder_is_filled_again() {
        let data = tempfile::tempdir().expect("tmp");
        let install = install_with(b"abc");
        let home = CoreHome::new(data.path(), install.path());
        let folder = home.programs().expect("copy");
        fs::remove_file(folder.join("conpty/conpty.dll")).expect("take one");
        assert_eq!(home.programs().expect("filled"), folder);
        assert!(folder.join("conpty/conpty.dll").is_file());
    }

    #[test]
    fn the_calls_get_no_key_and_the_private_session() {
        let data = tempfile::tempdir().expect("tmp");
        let install = install_with(b"x");
        let home = CoreHome::new(data.path(), install.path());
        let pipe = r"\\.\pipe\mandor-terminal-test";
        let cmd = home.core_command(Path::new("herdr-core.exe"), pipe, &["server", "stop"]);

        let std_cmd = cmd.as_std();
        let args: Vec<String> = std_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["server", "stop"]);

        let envs: HashMap<String, String> = std_cmd
            .get_envs()
            .filter_map(|(k, v)| {
                Some((
                    k.to_string_lossy().into_owned(),
                    v?.to_string_lossy().into_owned(),
                ))
            })
            .collect();
        assert_eq!(envs["HC_SESSION"], "mandor");
        assert_eq!(envs["HC_SOCKET"], pipe);
        assert_eq!(
            PathBuf::from(&envs["XDG_STATE_HOME"]),
            home.dir().join("state")
        );
        assert_eq!(
            PathBuf::from(&envs["XDG_CONFIG_HOME"]),
            home.dir().join("config")
        );
        for key in envs.keys() {
            let upper = key.to_ascii_uppercase();
            assert!(!upper.ends_with("_KEY"), "{key} is passed to the core");
            assert!(!upper.ends_with("_TOKEN"), "{key} is passed to the core");
        }
    }

    #[test]
    fn the_script_names_the_same_version() {
        let script = include_str!("../../../app/scripts/terminal-runtime.mjs");
        assert!(script.contains(&format!("\"{CORE_VERSION}\"")));
    }

    #[test]
    fn a_damaged_or_foreign_pipe_file_counts_as_missing() {
        let data = tempfile::tempdir().expect("tmp");
        let install = tempfile::tempdir().expect("tmp");
        let home = CoreHome::new(data.path(), install.path());
        let file = home.dir().join("pipe");
        fs::create_dir_all(home.dir()).expect("dir");
        for text in [
            "",
            r"\\.\pipe\herdr-default",
            r"\\.\pipe\mandor-terminal-12ab",
        ] {
            fs::write(&file, text).expect("write");
            assert!(home.read_pipe().is_none(), "{text:?} is read");
        }
        fs::write(&file, b"").expect("write");
        assert!(home.read_pipe().is_none());
        let name = home.pipe_name().expect("new name");
        assert_eq!(home.read_pipe().as_deref(), Some(name.as_str()));
        assert_eq!(home.pipe_name().expect("same name"), name);
    }

    #[test]
    fn a_missing_source_is_not_available() {
        let data = tempfile::tempdir().expect("tmp");
        let install = tempfile::tempdir().expect("tmp");
        let home = CoreHome::new(data.path(), install.path());
        assert!(!home.available());
        assert!(home.read_pipe().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn terminals_run_while_a_helper_does() {
        let data = tempfile::tempdir().expect("tmp");
        let install = install_with(b"x");
        let comspec = std::env::var_os("ComSpec").expect("ComSpec");
        fs::copy(&comspec, install.path().join("mandor-terminal.exe")).expect("copy cmd");
        let home = CoreHome::new(data.path(), install.path());
        assert!(!home.terminals_run());
        let bin = home.programs().expect("copy");
        assert!(!home.terminals_run());
        // cmd waits for its input, so the helper runs until it is killed.
        let mut child = std::process::Command::new(bin.join("mandor-terminal.exe"))
            .args(["/D", "/Q"])
            .stdin(process::Stdio::piped())
            .stdout(process::Stdio::null())
            .spawn()
            .expect("start");
        assert!(home.terminals_run());
        child.kill().expect("kill");
        child.wait().expect("wait");
        let deadline = Instant::now() + Duration::from_secs(5);
        while home.terminals_run() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!home.terminals_run());
    }
}
