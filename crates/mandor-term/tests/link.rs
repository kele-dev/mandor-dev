//! The protocol client against a fake core in the same process.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use mandor_term::{CoreRun, Link, ViewEnd};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

#[cfg(windows)]
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
#[cfg(unix)]
use tokio::net::{UnixListener, UnixStream};

const LIMIT: Duration = Duration::from_secs(5);
static COUNTER: AtomicUsize = AtomicUsize::new(0);

async fn lim<F: Future>(what: F) -> F::Output {
    timeout(LIMIT, what).await.expect("no answer within 5 s")
}

fn unique_name() -> String {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let id = std::process::id();
    if cfg!(windows) {
        format!(r"\\.\pipe\mandor-link-test-{id}-{n}")
    } else {
        std::env::temp_dir()
            .join(format!("mandor-link-test-{id}-{n}.sock"))
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(windows)]
fn bind(name: &str) -> NamedPipeServer {
    ServerOptions::new()
        .first_pipe_instance(true)
        .create(name)
        .expect("create pipe")
}

#[cfg(windows)]
async fn accept(server: NamedPipeServer) -> NamedPipeServer {
    server.connect().await.expect("connect pipe");
    server
}

#[cfg(unix)]
fn bind(name: &str) -> UnixListener {
    let _ = std::fs::remove_file(name);
    UnixListener::bind(name).expect("bind socket")
}

#[cfg(unix)]
async fn accept(listener: UnixListener) -> UnixStream {
    listener.accept().await.expect("accept").0
}

/// The fake core: it speaks the same frames, written out here on their own.
struct Core<S> {
    io: S,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Core<S> {
    async fn hello(&mut self, generation: u64) {
        let mut line = Vec::new();
        loop {
            let b = lim(self.io.read_u8()).await.expect("hello byte");
            if b == b'\n' {
                break;
            }
            line.push(b);
        }
        let request: Value = serde_json::from_slice(&line).expect("hello json");
        assert_eq!(request["method"], "hello");
        let answer = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {"version": "0.1.23", "generation": generation},
        });
        lim(self.io.write_all(format!("{answer}\n").as_bytes()))
            .await
            .expect("hello answer");
    }

    async fn frame(&mut self) -> (u32, u8, Vec<u8>) {
        let mut head = [0u8; 9];
        lim(self.io.read_exact(&mut head))
            .await
            .expect("frame head");
        let channel = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
        let len = u32::from_le_bytes([head[5], head[6], head[7], head[8]]) as usize;
        let mut payload = vec![0; len];
        lim(self.io.read_exact(&mut payload))
            .await
            .expect("frame payload");
        (channel, head[4], payload)
    }

    async fn send(&mut self, channel: u32, kind: u8, payload: &[u8]) {
        let mut out = Vec::with_capacity(9 + payload.len());
        out.extend_from_slice(&channel.to_le_bytes());
        out.push(kind);
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(payload);
        lim(self.io.write_all(&out)).await.expect("send frame");
    }

    /// The next JSON-RPC request: its id, its method and its params.
    async fn request(&mut self) -> (u64, String, Value) {
        let (channel, kind, payload) = self.frame().await;
        assert_eq!((channel, kind), (0, 0), "a request is channel 0 DATA");
        let v: Value = serde_json::from_slice(&payload).expect("request json");
        (
            v["id"].as_u64().expect("request id"),
            v["method"].as_str().expect("request method").to_owned(),
            v["params"].clone(),
        )
    }

    async fn answer(&mut self, id: u64, result: Value) {
        let body = json!({"jsonrpc": "2.0", "id": id, "result": result});
        self.send(0, 0, body.to_string().as_bytes()).await;
    }

    async fn fail(&mut self, id: u64, error: Value) {
        let body = json!({"jsonrpc": "2.0", "id": id, "error": error});
        self.send(0, 0, body.to_string().as_bytes()).await;
    }
}

fn record(address: &str) -> Value {
    json!({
        "address": address,
        "state": "live",
        "cols": 80,
        "rows": 24,
        "labels": {},
        "created_ms": 1,
        "cwd": "/",
        "pid": 1,
    })
}

fn sample_run() -> CoreRun {
    CoreRun {
        argv: vec!["claude".into()],
        cwd: std::env::temp_dir(),
        env: BTreeMap::new(),
        labels: BTreeMap::new(),
        cols: 80,
        rows: 24,
        colors: None,
    }
}

