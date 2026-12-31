//! The named pipe `mandor mcp` uses to reach the running app: the descriptor file in the
//! data folder, the mutual handshake on each connection, and the accept loop.
//!
//! The handshake is one JSON line each way, read byte by byte so no MCP byte after it is
//! lost. The client sends its secret first; the server checks it and only then answers with
//! its own secret. Nothing is written when a check fails.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::{Duration, timeout};

#[cfg(windows)]
use std::sync::Arc;
#[cfg(windows)]
use std::time::Instant;
#[cfg(windows)]
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
#[cfg(windows)]
use tokio::sync::Semaphore;
#[cfg(windows)]
use tokio::time::sleep;

#[cfg(windows)]
use crate::MandorServer;
#[cfg(windows)]
use rmcp::ServiceExt;

/// The descriptor file in the data folder.
pub const PIPE_FILE: &str = "app-pipe.json";
/// The schema of the descriptor and of each handshake line.
pub const PIPE_SCHEMA: &str = "mandor.pipe/v1";

/// The whole handshake, on each side, must finish within this.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Most bytes in one handshake line, the newline included.
const MAX_LINE: usize = 64 * 1024;
/// Most connections served at once.
#[cfg(windows)]
const MAX_CONNECTIONS: usize = 32;
/// Pause before creating a pipe instance again after a failure.
#[cfg(windows)]
const RETRY: Duration = Duration::from_millis(200);
/// `ERROR_PIPE_BUSY`, and how long and how often `connect` retries it.
#[cfg(windows)]
const ERROR_PIPE_BUSY: i32 = 231;
#[cfg(windows)]
const BUSY_RETRY: Duration = Duration::from_millis(50);
#[cfg(windows)]
const BUSY_LIMIT: Duration = Duration::from_secs(2);

/// What the app writes to `<data_dir>/app-pipe.json`: where to connect and two secrets.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Descriptor {
    pub schema: String,
    pub pipe: String,
    pub client_secret: String,
    pub server_secret: String,
    pub pid: u32,
}

impl fmt::Debug for Descriptor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Descriptor")
            .field("schema", &self.schema)
            .field("pipe", &self.pipe)
            .field("client_secret", &"<redacted>")
            .field("server_secret", &"<redacted>")
            .field("pid", &self.pid)
            .finish()
    }
}

impl Descriptor {
    /// A new pipe name and two new secrets, from the operating system's random source.
    pub fn generate() -> io::Result<Self> {
        Ok(Self {
            schema: PIPE_SCHEMA.to_owned(),
            pipe: format!(r"\\.\pipe\mandor-{}", random_hex(16)?),
            client_secret: random_hex(32)?,
            server_secret: random_hex(32)?,
            pid: std::process::id(),
        })
    }

    /// Writes the file through a temp file in the same folder, so a reader never sees half of it.
    pub fn write(&self, data_dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(data_dir)?;
        let target = data_dir.join(PIPE_FILE);
        let temp = data_dir.join(format!("{PIPE_FILE}.{}.tmp", random_hex(8)?));
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let written =
            write_owner_only_file(&temp, &json).and_then(|()| std::fs::rename(&temp, &target));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&temp);
            return Err(e);
        }
        Ok(())
    }

    /// The descriptor in `data_dir`, or `None` when it is missing, broken, of another schema,
    /// or names a pipe other than one of ours (`\\.\pipe\mandor-` and 32 hex characters).
    pub fn read(data_dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(data_dir.join(PIPE_FILE)).ok()?;
        let descriptor: Self = serde_json::from_str(&text).ok()?;
        let ours = descriptor
            .pipe
            .strip_prefix(r"\\.\pipe\mandor-")
            .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()));
        (descriptor.schema == PIPE_SCHEMA && ours).then_some(descriptor)
    }

    /// Deletes the file, but only while it still names this pipe; a newer app's file stays.
    pub fn remove(&self, data_dir: &Path) {
        if Self::read(data_dir).is_some_and(|found| found.pipe == self.pipe) {
            let _ = std::fs::remove_file(data_dir.join(PIPE_FILE));
        }
    }
}

#[derive(Serialize, Deserialize)]
struct ClientHello {
    schema: String,
    secret: String,
    cwd: String,
}

#[derive(Serialize, Deserialize)]
struct ServerHello {
    schema: String,
    secret: String,
}

