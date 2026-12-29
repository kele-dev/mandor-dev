//! Tasks in a terminal: the one step of a task that a window can take over. The runner keeps
//! everything before and after it; a [`TerminalStage`] runs the worker's interactive screen and
//! says how it ended. Also the file through which `turn-ended` hands over the end of a turn.

use std::fs;
use std::future::Future;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mandor_adapters::env::EnvVars;
use mandor_core::date::rfc3339_utc;
use mandor_core::{
    AgentEvent, CliId, Decoded, Effort, ErrorKind, ExitInfo, MandorError, StopReason, tr,
};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::safe::CancelSignal;
use crate::{LiveInput, RunOutput, Runner, WriteSlot, ladder, now_unix, redact};

/// The time limit of a task in a terminal when neither the request nor the folder sets one.
pub const TERMINAL_TOTAL: Duration = Duration::from_secs(2 * 60 * 60);

/// A longer prompt runs in the background: it is one argument of the program, Codex passes it
/// back as part of one argument of `notify`, and Windows limits the whole command line to
/// 32,767 units. This leaves about 16,000 for the answer, and holds the earlier tasks that
/// go along. In a resumed session `notify` passes back every prompt of the session, so the
/// earlier ones count too.
pub(crate) const MAX_PROMPT_UNITS: usize = 16_000;

/// The longest `notify` argument, hook event and answer of a turn that are read.
const MAX_TURN_BYTES: usize = 256 * 1024;

/// How much of the end of an Antigravity transcript is read.
const MAX_TRANSCRIPT_BYTES: u64 = 8 * 1024 * 1024;

/// How often, and how far apart, a transcript whose last line is still being written is
/// read again.
const TRANSCRIPT_RETRIES: u32 = 5;
const TRANSCRIPT_PAUSE: Duration = Duration::from_millis(100);

/// The prompt of the run, which the runner writes beside the turn file.
const PROMPT_FILE: &str = "prompt.txt";
/// The prompts the session got before this run, in the run folder of a reply that resumes it.
pub(crate) const EARLIER_PROMPTS_FILE: &str = "earlier-prompts.txt";

/// What a stage is asked to run.
#[derive(Debug, Clone)]
pub struct StageRun {
    pub task_id: String,
    /// One for which [`CliId::terminal_auth`] is some.
    pub cli: CliId,
    pub cwd: PathBuf,
    pub prompt: String,
    /// Whether the task changes files; a task that reads runs in the user's own folder.
    pub writes: bool,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    /// The session of the CLI that the run goes on in.
    pub resume: Option<String>,
    /// Pictures the user sent along; only for a CLI whose screen takes them.
    pub images: Vec<String>,
    /// For a CLI that works there with an API key, the environment that its adapter builds for
    /// this run; empty for the others.
    pub env: EnvVars,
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
    let has_prompt = value
        .get("input-messages")?
        .as_array()?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .any(|m| holds_prompt(m, prompt));
    Some(TurnRecord {
        thread_id: text("thread-id").filter(|t| !t.is_empty())?,
        turn_id: text("turn-id")?,
        message: text("last-assistant-message")?,
        has_prompt,
    })
}

/// Whether `input` of a turn holds the prompt of the run.
fn holds_prompt(input: &str, prompt: &str) -> bool {
    let prompt = prompt.replace("\r\n", "\n");
    let prompt = prompt.trim();
    !prompt.is_empty() && input.replace("\r\n", "\n").contains(prompt)
}

/// Reads the event of Antigravity's `Stop` hook and the answer in its transcript; `None` for
/// anything but a finished turn of the root conversation with an answer.
fn from_agy(json: &[u8], prompt: &str) -> Option<TurnRecord> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    let text = |key: &str| value.get(key).and_then(serde_json::Value::as_str);
    let thread_id = text("conversationId").filter(|t| !t.is_empty())?;
    let reason = text("terminationReason").unwrap_or_default();
    if value.get("fullyIdle")?.as_bool() != Some(true)
        || text("rootConversationId") != Some(thread_id)
        || text("error").is_some_and(|e| !e.is_empty())
        || matches!(reason, "USER_CANCELED" | "ERROR")
    {
        return None;
    }
    let answer = last_answer(Path::new(text("transcriptPath")?), prompt)?;
    Some(TurnRecord {
        thread_id: thread_id.to_owned(),
        turn_id: answer.step.to_string(),
        message: answer.message,
        // A first turn that was stopped reports nothing, so an earlier input counts too.
        has_prompt: answer.has_prompt
            || holds_prompt(text("lastUserInput").unwrap_or_default(), prompt),
    })
}

/// What an Antigravity transcript says about its newest turn.
struct Answer {
    step: u64,
    message: String,
    /// An input of the user holds the prompt of the run.
    has_prompt: bool,
}

