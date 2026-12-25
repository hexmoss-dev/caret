//! A session drawn in the terminal Caret runs in, with escape sequences: its tabs' panes
//! side by side as the server lays them out, a line of tabs under them, and the keys
//! going to the focused pane. Ctrl+Shift+Space starts control mode where the terminal
//! tells it apart, Ctrl+] elsewhere; its keys move between panes and tabs, move, resize,
//! split, close and zoom panes, and detach. The mouse focuses panes, picks tabs, drags
//! dividers and, with Alt or in control mode, moves panes.

mod canvas;
mod draw;
mod host;
mod input;
mod status;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::panic;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use caret_protocol::layout::Node;
use caret_protocol::{
    Answer, Cell, CursorShape, Frame, Message, Mode, Point, Request, Rgb, SessionId, Size, Tab,
    TerminalId,
};
use rustix::termios::{self, OptionalActions};

use crate::config::Config;
use crate::panes::{self, Divider, Rect};
use canvas::{Canvas, Colors};
use host::Host;

/// The most events taken in before a frame is drawn, so that a busy server cannot keep
/// the screen from being written.
const EVENTS_PER_FRAME: usize = 256;
/// How long the start of an escape sequence waits for the rest, which the terminal may
/// write in two reads, before it is taken as typed: Alt+[ alone looks like one.
const SEQUENCE_WAIT: Duration = Duration::from_millis(100);

#[derive(Debug, thiserror::Error)]
pub enum TextError {
    #[error("reading the terminal: {0}")]
    ReadTerminal(#[source] rustix::io::Errno),
    #[error("setting the terminal up: {0}")]
    ConfigureTerminal(#[source] rustix::io::Errno),
    #[error(transparent)]
    Connect(#[from] caret_protocol::client::ConnectError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("the server closed the connection")]
    Closed,
}

/// Shows `session` in this terminal until it is detached or ends.
///
/// # Errors
///
/// When standard input is not a terminal, or the server cannot be reached.
pub fn run(session: SessionId) -> Result<(), TextError> {
    let stdin = io::stdin();
    let saved = termios::tcgetattr(&stdin).map_err(TextError::ReadTerminal)?;
    let (mut stream, _) = caret_protocol::client::connect(crate::APP_ID, caret_protocol::NEWEST)?;
    let mut raw = saved.clone();
    raw.make_raw();
    termios::tcsetattr(&stdin, OptionalActions::Now, &raw).map_err(TextError::ConfigureTerminal)?;
    let mut host = host::probe();
    host.console = std::env::var("TERM").is_ok_and(|term| term.starts_with("linux"));
    let restore = Restore {
        saved,
        enhanced: host.enhanced,
        console: host.console,
        done: Arc::default(),
    };
    restore.before_a_panics_message();
    let _restore = restore;
    // The other screen, the cursor hidden until a pane shows its own, mouse reports while
    // a button is held, pastes marked, and keys written apart where the terminal can.
    // Told when its colours go from dark to light or back.
    print!("\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[?2031h");
    if host.enhanced {
        print!("\x1b[>1u");
    }
    show(&mut stream, session, host)
}

/// Gives the user back the terminal as it was, however the client ends. Otherwise a panic
/// leaves a shell with no echo, on the other screen, reporting the mouse.
#[derive(Clone)]
struct Restore {
    saved: termios::Termios,
    enhanced: bool,
    console: bool,
    done: Arc<AtomicBool>,
}

impl Restore {
    /// A message written on the other screen would go with it the moment the client left.
    fn before_a_panics_message(&self) {
        let restore = self.clone();
        let message = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if std::thread::current().name() == Some("main") {
                restore.put_back();
            }
            message(info);
        }));
    }

    fn put_back(&self) {
        if self.done.swap(true, Ordering::Relaxed) {
            return;
        }
        let mut text = String::new();
        text.push_str("\x1b[?2031l");
        if self.enhanced {
            text.push_str("\x1b[<u");
        }
        // A console has no other screen to go back from.
        text.push_str(if self.console {
            "\x1b[?0c\x1b[0m\x1b[2J\x1b[H"
        } else {
            "\x1b[0 q"
        });
        text.push_str("\x1b[?2004l\x1b[?1006l\x1b[?1002l\x1b[0m\x1b[?25h\x1b[?1049l");
        // Not `print!`, which panics when the terminal has gone.
        let mut out = io::stdout();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
        let _ = termios::tcsetattr(io::stdin(), OptionalActions::Now, &self.saved);
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        self.put_back();
    }
}

