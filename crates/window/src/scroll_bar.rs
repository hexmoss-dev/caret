//! Where a pane's scroll bar is and what a place along it stands for, in device pixels.

use crate::panes::Rect;

/// The thumb of the scroll bar along a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollBar {
    /// Where the thumb runs, the whole height of the pane.
    pub track: Rect,
    pub top: i32,
    pub height: i32,
}

impl ScrollBar {
    /// Where the thumb of the pane at `pane` runs: `width` wide, ending `clearance` short of
    /// where a line `thickness` wide goes in the middle of a `gap` beside the pane. A thick
    /// line pushes it into the pane rather than under the line.
    pub fn track(pane: Rect, gap: i32, thickness: i32, width: i32, clearance: i32) -> Rect {
        let line = pane.x + pane.width + (gap - thickness).div_euclid(2);
        Rect {
            x: line - clearance - width,
            width,
            ..pane
        }
    }

    /// The bar of a view of `lines` rows that is `up` rows above the bottom of `history`
    /// rows, the thumb between `shortest` and `longest` long; none with no history to
    /// scroll.
    pub fn new(
        track: Rect,
        (shortest, longest): (i32, i32),
        history: u32,
        lines: usize,
        up: f64,
    ) -> Option<Self> {
        if history == 0 || track.height <= 0 {
            return None;
        }
        let history = f64::from(history);
        let lines = lines as f64;
        let height = (f64::from(track.height) * lines / (history + lines))
            .round()
            .clamp(f64::from(shortest), f64::from(longest.max(shortest)))
            .min(f64::from(track.height)) as i32;
        let free = f64::from(track.height - height);
        let top = track.y + (free * (1.0 - (up / history).clamp(0.0, 1.0))).round() as i32;
        Some(Self { track, top, height })
    }

    pub fn thumb_contains(&self, y: f64) -> bool {
        y >= f64::from(self.top) && y < f64::from(self.top + self.height)
    }

    /// The line of `history`, from its top, that has the thumb's top `y` pixels down.
    pub fn line_at(&self, y: f64, history: u32) -> u32 {
        let free = f64::from((self.track.height - self.height).max(1));
        let along = ((y - f64::from(self.track.y)) / free).clamp(0.0, 1.0);
        (along * f64::from(history)).round() as u32
    }
}

#[cfg(test)]
mod tests;
