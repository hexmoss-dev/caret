//! Pane layout, sizing, frames, focus switching, and opening tabs or split panes.

use std::os::unix::ffi::OsStrExt;

use caret_protocol::layout::{MOST_PANES, Node};
use caret_protocol::{Bytes, Command, Frame, Question, Request, SessionId, Size, TerminalId};

use super::{PANES, Pane, ROWS_ABOVE, Tab};
use crate::app::{App, Asked, PADDING, presets};
use crate::grid::Unresolved;
use crate::panes::{self, Direction, Placed, Rect};
use crate::tr;

impl App {
    /// The room the panes of a tab share, in device pixels from the terminals' corner.
    pub(in crate::app) fn area(&self) -> Option<Rect> {
        let (width, height) = self.size?;
        let padding = self.device(PADDING) as i32;
        let top = self.device(self.top_inset()) as i32 + padding;
        Some(Rect {
            x: padding,
            y: top,
            width: (self.device(width) as i32 - 2 * padding).max(1),
            height: (self.device(height) as i32 - top - padding).max(1),
        })
    }

    /// The pixels between the two sides of a split.
    pub(in crate::app) fn gap(&self) -> i32 {
        self.device(2 * PADDING) as i32
    }

    pub(in crate::app) fn lay_out(&self, root: &Node) -> Placed {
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
    pub(in crate::app) fn placed(&self) -> Placed {
        self.tabs
            .get(self.selected)
            .map(|tab| self.lay_out_tab(tab))
            .unwrap_or_default()
    }

    /// The size of a grid filling `rect`.
    pub(in crate::app) fn size_of(&self, rect: Rect) -> Size {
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
    pub(in crate::app) fn resize_panes(&mut self, index: usize) {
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

    /// The panes the server says the tab `key` has now.
    pub(in crate::app) fn tab_layout(&mut self, key: TerminalId, root: Node) {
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
        if shown {
            self.sync_scrolled_past_top();
        }
        self.retitle();
        if shown {
            self.reveal();
        }
    }

    /// Takes in a frame of `terminal`'s: into the window's cells if its pane is the one
    /// focused, into its own otherwise.
    pub(in crate::app) fn tab_frame(&mut self, terminal: TerminalId, frame: Frame) {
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
            let old_selection = self.grid.has_selection();
            let old_cursor_blink = (self.grid.cursor.is_some(), self.grid.cursor_blinks);
            self.grid.apply(frame, self.atlas.lookup(&mut self.fonts));
            if (self.grid.cursor.is_some(), self.grid.cursor_blinks) != old_cursor_blink {
                self.restart_blink();
            }
            if self.grid.background == self.palette.background {
                self.tint_pending = None;
            }
            self.take_due_dark();
            if self.grid.background != old_background || self.grid.has_selection() != old_selection
            {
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
    pub(in crate::app) fn refill_shown(&mut self) {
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
    pub(in crate::app) fn ask_frame(&mut self) {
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
    pub(in crate::app) fn show(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let switched = index != self.selected;
        let (was_under, departing) = if switched {
            let was_under = self.has_output_under_toolbar();
            let departing = was_under
                .then(|| self.capture_departing_top_band())
                .flatten();
            self.tint_pending = None;
            self.leave_focused();
            self.selected = index;
            self.swap_focused();
            (was_under, departing)
        } else {
            (false, None)
        };
        self.tabs[index].attention = false;
        self.remember_tab();
        if switched {
            self.finish_tab_band_transition(was_under, departing);
        } else {
            self.sync_scrolled_past_top();
        }
        self.retitle();
        self.reveal();
    }

    /// Gives the keys to `terminal`'s pane of the tab shown.
    pub(in crate::app) fn focus_pane(&mut self, terminal: TerminalId) {
        let Some(tab) = self.tabs.get(self.selected) else {
            return;
        };
        if tab.focused == terminal || !tab.panes.contains_key(&terminal) {
            return;
        }
        self.leave_focused();
        self.tabs[self.selected].focused = terminal;
        self.swap_focused();
        self.unzoom();
        self.retitle();
        self.reveal();
    }

    /// Gives the keys to the pane next to the focused one towards `direction`; false
    /// when there is none.
    pub(in crate::app) fn focus_towards(&mut self, direction: Direction) -> bool {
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
    pub(super) fn reveal(&mut self) {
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
    pub(in crate::app) fn step_tab(&mut self, steps: isize) {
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
    pub(in crate::app) fn new_tab(&mut self) {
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
    pub(in crate::app) fn split(&mut self, vertical: bool) {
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
    pub(in crate::app) fn filled(&self, mut command: Command) -> Command {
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
    pub(in crate::app) fn open_pane(&mut self, vertical: bool, command: Command) {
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
    pub(in crate::app) fn open_tab(&mut self, command: Command) {
        if let Some(session) = self.shown_session() {
            self.open_tab_in(session, command);
        }
    }

    /// Opens a tab in `session`: after the shown one if it is the session's, else last.
    pub(in crate::app) fn open_tab_in(&mut self, session: SessionId, command: Command) {
        self.ask_tab(session, command, None);
    }

    /// Opens a tab in `session`, to take the layout of `arrival` if there is one.
    pub(in crate::app) fn ask_tab(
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
}