/// Ends the client in order on SIGTERM and SIGHUP, and tells it of a new size on SIGWINCH.
/// Called before any thread that should leave them to the one this starts, which inherits
/// the mask.
#[expect(unsafe_code, reason = "signal masks are only reached through libc")]
fn take_signals(events: mpsc::Sender<Event>) {
    // SAFETY: an all-zero sigset_t is a valid value for sigemptyset to fill in.
    let mut signals: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: each call takes the live set above, and the old mask may be null.
    unsafe {
        libc::sigemptyset(&raw mut signals);
        libc::sigaddset(&raw mut signals, libc::SIGTERM);
        libc::sigaddset(&raw mut signals, libc::SIGHUP);
        libc::sigaddset(&raw mut signals, libc::SIGWINCH);
        libc::pthread_sigmask(libc::SIG_BLOCK, &raw const signals, std::ptr::null_mut());
    }
    std::thread::spawn(move || {
        let mut signal = 0;
        // SAFETY: both pointers are to live values for the length of the call.
        while unsafe { libc::sigwait(&raw const signals, &raw mut signal) } == 0 {
            let event = if signal == libc::SIGWINCH {
                Event::Resized
            } else {
                Event::Stopped
            };
            if events.send(event).is_err() || signal != libc::SIGWINCH {
                return;
            }
        }
    });
}

enum Event {
    Message(Message),
    Typed(Vec<u8>),
    /// The rest of an escape sequence typed in part did not come in time.
    TypedInPart,
    Closed,
    /// A signal asked the client to end.
    Stopped,
    /// The terminal it runs in may have another size.
    Resized,
}

struct Screen {
    columns: u16,
    lines: u16,
    rows: Vec<Vec<Cell>>,
    background: Rgb,
    cursor: Option<Point>,
    cursor_shape: CursorShape,
    cursor_blinks: bool,
    mode: Mode,
}

impl Screen {
    fn apply(&mut self, frame: Frame) {
        if (frame.columns, frame.lines) != (self.columns, self.lines) {
            self.columns = frame.columns;
            self.lines = frame.lines;
            self.rows = vec![Vec::new(); usize::from(frame.lines)];
        }
        for row in frame.rows {
            if let Some(line) = self.rows.get_mut(usize::from(row.line)) {
                *line = row.cells;
            }
        }
        self.background = frame.background;
        self.cursor = frame
            .cursor
            .map(|cursor| cursor.point)
            .filter(|point| point.line < frame.lines);
        if let Some(cursor) = frame.cursor {
            self.cursor_shape = cursor.shape;
        }
        self.cursor_blinks = frame.cursor_blinks;
        self.mode = frame.mode;
    }
}

struct TextTab {
    key: TerminalId,
    root: Node,
    focused: TerminalId,
    title: String,
    name: Option<String>,
    protected: bool,
}

struct Client {
    writer: UnixStream,
    session: SessionId,
    session_name: Option<String>,
    /// The colour picked for the session.
    session_color: Option<u8>,
    config: Config,
    tabs: Vec<TextTab>,
    selected: usize,
    screens: HashMap<TerminalId, Screen>,
    titles: HashMap<TerminalId, String>,
    /// Why terminals failed, to say in a pane that never shows anything else.
    failures: HashMap<TerminalId, String>,
    /// Its size in cells, and in pixels where the terminal says.
    size: (u16, u16, u16, u16),
    sizes: HashMap<TerminalId, Size>,
    /// The terminal it runs in writes keys apart: Ctrl+Shift+Space starts control mode.
    enhanced: bool,
    /// The start of an escape sequence typed, waiting for the rest.
    typed_in_part: Vec<u8>,
    /// What the terminal has given of a paste, until it says where the paste ends.
    pasted: Option<Vec<u8>>,
    control: bool,
    zoomed: bool,
    asked: u32,
    /// The pane split off, to give the keys once the server lays it out.
    opened: Option<TerminalId>,
    /// The pane taken out to a tab of its own, to show once the tab is there.
    moved: Option<TerminalId>,
    drag: Option<Drag>,
    /// What the terminal shows, and the frame being made from what is known now.
    shown: Canvas,
    next: Canvas,
    shown_cursor: Option<TextCursor>,
    colors: Colors,
    /// What the terminal this runs in said of itself, to tell the server its colours.
    host: Host,
}

