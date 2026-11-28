//! A finger on the terminals: a tap clicks, a drag scrolls and a long press opens the
//! terminal's menu; on a divider, a scroll bar or a pane in control mode it works as the
//! pointer's left button does.

use std::time::Duration;

use meridian_toolkit::{Finger as Held, Phase, PointerButton, Touch as Touched};

use super::App;
use super::gliding::Motion;

/// Logical pixels a finger may stray and still be taken for holding still.
const SLOP: f64 = 8.0;
const LONG_PRESS: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Touch {
    finger: Option<Finger>,
    /// The timer of the long press of the finger down.
    long_press: Option<meridian_loop::Source>,
}

struct Finger {
    id: i32,
    /// Where it came down, and where it was last.
    start: (f64, f64),
    last: (f64, f64),
    /// It came down on a divider, a scroll bar or a pane in control mode, and goes on as
    /// the pointer's left button.
    direct: bool,
    scrolling: bool,
    held: bool,
}

impl Touch {
    /// Whether a finger is on the screen moving the text under it.
    pub fn holds_a_scroll(&self) -> bool {
        self.finger.as_ref().is_some_and(|finger| finger.scrolling)
    }
}

/// Whether a finger has gone from `start` to `at`, far enough not to be a tap.
fn strayed(start: (f64, f64), at: (f64, f64)) -> bool {
    (at.0 - start.0).hypot(at.1 - start.1) > SLOP
}

impl App {
    /// Takes a finger on the terminals; the pointer's own presses come as pointer events.
    pub(super) fn touched(&mut self, touch: &Touched) {
        let Held::Touch(id) = touch.finger else {
            return;
        };
        let position = (f64::from(touch.x), f64::from(touch.y));
        match touch.phase {
            Phase::Down => self.finger_down(id, position, touch.clicks),
            Phase::Moved => self.finger_moved(id, position),
            Phase::Up => self.finger_up(id, touch.clicks),
            Phase::Cancelled => {
                if self.touch.finger.take().is_some_and(|finger| finger.direct) {
                    self.let_go(PointerButton::Primary);
                }
                self.lift();
            }
        }
    }

    fn finger_down(&mut self, id: i32, position: (f64, f64), clicks: u8) {
        if self.touch.finger.is_some() {
            return;
        }
        self.pointer.position = position;
        let direct = self.control || self.over_thumb() || !self.dividers_under_pointer().is_empty();
        self.touch.finger = Some(Finger {
            id,
            start: position,
            last: position,
            direct,
            scrolling: false,
            held: false,
        });
        if direct {
            self.settle_glides();
            self.pressed(PointerButton::Primary, clicks);
        } else {
            self.touch.long_press = Some(self.later(LONG_PRESS, |app| {
                app.touch.long_press = None;
                if let Some(finger) = app.touch.finger.as_mut() {
                    finger.held = true;
                    app.open_terminal_menu();
                }
            }));
        }
    }

    fn finger_up(&mut self, id: i32, clicks: u8) {
        let Some(finger) = self.touch.finger.take_if(|finger| finger.id == id) else {
            return;
        };
        if finger.direct {
            self.let_go(PointerButton::Primary);
        } else if !finger.scrolling && !finger.held {
            self.pointer.position = finger.start;
            self.pressed(PointerButton::Primary, clicks);
            self.let_go(PointerButton::Primary);
        }
        self.lift();
    }

    fn finger_moved(&mut self, id: i32, position: (f64, f64)) {
        let height = f64::from(self.fonts.cell().height) / self.factor();
        let Some(finger) = self.touch.finger.as_mut().filter(|finger| finger.id == id) else {
            return;
        };
        if finger.direct {
            self.pointer_moved(position);
            return;
        }
        if !finger.scrolling && !finger.held && strayed(finger.start, position) {
            finger.scrolling = true;
            self.touch.long_press = None;
        }
        if finger.scrolling {
            let travelled = position.1 - finger.last.1;
            finger.last = position;
            self.scrolled(-travelled / height, Motion::Touch);
        }
    }

    fn lift(&mut self) {
        self.touch.long_press = None;
        self.leave();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_that_stays_near_where_it_came_down_is_a_tap() {
        assert!(!strayed((100.0, 100.0), (105.0, 104.0)));
        assert!(strayed((100.0, 100.0), (100.0, 109.0)));
    }
}
