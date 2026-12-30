//! Process supervision: spawn a worker, feed it its prompt, read its output, enforce the
//! time limits and make sure no process of the worker's tree outlives its task.
//!
//! - Unix: the worker leads a new process group. Soft stop is SIGINT to the group, hard
//!   kill is SIGKILL to the group, and the group is killed again after the leader exits.
//! - Windows: the worker runs in a Job Object (kill on close) and a new process group.
//!   Soft stop is CTRL_BREAK to the group (best effort), hard kill terminates the job.
//!   Waiting on a job waits for every process in it, so a leftover child keeps the run
//!   open until the idle limit stops it.
//!
//! The environment starts empty: only `ProcSpec::env` reaches the worker.

use std::ffi::OsStr;
use std::future::Future;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Notify, mpsc};
use tokio::time::{Instant, sleep_until, timeout};

/// Opens a web address in the user's browser. The caller has checked that it is one: Windows would open
/// a file or another program just as well.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn open_in_browser(address: &str) -> io::Result<()> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (open, address) = (wide("open"), wide(address));
    let none = std::ptr::null();
    // SAFETY: both strings end in a zero and live until the call returns; null is allowed for the others.
    let done = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            open.as_ptr(),
            address.as_ptr(),
            none,
            none,
            SW_SHOWNORMAL,
        )
    };
    // Above 32 means that it worked.
    if done as usize > 32 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The window is only for Windows; this keeps its code building elsewhere.
