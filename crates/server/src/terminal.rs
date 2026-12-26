//! One program in a pseudoterminal, and the thread that is its terminal: it reads the
//! program's output into the emulator, writes what clients type, and keeps what each
//! client sees of it, sending them frames itself. The server's loop hears only of what
//! concerns the tab: its title, bells, the clipboard, what the shell reports, and the end.

mod launch;
mod worker;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::time::SystemTime;

use caret_protocol::{Command, Palette, Point, Question, Scroll, Select, Size, TerminalId};
use caret_term::Report;
use caret_term::term::{CursorShape, CursorStyle};

use self::launch::{Launch, Start};
use crate::listen::Outbox;
use crate::pty;
use crate::server::{ClientId, Input};

/// The largest terminal there is, whatever size a client asks for: its screens are kept
/// whole in memory, and failing to allocate them would end the server and every program in
/// it. Past what any display shows at a readable size.
const MOST_COLUMNS: u16 = 2048;
const MOST_LINES: u16 = 1024;

/// Largest `/proc/<pid>/cmdline` read: caps memory for processes with huge argument
/// lists while covering normal command lines.
const MAX_CMDLINE_BYTES: u64 = 64 * 1024;

/// Largest `/etc/shells` read: a system shells list fits in a few kilobytes, so 64 KiB
/// bounds memory against a hostile or misconfigured file.
const MAX_SHELLS_BYTES: u64 = 64 * 1024;

/// Largest `/proc/<pid>/{comm,stat}` read: kernel process metadata fits in a few hundred
/// bytes, so 16 KiB caps memory while leaving headroom for long fields.
const MAX_PROC_TEXT_BYTES: u64 = 16 * 1024;

/// What the server's loop hears of a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The title the program gave; empty when it reset it.
    Title(String),
    Bell,
    Clipboard {
        primary: bool,
        text: String,
    },
    Report(Report),
    /// The program exited, and what it wrote before has been read.
    Exited(ExitStatus),
    /// The program could not be started, and why. The terminal stays, saying so.
    NotStarted(String),
    /// The terminal's thread gave up and hung up on the program, and why.
    Crashed(String),
}

/// How a client shows terminals: its colours, and whether output brings its view down.
#[derive(Debug, Clone)]
pub struct Look {
    pub palette: Palette,
    pub scroll_on_output: bool,
}

/// What the terminal's thread is asked to do.
enum Order {
    Input(Vec<u8>),
    Resize(Size),
    /// The emulator's settings and colours, from the client the terminal follows.
    Follow(caret_term::Options, Palette),
    Show {
        client: ClientId,
        writer: Outbox,
        look: Look,
        row_below: bool,
    },
    Hide(ClientId),
    Look(ClientId, Look),
    Frame(ClientId),
    Hover(ClientId, Option<Point>),
    Scroll(ClientId, Scroll),
    Select(ClientId, Select),
    Focus(ClientId, bool),
    Above(ClientId, u16),
    Annotate(String),
    Ask {
        client: ClientId,
        id: u32,
        question: Question,
    },
}

/// The server's handle on a terminal; dropping it hangs up on the program.
pub struct Terminal {
    orders: mpsc::Sender<Order>,
    /// Written to after each order, to wake the thread.
    wake: UnixStream,
    /// Set once the program runs.
    started: Arc<OnceLock<Started>>,
    /// It runs a program it was told to, not the user's shell.
    named_program: bool,
}

