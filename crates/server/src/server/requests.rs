use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use caret_protocol::layout::Side;
use caret_protocol::{
    Answer, Bytes, Command, Message, Options, Palette, Question, Request, Scroll, SessionEntry,
    SessionId, SessionInfo, Size, TerminalId,
};

use super::{ClientId, Entry, PANES, PROTECT_TABS, Server, Session, encoded};
use crate::terminal::{self, Terminal};

/// The first protocol version whose clients can be asked to let a session go.
const DETACH_EVERYONE: u16 = 5;

/// The first protocol version whose clients can ask for scrollback rows above the view.
const ROWS_ABOVE: u16 = 8;

impl Server {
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

    pub(super) fn request(&mut self, client: ClientId, request: Request) {
        let Some(request) = self.route_session_request(client, request) else {
            return;
        };
        let Some(request) = self.route_tab_request(client, request) else {
            return;
        };
        self.route_terminal_request(client, request);
    }

    /// How many programs other than the shells they started with run in `sessions`.
    pub(super) fn programs(&self, sessions: &[SessionId]) -> Answer {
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

    pub(super) fn broadcast_tab_protected(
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

    pub(super) fn ask(&mut self, client: ClientId, id: u32, question: Question) {
        if let Some(answer) = self.ask_direct(client, id, question) {
            self.send(client, &Message::Answer { id, answer });
        }
    }

    pub(super) fn new_session(&mut self, client: ClientId) -> Answer {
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
}