#[cfg(not(windows))]
pub fn open_in_browser(_address: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Default cap for one stdout line: longer lines are cut and the rest is skipped.
pub const DEFAULT_MAX_LINE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub total: Duration,
    pub idle: Duration,
    pub grace: Duration,
    pub max_line_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            total: Duration::from_secs(15 * 60),
            idle: Duration::from_secs(120),
            grace: Duration::from_secs(10),
            max_line_bytes: DEFAULT_MAX_LINE_BYTES,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcSpec {
    /// Resolved program path (see [`resolve_program`]).
    pub program: PathBuf,
    /// Fixed flags only; never user or model text.
    pub args: Vec<String>,
    /// The complete environment of the worker.
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    /// Written to stdin, which is then closed (see `keep_stdin_open`).
    pub stdin: Vec<u8>,
    /// Keep stdin open after writing until `on_line` returns true or the run stops.
    /// For workers that end their session when stdin closes (omp in RPC mode), and for
    /// session protocols that get more input while they run (see [`run_with_input`]).
    pub keep_stdin_open: bool,
    pub limits: Limits,
    /// One last argument for a shell command (`sh -c CMD`, `cmd.exe /C CMD`). On Windows it
    /// is appended to the command line as it is, because `cmd.exe` does not follow the
    /// usual quoting rules; on Unix it is one more argument. Never used for workers.
    pub shell_command: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The worker exited by itself.
    Exited,
    TimeoutTotal,
    TimeoutIdle,
    Cancelled,
    /// The caller said the worker has cost what it may.
    Budget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcOutcome {
    pub stop: Stop,
    /// Exit code, if the process exited normally.
    pub code: Option<i32>,
    /// Unix signal that ended the process, if any.
    pub signal: Option<i32>,
    pub pid: Option<u32>,
    /// True when the soft stop was not enough and the tree was killed.
    pub hard_killed: bool,
}

/// Finds `name` on `path_var` (the worker's PATH, not necessarily Mandor's own).
/// On Windows this also finds `.exe` and `.cmd` shims through PATHEXT.
pub fn resolve_program(name: &str, path_var: Option<&str>, cwd: &Path) -> Option<PathBuf> {
    let path_var = path_var?;
    which::which_in(name, Some(OsStr::new(path_var)), cwd).ok()
}

/// The user's own PATH as Windows holds it now. A process keeps the PATH of the moment it
/// started, so a folder that an installer added since is missing there.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn user_path() -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let (key, name) = (wide("Environment"), wide("Path"));
    // The longest value of a variable, with its end.
    let mut text = vec![0u16; 32_768];
    let mut bytes = u32::try_from(text.len() * 2).ok()?;
    // SAFETY: both names end in a zero, and `bytes` is the size of the buffer. The value comes
    // back with the variables in it replaced, and ends in a zero.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let end = text.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&text[..end]))
}

#[cfg(not(windows))]
pub fn user_path() -> Option<String> {
    None
}

/// Runs the worker to the end. `on_line` gets every stdout line (without the newline)
/// and whether it was cut at `max_line_bytes`; it returns true once the worker needs no
/// more input, which closes stdin when `keep_stdin_open` is set. stderr is copied to
/// `stderr_out`. The run stops when the worker exits, a limit is reached or `cancel`
/// resolves.
pub async fn run<F, W, C>(
    spec: ProcSpec,
    on_line: F,
    stderr_out: W,
    cancel: C,
) -> io::Result<ProcOutcome>
where
    F: FnMut(&[u8], bool) -> bool,
    W: AsyncWrite + Unpin + Send + 'static,
    C: Future<Output = ()>,
{
    run_with_input(spec, on_line, stderr_out, cancel, Input::none()).await
}

/// Stops a worker's whole process tree by the worker's pid. On Unix the worker leads its
/// own process group; on Windows the Job Object normally takes the tree with its owner,
/// and taskkill is the fallback from another process.
#[cfg(unix)]
#[allow(unsafe_code)]
pub fn kill_tree(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: a negative pid addresses the process group led by the worker.
    let r = unsafe { libc::kill(-pid, libc::SIGKILL) };
    r == 0
}

#[cfg(windows)]
pub fn kill_tree(pid: u32) -> bool {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new("taskkill");
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // No console window when the desktop app runs this.
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd.status().is_ok_and(|s| s.success())
}

#[cfg(not(any(unix, windows)))]
pub fn kill_tree(_pid: u32) -> bool {
    false
}

/// Stops a worker's tree only when the process with this pid still has the start time that
/// the task recorded. A pid can be given to another program after the worker ended, and
/// that program must not be stopped. Without a recorded start time nothing is stopped:
/// leaving a worker is the smaller harm.
pub fn kill_left_worker(pid: u32, started: Option<i64>) -> bool {
    started.is_some() && process_started(pid) == started && kill_tree(pid)
}

/// The process tree of a program that something else spawned (a pseudo-terminal), where the
/// wrappers of [`run`] cannot be used. Windows: a Job Object that kills on close, so the tree
/// also ends when this process dies. Unix: the process group that the program leads.
#[derive(Debug)]
pub struct Job(isize);

#[cfg(windows)]
impl Job {
    /// Takes the process into a new job; what it starts from now on is in it too.
    #[allow(unsafe_code)]
    pub fn assign(process: std::os::windows::io::RawHandle) -> io::Result<Self> {
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        // SAFETY: no name and no security attributes; the handle is checked and owned by Job.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Self(handle as isize);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = u32::try_from(std::mem::size_of_val(&info)).map_err(io::Error::other)?;
        // SAFETY: the pointer and size describe `info`, which lives until the call returns.
        let limited = unsafe {
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                size,
            )
        };
        // SAFETY: both handles are valid; the caller owns the process handle.
        if limited == 0 || unsafe { AssignProcessToJobObject(handle, process.cast()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Ends every process of the tree; it does not wait for them.
    #[allow(unsafe_code)]
    pub fn terminate(&self) {
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;
        // SAFETY: the handle is open as long as `self`.
        unsafe { TerminateJobObject(self.0 as _, 1) };
    }

    /// Whether no process of the tree runs. A count that cannot be read is not empty.
    #[allow(unsafe_code)]
    pub fn is_empty(&self) -> bool {
        use windows_sys::Win32::System::JobObjects::{
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JobObjectBasicAccountingInformation,
            QueryInformationJobObject,
        };
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        let Ok(size) = u32::try_from(std::mem::size_of_val(&info)) else {
            return false;
        };
        // SAFETY: the pointer and size describe `info`; no returned length is asked for.
        let read = unsafe {
            QueryInformationJobObject(
                self.0 as _,
                JobObjectBasicAccountingInformation,
                std::ptr::from_mut(&mut info).cast(),
                size,
                std::ptr::null_mut(),
            )
        };
        read != 0 && info.ActiveProcesses == 0
    }
}

#[cfg(windows)]
impl Drop for Job {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: the handle comes from CreateJobObjectW and is closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0 as _) };
    }
}