fn read_bounded_text(reader: impl Read, max_bytes: u64) -> Option<String> {
    let mut bytes = Vec::new();
    reader
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > max_bytes {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn read_proc_text(path: &Path) -> Option<String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    read_bounded_text(file, MAX_PROC_TEXT_BYTES)
}

/// The name of the process group's leader, as the kernel gives it.
fn program_name_of(group: u32) -> String {
    let name = read_proc_text(Path::new(&format!("/proc/{group}/comm"))).unwrap_or_default();
    name.trim_end().to_owned()
}

#[derive(Default)]
struct ShellsCache {
    modified: Option<SystemTime>,
    names: HashSet<String>,
}

impl ShellsCache {
    fn clear(&mut self) {
        self.modified = None;
        self.names.clear();
    }

    fn refresh(&mut self, path: &Path) -> bool {
        let Ok(file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
        else {
            self.clear();
            return false;
        };
        let Ok(meta) = file.metadata() else {
            self.clear();
            return false;
        };
        if !meta.is_file() || meta.len() > MAX_SHELLS_BYTES {
            self.clear();
            return false;
        }
        let Ok(modified) = meta.modified() else {
            self.clear();
            return false;
        };
        if self.modified == Some(modified) {
            return false;
        }
        let Some(contents) = read_bounded_text(file, MAX_SHELLS_BYTES) else {
            self.clear();
            return false;
        };
        self.names = parse_shells(&contents);
        self.modified = Some(modified);
        true
    }

    fn contains(&mut self, path: &Path, name: &str) -> bool {
        self.refresh(path);
        self.names.contains(name)
    }
}

fn parse_shells(contents: &str) -> HashSet<String> {
    contents
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.rsplit('/').next())
        .filter(|shell| !shell.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether `name` is a shell's, as `/etc/shells` lists them.
fn is_shell(name: &str) -> bool {
    static SHELLS: Mutex<Option<ShellsCache>> = Mutex::new(None);
    let mut guard = SHELLS.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .get_or_insert_default()
        .contains(Path::new("/etc/shells"), name)
}

/// A live process of the session `leader` leads in a process group of its own: a job its
/// shell stopped or left running behind the prompt, which hanging up ends.
fn job_of(leader: u32) -> Option<u32> {
    std::fs::read_dir("/proc")
        .ok()?
        .flatten()
        .find_map(|entry| {
            let process: u32 = entry.file_name().to_str()?.parse().ok()?;
            let stat = read_proc_text(&entry.path().join("stat"))?;
            // After the name, which may hold spaces and parentheses itself: the state, the
            // parent, the process group and the session.
            let mut fields = stat.get(stat.rfind(')')? + 2..)?.split(' ');
            let state = fields.next()?;
            let group: u32 = fields.nth(1)?.parse().ok()?;
            let session: u32 = fields.next()?.parse().ok()?;
            (session == leader && group != leader && state != "Z").then_some(process)
        })
}

/// The command line `process` was started with. Reading it waits on the process's
/// memory, which one stuck on a file system that stopped answering can hold.
pub fn command_line(process: u32) -> Vec<String> {
    let Ok(file) = File::open(format!("/proc/{process}/cmdline")) else {
        return Vec::new();
    };
    read_command_line(file, MAX_CMDLINE_BYTES)
}

fn read_command_line(reader: impl Read, max_bytes: u64) -> Vec<String> {
    let mut line = Vec::new();
    if reader
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut line)
        .is_err()
    {
        return Vec::new();
    }
    if line.len() as u64 > max_bytes {
        return Vec::new();
    }
    line.split(|&byte| byte == 0)
        .filter(|word| !word.is_empty())
        .map(|word| String::from_utf8_lossy(word).into_owned())
        .collect()
}

/// What the server's loop asks about a program that runs.
struct Started {
    child: u32,
    /// A second handle on the controlling side of the pseudoterminal, to ask which process
    /// group is in the foreground.
    controller: File,
}

/// What a terminal's thread makes its emulator from.
struct Emulator {
    id: TerminalId,
    size: Size,
    options: caret_term::Options,
    palette: Palette,
    events: mpsc::Sender<Input>,
}

/// The name of the program `command` runs, as a tab is called until the program gives
/// it a title.
pub fn program_name(command: &Command) -> String {
    let program = Launch(command).program();
    Path::new(&program)
        .file_name()
        .map_or(program.clone(), |name| name.to_string_lossy().into_owned())
}

impl Terminal {
    /// Starts `command` in a terminal `size` large, set up as `options` and `palette` say.
    pub fn spawn(
        id: TerminalId,
        command: &Command,
        size: Size,
        options: caret_term::Options,
        palette: &Palette,
        events: &mpsc::Sender<Input>,
    ) -> io::Result<Self> {
        let started = Arc::new(OnceLock::new());
        let start = Start {
            command: command.clone(),
            emulator: Emulator {
                id,
                size: fitted(size),
                options,
                palette: palette.clone(),
                events: events.clone(),
            },
            started: started.clone(),
        };
        Self::on_a_thread(
            id,
            events,
            started,
            !command.argv.is_empty(),
            |orders, woken| {
                start.run(orders, woken);
            },
        )
    }

    /// A terminal with no program that shows `text`, in place of one that crashed.
    pub fn showing(
        id: TerminalId,
        text: String,
        size: Size,
        options: caret_term::Options,
        palette: &Palette,
        events: &mpsc::Sender<Input>,
    ) -> io::Result<Self> {
        let emulator = Emulator {
            id,
            size: fitted(size),
            options,
            palette: palette.clone(),
            events: events.clone(),
        };
        let started = Arc::new(OnceLock::new());
        Self::on_a_thread(id, events, started, false, move |orders, woken| {
            let mut worker = emulator.worker(None, orders, woken);
            worker.note(&text);
            worker.run();
        })
    }

    fn on_a_thread(
        id: TerminalId,
        events: &mpsc::Sender<Input>,
        started: Arc<OnceLock<Started>>,
        named_program: bool,
        run: impl FnOnce(mpsc::Receiver<Order>, UnixStream) + Send + 'static,
    ) -> io::Result<Self> {
        let (wake, woken) = UnixStream::pair()?;
        woken.set_nonblocking(true)?;
        // A thread busy for long leaves the socket full of wakes it has yet to see. More of
        // them say nothing new, and must not hold up the server's loop.
        wake.set_nonblocking(true)?;
        let (orders, received) = mpsc::channel();
        let told = events.clone();
        std::thread::Builder::new()
            .name(format!("terminal {}", id.0))
            .spawn(move || {
                guarded(id, &told, || run(received, woken));
                give_back_memory();
            })?;
        Ok(Self {
            orders,
            wake,
            started,
            named_program,
        })
    }

    fn order(&self, order: Order) {
        // Both fail only once the thread has ended, when nothing is left to do.
        if self.orders.send(order).is_ok() {
            let _ = (&self.wake).write(&[0]);
        }
    }

    pub fn write(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            self.order(Order::Input(bytes));
        }
    }

    pub fn resize(&self, size: Size) {
        self.order(Order::Resize(size));
    }

    /// Takes the settings and colours of the client the terminal follows now.
    pub fn follow(&self, options: caret_term::Options, palette: Palette) {
        self.order(Order::Follow(options, palette));
    }

    /// Lets `client` see the terminal, through frames sent to `writer`.
    /// Has `client` shown the terminal, sent the row under its view if `row_below`.
    pub fn show(&self, client: ClientId, writer: Outbox, look: Look, row_below: bool) {
        self.order(Order::Show {
            client,
            writer,
            look,
            row_below,
        });
    }

    pub fn hide(&self, client: ClientId) {
        self.order(Order::Hide(client));
    }

    pub fn look(&self, client: ClientId, look: Look) {
        self.order(Order::Look(client, look));
    }

    /// `client` is ready for its next frame.
    pub fn want_frame(&self, client: ClientId) {
        self.order(Order::Frame(client));
    }

    pub fn hover(&self, client: ClientId, point: Option<Point>) {
        self.order(Order::Hover(client, point));
    }

    pub fn scroll(&self, client: ClientId, scroll: Scroll) {
        self.order(Order::Scroll(client, scroll));
    }

    pub fn select(&self, client: ClientId, select: Select) {
        self.order(Order::Select(client, select));
    }

    pub fn focus(&self, client: ClientId, focused: bool) {
        self.order(Order::Focus(client, focused));
    }

    pub fn above(&self, client: ClientId, rows: u16) {
        self.order(Order::Above(client, rows));
    }

    /// Writes `text` under what the program wrote, for a held program that ended.
    pub fn annotate(&self, text: String) {
        self.order(Order::Annotate(text));
    }

    /// Answers a question about what `client` sees, through its writer.
    pub fn ask(&self, client: ClientId, id: u32, question: Question) {
        self.order(Order::Ask {
            client,
            id,
            question,
        });
    }

    /// The name of a program that closing would stop: one in the foreground other than
    /// the shell the terminal started, the program it was started with unless that is a
    /// shell, or a job the shell stopped or runs in the background. A program that took
    /// the terminal into a container, `in_container`, counts as the shell it shows there.
    pub fn busy(&self, in_container: bool) -> Option<String> {
        let started = self.started.get()?;
        let group = pty::foreground(started.controller.as_fd())?;
        let name = program_name_of(group);
        if group != started.child || (self.named_program && !in_container && !is_shell(&name)) {
            return Some(name);
        }
        job_of(started.child).map(program_name_of)
    }

    /// The name of the program in the foreground, unless it is an idle shell the terminal
    /// started: a program named when the terminal was opened counts.
    pub fn foreground_program(&self) -> Option<String> {
        let started = self.started.get()?;
        let group = pty::foreground(started.controller.as_fd())?;
        (group != started.child || self.named_program).then(|| program_name_of(group))
    }

    /// The process in the foreground, unless it is the shell the terminal started.
    pub fn foreground_process(&self) -> Option<u32> {
        let started = self.started.get()?;
        let group = pty::foreground(started.controller.as_fd())?;
        (group != started.child || self.named_program).then_some(group)
    }

    /// Where the started program is now, for a new tab to start in the same place.
    pub fn directory(&self) -> Option<PathBuf> {
        let started = self.started.get()?;
        std::fs::read_link(format!("/proc/{}/cwd", started.child)).ok()
    }
}

/// Returns to the system what a terminal that ended held. The allocator keeps memory a thread
/// has freed for the next thread to use, and the server can run for months after the tab
/// with the long history has closed.
#[cfg(target_env = "gnu")]
#[expect(unsafe_code, reason = "malloc_trim is only reached through libc")]
fn give_back_memory() {
    // SAFETY: it takes a number and only changes the allocator's own state.
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(target_env = "gnu"))]
fn give_back_memory() {}

