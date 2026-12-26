//! Adapters: one per CLI. An adapter does no IO. It builds the headless command for a
//! task and decodes the CLI's JSONL into [`AgentEvent`]s, so it can be tested from
//! recorded output in `fixtures/`.

pub mod agy;
pub mod claude;
pub mod codex;
pub mod codex_app;
pub mod env;
pub mod omp;
pub mod opencode;
mod provider;

use std::path::Path;

use mandor_core::{AgentEvent, ApprovalAnswer, CliId, MandorError, TaskSpec, plain_chars};

pub use env::HostEnv;

/// What an adapter may look at while building a command. Building does no IO.
#[derive(Debug, Clone, Copy)]
pub struct BuildCtx<'a> {
    /// Mandor's own environment.
    pub host: &'a HostEnv,
    /// Mandor's data folder. Adapters that need an empty, Mandor-owned folder for a CLI
    /// (so the CLI finds no saved login) name a path under `isolated/`; the runner
    /// creates it before the worker starts.
    pub data_dir: &'a Path,
    /// Someone can answer approval requests while the task runs (a task from the app).
    /// Adapters that support approvals then let the worker ask; others ignore it.
    pub interactive: bool,
}

impl<'a> BuildCtx<'a> {
    pub fn new(host: &'a HostEnv, data_dir: &'a Path) -> Self {
        Self {
            host,
            data_dir,
            interactive: false,
        }
    }

    pub fn interactive(mut self, on: bool) -> Self {
        self.interactive = on;
        self
    }
}

/// Everything needed to start a worker. `env` is the complete environment: the
/// process starts from an empty one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnSpec {
    /// Program name, looked up on the host PATH.
    pub program: &'static str,
    /// Fixed flags only. User or model text never goes here; the prompt goes on stdin.
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub stdin: Vec<u8>,
    /// Keep stdin open until the decoder reports `input_done` (session protocols).
    pub keep_stdin_open: bool,
    /// Folders the runner creates before the start (empty config or state folders).
    pub create_dirs: Vec<std::path::PathBuf>,
    /// Config files the runner writes after `create_dirs`; never a key.
    pub files: Vec<(std::path::PathBuf, Vec<u8>)>,
}

pub trait Adapter: Send + Sync + std::fmt::Debug {
    fn id(&self) -> CliId;

    /// The program looked up on PATH.
    fn program(&self) -> &'static str;

    /// Host variables that hold an API key for this CLI. Any one of them is enough for
    /// some model; which one a task needs can depend on the model.
    fn api_key_vars(&self) -> &'static [&'static str];

    /// Experimental adapters only run when turned on (`MANDOR_EXPERIMENTAL`).
    fn experimental(&self) -> bool {
        false
    }

    /// Builds the command for `spec`. Fails with `auth_missing` when the key for the
    /// chosen login mode is not in the host environment, and never falls back to
    /// another mode.
    fn build(
        &self,
        spec: &TaskSpec,
        prompt: &str,
        ctx: &BuildCtx<'_>,
    ) -> Result<SpawnSpec, MandorError>;

    /// A fresh decoder for one run (decoders keep state).
    fn decoder(&self) -> Box<dyn Decoder>;

    /// The decoder for one run of `spec`. Session protocols need the task to answer the
    /// worker (the prompt, an API key to log in with); building it does no IO.
    fn session_decoder(
        &self,
        _spec: &TaskSpec,
        _prompt: &str,
        _ctx: &BuildCtx<'_>,
    ) -> Result<Box<dyn Decoder>, MandorError> {
        Ok(self.decoder())
    }
}

pub trait Decoder: Send {
    /// Decodes one line of the CLI's stdout.
    fn feed(&mut self, line: &[u8]) -> Vec<AgentEvent>;

    /// For workers started with `keep_stdin_open`: true once the worker needs no more
    /// input and stdin may close.
    fn input_done(&self) -> bool {
        false
    }

    /// Lines to write to the worker's stdin now (each ends with a newline), for session
    /// protocols that answer the worker while it runs. Only read while stdin is open.
    fn take_writes(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }

    /// Answers a pending approval request (queued for [`Decoder::take_writes`]). Returns
    /// false when no such request is pending.
    fn answer(&mut self, _answer: &ApprovalAnswer) -> bool {
        false
    }

    /// True while the worker waits for an answer from the user.
    fn waiting_for_user(&self) -> bool {
        false
    }

    /// Adds a message from the user to the running turn (queued for
    /// [`Decoder::take_writes`]). Returns false when this worker cannot take one now; the
    /// worker's answer comes later as [`AgentEvent::Steered`].
    fn steer(&mut self, _text: &str) -> bool {
        false
    }
}

/// The variable that turns experimental adapters on: a comma-separated list of CLI ids,
/// or `all`.
pub const EXPERIMENTAL_VAR: &str = "MANDOR_EXPERIMENTAL";

/// Whether `cli` is listed in `MANDOR_EXPERIMENTAL`.
pub fn experimental_enabled(host: &HostEnv, cli: CliId) -> bool {
    host.non_empty(EXPERIMENTAL_VAR).is_some_and(|v| {
        v.split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .any(|s| s == "all" || s == cli.as_str())
    })
}