#[cfg(unix)]
impl Job {
    /// The group of a program that leads its own session, as one in a pseudo-terminal does.
    pub fn group(pid: u32) -> io::Result<Self> {
        isize::try_from(pid).map(Self).map_err(io::Error::other)
    }

    pub fn terminate(&self) {
        if let Ok(pid) = u32::try_from(self.0) {
            kill_tree(pid);
        }
    }

    #[allow(unsafe_code)]
    pub fn is_empty(&self) -> bool {
        let Ok(pid) = libc::pid_t::try_from(self.0) else {
            return false;
        };
        // SAFETY: signal 0 to a negative pid only asks whether the group exists.
        let r = unsafe { libc::kill(-pid, 0) };
        r != 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }
}

/// More input for a worker started with `keep_stdin_open`, while it runs.
#[derive(Debug)]
pub struct Input {
    /// Every message is written to stdin as it is (the sender adds the newline). Input
    /// that arrives after stdin closed is dropped.
    pub rx: mpsc::UnboundedReceiver<Vec<u8>>,
    /// While true, the idle limit does not run: the worker is waiting for the user (an
    /// approval), not stuck. The total limit still applies.
    pub hold_idle: Arc<AtomicBool>,
    /// `notify_one` stops the worker the way a time limit does. Output that is waiting and
    /// an exit that already happened are taken first.
    pub budget: Arc<Notify>,
}

impl Input {
    /// No input and no hold.
    pub fn none() -> Self {
        let (_tx, rx) = mpsc::unbounded_channel();
        Self {
            rx,
            hold_idle: Arc::new(AtomicBool::new(false)),
            budget: Arc::new(Notify::new()),
        }
    }
}

/// Like [`run`], for session protocols that get more input while they run.
pub async fn run_with_input<F, W, C>(
    spec: ProcSpec,
    on_line: F,
    stderr_out: W,
    cancel: C,
    input: Input,
) -> io::Result<ProcOutcome>
where
    F: FnMut(&[u8], bool) -> bool,
    W: AsyncWrite + Unpin + Send + 'static,
    C: Future<Output = ()>,
{
    run_with_input_started(spec, on_line, stderr_out, cancel, input, |_| {}).await
}

