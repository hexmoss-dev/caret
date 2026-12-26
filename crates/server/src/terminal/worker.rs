//! A terminal's worker thread: pty I/O, per-client views, search, and frame capture.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt as _;
use std::process::ExitStatus;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use caret_protocol::{
    Answer, Hovered, Message, Point, Question, Scroll, Select, SelectionKind, TerminalId,
};
use caret_term::search::{Progress, Search};
use caret_term::view::{Span, Unit, View};
use caret_term::{Report, Term};

use super::{Emulator, Event, Look, Order, fitted};
use crate::capture::{Sent, capture};
use crate::listen::Outbox;
use crate::palette;
use crate::pty::{self, Pty};
use crate::server::{ClientId, Input, encoded};

/// Bytes read from the program before the clients are sent what they did.
const READ_BUDGET: usize = 1 << 20;

/// How long the program's output is read for before the clients are sent what it did and
/// the keyboard is looked at. What a few bytes cost varies by thousands of times, so bytes
/// alone do not keep Ctrl+C from waiting.
const READ_TIME: Duration = Duration::from_millis(16);

/// Rounds of reading what a program that exited left behind. It is at most what the
/// pseudoterminal holds, unless something it started goes on writing there.
const LEFT_BEHIND: usize = 64;

/// How long a program may hold the screen back while it draws.
const SYNCHRONIZED: Duration = Duration::from_millis(150);

/// Lines a search goes through between reads of the program's output.
const SEARCH_STEP: usize = 2000;

/// How long a program has to end after it is hung up on, before it is killed.
const PATIENCE: Duration = Duration::from_secs(2);

/// Bytes waiting for the program past which the emulator's replies are dropped: one that
/// asks and never reads would otherwise fill the server's memory with the answers.
pub(super) const MOST_BEHIND: usize = 1 << 20;

/// How often a program that closed its side of the terminal is looked at again, as it can
/// open it again from its name while it lives, and nothing tells of that.
const REOPENED: Duration = Duration::from_millis(200);

/// Bytes clients may have waiting for a program that does not read them.
const MOST_INPUT: usize = 256 << 20;

/// Bytes written past which what was written is let go of, while more waits behind it.
pub(super) const COMPACTED: usize = 1 << 20;

impl Emulator {
    pub(super) fn worker(
        self,
        pty: Option<Pty>,
        orders: mpsc::Receiver<Order>,
        woken: UnixStream,
    ) -> Worker {
        let (columns, lines) = (usize::from(self.size.columns), usize::from(self.size.lines));
        let mut term = Term::new(columns, lines, self.options);
        term.set_palette_base(palette::base(&self.palette));
        term.set_cell_size(self.size.cell_width, self.size.cell_height);
        Worker {
            id: self.id,
            term,
            reading: pty.is_some(),
            pty,
            unwritten: Unwritten::default(),
            buffer: vec![0; 64 * 1024],
            orders,
            woken,
            events: self.events,
            viewers: HashMap::new(),
            synchronized: None,
            focused: true,
        }
    }
}

/// Bytes on their way to the program, in the order they came, as far as it has read them.
/// What it read stays until a lot has been or all is, since the pseudoterminal takes a few
/// kilobytes at a time and moving the rest down for each makes a long paste quadratic.
#[derive(Default)]
pub(super) struct Unwritten {
    pub(super) bytes: Vec<u8>,
    written: usize,
}

impl Unwritten {
    pub(super) fn waiting(&self) -> &[u8] {
        &self.bytes[self.written..]
    }

    pub(super) fn is_empty(&self) -> bool {
        self.waiting().is_empty()
    }

    /// What a client typed or pasted; dropped, as the only way left, past [`MOST_INPUT`].
    pub(super) fn input(&mut self, bytes: &[u8]) {
        if self.waiting().len() + bytes.len() > MOST_INPUT {
            tracing::warn!("dropping {} bytes for a program not reading", bytes.len());
            return;
        }
        self.bytes.extend_from_slice(bytes);
    }

    /// What the emulator answers; dropped past [`MOST_BEHIND`].
    pub(super) fn reply(&mut self, bytes: &[u8]) {
        if self.waiting().len() < MOST_BEHIND {
            self.bytes.extend_from_slice(bytes);
        }
    }