/// The cursor of the focused pane: its line and column from one, and how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TextCursor {
    line: i32,
    column: i32,
    shape: CursorShape,
    blinks: bool,
}

impl TextCursor {
    /// Sets how it looks: a console has its own sequence and no blinking to choose.
    fn write_look(self, colors: Colors, out: &mut String) {
        let _ = match colors {
            Colors::Console => {
                let size = if self.shape == CursorShape::Underline {
                    2
                } else {
                    6
                };
                write!(out, "\x1b[?{size}c")
            }
            Colors::True => {
                let steady = match self.shape {
                    CursorShape::Block | CursorShape::HollowBlock => 2,
                    CursorShape::Underline => 4,
                    CursorShape::Beam => 6,
                };
                write!(out, "\x1b[{} q", steady - i32::from(self.blinks))
            }
        };
    }
}

/// What a held mouse button moves.
#[derive(Clone)]
enum Drag {
    Dividers(Vec<Divider>),
    Pane(TerminalId),
    /// The program asked for the mouse.
    Program(TerminalId),
}

fn show(stream: &mut UnixStream, session: SessionId, host: Host) -> Result<(), TextError> {
    let writer = stream.try_clone()?;
    let (events, received) = mpsc::channel();
    take_signals(events.clone());
    let mut reader = stream.try_clone()?;
    let from_server = events.clone();
    std::thread::spawn(move || {
        while let Ok(Some(message)) = caret_protocol::receive::<Message>(&mut reader) {
            if from_server.send(Event::Message(message)).is_err() {
                return;
            }
        }
        let _ = from_server.send(Event::Closed);
    });
    std::thread::spawn(move || {
        let mut typed = [0; 4096];
        while let Ok(read) = io::stdin().read(&mut typed) {
            if read == 0 || events.send(Event::Typed(typed[..read].to_vec())).is_err() {
                return;
            }
        }
    });
    let mut client = Client {
        writer,
        session,
        tabs: Vec::new(),
        selected: 0,
        screens: HashMap::new(),
        titles: HashMap::new(),
        failures: HashMap::new(),
        size: window_size(),
        sizes: HashMap::new(),
        enhanced: host.enhanced,
        typed_in_part: Vec::new(),
        pasted: None,
        session_name: None,
        session_color: None,
        config: Config::load(None),
        control: false,
        zoomed: false,
        asked: 0,
        opened: None,
        moved: None,
        drag: None,
        shown: Canvas::default(),
        next: Canvas::default(),
        shown_cursor: None,
        colors: if host.console {
            Colors::Console
        } else {
            Colors::True
        },
        host,
    };
    let typed = std::mem::take(&mut client.host.typed);
    let looks = look(&client.host);
    client.send(&looks);
    client.send(&Request::Attach { session });
    if !typed.is_empty() {
        client.typed(&typed);
    }
    loop {
        let first = if client.typed_in_part.is_empty() {
            received.recv().ok()
        } else {
            match received.recv_timeout(SEQUENCE_WAIT) {
                Ok(event) => Some(event),
                Err(mpsc::RecvTimeoutError::Timeout) => Some(Event::TypedInPart),
                Err(mpsc::RecvTimeoutError::Disconnected) => None,
            }
        };
        let Some(first) = first else {
            return Ok(());
        };
        // All that has come goes into one frame, however many events it took.
        let waiting = std::iter::from_fn(|| received.try_recv().ok()).take(EVENTS_PER_FRAME);
        for event in std::iter::once(first).chain(waiting) {
            if !client.event(event)? {
                return Ok(());
            }
        }
        client.draw();
    }
}

