//! The terminal panel: the user's own Claude Code or Codex, running in a pseudo-terminal
//! (ConPTY on Windows) inside the Mandor window.
//!
//! This is the user's interactive session, not a worker. The rules that keep it that way
//! are in the shape of this crate:
//!
//! - The only way in is [`Terminal::write_input`], and the app calls it only with what the
//!   user typed or pasted in the panel. Mandor never types into it, never presses Enter,
//!   and never sends a prompt of its own. The one exception is a protocol answer, not typing:
//!   a task terminal answers ConPTY's first questions (cursor and device) itself (see [`Terminal::spawn_task`]).
//! - The output goes to the panel as it is. This crate does not read it, and keeps only the
//!   newest part of a task terminal's (see [`Replay`]) so that a window can show it again; the
//!   window reads one thing only, the status report (OSC 7501) that the program sends
//!   about itself.
//! - The program and its arguments are the CLI's own (`claude`, `codex`), started in the
//!   user's folder. The only options added are those of the MCP connection to the app and
//!   the model chosen in the team; no flag changes how the CLI logs in.
//! - A task terminal of Codex, Antigravity, OpenCode or omp is the other kind: [`plan_job`] gives
//!   the task and the limits of it as arguments, environment and files of the run.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use mandor_core::tr;
use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

mod home;
pub use home::{CORE_VERSION, CoreHome};
mod link;
pub use link::{Colors, CoreError, CoreRun, CoreTerminal, CoreView, Link, ViewEnd};
mod here;
pub use here::run_here;
mod install;
pub use install::{Installer, installers, plan_install};
mod plan;
pub use plan::{
    JobPlan, McpLink, TermAgent, panel_supports, plan, plan_job, plan_login, write_job_hook,
};
mod replay;
pub use replay::{REPLAY_BYTES, Replay};

/// Smallest and largest size the panel may ask for, so a bad value cannot reach ConPTY.
pub const MIN_COLS: u16 = 20;
pub const MIN_ROWS: u16 = 5;
pub const MAX_COLS: u16 = 1000;
pub const MAX_ROWS: u16 = 500;

/// Largest single input write: a paste bigger than this is refused rather than cut.
pub const MAX_INPUT_BYTES: usize = 1024 * 1024;

/// What to start.
#[derive(Clone)]
pub struct TermSpec {
    /// The resolved path of the CLI (`claude.exe`, `claude.cmd`, `codex`).
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// The whole environment of the session: nothing else is inherited.
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

/// The values of the environment may be API keys, so `Debug` shows the names only.
impl std::fmt::Debug for TermSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let env: Vec<&str> = self.env.iter().map(|(name, _)| name.as_str()).collect();
        f.debug_struct("TermSpec")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env", &env)
            .field("cols", &self.cols)
            .field("rows", &self.rows)
            .finish()
    }
}

/// A running session.
pub struct Terminal {
    writer: Arc<Mutex<Option<Box<dyn Write + Send>>>>,
    master: Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    pid: Option<u32>,
    exited: Arc<Mutex<bool>>,
    /// Task terminals only: the whole tree of the program.
    job: Option<mandor_proc::Job>,
    /// Task terminals only.
    replay: Option<Replay>,
}

impl std::fmt::Debug for Terminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Terminal").field("pid", &self.pid).finish()
    }
}

/// Keeps the size inside the limits.
pub fn clamp_size(cols: u16, rows: u16) -> (u16, u16) {
    (
        cols.clamp(MIN_COLS, MAX_COLS),
        rows.clamp(MIN_ROWS, MAX_ROWS),
    )
}

