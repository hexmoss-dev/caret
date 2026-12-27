//! The panes' scroll bars, in the padding to their right so that they cover no text: which
//! show, and scrolling with the pointer on one.

use std::time::Duration;

use caret_protocol::{Mode, Request, Scroll, TerminalId};

use super::App;
use crate::config::ScrollBars;
use crate::panes::{Placed, Rect};
use crate::renderer::{ALL_CORNERS, Quad};
use crate::scroll_bar::ScrollBar;

/// The thumb's width, under the pointer and elsewhere, and what it leaves clear of the
/// line between panes, in logical pixels.
const WIDTH: u32 = 4;
const WIDE: u32 = 8;
const CLEARANCE: u32 = 1;
/// The shortest and the longest a thumb gets, in logical pixels.
const SHORTEST: u32 = 32;
const LONGEST: u32 = 64;
/// How far into a pane a press still takes hold of its bar, in logical pixels: the padding
/// alone is too narrow to hit.
const REACH: u32 = 6;
/// How long a bar `scroll-bars` at `"hover"` shows stays once its history stops scrolling
/// and the pointer leaves it.
const LINGERS: Duration = Duration::from_secs(1);

/// A scroll bar the left button holds.
#[derive(Debug, Clone, Copy)]
pub(super) struct HeldBar {
    terminal: TerminalId,
    /// How far under the thumb's top it was taken, in device pixels.
    grab: f64,
    /// The line last asked for.
    line: Option<u32>,
}

impl App {
    /// Whether the pane of `terminal` shows its bar now.
    fn shows_bar(&self, terminal: TerminalId) -> bool {
        match self.config.scroll_bars {
            ScrollBars::Hidden => false,
            ScrollBars::Visible => true,
            ScrollBars::Hover => {
                self.pointer.bar_hovered == Some(terminal)
                    || self.pointer.bar_lingers == Some(terminal)
                    || self.holds_bar_of(terminal)
            }
        }
    }

    fn holds_bar_of(&self, terminal: TerminalId) -> bool {
        self.pointer
            .held_bar
            .is_some_and(|held| held.terminal == terminal)
    }

    /// The bar of the pane of `terminal` at `rect`, if it has history to scroll.
    fn bar_of(&self, terminal: TerminalId, rect: Rect) -> Option<ScrollBar> {
        let grid = self.grid_of(terminal)?;
        if grid.mode.contains(Mode::ALT_SCREEN) {
            return None;
        }
        let wide = self.pointer.bar_hovered == Some(terminal) || self.holds_bar_of(terminal);
        let track = ScrollBar::track(
            rect,
            self.gap(),
            self.pane_line_thickness(),
            self.device(if wide { WIDE } else { WIDTH }) as i32,
            self.device(CLEARANCE) as i32,
        );
        let height = f64::from(self.fonts.cell().height);
        let up = f64::from(grid.offset) - f64::from(self.glide_shift(terminal)) / height;
        ScrollBar::new(
            track,
            (self.device(SHORTEST) as i32, self.device(LONGEST) as i32),
            grid.history,
            grid.lines,
            up,
        )
    }

    /// The thumbs of the panes shown, drawn over them.
    pub(super) fn bar_quads(&self, placed: &crate::panes::Placed) -> Vec<Quad> {
        placed
            .panes
            .iter()
            .filter(|&&(terminal, _)| self.shows_bar(terminal))
            .filter_map(|&(terminal, rect)| {
                let bar = self.bar_of(terminal, rect)?;
                let held = self.holds_bar_of(terminal);
                let color = match (self.chrome.dark, held) {
                    (true, false) => 0xffff_ff66,
                    (true, true) => 0xffff_ffb3,
                    (false, false) => 0x0000_0066,
                    (false, true) => 0x0000_00b3,
                };
                Some(Quad {
                    x: bar.track.x as f32,
                    y: bar.top as f32,
                    width: bar.track.width as f32,
                    height: bar.height as f32,
                    color,
                    radius: bar.track.width as f32 / 2.0,
                    corners: ALL_CORNERS,
                    ..Quad::default()
                })
            })
            .collect()
    }

    /// The pane whose bar runs where the pointer is: along the pane's own edge, and the
    /// padding beyond.
    fn strip_by_pointer_in(&self, placed: &Placed) -> Option<(TerminalId, Rect)> {
        let (x, y) = self.device_point();
        let reach = f64::from(self.device(REACH));
        let padding = f64::from(self.device(super::PADDING));
        placed.panes.iter().copied().find(|&(_, rect)| {
            let edge = f64::from(rect.x + rect.width);
            (edge - reach..edge + padding).contains(&x)
                && (f64::from(rect.y)..f64::from(rect.y + rect.height)).contains(&y)
        })
    }

    /// Follows the pointer to the bar it has come to, which `scroll-bars` at `"hover"`
    /// shows and every setting widens.
    pub(super) fn follow_bar_under_pointer(&mut self) {
        let placed = self.placed();
        self.follow_bar_under_pointer_in(&placed);
    }

