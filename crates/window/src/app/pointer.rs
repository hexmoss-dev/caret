//! The pointer over the terminals: selecting, reporting the mouse to programs that ask,
//! scrolling, pasting the primary selection, and holding dividers and scroll bars.

use caret_protocol::encode::{self, MouseAction, MouseButton};
use caret_protocol::{
    Bytes, Mode, Point, Question, Request, Scroll, Select, SelectionKind, TerminalId,
};
use meridian_toolkit::{Cursor, PointerButton, PointerEvent, ScrollDelta};

use super::gliding::Motion;
use super::scroll_bars::HeldBar;
use super::{App, Asked};
use crate::panes::{Divider, Placed};

/// Lines a notch of the wheel scrolls.
const NOTCH: f64 = 3.0;

#[derive(Default)]
pub struct Pointer {
    /// It is over the terminals.
    pub(super) here: bool,
    /// The cell under the pointer, as the terminal was told.
    cell: Option<Point>,
    /// Logical pixels from the terminals' corner.
    pub(super) position: (f64, f64),
    /// Selecting with the left button held.
    selecting: bool,
    /// The dividers between panes held by the left button, which follow the pointer.
    dividing: Vec<Divider>,
    /// The pane whose scroll bar the pointer is over, and the one whose bar stays a moment
    /// after its history scrolled or the pointer left it, until the timer goes.
    pub(super) bar_hovered: Option<TerminalId>,
    pub(super) bar_lingers: Option<TerminalId>,
    pub(super) bar_linger: Option<meridian_loop::Source>,
    /// The scroll bar held by the left button, whose thumb follows the pointer.
    pub(super) held_bar: Option<HeldBar>,
    /// The pane held by the left button, to move where it is let go of.
    pub(super) moving: Option<TerminalId>,
    /// The button a program was told is held, to tell it of motion and release.
    reported: Option<MouseButton>,
    /// Part of a line scrolled but not yet sent.
    scrolled: f64,
    /// Part of a notch of the wheel turned with Ctrl held, not yet zoomed by.
    zoomed: f64,
}

impl App {
    /// The cell under a point in logical pixels, and whether the point is in its right
    /// half.
    fn cell_at(&self, position: (f64, f64)) -> Option<(Point, bool)> {
        self.cell_in(self.terminal()?, position)
    }

    /// The same in the pane of `terminal`, which need not be the focused one.
    fn cell_in(&self, terminal: TerminalId, (x, y): (f64, f64)) -> Option<(Point, bool)> {
        let grid = self.grid_of(terminal)?;
        let (columns, lines) = (grid.columns, grid.lines);
        if columns == 0 || lines == 0 {
            return None;
        }
        let scale = self.factor();
        let cell = self.fonts.cell();
        let (origin_x, origin_y) = self
            .placed()
            .rect(terminal)
            .or_else(|| self.area())
            .map_or((0, 0), |rect| (rect.x, rect.y));
        let x = (x * scale - f64::from(origin_x)) / f64::from(cell.width);
        let y =
            (y * scale - f64::from(origin_y - self.glide_shift(terminal))) / f64::from(cell.height);
        let column = (x.floor().max(0.0) as usize).min(columns - 1);
        let line = (y.floor().max(0.0) as usize).min(lines - 1);
        let point = Point {
            line: u16::try_from(line).ok()?,
            column: u16::try_from(column).ok()?,
        };
        Some((point, x - x.floor() >= 0.5))
    }

    /// Where the pointer is, in device pixels from the terminals' corner.
    pub(super) fn device_point(&self) -> (f64, f64) {
        let (x, y) = self.pointer.position;
        (x * self.factor(), y * self.factor())
    }

    /// How far from where dividers meet a press still takes hold of them all, in device
    /// pixels.
    fn junction_reach(&self) -> f64 {
        f64::from(self.gap()) / 2.0
    }