fn pty_size(cols: u16, rows: u16) -> PtySize {
    let (cols, rows) = clamp_size(cols, rows);
    PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// A `.cmd` or `.bat` shim (npm installs `claude.cmd`) runs through `cmd.exe`, because
/// a pseudo-terminal starts programs with CreateProcess, which cannot run them itself.
fn command_for(spec: &TermSpec) -> CommandBuilder {
    let is_script = spec
        .program
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    let mut cmd = if is_script && cfg!(windows) {
        let comspec = spec
            .env
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("ComSpec"))
            .map_or_else(
                || PathBuf::from(r"C:\Windows\System32\cmd.exe"),
                |(_, v)| PathBuf::from(v),
            );
        let mut c = CommandBuilder::new(comspec);
        c.args(["/D", "/C"]);
        // Without `call`, cmd drops the first and last quote of the line, which breaks
        // two quoted paths; with no arguments `call` is not needed.
        if !spec.args.is_empty() {
            c.arg("call");
        }
        c.arg(&spec.program);
        c
    } else {
        CommandBuilder::new(&spec.program)
    };
    cmd.args(&spec.args);
    cmd.cwd(&spec.cwd);
    cmd.env_clear();
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }
    cmd
}

/// The texts that both [`Terminal::write_input`] and the protocol client give.
pub(crate) fn input_too_large() -> &'static str {
    tr(
        "the pasted text is too large for the terminal",
        "tempelan terlalu besar untuk terminal",
    )
}

pub(crate) fn terminal_closed() -> &'static str {
    tr("the terminal is closed", "terminal sudah tertutup")
}

impl Terminal {
    /// Starts the session. `on_output` gets the output as text, in order, from a thread of
    /// its own; `on_exit` gets the exit code once the program ends (`None` when it was
    /// killed or the code is unknown). Neither is called after the other has finished.
    pub fn spawn<O, X>(spec: &TermSpec, on_output: O, on_exit: X) -> Result<Self, String>
    where
        O: FnMut(String) + Send + 'static,
        X: FnOnce(Option<u32>) + Send + 'static,
    {
        Self::start(spec, on_output, on_exit, false)
    }

    /// Starts the terminal of a task. ConPTY starts the program only after answers to its
    /// first questions (cursor and device), and no window may be there, so they are answered
    /// here and left out of the output. Everything the program starts ends with it: on
    /// [`Terminal::kill`], on drop and when this process dies. Its output is kept for
    /// [`Terminal::subscribe`].
    pub fn spawn_task<X>(spec: &TermSpec, on_exit: X) -> Result<Self, String>
    where
        X: FnOnce(Option<u32>) + Send + 'static,
    {
        let replay = Replay::default();
        let output = replay.clone();
        let mut terminal = Self::start(spec, move |text| output.push(&text), on_exit, true)?;
        terminal.replay = Some(replay);
        Ok(terminal)
    }

    /// Gives `on_output` what a task terminal showed so far, then what follows, without a
    /// gap or a repeat. It takes the place of the one before. It must not call back into
    /// this terminal's output. Other terminals have nothing to subscribe to.
    pub fn subscribe(&self, on_output: impl FnMut(&str) + Send + 'static) {
        if let Some(replay) = &self.replay {
            replay.subscribe(on_output);
        }
    }