/// Server side of the handshake. Checks the client's line and, only when it all passes,
/// answers with the server secret and returns the client's folder.
pub async fn accept_hello<S>(s: &mut S, d: &Descriptor) -> io::Result<PathBuf>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    timeout(HANDSHAKE_TIMEOUT, async move {
        let line = read_line(s).await?;
        let hello: ClientHello =
            serde_json::from_slice(&line).map_err(|_| invalid("malformed handshake"))?;
        if hello.schema != PIPE_SCHEMA {
            return Err(invalid("unknown handshake schema"));
        }
        if !secrets_equal(&hello.secret, &d.client_secret) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "client secret does not match",
            ));
        }
        let cwd = PathBuf::from(&hello.cwd);
        if !cwd.is_absolute() {
            return Err(invalid("cwd is not absolute"));
        }
        let probe = cwd.clone();
        let is_folder = tokio::task::spawn_blocking(move || probe.is_dir())
            .await
            .map_err(io::Error::other)?;
        if !is_folder {
            return Err(invalid("cwd is not a folder"));
        }
        let answer = ServerHello {
            schema: PIPE_SCHEMA.to_owned(),
            secret: d.server_secret.clone(),
        };
        write_line(s, &answer).await?;
        Ok(cwd)
    })
    .await
    .unwrap_or_else(|_| Err(timed_out()))
}

/// Client side of the handshake: sends the client secret and `cwd`, then checks the server's
/// answer. Returns once the server has answered; bytes after that belong to the MCP session.
pub async fn send_hello<S>(s: &mut S, d: &Descriptor, cwd: &Path) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let cwd = cwd
        .to_str()
        .ok_or_else(|| invalid_input("cwd is not UTF-8"))?;
    let hello = ClientHello {
        schema: PIPE_SCHEMA.to_owned(),
        secret: d.client_secret.clone(),
        cwd: cwd.to_owned(),
    };
    timeout(HANDSHAKE_TIMEOUT, async move {
        write_line(s, &hello).await?;
        let line = read_line(s).await?;
        let answer: ServerHello =
            serde_json::from_slice(&line).map_err(|_| invalid("malformed handshake answer"))?;
        if answer.schema != PIPE_SCHEMA {
            return Err(invalid("unknown handshake schema"));
        }
        if !secrets_equal(&answer.secret, &d.server_secret) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "server secret does not match",
            ));
        }
        Ok(())
    })
    .await
    .unwrap_or_else(|_| Err(timed_out()))
}

/// Connects to the app named in `data_dir` and completes the handshake for `cwd`.
#[cfg(windows)]
pub async fn connect(data_dir: &Path, cwd: &Path) -> io::Result<NamedPipeClient> {
    let d = Descriptor::read(data_dir)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no app pipe descriptor"))?;
    let started = Instant::now();
    let mut client = loop {
        match ClientOptions::new().open(&d.pipe) {
            Ok(client) => break client,
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && started.elapsed() < BUSY_LIMIT =>
            {
                sleep(BUSY_RETRY).await;
            }
            Err(e) => return Err(e),
        }
    };
    send_hello(&mut client, &d, cwd).await?;
    Ok(client)
}

/// The first pipe instance of a descriptor, waiting for its first client.
#[cfg(windows)]
pub struct Listener {
    descriptor: Descriptor,
    first: NamedPipeServer,
}

#[cfg(windows)]
impl fmt::Debug for Listener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Listener")
            .field("descriptor", &self.descriptor)
            .finish_non_exhaustive()
    }
}

/// Creates the first pipe instance. Needs a Tokio runtime; fails when the name is taken.
#[cfg(windows)]
pub fn bind(d: Descriptor) -> io::Result<Listener> {
    let first = create_instance(&d.pipe, true)?;
    Ok(Listener {
        descriptor: d,
        first,
    })
}

#[cfg(windows)]
fn create_instance(pipe: &str, first: bool) -> io::Result<NamedPipeServer> {
    let mut security = acl::OwnerOnlySecurity::for_current_user()?;
    // SAFETY: `security` (and its heap security descriptor) stays alive for the duration of the call.
    #[allow(unsafe_code)]
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(pipe, security.as_mut_ptr())
    }
}

