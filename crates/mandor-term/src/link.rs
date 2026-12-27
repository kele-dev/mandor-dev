//! Client of the framed protocol of herdr-core: the programs of the terminal panel run in
//! the core, and the app attaches to them over its pipe (or socket on Unix).
//!
//! A connection starts with one JSON line (`hello`); after it, both sides send frames:
//! `[channel u32 LE][kind u8][length u32 LE][payload]`. Channel 0 DATA is one JSON-RPC
//! message; any other channel carries a terminal.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use mandor_core::tr;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
    ReadHalf, WriteHalf,
};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::{MAX_INPUT_BYTES, Utf8Carry, clamp_size, input_too_large, terminal_closed};

const KIND_DATA: u8 = 0;
const KIND_CREDIT: u8 = 1;
const KIND_CLOSE: u8 = 2;
const KIND_RESIZE: u8 = 3;

/// Channel 0 carries the JSON-RPC messages.
const RPC_CHANNEL: u32 = 0;
const HEAD_LEN: usize = 9;
const MAX_FRAME: usize = 16 * 1024 * 1024;
const HELLO: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"hello\",\"params\":{\"framed\":true,\"generation\":1}}\n";
const HELLO_LINE_MAX: usize = 1024 * 1024;
const HELLO_LIMIT: Duration = Duration::from_secs(3);
const CALL_LIMIT: Duration = Duration::from_secs(15);
const RUN_LIMIT: Duration = Duration::from_secs(40);
const HISTORY_LINES: u32 = 5000;

/// A failure of the core or of the link. `kind` is `io`, `timeout`, `generation`, `core`
/// (the core gave no kind), or the kind the core gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreError {
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Colors {
    pub fg: String,
    pub bg: String,
    pub cursor: String,
}

#[derive(Debug, Clone)]
pub struct CoreRun {
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub labels: BTreeMap<String, String>,
    pub cols: u16,
    pub rows: u16,
    pub colors: Option<Colors>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CoreTerminal {
    pub address: String,
    pub state: String,
    pub cols: u16,
    pub rows: u16,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    #[serde(default)]
    pub created_ms: i64,
}

/// A connection to the core that has said hello and waits for requests or an attach.
/// After an error of kind `timeout` or `io` the stream may be out of step: drop the link,
/// do not use it again.
pub struct Link {
    reader: BufReader<ReadHalf<Box<dyn Pipe>>>,
    writer: WriteHalf<Box<dyn Pipe>>,
    next_id: u64,
    /// Frames of terminal channels that came in before the answer of a call.
    early: VecDeque<Frame>,
    pub version: String,
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("version", &self.version)
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewEnd {
    Exited(Option<u32>),
    /// The connection ended; the program may still run.
    Lost,
}

/// An attached terminal. Dropping it detaches: the program keeps running.
pub struct CoreView {
    input: mpsc::UnboundedSender<Frame>,
    channel: u32,
    read_task: JoinHandle<()>,
    write_task: JoinHandle<()>,
}

impl fmt::Debug for CoreView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CoreView")
            .field("channel", &self.channel)
            .finish()
    }
}

/// The stream of the connection: a named pipe on Windows, a Unix socket elsewhere.
trait Pipe: AsyncRead + AsyncWrite + Send + Unpin {}

impl<T> Pipe for T where T: AsyncRead + AsyncWrite + Send + Unpin {}

#[derive(Debug)]
struct Frame {
    channel: u32,
    kind: u8,
    payload: Vec<u8>,
}

impl Link {
    /// Connects to the core on `name` and reads its hello answer.
    pub async fn connect(name: &str) -> Result<Link, CoreError> {
        let stream = open(name).await?;
        let (read, mut writer) = tokio::io::split(stream);
        let mut reader = BufReader::new(read);
        let version = within(HELLO_LIMIT, hello(&mut reader, &mut writer)).await?;
        Ok(Link {
            reader,
            writer,
            next_id: 2,
            early: VecDeque::new(),
            version,
        })
    }