    pub(super) fn follow_bar_under_pointer_in(&mut self, placed: &Placed) {
        let over = if self.pointer.here {
            self.strip_by_pointer_in(placed)
                .map(|(terminal, _)| terminal)
        } else {
            None
        };
        self.hover_bar(over);
    }

    /// The pointer is over the bar of `pane`; the bar it leaves stays a moment.
    pub(super) fn hover_bar(&mut self, pane: Option<TerminalId>) {
        if self.pointer.bar_hovered != pane {
            if let Some(left) = self.pointer.bar_hovered {
                self.linger_bar(left);
            }
            self.pointer.bar_hovered = pane;
            self.dirty = true;
            self.draw();
        }
    }

    /// Shows the bar of `terminal`, whose history scrolled, for a moment.
    pub(super) fn linger_bar(&mut self, terminal: TerminalId) {
        if self.config.scroll_bars != ScrollBars::Hover {
            return;
        }
        if self.pointer.bar_lingers != Some(terminal) {
            self.dirty = true;
        }
        self.pointer.bar_lingers = Some(terminal);
        self.pointer.bar_linger = Some(self.later(LINGERS, |app| {
            app.pointer.bar_lingers = None;
            app.pointer.bar_linger = None;
            app.dirty = true;
            app.draw();
        }));
    }

    /// The bar shown where a press at the pointer takes hold of it.
    fn bar_by_pointer_in(&self, placed: &Placed) -> Option<(TerminalId, ScrollBar)> {
        let (terminal, rect) = self
            .strip_by_pointer_in(placed)
            .filter(|&(terminal, _)| self.shows_bar(terminal))?;
        Some((terminal, self.bar_of(terminal, rect)?))
    }

    fn bar_by_pointer(&self) -> Option<(TerminalId, ScrollBar)> {
        self.bar_by_pointer_in(&self.placed())
    }

    /// Whether a thumb is under the pointer.
    pub(super) fn over_thumb(&self) -> bool {
        self.over_thumb_in(&self.placed())
    }

    /// Whether a thumb is under the pointer.
    pub(super) fn over_thumb_in(&self, placed: &Placed) -> bool {
        let (_, y) = self.device_point();
        self.bar_by_pointer_in(placed)
            .is_some_and(|(_, bar)| bar.thumb_contains(y))
    }

    /// Whether a press where the pointer is would take hold of a bar.
    pub(super) fn over_bar_in(&self, placed: &Placed) -> bool {
        self.bar_by_pointer_in(placed).is_some()
    }

    /// Whether a press where the pointer is would take hold of a bar.
    pub(super) fn over_bar(&self) -> bool {
        self.bar_by_pointer().is_some()
    }

    /// Takes hold of the bar under the pointer, its thumb going there if it is elsewhere.
    pub(super) fn hold_bar(&mut self) {
        let Some((terminal, bar)) = self.bar_by_pointer() else {
            return;
        };
        let (_, y) = self.device_point();
        // A thumb's place is a pixel, which may stand for many lines: taken where it is, the
        // view stays on the line it has until the pointer moves.
        let (grab, line) = if bar.thumb_contains(y) {
            let history = self.grid_of(terminal).map_or(0, |grid| grid.history);
            (
                y - f64::from(bar.top),
                Some(bar.line_at(f64::from(bar.top), history)),
            )
        } else {
            (f64::from(bar.height) / 2.0, None)
        };
        self.pointer.held_bar = Some(HeldBar {
            terminal,
            grab,
            line,
        });
        self.set_cursor();
        self.drag_bar();
        self.dirty = true;
        self.draw();
    }

    /// Scrolls the pane whose bar is held to where the pointer has taken the thumb.
    pub(super) fn drag_bar(&mut self) {
        let Some(held) = self.pointer.held_bar else {
            return;
        };
        let Some(rect) = self.placed().rect(held.terminal) else {
            return;
        };
        let Some(bar) = self.bar_of(held.terminal, rect) else {
            return;
        };
        let Some(history) = self.grid_of(held.terminal).map(|grid| grid.history) else {
            return;
        };
        let (_, y) = self.device_point();
        let line = bar.line_at(y - held.grab, history);
        if held.line == Some(line) {
            return;
        }
        self.pointer.held_bar = Some(HeldBar {
            line: Some(line),
            ..held
        });
        self.stop_glide(held.terminal);
        self.server.send(&Request::Scroll {
            terminal: held.terminal,
            scroll: Scroll::To { line },
        });
    }

    /// Lets go of the bar held, saying whether there was one.
    pub(super) fn let_go_of_bar(&mut self) -> bool {
        let Some(held) = self.pointer.held_bar.take() else {
            return false;
        };
        self.linger_bar(held.terminal);
        self.follow_bar_under_pointer();
        self.set_cursor();
        self.dirty = true;
        self.draw();
        true
    }
}