/// The last answer after the last input of the user, from the newest [`MAX_TRANSCRIPT_BYTES`]
/// of an Antigravity transcript. Antigravity does not document the format, so a line that
/// cannot be read is skipped.
fn last_answer(transcript: &Path, prompt: &str) -> Option<Answer> {
    let mut bytes = transcript_end(transcript)?;
    for _ in 0..TRANSCRIPT_RETRIES {
        let last = bytes
            .split(|b| *b == b'\n')
            .rfind(|l| !l.trim_ascii().is_empty());
        if last.is_none_or(|l| serde_json::from_slice::<serde::de::IgnoredAny>(l).is_ok()) {
            break;
        }
        std::thread::sleep(TRANSCRIPT_PAUSE);
        bytes = transcript_end(transcript)?;
    }
    let mut answer = None;
    let mut has_prompt = false;
    for line in bytes.split(|b| *b == b'\n') {
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) else {
            continue;
        };
        let text = |key: &str| value.get(key).and_then(serde_json::Value::as_str);
        if text("type") == Some("USER_INPUT") {
            answer = None;
            has_prompt |= holds_prompt(text("content").unwrap_or_default(), prompt);
        } else if text("source") == Some("MODEL")
            && text("type") == Some("PLANNER_RESPONSE")
            && let Some(content) = text("content").filter(|c| !c.is_empty())
            && let Some(step) = value.get("step_index").and_then(serde_json::Value::as_u64)
        {
            answer = Some((step, content.to_owned()));
        }
    }
    let (step, message) = answer.filter(|(_, message)| message.len() <= MAX_TURN_BYTES)?;
    Some(Answer {
        step,
        message,
        has_prompt,
    })
}

/// The newest [`MAX_TRANSCRIPT_BYTES`] of the transcript, starting at a whole line.
fn transcript_end(transcript: &Path) -> Option<Vec<u8>> {
    let mut file = fs::File::open(transcript).ok()?;
    let length = file.metadata().ok()?.len();
    // One byte earlier, to see whether the part starts at a line.
    let from = length.saturating_sub(MAX_TRANSCRIPT_BYTES + 1);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.take(length - from).read_to_end(&mut bytes).ok()?;
    if from > 0 {
        let first = bytes.iter().position(|b| *b == b'\n');
        bytes.drain(..first.map_or(bytes.len(), |i| i + 1));
    }
    Some(bytes)
}

/// Reads the event of a connector's plugin, `{thread, turn, message, inputs}`; `None` when the
/// thread, the turn or the message is missing or empty.
fn from_event(json: &[u8], prompt: &str) -> Option<TurnRecord> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    let text = |key: &str| {
        let text = value.get(key)?.as_str()?;
        (!text.is_empty()).then(|| text.to_owned())
    };
    let has_prompt = value
        .get("inputs")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .any(|input| holds_prompt(input, prompt));
    Some(TurnRecord {
        thread_id: text("thread")?,
        turn_id: text("turn")?,
        message: text("message")?,
        has_prompt,
    })
}

/// An event from standard input, at most [`MAX_TURN_BYTES`].
fn read_event(event: impl Read) -> Option<Vec<u8>> {
    let mut json = Vec::new();
    // One byte more than allowed, so that a longer event is seen to be too long.
    event
        .take(MAX_TURN_BYTES as u64 + 1)
        .read_to_end(&mut json)
        .ok()?;
    (json.len() <= MAX_TURN_BYTES).then_some(json)
}

/// Writes the turn that `json` reports to `file`, through a temporary file so a reader never
/// sees half of it. False when nothing was written.
///
/// Every thread of the session writes this one file, so what is kept of the task's thread
/// (the one that got the prompt) is not lost to another thread.
pub fn record_turn(file: &Path, json: &str) -> bool {
    from_notify(json, &prompt_of(file)).is_some_and(|turn| keep_turn(file, turn))
}

/// [`record_turn`] for the event that Antigravity gives its `Stop` hook on standard input.
pub fn record_agy_turn(file: &Path, event: impl Read) -> bool {
    read_event(event)
        .and_then(|json| from_agy(&json, &prompt_of(file)))
        .is_some_and(|turn| keep_turn(file, turn))
}

/// [`record_turn`] for the event that the plugin of OpenCode or omp gives on standard input.
pub fn record_event_turn(file: &Path, event: impl Read) -> bool {
    read_event(event)
        .and_then(|json| from_event(&json, &prompt_of(file)))
        .is_some_and(|turn| keep_turn(file, turn))
}

/// The prompt of the run whose turns go to `file`.
fn prompt_of(file: &Path) -> String {
    file.parent()
        .and_then(|dir| fs::read_to_string(dir.join(PROMPT_FILE)).ok())
        .unwrap_or_default()
}