    /// Starts a program in a new terminal, which the core removes when it ends.
    pub async fn run(&mut self, run: &CoreRun) -> Result<CoreTerminal, CoreError> {
        let (cols, rows) = clamp_size(run.cols, run.rows);
        let mut params = json!({
            "argv": run.argv,
            "cwd": run.cwd.to_string_lossy(),
            "env": run.env,
            "labels": run.labels,
            "size": {"cols": cols, "rows": rows},
            "no_parent": true,
            "no_notify": true,
            "rm": true,
        });
        if let Some(colors) = &run.colors {
            params["display"] = display(colors);
        }
        let answer = self.call("terminal.run", params, RUN_LIMIT).await?;
        serde_json::from_value(answer).map_err(|e| io_error(e.to_string()))
    }

    /// The terminals whose program is still running.
    pub async fn live(&mut self) -> Result<Vec<CoreTerminal>, CoreError> {
        let answer = self.call("terminal.list", json!({}), CALL_LIMIT).await?;
        let all: Vec<CoreTerminal> = serde_json::from_value(answer["terminals"].clone())
            .map_err(|e| io_error(e.to_string()))?;
        Ok(all.into_iter().filter(|t| t.state == "live").collect())
    }

    /// Ends the terminal. A terminal that is already gone counts as ended.
    pub async fn kill(&mut self, address: &str) -> Result<(), CoreError> {
        match self
            .call("terminal.kill", json!({"terminal": address}), CALL_LIMIT)
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if e.kind == "not_found" => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Attaches to a terminal and consumes the link: its frames now go to the tasks of the
    /// view. `on_end` is called once, when the program ends or the connection does.
    pub async fn attach<O, X>(
        mut self,
        address: &str,
        cols: u16,
        rows: u16,
        colors: Option<&Colors>,
        on_output: O,
        on_end: X,
    ) -> Result<CoreView, CoreError>
    where
        O: FnMut(String) + Send + 'static,
        X: FnOnce(ViewEnd) + Send + 'static,
    {
        let (cols, rows) = clamp_size(cols, rows);
        let mut params = json!({
            "terminal": address,
            "cols": cols,
            "rows": rows,
            "history": HISTORY_LINES,
        });
        if let Some(colors) = colors {
            params["display"] = display(colors);
        }
        let answer = self.call("terminal.attach", params, CALL_LIMIT).await?;
        let channel = answer["channel"]
            .as_u64()
            .and_then(|c| u32::try_from(c).ok())
            .ok_or_else(|| {
                io_error(tr("the core gave no channel", "core tidak memberi channel"))
            })?;

        let (input, queue) = mpsc::unbounded_channel();
        let write_task = tokio::spawn(write_loop(self.writer, queue));
        let read_task = tokio::spawn(read_loop(
            self.reader,
            self.early,
            channel,
            input.clone(),
            on_output,
            on_end,
        ));
        Ok(CoreView {
            input,
            channel,
            read_task,
            write_task,
        })
    }

    async fn call(
        &mut self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, CoreError> {
        let id = self.next_id;
        self.next_id += 1;
        let body = serde_json::to_vec(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }))
        .map_err(|e| io_error(e.to_string()))?;
        within(limit, self.exchange(id, &body)).await
    }

    async fn exchange(&mut self, id: u64, body: &[u8]) -> Result<Value, CoreError> {
        write_frame(&mut self.writer, RPC_CHANNEL, KIND_DATA, body)
            .await
            .map_err(io_err)?;
        loop {
            let frame = read_frame(&mut self.reader).await.map_err(io_err)?;
            if frame.channel != RPC_CHANNEL {
                self.early.push_back(frame);
                continue;
            }
            if frame.kind != KIND_DATA {
                continue;
            }
            let Ok(message) = serde_json::from_slice::<Value>(&frame.payload) else {
                continue;
            };
            if message["id"].as_u64() != Some(id) {
                continue;
            }
            return match error_of(&message) {
                Some(e) => Err(e),
                None => Ok(message["result"].clone()),
            };
        }
    }
}

impl CoreView {
    /// Sends what the user typed or pasted. Nothing else may call this.
    pub fn write_input(&self, data: &[u8]) -> Result<(), String> {
        if data.len() > MAX_INPUT_BYTES {
            return Err(input_too_large().into());
        }
        self.send(KIND_DATA, data.to_vec())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), String> {
        let (cols, rows) = clamp_size(cols, rows);
        let mut payload = Vec::with_capacity(4);
        payload.extend_from_slice(&cols.to_le_bytes());
        payload.extend_from_slice(&rows.to_le_bytes());
        self.send(KIND_RESIZE, payload)
    }

