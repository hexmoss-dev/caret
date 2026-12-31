//! The window's tabs: each a tree of split panes of the session's terminals, opened,
//! shown, closed and named as the server tells.

mod bar;
mod panes;

use std::collections::HashMap;
use std::time::Duration;

use caret_protocol::layout::Node;
use caret_protocol::{Question, Request, Rgb, SessionId, Size, TerminalId};

use super::view::TabKey;
use super::{App, Asked};
use crate::config::SessionListClick;
use crate::glide::Glide;
use crate::grid::Grid;
use crate::tr;

/// The first protocol version with split panes.
const PANES: u16 = 2;

/// The first protocol version with close protection on tabs.
const PROTECT_TABS: u16 = 7;

/// The first protocol version whose clients can ask for scrollback rows above the view.
const ROWS_ABOVE: u16 = 8;

/// How long a command runs before its tab is marked, so that quick ones do not flicker.
const MARKED_AFTER: Duration = Duration::from_secs(1);

/// Active drag of a tab or session tab on the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TabDrag {
    pub key: TabKey,
    pub origin: usize,
    pub moved: bool,
}

pub struct Pane {
    /// Its view of the history while it moves by less than a row at a time.
    pub glide: Option<Glide>,
    /// The program's title.
    title: String,
    /// The pane's cells, unless it is the focused one of the tab shown: those are the
    /// window's.
    pub grid: Grid,
    /// A frame has been asked of the server and not yet come.
    frame_asked: bool,
    /// Its size as the server was last told.
    size: Option<Size>,
    /// Scrollback rows above the view as the server was last told.
    above: Option<usize>,
    /// The number of the command running in it, as the window counts them.
    command: Option<u32>,
    /// That command has run a while.
    busy: bool,
}

impl Pane {
    fn new(title: String, background: Rgb) -> Self {
        Self {
            title,
            grid: Grid::empty(background),
            glide: None,
            frame_asked: false,
            size: None,
            above: None,
            command: None,
            busy: false,
        }
    }
}

pub struct Tab {
    /// What the server knows the tab by: the terminal it was opened with.
    pub key: TerminalId,
    pub session: SessionId,
    pub root: Node,
    /// The pane that has the keys.
    pub focused: TerminalId,
    pub panes: HashMap<TerminalId, Pane>,
    /// The name the user gave the tab.
    name: Option<String>,
    /// Something happened in it while it was out of sight.
    pub attention: bool,
    /// The focused pane takes the whole tab, the others hidden.
    pub zoomed: bool,
    /// The tab (and its session) cannot be closed until protection is cleared.
    pub protected: bool,
}

impl Tab {
    pub(super) fn label(&self) -> String {
        let title = self
            .panes
            .get(&self.focused)
            .map_or("", |pane| pane.title.as_str());
        self.name
            .as_deref()
            .filter(|name| !name.is_empty())
            .or(Some(title).filter(|title| !title.is_empty()))
            .map_or_else(|| tr!("terminal"), str::to_owned)
    }

    pub(super) fn busy(&self) -> bool {
        self.panes.values().any(|pane| pane.busy)
    }

    fn has(&self, terminal: TerminalId) -> bool {
        self.key == terminal || self.root.contains(terminal)
    }
}

impl App {
    /// The terminal of the pane with the keys, in the tab shown.
    pub(super) fn terminal(&self) -> Option<TerminalId> {
        self.tabs.get(self.selected).map(|tab| tab.focused)
    }

    /// The cells of a pane of the shown tab.
    pub(super) fn grid_of(&self, terminal: TerminalId) -> Option<&Grid> {
        if self.terminal() == Some(terminal) {
            return Some(&self.grid);
        }
        let tab = self.tabs.get(self.selected)?;
        tab.panes.get(&terminal).map(|pane| &pane.grid)
    }