/// The colours of the terminal it runs in, the configured ones of its style where it does
/// not tell, and the configured options.
fn look(host: &Host) -> Request {
    let config = Config::load(None);
    let dark = host.background.is_none_or(|background| {
        u32::from(background.r) * 299
            + u32::from(background.g) * 587
            + u32::from(background.b) * 114
            < 128_000
    });
    let scheme = if dark {
        &config.dark_scheme
    } else {
        &config.light_scheme
    };
    let mut palette = crate::palette::Palette::named(scheme, dark).colors();
    if host.console {
        palette.ansi = canvas::CONSOLE_COLORS.to_vec();
        palette.foreground = canvas::CONSOLE_COLORS[7];
        palette.background = canvas::CONSOLE_COLORS[0];
    }
    palette.foreground = host.foreground.unwrap_or(palette.foreground);
    palette.background = host.background.unwrap_or(palette.background);
    for (color, told) in palette.ansi.iter_mut().zip(host.ansi) {
        *color = told.unwrap_or(*color);
    }
    Request::Look {
        palette,
        options: crate::app::appearance::options(&config),
    }
}

/// The terminal's size in cells and pixels.
fn window_size() -> (u16, u16, u16, u16) {
    termios::tcgetwinsize(io::stdout()).map_or((80, 24, 0, 0), |size| {
        (size.ws_col, size.ws_row, size.ws_xpixel, size.ws_ypixel)
    })
}

impl Client {
    fn send(&mut self, request: &Request) {
        let _ = caret_protocol::send(&mut self.writer, request);
    }

    fn tab(&self) -> Option<&TextTab> {
        self.tabs.get(self.selected)
    }

    /// The panes' room: all but the line of tabs.
    fn area(&self) -> Rect {
        let (columns, lines, ..) = self.size;
        Rect {
            x: 0,
            y: 0,
            width: i32::from(columns),
            height: i32::from(lines.saturating_sub(1)),
        }
    }

    fn placed(&self) -> panes::Placed {
        match self.tab() {
            Some(tab) if self.zoomed => panes::place(
                &Node::Pane {
                    terminal: tab.focused,
                },
                self.area(),
                1,
            ),
            Some(tab) => panes::place(&tab.root, self.area(), 1),
            None => panes::Placed::default(),
        }
    }

    /// Tells the server the size of each pane shown that changed, and asks for frames.
    fn resize(&mut self) {
        let (columns, lines, x_pixels, y_pixels) = self.size;
        let cell_width = x_pixels.checked_div(columns).unwrap_or(0);
        let cell_height = y_pixels.checked_div(lines).unwrap_or(0);
        for (terminal, rect) in self.placed().panes {
            let size = Size {
                columns: u16::try_from(rect.width.max(1)).unwrap_or(1),
                lines: u16::try_from(rect.height.max(1)).unwrap_or(1),
                cell_width,
                cell_height,
            };
            if self.sizes.get(&terminal) != Some(&size) {
                self.sizes.insert(terminal, size);
                self.send(&Request::Resize { terminal, size });
            }
            self.send(&Request::Frame { terminal });
        }
    }

    fn apply_frame(&mut self, terminal: TerminalId, frame: caret_protocol::Frame) {
        let screen = self.screens.entry(terminal).or_insert_with(|| Screen {
            columns: 0,
            lines: 0,
            rows: Vec::new(),
            background: Rgb::default(),
            cursor: None,
            cursor_shape: CursorShape::default(),
            cursor_blinks: false,
            mode: Mode::default(),
        });
        screen.apply(frame);
        if self.placed().rect(terminal).is_some() {
            self.send(&Request::Frame { terminal });
        }
    }

    fn remove_tab(&mut self, terminal: TerminalId) {
        if let Some(index) = self.tabs.iter().position(|tab| tab.key == terminal) {
            self.tabs.remove(index);
            self.show_tab(self.selected.min(self.tabs.len().saturating_sub(1)));
        }
    }

    fn move_tab(&mut self, terminal: TerminalId, index: u32) {
        if let Some(from) = self.tabs.iter().position(|tab| tab.key == terminal) {
            let tab = self.tabs.remove(from);
            let index = (index as usize).min(self.tabs.len());
            self.tabs.insert(index, tab);
        }
    }

