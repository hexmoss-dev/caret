//! The window's tabs: each a tree of split panes of the session's terminals, opened,
//! shown, closed and named as the server tells.

use super::presets;
use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::time::Duration;

use caret_protocol::layout::{MOST_PANES, Node};
use caret_protocol::{Bytes, Command, Frame, Question, Request, Rgb, SessionId, Size, TerminalId};

use meridian_toolkit::DragPhase;

use super::view::{TabKey, TabLabel};
use super::{App, Asked};
use crate::config::SessionListClick;
use crate::glide::Glide;
use crate::grid::{Grid, Unresolved};
use crate::panes::{self, Direction, Placed, Rect};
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

    /// The room the panes of a tab share, in device pixels from the terminals' corner.
    pub(super) fn area(&self) -> Option<Rect> {
        let (width, height) = self.size?;
        let padding = self.device(super::PADDING) as i32;
        let top = self.device(self.top_inset()) as i32 + padding;
        Some(Rect {
            x: padding,
            y: top,
            width: (self.device(width) as i32 - 2 * padding).max(1),
            height: (self.device(height) as i32 - top - padding).max(1),
        })
    }

    /// The pixels between the two sides of a split.
    pub(super) fn gap(&self) -> i32 {
        self.device(2 * super::PADDING) as i32
    }

    pub(super) fn lay_out(&self, root: &Node) -> Placed {
        self.area()
            .map(|area| panes::place(root, area, self.gap()))
            .unwrap_or_default()
    }

    /// Where the panes of `tab` are shown.
    fn lay_out_tab(&self, tab: &Tab) -> Placed {
        if tab.zoomed {
            self.lay_out(&Node::Pane {
                terminal: tab.focused,
            })
        } else {
            self.lay_out(&tab.root)
        }
    }

    /// Where the panes of the tab shown are.
    pub(super) fn placed(&self) -> Placed {
        self.tabs
            .get(self.selected)
            .map(|tab| self.lay_out_tab(tab))
            .unwrap_or_default()
    }

    /// The size of a grid filling `rect`.
    pub(super) fn size_of(&self, rect: Rect) -> Size {
        let cell = self.fonts.cell();
        let fit = |pixels: i32, cell: i32| {
            u16::try_from((pixels / cell.max(1)).max(1)).unwrap_or(u16::MAX)
        };
        Size {
            columns: fit(rect.width, cell.width),
            lines: fit(rect.height, cell.height),
            cell_width: u16::try_from(cell.width).unwrap_or(u16::MAX),
            cell_height: u16::try_from(cell.height).unwrap_or(u16::MAX),
        }
    }

    /// Tells the server the size and under-toolbar scrollback row count of each pane of the
    /// tab at `index` that changed.
    pub(super) fn resize_panes(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let placed = self.lay_out_tab(tab);
        let area_y = self.area().map(|area| area.y);
        let top_above = if self.server.version >= ROWS_ABOVE {
            self.above_rows()
        } else {
            0
        };
        let updates: Vec<(TerminalId, Size, usize)> = placed
            .panes
            .iter()
            .map(|&(terminal, rect)| {
                let above = if Some(rect.y) == area_y { top_above } else { 0 };
                (terminal, self.size_of(rect), above)
            })
            .collect();
        let selected_focused = (index == self.selected).then(|| self.tabs[index].focused);
        let supports_above = self.server.version >= ROWS_ABOVE;
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        for (terminal, size, above) in updates {
            if let Some(pane) = tab.panes.get_mut(&terminal) {
                if pane.size != Some(size) {
                    pane.size = Some(size);
                    self.server.send(&Request::Resize { terminal, size });
                }
                if selected_focused == Some(terminal) {
                    self.grid.set_above(above);
                } else {
                    pane.grid.set_above(above);
                }
                if supports_above && pane.above != Some(above) {
                    pane.above = Some(above);
                    self.server.send(&Request::Above {
                        terminal,
                        rows: above as u16,
                    });
                }
            }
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
        let closed = self.tabs.remove(index);
        self.protected_tabs.remove(&(closed.session, closed.key));
        for pane in closed.panes.keys() {
            self.forget_confirming(*pane);
        }
        self.forget_confirming(closed.key);
        if self.tabs.is_empty() {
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
        self.retitle();
        if shows_another {
            self.sync_scrolled_past_top();
            self.reveal();
        }
    }

    /// The panes the server says the tab `key` has now.
    pub(super) fn tab_layout(&mut self, key: TerminalId, root: Node) {
        let Some(index) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let shown = index == self.selected;
        let panes = root.panes();
        let tab = &self.tabs[index];
        let lost_focus = !root.contains(tab.focused);
        let opened = self.opened_pane.filter(|&pane| root.contains(pane));
        let focus = if let Some(opened) = opened {
            opened
        } else if lost_focus {
            // The pane that was before it in order, which took its room or was next to it.
            let order = tab.root.panes();
            let at = order
                .iter()
                .position(|&pane| pane == tab.focused)
                .unwrap_or(0);
            order[..at]
                .iter()
                .rev()
                .chain(&order[at..])
                .find(|pane| root.contains(**pane))
                .copied()
                .unwrap_or_else(|| root.first())
        } else {
            tab.focused
        };
        if opened.is_some() {
            self.opened_pane = None;
        }
        let changes_focus = focus != tab.focused;
        if shown && changes_focus {
            self.leave_focused();
        }
        let background = self.palette.background;
        let tab = &mut self.tabs[index];
        tab.root = root;
        tab.panes.retain(|terminal, _| panes.contains(terminal));
        for terminal in &panes {
            tab.panes
                .entry(*terminal)
                .or_insert_with(|| Pane::new(String::new(), background));
        }
        tab.focused = focus;
        tab.zoomed = false;
        if shown && changes_focus {
            self.swap_focused();
        }
        self.resize_panes(index);
        // A pane taken out to a tab of its own is shown there.
        let moved = self.moved_pane.map(|terminal| Node::Pane { terminal });
        if moved.as_ref() == Some(&self.tabs[index].root) {
            self.moved_pane = None;
            if !shown {
                self.show(index);
                return;
            }
        }
        self.retitle();
        if shown {
            self.sync_scrolled_past_top();
            self.reveal();
        }
    }

    /// Moves `terminal`'s tab to `index` of its session's tabs, keeping the one shown.
    pub(super) fn tab_moved(&mut self, terminal: TerminalId, index: u32) {
        let Some(from) = self.tab_of(terminal) else {
            return;
        };
        let (start, count) = self.group(self.tabs[from].session);
        let max = count.saturating_sub(1);
        let to = start + usize::try_from(index).map_or(max, |index| index.min(max));
        self.move_tab_locally(from, to);
    }

    /// Shows the tab after or before the shown one, or the session's next or last tab
    /// while the window shows several, as the wheel turns over the tabs.
    pub(super) fn turn_tabs(&mut self, turned: f32) {
        let steps = if turned > 0.0 { 1 } else { -1 };
        if turned == 0.0 {
            return;
        }
        match self.shown_session().filter(|_| self.grouped()) {
            Some(session) => self.step_tab_of(session, steps),
            None => self.step_tab(steps as isize),
        }
    }

    fn tab_key_at(&self, index: usize) -> Option<TabKey> {
        if self.grouped() {
            self.sessions.get(index).copied().map(TabKey::Session)
        } else {
            self.tabs.get(index).map(|tab| TabKey::Tab(tab.key))
        }
    }

    fn dragged_tab_index(&self) -> Option<usize> {
        let drag = self.tab_drag?;
        match (self.grouped(), drag.key) {
            (true, TabKey::Session(session)) => {
                self.sessions.iter().position(|&shown| shown == session)
            }
            (false, TabKey::Tab(terminal)) => self.tab_of(terminal),
            _ => None,
        }
    }

    fn move_tab_locally(&mut self, from: usize, to: usize) {
        let shown = self.tabs.get(self.selected).map(|tab| tab.key);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to.min(self.tabs.len()), tab);
        if let Some(index) = shown.and_then(|shown| self.tab_of(shown)) {
            self.selected = index;
        }
        self.retitle();
    }

    fn restore_dragged_tab(&mut self, drag: TabDrag) {
        match drag.key {
            TabKey::Session(session) => {
                if self.sessions.contains(&session) {
                    self.move_session(session, drag.origin);
                }
            }
            TabKey::Tab(terminal) => {
                if let Some(now) = self.tab_of(terminal) {
                    let (start, count) = self.group(self.tabs[now].session);
                    let to = start + drag.origin.min(count.saturating_sub(1));
                    self.move_tab_locally(now, to);
                }
            }
        }
    }

    /// Live-shuffles the dragged tab or session into the slot before `before`.
    pub(super) fn tab_over(&mut self, before: usize) {
        let Some(drag) = self.tab_drag else {
            return;
        };
        let Some(now) = self.dragged_tab_index() else {
            self.tab_drag = None;
            self.retitle();
            return;
        };
        let len = if self.grouped() {
            self.sessions.len()
        } else {
            self.tabs.len()
        };
        let clamped = before.min(len);
        let to = if clamped > now { clamped - 1 } else { clamped };
        if to == now || to >= len {
            return;
        }
        match drag.key {
            TabKey::Session(session) => self.move_session(session, to),
            TabKey::Tab(_) => self.move_tab_locally(now, to),
        }
        if let Some(drag) = &mut self.tab_drag {
            drag.moved = true;
        }
    }

    /// Follows the drag of the tab, or the session's tab, at `index` on the toolbar:
    /// recesses its slot while dragging, commits a live-shuffled tab move on drop,
    /// and restores its origin slot on refusal.
    pub(super) fn tab_dragged(&mut self, index: usize, phase: DragPhase) {
        match phase {
            DragPhase::Moved => {}
            DragPhase::Began => {
                if let Some(key) = self.tab_key_at(index) {
                    self.tab_drag = Some(TabDrag {
                        key,
                        origin: index,
                        moved: false,
                    });
                    self.retitle();
                }
            }
            DragPhase::Refused => {
                let Some(drag) = self.tab_drag.take() else {
                    return;
                };
                if drag.moved {
                    self.restore_dragged_tab(drag);
                }
                self.retitle();
            }
            DragPhase::Ended => {
                if let Some(drag) = self.tab_drag.take() {
                    self.commit_tab_drag(drag);
                    self.retitle();
                }
            }
        }
    }

    fn commit_tab_drag(&mut self, drag: TabDrag) {
        if !drag.moved {
            return;
        }
        let TabKey::Tab(terminal) = drag.key else {
            return;
        };
        let Some(now) = self.tab_of(terminal) else {
            return;
        };
        let session = self.tabs[now].session;
        let (start, _) = self.group(session);
        let at = now - start;
        if at != drag.origin {
            self.move_tab_to(terminal, session, at);
        }
    }

    /// Gives the tab, or the session's tab, dragged out of the window a window of its own.
    pub(super) fn tab_detached(&mut self, index: usize) {
        let target = self
            .tab_drag
            .take()
            .map(|drag| drag.key)
            .or_else(|| self.tab_key_at(index));
        self.retitle();
        match target {
            Some(TabKey::Session(session)) => self.session_to_window(session),
            Some(TabKey::Tab(key)) => self.tab_to_window(key),
            None => {}
        }
    }

    /// Puts `terminal`'s tab at `index` of `session`'s tabs, which the window may not
    /// show.
    pub(super) fn move_tab_to(&mut self, terminal: TerminalId, session: SessionId, index: usize) {
        let Some(from) = self.tab_of(terminal) else {
            return;
        };
        self.server.send(&Request::MoveTab {
            terminal,
            session,
            index: u32::try_from(index).unwrap_or(u32::MAX),
        });
        if self.tabs[from].session == session {
            return;
        }
        // The server tells only the other clients of a tab moved between sessions.
        if !self.sessions.contains(&session) {
            let (key, protected) = (self.tabs[from].key, self.tabs[from].protected);
            self.tab_closed(terminal);
            if protected {
                self.protected_tabs.insert((session, key));
            }
            self.retitle();
            return;
        }
        let shown = self.tabs.get(self.selected).map(|tab| tab.key);
        let mut tab = self.tabs.remove(from);
        let old_session = tab.session;
        tab.session = session;
        if tab.protected {
            self.protected_tabs.remove(&(old_session, tab.key));
            self.protected_tabs.insert((session, tab.key));
        }
        let (start, count) = self.group(session);
        self.tabs.insert(start + index.min(count), tab);
        if let Some(index) = shown.and_then(|shown| self.tab_of(shown)) {
            self.selected = index;
        }
        self.retitle();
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

    /// Takes in a frame of `terminal`'s: into the window's cells if its pane is the one
    /// focused, into its own otherwise.
    pub(super) fn tab_frame(&mut self, terminal: TerminalId, frame: Frame) {
        let Some(index) = self.tab_of(terminal) else {
            return;
        };
        let focused = self.tabs[index].focused == terminal;
        let Some(pane) = self.tabs[index].panes.get_mut(&terminal) else {
            return;
        };
        pane.frame_asked = false;
        let offset = frame.offset;
        if index != self.selected {
            // Its glyphs are looked up when it is shown.
            pane.grid.apply(frame, Unresolved);
            return;
        }
        if focused {
            // The server sends a frame only once something changed, if only the cursor,
            // as after a typed space.
            crate::timings::output();
            let old_background = self.grid.background;
            self.grid.apply(frame, self.atlas.lookup(&mut self.fonts));
            if self.grid.background == self.palette.background {
                self.tint_pending = None;
            }
            self.take_due_dark();
            if self.grid.background != old_background {
                self.changed();
            }
        } else {
            pane.grid.apply(frame, self.atlas.lookup(&mut self.fonts));
        }
        self.renew_full_atlas();
        self.show_link();
        self.rows_came(terminal, offset);
        self.sync_scrolled_past_top();
        self.dirty = true;
        self.draw();
    }

    /// Looks every glyph of the panes shown up again, in the atlas as it is now.
    pub(super) fn refill_shown(&mut self) {
        self.grid.refill(self.atlas.lookup(&mut self.fonts));
        if let Some(tab) = self.tabs.get_mut(self.selected) {
            for (terminal, pane) in &mut tab.panes {
                if *terminal != tab.focused {
                    pane.grid.refill(self.atlas.lookup(&mut self.fonts));
                }
            }
        }
    }

    /// Asks for the next frame of each pane shown.
    pub(super) fn ask_frame(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.selected) else {
            return;
        };
        for (&terminal, pane) in &mut tab.panes {
            if !pane.frame_asked {
                self.server.send(&Request::Frame { terminal });
                pane.frame_asked = true;
            }
        }
    }

    /// Tells the focused pane it lost the focus and the pointer, before another takes
    /// them, and takes its cells out of the window's.
    fn leave_focused(&mut self) {
        if let Some(terminal) = self.terminal() {
            self.server.send(&Request::Focus {
                terminal,
                focused: false,
            });
            self.unhover(terminal);
        }
        self.swap_focused();
    }

    /// Shows the tab at `index`.
    pub(super) fn show(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if index != self.selected {
            self.tint_pending = None;
            self.leave_focused();
            self.selected = index;
            self.swap_focused();
        }
        self.tabs[index].attention = false;
        self.remember_tab();
        self.retitle();
        self.sync_scrolled_past_top();
        self.reveal();
    }

    /// Gives the keys to `terminal`'s pane of the tab shown.
    pub(super) fn focus_pane(&mut self, terminal: TerminalId) {
        let Some(tab) = self.tabs.get(self.selected) else {
            return;
        };
        if tab.focused == terminal || !tab.panes.contains_key(&terminal) {
            return;
        }
        self.leave_focused();
        self.tabs[self.selected].focused = terminal;
        self.unzoom();
        self.swap_focused();
        self.retitle();
        self.reveal();
    }

    /// Gives the keys to the pane next to the focused one towards `direction`; false
    /// when there is none.
    pub(super) fn focus_towards(&mut self, direction: Direction) -> bool {
        let Some(from) = self.terminal() else {
            return false;
        };
        match panes::neighbour(&self.placed(), from, direction) {
            Some(terminal) => {
                self.focus_pane(terminal);
                true
            }
            None => false,
        }
    }

    /// Draws the shown tab's cells, which the GPU's copies do not hold, and asks for the
    /// rows it missed while hidden.
    fn reveal(&mut self) {
        self.refill_shown();
        self.renew_full_atlas();
        self.show_link();
        if let Some(terminal) = self.terminal() {
            self.server.send(&Request::Focus {
                terminal,
                focused: self.focused,
            });
        }
        self.ask_frame();
        self.dirty = true;
        self.draw();
    }

    /// Shows the tab `steps` after the shown one among its session's, round from the
    /// last to the first.
    pub(super) fn step_tab(&mut self, steps: isize) {
        let Some(session) = self.shown_session() else {
            return;
        };
        let (start, count) = self.group(session);
        if let Ok(count) = isize::try_from(count)
            && count > 0
            && let Ok(at) = isize::try_from(self.selected.saturating_sub(start))
        {
            self.show(start + (at + steps).rem_euclid(count).unsigned_abs());
        }
    }

    /// Opens a tab after the shown one, running a shell where the shown one's is.
    pub(super) fn new_tab(&mut self) {
        match self.terminal() {
            Some(terminal) => {
                let id = self.server.ask(Question::NextCommand { terminal });
                self.asked.insert(id, Asked::NextCommand(None));
            }
            None => self.open_tab(Command::default()),
        }
    }

    /// Splits the focused pane, the new one beside it or under it, running a shell
    /// where the focused one's is.
    pub(super) fn split(&mut self, vertical: bool) {
        if self.server.version < PANES {
            self.toast(tr!("splitting-needs-newer-server"));
            return;
        }
        let panes = self
            .tabs
            .get(self.selected)
            .map_or(0, |tab| tab.root.panes().len());
        if panes >= MOST_PANES {
            self.toast(tr!("tab-split-limit"));
            return;
        }
        if let Some(terminal) = self.terminal() {
            let id = self.server.ask(Question::NextCommand { terminal });
            self.asked.insert(id, Asked::NextCommand(Some(vertical)));
        }
    }

    /// A program, as its window's command line gives it unless it has its own.
    pub(super) fn filled(&self, mut command: Command) -> Command {
        if command.argv.is_empty() {
            command.argv = self.config.argv();
        }
        // The server's own environment is the user manager's, without the session's.
        if command.env.is_empty() {
            command.env = std::env::vars().collect();
        }
        command
    }

    /// Asks the server to start `command` in a pane after the focused one, which the
    /// two share.
    pub(super) fn open_pane(&mut self, vertical: bool, command: Command) {
        let Some(at) = self.terminal() else {
            return;
        };
        let Some(tab) = self.tabs.get(self.selected) else {
            return;
        };
        // The room the new pane will have, which its program is started at.
        let added = TerminalId(u32::MAX);
        let mut root = tab.root.clone();
        root.split(at, added, vertical);
        let Some(rect) = self.lay_out(&root).rect(added) else {
            return;
        };
        let size = self.size_of(rect);
        let id = self.server.ask(Question::Split {
            terminal: at,
            vertical,
            command: self.filled(command),
            size,
        });
        self.asked.insert(id, Asked::Pane);
    }

    /// Asks the server to start `command` in a tab after the shown one: the custom
    /// command or the shell, in this program's environment unless it has its own.
    pub(super) fn open_tab(&mut self, command: Command) {
        if let Some(session) = self.shown_session() {
            self.open_tab_in(session, command);
        }
    }

    /// Opens a tab in `session`: after the shown one if it is the session's, else last.
    pub(super) fn open_tab_in(&mut self, session: SessionId, command: Command) {
        self.ask_tab(session, command, None);
    }

    /// Opens a tab in `session`, to take the layout of `arrival` if there is one.
    pub(super) fn ask_tab(
        &mut self,
        session: SessionId,
        mut command: Command,
        arrival: Option<Box<presets::Arrival>>,
    ) {
        let Some(size) = self.grid_size else {
            return;
        };
        if command.directory.is_none() && self.tabs.is_empty() {
            command.directory = std::env::current_dir()
                .ok()
                .map(|path| Bytes(path.as_os_str().as_bytes().to_vec()));
        }
        let command = self.filled(command);
        let (start, count) = self.group(session);
        let index = if self
            .tabs
            .get(self.selected)
            .is_some_and(|tab| tab.session == session)
        {
            self.selected - start + 1
        } else {
            count
        };
        let id = self.server.ask(Question::OpenTab {
            session,
            index: u32::try_from(index).unwrap_or(u32::MAX),
            command,
            size,
        });
        self.asked.insert(id, Asked::Tab(size, arrival));
    }

    pub(super) fn tab_title(&self, terminal: TerminalId) -> String {
        self.tab_of(terminal)
            .map_or_else(String::new, |index| self.tabs[index].label())
    }

    pub(super) fn tab_custom_name(&self, terminal: TerminalId) -> Option<String> {
        let index = self.tab_of(terminal)?;
        self.tabs[index]
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    }

    pub(super) fn tab_program_title(&self, terminal: TerminalId) -> String {
        self.tab_of(terminal)
            .and_then(|index| {
                let tab = &self.tabs[index];
                tab.panes
                    .get(&tab.focused)
                    .map(|pane| pane.title.as_str())
                    .filter(|title| !title.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| tr!("terminal"))
    }

    /// Whether `terminal`'s pane is in sight: in the tab shown, in the window that has
    /// the focus.
    pub(super) fn seen(&self, terminal: TerminalId) -> bool {
        self.chrome.active
            && self
                .tabs
                .get(self.selected)
                .is_some_and(|tab| tab.root.contains(terminal))
    }

    /// Marks `terminal`'s tab for something that happened in it, unless it is in sight;
    /// whether it was out of sight.
    pub(super) fn draw_attention(&mut self, terminal: TerminalId) -> bool {
        let Some(index) = self.tab_of(terminal).filter(|_| !self.seen(terminal)) else {
            return false;
        };
        if !self.tabs[index].attention {
            self.tabs[index].attention = true;
            self.retitle();
        }
        true
    }

    /// Takes the mark off the shown tab, which is in sight again.
    pub(super) fn attended(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.selected)
            && std::mem::take(&mut tab.attention)
        {
            self.retitle();
        }
    }

    /// Shows the shown tab's title on the toolbar, or there every tab's, or every
    /// session's while the window shows several.
    pub(super) fn retitle(&mut self) {
        let shown = self.tabs.get(self.selected);
        let (title, page_title, page_subtitle) = self.window_title_parts(shown);
        let current_protected = shown.is_some_and(|tab| tab.protected);
        if title != self.chrome.title
            || page_title != self.chrome.page_title
            || page_subtitle != self.chrome.page_subtitle
            || current_protected != self.chrome.current_protected
        {
            self.chrome.title = title;
            self.chrome.page_title = page_title;
            self.chrome.page_subtitle = page_subtitle;
            self.chrome.current_protected = current_protected;
            self.changed();
        }
        let (labels, selected) = if self.grouped() {
            let session = self.shown_session();
            let selected = self
                .sessions
                .iter()
                .position(|&shown| Some(shown) == session)
                .unwrap_or(0);
            (self.session_labels(), selected)
        } else {
            (self.tabs.iter().map(tab_label).collect(), self.selected)
        };
        let dragged_tab = self.dragged_tab_index();
        if (&labels, selected, dragged_tab)
            != (
                &self.chrome.tabs,
                self.chrome.selected,
                self.chrome.dragged_tab,
            )
        {
            self.chrome.tabs = labels;
            self.chrome.selected = selected;
            self.chrome.dragged_tab = dragged_tab;
            self.changed();
        }
        self.refresh_popup();
        self.dirty = true;
        self.draw();
    }

    fn window_title_parts(&self, shown: Option<&Tab>) -> (String, Option<String>, Option<String>) {
        match shown {
            None => (tr!("terminal"), None, None),
            Some(tab) if self.grouped() => {
                let label = tab.label();
                (
                    format!("{} · {label}", self.session_label(tab.session)),
                    Some(label),
                    Some(self.session_label(tab.session)),
                )
            }
            Some(tab) => {
                let label = tab.label();
                match self.session_names.get(&tab.session) {
                    Some(name) => (format!("{name} — {label}"), Some(label), Some(name.clone())),
                    None => (label.clone(), Some(label), None),
                }
            }
        }
    }
}

fn tab_label(tab: &Tab) -> TabLabel {
    let title = tab.label();
    let panes = u32::try_from(tab.panes.len()).unwrap_or(u32::MAX);
    let tooltip = if panes > 1 {
        let pane_text = tr!("pane-count", count = panes);
        if tab.protected {
            format!("{title} ({pane_text} · {})", tr!("protected"))
        } else {
            format!("{title} ({pane_text})")
        }
    } else if tab.protected {
        format!("{title} · {}", tr!("protected"))
    } else {
        title.clone()
    };
    TabLabel {
        key: TabKey::Tab(tab.key),
        title,
        tooltip,
        attention: tab.attention,
        busy: tab.busy(),
        protected: tab.protected,
        session: None,
    }
}