/// Like [`run_with_input`], and `started` is called with the worker's pid once it is
/// spawned, before its output is read.
pub async fn run_with_input_started<F, W, C, S>(
    spec: ProcSpec,
    mut on_line: F,
    stderr_out: W,
    cancel: C,
    input: Input,
    started: S,
) -> io::Result<ProcOutcome>
where
    F: FnMut(&[u8], bool) -> bool,
    W: AsyncWrite + Unpin + Send + 'static,
    C: Future<Output = ()>,
    S: FnOnce(Option<u32>),
{
    let limits = spec.limits;
    let Input {
        rx: mut input,
        hold_idle,
        budget,
    } = input;
    let mut child = spawn_retrying(&spec).await?;
    let pid = child.id();
    started(pid);

    // Held until this function returns, except while the worker waits for the user.
    let mut awake = Awake::new();
    let mut awake_failed = awake.is_none();

    let start = Instant::now();
    let activity = Arc::new(AtomicU64::new(0));

    // Dropping or firing `close_tx` closes stdin when it is kept open.
    let (close_tx, close_rx) = tokio::sync::oneshot::channel::<()>();
    let mut close_tx = Some(close_tx);
    if let Some(mut stdin) = child.stdin().take() {
        let first = spec.stdin;
        let keep_open = spec.keep_stdin_open;
        tokio::spawn(async move {
            // A worker that does not read stdin may close it early; that is not an error.
            let _ = stdin.write_all(&first).await;
            let _ = stdin.flush().await;
            if keep_open {
                let mut close_rx = close_rx;
                let mut input_open = true;
                loop {
                    tokio::select! {
                        biased;
                        _ = &mut close_rx => break,
                        msg = input.recv(), if input_open => match msg {
                            Some(bytes) => {
                                if stdin.write_all(&bytes).await.is_err()
                                    || stdin.flush().await.is_err()
                                {
                                    break;
                                }
                            }
                            None => input_open = false,
                        },
                    }
                }
            }
            let _ = stdin.shutdown().await;
        });
    }

    let (tx, mut rx) = mpsc::channel::<(Vec<u8>, bool)>(256);
    if let Some(stdout) = child.stdout().take() {
        tokio::spawn(read_lines(
            stdout,
            tx,
            limits.max_line_bytes,
            activity.clone(),
            start,
        ));
    } else {
        drop(tx);
    }
    let stderr_task = child
        .stderr()
        .take()
        .map(|stderr| tokio::spawn(copy_stderr(stderr, stderr_out, activity.clone(), start)));

    let mut total_deadline = start + limits.total;
    let tick = (limits.idle / 4).clamp(Duration::from_millis(20), Duration::from_millis(250));
    let mut idle_tick = tokio::time::interval(tick);
    // After a sleep of the computer one tick is enough, not all that were missed.
    idle_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let sleep_gap = (limits.idle / 2).min(SLEEP_GAP);
    let mut last_tick = start;
    let mut stdout_open = true;
    let mut status: Option<ExitStatus> = None;
    tokio::pin!(cancel);
    let over_budget = budget.notified();
    tokio::pin!(over_budget);

    let stop = loop {
        tokio::select! {
            biased;
            _ = &mut cancel => break Stop::Cancelled,
            msg = rx.recv(), if stdout_open => match msg {
                Some((line, cut)) => feed(&mut on_line, &mut close_tx, &line, cut),
                None => stdout_open = false,
            },
            res = child.wait() => {
                status = Some(res?);
                break Stop::Exited;
            }
            _ = &mut over_budget => break Stop::Budget,
            // Before the time limit: after a sleep both are due, and the limit must move first.
            _ = idle_tick.tick() => {
                let gap = last_tick.elapsed();
                last_tick = Instant::now();
                if gap >= sleep_gap {
                    // Nothing ran meanwhile, the worker no more than this loop: the lid was
                    // closed. Windows and macOS count that time, so it must not use up the limits.
                    total_deadline += gap;
                    touch(&activity, start);
                }
                if hold_idle.load(Ordering::Relaxed) {
                    // Waiting for the user counts as activity, and the system may sleep.
                    touch(&activity, start);
                    awake = None;
                } else if awake.is_none() && !awake_failed {
                    awake = Awake::new();
                    awake_failed = awake.is_none();
                }
                let last = Duration::from_millis(activity.load(Ordering::Relaxed));
                if start.elapsed().saturating_sub(last) >= limits.idle {
                    break Stop::TimeoutIdle;
                }
            }
            _ = sleep_until(total_deadline) => break Stop::TimeoutTotal,
        }
    };

    let mut hard_killed = false;
    if stop != Stop::Exited {
        // Let a worker that waits on stdin see the end of its input too.
        close_tx.take();
        soft_stop(child.as_ref());
        let grace_deadline = Instant::now() + limits.grace;
        loop {
            tokio::select! {
                biased;
                msg = rx.recv(), if stdout_open => match msg {
                    Some((line, cut)) => feed(&mut on_line, &mut close_tx, &line, cut),
                    None => stdout_open = false,
                },
                res = child.wait() => {
                    status = res.ok();
                    break;
                }
                _ = sleep_until(grace_deadline) => {
                    hard_killed = true;
                    let _ = child.start_kill();
                    status = timeout(Duration::from_secs(5), child.wait())
                        .await
                        .ok()
                        .and_then(Result::ok);
                    break;
                }
            }
        }
    }

    // No process of the tree may outlive the task.
    kill_leftovers(child.as_mut());

    // Drain what the worker wrote before it ended.
    let drain_deadline = Instant::now() + Duration::from_secs(2);
    while stdout_open {
        match timeout(
            drain_deadline.saturating_duration_since(Instant::now()),
            rx.recv(),
        )
        .await
        {
            Ok(Some((line, cut))) => feed(&mut on_line, &mut close_tx, &line, cut),
            Ok(None) | Err(_) => stdout_open = false,
        }
    }
    drop(child);
    if let Some(task) = stderr_task {
        let _ = timeout(Duration::from_secs(2), task).await;
    }

    let (code, signal) = match status {
        Some(s) => (s.code(), exit_signal(&s)),
        None => (None, None),
    };
    Ok(ProcOutcome {
        stop,
        code,
        signal,
        pid,
        hard_killed,
    })
}

