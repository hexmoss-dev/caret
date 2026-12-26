//! The server's socket, handed over by systemd or made in the user's runtime directory,
//! and a reader and a writer thread for each client that connects.

#![expect(
    unsafe_code,
    reason = "the descriptor systemd passes and the peer's credentials are only reached through libc"
)]

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read as _, Write};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use caret_protocol::{LONGEST, Request};

use crate::server::{ClientId, Input};

/// The first descriptor systemd passes.
const LISTEN_FDS_START: RawFd = 3;

/// Bytes queued for a client before it is hung up on: room for two of the longest
/// messages.
const BACKLOG: usize = 2 * LONGEST;

/// How long to wait after failing to take a connection. It stays waiting, so with the
/// server out of descriptors trying again at once would spin and flood the log.
const ACCEPT_PAUSE: Duration = Duration::from_millis(200);

/// What a queued message costs beyond its bytes, counted against [`BACKLOG`] so that
/// many short ones are not more than it allows: its allocation and its place in the
/// queue.
const OVERHEAD: usize = 64;

/// Maximum concurrent client connections so stalled or abusive peers cannot exhaust
/// server threads and file descriptors.
const MAX_CLIENTS: usize = 64;

/// Bounds how long an accepted connection may stall during version greeting before being
/// dropped.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// Caps `/proc/<pid>` `status` and `cgroup` reads during peer sandbox checks.
const MAX_PROC_META_BYTES: u64 = 64 * 1024;

/// Caps `/proc/<pid>/mountinfo` reads so mount-heavy hosts still verify peers.
const MAX_PROC_MOUNTINFO_BYTES: u64 = 4 * 1024 * 1024;

struct ClientSlot(Arc<AtomicUsize>);

impl ClientSlot {
    fn try_acquire(active: &Arc<AtomicUsize>, limit: usize) -> Option<Self> {
        let mut current = active.load(Ordering::Acquire);
        loop {
            if current >= limit {
                return None;
            }
            match active.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(Self(Arc::clone(active))),
                Err(observed) => current = observed,
            }
        }
    }
}

impl Drop for ClientSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

/// Messages on their way to a client, queued for its writer thread. A client that falls
/// [`BACKLOG`] bytes behind, stopped or stuck while its programs go on, is hung up on,
/// before what it does not read takes the server's memory.
#[derive(Clone)]
pub struct Outbox {
    queue: mpsc::Sender<Vec<u8>>,
    queued: Arc<AtomicUsize>,
    socket: Arc<UnixStream>,
}

/// The writer's end of an [`Outbox`]: the messages, and the count of bytes queued it
/// takes them off.
pub struct Queued {
    pub messages: mpsc::Receiver<Vec<u8>>,
    queued: Arc<AtomicUsize>,
}

impl Outbox {
    /// An outbox for the client on `socket`, which it shuts to hang up.
    pub fn new(socket: UnixStream) -> (Self, Queued) {
        let (queue, messages) = mpsc::channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let outbox = Self {
            queue,
            queued: queued.clone(),
            socket: Arc::new(socket),
        };
        (outbox, Queued { messages, queued })
    }

    /// Queues `bytes`; nothing happens once the client is gone, which the loop hears of
    /// from its reader.
    pub fn send(&self, bytes: Vec<u8>) {
        let length = bytes.len() + OVERHEAD;
        let before = self.queued.fetch_add(length, Ordering::Relaxed);
        if before + length > BACKLOG {
            if before <= BACKLOG {
                tracing::warn!("hanging up on a client {before} bytes behind");
                let _ = self.socket.shutdown(std::net::Shutdown::Both);
            }
            return;
        }
        let _ = self.queue.send(bytes);
    }
}

impl Queued {
    /// `bytes` of a message were written to the client.
    fn written(&self, bytes: usize) {
        self.queued.fetch_sub(bytes, Ordering::Relaxed);
    }
}