    /// The tab `terminal` is a pane of, or the key of.
    pub(super) fn tab_of(&self, terminal: TerminalId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.has(terminal))
    }

    /// Swaps the window's cells with those of the focused pane of the tab shown, which
    /// are the window's while it is focused and shown.
    fn swap_focused(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.selected)
            && let Some(pane) = tab.panes.get_mut(&tab.focused)
        {
            std::mem::swap(&mut self.grid, &mut pane.grid);
        }
    }

    /// Where the tabs of `session` start among the window's, and how many it has.
    pub(super) fn group(&self, session: SessionId) -> (usize, usize) {
        let order = |session: SessionId| {
            self.sessions
                .iter()
                .position(|&shown| shown == session)
                .unwrap_or(usize::MAX)
        };
        let own = order(session);
        let start = self
            .tabs
            .iter()
            .take_while(|tab| order(tab.session) < own)
            .count();
        let count = self
            .tabs
            .iter()
            .filter(|tab| tab.session == session)
            .count();
        (start, count)
    }

    /// The session of the tab shown, or the one the window started with.
    pub(super) fn shown_session(&self) -> Option<SessionId> {
        self.tabs
            .get(self.selected)
            .map(|tab| tab.session)
            .or_else(|| self.sessions.first().copied())
    }

    /// The session as the user knows it: by the name they gave it, or its number.
    pub(super) fn session_label(&self, session: SessionId) -> String {
        self.session_names
            .get(&session)
            .cloned()
            .unwrap_or_else(|| tr!("session-number", number = session.0))
    }

    /// Shows `session`'s tabs in the window too, after the others.
    pub(super) fn show_session(&mut self, session: SessionId) {
        if self.server.version < PANES {
            self.toast(tr!("showing-sessions-needs-newer-server"));
            return;
        }
        if self.sessions.contains(&session) {
            self.show_session_tab(session);
            return;
        }
        self.arriving = Some((session, None));
        self.sessions.push(session);
        self.server.send(&Request::Attach { session });
    }

    /// Shows `session` in place of the shown one, which keeps running in the server.
    pub(super) fn replace_session(&mut self, session: SessionId) {
        if self.sessions.contains(&session) {
            self.show_session_tab(session);
            return;
        }
        self.show_session(session);
        if let Some(arriving) = &mut self.arriving {
            arriving.1 = self.tabs.get(self.selected).map(|tab| tab.session);
        }
    }

    /// Notes that the new `session` is coming to this window, as the setting has it.
    pub(super) fn arrive(&mut self, session: SessionId) {
        let replaces = (self.config.session_list_click == SessionListClick::Replace)
            .then(|| self.tabs.get(self.selected).map(|tab| tab.session))
            .flatten();
        self.arriving = Some((session, replaces));
    }

    /// Shows the session on its way once it has a tab, letting go of the one it replaces.
    pub(super) fn session_arrived(&mut self) {
        let Some((session, replaces)) = self.arriving else {
            return;
        };
        if self.session_tab(session).is_none() {
            return;
        }
        self.arriving = None;
        self.show_session_tab(session);
        if let Some(replaced) = replaces.filter(|replaced| self.sessions.contains(replaced)) {
            if let Some(place) = self.sessions.iter().position(|&shown| shown == replaced) {
                self.move_session(session, place);
            }
            self.detach_session(replaced);
        }
    }

    /// Stops showing `session`, which keeps running in the server; the window goes with
    /// its last session.
    pub(super) fn detach_session(&mut self, session: SessionId) {
        if self.sessions == [session] {
            self.end(true);
            return;
        }
        self.leave_session(session);
        self.session_gone(session, true);
        if !self.sessions.is_empty() && self.chrome.sessions.is_none() {
            let id = self.server.ask(Question::Sessions);
            self.asked.insert(id, Asked::DetachedCount);
        }
    }

    /// Lets go of `session`'s tabs, which the window no longer shows.
    pub(super) fn session_gone(&mut self, session: SessionId, keep_protected: bool) {
        let keys: Vec<(TerminalId, bool)> = self
            .tabs
            .iter()
            .filter(|tab| tab.session == session)
            .map(|tab| (tab.key, tab.protected))
            .collect();
        for (key, protected) in keys {
            self.tab_closed(key);
            if keep_protected && protected {
                self.protected_tabs.insert((session, key));
            }
        }
        self.sessions.retain(|&shown| shown != session);
        self.session_names.remove(&session);
        if self.sessions.is_empty() {
            self.quit();
        }
        self.retitle();
    }

    /// A tab the server opened in `session`, at `index` of its tabs.
    pub(super) fn tab_opened(&mut self, session: SessionId, index: u32, tab: caret_protocol::Tab) {
        let (start, count) = self.group(session);
        let index = start + usize::try_from(index).map_or(count, |index| index.min(count));
        if index <= self.selected && !self.tabs.is_empty() {
            self.selected += 1;
        }
        let key = tab.terminal;
        self.tabs.insert(
            index,
            Tab {
                key,
                session,
                root: Node::Pane { terminal: key },
                focused: key,
                panes: HashMap::from([(key, Pane::new(tab.title, self.palette.background))]),
                name: tab.name,
                attention: false,
                zoomed: false,
                protected: false,
            },
        );
        self.resize_panes(index);
        if self.tabs.len() == 1 || self.opened == Some(key) {
            self.opened = None;
            self.show(index);
        }
        self.retitle();
    }

    pub(super) fn tab_closed(&mut self, terminal: TerminalId) {
        let Some(index) = self.tab_of(terminal) else {
            return;
        };
        let closing_active = index == self.selected && self.tabs.len() > 1;
        let was_under = closing_active && self.has_output_under_toolbar();
        let departing = was_under
            .then(|| self.capture_departing_top_band())
            .flatten();
        let closed = self.tabs.remove(index);
        self.protected_tabs.remove(&(closed.session, closed.key));
        for pane in closed.panes.keys() {
            self.forget_confirming(*pane);
        }
        self.forget_confirming(closed.key);
        if self.tabs.is_empty() {
            self.snap_top_band();
            return;
        }
        let mut shows_another = false;
        if index < self.selected {
            self.selected -= 1;
        } else if index == self.selected {
            // The closed tab's focused cells were the window's: the next tab's take their
            // place.
            self.selected = index.min(self.tabs.len() - 1);
            self.swap_focused();
            shows_another = true;
        }
        if shows_another {
            self.finish_tab_band_transition(was_under, departing);
        }
        self.retitle();
        if shows_another {
            self.reveal();
        }
    }

    pub(super) fn tab_named(&mut self, terminal: TerminalId, name: Option<String>) {
        if let Some(index) = self.tab_of(terminal) {
            self.tabs[index].name = name;
            self.retitle();
        }
    }

    pub(super) fn tab_protected(&mut self, terminal: TerminalId, protected: bool) {
        if let Some(index) = self.tab_of(terminal) {
            let tab = &mut self.tabs[index];
            tab.protected = protected;
            let (session, key) = (tab.session, tab.key);
            if protected {
                self.protected_tabs.insert((session, key));
                self.cancel_protected_close(key);
            } else {
                self.protected_tabs.remove(&(session, key));
            }
            let count = self.session_protected_count(session);
            if let Some(sheet) = &mut self.chrome.sessions
                && let Some(row) = sheet.rows.iter_mut().find(|row| row.session == session)
            {
                row.protected_tabs = count;
                self.changed();
            }
            self.retitle();
        }
    }

    /// Sets or clears close protection on the tab `terminal` names.
    pub(super) fn protect_tab(&mut self, terminal: TerminalId, protected: bool) {
        if self.server.version < PROTECT_TABS {
            self.toast(tr!("protecting-tabs-needs-newer-server"));
            return;
        }
        self.server.send(&Request::ProtectTab {
            terminal,
            protected,
        });
    }

    /// Toggles close protection on the currently shown tab.
    pub(super) fn toggle_protect_tab(&mut self) {
        if let Some(tab) = self.tabs.get(self.selected) {
            self.protect_tab(tab.key, !tab.protected);
        }
    }

    /// How many protected tabs `session` has, using live tab state while attached.
    pub(super) fn session_protected_count(&self, session: SessionId) -> u32 {
        if self.sessions.contains(&session) {
            u32::try_from(
                self.tabs
                    .iter()
                    .filter(|tab| tab.session == session && tab.protected)
                    .count(),
            )
            .unwrap_or(u32::MAX)
        } else {
            u32::try_from(
                self.protected_tabs
                    .iter()
                    .filter(|&&(listed, _)| listed == session)
                    .count(),
            )
            .unwrap_or(u32::MAX)
        }
    }

    /// Whether `session` has at least one protected tab and therefore cannot be closed.
    pub(super) fn session_is_protected(&self, session: SessionId) -> bool {
        self.session_protected_count(session) > 0
    }

    /// Marks `terminal`'s tab once the command started in it has run a while, unless
    /// it ended first.
    pub(super) fn command_started(&mut self, terminal: TerminalId) {
        self.commands += 1;
        let command = self.commands;
        let Some(pane) = self.pane_mut(terminal) else {
            return;
        };
        pane.command = Some(command);
        // Let run once the command ends: its number tells it whether it still runs.
        self.later(MARKED_AFTER, move |app| {
            if let Some(pane) = app
                .pane_mut(terminal)
                .filter(|pane| pane.command == Some(command))
            {
                pane.busy = true;
                app.retitle();
            }
        })
        .keep();
    }

    pub(super) fn command_ended(&mut self, terminal: TerminalId) {
        let Some(pane) = self.pane_mut(terminal) else {
            return;
        };
        pane.command = None;
        if std::mem::take(&mut pane.busy) {
            self.retitle();
        }
    }

    fn pane_mut(&mut self, terminal: TerminalId) -> Option<&mut Pane> {
        let index = self.tab_of(terminal)?;
        self.tabs[index].panes.get_mut(&terminal)
    }

    pub(super) fn tab_titled(&mut self, terminal: TerminalId, title: String) {
        if let Some(index) = self.tab_of(terminal)
            && let Some(pane) = self.tabs[index].panes.get_mut(&terminal)
        {
            pane.title = title;
            self.retitle();
        }
    }
}