    pub(super) fn wrote(&mut self, count: usize) {
        self.written += count;
        if self.written == self.bytes.len() {
            self.clear();
        } else if self.written >= COMPACTED {
            self.bytes.drain(..self.written);
            self.written = 0;
        }
    }

    fn clear(&mut self) {
        self.bytes.clear();
        self.written = 0;
    }
}

/// What one client sees of the terminal, and what it was sent.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a separate state of the client"
)]
struct Viewer {
    writer: Outbox,
    view: View,
    /// Its colours, which programs' changes go over.
    base: caret_term::palette::Base,
    scroll_on_output: bool,
    /// It asked for a frame and has not had it yet.
    wants_frame: bool,
    /// Something it shows changed since its last frame.
    dirty: bool,
    sent: Sent,
    hover: Option<Point>,
    focused: bool,
    /// The search it asked for, by the question's id.
    search: Option<(u32, Search)>,
}

impl Viewer {
    fn send(&self, message: &Message) {
        self.writer.send(encoded(message));
    }

    fn answer(&self, id: u32, answer: Answer) {
        self.send(&Message::Answer { id, answer });
    }

    fn set_look(&mut self, look: &Look) {
        self.base = palette::base(&look.palette);
        self.scroll_on_output = look.scroll_on_output;
        self.dirty = true;
    }
}

/// The terminal's thread: the program, the emulator, and every client's view.
pub(super) struct Worker {
    id: TerminalId,
    pub(super) term: Term,
    /// None once the program has exited and been waited for.
    pty: Option<Pty>,
    /// The program's output is still read: its side of the terminal is open.
    reading: bool,
    /// Bytes for the program it has not read yet.
    unwritten: Unwritten,
    /// What the program wrote, a read at a time.
    buffer: Vec<u8>,
    orders: mpsc::Receiver<Order>,
    woken: UnixStream,
    events: mpsc::Sender<Input>,
    viewers: HashMap<ClientId, Viewer>,
    /// When the program started holding the screen back.
    synchronized: Option<Instant>,
    /// What the program was last told of the focus.
    focused: bool,
}

impl Worker {
    pub(super) fn run(mut self) {
        loop {
            let searching = self.viewers.values().any(|viewer| viewer.search.is_some());
            let timeout = if searching {
                Some(Duration::ZERO)
            } else if let Some(since) = self.synchronized {
                Some(SYNCHRONIZED.saturating_sub(since.elapsed()))
            } else {
                (self.pty.is_some() && !self.reading).then_some(REOPENED)
            };
            let mut readers = vec![self.woken.as_fd()];
            let mut writers = Vec::new();
            if let Some(pty) = &self.pty {
                readers.push(pty.exited());
                if self.reading {
                    readers.push(pty.controller.as_fd());
                }
                if !self.unwritten.is_empty() {
                    writers.push(pty.controller.as_fd());
                }
            }
            let ready = pty::wait(&readers, &writers, timeout);
            let (readable, writable) = match ready {
                Ok(ready) => ready,
                Err(error) => {
                    tracing::warn!("waiting on terminal {}: {error}", self.id.0);
                    if let Some(pty) = self.pty.take() {
                        let _ = pty.hang_up(PATIENCE);
                    }
                    return;
                }
            };
            if readable[0] && !self.take_orders() {
                return;
            }
            let exited = readable.get(1).copied().unwrap_or(false);
            if readable.get(2).copied().unwrap_or(false) || exited || !self.reading {
                self.read();
            }
            if writable.first().copied().unwrap_or(false) {
                self.write();
            }
            if exited {
                self.exited();
            }
            self.search();
            if self
                .synchronized
                .is_some_and(|since| since.elapsed() >= SYNCHRONIZED)
            {
                self.term.end_synchronized();
            }
            self.after_output();
        }
    }

    /// Writes `text` under what the terminal shows.
    pub(super) fn note(&mut self, text: &str) {
        let newline = if self.term.cursor_at().1 > 0 {
            "\r\n"
        } else {
            ""
        };
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        // Bold, then the cursor hidden: nothing is left to type into.
        let text = format!("{newline}\x1b[1m{text}\x1b[0m\x1b[?25l");
        self.term.advance(text.as_bytes());
        for viewer in self.viewers.values_mut() {
            viewer.view.scroll_to_bottom();
        }
        self.touch_all();
    }