    /// Moves the dividers held to where the pointer is, resizing the panes around them.
    fn divide(&mut self) {
        let point = self.device_point();
        let gap = self.gap();
        let Some(tab) = self.tabs.get_mut(self.selected) else {
            return;
        };
        let mut moved = false;
        for divider in &self.pointer.dividing {
            moved |= tab
                .root
                .divide(divider.before, divider.share_under(point, gap));
        }
        if moved {
            self.resize_panes(self.selected);
            self.dirty = true;
            self.draw();
        }
    }

    /// Lets go of the dividers held, telling the server where they are now.
    fn let_go_of_dividers(&mut self) {
        for divider in std::mem::take(&mut self.pointer.dividing) {
            let share = self
                .tabs
                .get(self.selected)
                .and_then(|tab| tab.root.share(divider.before));
            if let Some(share) = share {
                self.server.send(&Request::Divide {
                    terminal: divider.before,
                    share,
                });
            }
        }
    }

    /// The dividers a press where the pointer is would take hold of.
    pub(super) fn dividers_under_pointer(&self) -> Vec<Divider> {
        self.dividers_under_pointer_in(&self.placed())
    }

    fn dividers_under_pointer_in(&self, placed: &Placed) -> Vec<Divider> {
        let point = self.device_point();
        if self.area().is_none_or(|area| point.1 < f64::from(area.y)) {
            return Vec::new();
        }
        placed.dividers_at(point, self.junction_reach())
    }

    /// Where the pointer is, in logical pixels from the window's corner.
    pub(super) fn pointer_at(&self) -> (f32, f32) {
        let (x, y) = self.pointer.position;
        (self.placed.0 + x as f32, self.placed.1 + y as f32)
    }

    pub(super) fn pointer_cell(&self) -> Option<Point> {
        self.cell_at(self.pointer.position).map(|(point, _)| point)
    }

    /// The cursor's shape where the pointer is.
    pub(super) fn set_cursor(&mut self) {
        let placed = self.placed();
        self.set_cursor_in(&placed);
    }

    fn set_cursor_in(&mut self, placed: &Placed) {
        let dividers = if self.pointer.dividing.is_empty() {
            self.dividers_under_pointer_in(placed)
        } else {
            self.pointer.dividing.clone()
        };
        let upright = dividers.iter().any(|divider| divider.vertical);
        let level = dividers.iter().any(|divider| !divider.vertical);
        let shape = if self.pointer.moving.is_some() {
            Cursor::Grabbing
        } else if self.pointer.held_bar.is_some() || self.over_thumb_in(placed) {
            Cursor::Default
        } else if upright && level {
            Cursor::AllScroll
        } else if upright {
            Cursor::ColumnResize
        } else if level {
            Cursor::RowResize
        } else if self.over_bar_in(placed) {
            Cursor::Default
        } else if self.modifiers.ctrl && self.chrome.link.is_some() {
            Cursor::Pointer
        } else if self.grid.mode.intersects(Mode::MOUSE_MODE) {
            Cursor::Default
        } else {
            Cursor::Text
        };
        if self.cursor.get() != shape {
            self.cursor.set(shape);
        }
    }

    /// Tells the terminal which cell the pointer is over, for it to mark the address
    /// there.
    fn hover_cell_in(&mut self, placed: &Placed) {
        let over_focused = placed.pane_at(self.device_point()) == self.terminal();
        let cell = if self.pointer.here && over_focused {
            self.cell_at(self.pointer.position).map(|(point, _)| point)
        } else {
            None
        };
        if cell != self.pointer.cell
            && let Some(terminal) = self.terminal()
        {
            self.pointer.cell = cell;
            self.server.send(&Request::Hover {
                terminal,
                point: cell,
            });
        }
        self.show_link_in(placed);
    }

    /// Tells `terminal` the pointer is over none of its cells.
    pub(super) fn unhover(&mut self, terminal: TerminalId) {
        if self.pointer.cell.take().is_some() {
            self.server.send(&Request::Hover {
                terminal,
                point: None,
            });
        }
    }

    /// Shows the address of the link under the pointer, as the last frame found it, and
    /// the cursor that opens it. With Ctrl held any address shows; without, a program's
    /// link still does, since its text may say otherwise.
    pub(super) fn show_link(&mut self) {
        let placed = self.placed();
        self.show_link_in(&placed);
    }