fn write_owner_only_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    #[cfg(windows)]
    let mut file = acl::create_owner_only_file(path)?;
    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?
    };
    #[cfg(not(any(windows, unix)))]
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod acl {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                // SAFETY: `self.0` is an owned Win32 handle.
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    struct LocalMem(*mut c_void);

    impl Drop for LocalMem {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was allocated by a Win32 API that expects `LocalFree`.
                unsafe { LocalFree(self.0) };
            }
        }
    }

    pub(super) struct OwnerOnlySecurity {
        _sd: LocalMem,
        attrs: SECURITY_ATTRIBUTES,
    }

    impl OwnerOnlySecurity {
        pub(super) fn for_current_user() -> io::Result<Self> {
            let sid = current_user_sid()?;
            let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})\0").encode_utf16().collect();
            let mut sd: *mut c_void = ptr::null_mut();
            // SAFETY: `sddl` is null-terminated UTF-16 and `sd` is valid out-pointer.
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut sd,
                    ptr::null_mut(),
                )
            };
            if ok == 0 || sd.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                _sd: LocalMem(sd),
                attrs: SECURITY_ATTRIBUTES {
                    nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>())
                        .map_err(io::Error::other)?,
                    lpSecurityDescriptor: sd,
                    bInheritHandle: 0,
                },
            })
        }

        pub(super) fn as_mut_ptr(&mut self) -> *mut c_void {
            (&mut self.attrs as *mut SECURITY_ATTRIBUTES).cast()
        }
    }

    pub(super) fn current_user_sid() -> io::Result<String> {
        let mut raw_token: HANDLE = ptr::null_mut();
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle; `raw_token` is a valid out-pointer.
        let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw_token) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = HandleGuard(raw_token);

        let mut needed: u32 = 0;
        // SAFETY: first call probes the required buffer size.
        unsafe {
            GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut needed);
        }
        if needed == 0 {
            return Err(io::Error::last_os_error());
        }
        let words = (needed as usize).div_ceil(std::mem::size_of::<u64>());
        let mut buf = vec![0u64; words];
        // SAFETY: `buf` is 8-byte aligned and at least `needed` bytes long.
        let ok = unsafe {
            GetTokenInformation(
                token.0,
                TokenUser,
                buf.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `GetTokenInformation(TokenUser)` initialized a `TOKEN_USER` at the start of `buf`.
        let user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
        let mut sid_ptr: *mut u16 = ptr::null_mut();
        // SAFETY: `user.User.Sid` points inside `buf`, which lives until the end of this function.
        let ok = unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid_ptr) };
        if ok == 0 || sid_ptr.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _sid_guard = LocalMem(sid_ptr.cast());
        Ok(wide_ptr_to_string(sid_ptr))
    }

    pub(super) fn create_owner_only_file(path: &Path) -> io::Result<File> {
        let security = OwnerOnlySecurity::for_current_user()?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` is null-terminated UTF-16 and `security.attrs` lives for the call.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_WRITE,
                0,
                &security.attrs,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `handle` is a newly created, uniquely owned Win32 file handle.
        Ok(unsafe { File::from_raw_handle(handle) })
    }

    fn wide_ptr_to_string(ptr: *const u16) -> String {
        let mut len = 0usize;
        // SAFETY: callers pass valid null-terminated UTF-16 buffers from Win32 APIs.
        unsafe {
            while *ptr.add(len) != 0 {
                len += 1;
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
        }
    }

    /// How Windows renders the current user's SID inside an SDDL DACL: a well-known account gets an alias.
    #[cfg(test)]
    pub(super) fn current_user_sddl_sid() -> io::Result<String> {
        let sid = current_user_sid()?;
        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})\0").encode_utf16().collect();
        let mut sd: *mut c_void = ptr::null_mut();
        // SAFETY: `sddl` is null-terminated UTF-16 and `sd` receives a LocalAlloc'd descriptor.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                ptr::null_mut(),
            )
        };
        if ok == 0 || sd.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _sd_guard = LocalMem(sd);
        let dacl = sd_to_dacl_sddl(sd)?;
        Ok(dacl
            .rsplit(";;;")
            .next()
            .unwrap_or_default()
            .trim_end_matches(')')
            .to_owned())
    }

    #[cfg(test)]
    pub(super) fn file_dacl_sddl(path: &Path) -> io::Result<String> {
        use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
        use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;

        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut sd: *mut c_void = ptr::null_mut();
        // SAFETY: `wide` is null-terminated UTF-16 and `sd` receives a LocalAlloc'd descriptor.
        let err = unsafe {
            GetNamedSecurityInfoW(
                wide.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut sd,
            )
        };
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        let _sd_guard = LocalMem(sd);
        sd_to_dacl_sddl(sd)
    }

    #[cfg(test)]
    pub(super) fn handle_dacl_sddl(handle: std::os::windows::io::RawHandle) -> io::Result<String> {
        use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
        use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;

        let mut sd: *mut c_void = ptr::null_mut();
        // SAFETY: `handle` is a valid live pipe handle and `sd` receives a LocalAlloc'd descriptor.
        let err = unsafe {
            GetSecurityInfo(
                handle,
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut sd,
            )
        };
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        let _sd_guard = LocalMem(sd);
        sd_to_dacl_sddl(sd)
    }

    #[cfg(test)]
    fn sd_to_dacl_sddl(sd: *mut c_void) -> io::Result<String> {
        use windows_sys::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW;
        use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;

        let mut out: *mut u16 = ptr::null_mut();
        // SAFETY: `sd` is a valid self-relative security descriptor from Get(Named)SecurityInfo.
        let ok = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut out,
                ptr::null_mut(),
            )
        };
        if ok == 0 || out.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _out_guard = LocalMem(out.cast());
        Ok(wide_ptr_to_string(out))
    }
}

/// Accepts clients forever. The next instance is created before a connected one is handed
/// off; with no permit left, a connection is dropped at once.
#[cfg(windows)]
pub async fn serve(listener: Listener, server: MandorServer) {
    let Listener { descriptor, first } = listener;
    let pipe = descriptor.pipe.clone();
    let descriptor = Arc::new(descriptor);
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut next = Some(first);
    loop {
        let instance = match next.take() {
            Some(instance) => instance,
            None => match create_instance(&pipe, false) {
                Ok(instance) => instance,
                Err(e) => {
                    tracing::debug!(error = %e, "pipe instance not created; retrying");
                    sleep(RETRY).await;
                    continue;
                }
            },
        };
        if let Err(e) = instance.connect().await {
            tracing::debug!(error = %e, "pipe connect failed");
            continue;
        }
        next = match create_instance(&pipe, false) {
            Ok(instance) => Some(instance),
            Err(e) => {
                tracing::debug!(error = %e, "pipe instance not created; handing off first");
                None
            }
        };
        match slots.clone().try_acquire_owned() {
            Ok(permit) => {
                let server = server.clone();
                let descriptor = descriptor.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    serve_connection(instance, server, descriptor).await;
                });
            }
            Err(_) => {
                tracing::debug!("too many pipe connections; closing one");
                drop(instance);
            }
        }
    }
}

#[cfg(windows)]
async fn serve_connection(
    mut stream: NamedPipeServer,
    server: MandorServer,
    descriptor: Arc<Descriptor>,
) {
    let cwd = match accept_hello(&mut stream, &descriptor).await {
        Ok(cwd) => cwd,
        Err(e) => {
            tracing::debug!(error = %e, "pipe handshake refused");
            return;
        }
    };
    match server.for_cwd(cwd).serve(stream).await {
        Ok(service) => {
            let _ = service.waiting().await;
        }
        Err(e) => tracing::debug!(error = %e, "pipe session did not start"),
    }
}

async fn read_line<S: AsyncRead + Unpin>(s: &mut S) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    loop {
        let byte = s.read_u8().await?;
        if byte == b'\n' {
            return Ok(line);
        }
        // The line, its newline included, must stay within MAX_LINE.
        if line.len() + 1 >= MAX_LINE {
            return Err(invalid("handshake line too long"));
        }
        line.push(byte);
    }
}

async fn write_line<S: AsyncWrite + Unpin, T: Serialize>(s: &mut S, value: &T) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    bytes.push(b'\n');
    s.write_all(&bytes).await?;
    s.flush().await
}

/// Compares two secrets without an early exit. Different lengths are simply unequal.
fn secrets_equal(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    std::hint::black_box(diff) == 0
}

fn random_hex(len: usize) -> io::Result<String> {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn invalid_input(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "handshake timed out")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    fn raw_hello(schema: &str, secret: &str, cwd: &str) -> Vec<u8> {
        let mut line = serde_json::to_vec(&serde_json::json!({
            "schema": schema,
            "secret": secret,
            "cwd": cwd,
        }))
        .unwrap();
        line.push(b'\n');
        line
    }

    /// Sends `line` to the server and asserts it is refused with no answer bytes.
    async fn assert_refused(line: &[u8], d: &Descriptor) -> io::Error {
        let (mut c, mut s) = duplex(1 << 17);
        c.write_all(line).await.unwrap();
        let err = accept_hello(&mut s, d)
            .await
            .expect_err("handshake must fail");
        drop(s);
        let mut answer = Vec::new();
        c.read_to_end(&mut answer).await.unwrap();
        assert!(answer.is_empty(), "a refused handshake must write nothing");
        err
    }

    fn lower_hex(s: &str, len: usize) -> bool {
        s.len() == len
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    #[tokio::test]
    async fn right_secrets_pass_and_return_cwd() {
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        let (mut c, mut s) = duplex(1 << 17);
        let (server, client) =
            tokio::join!(accept_hello(&mut s, &d), send_hello(&mut c, &d, dir.path()));
        assert_eq!(server.unwrap(), dir.path().to_path_buf());
        client.unwrap();
    }

    #[tokio::test]
    async fn wrong_client_secret_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        let line = raw_hello(PIPE_SCHEMA, &"0".repeat(64), dir.path().to_str().unwrap());
        assert_eq!(
            assert_refused(&line, &d).await.kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[tokio::test]
    async fn wrong_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        let line = raw_hello(
            "mandor.pipe/v0",
            &d.client_secret,
            dir.path().to_str().unwrap(),
        );
        assert_refused(&line, &d).await;
    }

    #[tokio::test]
    async fn relative_cwd_is_refused() {
        let d = Descriptor::generate().unwrap();
        let line = raw_hello(PIPE_SCHEMA, &d.client_secret, "relative\\dir");
        assert_refused(&line, &d).await;
    }

    #[tokio::test]
    async fn missing_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let d = Descriptor::generate().unwrap();
        let line = raw_hello(PIPE_SCHEMA, &d.client_secret, missing.to_str().unwrap());
        assert_refused(&line, &d).await;
    }

    #[tokio::test]
    async fn wrong_server_secret_fails_the_client() {
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        let (mut c, mut s) = duplex(1 << 17);
        let mut answer = serde_json::to_vec(&serde_json::json!({
            "schema": PIPE_SCHEMA,
            "secret": "0".repeat(64),
        }))
        .unwrap();
        answer.push(b'\n');
        s.write_all(&answer).await.unwrap();
        let err = send_hello(&mut c, &d, dir.path())
            .await
            .expect_err("a wrong server secret must fail");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }

    #[tokio::test]
    async fn overlong_line_fails() {
        let d = Descriptor::generate().unwrap();
        let (mut c, mut s) = duplex(1 << 17);
        c.write_all(&vec![b'a'; MAX_LINE + 1]).await.unwrap();
        assert!(accept_hello(&mut s, &d).await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn silent_peer_times_out_on_both_sides() {
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        let (mut c, _silent_server) = duplex(1 << 17);
        let client = send_hello(&mut c, &d, dir.path()).await.unwrap_err();
        assert_eq!(client.kind(), io::ErrorKind::TimedOut);
        let (_silent_client, mut s) = duplex(1 << 17);
        let server = accept_hello(&mut s, &d).await.unwrap_err();
        assert_eq!(server.kind(), io::ErrorKind::TimedOut);
    }

    #[tokio::test]
    async fn bytes_after_hello_stay_in_the_stream() {
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        let mut bytes = raw_hello(PIPE_SCHEMA, &d.client_secret, dir.path().to_str().unwrap());
        bytes.extend_from_slice(b"MCP");
        let (mut c, mut s) = duplex(1 << 17);
        c.write_all(&bytes).await.unwrap();
        accept_hello(&mut s, &d).await.unwrap();
        let mut rest = [0u8; 3];
        s.read_exact(&mut rest).await.unwrap();
        assert_eq!(&rest, b"MCP");
    }

    #[test]
    fn secrets_compare_exactly() {
        assert!(secrets_equal("abc", "abc"));
        assert!(!secrets_equal("abc", "abd"));
        assert!(!secrets_equal("ab", "abc"));
    }

    #[test]
    fn descriptor_write_then_read_is_equal() {
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        d.write(dir.path()).unwrap();
        assert_eq!(Descriptor::read(dir.path()), Some(d));
    }

    #[test]
    fn descriptor_read_ignores_other_schema_broken_and_missing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Descriptor::read(dir.path()), None);
        let d = Descriptor::generate().unwrap();
        let other = Descriptor {
            schema: "mandor.pipe/v0".to_owned(),
            ..d.clone()
        };
        std::fs::write(
            dir.path().join(PIPE_FILE),
            serde_json::to_vec(&other).unwrap(),
        )
        .unwrap();
        assert_eq!(Descriptor::read(dir.path()), None);
        std::fs::write(dir.path().join(PIPE_FILE), "{not json").unwrap();
        assert_eq!(Descriptor::read(dir.path()), None);
    }

    #[test]
    fn remove_keeps_a_newer_file_and_deletes_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let old = Descriptor::generate().unwrap();
        let newer = Descriptor::generate().unwrap();
        old.write(dir.path()).unwrap();
        newer.write(dir.path()).unwrap();
        old.remove(dir.path());
        assert_eq!(Descriptor::read(dir.path()), Some(newer.clone()));
        newer.remove(dir.path());
        assert!(!dir.path().join(PIPE_FILE).exists());
    }

    #[test]
    fn debug_hides_secrets() {
        let d = Descriptor::generate().unwrap();
        let text = format!("{d:?}");
        assert!(!text.contains(&d.client_secret));
        assert!(!text.contains(&d.server_secret));
        assert!(text.contains("<redacted>"));
    }

    #[test]
    fn generate_makes_fresh_values_in_the_right_formats() {
        let a = Descriptor::generate().unwrap();
        let b = Descriptor::generate().unwrap();
        assert_ne!(a.pipe, b.pipe);
        assert_ne!(a.client_secret, b.client_secret);
        assert_ne!(a.server_secret, b.server_secret);
        let suffix = a.pipe.strip_prefix(r"\\.\pipe\mandor-").unwrap();
        assert!(lower_hex(suffix, 32));
        assert!(lower_hex(&a.client_secret, 64));
        assert!(lower_hex(&a.server_secret, 64));
        assert_eq!(a.schema, PIPE_SCHEMA);
    }

    #[cfg(windows)]
    #[tokio::test(flavor = "multi_thread")]
    async fn real_pipe_connects_and_limits_connections() {
        use mandor_adapters::HostEnv;
        use mandor_runner::Runner;

        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        d.write(dir.path()).unwrap();
        let listener = bind(d.clone()).unwrap();
        assert!(
            bind(d.clone()).is_err(),
            "a second first instance must fail"
        );
        let runner = Runner::new(HostEnv::from_pairs(Vec::<(String, String)>::new()));
        let server = MandorServer::new(runner, dir.path().to_path_buf());
        tokio::spawn(serve(listener, server));

        let mut open = Vec::new();
        for _ in 0..MAX_CONNECTIONS {
            open.push(connect(dir.path(), dir.path()).await.unwrap());
        }
        assert!(connect(dir.path(), dir.path()).await.is_err());

        open.pop();
        let mut reconnected = false;
        for _ in 0..50 {
            if connect(dir.path(), dir.path()).await.is_ok() {
                reconnected = true;
                break;
            }
            sleep(Duration::from_millis(100)).await;
        }
        assert!(reconnected, "a freed slot must accept a new connection");
    }

    #[cfg(windows)]
    #[tokio::test(flavor = "multi_thread")]
    async fn descriptor_file_and_pipe_use_owner_only_dacl() {
        use std::os::windows::io::AsRawHandle;

        // Windows writes a well-known account as its SDDL alias (an Administrator runner writes `LA`).
        let sid = acl::current_user_sddl_sid().unwrap();
        let ace_sid = |sddl: &str| {
            sddl.rsplit(";;;")
                .next()
                .unwrap_or_default()
                .trim_end_matches(')')
                .to_owned()
        };
        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        d.write(dir.path()).unwrap();

        let file_sddl = acl::file_dacl_sddl(&dir.path().join(PIPE_FILE)).unwrap();
        assert!(file_sddl.starts_with("D:P"), "file SDDL: {file_sddl}");
        assert_eq!(ace_sid(&file_sddl), sid, "file SDDL: {file_sddl}");
        for broad in ["WD", "BU", "AU"] {
            assert!(
                !file_sddl.contains(broad),
                "file SDDL {file_sddl} allows {broad}"
            );
        }

        let listener = bind(d).unwrap();
        let pipe_sddl = acl::handle_dacl_sddl(listener.first.as_raw_handle()).unwrap();
        assert!(pipe_sddl.starts_with("D:P"), "pipe SDDL: {pipe_sddl}");
        assert_eq!(ace_sid(&pipe_sddl), sid, "pipe SDDL: {pipe_sddl}");
        for broad in ["WD", "BU", "AU"] {
            assert!(
                !pipe_sddl.contains(broad),
                "pipe SDDL {pipe_sddl} allows {broad}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn descriptor_file_is_owner_only_on_unix() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let d = Descriptor::generate().unwrap();
        d.write(dir.path()).unwrap();
        let mode = std::fs::metadata(dir.path().join(PIPE_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}
