//! The server's loop: every session, terminal and client, and what each request and each
//! event of a terminal does to them. Everything else, the terminals and the clients'
//! sockets, runs on threads that send it [`Input`].

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::mpsc;
use std::time::Instant;

use caret_protocol::layout::{MOST_PANES, Node, Plan, Side, WHOLE};
use caret_protocol::{
    Answer, Bytes, Command, CursorShape, Message, Options, Palette, Question, Request, Scroll,
    SessionEntry, SessionId, SessionInfo, Size, Tab, TerminalId,
};
use caret_term::Report;

use crate::listen::Outbox;
use crate::palette;
use crate::terminal::{self, Event, Look, Terminal};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(pub u64);

pub enum Input {
    Connected {
        client: ClientId,
        /// The protocol version agreed with it.
        version: u16,
        writer: Outbox,
    },
    Request(ClientId, Request),
    Disconnected(ClientId),
    Terminal(TerminalId, Event),
}

/// The first protocol version whose clients can be asked to let a session go.
const DETACH_EVERYONE: u16 = 5;

/// The first protocol version with split panes.
const PANES: u16 = 2;

/// The first protocol version whose clients keep the row under a view scrolled up.
const ROW_BELOW: u16 = 6;

/// The first protocol version with close protection on tabs.
const PROTECT_TABS: u16 = 7;

/// The first protocol version whose clients can ask for scrollback rows above the view.
const ROWS_ABOVE: u16 = 8;

/// Containers a terminal keeps track of, innermost last. Any program's output can claim to
/// enter one, and only a shell that says when commands run tells them apart.
const MOST_CONTAINERS: usize = 16;

struct Client {
    writer: Outbox,
    version: u16,
    palette: Palette,
    options: Options,
    sessions: BTreeSet<SessionId>,
}

#[derive(Default)]
struct Session {
    tabs: Vec<TabState>,
    clients: BTreeSet<ClientId>,
    /// The name the user gave it.
    name: Option<String>,
    color: Option<u8>,
    /// What the last window to leave it left: the tab it showed and its profile.
    remembered: Option<(Option<TerminalId>, Option<String>)>,
    /// The client that asked for it, which is about to attach to it or give it a tab.
    asked_by: Option<ClientId>,
}

struct TabState {
    /// The terminal the tab was opened with, which names it to the clients that know of
    /// panes, even once its pane is gone: terminals' ids are never used again.
    key: TerminalId,
    root: Node,
    /// The name the user gave the tab.
    name: Option<String>,
    /// The tab (and its session) cannot be closed until protection is cleared.
    protected: bool,
}

impl TabState {
    fn new(key: TerminalId) -> Self {
        Self {
            key,
            root: Node::Pane { terminal: key },
            name: None,
            protected: false,
        }
    }

    fn has(&self, terminal: TerminalId) -> bool {
        self.key == terminal || self.root.contains(terminal)
    }

    /// What names the tab to a client of `version`: one from before panes sees a tab as
    /// its first pane.
    fn id(&self, version: u16) -> TerminalId {
        if version >= PANES {
            self.key
        } else {
            self.root.first()
        }
    }

    /// The terminals a client of `version` shows of the tab.
    fn shown(&self, version: u16) -> Vec<TerminalId> {
        if version >= PANES {
            self.root.panes()
        } else {
            vec![self.root.first()]
        }
    }

    /// Whether the tab is more than the pane it was opened with, which clients have to be
    /// told.
    fn divided(&self) -> bool {
        self.root != Node::Pane { terminal: self.key }
    }
}

/// A client's view of a terminal it shows; the rest of it is the terminal's thread's.
#[derive(Default)]
struct View {
    size: Option<Size>,
}

struct Entry {
    session: SessionId,
    /// None when the program could not be started.
    terminal: Option<Terminal>,
    failure: Option<String>,
    title: String,
    default_title: String,
    hold: bool,
    exit_status: Option<ExitStatus>,
    /// A held program failed; its tab stays.
    ended: Option<ExitStatus>,
    /// The client that last had input, whose size, colours and options the terminal takes.
    active: Option<ClientId>,
    views: HashMap<ClientId, View>,
    size: Size,
    /// Where the shell said it is, which is right where `/proc` is not: in a container or
    /// on another machine the shell was started from.
    shell_directory: Option<PathBuf>,
    /// The toolbox or distrobox containers the shell entered, innermost last, by name and
    /// tool.
    containers: VecDeque<(String, String)>,
    command_started: Option<Instant>,
}

impl Entry {
    /// The program that closing the terminal would stop, as [`Terminal::busy`] tells it.
    fn busy(&self) -> Option<String> {
        self.terminal.as_ref()?.busy(!self.containers.is_empty())
    }
}

pub struct Server {
    events: mpsc::Sender<Input>,
    sessions: BTreeMap<SessionId, Session>,
    terminals: HashMap<TerminalId, Entry>,
    clients: HashMap<ClientId, Client>,
    next_session: u32,
    next_terminal: u32,
}

fn default_options() -> Options {
    Options {
        scrollback: 10_000,
        cursor_shape: CursorShape::Block,
        cursor_blinks: true,
        copy_from_programs: true,
        scroll_on_output: false,
    }
}

pub fn encoded(message: &Message) -> Vec<u8> {
    // Fails only for a message past 4 GiB, which no frame is.
    caret_protocol::message(message).unwrap_or_default()
}

impl Server {
    pub fn new(events: mpsc::Sender<Input>) -> Self {
        Self {
            events,
            sessions: BTreeMap::new(),
            terminals: HashMap::new(),
            clients: HashMap::new(),
            next_session: 1,
            next_terminal: 1,
        }
    }