    fn send(&self, kind: u8, payload: Vec<u8>) -> Result<(), String> {
        self.input
            .send(Frame {
                channel: self.channel,
                kind,
                payload,
            })
            .map_err(|_| terminal_closed().into())
    }
}

/// Dropping the view ends its tasks; the program on the core keeps running.
impl Drop for CoreView {
    fn drop(&mut self) {
        self.read_task.abort();
        self.write_task.abort();
    }
}

#[cfg(windows)]
async fn open(name: &str) -> Result<Box<dyn Pipe>, CoreError> {
    use std::time::Instant;
    use tokio::net::windows::named_pipe::ClientOptions;
    use tokio::time::sleep;

    /// `ERROR_PIPE_BUSY`: every instance of the pipe is taken at the moment.
    const ERROR_PIPE_BUSY: i32 = 231;
    /// How long `open` retries while every instance of the pipe is busy.
    const BUSY_LIMIT: Duration = Duration::from_secs(2);
    const BUSY_RETRY: Duration = Duration::from_millis(50);
    let started = Instant::now();
    let client = loop {
        match ClientOptions::new().open(name) {
            Ok(client) => break client,
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && started.elapsed() < BUSY_LIMIT =>
            {
                sleep(BUSY_RETRY).await;
            }
            Err(e) => return Err(io_err(e)),
        }
    };
    let pipe: Box<dyn Pipe> = Box::new(client);
    Ok(pipe)
}

#[cfg(not(windows))]
async fn open(name: &str) -> Result<Box<dyn Pipe>, CoreError> {
    let stream = tokio::net::UnixStream::connect(name)
        .await
        .map_err(io_err)?;
    let pipe: Box<dyn Pipe> = Box::new(stream);
    Ok(pipe)
}

async fn hello<R, W>(reader: &mut R, writer: &mut W) -> Result<String, CoreError>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    writer.write_all(HELLO).await.map_err(io_err)?;
    writer.flush().await.map_err(io_err)?;
    let line = read_hello_line(reader).await?;
    let answer: Value = serde_json::from_slice(&line).map_err(|e| io_error(e.to_string()))?;
    if let Some(e) = error_of(&answer) {
        return Err(e);
    }
    let result = &answer["result"];
    let generation = result["generation"].as_u64().unwrap_or_default();
    if generation != 1 {
        return Err(CoreError {
            kind: "generation".into(),
            message: tr!(
                "the core speaks generation {generation}, not 1",
                "core memakai generasi {generation}, bukan 1"
            ),
        });
    }
    result["version"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| io_error(tr("the core gave no version", "core tidak memberi versi")))
}

/// Reads the hello answer up to its newline. It reads through the same buffer as the
/// frames that follow, so no byte after the line is lost.
async fn read_hello_line<R: AsyncBufRead + Unpin>(reader: &mut R) -> Result<Vec<u8>, CoreError> {
    let mut line = Vec::new();
    loop {
        let buf = reader.fill_buf().await.map_err(io_err)?;
        if buf.is_empty() {
            return Err(closed());
        }
        match buf.iter().position(|&b| b == b'\n') {
            Some(i) => {
                line.extend_from_slice(&buf[..i]);
                reader.consume(i + 1);
                return Ok(line);
            }
            None => {
                line.extend_from_slice(buf);
                let n = buf.len();
                reader.consume(n);
            }
        }
        if line.len() > HELLO_LINE_MAX {
            return Err(io_error(tr(
                "the hello answer of the core is too large",
                "jawaban hello dari core terlalu besar",
            )));
        }
    }
}

async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Frame> {
    let mut head = [0u8; HEAD_LEN];
    reader.read_exact(&mut head).await?;
    let channel = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let kind = head[4];
    let len = u32::from_le_bytes([head[5], head[6], head[7], head[8]]) as usize;
    // Refused before the buffer for it exists.
    if len > MAX_FRAME {
        return Err(too_large());
    }
    let mut payload = vec![0; len];
    reader.read_exact(&mut payload).await?;
    Ok(Frame {
        channel,
        kind,
        payload,
    })
}

