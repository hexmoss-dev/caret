//! Status bar, pane composition, and incremental terminal drawing for the text client.

use std::fmt::Write as _;
use std::io::{self, Write};

use caret_protocol::{GlyphText, Rgb};

use super::canvas::{self, Canvas, Pen};
use super::status;
use super::{Client, TextCursor};
use crate::app::sessions::session_color;
use crate::panes::{self, Rect};
use crate::tr;

/// The most of a tab's or session's name the bar shows, in characters.
const TAB_TITLE: usize = 20;
const BAR_PEN: Pen = Pen {
    fg: None,
    bg: None,
    style: canvas::REVERSE,
};
const KEY_PEN: Pen = Pen {
    fg: None,
    bg: None,
    style: canvas::REVERSE | caret_protocol::BOLD,
};

/// A key and what it does, as the bar shows them.
fn bar_hint(keys: &str, action: &str) -> [status::Span; 2] {
    [
        (format!(" {keys} "), KEY_PEN),
        (format!("{action} "), BAR_PEN),
    ]
}

impl Client {
    /// Each tab's part of the bar.
    fn tab_labels(&self) -> Vec<String> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                let title = tab.name.as_deref().unwrap_or(&tab.title);
                let title = status::shortened(title, TAB_TITLE);
                if tab.protected {
                    format!(" {} * {title} ", index + 1)
                } else {
                    format!(" {} {title} ", index + 1)
                }
            })
            .collect()
    }

    /// The session's part of the bar.
    fn session_label(&self) -> String {
        let number = tr!("session-number", number = self.session.0);
        match &self.session_name {
            Some(name) => format!(" {number} · {} ", status::shortened(name, TAB_TITLE)),
            None => format!(" {number} "),
        }
    }

    /// The tab whose label is at `column` of the bar.
    pub(super) fn tab_at(&self, column: u16) -> Option<usize> {
        let mut end = self.session_label().chars().count();
        if usize::from(column) < end {
            return None;
        }
        self.tab_labels().iter().position(|label| {
            end += label.chars().count();
            usize::from(column) < end
        })
    }

    /// What marks the session and the focused pane.
    fn session_rgb(&self) -> Rgb {
        let color = if self.config.session_colors {
            session_color(self.session, self.session_color)
        } else {
            crate::app::sessions::ACCENT
        };
        let [r, g, b, _] = color.to_be_bytes();
        Rgb { r, g, b }
    }

    /// Control mode's bar: its keys go on to lines above the last rather than being cut,
    /// over the panes and without resizing them.
    fn control_bar(&self) -> Vec<Vec<status::Span>> {
        let badge = self.badge_pen();
        let hint = bar_hint;
        status::wrapped(
            vec![(format!(" {} ", tr!("bar-control-badge")), badge)],
            vec![
                hint(&tr!("bar-key-arrows"), &tr!("bar-hint-focus")),
                hint(&tr!("bar-key-shift"), &tr!("bar-hint-swap")),
                hint(&tr!("bar-key-ctrl"), &tr!("bar-hint-resize")),
                hint("n p", &tr!("bar-hint-tab")),
                hint("v s", &tr!("bar-hint-split")),
                hint("x", &tr!("bar-hint-close")),
                hint("P", &tr!("bar-hint-protect")),
                hint("z", &tr!("bar-hint-zoom")),
                hint("t", &tr!("bar-hint-to-tab")),
                hint("d", &tr!("bar-hint-detach")),
                hint("Esc", &tr!("bar-hint-leave")),
            ],
            usize::from(self.size.0),
        )
    }

    fn badge_pen(&self) -> Pen {
        Pen {
            fg: Some(Rgb {
                r: 0xff,
                g: 0xff,
                b: 0xff,
            }),
            bg: Some(self.session_rgb()),
            style: caret_protocol::BOLD,
        }
    }

    /// The first screen line the bar takes.
    fn bar_top(&self) -> i32 {
        let lines = i32::from(self.size.1);
        if self.control {
            lines - i32::try_from(self.control_bar().len()).unwrap_or(lines)
        } else {
            lines - 1
        }
    }

    fn compose_bar(&self, canvas: &mut Canvas) {
        let columns = usize::from(self.size.0);
        if self.control {
            for (y, row) in (self.bar_top()..).zip(&self.control_bar()) {
                status::fill(canvas, y, BAR_PEN);
                status::put(canvas, 0, y, row);
            }
            return;
        }
        let (bar, key, badge, hint) = (BAR_PEN, KEY_PEN, self.badge_pen(), bar_hint);
        let y = self.bar_top();
        status::fill(canvas, y, bar);
        let mut left = vec![(self.session_label(), badge)];
        for (index, label) in self.tab_labels().into_iter().enumerate() {
            let selected = Pen {
                style: caret_protocol::BOLD,
                ..Pen::default()
            };
            left.push((
                label,
                if index == self.selected {
                    selected
                } else {
                    bar
                },
            ));
        }
        status::put(canvas, 0, y, &left);
        let control = if self.enhanced {
            "Ctrl+Shift+Space"
        } else {
            "Ctrl+]"
        };
        let mut right = Vec::new();
        if self.zoomed {
            right.push((format!(" {} ", tr!("bar-zoomed-badge")), key));
        }
        right.extend(hint(control, &tr!("bar-hint-control")));
        let room = right
            .iter()
            .map(|(text, _): &status::Span| text.chars().count());
        let x = columns.saturating_sub(room.sum());
        status::put(canvas, i32::try_from(x).unwrap_or(0), y, &right);
    }

    /// Puts the panes of the tab shown, the lines between them and the line of tabs on
    /// the canvas of the next frame.
    fn compose(&mut self, placed: &panes::Placed) {
        let (columns, lines, ..) = self.size;
        let mut next = std::mem::take(&mut self.next);
        next.reset(usize::from(columns), usize::from(lines));
        for &(terminal, rect) in &placed.panes {
            let Some(screen) = self.screens.get(&terminal) else {
                let reason = self.failures.get(&terminal).map_or("", String::as_str);
                for (column, c) in (0..rect.width).zip(reason.chars()) {
                    let text = Some(GlyphText::Char(c));
                    next.put(rect.x + column, rect.y, text, Pen::default(), false);
                }
                continue;
            };
            for line in 0..rect.height {
                let row = screen
                    .rows
                    .get(usize::try_from(line).unwrap_or(usize::MAX))
                    .map_or(&[][..], Vec::as_slice);
                next.put_row((rect.x, rect.y + line), row, rect.width, screen.background);
            }
        }
        let dim = Pen {
            style: canvas::DIM,
            ..Pen::default()
        };
        let mut stretch = |vertical: bool, gap: Rect, pen: Pen| {
            let c = if vertical { '│' } else { '─' };
            for line in 0..gap.height {
                for column in 0..gap.width {
                    let text = Some(GlyphText::Char(c));
                    next.put(gap.x + column, gap.y + line, text, pen, false);
                }
            }
        };
        for divider in &placed.dividers {
            stretch(divider.vertical, divider.gap, dim);
        }
        if let Some(rect) = self.tab().and_then(|tab| placed.rect(tab.focused)) {
            let strong = Pen {
                fg: self.config.active_pane_color.then(|| self.session_rgb()),
                style: caret_protocol::BOLD,
                ..Pen::default()
            };
            // In its own gap, as a line drawn across another would cut it.
            for edge in placed.edges(rect) {
                stretch(edge.vertical, edge.reaching(1, edge.gap), strong);
            }
        }
        self.compose_bar(&mut next);
        self.next = next;
    }

    /// Where the focused pane has its cursor, if it shows one.
    fn cursor(&self, placed: &panes::Placed) -> Option<TextCursor> {
        let tab = self.tab()?;
        let rect = placed.rect(tab.focused)?;
        let screen = self.screens.get(&tab.focused)?;
        let cursor = screen.cursor?;
        // Control mode's bar can cover the line the cursor is on.
        if rect.y + i32::from(cursor.line) >= self.bar_top() {
            return None;
        }
        Some(TextCursor {
            line: rect.y + i32::from(cursor.line) + 1,
            column: rect.x + i32::from(cursor.column) + 1,
            shape: screen.cursor_shape,
            blinks: screen.cursor_blinks,
        })
    }

    /// Writes what changed on the screen since the last time.
    pub(super) fn draw(&mut self) {
        let placed = self.placed();
        self.compose(&placed);
        let cursor = self.cursor(&placed);
        let mut out = String::new();
        if self.shown.size() != self.next.size() {
            let (columns, lines) = self.next.size();
            self.shown.reset(columns, lines);
            out.push_str("\x1b[0m\x1b[2J");
        }
        self.next.write_changes(&self.shown, self.colors, &mut out);
        if out.is_empty() && cursor == self.shown_cursor {
            std::mem::swap(&mut self.next, &mut self.shown);
            return;
        }
        // The cursor stays hidden while it runs over the cells written.
        let mut frame = String::with_capacity(out.len() + 32);
        if !out.is_empty() {
            frame.push_str("\x1b[?2026h\x1b[?25l");
            frame.push_str(&out);
        }
        match cursor {
            Some(cursor) => {
                let looks = (cursor.shape, cursor.blinks);
                if self.shown_cursor.map(|shown| (shown.shape, shown.blinks)) != Some(looks) {
                    cursor.write_look(self.colors, &mut frame);
                }
                let _ = write!(frame, "\x1b[{};{}H\x1b[?25h", cursor.line, cursor.column);
            }
            None => frame.push_str("\x1b[?25l"),
        }
        if !out.is_empty() {
            frame.push_str("\x1b[?2026l");
        }
        let mut stdout = io::stdout();
        let _ = stdout.write_all(frame.as_bytes());
        let _ = stdout.flush();
        std::mem::swap(&mut self.next, &mut self.shown);
        self.shown_cursor = cursor;
    }
}