    /// Carries out every order waiting; false once the server let go of the terminal.
    fn take_orders(&mut self) -> bool {
        let mut wakes = [0; 64];
        while (&self.woken).read(&mut wakes).is_ok_and(|read| read > 0) {}
        loop {
            match self.orders.try_recv() {
                Ok(order) => self.order(order),
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if let Some(pty) = self.pty.take() {
                        pty.hang_up(PATIENCE);
                    }
                    return false;
                }
            }
        }
    }

    fn order(&mut self, order: Order) {
        match order {
            Order::Input(bytes) => {
                self.unwritten.input(&bytes);
                self.write();
            }
            Order::Resize(size) => {
                let size = fitted(size);
                self.term
                    .resize(usize::from(size.columns), usize::from(size.lines));
                self.term.set_cell_size(size.cell_width, size.cell_height);
                if let Some(pty) = &self.pty {
                    pty.resize(size);
                }
                self.touch_all();
            }
            Order::Follow(options, palette) => {
                self.term.set_options(options);
                self.term.set_palette_base(palette::base(&palette));
                self.write_replies();
                self.touch_all();
            }
            Order::Show {
                client,
                writer,
                look,
                row_below,
            } => self.show_viewer(client, writer, &look, row_below),
            Order::Hide(client) => {
                if let Some(viewer) = self.viewers.remove(&client)
                    && let Some((id, _)) = viewer.search
                {
                    viewer.answer(id, Answer::Gone);
                }
            }
            Order::Look(client, look) => {
                if let Some(viewer) = self.viewers.get_mut(&client) {
                    viewer.set_look(&look);
                }
            }
            Order::Frame(client) => {
                if let Some(viewer) = self.viewers.get_mut(&client) {
                    viewer.wants_frame = true;
                }
            }
            Order::Hover(client, point) => {
                if let Some(viewer) = self.viewers.get_mut(&client)
                    && viewer.hover != point
                {
                    viewer.hover = point;
                    viewer.dirty = true;
                }
            }
            Order::Scroll(client, scroll) => {
                if let Some(viewer) = self.viewers.get_mut(&client) {
                    scroll_view(&mut viewer.view, &self.term, scroll);
                    viewer.dirty = true;
                }
            }
            Order::Select(client, select) => {
                if let Some(viewer) = self.viewers.get_mut(&client) {
                    select_in(viewer, &self.term, select);
                    viewer.dirty = true;
                }
            }
            Order::Focus(client, focused) => self.focus_viewer(client, focused),
            Order::Above(client, rows) => {
                if let Some(viewer) = self.viewers.get_mut(&client)
                    && viewer.sent.set_rows_above(usize::from(rows))
                {
                    viewer.dirty = true;
                }
            }
            Order::Annotate(text) => self.note(&text),
            Order::Ask {
                client,
                id,
                question,
            } => self.ask(client, id, question),
        }
    }

    fn show_viewer(&mut self, client: ClientId, writer: Outbox, look: &Look, row_below: bool) {
        let mut viewer = Viewer {
            writer,
            view: View::default(),
            base: caret_term::palette::Base::default(),
            scroll_on_output: false,
            wants_frame: false,
            dirty: true,
            sent: Sent::new(row_below),
            hover: None,
            focused: true,
            search: None,
        };
        viewer.set_look(look);
        self.viewers.insert(client, viewer);
    }

    fn focus_viewer(&mut self, client: ClientId, focused: bool) {
        if let Some(viewer) = self.viewers.get_mut(&client) {
            viewer.focused = focused;
            viewer.dirty = true;
        }
        if focused != self.focused {
            self.focused = focused;
            if self.term.modes().focus {
                self.unwritten
                    .reply(if focused { b"\x1b[I" } else { b"\x1b[O" });
                self.write();
            }
        }
    }

    fn ask(&mut self, client: ClientId, id: u32, question: Question) {
        let Some(viewer) = self.viewers.get_mut(&client) else {
            return;
        };
        let term = &self.term;
        let answer = match question {
            Question::SelectionText { .. } => Answer::Text {
                text: viewer
                    .view
                    .selected_text(term)
                    .filter(|text| !text.is_empty()),
            },
            Question::LinkAt { point, .. } => Answer::Link {
                uri: viewer
                    .view
                    .link_at(term, usize::from(point.line), usize::from(point.column))
                    .map(|link| link.uri),
            },
            Question::Find { text, upwards, .. } => {
                if let Some((replaced, _)) = viewer.search.take() {
                    viewer.answer(replaced, Answer::Gone);
                }
                let from = viewer.view.search_from(term, upwards);
                if let Some(search) = Search::new(term, &text, upwards, from) {
                    viewer.search = Some((id, search));
                    return;
                }
                viewer.view.clear_selection();
                viewer.dirty = true;
                Answer::Found { found: false }
            }
            _ => Answer::Gone,
        };
        viewer.answer(id, answer);
    }

    /// Takes a step of every search going on.
    fn search(&mut self) {
        let term = &self.term;
        for viewer in self.viewers.values_mut() {
            let Some((id, search)) = &mut viewer.search else {
                continue;
            };
            let id = *id;
            let found = match search.step(term, SEARCH_STEP) {
                Progress::Going => continue,
                Progress::Found(first, last) => {
                    viewer.view.select_cells(first, last);
                    viewer.view.reveal(term, first);
                    viewer.dirty = true;
                    true
                }
                Progress::Missing => false,
            };
            viewer.search = None;
            viewer.answer(id, Answer::Found { found });
        }
    }

    /// Reads what the program wrote, as much as there is up to the budget, and says whether
    /// there may be more.
    fn read(&mut self) -> bool {
        let Some(pty) = &mut self.pty else {
            return false;
        };
        let mut read = 0;
        let mut more = true;
        let started = Instant::now();
        while read < READ_BUDGET && started.elapsed() < READ_TIME {
            match pty.controller.read(&mut self.buffer) {
                Ok(0) => {
                    self.reading = false;
                    more = false;
                    break;
                }
                Ok(count) => {
                    self.reading = true;
                    self.term.advance(&self.buffer[..count]);
                    read += count;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    self.reading = true;
                    more = false;
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                // EIO while no process has the program's side open.
                Err(_) => {
                    self.reading = false;
                    more = false;
                    break;
                }
            }
        }
        if read > 0 {
            self.output();
        }
        more
    }

    /// Writes what the program has not read yet, as far as it takes it.
    fn write(&mut self) {
        let Some(pty) = &mut self.pty else {
            self.unwritten.clear();
            return;
        };
        while !self.unwritten.is_empty() {
            match pty.controller.write(self.unwritten.waiting()) {
                Ok(written) => self.unwritten.wrote(written),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    self.unwritten.clear();
                    break;
                }
            }
        }
    }

    fn write_replies(&mut self) {
        let replies = self.term.take_replies();
        if !replies.is_empty() {
            self.unwritten.reply(&replies);
            self.write();
        }
    }

    /// What the emulator made of new output: replies to write, events to pass on, and
    /// what the clients see.
    fn output(&mut self) {
        self.write_replies();
        let events = self.term.take_events();
        // Of what was read at once, only the last of what replaces the one before reaches
        // the clients, and one bell: a program doing these in a loop would otherwise send
        // them more than they can take in.
        let last = |wanted: fn(&caret_term::Event) -> bool| events.iter().rposition(wanted);
        let last_title = last(|event| matches!(event, caret_term::Event::Title(_)));
        let last_copy =
            last(|event| matches!(event, caret_term::Event::Clipboard { primary: false, .. }));
        let last_primary =
            last(|event| matches!(event, caret_term::Event::Clipboard { primary: true, .. }));
        let last_notice = last(|event| {
            matches!(
                event,
                caret_term::Event::Report(Report::Notification { .. })
            )
        });
        let mut rung = false;
        for (index, event) in events.into_iter().enumerate() {
            let last = Some(index);
            let event = match event {
                caret_term::Event::Title(title) if last == last_title => Event::Title(title),
                caret_term::Event::Bell if !rung => {
                    rung = true;
                    Event::Bell
                }
                caret_term::Event::Clipboard { primary, text }
                    if last == if primary { last_primary } else { last_copy } =>
                {
                    Event::Clipboard { primary, text }
                }
                caret_term::Event::Report(report @ Report::Notification { .. })
                    if last == last_notice =>
                {
                    Event::Report(report)
                }
                caret_term::Event::Title(_)
                | caret_term::Event::Bell
                | caret_term::Event::Clipboard { .. }
                | caret_term::Event::Report(Report::Notification { .. }) => continue,
                caret_term::Event::Report(report) => Event::Report(report),
            };
            // Fails only once the loop has ended.
            let _ = self.events.send(Input::Terminal(self.id, event));
        }
        let written = self.term.take_written();
        for viewer in self.viewers.values_mut() {
            if let Some(written) = written {
                viewer.view.written(written);
            }
            if viewer.scroll_on_output {
                viewer.view.scroll_to_bottom();
            }
            viewer.dirty = true;
        }
    }

    /// The program exited: what it wrote last is read, and the loop told.
    pub(super) fn exited(&mut self) {
        // One round ends after a time, which on a busy machine may be before its first read
        // has gone through the emulator, and nothing reads the rest once the program is gone.
        for _ in 0..LEFT_BEHIND {
            if !self.read() {
                break;
            }
        }
        let Some(pty) = self.pty.take() else {
            return;
        };
        let status = match pty.wait() {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!("reaping terminal {}: {error}", self.id.0);
                ExitStatus::from_raw(0)
            }
        };
        self.reading = false;
        let _ = self
            .events
            .send(Input::Terminal(self.id, Event::Exited(status)));
    }

    fn touch_all(&mut self) {
        for viewer in self.viewers.values_mut() {
            viewer.dirty = true;
        }
    }

    /// Sends a frame to every client that is ready for one and has something new to see,
    /// unless the program is in the middle of drawing.
    fn after_output(&mut self) {
        if self.term.modes().synchronized {
            self.synchronized.get_or_insert_with(Instant::now);
            return;
        }
        self.synchronized = None;
        let term = &self.term;
        for viewer in self.viewers.values_mut() {
            if !(viewer.wants_frame && viewer.dirty) {
                continue;
            }
            // A program that reports the mouse gets the click, so no address is marked.
            let link = viewer
                .hover
                .filter(|_| term.modes().mouse == caret_term::term::MouseMode::Off)
                .and_then(|point| {
                    viewer
                        .view
                        .link_at(term, usize::from(point.line), usize::from(point.column))
                });
            let hovered = link.as_ref().map(|link| Hovered {
                uri: link.uri.clone(),
                marked: matches!(link.span, Span::Program(_)),
            });
            let mut palette = term.palette().clone();
            palette.set_base(viewer.base.clone());
            let changes = capture(
                term,
                &viewer.view,
                &palette,
                viewer.focused,
                link.as_ref(),
                &viewer.sent,
            )
            .changes(&mut viewer.sent, hovered);
            viewer.dirty = false;
            // It keeps waiting for a frame until there is something new to see.
            if let Some((frame, whole)) = changes {
                viewer.send(&Message::Frame {
                    terminal: self.id,
                    frame,
                });
                viewer.wants_frame = false;
                viewer.dirty = !whole;
            }
        }
    }
}