    /// Waits until no process of a task terminal runs; false after `limit`. A terminal
    /// without a job only knows about its program.
    pub async fn wait_empty(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            if self
                .job
                .as_ref()
                .map_or_else(|| self.has_exited(), |j| j.is_empty())
            {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn start<O, X>(
        spec: &TermSpec,
        mut on_output: O,
        on_exit: X,
        task: bool,
    ) -> Result<Self, String>
    where
        O: FnMut(String) + Send + 'static,
        X: FnOnce(Option<u32>) + Send + 'static,
    {
        if !spec.cwd.is_dir() {
            return Err(tr!(
                "folder {} does not exist",
                "folder {} tidak ada",
                spec.cwd.display()
            ));
        }
        let pty = native_pty_system();
        let pair = pty.openpty(pty_size(spec.cols, spec.rows)).map_err(|e| {
            tr!(
                "cannot open the terminal: {e}",
                "terminal tidak bisa dibuka: {e}"
            )
        })?;
        let mut child = pair.slave.spawn_command(command_for(spec)).map_err(|e| {
            tr!(
                "cannot run {}: {e}",
                "{} tidak bisa dijalankan: {e}",
                file_name(&spec.program)
            )
        })?;
        // The program holds its own end now; keeping ours would hide its exit from the reader.
        drop(pair.slave);
        let pid = child.process_id();
        // At once: ConPTY holds the program back until the cursor question is answered, so
        // it has started nothing yet.
        let job = if task {
            let job = job_of(child.as_ref());
            if job.is_err() {
                let _ = child.kill();
            }
            Some(job.map_err(|e| {
                tr!(
                    "cannot watch the program of the terminal: {e}",
                    "program di terminal tidak bisa diawasi: {e}"
                )
            })?)
        } else {
            None
        };
        let killer = child.clone_killer();
        let mut reader = pair.master.try_clone_reader().map_err(|e| {
            tr!(
                "cannot read the terminal: {e}",
                "terminal tidak bisa dibaca: {e}"
            )
        })?;
        let writer = pair.master.take_writer().map_err(|e| {
            tr!(
                "cannot write to the terminal: {e}",
                "terminal tidak bisa ditulis: {e}"
            )
        })?;
        let exited = Arc::new(Mutex::new(false));
        let writer = Arc::new(Mutex::new(Some(writer)));
        let master = Arc::new(Mutex::new(Some(pair.master)));

        // Waits for the program. On Windows the output pipe ends only when the
        // pseudo-console is closed, so once the program has exited the console is closed
        // here (ConPTY flushes what is left first); elsewhere the pipe ends by itself.
        let (code_tx, code_rx) = std::sync::mpsc::channel::<Option<u32>>();
        let waiter_writer = Arc::clone(&writer);
        let waiter_master = Arc::clone(&master);
        thread::Builder::new()
            .name("mandor-term-wait".into())
            .spawn(move || {
                let code = child.wait().ok().map(|s| s.exit_code());
                let _ = code_tx.send(code);
                if cfg!(windows) {
                    if let Ok(mut w) = waiter_writer.lock() {
                        w.take();
                    }
                    if let Ok(mut m) = waiter_master.lock() {
                        m.take();
                    }
                }
            })
            .map_err(|e| {
                tr!(
                    "cannot start the terminal: {e}",
                    "terminal tidak bisa dimulai: {e}"
                )
            })?;

        let exited_flag = Arc::clone(&exited);
        let mut queries = if task {
            // In the order ConPTY asks: after the other answer it takes this one for the F3 key.
            vec![FirstQuery::new(CURSOR), FirstQuery::new(DEVICE)]
        } else {
            Vec::new()
        };
        let answers = Arc::clone(&writer);
        let mut on_output = move |mut text: String| {
            for first in &mut queries {
                let asked;
                (text, asked) = first.push(text);
                if asked
                    && let Ok(mut w) = answers.lock()
                    && let Some(w) = w.as_mut()
                {
                    let _ = w.write_all(first.answer).and_then(|()| w.flush());
                }
            }
            if !text.is_empty() {
                on_output(text);
            }
        };
        thread::Builder::new()
            .name("mandor-term-read".into())
            .spawn(move || {
                let mut carry = Utf8Carry::default();
                let mut buf = vec![0u8; 16 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let text = carry.push(&buf[..n]);
                            if !text.is_empty() {
                                on_output(text);
                            }
                        }
                    }
                }
                let rest = carry.finish();
                if !rest.is_empty() {
                    on_output(rest);
                }
                let code = code_rx.recv().ok().flatten();
                if let Ok(mut e) = exited_flag.lock() {
                    *e = true;
                }
                on_exit(code);
            })
            .map_err(|e| {
                tr!(
                    "cannot start the terminal: {e}",
                    "terminal tidak bisa dimulai: {e}"
                )
            })?;
        Ok(Self {
            writer,
            master,
            killer: Mutex::new(killer),
            pid,
            exited,
            job,
            replay: None,
        })
    }