    fn show_link_in(&mut self, placed: &Placed) {
        let link = self
            .grid
            .hovered
            .as_ref()
            .filter(|link| self.pointer.cell.is_some() && (self.modifiers.ctrl || link.marked))
            .map(|link| link.uri.clone());
        if link != self.chrome.link {
            self.chrome.link = link;
            self.changed();
        }
        self.set_cursor_in(placed);
    }

    /// Takes what the pointer does over the terminals.
    pub(super) fn pointer_event(&mut self, event: PointerEvent) -> bool {
        match event {
            PointerEvent::Enter { x, y, modifiers } | PointerEvent::Motion { x, y, modifiers } => {
                let entered = !self.pointer.here;
                self.pointer.here = true;
                self.held_with(modifiers);
                if entered {
                    self.pointer.position = (f64::from(x), f64::from(y));
                    let placed = self.placed();
                    self.follow_bar_under_pointer_in(&placed);
                    self.hover_cell_in(&placed);
                } else {
                    self.pointer_moved((f64::from(x), f64::from(y)));
                }
            }
            PointerEvent::Leave => {
                self.pointer.here = false;
                self.leave();
            }
            PointerEvent::Down {
                x,
                y,
                button,
                clicks,
                modifiers,
            } => {
                self.held_with(modifiers);
                self.pointer.position = (f64::from(x), f64::from(y));
                self.settle_glides();
                self.pressed(button, clicks);
            }
            PointerEvent::Up {
                x,
                y,
                button,
                modifiers,
            } => {
                self.held_with(modifiers);
                self.pointer.position = (f64::from(x), f64::from(y));
                self.let_go(button);
            }
            _ => return false,
        }
        true
    }

    /// Lets go of what the button held: a pane, a divider, a scroll bar, or the terminal's
    /// selection.
    pub(super) fn let_go(&mut self, button: PointerButton) {
        if self.let_go_of_bar() {
            return;
        }
        if self.pointer.moving.is_some() {
            self.drop_pane();
            self.set_cursor();
        } else if !self.pointer.dividing.is_empty() {
            self.let_go_of_dividers();
            self.set_cursor();
        } else {
            self.released(button);
        }
    }

    /// Whether the program gets the mouse: it asked, and Shift is not held to select
    /// anyway.
    fn reporting(&self) -> bool {
        self.grid.mode.intersects(Mode::MOUSE_MODE) && !self.modifiers.shift
    }

    fn report(&mut self, button: MouseButton, action: MouseAction) {
        if let Some(terminal) = self.terminal() {
            self.report_to(terminal, button, action);
        }
    }

    fn report_to(&mut self, terminal: TerminalId, button: MouseButton, action: MouseAction) {
        let (Some(grid), Some((point, _))) = (
            self.grid_of(terminal),
            self.cell_in(terminal, self.pointer.position),
        ) else {
            return;
        };
        let bytes = encode::mouse(
            button,
            action,
            self.modifiers,
            usize::from(point.column),
            usize::from(point.line),
            grid.mode,
        );
        if let Some(bytes) = bytes {
            self.server.send(&Request::Input {
                terminal,
                bytes: Bytes(bytes),
                bottom: false,
            });
        }
    }

    pub(super) fn select(&mut self, select: Select) {
        if let Some(terminal) = self.terminal() {
            self.server.send(&Request::Select { terminal, select });
        }
    }

    /// Takes hold of the thumb, the divider or the bar under the pointer, in that order: the
    /// bar reaches into the gap, where only the thumb goes before the divider.
    fn took_hold_of_edge(&mut self) -> bool {
        let moves_pane = self.control || self.modifiers.alt;
        if !moves_pane && self.over_thumb() {
            self.hold_bar();
            return true;
        }
        let dividers = self.dividers_under_pointer();
        if !dividers.is_empty() {
            self.pointer.dividing = dividers;
            return true;
        }
        if !moves_pane && self.over_bar() {
            self.hold_bar();
            return true;
        }
        false
    }