async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    channel: u32,
    kind: u8,
    payload: &[u8],
) -> io::Result<()> {
    if payload.len() > MAX_FRAME {
        return Err(too_large());
    }
    let mut head = [0u8; HEAD_LEN];
    head[..4].copy_from_slice(&channel.to_le_bytes());
    head[4] = kind;
    head[5..].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    writer.write_all(&head).await?;
    writer.write_all(payload).await?;
    writer.flush().await
}

/// Sends the frames of the view in the order they were queued. A failed write ends the
/// task; the next input then reports that the terminal is closed.
async fn write_loop<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut queue: mpsc::UnboundedReceiver<Frame>,
) {
    while let Some(frame) = queue.recv().await {
        if write_frame(&mut writer, frame.channel, frame.kind, &frame.payload)
            .await
            .is_err()
        {
            break;
        }
    }
}

/// Reads the output of one terminal: each DATA is answered with CREDIT for its bytes.
/// `early` holds the frames that came before the attach answer, and they go first.
async fn read_loop<R, O, X>(
    mut reader: R,
    mut early: VecDeque<Frame>,
    channel: u32,
    credit: mpsc::UnboundedSender<Frame>,
    mut on_output: O,
    on_end: X,
) where
    R: AsyncRead + Unpin,
    O: FnMut(String),
    X: FnOnce(ViewEnd),
{
    let mut carry = Utf8Carry::default();
    loop {
        let frame = match early.pop_front() {
            Some(frame) => frame,
            None => match read_frame(&mut reader).await {
                Ok(frame) => frame,
                Err(_) => return on_end(ViewEnd::Lost),
            },
        };
        if frame.channel != channel {
            continue;
        }
        match frame.kind {
            KIND_DATA => {
                let consumed = (frame.payload.len() as u32).to_le_bytes().to_vec();
                // The writer may already have ended; the view then reports it on input.
                let _ = credit.send(Frame {
                    channel,
                    kind: KIND_CREDIT,
                    payload: consumed,
                });
                let text = carry.push(&frame.payload);
                if !text.is_empty() {
                    on_output(text);
                }
            }
            KIND_CLOSE => {
                let rest = carry.finish();
                if !rest.is_empty() {
                    on_output(rest);
                }
                // A negative code arrives as its 32-bit pattern.
                let code = serde_json::from_slice::<Value>(&frame.payload)
                    .ok()
                    .and_then(|v| v["exit_code"].as_i64())
                    .map(|c| c as u32);
                return on_end(ViewEnd::Exited(code));
            }
            _ => {}
        }
    }
}

/// Runs one exchange under its time limit; the limit covers the whole exchange.
async fn within<T>(
    limit: Duration,
    what: impl Future<Output = Result<T, CoreError>>,
) -> Result<T, CoreError> {
    match timeout(limit, what).await {
        Ok(result) => result,
        Err(_) => Err(timed_out()),
    }
}

fn display(colors: &Colors) -> Value {
    json!({
        "fg": colors.fg,
        "bg": colors.bg,
        "cursor": colors.cursor,
        "cell": null,
    })
}

fn error_of(answer: &Value) -> Option<CoreError> {
    let error = answer.get("error").filter(|e| !e.is_null())?;
    let kind = error["data"]["kind"]
        .as_str()
        .filter(|k| !k.is_empty())
        .unwrap_or("core");
    Some(CoreError {
        kind: kind.to_owned(),
        message: error["message"].as_str().unwrap_or_default().to_owned(),
    })
}

fn io_error(message: impl Into<String>) -> CoreError {
    CoreError {
        kind: "io".into(),
        message: message.into(),
    }
}

fn io_err(e: io::Error) -> CoreError {
    if e.kind() == io::ErrorKind::UnexpectedEof {
        closed()
    } else {
        io_error(e.to_string())
    }
}

fn closed() -> CoreError {
    io_error(tr("the core closed the connection", "core menutup koneksi"))
}

fn timed_out() -> CoreError {
    CoreError {
        kind: "timeout".into(),
        message: tr(
            "the core did not answer in time",
            "core tidak menjawab tepat waktu",
        )
        .into(),
    }
}

fn too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        tr(
            "a frame of the core is larger than 16 MiB",
            "frame dari core lebih besar dari 16 MiB",
        ),
    )
}