    /// Sends what the user typed or pasted in the panel. Nothing else may call this.
    pub fn write_input(&self, data: &[u8]) -> Result<(), String> {
        if data.len() > MAX_INPUT_BYTES {
            return Err(input_too_large().into());
        }
        let mut guard = self
            .writer
            .lock()
            .map_err(|_| tr("the terminal is broken", "terminal rusak"))?;
        let w = guard.as_mut().ok_or(terminal_closed())?;
        w.write_all(data).and_then(|()| w.flush()).map_err(|e| {
            tr!(
                "the terminal is closed ({e})",
                "terminal sudah tertutup ({e})"
            )
        })
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        let guard = self
            .master
            .lock()
            .map_err(|_| tr("the terminal is broken", "terminal rusak"))?;
        match guard.as_ref() {
            Some(m) => m.resize(pty_size(cols, rows)).map_err(|e| {
                tr!(
                    "cannot resize the terminal: {e}",
                    "ukuran terminal tidak bisa diubah: {e}"
                )
            }),
            // The program has ended; there is nothing left to resize.
            None => Ok(()),
        }
    }

    /// Ends the program (and, on Windows, the console it runs in). A task terminal ends
    /// everything the program started too, also after the program itself has exited.
    pub fn kill(&self) {
        if let Some(job) = &self.job {
            job.terminate();
        }
        if self.has_exited() {
            return;
        }
        if let Ok(mut k) = self.killer.lock() {
            let _ = k.kill();
        }
    }

    pub fn has_exited(&self) -> bool {
        self.exited.lock().map(|e| *e).unwrap_or(true)
    }

    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(windows)]
fn job_of(child: &dyn Child) -> std::io::Result<mandor_proc::Job> {
    let handle = child
        .as_raw_handle()
        .ok_or_else(|| std::io::Error::other("no process handle"))?;
    mandor_proc::Job::assign(handle)
}