/// The adapters that exist in this version.
pub fn adapter_for(cli: CliId) -> Result<Box<dyn Adapter>, MandorError> {
    match cli {
        CliId::Claude => Ok(Box::new(claude::ClaudeAdapter)),
        CliId::Codex => Ok(Box::new(codex::CodexAdapter)),
        CliId::Agy => Ok(Box::new(agy::AgyAdapter)),
        CliId::Opencode => Ok(Box::new(opencode::OpencodeAdapter)),
        CliId::Omp => Ok(Box::new(omp::OmpAdapter)),
    }
}

/// Parses a stdout line as a JSON object, or returns the event to record instead.
pub(crate) fn parse_line(line: &[u8]) -> Result<serde_json::Value, AgentEvent> {
    let text = String::from_utf8_lossy(line);
    let text = text.trim();
    if text.is_empty() {
        return Err(AgentEvent::Other {
            raw_type: "blank".into(),
        });
    }
    match serde_json::from_str::<serde_json::Value>(text) {
        Ok(v) if v.is_object() => Ok(v),
        _ => Err(AgentEvent::Other {
            raw_type: "non_json".into(),
        }),
    }
}

pub(crate) fn str_field(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(str::to_string)
}

pub(crate) fn u64_field(v: &serde_json::Value, key: &str) -> Option<u64> {
    v.get(key).and_then(serde_json::Value::as_u64)
}

/// The changed lines of one edit, for an event: at most 20 lines and 2,000 characters,
/// without escape sequences and control characters.
#[derive(Debug, Default)]
pub(crate) struct DiffLines {
    text: String,
    lines: usize,
    chars: usize,
}

impl DiffLines {
    const MAX_LINES: usize = 20;
    const MAX_CHARS: usize = 2_000;

    fn put(&mut self, c: char, max_chars: usize) {
        if self.chars < max_chars {
            self.text.push(c);
            self.chars += 1;
        }
    }

    /// Adds every line of `text` with `mark` before it, until the diff is full. Without a
    /// mark the lines are kept as they are, which suits a unified diff.
    pub(crate) fn add(&mut self, mark: Option<char>, text: &str) {
        let lines = text.split_terminator('\n');
        self.add_within(mark, lines, Self::MAX_LINES, Self::MAX_CHARS);
    }

    /// Adds what an edit changed: the lines of `old` and `new` without those both share at
    /// the start and at the end. The removed lines come first, but take at most half of the
    /// room that is left unless the added ones need less: an edit must show its new lines.
    pub(crate) fn replace(&mut self, old: &str, new: &str) {
        let same = |(a, b): &(&str, &str)| a == b;
        let (olds, news) = (old.lines().count(), new.lines().count());
        let start = old.lines().zip(new.lines()).take_while(same).count();
        let end = (old.lines().rev().zip(new.lines().rev()))
            .take(olds.min(news) - start)
            .take_while(same)
            .count();
        let removed = old.lines().skip(start).take(olds - start - end);
        let added = new.lines().skip(start).take(news - start - end);

        // What the added lines would take of the room that is left, to know what they spare.
        let free_lines = Self::MAX_LINES.saturating_sub(self.lines);
        let free_chars = Self::MAX_CHARS.saturating_sub(self.chars);
        let mut need = Self::default();
        need.add_within(Some('+'), added.clone(), free_lines, free_chars);
        // One more for the line break between the two sides.
        let need_chars = need.chars + usize::from(need.lines > 0);
        self.add_within(
            Some('-'),
            removed,
            self.lines + (free_lines / 2).max(free_lines - need.lines),
            self.chars + (free_chars / 2).max(free_chars.saturating_sub(need_chars)),
        );
        self.add_within(Some('+'), added, Self::MAX_LINES, Self::MAX_CHARS);
    }

    fn add_within<'a>(
        &mut self,
        mark: Option<char>,
        lines: impl Iterator<Item = &'a str>,
        max_lines: usize,
        max_chars: usize,
    ) {
        for line in lines {
            // A further line needs room for more than the break before it.
            let broken = usize::from(self.lines > 0);
            if self.lines >= max_lines || self.chars + broken >= max_chars {
                return;
            }
            if self.lines > 0 {
                self.put('\n', max_chars);
            }
            self.lines += 1;
            if let Some(mark) = mark {
                self.put(mark, max_chars);
            }
            plain_chars(line, |c| {
                if c != '\r' {
                    self.put(c, max_chars);
                }
            });
        }
    }

    pub(crate) fn finish(self) -> Option<String> {
        (!self.text.is_empty()).then_some(self.text)
    }
}

/// Shortens a detail string (a shell command, a query) for an event.
pub(crate) fn short(s: &str) -> String {
    const MAX: usize = 200;
    let s = s.trim();
    if s.chars().count() <= MAX {
        s.to_string()
    } else {
        let cut: String = s.chars().take(MAX).collect();
        format!("{cut}...")
    }
}
