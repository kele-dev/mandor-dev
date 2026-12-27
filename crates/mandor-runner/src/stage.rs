//! Tasks in a terminal: the one step of a task that a window can take over. The runner keeps
//! everything before and after it; a [`TerminalStage`] runs the worker's interactive screen and
//! says how it ended. Also the file through which `turn-ended` hands over the end of a turn.

use std::fs;
use std::future::Future;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mandor_core::date::rfc3339_utc;
use mandor_core::{AgentEvent, Decoded, Effort, ErrorKind, ExitInfo, MandorError, StopReason, tr};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::safe::CancelSignal;
use crate::{LiveInput, RunOutput, Runner, WriteSlot, ladder, now_unix, redact};

/// The time limit of a task in a terminal when neither the request nor the folder sets one.
pub const TERMINAL_TOTAL: Duration = Duration::from_secs(2 * 60 * 60);

/// A longer prompt runs in the background: Codex passes it back as part of one argument of
/// `notify`, and Windows limits the whole command line to 32,767 units. This leaves about
/// 16,000 for the answer, and holds the earlier tasks that go along.
pub(crate) const MAX_PROMPT_UNITS: usize = 16_000;

/// The longest `notify` argument and turn file that are read.
const MAX_TURN_BYTES: usize = 256 * 1024;

/// The prompt of the run, which the runner writes beside the turn file.
const PROMPT_FILE: &str = "prompt.txt";

/// What a stage is asked to run.
#[derive(Debug, Clone)]
pub struct StageRun {
    pub task_id: String,
    pub cwd: PathBuf,
    pub prompt: String,
    /// Whether the task changes files; a task that reads runs in the user's own folder.
    pub writes: bool,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    /// Where `turn-ended` writes. Its name is new for every run.
    pub turn_file: PathBuf,
    /// The time limit of this run; there is no idle limit.
    pub total: Duration,
}

/// How a run in a terminal ended. Apart from `StillRunning`, every program of it is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageEnd {
    /// The turn whose message is the result.
    Turn {
        message: String,
        thread_id: String,
    },
    /// Ended without a finished turn.
    NoTurn {
        code: Option<i32>,
    },
    Cancelled,
    TimedOut,
    /// The programs could not be ended, so nothing of the task may be collected.
    StillRunning,
}

/// Why a terminal could not start; the words reach the user as a warning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageError(pub String);

pub type StageFuture<'a> = Pin<Box<dyn Future<Output = Result<StageEnd, StageError>> + Send + 'a>>;

pub trait TerminalStage: Send + Sync {
    /// Err: it could not start, and nothing of it runs. `started` gets the pid once.
    fn run<'a>(
        &'a self,
        run: StageRun,
        started: Box<dyn FnOnce(u32) + Send + 'a>,
        cancel: Pin<&'a mut (dyn Future<Output = ()> + Send)>,
    ) -> StageFuture<'a>;
}

/// The stage of a task and its limit.
pub(crate) struct Seat {
    pub stage: Arc<dyn TerminalStage>,
    pub limit: Duration,
    /// A run of the task happened in the terminal, so the task's limit is the terminal's.
    pub used: bool,
}

impl std::fmt::Debug for Seat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Seat")
            .field("limit", &self.limit)
            .field("used", &self.used)
            .finish_non_exhaustive()
    }
}

/// How long `prompt` is once it is a JSON string inside a quoted Windows argument.
pub(crate) fn escaped_units(prompt: &str) -> usize {
    let json = serde_json::Value::from(prompt).to_string();
    let (mut units, mut slashes) = (0, 0);
    for c in json.chars() {
        units += c.len_utf16();
        match c {
            '\\' => slashes += 1,
            // The quote gets a backslash, and those right before it are doubled.
            '"' => {
                units += slashes + 1;
                slashes = 0;
            }
            _ => slashes = 0,
        }
    }
    units
}

/// The end of one turn, as `turn-ended` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnRecord {
    pub thread_id: String,
    pub turn_id: String,
    pub message: String,
    /// The turn's input holds the prompt of the run: it is the thread of the task.
    pub has_prompt: bool,
}