/// The loop that watches a worker looks at the clock several times a second. When it did not get
/// to that for this long (or for half the idle limit), the computer slept.
const SLEEP_GAP: Duration = Duration::from_secs(10);

/// Keeps the system from sleeping while a task runs (the display may still turn off). A power
/// request belongs to the process, not to a thread, so it holds when an async task changes thread.
#[cfg(windows)]
#[derive(Debug)]
pub struct Awake(isize);

#[cfg(windows)]
impl Awake {
    /// None when the request could not be made: the run goes on without it.
    #[allow(unsafe_code)]
    pub fn new() -> Option<Self> {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Power::{
            PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
        };
        use windows_sys::Win32::System::Threading::{
            POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
        };
        // POWER_REQUEST_CONTEXT_VERSION of the SDK (its module is not enabled here).
        const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;
        let reason: Vec<u16> = "Mandor is running a task\0".encode_utf16().collect();
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: reason.as_ptr().cast_mut(),
            },
        };
        // SAFETY: the context and the reason buffer live until the call returns.
        let handle = unsafe { PowerCreateRequest(&context) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return None;
        }
        // SAFETY: the handle was just created and is valid until it is closed here or in drop.
        if unsafe { PowerSetRequest(handle, PowerRequestSystemRequired) } == 0 {
            // SAFETY: the handle is not used again.
            unsafe { CloseHandle(handle) };
            return None;
        }
        Some(Self(handle as isize))
    }
}

#[cfg(windows)]
impl Drop for Awake {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Power::{PowerClearRequest, PowerRequestSystemRequired};
        let handle = self.0 as *mut std::ffi::c_void;
        // SAFETY: the handle comes from PowerCreateRequest and is cleared and closed once.
        unsafe {
            PowerClearRequest(handle, PowerRequestSystemRequired);
            CloseHandle(handle);
        }
    }
}

/// Other systems have no such request: the desktop app is Windows only.
#[cfg(not(windows))]
#[derive(Debug)]
pub struct Awake;

#[cfg(not(windows))]
impl Awake {
    pub fn new() -> Option<Self> {
        None
    }
}

/// Passes one line on, and closes a kept-open stdin once `on_line` says input is done.
fn feed<F: FnMut(&[u8], bool) -> bool>(
    on_line: &mut F,
    close_tx: &mut Option<tokio::sync::oneshot::Sender<()>>,
    line: &[u8],
    cut: bool,
) {
    if on_line(line, cut) {
        close_tx.take();
    }
}