    pub(super) fn pressed(&mut self, button: PointerButton, clicks: u8) {
        // A click in the terminal gives it the keys back from the find bar.
        self.ui.focus("terminal");
        if button == PointerButton::Primary && self.took_hold_of_edge() {
            return;
        }
        let placed = self.placed();
        let at = self.device_point();
        if button == PointerButton::Primary
            && (self.control || self.modifiers.alt)
            && let Some(pane) = placed.pane_at(at)
        {
            self.focus_pane(pane);
            self.pointer.moving = Some(pane);
            self.set_cursor();
            return;
        }
        // A click in another pane gives it the keys, and goes on there.
        if let Some(pane) = placed
            .pane_at(at)
            .filter(|&pane| Some(pane) != self.terminal())
        {
            self.focus_pane(pane);
        }
        let button = match button {
            PointerButton::Primary => MouseButton::Left,
            PointerButton::Middle => MouseButton::Middle,
            PointerButton::Secondary => MouseButton::Right,
            _ => return,
        };
        if self.reporting() {
            self.pointer.reported = Some(button);
            self.report(button, MouseAction::Press);
            return;
        }
        match button {
            MouseButton::Left if self.modifiers.ctrl => {
                if let (Some(terminal), Some((point, _))) =
                    (self.terminal(), self.cell_at(self.pointer.position))
                {
                    let id = self.server.ask(Question::LinkAt { terminal, point });
                    self.asked.insert(id, Asked::Link);
                }
            }
            MouseButton::Left => {
                let Some((point, right)) = self.cell_at(self.pointer.position) else {
                    return;
                };
                self.pointer.selecting = true;
                if self.modifiers.shift {
                    self.select(Select::Extend { point, right });
                    return;
                }
                let kind = match clicks {
                    2 => SelectionKind::Word,
                    3 => SelectionKind::Line,
                    _ => SelectionKind::Simple,
                };
                self.select(Select::Start { kind, point, right });
            }
            MouseButton::Middle => self.paste(true),
            MouseButton::Right => self.open_terminal_menu(),
            _ => {}
        }
    }

    fn released(&mut self, button: PointerButton) {
        if let Some(reported) = self.pointer.reported.take() {
            self.report(reported, MouseAction::Release);
            return;
        }
        if button == PointerButton::Primary && std::mem::take(&mut self.pointer.selecting) {
            let Some(terminal) = self.terminal() else {
                return;
            };
            let id = self.server.ask(Question::SelectionText { terminal });
            self.asked.insert(id, Asked::Copy { primary: true });
        }
    }

    fn moved(&mut self, position: (f64, f64)) {
        self.pointer.position = position;
        if let Some(button) = self.pointer.reported {
            if self
                .grid
                .mode
                .intersects(Mode::MOUSE_DRAG | Mode::MOUSE_MOTION)
            {
                self.report(button, MouseAction::Motion);
            }
            return;
        }
        if self.pointer.selecting {
            if let Some((point, right)) = self.cell_at(position) {
                self.select(Select::Extend { point, right });
            }
        } else if self.grid.mode.contains(Mode::MOUSE_MOTION) && self.reporting() {
            self.report(MouseButton::None, MouseAction::Motion);
        }
    }

    /// The pointer or the finger has left: nothing is under it any more.
    pub(super) fn leave(&mut self) {
        if let Some(terminal) = self.terminal() {
            self.unhover(terminal);
        }
        self.hover_bar(None);
        self.show_link();
        self.draw();
    }

    pub(super) fn pointer_moved(&mut self, position: (f64, f64)) {
        self.pointer.position = position;
        if self.pointer.held_bar.is_some() {
            self.drag_bar();
        } else if self.pointer.moving.is_some() {
            self.dirty = true;
            self.draw();
        } else if !self.pointer.dividing.is_empty() {
            self.divide();
        } else if self.dragging() {
            self.moved(position);
        } else {
            let placed = self.placed();
            self.follow_bar_under_pointer_in(&placed);
            self.hover_cell_in(&placed);
            self.moved(position);
        }
    }

