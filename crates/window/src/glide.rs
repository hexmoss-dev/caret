//! A view of the history on its way to where the wheel or a finger sent it, by less than a
//! row at a time: a spring that the server's rows, which come whole, are shifted to follow.

use std::f64::consts::TAU;
use std::time::{Duration, Instant};

/// How long the spring seems to take, in seconds; it is nearly there in about this.
const RESPONSE: f64 = 0.4;

const PULL: f64 = TAU / RESPONSE;

/// Lines from where it is going, and lines a second, under which it is there: a fraction of
/// a pixel at any size of text.
const NEAR: f64 = 1.0 / 64.0;
const SLOW: f64 = 1.0 / 4.0;

/// How long after the last input a place between two rows is left for the nearest row.
pub const REST: Duration = Duration::from_millis(120);

/// How long rows asked for can take before the view is taken to be somewhere else.
const PATIENCE: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy)]
pub struct Glide {
    /// Rows up from the bottom, as drawn, and where it is going.
    position: f64,
    target: f64,
    /// Rows up a second.
    velocity: f64,
    stepped: Instant,
    touched: Instant,
    /// The rows at this offset were asked of the server, and when, if they have not come.
    asked: u32,
    waiting: Option<Instant>,
}

impl Glide {
    pub fn new(offset: u32, now: Instant) -> Self {
        Self {
            position: f64::from(offset),
            target: f64::from(offset),
            velocity: 0.0,
            stepped: now,
            touched: now,
            asked: offset,
            waiting: None,
        }
    }

    /// Sends it `up` rows further, up to `most`, at the speed it goes.
    pub fn turn(&mut self, up: f64, most: u32, now: Instant) {
        self.step(now);
        self.touched = now;
        self.target = (self.target + up).clamp(0.0, f64::from(most));
    }

    /// Moves it `up` rows at once, as what touches it does.
    pub fn drag(&mut self, up: f64, most: u32, now: Instant) {
        self.step(now);
        self.touched = now;
        self.position = (self.position + up).clamp(0.0, f64::from(most));
        self.target = self.position;
        self.velocity = 0.0;
    }

    /// Stops it where it is, to end on the nearest row.
    pub fn settle(&mut self, now: Instant) {
        self.step(now);
        self.target = self.position.round();
        self.velocity = 0.0;
    }

    /// Has it go on to the row nearest where it was going.
    pub fn rest(&mut self, now: Instant) {
        self.step(now);
        self.target = self.target.round();
    }

    /// Whether it is left between two rows and no input came for a while.
    pub fn left_between_rows(&self, now: Instant) -> bool {
        self.target.fract() != 0.0 && now.duration_since(self.touched) >= REST
    }

    /// Goes on to `now` along the spring, which holds at any time between two steps.
    pub fn step(&mut self, now: Instant) {
        let after = now.duration_since(self.stepped).as_secs_f64();
        self.stepped = now;
        let away = self.position - self.target;
        let drift = self.velocity + PULL * away;
        let decay = (-PULL * after).exp();
        let away = (away + drift * after) * decay;
        self.velocity = (self.velocity - PULL * drift * after) * decay;
        self.position = self.target + away;
        if away.abs() < NEAR && self.velocity.abs() < SLOW {
            self.position = self.target;
            self.velocity = 0.0;
        }
    }

    /// How many rows up to move the view the server shows so that it covers the position;
    /// the offset is then waited for.
    pub fn ask(&mut self, now: Instant) -> i32 {
        let whole = self.position.ceil() as u32;
        let moved = whole as i32 - self.asked as i32;
        if moved != 0 {
            self.asked = whole;
            self.waiting = Some(now);
        }
        moved
    }

    /// The server's frames say the view is at `offset`. Other than asked, with nothing on
    /// the way, it moved by itself: history grew under it, or keys sent it elsewhere. Sent to
    /// the bottom, by output or by the history going, it stays there.
    pub fn shown(&mut self, offset: u32, now: Instant) {
        if offset == self.asked {
            self.waiting = None;
            return;
        }
        if let Some(since) = self.waiting {
            if now.duration_since(since) < PATIENCE {
                return;
            }
            self.waiting = None;
        }
        if offset == 0 {
            self.position = 0.0;
            self.target = 0.0;
            self.velocity = 0.0;
            self.asked = 0;
            return;
        }
        let moved = f64::from(offset) - f64::from(self.asked);
        self.position = (self.position + moved).max(0.0);
        self.target = (self.target + moved).max(0.0);
        self.asked = offset;
    }

    pub fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// How many rows the view at `offset` is drawn up from its place, a row at most.
    pub fn shift(&self, offset: u32) -> f64 {
        (f64::from(offset) - self.position).clamp(0.0, 1.0)
    }

    /// Whether it will look different in the next frame.
    pub fn is_moving(&self) -> bool {
        self.position - self.target != 0.0 || self.waiting.is_some()
    }

    /// Whether it ended on a row, with that row's offset shown.
    pub fn is_done(&self) -> bool {
        !self.is_moving() && self.target.fract() == 0.0
    }
}

#[cfg(test)]
mod tests;