    fn tab_message(&mut self, message: Message) -> Option<Message> {
        match message {
            Message::Attached { session, tabs } if session == self.session => {
                for (index, tab) in tabs.into_iter().enumerate() {
                    self.opened(index, tab);
                }
                self.show_tab(0);
            }
            Message::TabOpened {
                session,
                index,
                tab,
            } if session == self.session => {
                self.opened(index as usize, tab);
                self.resize();
            }
            Message::TabClosed { session, terminal } if session == self.session => {
                self.remove_tab(terminal);
            }
            Message::TabMoved {
                session,
                terminal,
                index,
            } if session == self.session => self.move_tab(terminal, index),
            Message::TabNamed { terminal, name } => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == terminal) {
                    tab.name = name;
                }
            }
            Message::TabProtected {
                terminal,
                protected,
            } => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == terminal) {
                    tab.protected = protected;
                }
            }
            Message::Layout { session, tab, root } if session == self.session => {
                self.laid_out(tab, root);
            }
            other => return Some(other),
        }
        None
    }

    /// Takes in what the server says; false once the session is gone.
    fn message(&mut self, message: Message) -> bool {
        let Some(message) = self.tab_message(message) else {
            return true;
        };
        match message {
            Message::SessionClosed { session } if session == self.session => return false,
            Message::DetachSession { session } if session == self.session => {
                self.send(&Request::Detach { session });
                return false;
            }
            Message::Title { terminal, title } => {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == terminal) {
                    tab.title.clone_from(&title);
                }
                self.titles.insert(terminal, title);
            }
            Message::Frame { terminal, frame } => self.apply_frame(terminal, frame),
            Message::Failed { terminal, reason } => {
                self.failures.insert(terminal, reason);
            }
            Message::SessionNamed { session, name } if session == self.session => {
                self.session_name = name;
            }
            Message::SessionColored { session, color } if session == self.session => {
                self.session_color = color;
            }
            Message::Answer {
                answer: Answer::Opened { terminal },
                ..
            } => self.opened = Some(terminal),
            Message::Clipboard { text, .. } => {
                // Passed on to the terminal this runs in, as the program asked of its own.
                print!("\x1b]52;c;{}\x07", base64(text.as_bytes()));
            }
            _ => {}
        }
        true
    }

    /// Takes in how the panes of tab `tab` are laid out now.
    fn laid_out(&mut self, tab: TerminalId, root: Node) {
        if let Some(state) = self.tabs.iter_mut().find(|state| state.key == tab) {
            if let Some(opened) = self.opened.filter(|&pane| root.contains(pane)) {
                state.focused = opened;
                self.opened = None;
            } else if !root.contains(state.focused) {
                state.focused = root.first();
            }
            state.root = root;
        }
        self.zoomed = false;
        let moved = self.moved.map(|terminal| Node::Pane { terminal });
        if let Some(index) = self
            .tabs
            .iter()
            .position(|state| Some(&state.root) == moved.as_ref())
        {
            self.moved = None;
            self.show_tab(index);
        }
        self.resize();
    }

    fn opened(&mut self, index: usize, tab: Tab) {
        let index = index.min(self.tabs.len());
        if index <= self.selected && !self.tabs.is_empty() {
            self.selected += 1;
        }
        self.tabs.insert(
            index,
            TextTab {
                key: tab.terminal,
                root: Node::Pane {
                    terminal: tab.terminal,
                },
                focused: tab.terminal,
                title: tab.title,
                name: tab.name,
                protected: false,
            },
        );
    }

    fn show_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.selected = index;
            self.zoomed = false;
            if let Some(terminal) = self.tab().map(|tab| tab.focused) {
                self.send(&Request::Focus {
                    terminal,
                    focused: true,
                });
            }
            self.resize();
        }
    }

    /// Takes in one event; false once the client should end.
    fn event(&mut self, event: Event) -> Result<bool, TextError> {
        match event {
            Event::Message(message) => Ok(self.message(message)),
            Event::Typed(_) | Event::TypedInPart => {
                let going_on = match event {
                    Event::Typed(bytes) => self.typed(&bytes),
                    _ => self.typed_in_part(),
                };
                if !going_on {
                    self.send(&Request::Detach {
                        session: self.session,
                    });
                }
                Ok(going_on)
            }
            Event::Closed => Err(TextError::Closed),
            Event::Stopped => Ok(false),
            Event::Resized => {
                let size = window_size();
                if size != self.size {
                    self.size = size;
                    self.resize();
                }
                Ok(true)
            }
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &byte)| n | u32::from(byte) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                text.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

#[cfg(test)]
mod tests;
