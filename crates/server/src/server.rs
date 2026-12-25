//! The server's loop: every session, terminal and client, and what each request and each
//! event of a terminal does to them. Everything else, the terminals and the clients'
//! sockets, runs on threads that send it [`Input`].

mod panes;
mod requests;
mod sessions;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::process::ExitStatus;
use std::sync::mpsc;
use std::time::Instant;

use caret_protocol::layout::Node;
use caret_protocol::{
    Answer, CursorShape, Message, Options, Palette, Request, SessionId, Size, Tab, TerminalId,
};

use crate::listen::Outbox;
use crate::palette;
use crate::terminal::{Event, Look, Terminal};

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

/// The first protocol version with split panes.
const PANES: u16 = 2;

/// The first protocol version whose clients keep the row under a view scrolled up.
const ROW_BELOW: u16 = 6;

/// The first protocol version with close protection on tabs.
const PROTECT_TABS: u16 = 7;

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

    fn answer(&self, client: ClientId, id: u32, answer: Answer) {
        self.send(client, &Message::Answer { id, answer });
    }

    fn next_id(&mut self) -> TerminalId {
        let terminal = TerminalId(self.next_terminal);
        self.next_terminal += 1;
        terminal
    }
}