/// The socket systemd activated the server with, if it did. Called before any thread
/// starts: it takes the variables that say so out of the environment, so that no program
/// started later reads them as its own.
///
/// # Safety
///
/// No other thread is running.
pub unsafe fn activated() -> Option<UnixListener> {
    let for_us = std::env::var("LISTEN_PID")
        .ok()
        .and_then(|pid| pid.parse::<u32>().ok())
        == Some(std::process::id());
    let count = std::env::var("LISTEN_FDS")
        .ok()
        .and_then(|count| count.parse::<i32>().ok())
        .unwrap_or(0);
    for name in ["LISTEN_PID", "LISTEN_FDS", "LISTEN_FDNAMES"] {
        // SAFETY: the caller has started no thread that could be reading the environment.
        unsafe { std::env::remove_var(name) };
    }
    if !for_us || count < 1 {
        return None;
    }
    // SAFETY: fcntl on a descriptor number only fails for one that is not open.
    let flags = unsafe { libc::fcntl(LISTEN_FDS_START, libc::F_GETFD) };
    if flags < 0 {
        return None;
    }
    // Passed without close-on-exec, which every program a terminal starts would inherit.
    // SAFETY: as above, on the descriptor just found open.
    unsafe { libc::fcntl(LISTEN_FDS_START, libc::F_SETFD, flags | libc::FD_CLOEXEC) };
    // SAFETY: systemd passed a listening Unix socket here, which nothing else owns.
    Some(unsafe { UnixListener::from_raw_fd(LISTEN_FDS_START) })
}

/// A socket at `path`, in a directory made for only the user to enter unless it is there
/// already: `--socket` may name one the user has other uses for.
///
/// # Errors
///
/// When the directory or the socket cannot be made, or another server listens there.
pub fn bind(path: &Path) -> io::Result<UnixListener> {
    if let Some(directory) = path.parent() {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(directory)?;
    }
    // Two servers starting at once over a socket left behind would otherwise each remove
    // it, the second removing the one the first has just made and leaving it unreachable.
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path.with_extension("lock"))?;
    lock.set_permissions(fs::Permissions::from_mode(0o600))?;
    lock.lock()?;
    if path.exists() {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                format!("a server already listens at {}", path.display()),
            ));
        }
        // Left behind by a server that ended.
        fs::remove_file(path)?;
    }
    let listener = UnixListener::bind(path)?;
    if let Err(error) = fs::set_permissions(path, fs::Permissions::from_mode(0o600)) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(listener)
}

/// The user and process id a connection comes from.
fn peer_credentials(stream: &UnixStream) -> io::Result<(u32, i32)> {
    let mut credentials = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut length = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the buffer is a ucred, and `length` says how big it is.
    let status = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut credentials).cast(),
            &raw mut length,
        )
    };
    if status == 0 {
        Ok((credentials.uid, credentials.pid))
    } else {
        Err(io::Error::last_os_error())
    }
}