fn keep_turn(file: &Path, mut turn: TurnRecord) -> bool {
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
    fn a_plugin_event_is_a_turn_of_the_thread_that_got_the_prompt() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(PROMPT_FILE), "do \"this\"\nnow\n").expect("prompt");
        let file = dir.path().join("turn.json");
        let event = |thread: &str, turn: &str, message: &str, input: &str| {
            serde_json::json!({
                "thread": thread, "turn": turn, "message": message, "inputs": [input]
            })
            .to_string()
        };
        let keep = |json: &str| record_event_turn(&file, json.as_bytes());

        for bad in [
            "",
            "{}",
            &event("", "1", "m", "x"),
            &event("t", "", "m", "x"),
            &event("t", "1", "", "x"),
            &event("t", "1", &"a".repeat(MAX_TURN_BYTES), "x"),
        ] {
            assert!(!keep(bad), "{bad:.60}");
        }
        assert!(!file.exists());

        assert!(keep(&event("th", "1", "done", "do \"this\"\r\nnow")));
        let turn = read_turn(&file).expect("turn");
        assert_eq!(
            (turn.turn_id.as_str(), turn.message.as_str()),
            ("1", "done")
        );
        assert!(turn.has_prompt);
        // Another thread does not take the place of the task's, and a later turn of it does.
        assert!(!keep(&event("other", "2", "no", "something else")));
        assert!(keep(&event("th", "3", "more", "and now this")));
        let turn = read_turn(&file).expect("turn");
        assert_eq!(turn.message, "more");
        assert!(turn.has_prompt);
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
    fn an_antigravity_turn_is_read_from_its_event_and_transcript() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(PROMPT_FILE), "do \"this\"\nnow\n").expect("prompt");
        let file = dir.path().join("turn.json");
        let transcript = dir.path().join("transcript_full.jsonl");
        let line = |step: u64, source: &str, kind: &str, content: &str| {
            serde_json::json!({
                "step_index": step, "source": source, "type": kind,
                "status": "DONE", "content": content,
            })
            .to_string()
                + "\n"
        };
        let input = |step| line(step, "USER_EXPLICIT", "USER_INPUT", "<USER_REQUEST>x");
        let answer = |step, text| line(step, "MODEL", "PLANNER_RESPONSE", text);
        let event = |changes: serde_json::Value| {
            let mut event = serde_json::json!({
                "conversationId": "c", "rootConversationId": "c", "cwd": "C:\\x", "error": "",
                "executionNum": 0, "fullyIdle": true, "hookEventName": "Stop",
                "lastUserInput": "do \"this\"\r\nnow", "terminationReason": "NO_TOOL_CALL",
                "transcriptPath": transcript,
            });
            for (key, value) in changes.as_object().expect("object") {
                event[key] = value.clone();
            }
            event.to_string()
        };
        let record = |json: String| record_agy_turn(&file, json.as_bytes());

        let mut text = input(0) + &answer(1, "thinking") + "not json\n" + &answer(2, "ONE");
        fs::write(&transcript, &text).expect("transcript");
        for bad in [
            serde_json::json!({ "fullyIdle": false }),
            serde_json::json!({ "terminationReason": "USER_CANCELED" }),
            serde_json::json!({ "terminationReason": "ERROR" }),
            serde_json::json!({ "error": "boom" }),
            serde_json::json!({ "conversationId": "sub" }),
            serde_json::json!({ "transcriptPath": dir.path().join("none") }),
        ] {
            assert!(!record(event(bad.clone())), "{bad}");
        }
        assert!(!file.exists());

        assert!(record(event(serde_json::json!({}))));
        let first = read_turn(&file).expect("turn");
        assert_eq!(
            (&*first.thread_id, &*first.turn_id, &*first.message),
            ("c", "2", "ONE")
        );
        assert!(first.has_prompt);

        // An input without an answer is not the turn before it.
        text += &input(3);
        fs::write(&transcript, &text).expect("transcript");
        assert!(!record(event(serde_json::json!({}))));

        // Only the end of a long transcript is read, from a whole line on.
        let long = "a".repeat(MAX_TRANSCRIPT_BYTES as usize);
        text += &(answer(4, &long) + &answer(5, "TWO"));
        fs::write(&transcript, &text).expect("transcript");
        assert!(record(event(
            serde_json::json!({ "lastUserInput": "more" })
        )));
        let second = read_turn(&file).expect("turn");
        assert_eq!((&*second.turn_id, &*second.message), ("5", "TWO"));
        // The thread of the task keeps its mark, and another one does not replace it.
        assert!(second.has_prompt);
        let other = serde_json::json!({
            "conversationId": "d", "rootConversationId": "d", "lastUserInput": "x",
        });
        assert!(!record(event(other)));

        // The first turn was stopped and reported nothing; the prompt is in an earlier input.
        fs::remove_file(&file).expect("remove");
        let first_input = line(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            "<USER_REQUEST>\ndo \"this\"\nnow\n</USER_REQUEST>",
        );
        let text = first_input + &input(1) + &answer(2, "after all");
        fs::write(&transcript, &text).expect("transcript");
        let go_on = serde_json::json!({ "lastUserInput": "continue" });
        assert!(record(event(go_on.clone())));
        let third = read_turn(&file).expect("turn");
        assert_eq!((&*third.message, third.has_prompt), ("after all", true));

        // A last line that stays half written is given up on, and the rest is read.
        fs::write(&transcript, text + "{\"step_index\":3,").expect("transcript");
        assert!(record(event(go_on)));
        assert_eq!(read_turn(&file).expect("turn").message, "after all");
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