    /// The terminal keeps a drag that began in it, wherever the pointer goes.
    fn dragging(&self) -> bool {
        self.pointer.selecting
            || self.pointer.reported.is_some()
            || self.pointer.held_bar.is_some()
            || !self.pointer.dividing.is_empty()
    }

    /// The pane the wheel turns in. A drag keeps it in the pane the drag began in, and
    /// between panes there is only the focused one to mean.
    fn wheel_pane(&self) -> Option<TerminalId> {
        let focused = self.terminal();
        if !self.config.scroll_under_pointer || self.dragging() {
            return focused;
        }
        self.placed().pane_at(self.device_point()).or(focused)
    }

    /// Takes the wheel or a touchpad turned over the terminals: Ctrl and the wheel zoom,
    /// and the rest scroll.
    pub(super) fn scroll_event(&mut self, delta: &ScrollDelta) -> bool {
        self.pointer.position = (f64::from(delta.x), f64::from(delta.y));
        self.held_with(delta.keys);
        let dy = f64::from(delta.dy);
        if delta.notches && self.modifiers.ctrl {
            // Only a wheel zooms: a touchpad's scrolling would zoom by the pixel.
            self.pointer.zoomed += dy;
            let notches = self.pointer.zoomed.trunc();
            self.pointer.zoomed -= notches;
            if notches != 0.0 {
                self.zoom(Some(-(notches as i32)));
            }
            return true;
        }
        let (lines, motion) = if delta.notches {
            (dy * NOTCH, Motion::Wheel)
        } else {
            let height = f64::from(self.fonts.cell().height) / self.factor();
            (dy / height, Motion::Touch)
        };
        self.scrolled(lines * self.config.scroll_speed, motion);
        true
    }

    /// A touchpad's fingers left it: a view left between two rows settles.
    pub(super) fn scroll_ended(&mut self) {
        self.settle_glides();
    }

    /// Scrolls by `lines`, up for negative ones, as the program or the view takes it.
    pub(super) fn scrolled(&mut self, lines: f64, motion: Motion) {
        if self.glides()
            && let Some(terminal) = self.wheel_pane()
            && let Some(mode) = self.grid_of(terminal).map(|grid| grid.mode)
            && (self.modifiers.shift
                || !(mode.intersects(Mode::MOUSE_MODE)
                    || mode.contains(Mode::ALT_SCREEN | Mode::ALTERNATE_SCROLL)))
        {
            self.linger_bar(terminal);
            self.glide(terminal, lines, motion);
            return;
        }
        let total = self.pointer.scrolled + lines;
        let whole = total.trunc();
        self.pointer.scrolled = total - whole;
        let whole = whole as i32;
        let Some(terminal) = self.wheel_pane() else {
            return;
        };
        if whole == 0 {
            return;
        }
        let Some(mode) = self.grid_of(terminal).map(|grid| grid.mode) else {
            return;
        };
        if mode.intersects(Mode::MOUSE_MODE) && !self.modifiers.shift {
            let button = if whole < 0 {
                MouseButton::WheelUp
            } else {
                MouseButton::WheelDown
            };
            for _ in 0..whole.unsigned_abs() {
                self.report_to(terminal, button, MouseAction::Press);
            }
        } else if mode.contains(Mode::ALT_SCREEN | Mode::ALTERNATE_SCROLL) && !self.modifiers.shift
        {
            // Programs on the alternate screen have no history to scroll: they get arrows.
            let key = if whole < 0 {
                encode::Key::Up
            } else {
                encode::Key::Down
            };
            if let Some(bytes) = encode::key(key, encode::Modifiers::default(), mode) {
                self.server.send(&Request::Input {
                    terminal,
                    bytes: Bytes(bytes.repeat(whole.unsigned_abs() as usize)),
                    bottom: false,
                });
            }
        } else {
            self.linger_bar(terminal);
            self.server.send(&Request::Scroll {
                terminal,
                scroll: Scroll::Lines { lines: -whole },
            });
        }
    }
}