fn sink() -> (
    impl FnMut(String) + Send + 'static,
    mpsc::UnboundedReceiver<String>,
) {
    let (tx, rx) = mpsc::unbounded_channel();
    (
        move |text: String| {
            let _ = tx.send(text);
        },
        rx,
    )
}

fn ended() -> (
    impl FnOnce(ViewEnd) + Send + 'static,
    oneshot::Receiver<ViewEnd>,
) {
    let (tx, rx) = oneshot::channel();
    (
        move |end: ViewEnd| {
            let _ = tx.send(end);
        },
        rx,
    )
}

/// Collects output until it has `bytes` bytes.
async fn collect(out: &mut mpsc::UnboundedReceiver<String>, bytes: usize) -> String {
    let mut text = String::new();
    while text.len() < bytes {
        text.push_str(lim(out.recv()).await.expect("output").as_str());
    }
    text
}

#[tokio::test(flavor = "multi_thread")]
async fn run_sends_its_three_flags() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, method, params) = core.request().await;
        core.answer(id, record("t7")).await;
        (method, params)
    });
    let mut link = lim(Link::connect(&name)).await.expect("connect");
    assert_eq!(link.version, "0.1.23");
    let term = lim(link.run(&sample_run())).await.expect("run");
    assert_eq!(term.address, "t7");
    assert_eq!(term.state, "live");

    let (method, params) = lim(server).await.expect("core task");
    assert_eq!(method, "terminal.run");
    assert_eq!(params["rm"], true);
    assert_eq!(params["no_parent"], true);
    assert_eq!(params["no_notify"], true);
    assert_eq!(params["size"], json!({"cols": 80, "rows": 24}));
    assert!(params.get("display").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn attach_sends_its_request_and_hands_over_output() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, method, params) = core.request().await;
        // Output that comes before the answer is kept for the view.
        core.send(5, 0, b"early ").await;
        core.answer(id, json!({"channel": 5})).await;
        core.send(5, 0, b"hello").await;
        // The credit for each of the two frames.
        let first = core.frame().await;
        let second = core.frame().await;
        (method, params, first, second)
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, mut out) = sink();
    let (on_end, _end) = ended();
    let _view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    assert_eq!(lim(collect(&mut out, 11)).await, "early hello");

    let (method, params, first, second) = lim(server).await.expect("core task");
    assert_eq!(method, "terminal.attach");
    assert_eq!(
        params,
        json!({"terminal": "t7", "cols": 80, "rows": 24, "history": 5000})
    );
    assert_eq!((first.0, first.1), (5, 1));
    assert_eq!(first.2, 6u32.to_le_bytes());
    assert_eq!((second.0, second.1), (5, 1));
    assert_eq!(second.2, 5u32.to_le_bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn output_split_inside_a_character_joins_again() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.answer(id, json!({"channel": 5})).await;
        // "é" is C3 A9; the two bytes come in two frames.
        core.send(5, 0, &[0xC3]).await;
        let first = core.frame().await;
        core.send(5, 0, &[0xA9]).await;
        let second = core.frame().await;
        (first, second)
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, mut out) = sink();
    let (on_end, _end) = ended();
    let _view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    assert_eq!(lim(collect(&mut out, 2)).await, "é");
    let (first, second) = lim(server).await.expect("core task");
    assert_eq!(first.2, 1u32.to_le_bytes());
    assert_eq!(second.2, 1u32.to_le_bytes());
}

#[tokio::test(flavor = "multi_thread")]
async fn credit_equals_the_bytes_sent() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.answer(id, json!({"channel": 5})).await;
        let chunks: [&[u8]; 3] = [b"0123456789", b"abcde", b"fghijkl"];
        for chunk in chunks {
            core.send(5, 0, chunk).await;
        }
        let mut credits = Vec::new();
        for _ in 0..3 {
            let (channel, kind, payload) = core.frame().await;
            assert_eq!((channel, kind), (5, 1));
            credits.push(u32::from_le_bytes(payload.try_into().expect("four bytes")));
        }
        credits
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, mut out) = sink();
    let (on_end, _end) = ended();
    let _view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    assert_eq!(lim(collect(&mut out, 22)).await, "0123456789abcdefghijkl");
    assert_eq!(lim(server).await.expect("core task"), vec![10, 5, 7]);
}