/// Spawns, retrying briefly on "text file busy": on Linux an executable that was just
/// written (for example by a CLI updating itself) can be busy for a moment while another
/// thread forks.
async fn spawn_retrying(spec: &ProcSpec) -> io::Result<Box<dyn ChildWrapper>> {
    const ETXTBSY: i32 = 26;
    let mut attempt = 0;
    loop {
        match spawn(spec) {
            Err(e)
                if cfg!(target_os = "linux")
                    && e.raw_os_error() == Some(ETXTBSY)
                    && attempt < 10 =>
            {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            other => return other,
        }
    }
}

/// Runs a short command to its end and collects its output. Dropping the future kills the
/// command. On Windows that takes its children along: the `git.exe` on PATH is a launcher,
/// and the real git would go on and keep its files locked.
pub async fn output(mut cmd: tokio::process::Command) -> io::Result<std::process::Output> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut wrap = CommandWrap::from(cmd);
    #[cfg(windows)]
    {
        wrap.wrap(process_wrap::tokio::CreationFlags(no_window()));
        wrap.wrap(process_wrap::tokio::JobObject);
    }
    wrap.wrap(KillOnDrop);
    let mut child = wrap.spawn()?;
    let mut out = child.stdout().take().ok_or(io::ErrorKind::BrokenPipe)?;
    let mut err = child.stderr().take().ok_or(io::ErrorKind::BrokenPipe)?;
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    // The inner child: waiting on the job would also wait for a daemon the command left.
    let (status, _, _) = tokio::try_join!(
        child.inner_mut().wait(),
        out.read_to_end(&mut stdout),
        err.read_to_end(&mut stderr),
    )?;
    Ok(std::process::Output {
        status,
        stdout,
        stderr,
    })
}

fn spawn(spec: &ProcSpec) -> io::Result<Box<dyn ChildWrapper>> {
    let mut cmd = tokio::process::Command::new(&spec.program);
    cmd.args(&spec.args);
    if let Some(line) = &spec.shell_command {
        #[cfg(windows)]
        {
            cmd.raw_arg(line);
        }
        #[cfg(not(windows))]
        {
            cmd.arg(line);
        }
    }
    cmd.env_clear()
        .envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut wrap = CommandWrap::from(cmd);
    #[cfg(unix)]
    {
        wrap.wrap(process_wrap::tokio::ProcessGroup::leader());
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
        let flags = CREATE_NEW_PROCESS_GROUP | no_window();
        wrap.wrap(process_wrap::tokio::CreationFlags(flags));
        wrap.wrap(process_wrap::tokio::JobObject);
    }
    wrap.wrap(KillOnDrop);
    wrap.spawn()
}

/// `CREATE_NO_WINDOW` when this process has no console, like the desktop app: Windows would open
/// a console window for every program, half a second each. A console is shared, for `soft_stop`.
#[cfg(windows)]
#[allow(unsafe_code)]
fn no_window() -> u32 {
    use windows_sys::Win32::System::{Console::GetConsoleCP, Threading::CREATE_NO_WINDOW};
    // SAFETY: plain Win32 call without arguments; it gives 0 when there is no console.
    if unsafe { GetConsoleCP() } == 0 {
        CREATE_NO_WINDOW
    } else {
        0
    }
}

#[cfg(unix)]
fn soft_stop(child: &dyn ChildWrapper) {
    // SIGINT to the whole group, like Ctrl+C in a terminal.
    let _ = child.signal(libc::SIGINT);
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn soft_stop(child: &dyn ChildWrapper) {
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    if let Some(pid) = child.id() {
        // SAFETY: plain Win32 call with a process group id; failure is ignored because
        // the worker may have no console, and the hard kill follows after the grace period.
        unsafe {
            GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid);
        }
    }
}

/// Whether a process with this id is running. Used to find tasks whose owner died; a
/// reused pid can make a dead owner look alive, so callers also check a time limit.
#[cfg(unix)]
#[allow(unsafe_code)]
pub fn process_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 only checks that the process exists and may be signalled.
    let r = unsafe { libc::kill(pid, 0) };
    r == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: the handle is checked for null and closed; GetExitCodeProcess writes one u32.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut code) != 0;
        CloseHandle(handle);
        ok && code == STILL_ACTIVE as u32
    }
}