fn scroll_view(view: &mut View, term: &Term, scroll: Scroll) {
    match scroll {
        Scroll::Lines { lines } => view.scroll(term, lines as isize),
        Scroll::Page { up } => {
            let page = term.lines() as isize;
            view.scroll(term, if up { page } else { -page });
        }
        Scroll::Bottom => view.scroll_to_bottom(),
        Scroll::To { line } => {
            let rows = term.history().rows();
            view.set_offset(term, rows.saturating_sub(line as usize));
        }
        Scroll::Prompt { up } => view.scroll_to_prompt(term, up),
    }
}

fn select_in(viewer: &mut Viewer, term: &Term, select: Select) {
    let view = &mut viewer.view;
    match select {
        Select::Start { kind, point, right } => {
            let unit = match kind {
                SelectionKind::Simple => Unit::Cell,
                SelectionKind::Word => Unit::Word,
                SelectionKind::Line => Unit::Line,
            };
            view.select(
                term,
                unit,
                usize::from(point.line),
                usize::from(point.column),
                right,
            );
        }
        Select::Extend { point, right } => {
            view.extend(
                term,
                usize::from(point.line),
                usize::from(point.column),
                right,
            );
        }
        Select::All => view.select_all(term),
        Select::Clear => {
            view.clear_selection();
            if let Some((id, _)) = viewer.search.take() {
                viewer.answer(id, Answer::Gone);
            }
        }
    }
}