#[cfg(not(windows))]
fn job_of(child: &dyn Child) -> std::io::Result<mandor_proc::Job> {
    let pid = child
        .process_id()
        .ok_or_else(|| std::io::Error::other("no process id"))?;
    mandor_proc::Job::group(pid)
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// ConPTY's question where the cursor is, and the answer "top left".
const CURSOR: (&str, &[u8]) = ("\x1b[6n", b"\x1b[1;1R");
/// Its question what terminal this is, for which a newer ConPTY waits 3 s, and xterm's answer.
const DEVICE: (&str, &[u8]) = ("\x1b[c", b"\x1b[?1;2c");

/// Takes the first `query` out of the output, also when two reads split it.
#[derive(Debug)]
struct FirstQuery {
    query: &'static str,
    answer: &'static [u8],
    held: String,
    done: bool,
}

impl FirstQuery {
    fn new((query, answer): (&'static str, &'static [u8])) -> Self {
        Self {
            query,
            answer,
            held: String::new(),
            done: false,
        }
    }

    /// What goes on to the output, and whether the question ended in this piece.
    fn push(&mut self, text: String) -> (String, bool) {
        if self.done {
            return (text, false);
        }
        let mut all = std::mem::take(&mut self.held) + &text;
        if let Some(at) = all.find(self.query) {
            all.replace_range(at..at + self.query.len(), "");
            self.done = true;
            return (all, true);
        }
        // The start of a question waits for the rest of it.
        let keep = (1..self.query.len())
            .rev()
            .find(|n| all.ends_with(&self.query[..*n]))
            .unwrap_or(0);
        self.held = all.split_off(all.len() - keep);
        (all, false)
    }
}

/// Turns a byte stream into text without breaking a character that is split between two
/// reads; bytes that are not UTF-8 become U+FFFD.
#[derive(Debug, Default)]
pub struct Utf8Carry {
    pending: Vec<u8>,
}

impl Utf8Carry {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        let mut data = std::mem::take(&mut self.pending);
        data.extend_from_slice(bytes);
        let mut out = String::with_capacity(data.len());
        let mut rest: &[u8] = &data;
        loop {
            match std::str::from_utf8(rest) {
                Ok(s) => {
                    out.push_str(s);
                    break;
                }
                Err(e) => {
                    let (good, bad) = rest.split_at(e.valid_up_to());
                    // valid_up_to marks a valid prefix, so this cannot fail.
                    out.push_str(std::str::from_utf8(good).unwrap_or_default());
                    match e.error_len() {
                        Some(n) => {
                            out.push('\u{fffd}');
                            rest = &bad[n..];
                        }
                        None => {
                            // An unfinished character at the end: keep it for the next read.
                            self.pending = bad.to_vec();
                            break;
                        }
                    }
                }
            }
        }
        out
    }

    /// The bytes still waiting at the end of the stream.
    pub fn finish(&mut self) -> String {
        if self.pending.is_empty() {
            String::new()
        } else {
            let p = std::mem::take(&mut self.pending);
            String::from_utf8_lossy(&p).into_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_characters_join_again() {
        let text = "héllo → 世界 🎉";
        let bytes = text.as_bytes();
        for cut in 0..bytes.len() {
            let mut c = Utf8Carry::default();
            let mut out = c.push(&bytes[..cut]);
            out.push_str(&c.push(&bytes[cut..]));
            out.push_str(&c.finish());
            assert_eq!(out, text, "cut at {cut}");
        }
    }

    #[test]
    fn bad_bytes_become_replacement_characters() {
        let mut c = Utf8Carry::default();
        assert_eq!(c.push(b"a\xffb"), "a\u{fffd}b");
        assert_eq!(c.push(b"\xe4\xb8"), "");
        assert_eq!(c.finish(), "\u{fffd}");
    }

    #[test]
    fn the_first_question_is_taken_out_wherever_it_is_split() {
        let cases = [
            (CURSOR, "a\x1b[?25l\x1b[6nb\x1b[6nc", "a\x1b[?25lb\x1b[6nc"),
            (DEVICE, "a\x1b[?25l\x1b[cb\x1b[cc", "a\x1b[?25lb\x1b[cc"),
        ];
        for (question, text, expected) in cases {
            for cut in 0..text.len() {
                let mut first = FirstQuery::new(question);
                let (mut out, one) = first.push(text[..cut].to_string());
                let (rest, two) = first.push(text[cut..].to_string());
                out.push_str(&rest);
                assert_eq!(out, expected, "cut at {cut}");
                assert!(one != two, "answered once, cut at {cut}");
            }
        }
    }

    #[test]
    fn sizes_stay_inside_the_limits() {
        assert_eq!(clamp_size(0, 0), (MIN_COLS, MIN_ROWS));
        assert_eq!(clamp_size(u16::MAX, u16::MAX), (MAX_COLS, MAX_ROWS));
        assert_eq!(clamp_size(120, 30), (120, 30));
    }

    #[cfg(windows)]
    #[test]
    fn a_script_gets_its_arguments_whole() {
        let dir = tempfile::tempdir().expect("tmp");
        let folder = dir.path().join("with space");
        std::fs::create_dir(&folder).expect("folder");
        let shim = folder.join("shim.cmd");
        std::fs::write(&shim, "@echo [%~1] [%~2]\r\n").expect("write");
        let spec = TermSpec {
            program: shim,
            args: vec!["first arg".into(), "second arg".into()],
            cwd: dir.path().to_path_buf(),
            env: std::env::vars().collect(),
            cols: 80,
            rows: 24,
        };
        let (out_tx, out_rx) = std::sync::mpsc::channel();
        let term = Terminal::spawn(
            &spec,
            move |s| {
                let _ = out_tx.send(s);
            },
            |_| {},
        )
        .expect("spawn");
        // ConPTY asks where the cursor is before it starts the program; the test answers.
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut out = String::new();
        while !out.contains("[first arg] [second arg]") {
            let left = deadline.saturating_duration_since(Instant::now());
            let chunk = out_rx.recv_timeout(left).expect("output");
            if chunk.contains("\x1b[6n") {
                term.write_input(b"\x1b[1;1R").expect("answer");
            }
            out.push_str(&chunk);
        }
    }
}
