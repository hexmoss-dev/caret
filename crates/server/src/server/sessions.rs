use std::os::unix::process::ExitStatusExt;

use caret_protocol::{Message, SessionId, Size, TerminalId};

use super::{ClientId, PANES, PROTECT_TABS, Server, TabState, View};

impl Server {
    pub(super) fn attach(&mut self, client: ClientId, session_id: SessionId) {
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
    pub(super) fn add_view(&mut self, terminal: TerminalId, client: ClientId, size: Option<Size>) {
        if let Some(running) = self.running(terminal) {
            self.show(running, client);
        }
        if let Some(entry) = self.terminals.get_mut(&terminal) {
            entry.views.insert(client, View { size });
        }
    }

    /// Stops `client` seeing `terminal`.
    pub(super) fn drop_view(&mut self, terminal: TerminalId, client: ClientId) {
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
    pub(super) fn tell_state(&self, client: ClientId, terminal: TerminalId) {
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

    pub(super) fn detach(&mut self, client: ClientId, session_id: SessionId) {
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

    pub(super) fn disconnected(&mut self, client: ClientId) {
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

    /// Takes the tab out of its session, telling every client of it but `mover`, which
    /// moved it elsewhere itself; the session goes with its last tab.
    pub(super) fn take_out(
        &mut self,
        (session_id, index): (SessionId, usize),
        mover: Option<ClientId>,
    ) {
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
    pub(super) fn drop_session(&mut self, session: SessionId) {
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
    pub(super) fn move_tab(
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
}