    /// Ends once it holds nothing and no client is connected: systemd or the next window
    /// starts it again.
    pub fn run(mut self, inputs: &mpsc::Receiver<Input>) {
        while let Ok(input) = inputs.recv() {
            self.handle(input);
            if self.clients.is_empty() && self.sessions.is_empty() {
                tracing::info!("nothing left to keep, ending");
                break;
            }
        }
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Connected {
                client,
                version,
                writer,
            } => {
                self.clients.insert(
                    client,
                    Client {
                        writer,
                        version,
                        palette: palette::fallback(),
                        options: default_options(),
                        sessions: BTreeSet::new(),
                    },
                );
            }
            Input::Request(client, request) => {
                if self.clients.contains_key(&client) {
                    self.request(client, request);
                }
            }
            Input::Disconnected(client) => self.disconnected(client),
            Input::Terminal(terminal, event) => self.event(terminal, event),
        }
    }

    fn send(&self, client: ClientId, message: &Message) {
        if let Some(client) = self.clients.get(&client) {
            client.writer.send(encoded(message));
        }
    }

    /// Sends `message` to every client attached to `session`.
    fn broadcast(&self, session: SessionId, message: &Message) {
        let Some(session) = self.sessions.get(&session) else {
            return;
        };
        let bytes = encoded(message);
        for client in &session.clients {
            if let Some(client) = self.clients.get(client) {
                client.writer.send(bytes.clone());
            }
        }
    }

    /// Sends `message` about `terminal` to every client that shows it.
    fn broadcast_for(&self, terminal: TerminalId, message: &Message) {
        let Some(session) = self
            .terminals
            .get(&terminal)
            .and_then(|entry| self.sessions.get(&entry.session))
        else {
            return;
        };
        let first = session
            .tabs
            .iter()
            .find(|tab| tab.root.contains(terminal))
            .map(|tab| tab.root.first());
        let bytes = encoded(message);
        for client in &session.clients {
            if let Some(state) = self.clients.get(client)
                && (state.version >= PANES || first == Some(terminal))
            {
                state.writer.send(bytes.clone());
            }
        }
    }

    /// Sends each client attached to `session` but `except` what `message` makes for its
    /// version.
    fn broadcast_versions(
        &self,
        session: SessionId,
        except: Option<ClientId>,
        message: impl Fn(u16) -> Option<Message>,
    ) {
        let Some(session) = self.sessions.get(&session) else {
            return;
        };
        for client in &session.clients {
            if Some(*client) != except
                && let Some(state) = self.clients.get(client)
                && let Some(message) = message(state.version)
            {
                state.writer.send(encoded(&message));
            }
        }
    }

    fn version(&self, client: ClientId) -> u16 {
        self.clients
            .get(&client)
            .map_or(caret_protocol::NEWEST, |state| state.version)
    }

    /// The session and place of the tab `terminal` is a pane of, or the key of.
    fn find_tab(&self, terminal: TerminalId) -> Option<(SessionId, usize)> {
        self.sessions.iter().find_map(|(&id, session)| {
            let index = session.tabs.iter().position(|tab| tab.has(terminal))?;
            Some((id, index))
        })
    }

    fn tab_state(&self, (session, index): (SessionId, usize)) -> Option<&TabState> {
        self.sessions.get(&session)?.tabs.get(index)
    }

    /// How `client` shows terminals.
    fn look_of(&self, client: ClientId) -> Look {
        self.clients.get(&client).map_or_else(
            || Look {
                palette: palette::fallback(),
                scroll_on_output: false,
            },
            |state| Look {
                palette: state.palette.clone(),
                scroll_on_output: state.options.scroll_on_output,
            },
        )
    }

    /// Lets `client` see `terminal`.
    fn show(&self, terminal: &Terminal, client: ClientId) {
        if let Some(state) = self.clients.get(&client) {
            terminal.show(
                client,
                state.writer.clone(),
                self.look_of(client),
                state.version >= ROW_BELOW,
            );
        }
    }

    fn running(&self, terminal: TerminalId) -> Option<&Terminal> {
        self.terminals
            .get(&terminal)
            .and_then(|entry| entry.terminal.as_ref())
    }

    /// The tab as a client of `version` knows it, titled as its first pane is.
    fn tab(&self, tab: &TabState, version: u16) -> Tab {
        Tab {
            terminal: tab.id(version),
            title: self
                .terminals
                .get(&tab.root.first())
                .map(|entry| entry.title.clone())
                .unwrap_or_default(),
            name: tab.name.clone(),
        }
    }

    fn layout(session: SessionId, tab: &TabState) -> Message {
        Message::Layout {
            session,
            tab: tab.key,
            root: tab.root.clone(),
        }
    }

    fn set_client_look(&mut self, client: ClientId, palette: &Palette, options: &Options) {
        if let Some(state) = self.clients.get_mut(&client) {
            state.palette.clone_from(palette);
            state.options.clone_from(options);
        }
        let look = self.look_of(client);
        for entry in self.terminals.values() {
            let Some(running) = &entry.terminal else {
                continue;
            };
            if entry.views.contains_key(&client) {
                running.look(client, look.clone());
            }
            if entry.active == Some(client) {
                running.follow(terminal::options(options), palette.clone());
            }
        }
    }

    fn close_session(&mut self, session: SessionId) {
        if self.session_is_protected(session) {
            return;
        }
        let keys: Vec<TerminalId> = self
            .sessions
            .get(&session)
            .map(|session| session.tabs.iter().map(|tab| tab.key).collect())
            .unwrap_or_default();
        for key in keys {
            self.close_tab(key);
        }
        self.drop_session(session);
    }

    fn divide_pane(&mut self, terminal: TerminalId, share: u16) {
        let Some(place) = self.find_tab(terminal) else {
            return;
        };
        let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        else {
            return;
        };
        if tab.root.divide(terminal, share)
            && let Some(tab) = self.tab_state(place)
        {
            let layout = Self::layout(place.0, tab);
            self.broadcast_versions(place.0, None, |version| {
                (version >= PANES).then(|| layout.clone())
            });
        }
    }

    fn move_pane_beside(&mut self, terminal: TerminalId, beside: TerminalId, side: Side) {
        self.rearrange(terminal, |root| {
            let Some(mut rest) = root
                .clone()
                .without(terminal)
                .filter(|rest| rest.contains(beside))
            else {
                return false;
            };
            rest.beside(beside, terminal, side);
            *root = rest;
            true
        });
    }

    fn show_session_for_terminal(&self, terminal: TerminalId, session: SessionId) {
        let Some(entry) = self.terminals.get(&terminal) else {
            return;
        };
        let clients: Vec<ClientId> = match entry.active {
            Some(active) => vec![active],
            None => entry.views.keys().copied().collect(),
        };
        for client in clients {
            if self.version(client) >= PANES {
                self.send(client, &Message::ShowSession { session });
            }
        }
    }

    fn name_session(&mut self, session: SessionId, name: Option<&str>) {
        let Some(state) = self.sessions.get_mut(&session) else {
            return;
        };
        let owned = name.map(str::to_owned);
        state.name.clone_from(&owned);
        self.broadcast_versions(session, None, |version| {
            (version >= PANES).then(|| Message::SessionNamed {
                session,
                name: owned.clone(),
            })
        });
    }

    fn color_session(&mut self, session: SessionId, color: Option<u8>) {
        let Some(state) = self.sessions.get_mut(&session) else {
            return;
        };
        state.color = color;
        self.broadcast_versions(session, None, |version| {
            (version >= PANES).then_some(Message::SessionColored { session, color })
        });
    }

    fn name_tab(&mut self, terminal: TerminalId, name: Option<&str>) {
        let Some(place) = self.find_tab(terminal) else {
            return;
        };
        let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        else {
            return;
        };
        let owned = name.map(str::to_owned);
        tab.name.clone_from(&owned);
        let (key, first) = (tab.key, tab.root.first());
        self.broadcast_versions(place.0, None, |version| {
            Some(Message::TabNamed {
                terminal: if version >= PANES { key } else { first },
                name: owned.clone(),
            })
        });
    }

    fn write_input(&mut self, client: ClientId, terminal: TerminalId, bytes: Bytes, bottom: bool) {
        self.activate(terminal, client);
        if let Some(running) = self.running(terminal) {
            if bottom {
                running.scroll(client, Scroll::Bottom);
            }
            running.write(bytes.0);
        }
    }

    fn resize_from_client(&mut self, client: ClientId, terminal: TerminalId, size: Size) {
        let Some(entry) = self.terminals.get_mut(&terminal) else {
            return;
        };
        if let Some(view) = entry.views.get_mut(&client) {
            view.size = Some(size);
        }
        if entry.active.is_none_or(|active| active == client) {
            self.resize(terminal, size);
        }
    }

    fn focus_terminal(&mut self, client: ClientId, terminal: TerminalId, focused: bool) {
        if focused {
            self.activate(terminal, client);
        }
        if let Some(running) = self.running(terminal) {
            running.focus(client, focused);
        }
    }

    fn route_session_request(&mut self, client: ClientId, request: Request) -> Option<Request> {
        match request {
            Request::Look { palette, options } => self.set_client_look(client, &palette, &options),
            Request::Ask { id, question } => self.ask(client, id, question),
            Request::Attach { session } => self.attach(client, session),
            Request::Detach { session } => self.detach(client, session),
            Request::DetachEveryone { session } => {
                self.broadcast_versions(session, None, |version| {
                    (version >= DETACH_EVERYONE).then_some(Message::DetachSession { session })
                });
            }
            Request::CloseSession { session } => self.close_session(session),
            Request::ShowSession { terminal, session } => {
                self.show_session_for_terminal(terminal, session);
            }
            Request::NameSession { session, name } => self.name_session(session, name.as_deref()),
            Request::ColorSession { session, color } => self.color_session(session, color),
            Request::RememberSession {
                session,
                tab,
                profile,
            } => {
                if let Some(state) = self.sessions.get_mut(&session) {
                    state.remembered = Some((tab, profile));
                }
            }
            other => return Some(other),
        }
        None
    }

    fn route_tab_request(&mut self, client: ClientId, request: Request) -> Option<Request> {
        match request {
            Request::CloseTab { terminal } if !self.tab_is_protected(terminal) => {
                self.close_tab(terminal);
            }
            Request::ClosePane { terminal } if !self.tab_is_protected(terminal) => {
                self.close(terminal);
            }
            Request::CloseTab { .. } | Request::ClosePane { .. } => {}
            Request::Divide { terminal, share } => self.divide_pane(terminal, share),
            Request::SwapPanes { terminal, other } => {
                self.rearrange(terminal, |root| root.swap(terminal, other));
            }
            Request::MovePane {
                terminal,
                beside,
                side,
            } => self.move_pane_beside(terminal, beside, side),
            Request::PaneToTab { terminal } => self.pane_to_tab(terminal),
            Request::MoveTab {
                terminal,
                session,
                index,
            } => self.move_tab(client, terminal, session, index as usize),
            Request::NameTab { terminal, name } => self.name_tab(terminal, name.as_deref()),
            Request::ProtectTab {
                terminal,
                protected,
            } => self.protect_tab(terminal, protected),
            other => return Some(other),
        }
        None
    }

    fn route_terminal_request(&mut self, client: ClientId, request: Request) {
        match request {
            Request::Frame { terminal } => {
                if let Some(running) = self.running(terminal) {
                    running.want_frame(client);
                }
            }
            Request::Input {
                terminal,
                bytes,
                bottom,
            } => self.write_input(client, terminal, bytes, bottom),
            Request::Resize { terminal, size } => self.resize_from_client(client, terminal, size),
            Request::Scroll { terminal, scroll } => {
                if let Some(running) = self.running(terminal) {
                    running.scroll(client, scroll);
                }
            }
            Request::Select { terminal, select } => {
                if let Some(running) = self.running(terminal) {
                    running.select(client, select);
                }
            }
            Request::Hover { terminal, point } => {
                if let Some(running) = self.running(terminal) {
                    running.hover(client, point);
                }
            }
            Request::Focus { terminal, focused } => self.focus_terminal(client, terminal, focused),
            Request::Above { terminal, rows } => {
                if self.version(client) >= ROWS_ABOVE
                    && let Some(running) = self.running(terminal)
                {
                    running.above(client, rows);
                }
            }
            Request::Annotate { terminal, text } => {
                if let Some(running) = self.running(terminal) {
                    running.annotate(text);
                }
            }
            _ => debug_assert!(false, "unhandled server request"),
        }
    }

    fn request(&mut self, client: ClientId, request: Request) {
        let Some(request) = self.route_session_request(client, request) else {
            return;
        };
        let Some(request) = self.route_tab_request(client, request) else {
            return;
        };
        self.route_terminal_request(client, request);
    }

    /// How many programs other than the shells they started with run in `sessions`.
    fn programs(&self, sessions: &[SessionId]) -> Answer {
        let count = sessions
            .iter()
            .filter_map(|session| self.sessions.get(session))
            .flat_map(|session| &session.tabs)
            .flat_map(|tab| tab.root.panes())
            .filter_map(|terminal| self.terminals.get(&terminal))
            .filter(|entry| entry.busy().is_some())
            .count();
        Answer::Programs {
            count: u32::try_from(count).unwrap_or(u32::MAX),
        }
    }

    fn session_of(&self, terminal: TerminalId) -> Answer {
        self.terminals
            .get(&terminal)
            .map_or(Answer::Gone, |entry| Answer::Session {
                session: entry.session,
            })
    }

    fn program_names(&self, session: SessionId) -> Answer {
        let programs = self
            .sessions
            .get(&session)
            .into_iter()
            .flat_map(|session| &session.tabs)
            .flat_map(|tab| tab.root.panes())
            .filter_map(|terminal| self.running(terminal)?.foreground_program())
            .collect();
        Answer::ProgramNames { programs }
    }

    fn tab_is_protected(&self, terminal: TerminalId) -> bool {
        self.find_tab(terminal)
            .and_then(|place| self.tab_state(place))
            .is_some_and(|tab| tab.protected)
    }

    fn session_is_protected(&self, session: SessionId) -> bool {
        self.sessions
            .get(&session)
            .is_some_and(|state| state.tabs.iter().any(|tab| tab.protected))
    }

    fn protect_tab(&mut self, terminal: TerminalId, protected: bool) {
        let Some(place) = self.find_tab(terminal) else {
            return;
        };
        let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        else {
            return;
        };
        if tab.protected == protected {
            return;
        }
        tab.protected = protected;
        let key = tab.key;
        self.broadcast_tab_protected(place.0, None, key, protected);
    }

    fn broadcast_tab_protected(
        &self,
        session: SessionId,
        skip: Option<ClientId>,
        terminal: TerminalId,
        protected: bool,
    ) {
        self.broadcast_versions(session, skip, |version| {
            (version >= PROTECT_TABS).then_some(Message::TabProtected {
                terminal,
                protected,
            })
        });
    }

    fn protected_tabs(&self) -> Answer {
        let tabs = self
            .sessions
            .iter()
            .flat_map(|(&session, state)| {
                state
                    .tabs
                    .iter()
                    .filter(|tab| tab.protected)
                    .map(move |tab| (session, tab.key))
            })
            .collect();
        Answer::ProtectedTabs { tabs }
    }

    /// Every non-empty session, with its name and how many panes and clients it has.
    fn session_list(&self) -> Answer {
        Answer::SessionList {
            sessions: self
                .sessions
                .iter()
                .filter(|(_, state)| !state.tabs.is_empty())
                .map(|(&session, state)| SessionEntry {
                    session,
                    name: state.name.clone(),
                    color: state.color,
                    tabs: state.tabs.iter().map(|tab| self.tab(tab, PANES)).collect(),
                    panes: state
                        .tabs
                        .iter()
                        .map(|tab| tab.root.panes().len() as u32)
                        .sum(),
                    clients: state.clients.len() as u32,
                })
                .collect(),
        }
    }

    fn sessions_info(&self, version: u16) -> Answer {
        Answer::Sessions {
            sessions: self
                .sessions
                .iter()
                .map(|(&session, state)| SessionInfo {
                    session,
                    tabs: state
                        .tabs
                        .iter()
                        .map(|tab| self.tab(tab, version))
                        .collect(),
                    clients: state.clients.len() as u32,
                })
                .collect(),
        }
    }

    fn forward_terminal_question(
        &self,
        client: ClientId,
        id: u32,
        terminal: TerminalId,
        question: Question,
    ) -> Option<Answer> {
        // What the client sees is the terminal's thread's to answer.
        match self
            .terminals
            .get(&terminal)
            .filter(|entry| entry.views.contains_key(&client))
            .and_then(|entry| entry.terminal.as_ref())
        {
            Some(running) => {
                running.ask(client, id, question);
                None
            }
            None => Some(Answer::Gone),
        }
    }

    fn answer_next_command(
        &self,
        client: ClientId,
        id: u32,
        terminal: TerminalId,
    ) -> Option<Answer> {
        let Some(entry) = self.terminals.get(&terminal) else {
            return Some(Answer::Gone);
        };
        let argv = match entry.containers.back() {
            Some((name, runtime)) if ["toolbox", "distrobox"].contains(&runtime.as_str()) => {
                vec![runtime.clone(), "enter".to_owned(), name.clone()]
            }
            _ => Vec::new(),
        };
        self.answer_directory(client, id, entry, |directory| Answer::Command {
            command: Command {
                argv,
                directory,
                ..Command::default()
            },
        });
        None
    }

    fn answer_directory_question(
        &self,
        client: ClientId,
        id: u32,
        terminal: TerminalId,
    ) -> Option<Answer> {
        match self.terminals.get(&terminal) {
            Some(entry) => {
                self.answer_directory(client, id, entry, |path| Answer::Directory { path });
                None
            }
            None => Some(Answer::Gone),
        }
    }

    fn ask_direct(&mut self, client: ClientId, id: u32, question: Question) -> Option<Answer> {
        match question {
            Question::Sessions => Some(self.sessions_info(self.version(client))),
            Question::SessionList => Some(self.session_list()),
            Question::Programs { sessions } => Some(self.programs(&sessions)),
            Question::NewSession => Some(self.new_session(client)),
            Question::SelectionText { terminal }
            | Question::LinkAt { terminal, .. }
            | Question::Find { terminal, .. } => {
                self.forward_terminal_question(client, id, terminal, question)
            }
            Question::Busy { terminal } => Some(match self.terminals.get(&terminal) {
                Some(entry) if entry.terminal.is_some() => Answer::Busy {
                    program: entry.busy(),
                },
                _ => Answer::Gone,
            }),
            Question::SessionOf { terminal } => Some(self.session_of(terminal)),
            Question::ProgramNames { session } => Some(self.program_names(session)),
            Question::ProtectedTabs => Some(self.protected_tabs()),
            Question::NextCommand { terminal } => self.answer_next_command(client, id, terminal),
            Question::Directory { terminal } => {
                self.answer_directory_question(client, id, terminal)
            }
            Question::Foreground { terminal } => {
                self.answer_foreground(client, id, terminal);
                None
            }
            Question::OpenTab {
                session,
                index,
                command,
                size,
            } => {
                self.open_tab(client, id, session, index as usize, &command, size);
                None
            }
            Question::Split {
                terminal,
                vertical,
                command,
                size,
            } => {
                self.split(client, id, terminal, vertical, &command, size);
                None
            }
            Question::Arrange { terminal, plan } => {
                self.arrange(client, id, terminal, &plan);
                None
            }
        }
    }

    fn ask(&mut self, client: ClientId, id: u32, question: Question) {
        if let Some(answer) = self.ask_direct(client, id, question) {
            self.send(client, &Message::Answer { id, answer });
        }
    }

    fn new_session(&mut self, client: ClientId) -> Answer {
        let session = SessionId(self.next_session);
        self.next_session += 1;
        self.sessions.insert(
            session,
            Session {
                asked_by: Some(client),
                ..Session::default()
            },
        );
        Answer::Session { session }
    }

    /// Answers `client` with the command line of the program in `terminal`'s foreground,
    /// none for its shell. Reading it waits on the program's memory, which a program stuck
    /// on a file system that stopped answering holds, so it is read on a thread of its own:
    /// the input and frames of every terminal go through this loop.
    fn answer_foreground(&self, client: ClientId, id: u32, terminal: TerminalId) {
        let Some(writer) = self.clients.get(&client).map(|state| state.writer.clone()) else {
            return;
        };
        let command = |argv| Answer::Command {
            command: Command {
                argv,
                ..Command::default()
            },
        };
        let answer = match self.running(terminal).map(Terminal::foreground_process) {
            None => Answer::Gone,
            Some(None) => command(Vec::new()),
            Some(Some(process)) => {
                let answered = writer.clone();
                let spawned = std::thread::Builder::new()
                    .name("command line".to_owned())
                    .spawn(move || {
                        let answer = command(terminal::command_line(process));
                        answered.send(encoded(&Message::Answer { id, answer }));
                    });
                match spawned {
                    Ok(_) => return,
                    Err(error) => {
                        tracing::warn!("starting a thread for a command line: {error}");
                        Answer::Gone
                    }
                }
            }
        };
        writer.send(encoded(&Message::Answer { id, answer }));
    }

    /// Answers `client` with what `answer` makes of where `entry`'s shell is. Whether a
    /// directory the shell told of is there is for its file system to say, which may have
    /// stopped answering, so it is asked on a thread of its own: the input and frames of
    /// every terminal go through this loop.
    fn answer_directory(
        &self,
        client: ClientId,
        id: u32,
        entry: &Entry,
        answer: impl FnOnce(Option<Bytes>) -> Answer + Send + 'static,
    ) {
        let Some(writer) = self.clients.get(&client).map(|state| state.writer.clone()) else {
            return;
        };
        // The kernel says where a process is without asking any file system.
        let from_process = entry.terminal.as_ref().and_then(Terminal::directory);
        let bytes = |path: PathBuf| Bytes(path.as_os_str().as_bytes().to_vec());
        let Some(told) = entry.shell_directory.clone() else {
            let answer = answer(from_process.map(bytes));
            writer.send(encoded(&Message::Answer { id, answer }));
            return;
        };
        let answered = writer.clone();
        let spawned = std::thread::Builder::new()
            .name("directory".to_owned())
            .spawn(move || {
                let path = Some(told).filter(|told| told.is_dir()).or(from_process);
                let answer = answer(path.map(bytes));
                answered.send(encoded(&Message::Answer { id, answer }));
            });
        if let Err(error) = spawned {
            tracing::warn!("starting a thread for a directory: {error}");
            let answer = Answer::Gone;
            writer.send(encoded(&Message::Answer { id, answer }));
        }
    }

    fn attach(&mut self, client: ClientId, session_id: SessionId) {
        let Some(session) = self.sessions.get_mut(&session_id) else {
            self.send(
                client,
                &Message::SessionClosed {
                    session: session_id,
                },
            );
            return;
        };
        session.clients.insert(client);
        if let Some(state) = self.clients.get_mut(&client) {
            state.sessions.insert(session_id);
        }
        let version = self.version(client);
        let Some(session) = self.sessions.get(&session_id) else {
            return;
        };
        let shown: Vec<TerminalId> = session
            .tabs
            .iter()
            .flat_map(|tab| tab.shown(version))
            .collect();
        let tabs = session
            .tabs
            .iter()
            .map(|tab| self.tab(tab, version))
            .collect();
        let layouts: Vec<Message> = session
            .tabs
            .iter()
            .filter(|tab| version >= PANES && tab.divided())
            .map(|tab| Self::layout(session_id, tab))
            .collect();
        let protected: Vec<TerminalId> = session
            .tabs
            .iter()
            .filter(|tab| version >= PROTECT_TABS && tab.protected)
            .map(|tab| tab.key)
            .collect();
        for &terminal in &shown {
            self.add_view(terminal, client, None);
        }
        self.send(
            client,
            &Message::Attached {
                session: session_id,
                tabs,
            },
        );
        for layout in &layouts {
            self.send(client, layout);
        }
        self.tell_session_metadata(client, session_id, version, &protected);
        for terminal in shown {
            self.tell_state(client, terminal);
        }
    }

    fn tell_session_metadata(
        &self,
        client: ClientId,
        session_id: SessionId,
        version: u16,
        protected: &[TerminalId],
    ) {
        for &terminal in protected {
            self.send(
                client,
                &Message::TabProtected {
                    terminal,
                    protected: true,
                },
            );
        }
        let Some(session) = self.sessions.get(&session_id).filter(|_| version >= PANES) else {
            return;
        };
        if let Some(name) = session.name.clone() {
            self.send(
                client,
                &Message::SessionNamed {
                    session: session_id,
                    name: Some(name),
                },
            );
        }
        if let Some(color) = session.color {
            self.send(
                client,
                &Message::SessionColored {
                    session: session_id,
                    color: Some(color),
                },
            );
        }
        if let Some((tab, profile)) = session.remembered.clone() {
            self.send(
                client,
                &Message::SessionRemembered {
                    session: session_id,
                    tab,
                    profile,
                },
            );
        }
    }

    /// Lets `client` see `terminal`, at `size` when it gave one.
    fn add_view(&mut self, terminal: TerminalId, client: ClientId, size: Option<Size>) {
        if let Some(running) = self.running(terminal) {
            self.show(running, client);
        }
        if let Some(entry) = self.terminals.get_mut(&terminal) {
            entry.views.insert(client, View { size });
        }
    }

    /// Stops `client` seeing `terminal`.
    fn drop_view(&mut self, terminal: TerminalId, client: ClientId) {
        if let Some(entry) = self.terminals.get_mut(&terminal) {
            entry.views.remove(&client);
            if entry.active == Some(client) {
                entry.active = None;
            }
            if let Some(running) = &entry.terminal {
                running.hide(client);
            }
        }
    }

    /// What a client attaching late missed of a terminal: its title, which only a tab's
    /// first pane comes with, and whether it failed or ended.
    fn tell_state(&self, client: ClientId, terminal: TerminalId) {
        let Some(entry) = self.terminals.get(&terminal) else {
            return;
        };
        self.send(
            client,
            &Message::Title {
                terminal,
                title: entry.title.clone(),
            },
        );
        if let Some(reason) = &entry.failure {
            self.send(
                client,
                &Message::Failed {
                    terminal,
                    reason: reason.clone(),
                },
            );
        }
        if let Some(status) = entry.ended {
            self.send(
                client,
                &Message::Ended {
                    terminal,
                    code: status.code(),
                    signal: status.signal(),
                },
            );
        }
    }

    fn detach(&mut self, client: ClientId, session_id: SessionId) {
        if let Some(state) = self.clients.get_mut(&client) {
            state.sessions.remove(&session_id);
        }
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        session.clients.remove(&client);
        let panes: Vec<TerminalId> = session
            .tabs
            .iter()
            .flat_map(|tab| tab.root.panes())
            .collect();
        for terminal in panes {
            self.drop_view(terminal, client);
        }
        self.forget_if_empty(session_id);
    }

    fn disconnected(&mut self, client: ClientId) {
        let sessions = self
            .clients
            .get(&client)
            .map(|state| state.sessions.clone())
            .unwrap_or_default();
        for session in sessions {
            self.detach(client, session);
        }
        self.clients.remove(&client);
        // Asked for and never used, it would keep the server from ever ending.
        self.sessions.retain(|_, session| {
            session.asked_by != Some(client)
                || !session.tabs.is_empty()
                || !session.clients.is_empty()
        });
    }

    /// A session with no tabs that no client shows is of no use to anyone.
    fn forget_if_empty(&mut self, session: SessionId) {
        if self
            .sessions
            .get(&session)
            .is_some_and(|state| state.tabs.is_empty() && state.clients.is_empty())
        {
            self.sessions.remove(&session);
        }
    }

    fn open_tab(
        &mut self,
        client: ClientId,
        id: u32,
        session_id: SessionId,
        index: usize,
        command: &Command,
        size: Size,
    ) {
        if !self.sessions.contains_key(&session_id) {
            self.answer(client, id, Answer::Gone);
            return;
        }
        let terminal = self.next_id();
        self.answer(client, id, Answer::Opened { terminal });
        let viewers: Vec<ClientId> = self
            .sessions
            .get(&session_id)
            .map(|session| session.clients.iter().copied().collect())
            .unwrap_or_default();
        let failure = self.spawn(terminal, client, session_id, command, size, &viewers);
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        let index = index.min(session.tabs.len());
        session.tabs.insert(index, TabState::new(terminal));
        let Some(tab) = self.tab_state((session_id, index)) else {
            return;
        };
        let tab = self.tab(tab, caret_protocol::NEWEST);
        self.broadcast(
            session_id,
            &Message::TabOpened {
                session: session_id,
                index: index as u32,
                tab,
            },
        );
        if let Some(reason) = failure {
            self.broadcast(session_id, &Message::Failed { terminal, reason });
        }
    }

    /// Starts `command` in a pane after `at`'s, which the split leaves half of its room.
    fn split(
        &mut self,
        client: ClientId,
        id: u32,
        at: TerminalId,
        vertical: bool,
        command: &Command,
        size: Size,
    ) {
        let Some(place) = self.find_tab(at).filter(|&place| {
            self.tab_state(place)
                .is_some_and(|tab| tab.root.contains(at) && tab.root.panes().len() < MOST_PANES)
        }) else {
            self.answer(client, id, Answer::Gone);
            return;
        };
        let terminal = self.next_id();
        self.answer(client, id, Answer::Opened { terminal });
        let viewers = self.pane_viewers(place.0);
        let failure = self.spawn(terminal, client, place.0, command, size, &viewers);
        let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        else {
            return;
        };
        tab.root.split(at, terminal, vertical);
        let Some(tab) = self.tab_state(place) else {
            return;
        };
        let layout = Self::layout(place.0, tab);
        self.broadcast_versions(place.0, None, |version| {
            (version >= PANES).then(|| layout.clone())
        });
        // A tab's title comes with it; a pane's is told apart.
        if let Some(title) = self
            .terminals
            .get(&terminal)
            .map(|entry| entry.title.clone())
        {
            self.broadcast_for(terminal, &Message::Title { terminal, title });
        }
        if let Some(reason) = failure {
            self.broadcast_for(terminal, &Message::Failed { terminal, reason });
        }
    }

    /// The clients of `session` that are shown panes other than a tab's first.
    fn pane_viewers(&self, session: SessionId) -> Vec<ClientId> {
        self.sessions
            .get(&session)
            .map(|session| {
                session
                    .clients
                    .iter()
                    .copied()
                    .filter(|&viewer| self.version(viewer) >= PANES)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Lays out the tab whose one pane is `terminal` as `plan` says, in one change of its
    /// layout so that the running program is resized once.
    fn arrange(&mut self, client: ClientId, id: u32, terminal: TerminalId, plan: &Plan) {
        let alone = Node::Pane { terminal };
        let Some(place) = self
            .find_tab(terminal)
            .filter(|&place| self.tab_state(place).is_some_and(|tab| tab.root == alone))
            .filter(|_| plan.kept() == 1 && plan.panes() <= MOST_PANES)
        else {
            self.answer(client, id, Answer::Gone);
            return;
        };
        self.answer(client, id, Answer::Opened { terminal });
        let viewers = self.pane_viewers(place.0);
        let mut started = Vec::new();
        let root = self.planned(plan, terminal, (client, place.0, &viewers), &mut started);
        let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        else {
            return;
        };
        tab.root = root;
        self.relaid(place, terminal);
        for (terminal, failure) in started {
            if let Some(title) = self
                .terminals
                .get(&terminal)
                .map(|entry| entry.title.clone())
            {
                self.broadcast_for(terminal, &Message::Title { terminal, title });
            }
            if let Some(reason) = failure {
                self.broadcast_for(terminal, &Message::Failed { terminal, reason });
            }
        }
    }

    /// The tree `plan` makes around `kept`, its programs started, each noted in `started`
    /// with why it failed, if it did.
    fn planned(
        &mut self,
        plan: &Plan,
        kept: TerminalId,
        place: (ClientId, SessionId, &[ClientId]),
        started: &mut Vec<(TerminalId, Option<String>)>,
    ) -> Node {
        match plan {
            Plan::Kept => Node::Pane { terminal: kept },
            Plan::Run { command, size } => {
                let terminal = self.next_id();
                let failure = self.spawn(terminal, place.0, place.1, command, *size, place.2);
                started.push((terminal, failure));
                Node::Pane { terminal }
            }
            Plan::Split {
                vertical,
                share,
                first,
                second,
            } => Node::Split {
                vertical: *vertical,
                share: (*share).clamp(1, WHOLE - 1),
                first: Box::new(self.planned(first, kept, place, started)),
                second: Box::new(self.planned(second, kept, place, started)),
            },
        }
    }

    fn answer(&self, client: ClientId, id: u32, answer: Answer) {
        self.send(client, &Message::Answer { id, answer });
    }

    fn next_id(&mut self) -> TerminalId {
        let terminal = TerminalId(self.next_terminal);
        self.next_terminal += 1;
        terminal
    }

    /// Starts `command` as `terminal` of `session_id` at `size`, with `client`'s options
    /// and colours, shown to `viewers`; why it could not start, if it could not.
    fn spawn(
        &mut self,
        terminal: TerminalId,
        client: ClientId,
        session_id: SessionId,
        command: &Command,
        size: Size,
        viewers: &[ClientId],
    ) -> Option<String> {
        let (options, palette) = self.clients.get(&client).map_or_else(
            || (default_options(), palette::fallback()),
            |state| (state.options.clone(), state.palette.clone()),
        );
        let spawned = Terminal::spawn(
            terminal,
            command,
            size,
            terminal::options(&options),
            &palette,
            &self.events,
        );
        let title = terminal::program_name(command);
        let (running, failure) = match spawned {
            Ok(running) => (Some(running), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let entry = Entry {
            session: session_id,
            terminal: running,
            failure: failure.clone(),
            title: title.clone(),
            default_title: title,
            hold: command.hold,
            exit_status: None,
            ended: None,
            active: Some(client),
            views: HashMap::new(),
            size,
            shell_directory: None,
            containers: VecDeque::new(),
            command_started: None,
        };
        self.terminals.insert(terminal, entry);
        for &viewer in viewers {
            self.add_view(terminal, viewer, (viewer == client).then_some(size));
        }
        failure
    }

    /// Ends every pane of the tab `terminal` names, and the tab.
    fn close_tab(&mut self, terminal: TerminalId) {
        let Some(place) = self.find_tab(terminal) else {
            return;
        };
        let panes = self
            .tab_state(place)
            .map(|tab| tab.root.panes())
            .unwrap_or_default();
        // Dropping them hangs up on their programs.
        for pane in panes {
            self.terminals.remove(&pane);
        }
        self.take_out(place, None);
    }

    /// Ends the terminal's program and its pane; the tab goes with its last pane.
    fn close(&mut self, terminal: TerminalId) {
        let Some(place) = self.find_tab(terminal) else {
            return;
        };
        let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        else {
            return;
        };
        if !tab.root.contains(terminal) {
            return;
        }
        let first = tab.root.first();
        let rest = tab.root.clone().without(terminal);
        // Dropping it hangs up on the program.
        self.terminals.remove(&terminal);
        let Some(rest) = rest else {
            self.take_out(place, None);
            return;
        };
        if let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        {
            tab.root = rest;
        }
        self.relaid(place, first);
    }

    /// Tells the tab's clients its panes changed, `first` having been its first pane.
    fn relaid(&mut self, place: (SessionId, usize), first: TerminalId) {
        let Some(tab) = self.tab_state(place) else {
            return;
        };
        let layout = Self::layout(place.0, tab);
        let after = tab.root.first();
        let opened = (first != after).then(|| self.tab(tab, 1));
        self.broadcast_versions(place.0, None, |version| {
            (version >= PANES).then(|| layout.clone())
        });
        // Clients from before panes see the tab as its first pane, which is another now.
        let Some(opened) = opened else {
            return;
        };
        let older: Vec<ClientId> = self
            .sessions
            .get(&place.0)
            .map(|session| {
                session
                    .clients
                    .iter()
                    .copied()
                    .filter(|&client| self.version(client) < PANES)
                    .collect()
            })
            .unwrap_or_default();
        for client in older {
            self.drop_view(first, client);
            self.add_view(after, client, None);
            // Opened before the other closes, so that the window is never without tabs.
            self.send(
                client,
                &Message::TabOpened {
                    session: place.0,
                    index: place.1 as u32,
                    tab: opened.clone(),
                },
            );
            self.send(
                client,
                &Message::TabClosed {
                    session: place.0,
                    terminal: first,
                },
            );
            self.tell_state(client, after);
        }
    }

    /// Changes the panes of `terminal`'s tab as `change` does, when it says it did.
    fn rearrange(&mut self, terminal: TerminalId, change: impl FnOnce(&mut Node) -> bool) {
        let Some(place) = self.find_tab(terminal) else {
            return;
        };
        let Some(tab) = self
            .sessions
            .get_mut(&place.0)
            .and_then(|session| session.tabs.get_mut(place.1))
        else {
            return;
        };
        let first = tab.root.first();
        if tab.root.contains(terminal) && change(&mut tab.root) {
            self.relaid(place, first);
        }
    }

    fn broadcast_opened_tab(
        &self,
        session_id: SessionId,
        index: usize,
        moved_protection: Option<(TerminalId, TerminalId)>,
    ) {
        let Some(tab) = self.tab_state((session_id, index)) else {
            return;
        };
        let (newer, older) = (self.tab(tab, PANES), self.tab(tab, 1));
        let layout = Self::layout(session_id, tab);
        self.broadcast_versions(session_id, None, |version| {
            Some(Message::TabOpened {
                session: session_id,
                index: index as u32,
                tab: if version >= PANES {
                    newer.clone()
                } else {
                    older.clone()
                },
            })
        });
        self.broadcast_versions(session_id, None, |version| {
            (version >= PANES).then(|| layout.clone())
        });
        if let Some((from, to)) = moved_protection {
            self.broadcast_tab_protected(session_id, None, from, false);
            self.broadcast_tab_protected(session_id, None, to, true);
        }
    }

    fn attach_session_clients_to_tab(&mut self, session_id: SessionId, index: usize) {
        // Clients start the new tab's panes again, so they see them whole.
        let clients: Vec<ClientId> = self
            .sessions
            .get(&session_id)
            .map(|session| session.clients.iter().copied().collect())
            .unwrap_or_default();
        for client in clients {
            let shown = self
                .tab_state((session_id, index))
                .map(|tab| tab.shown(self.version(client)))
                .unwrap_or_default();
            for pane in shown {
                self.add_view(pane, client, None);
                self.tell_state(client, pane);
            }
        }
    }

    /// Takes the pane out of its tab into a tab of its own, after it. The tab keeps its
    /// key's pane, so that a tab's key is never another's pane: when that is the one
    /// taken out, the others go to the new tab before it instead, with its name.
    fn pane_to_tab(&mut self, terminal: TerminalId) {
        let Some((session_id, index)) = self.find_tab(terminal) else {
            return;
        };
        let key = self.next_id();
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        let Some(tab) = session.tabs.get_mut(index) else {
            return;
        };
        if !tab.root.contains(terminal) {
            return;
        }
        let first = tab.root.first();
        let Some(rest) = tab.root.clone().without(terminal) else {
            return;
        };
        let alone = Node::Pane { terminal };
        let (kept, index, added, moved_protection) = if tab.key == terminal {
            let protected = std::mem::take(&mut tab.protected);
            let added = TabState {
                key,
                root: rest,
                name: tab.name.take(),
                protected,
            };
            tab.root = alone;
            (
                index + 1,
                index,
                added,
                protected.then_some((terminal, key)),
            )
        } else {
            tab.root = rest;
            let added = TabState {
                key,
                root: alone,
                name: None,
                protected: false,
            };
            (index, index + 1, added, None)
        };
        session.tabs.insert(index, added);
        self.relaid((session_id, kept), first);
        self.broadcast_opened_tab(session_id, index, moved_protection);
        self.attach_session_clients_to_tab(session_id, index);
    }

    /// Takes the tab out of its session, telling every client of it but `mover`, which
    /// moved it elsewhere itself; the session goes with its last tab.
    fn take_out(&mut self, (session_id, index): (SessionId, usize), mover: Option<ClientId>) {
        let Some(tab) = self.tab_state((session_id, index)) else {
            return;
        };
        let (key, first) = (tab.key, tab.root.first());
        self.broadcast_versions(session_id, mover, |version| {
            Some(Message::TabClosed {
                session: session_id,
                terminal: if version >= PANES { key } else { first },
            })
        });
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        session.tabs.remove(index);
        if session.tabs.is_empty() {
            self.drop_session(session_id);
        }
    }

    /// Broadcasts `SessionClosed` and removes `session` and all client references to it.
    fn drop_session(&mut self, session: SessionId) {
        if !self.sessions.contains_key(&session) {
            return;
        }
        self.broadcast(session, &Message::SessionClosed { session });
        if let Some(removed) = self.sessions.remove(&session) {
            for client in removed.clients {
                if let Some(state) = self.clients.get_mut(&client) {
                    state.sessions.remove(&session);
                }
            }
        }
    }

    /// Puts the tab `terminal` names at `index` of `session_id`. `client` moved it there
    /// itself, as a tab is dragged between windows; every other client hears of it.
    fn move_tab(
        &mut self,
        client: ClientId,
        terminal: TerminalId,
        session_id: SessionId,
        index: usize,
    ) {
        let Some(from) = self.find_tab(terminal) else {
            return;
        };
        if !self.sessions.contains_key(&session_id) {
            return;
        }
        if from.0 == session_id {
            let Some(session) = self.sessions.get_mut(&session_id) else {
                return;
            };
            let tab = session.tabs.remove(from.1);
            let index = index.min(session.tabs.len());
            let (key, first) = (tab.key, tab.root.first());
            session.tabs.insert(index, tab);
            self.broadcast_versions(session_id, None, |version| {
                Some(Message::TabMoved {
                    session: session_id,
                    terminal: if version >= PANES { key } else { first },
                    index: index as u32,
                })
            });
            return;
        }
        let mut old_clients = self
            .sessions
            .get(&from.0)
            .map(|session| session.clients.clone())
            .unwrap_or_default();
        // A client showing both sessions moves the tab itself and keeps its panes, so its
        // views stay as they are: shown again, they would forget the frames it asked for.
        let keeps =
            old_clients.contains(&client) && self.sessions[&session_id].clients.contains(&client);
        old_clients.retain(|&viewer| !(keeps && viewer == client));
        let panes = self
            .tab_state(from)
            .map(|tab| tab.root.panes())
            .unwrap_or_default();
        let Some(tab) = self.tab_state(from).map(|tab| TabState {
            key: tab.key,
            root: tab.root.clone(),
            name: tab.name.clone(),
            protected: tab.protected,
        }) else {
            return;
        };
        self.take_out(from, Some(client));
        for &pane in &panes {
            for &viewer in &old_clients {
                self.drop_view(pane, viewer);
            }
            if let Some(entry) = self.terminals.get_mut(&pane) {
                entry.session = session_id;
            }
        }
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return;
        };
        let index = index.min(session.tabs.len());
        session.tabs.insert(index, tab);
        let mut new_clients: Vec<ClientId> = session.clients.iter().copied().collect();
        new_clients.retain(|&viewer| !(keeps && viewer == client));
        let place = (session_id, index);
        for &viewer in &new_clients {
            let shown = self
                .tab_state(place)
                .map(|tab| tab.shown(self.version(viewer)))
                .unwrap_or_default();
            for pane in shown {
                self.add_view(pane, viewer, None);
            }
        }
        self.broadcast_moved_tab(place, client, keeps, new_clients);
    }

    fn broadcast_moved_tab(
        &mut self,
        place: (SessionId, usize),
        client: ClientId,
        keeps: bool,
        new_clients: Vec<ClientId>,
    ) {
        let (session_id, index) = place;
        let Some(tab) = self.tab_state(place) else {
            return;
        };
        let layout = tab.divided().then(|| Self::layout(session_id, tab));
        let (protected, tab_key) = (tab.protected, tab.key);
        let (newer, older) = (self.tab(tab, PANES), self.tab(tab, 1));
        self.broadcast_versions(session_id, Some(client), |version| {
            Some(Message::TabOpened {
                session: session_id,
                index: index as u32,
                tab: if version >= PANES {
                    newer.clone()
                } else {
                    older.clone()
                },
            })
        });
        if let Some(layout) = layout {
            self.broadcast_versions(session_id, None, |version| {
                (version >= PANES).then(|| layout.clone())
            });
        }
        if protected {
            self.broadcast_tab_protected(session_id, keeps.then_some(client), tab_key, true);
        }
        for viewer in new_clients {
            let shown = self
                .tab_state(place)
                .map(|tab| tab.shown(self.version(viewer)))
                .unwrap_or_default();
            for pane in shown {
                self.tell_state(viewer, pane);
            }
        }
    }

    /// The terminal takes `client`'s size, colours and options from now on.
    fn activate(&mut self, terminal: TerminalId, client: ClientId) {
        let Some(entry) = self.terminals.get_mut(&terminal) else {
            return;
        };
        if entry.active == Some(client) {
            return;
        }
        entry.active = Some(client);
        let size = entry.views.get(&client).and_then(|view| view.size);
        if let (Some(running), Some(state)) = (&entry.terminal, self.clients.get(&client)) {
            running.follow(terminal::options(&state.options), state.palette.clone());
        }
        if let Some(size) = size.filter(|&size| size != entry.size) {
            self.resize(terminal, size);
        }
    }

    fn resize(&mut self, terminal: TerminalId, size: Size) {
        let Some(entry) = self.terminals.get_mut(&terminal) else {
            return;
        };
        entry.size = size;
        if let Some(running) = &entry.terminal {
            running.resize(size);
        }
    }

    fn event(&mut self, terminal: TerminalId, event: Event) {
        let Some(entry) = self.terminals.get_mut(&terminal) else {
            return;
        };
        match event {
            Event::Title(title) => {
                entry.title = if title.is_empty() {
                    entry.default_title.clone()
                } else {
                    title
                };
                let title = entry.title.clone();
                self.broadcast_for(terminal, &Message::Title { terminal, title });
            }
            Event::Clipboard { primary, text } => {
                let message = Message::Clipboard {
                    terminal,
                    primary,
                    text,
                };
                match entry.active {
                    Some(client) => self.send(client, &message),
                    None => self.broadcast_for(terminal, &message),
                }
            }
            Event::Bell => self.broadcast_for(terminal, &Message::Bell { terminal }),
            Event::Report(report) => self.report(terminal, report),
            Event::Exited(status) => {
                entry.exit_status = Some(status);
                self.program_ended(terminal);
            }
            Event::NotStarted(reason) => {
                entry.failure = Some(reason.clone());
                self.broadcast_for(terminal, &Message::Failed { terminal, reason });
            }
            Event::Crashed(reason) => {
                entry.terminal = None;
                // Should what replaces it crash as well, nothing replaces that.
                if entry.failure.replace(reason.clone()).is_none() {
                    self.replace_crashed(terminal, reason.clone());
                }
                self.broadcast_for(terminal, &Message::Failed { terminal, reason });
            }
        }
    }

    /// Puts a terminal that says why in place of one that crashed, for its pane to show.
    fn replace_crashed(&mut self, terminal: TerminalId, reason: String) {
        let Some(entry) = self.terminals.get(&terminal) else {
            return;
        };
        let viewers: Vec<ClientId> = entry.views.keys().copied().collect();
        let client = entry.active.or_else(|| viewers.first().copied());
        let (options, palette) = client
            .and_then(|client| self.clients.get(&client))
            .map_or_else(
                || (default_options(), palette::fallback()),
                |state| (state.options.clone(), state.palette.clone()),
            );
        let showing = Terminal::showing(
            terminal,
            reason,
            entry.size,
            terminal::options(&options),
            &palette,
            &self.events,
        );
        let showing = match showing {
            Ok(showing) => showing,
            Err(error) => {
                tracing::error!("replacing terminal {}: {error}", terminal.0);
                return;
            }
        };
        for &viewer in &viewers {
            self.show(&showing, viewer);
            // What it had asked of the one that crashed will not come.
            showing.want_frame(viewer);
        }
        if let Some(entry) = self.terminals.get_mut(&terminal) {
            entry.terminal = Some(showing);
        }
    }

    /// Closes the tab, unless a held program failed: then what it wrote stays, and its
    /// clients describe how it ended.
    fn program_ended(&mut self, terminal: TerminalId) {
        let Some(entry) = self.terminals.get_mut(&terminal) else {
            return;
        };
        match entry.exit_status.filter(|status| !status.success()) {
            Some(status) if entry.hold => {
                entry.ended = Some(status);
                self.broadcast_for(
                    terminal,
                    &Message::Ended {
                        terminal,
                        code: status.code(),
                        signal: status.signal(),
                    },
                );
            }
            _ => self.close(terminal),
        }
    }

    fn report(&mut self, terminal: TerminalId, report: Report) {
        let Some(entry) = self.terminals.get_mut(&terminal) else {
            return;
        };
        // While a command runs, what reaches the terminal is its output, which may be a
        // file or another machine's: only the shell says where it is.
        let from_command = entry.command_started.is_some();
        match report {
            Report::Directory(_) | Report::ContainerEntered { .. } | Report::ContainerLeft
                if from_command => {}
            Report::Directory(directory) => entry.shell_directory = Some(directory),
            Report::Notification { title, body } => self.broadcast_for(
                terminal,
                &Message::Notification {
                    terminal,
                    title,
                    body,
                },
            ),
            Report::CommandStarted => {
                entry.command_started = Some(Instant::now());
                self.broadcast_for(terminal, &Message::CommandStarted { terminal });
            }
            Report::CommandFinished(status) => {
                if let Some(started) = entry.command_started.take() {
                    let seconds = started.elapsed().as_secs();
                    self.broadcast_for(
                        terminal,
                        &Message::CommandFinished {
                            terminal,
                            seconds,
                            status,
                        },
                    );
                }
            }
            Report::ContainerEntered { name, runtime } => {
                if entry.containers.len() == MOST_CONTAINERS {
                    entry.containers.pop_front();
                }
                entry.containers.push_back((name, runtime));
            }
            Report::ContainerLeft => {
                entry.containers.pop_back();
            }
        }
    }
}

#[cfg(test)]
mod tests;
