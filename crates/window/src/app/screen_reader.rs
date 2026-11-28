//! Screen readers: the toolkit tells one of the window, and of the focused pane's rows as
//! text once it asks; the window tells it when they change.

use std::time::{Duration, Instant};

use meridian_toolkit::AccessibleTerminal;

use super::App;
use crate::access;

/// How often a screen reader is told of a screen that keeps changing: no one can listen to
/// the rows of a flood.
const TELL_EVERY: Duration = Duration::from_millis(100);

/// When a screen reader was last told, and the timer that tells it of what changed since.
#[derive(Default)]
pub(super) struct Told {
    at: Option<Instant>,
    waiting: Option<meridian_loop::Source>,
}

impl App {
    /// Tells a screen reader that what the focused pane shows changed, now or soon.
    pub(super) fn tell_reader(&mut self) {
        if self.told.waiting.is_some() {
            return;
        }
        let wait = self
            .told
            .at
            .and_then(|at| TELL_EVERY.checked_sub(at.elapsed()))
            .unwrap_or_default();
        if wait.is_zero() {
            self.tell_reader_now();
            return;
        }
        self.told.waiting = Some(self.later(wait, |app| {
            app.told.waiting = None;
            app.tell_reader_now();
        }));
    }

    fn tell_reader_now(&mut self) {
        self.told.at = Some(Instant::now());
        self.access.notify_changed();
    }

    /// The focused pane as a screen reader is told it, named by the window's title.
    pub(super) fn described(&self) -> AccessibleTerminal {
        let factor = self.factor() as f32;
        let origin = self
            .terminal()
            .and_then(|terminal| self.placed().rect(terminal))
            .map_or((0.0, 0.0), |rect| {
                (rect.x as f32 / factor, rect.y as f32 / factor)
            });
        let cell = self.fonts.cell();
        let terminal = access::Terminal {
            rows: (0..self.grid.lines)
                .map(|line| self.grid.characters(line))
                .collect(),
            cursor: self
                .grid
                .cursor_in_view()
                .map(|cursor| (cursor.point.line, cursor.point.column)),
            selection: self.grid.selection(),
            origin,
            cell: (cell.width as f32 / factor, cell.height as f32 / factor),
        };
        access::described(&terminal, Some(self.chrome.title.clone()))
    }
}
