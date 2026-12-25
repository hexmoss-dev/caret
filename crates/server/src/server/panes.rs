use std::collections::{HashMap, VecDeque};
use std::os::unix::process::ExitStatusExt;
use std::time::Instant;

use caret_protocol::layout::{MOST_PANES, Node, Plan, WHOLE};
use caret_protocol::{Answer, Command, Message, SessionId, Size, TerminalId};
use caret_term::Report;

use super::{ClientId, Entry, PANES, Server, TabState, default_options};
use crate::palette;
use crate::terminal::{self, Event, Terminal};

/// Containers a terminal keeps track of, innermost last. Any program's output can claim to
/// enter one, and only a shell that says when commands run tells them apart.
pub(super) const MOST_CONTAINERS: usize = 16;

impl Server {
    pub(super) fn open_tab(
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
    pub(super) fn split(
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
    pub(super) fn arrange(&mut self, client: ClientId, id: u32, terminal: TerminalId, plan: &Plan) {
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

    /// Starts `command` as `terminal` of `session_id` at `size`, with `client`'s options
    /// and colours, shown to `viewers`; why it could not start, if it could not.
    pub(super) fn spawn(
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
    pub(super) fn close_tab(&mut self, terminal: TerminalId) {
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
    pub(super) fn close(&mut self, terminal: TerminalId) {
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
    pub(super) fn rearrange(
        &mut self,
        terminal: TerminalId,
        change: impl FnOnce(&mut Node) -> bool,
    ) {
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
    pub(super) fn pane_to_tab(&mut self, terminal: TerminalId) {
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

    /// The terminal takes `client`'s size, colours and options from now on.
    pub(super) fn activate(&mut self, terminal: TerminalId, client: ClientId) {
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

    pub(super) fn resize(&mut self, terminal: TerminalId, size: Size) {
        let Some(entry) = self.terminals.get_mut(&terminal) else {
            return;
        };
        entry.size = size;
        if let Some(running) = &entry.terminal {
            running.resize(size);
        }
    }

    pub(super) fn event(&mut self, terminal: TerminalId, event: Event) {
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

    pub(super) fn report(&mut self, terminal: TerminalId, report: Report) {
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