/// The start time of a process as the system counts it, never converted, so the same process
/// always gives the same number. Together with the pid it names one process: the system does
/// not give the same pair twice, which a reused pid alone would not guarantee.
#[cfg(target_os = "linux")]
pub fn process_started(pid: u32) -> Option<i64> {
    let bytes = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    // The program name (field 2) may hold spaces and parentheses; the fields after it begin
    // after the last ')'. Field 22 is the 20th of them.
    let after_name = text.rsplit_once(')')?.1;
    after_name.split_whitespace().nth(19)?.parse().ok()
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn process_started(pid: u32) -> Option<i64> {
    let pid = libc::c_int::try_from(pid).ok()?;
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    // SAFETY: proc_pidinfo writes at most `size` bytes into the buffer, which is that large.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            1,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written < size {
        return None;
    }
    // SAFETY: a full structure was written, so every field is initialised.
    let info = unsafe { info.assume_init() };
    let secs = i64::try_from(info.pbi_start_tvsec).ok()?;
    let usecs = i64::try_from(info.pbi_start_tvusec).ok()?;
    Some(secs * 1_000_000 + usecs)
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn process_started(pid: u32) -> Option<i64> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: the handle is checked for null and closed; GetProcessTimes writes four FILETIME values.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut created = std::mem::zeroed::<FILETIME>();
        let mut exited = std::mem::zeroed::<FILETIME>();
        let mut kernel = std::mem::zeroed::<FILETIME>();
        let mut user = std::mem::zeroed::<FILETIME>();
        let ok = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0;
        CloseHandle(handle);
        ok.then_some((i64::from(created.dwHighDateTime) << 32) | i64::from(created.dwLowDateTime))
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn process_started(_pid: u32) -> Option<i64> {
    None
}

#[cfg(unix)]
fn kill_leftovers(child: &mut dyn ChildWrapper) {
    // The leader is gone; SIGKILL whatever is left in its group.
    let _ = child.signal(libc::SIGKILL);
}

#[cfg(windows)]
fn kill_leftovers(child: &mut dyn ChildWrapper) {
    let _ = child.start_kill();
}

#[cfg(unix)]
fn exit_signal(s: &ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    s.signal()
}

#[cfg(not(unix))]
fn exit_signal(_: &ExitStatus) -> Option<i32> {
    None
}

fn touch(activity: &AtomicU64, start: Instant) {
    let ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    activity.store(ms, Ordering::Relaxed);
}

async fn read_lines<R: AsyncRead + Unpin>(
    mut reader: R,
    tx: mpsc::Sender<(Vec<u8>, bool)>,
    max: usize,
    activity: Arc<AtomicU64>,
    start: Instant,
) {
    let mut splitter = LineSplitter::new(max);
    let mut chunk = vec![0u8; 16 * 1024];
    loop {
        let n = match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        touch(&activity, start);
        for item in splitter.push(&chunk[..n]) {
            if tx.send(item).await.is_err() {
                return;
            }
        }
    }
    if let Some(item) = splitter.finish() {
        let _ = tx.send(item).await;
    }
}

async fn copy_stderr<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    mut reader: R,
    mut out: W,
    activity: Arc<AtomicU64>,
    start: Instant,
) {
    let mut chunk = vec![0u8; 8 * 1024];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                touch(&activity, start);
                if out.write_all(&chunk[..n]).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = out.flush().await;
}

/// Splits a byte stream into lines, capping each at `max` bytes. A cut line is emitted
/// once with `true`, and the rest of it up to the next newline is dropped.
#[derive(Debug)]
pub struct LineSplitter {
    buf: Vec<u8>,
    max: usize,
    skipping: bool,
}

impl LineSplitter {
    pub fn new(max: usize) -> Self {
        Self {
            buf: Vec::new(),
            max: max.max(1),
            skipping: false,
        }
    }