#[tokio::test(flavor = "multi_thread")]
async fn input_and_resize_frames_go_out_byte_for_byte() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.answer(id, json!({"channel": 5})).await;
        let input = core.frame().await;
        let resize = core.frame().await;
        (input, resize)
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, _out) = sink();
    let (on_end, _end) = ended();
    let view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    view.write_input(b"ls\r").expect("input");
    view.resize(80, 24).expect("resize");

    let (input, resize) = lim(server).await.expect("core task");
    assert_eq!(input, (5, 0, b"ls\r".to_vec()));
    assert_eq!(resize, (5, 3, vec![0x50, 0x00, 0x18, 0x00]));
}

#[tokio::test(flavor = "multi_thread")]
async fn exit_code_ends_the_view() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.answer(id, json!({"channel": 5})).await;
        core.send(
            5,
            2,
            br#"{"exit_code":7,"finished_ms":1,"reason":"exited","signal":null}"#,
        )
        .await;
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, _out) = sink();
    let (on_end, end) = ended();
    let _view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    assert_eq!(lim(end).await.expect("end"), ViewEnd::Exited(Some(7)));
    lim(server).await.expect("core task");
}

#[tokio::test(flavor = "multi_thread")]
async fn error_kind_comes_from_the_core() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.fail(
            id,
            json!({"code": -32000, "message": "no room", "data": {"kind": "not_found", "hint": "x"}}),
        )
        .await;
        let (id, _, _) = core.request().await;
        core.fail(id, json!({"code": -32000, "message": "no kind"}))
            .await;
    });
    let mut link = lim(Link::connect(&name)).await.expect("connect");
    let first = lim(link.run(&sample_run())).await.expect_err("first run");
    assert_eq!(first.kind, "not_found");
    assert_eq!(first.message, "no room");
    let second = lim(link.run(&sample_run())).await.expect_err("second run");
    assert_eq!(second.kind, "core");
    lim(server).await.expect("core task");
}

#[tokio::test(flavor = "multi_thread")]
async fn kill_of_a_gone_terminal_is_ok() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, method, params) = core.request().await;
        core.fail(
            id,
            json!({"code": -32000, "message": "gone", "data": {"kind": "not_found"}}),
        )
        .await;
        (method, params)
    });
    let mut link = lim(Link::connect(&name)).await.expect("connect");
    lim(link.kill("t7")).await.expect("not_found is success");
    let (method, params) = lim(server).await.expect("core task");
    assert_eq!(method, "terminal.kill");
    assert_eq!(params["terminal"], "t7");
}

#[tokio::test(flavor = "multi_thread")]
async fn wrong_generation_is_refused() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(2).await;
    });
    let err = lim(Link::connect(&name)).await.expect_err("generation 2");
    assert_eq!(err.kind, "generation");
    lim(server).await.expect("core task");
}

#[tokio::test(flavor = "multi_thread")]
async fn ended_pipe_reports_lost() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.answer(id, json!({"channel": 5})).await;
        // The core ends here: the stream is dropped.
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, _out) = sink();
    let (on_end, end) = ended();
    let _view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    assert_eq!(lim(end).await.expect("end"), ViewEnd::Lost);
    lim(server).await.expect("core task");
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_the_view_only_detaches() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.answer(id, json!({"channel": 5})).await;
        // The client's end of the pipe closes when the view is dropped.
        lim(core.io.read_u8()).await.is_err()
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, _out) = sink();
    let (on_end, _end) = ended();
    let view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    drop(view);
    assert!(lim(server).await.expect("core task"));
}

#[tokio::test(flavor = "multi_thread")]
async fn frame_over_16_mib_ends_the_view_as_lost() {
    let name = unique_name();
    let listener = bind(&name);
    let server = tokio::spawn(async move {
        let mut core = Core {
            io: accept(listener).await,
        };
        core.hello(1).await;
        let (id, _, _) = core.request().await;
        core.answer(id, json!({"channel": 5})).await;
        // Only a head: channel 5, kind DATA, length 16 MiB + 1 and no payload.
        let mut head = Vec::new();
        head.extend_from_slice(&5u32.to_le_bytes());
        head.push(0);
        head.extend_from_slice(&(16u32 * 1024 * 1024 + 1).to_le_bytes());
        lim(core.io.write_all(&head)).await.expect("head");
        // Kept open until the test has seen `Lost`: the end must come from the size check.
        core
    });
    let link = lim(Link::connect(&name)).await.expect("connect");
    let (on_out, _out) = sink();
    let (on_end, end) = ended();
    let _view = lim(link.attach("t7", 80, 24, None, on_out, on_end))
        .await
        .expect("attach");
    assert_eq!(lim(end).await.expect("end"), ViewEnd::Lost);
    let _core = lim(server).await.expect("core task");
}