fn read_proc_text(path: &Path, limit: u64) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > limit {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn has_child_pid_namespace(status: &str) -> bool {
    status.lines().any(|line| {
        line.strip_prefix("NSpid:")
            .is_some_and(|pids| pids.split_whitespace().count() > 1)
    })
}

fn has_flatpak_mount(mountinfo: &str) -> bool {
    mountinfo
        .lines()
        .any(|line| line.split_whitespace().nth(4) == Some("/.flatpak-info"))
}

fn has_sandbox_cgroup(cgroup: &str) -> bool {
    cgroup.lines().any(|line| {
        line.split('/')
            .any(|segment| segment.starts_with("app-flatpak-") || segment.starts_with("snap."))
    })
}

fn is_sandboxed_at(process: &Path, fail_closed: bool) -> bool {
    let Some(status) = read_proc_text(&process.join("status"), MAX_PROC_META_BYTES) else {
        return fail_closed;
    };
    if has_child_pid_namespace(&status) {
        return true;
    }
    let Some(mountinfo) = read_proc_text(&process.join("mountinfo"), MAX_PROC_MOUNTINFO_BYTES)
    else {
        return fail_closed;
    };
    if has_flatpak_mount(&mountinfo) {
        return true;
    }
    let Some(cgroup) = read_proc_text(&process.join("cgroup"), MAX_PROC_META_BYTES) else {
        return fail_closed;
    };
    if has_sandbox_cgroup(&cgroup) {
        return true;
    }
    matches!(process.join("root").try_exists(), Ok(true))
        && process
            .join("root/.flatpak-info")
            .try_exists()
            .unwrap_or(fail_closed)
}

fn is_sandboxed(pid: u32) -> bool {
    is_sandboxed_at(&Path::new("/proc").join(pid.to_string()), true)
}

fn is_own_process_sandboxed() -> bool {
    is_sandboxed_at(
        &Path::new("/proc").join(std::process::id().to_string()),
        false,
    )
}

fn peer_allowed(
    own_uid: u32,
    own_sandboxed: bool,
    peer_uid: u32,
    peer_pid: i32,
    check_sandboxed: impl FnOnce(u32) -> bool,
) -> bool {
    if peer_uid != own_uid {
        return false;
    }
    if own_sandboxed {
        return true;
    }
    u32::try_from(peer_pid)
        .ok()
        .filter(|&pid| pid > 0)
        .is_some_and(|pid| !check_sandboxed(pid))
}

/// Takes connections until the loop ends, each on threads of its own.
pub fn accept(listener: &UnixListener, events: &mpsc::Sender<Input>) {
    static CLIENTS: AtomicU64 = AtomicU64::new(1);
    // SAFETY: getuid cannot fail.
    let own = unsafe { libc::getuid() };
    let own_sandboxed = is_own_process_sandboxed();
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                tracing::warn!("accepting a client: {error}");
                std::thread::sleep(ACCEPT_PAUSE);
                continue;
            }
        };
        match peer_credentials(&stream) {
            Ok((uid, pid)) if peer_allowed(own, own_sandboxed, uid, pid, is_sandboxed) => {}
            Ok((uid, pid)) => {
                tracing::warn!("refusing a client (uid {uid}, pid {pid})");
                continue;
            }
            Err(error) => {
                tracing::warn!("reading a client's credentials: {error}");
                continue;
            }
        }
        let Some(slot) = ClientSlot::try_acquire(&active, MAX_CLIENTS) else {
            tracing::warn!("refusing a client: reached limit of {MAX_CLIENTS} active clients");
            continue;
        };
        let client = ClientId(CLIENTS.fetch_add(1, Ordering::Relaxed));
        let events = events.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("client {}", client.0))
            .spawn(move || {
                let _slot = slot;
                serve_with_timeout(client, stream, &events, HANDSHAKE_TIMEOUT);
            });
        if let Err(error) = spawned {
            tracing::warn!("starting a client's thread: {error}");
        }
    }
}

/// Reads one client's requests into the loop, and starts the thread that writes what the
/// loop sends it.
fn serve_with_timeout(
    client: ClientId,
    mut stream: UnixStream,
    events: &mpsc::Sender<Input>,
    handshake_timeout: Duration,
) {
    if let Err(error) = stream
        .set_read_timeout(Some(handshake_timeout))
        .and_then(|()| stream.set_write_timeout(Some(handshake_timeout)))
    {
        tracing::warn!("setting handshake timeout for client {}: {error}", client.0);
        return;
    }
    let version = match caret_protocol::welcome(&mut stream) {
        Ok(Some(version)) => version,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!("greeting a client: {error}");
            return;
        }
    };
    if let Err(error) = stream
        .set_read_timeout(None)
        .and_then(|()| stream.set_write_timeout(None))
    {
        tracing::warn!(
            "clearing handshake timeout for client {}: {error}",
            client.0
        );
        return;
    }
    let (mut out, hang_up) = match stream
        .try_clone()
        .and_then(|out| Ok((out, stream.try_clone()?)))
    {
        Ok(clones) => clones,
        Err(error) => {
            tracing::warn!("opening a client's socket for writing: {error}");
            return;
        }
    };
    let (writer, queued) = Outbox::new(hang_up);
    let spawned = std::thread::Builder::new()
        .name(format!("client {} writer", client.0))
        .spawn(move || {
            // Ends when the loop forgets the client, or the client stops reading.
            for bytes in &queued.messages {
                if out.write_all(&bytes).is_err() {
                    break;
                }
                queued.written(bytes.len() + OVERHEAD);
            }
            let _ = out.shutdown(std::net::Shutdown::Both);
        });
    if let Err(error) = spawned {
        tracing::warn!("starting a client's writer: {error}");
        return;
    }
    if events
        .send(Input::Connected {
            client,
            version,
            writer,
        })
        .is_err()
    {
        return;
    }
    loop {
        match caret_protocol::receive::<Request>(&mut stream) {
            Ok(Some(request)) => {
                if events.send(Input::Request(client, request)).is_err() {
                    return;
                }
            }
            Ok(None) => break,
            Err(error) => {
                tracing::warn!("reading from client {}: {error}", client.0);
                break;
            }
        }
    }
    let _ = events.send(Input::Disconnected(client));
}

#[cfg(test)]
mod tests;