    pub fn push(&mut self, mut data: &[u8]) -> Vec<(Vec<u8>, bool)> {
        let mut out = Vec::new();
        while !data.is_empty() {
            match data.iter().position(|b| *b == b'\n') {
                Some(i) => {
                    if self.skipping {
                        self.skipping = false;
                    } else {
                        self.buf.extend_from_slice(&data[..i]);
                        out.push(self.take_line());
                    }
                    data = &data[i + 1..];
                }
                None => {
                    if !self.skipping {
                        self.buf.extend_from_slice(data);
                        if self.buf.len() > self.max {
                            self.buf.truncate(self.max);
                            out.push((std::mem::take(&mut self.buf), true));
                            self.skipping = true;
                        }
                    }
                    data = &[];
                }
            }
        }
        out
    }

    pub fn finish(&mut self) -> Option<(Vec<u8>, bool)> {
        if self.skipping || self.buf.is_empty() {
            None
        } else {
            Some(self.take_line())
        }
    }

    fn take_line(&mut self) -> (Vec<u8>, bool) {
        let mut line = std::mem::take(&mut self.buf);
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if line.len() > self.max {
            line.truncate(self.max);
            (line, true)
        } else {
            (line, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_across_chunks() {
        let mut s = LineSplitter::new(100);
        assert_eq!(s.push(b"ab"), vec![]);
        assert_eq!(
            s.push(b"c\r\nde\nf"),
            vec![(b"abc".to_vec(), false), (b"de".to_vec(), false)]
        );
        assert_eq!(s.finish(), Some((b"f".to_vec(), false)));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn kill_tree_stops_the_process_group() {
        use std::os::unix::process::CommandExt;
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sleep 30 & wait"]).process_group(0);
        let mut child = cmd.spawn().expect("sh");
        let pid = child.id();
        assert!(kill_tree(pid));
        let status = tokio::task::spawn_blocking(move || child.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(!status.success());
    }

    #[cfg(unix)]
    #[test]
    fn a_group_without_its_leader_is_left_alone() {
        use std::os::unix::process::CommandExt;
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "sleep 30 &"]).process_group(0);
        let mut child = cmd.spawn().expect("sh");
        let pid = child.id();
        // Read before the leader is waited for: the start time is still there.
        let started = process_started(pid);
        assert!(started.is_some());
        child.wait().expect("the leader ends");
        // The leader is gone, so its pid no longer has that start time ...
        assert!(!kill_left_worker(pid, started));
        // ... but the group, led by the same pid, is still there and ends.
        assert!(kill_tree(pid));
    }

    #[test]
    fn caps_long_lines_and_skips_the_rest() {
        let mut s = LineSplitter::new(4);
        assert_eq!(s.push(b"abcdef"), vec![(b"abcd".to_vec(), true)]);
        assert_eq!(s.push(b"ghi\nok\n"), vec![(b"ok".to_vec(), false)]);
        let mut s = LineSplitter::new(4);
        assert_eq!(
            s.push(b"abcdefg\nx\n"),
            vec![(b"abcd".to_vec(), true), (b"x".to_vec(), false)]
        );
        assert_eq!(s.finish(), None);
    }

    /// Runs itself once more without a console.
    #[cfg(windows)]
    #[test]
    fn programs_get_no_window_from_a_process_without_a_console() {
        use std::os::windows::process::CommandExt;
        if std::env::var_os("MANDOR_TEST_DETACHED").is_some() {
            assert_ne!(no_window(), 0);
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().expect("exe"))
            .args(["programs_get_no_window", "--test-threads=1"])
            .env("MANDOR_TEST_DETACHED", "1")
            .creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS)
            .output()
            .expect("run");
        assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
    }

    #[cfg(windows)]
    #[test]
    fn awake_request_can_be_held_twice() {
        let first = Awake::new();
        assert!(first.is_some());
        let second = Awake::new();
        assert!(second.is_some());
    }
}
