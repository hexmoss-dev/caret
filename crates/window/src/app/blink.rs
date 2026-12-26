//! The cursor's blinking, which runs for a while after each key and then rests, so that
//! a window nobody types in does not keep waking up to draw it.

use std::time::{Duration, Instant};

use super::App;

const HALF_PERIOD: Duration = Duration::from_millis(600);
const BLINKS_FOR: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Blink {
    /// In the half of a blink that hides the cursor.
    pub hidden: bool,
    timer: Option<meridian_loop::Source>,
    /// When the cursor last showed again, while it blinks.
    since: Option<Instant>,
}

#[cfg(test)]
impl Blink {
    pub(super) fn has_timer(&self) -> bool {
        self.timer.is_some()
    }
}

impl App {
    /// Shows the cursor, and blinks it from now on if the window has the keys.
    pub(super) fn restart_blink(&mut self) {
        if std::mem::take(&mut self.blink.hidden) && self.grid.cursor_blinks {
            self.dirty = true;
            self.draw();
        }
        let blinks = self.focused
            && !self.suspended
            && !self.desktop.steady_cursor
            && self.grid.cursor_blinks
            && self.grid.cursor.is_some();
        self.blink.since = blinks.then(Instant::now);
        if !blinks {
            self.blink.timer = None;
            return;
        }
        // A timer going on sees the new start.
        if self.blink.timer.is_none() {
            self.blink_after(HALF_PERIOD);
        }
    }

    fn blink_after(&mut self, delay: Duration) {
        self.blink.timer = Some(self.later(delay, App::blink_tick));
    }

    fn blink_tick(&mut self) {
        self.blink.timer = None;
        let Some(since) = self.blink.since else {
            return;
        };
        let shown = since.elapsed();
        // Started again since the last tick: the cursor shows a whole half first.
        if shown < HALF_PERIOD {
            self.blink_after(HALF_PERIOD.saturating_sub(shown));
            return;
        }
        let done = shown >= BLINKS_FOR;
        self.blink.hidden = !done && !self.blink.hidden;
        if self.grid.cursor_blinks {
            self.dirty = true;
            self.draw();
        }
        if done {
            self.blink.since = None;
        } else {
            self.blink_after(HALF_PERIOD);
        }
    }
}