/// Reads the argument of Codex's `notify`; `None` for anything but a finished turn.
fn from_notify(json: &str, prompt: &str) -> Option<TurnRecord> {
    if json.len() > MAX_TURN_BYTES {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
    if text("type")? != "agent-turn-complete" {
        return None;
    }
    let prompt = prompt.replace("\r\n", "\n");
    let prompt = prompt.trim();
    let has_prompt = !prompt.is_empty()
        && value
            .get("input-messages")?
            .as_array()?
            .iter()
            .filter_map(serde_json::Value::as_str)
            .any(|m| m.replace("\r\n", "\n").contains(prompt));
    Some(TurnRecord {
        thread_id: text("thread-id").filter(|t| !t.is_empty())?,
        turn_id: text("turn-id")?,
        message: text("last-assistant-message")?,
        has_prompt,
    })
}

/// Writes the turn that `json` reports to `file`, through a temporary file so a reader never
/// sees half of it. False when nothing was written.
///
/// Every thread of the session writes this one file, so what is kept of the task's thread
/// (the one that got the prompt) is not lost to another thread.
pub fn record_turn(file: &Path, json: &str) -> bool {
    let prompt = file
        .parent()
        .and_then(|dir| fs::read_to_string(dir.join(PROMPT_FILE)).ok())
        .unwrap_or_default();
    let Some(mut turn) = from_notify(json, &prompt) else {
        return false;
    };
    if let Some(kept) = read_turn(file).filter(|k| k.has_prompt) {
        if kept.thread_id == turn.thread_id {
            turn.has_prompt = true;
        } else if !turn.has_prompt {
            return false;
        }
    }
    write_turn(file, &turn).is_ok()
}

fn write_turn(file: &Path, turn: &TurnRecord) -> io::Result<()> {
    let mut temp = file.as_os_str().to_owned();
    temp.push(format!(".{}.tmp", std::process::id()));
    let temp = PathBuf::from(temp);
    fs::write(&temp, serde_json::to_vec(turn)?)?;
    let mut tries = 0;
    loop {
        match fs::rename(&temp, file) {
            Ok(()) => return Ok(()),
            // Windows refuses for a moment while the file is being read.
            Err(_) if tries < 5 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = fs::remove_file(&temp);
                return Err(e);
            }
        }
    }
}

/// The turn in `file`, if a whole one is there.
pub fn read_turn(file: &Path) -> Option<TurnRecord> {
    if fs::metadata(file).ok()?.len() > 2 * MAX_TURN_BYTES as u64 {
        return None;
    }
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Removes the files of `dir` whose name `matches`, best effort.
pub(crate) fn remove_files(dir: &Path, matches: impl Fn(&str) -> bool) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_str().is_some_and(&matches) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Removes the turn file of a run and what `turn-ended` left when it was ended while writing.
fn remove_turn_files(turn_file: &Path) {
    let _ = fs::remove_file(turn_file);
    if let (Some(dir), Some(name)) = (
        turn_file.parent(),
        turn_file.file_name().and_then(|n| n.to_str()),
    ) {
        let temp = format!("{name}.");
        remove_files(dir, |n| n.starts_with(&temp) && n.ends_with(".tmp"));
    }
}

/// What the runner hands to [`Runner::run_in_terminal`].
pub(crate) struct Opening<'a> {
    pub stage: Arc<dyn TerminalStage>,
    pub run: StageRun,
    pub secrets: &'a [Vec<u8>],
    /// Dropped once the terminal runs, so that steering is refused at once.
    pub live_input: &'a mut Option<UnboundedReceiver<LiveInput>>,
}