/// Runs a terminal's thread. A panic in it would otherwise leave a tab that shows the same
/// screen forever and takes no input, the program having been hung up on as it unwound.
fn guarded(id: TerminalId, events: &mpsc::Sender<Input>, run: impl FnOnce()) {
    if panic::catch_unwind(AssertUnwindSafe(run)).is_err() {
        tracing::error!("terminal {} crashed", id.0);
        let crashed = Event::Crashed("The terminal crashed".to_owned());
        let _ = events.send(Input::Terminal(id, crashed));
    }
}

/// The size of the terminal a client asks for at `size`.
fn fitted(size: Size) -> Size {
    Size {
        columns: size.columns.clamp(2, MOST_COLUMNS),
        lines: size.lines.clamp(1, MOST_LINES),
        ..size
    }
}

/// The emulator's settings from a client's options.
pub fn options(options: &caret_protocol::Options) -> caret_term::Options {
    caret_term::Options {
        scrollback: options.scrollback as usize,
        cursor: CursorStyle {
            shape: match options.cursor_shape {
                caret_protocol::CursorShape::Underline => CursorShape::Underline,
                caret_protocol::CursorShape::Beam => CursorShape::Beam,
                caret_protocol::CursorShape::Block | caret_protocol::CursorShape::HollowBlock => {
                    CursorShape::Block
                }
            },
            blinking: options.cursor_blinks,
        },
        copy_from_programs: options.copy_from_programs,
        version: format!("caret {}", crate::VERSION),
    }
}