impl Runner {
    /// The process step of one run in a terminal. The inner `Err` says why it did not start,
    /// and the caller runs the worker in the background instead.
    pub(crate) async fn run_in_terminal<F, E>(
        &self,
        opening: Opening<'_>,
        cancel: &mut CancelSignal<F>,
        meter: &mut ladder::Meter,
        on_event: &mut E,
        events: &mut impl Write,
        write: &mut WriteSlot,
    ) -> Result<Result<RunOutput, String>, MandorError>
    where
        F: Future<Output = ()>,
        E: FnMut(&AgentEvent) + Send,
    {
        let Opening {
            stage,
            run,
            secrets,
            live_input,
        } = opening;
        let task_id = run.task_id.clone();
        let turn_file = run.turn_file.clone();
        // Held until the run ends: a task in a terminal keeps the system awake too.
        let _awake = mandor_proc::Awake::new();
        meter.record.started_at = Some(rfc3339_utc(now_unix()));
        let clock = Instant::now();
        let mut worker_pid = None;
        let ended = {
            let store = self.store.clone();
            let id = task_id.clone();
            let pid_slot = &mut worker_pid;
            let input = &mut *live_input;
            let started = Box::new(move |pid: u32| {
                *pid_slot = Some(pid);
                drop(input.take());
                if let Some(store) = &store {
                    let started = mandor_proc::process_started(pid);
                    store.call_sync(|s| Some(s.set_worker_pid(&id, Some(pid), started).ok()));
                }
            });
            // The stage gets its own signal, so the caller's need not be `Send`.
            let (tell, told) = tokio::sync::oneshot::channel::<()>();
            let stop = std::pin::pin!(async move {
                if told.await.is_err() {
                    std::future::pending::<()>().await;
                }
            });
            let mut tell = Some(tell);
            let mut running = stage.run(run, started, stop);
            loop {
                tokio::select! {
                    biased;
                    () = &mut *cancel, if tell.is_some() => {
                        if let Some(tell) = tell.take() {
                            let _ = tell.send(());
                        }
                    }
                    ended = &mut running => break ended,
                }
            }
        };
        if let Some(store) = &self.store {
            store.call_sync(|s| Some(s.set_worker_pid(&task_id, None, None).ok()));
        }
        // The message is kept redacted in the run folder, not as the terminal wrote it.
        remove_turn_files(&turn_file);
        let ended = match ended {
            Ok(ended) => ended,
            Err(StageError(why)) => return Ok(Err(why)),
        };
        drop(live_input.take());
        meter.worked = clock.elapsed();
        meter.record.worker_pid = worker_pid;

        let mut decoded = Decoded::default();
        let mut failed = None;
        let mut code = None;
        let mut stop = StopReason::Exited;
        match ended {
            StageEnd::Turn { message, thread_id } => {
                let message = redact::redact(message.as_bytes(), secrets);
                let event = AgentEvent::Final {
                    text: String::from_utf8_lossy(&message).into_owned(),
                    is_error: false,
                };
                decoded.session_id = Some(thread_id);
                decoded.apply(&event);
                serde_json::to_vec(&event)
                    .map_err(io::Error::other)
                    .and_then(|line| events.write_all(&redact::redact(&line, secrets)))
                    .and_then(|()| events.write_all(b"\n"))
                    .and_then(|()| events.flush())
                    .map_err(|e| {
                        MandorError::new(ErrorKind::Io, format!("cannot write events.jsonl: {e}"))
                    })?;
                on_event(&event);
                code = Some(0);
            }
            StageEnd::NoTurn { code: exit } => {
                code = exit;
                failed = Some(match exit {
                    Some(exit) => tr!(
                        "the terminal exited with code {exit} without finishing a turn",
                        "terminal keluar dengan kode {exit} tanpa menyelesaikan satu giliran"
                    ),
                    None => tr(
                        "the terminal ended without a message from the worker",
                        "terminal berakhir tanpa pesan dari worker",
                    )
                    .to_string(),
                });
            }
            StageEnd::Cancelled => stop = StopReason::Cancelled,
            StageEnd::TimedOut => stop = StopReason::TimeoutTotal,
            StageEnd::StillRunning => {
                write.stuck = true;
                failed = Some(
                    tr(
                        "the programs of the terminal could not be ended",
                        "program di terminal tidak bisa dihentikan",
                    )
                    .to_string(),
                );
            }
        }
        // A cancel wins over a turn that arrived with it: quitting must apply nothing.
        if self.cancel_now(&task_id, cancel).await {
            stop = StopReason::Cancelled;
            failed = None;
        }
        meter.record.stop = Some(match stop {
            StopReason::Cancelled => "cancelled",
            StopReason::TimeoutTotal => "timeout_total",
            _ => "exited",
        });
        Ok(Ok(RunOutput {
            decoded,
            exit: ExitInfo { code, signal: None },
            stop,
            warnings: Vec::new(),
            failed: failed.map(|why| MandorError::new(ErrorKind::WorkerExit, why)),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notify(kind: &str, input: &str, message: &str) -> String {
        serde_json::json!({
            "type": kind,
            "thread-id": "th",
            "turn-id": "tu",
            "cwd": "C:\\x",
            "input-messages": [input],
            "last-assistant-message": message,
        })
        .to_string()
    }

    #[test]
    fn a_finished_turn_is_kept_and_anything_else_is_not() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(PROMPT_FILE), "do \"this\"\nnow\n").expect("prompt");
        let file = dir.path().join("turn.json");

        let good = notify("agent-turn-complete", "do \"this\"\r\nnow", "done");
        assert!(record_turn(&file, &good));
        let turn = read_turn(&file).expect("turn");
        assert_eq!(
            (turn.thread_id.as_str(), turn.message.as_str()),
            ("th", "done")
        );
        assert!(turn.has_prompt);

        fs::remove_file(&file).expect("remove");
        assert!(record_turn(
            &file,
            &notify("agent-turn-complete", "something else", "other")
        ));
        assert!(!read_turn(&file).expect("turn").has_prompt);

        fs::remove_file(&file).expect("remove");
        let huge = notify("agent-turn-complete", "x", &"a".repeat(MAX_TURN_BYTES));
        for bad in [
            "",
            "nonsense",
            "{}",
            "[1]",
            &good[..good.len() / 2],
            &notify("agent-turn-started", "x", "y"),
            r#"{"type":"agent-turn-complete","thread-id":"th"}"#,
            &huge,
        ] {
            assert!(!record_turn(&file, bad), "{:.60}", bad);
        }
        assert!(!file.exists());
        // A long answer that still fits in an argument is kept whole.
        let long = notify("agent-turn-complete", "x", &"a".repeat(30_000));
        assert!(record_turn(&file, &long));
        assert_eq!(read_turn(&file).expect("turn").message.len(), 30_000);
        assert_eq!(fs::read_dir(dir.path()).expect("dir").count(), 2);
    }

    #[test]
    fn another_thread_never_hides_the_turn_of_the_task() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(PROMPT_FILE), "do this").expect("prompt");
        let file = dir.path().join("turn.json");
        let of = |thread: &str, input: &str, message: &str| {
            notify("agent-turn-complete", input, message)
                .replace(r#""thread-id":"th""#, &format!(r#""thread-id":"{thread}""#))
        };

        // Before the task's turn, another thread's is kept like any.
        assert!(record_turn(&file, &of("sub", "x", "early")));
        assert!(record_turn(&file, &of("task", "do this", "first")));
        assert!(!record_turn(&file, &of("sub", "x", "late")));
        let turn = read_turn(&file).expect("turn");
        assert_eq!((turn.message.as_str(), turn.has_prompt), ("first", true));

        // A later turn of the task's thread has other input and is still the task's.
        assert!(record_turn(&file, &of("task", "and more", "second")));
        let turn = read_turn(&file).expect("turn");
        assert_eq!((turn.message.as_str(), turn.has_prompt), ("second", true));
    }

    #[test]
    fn the_files_of_a_run_go_with_their_leftovers() {
        let dir = tempfile::tempdir().expect("tempdir");
        let names = [
            "turn-1.json",
            "turn-1.json.42.tmp",
            "turn-2.json",
            PROMPT_FILE,
        ];
        for name in names {
            fs::write(dir.path().join(name), "x").expect("write");
        }
        remove_turn_files(&dir.path().join("turn-1.json"));
        let left: Vec<bool> = names.iter().map(|n| dir.path().join(n).exists()).collect();
        assert_eq!(left, [false, false, true, true]);
    }

    #[test]
    fn a_turn_file_that_cannot_be_written_is_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("missing").join("turn.json");
        assert!(!record_turn(
            &file,
            &notify("agent-turn-complete", "x", "y")
        ));
    }

    #[test]
    fn the_length_counts_both_escapings() {
        // `"ab"` with both quotes escaped for the command line.
        assert_eq!(escaped_units("ab"), 6);
        // JSON `"\""`: each quote gets one, and the backslash before the middle one is doubled.
        assert_eq!(escaped_units("\""), 8);
        // JSON `"\n"`: a backslash that no quote follows stays single.
        assert_eq!(escaped_units("\n"), 6);
        assert_eq!(escaped_units("\u{1F389}"), 6);
    }
}
