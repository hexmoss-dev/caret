//! Smoothly transitions the under-toolbar scrollback strip and top-row split dividers
//! across tab switches in step with the toolkit's `scrolled-header-band` fade.

use std::time::{Duration, Instant};

use ash::vk;
use caret_protocol::Mode;
use meridian_toolkit::prelude::Spring;

use super::App;
use crate::grid::GpuCell;
use crate::panes::Rect;
use crate::renderer::{Constants, PaneJob};

const BAND_SPRING: Spring = Spring::SWIFT;
const NEAR: f64 = 0.001;
const SLOW: f64 = 0.01;
/// Fallback tick period when the compositor release callback does not pace frames.
const TICK: Duration = Duration::from_millis(8);
/// Minimum gap between `frame_done`-driven steps so software readback does not spin.
const MIN_STEP: Duration = Duration::from_millis(4);
/// Synthetic terminal-id bit separating departing top-strip mirrors from live panes.
const DEPARTING_TERMINAL_BIT: u32 = 1 << 31;

#[derive(Clone)]
struct DepartingPane {
    terminal: u32,
    columns: usize,
    lines: usize,
    area: vk::Rect2D,
    constants: Constants,
    cells: Vec<GpuCell>,
    sent: bool,
}

pub(super) struct DepartingTopBand {
    area: Rect,
    atlas_generation: u64,
    panes: Vec<DepartingPane>,
    dividers: Vec<(i32, i32)>,
}

pub(super) struct TopBand {
    target: bool,
    position: f64,
    velocity: f64,
    stepped: Instant,
    moving: bool,
    capture_seq: u32,
    departing: Option<DepartingTopBand>,
}

impl Default for TopBand {
    fn default() -> Self {
        Self {
            target: false,
            position: 0.0,
            velocity: 0.0,
            stepped: Instant::now(),
            moving: false,
            capture_seq: 0,
            departing: None,
        }
    }
}

impl TopBand {
    pub(super) const fn target(&self) -> bool {
        self.target
    }

    pub(super) const fn is_moving(&self) -> bool {
        self.moving
    }

    /// Quartic optical curve keeping the under-toolbar luminance monotonic through the
    /// frosted header band's critically damped fade.
    pub(super) fn optical_alpha(position: f64) -> f32 {
        let clamped = position.clamp(0.0, 1.0) as f32;
        let sq = clamped * clamped;
        sq * sq
    }

    pub(super) fn live_alpha(&self) -> f32 {
        if self.target {
            Self::optical_alpha(self.position)
        } else {
            0.0
        }
    }

    pub(super) fn departing_alpha(&self) -> f32 {
        if !self.target && self.departing.is_some() {
            Self::optical_alpha(self.position)
        } else {
            0.0
        }
    }

    pub(super) fn snap(&mut self, under_toolbar: bool) {
        self.target = under_toolbar;
        self.position = if under_toolbar { 1.0 } else { 0.0 };
        self.velocity = 0.0;
        self.moving = false;
        self.departing = None;
    }

    pub(super) fn animate_to(
        &mut self,
        under_toolbar: bool,
        departing: Option<DepartingTopBand>,
        now: Instant,
    ) {
        if self.moving {
            self.step(now);
        } else {
            self.stepped = now;
        }
        self.target = under_toolbar;
        self.departing = if under_toolbar { None } else { departing };
        let goal = if under_toolbar { 1.0 } else { 0.0 };
        if (self.position - goal).abs() < NEAR && self.velocity.abs() < SLOW {
            self.position = goal;
            self.velocity = 0.0;
            self.moving = false;
            self.departing = None;
        } else {
            self.moving = true;
        }
    }

    pub(super) fn anchor(&mut self, now: Instant) {
        if self.moving {
            self.stepped = now;
        }
    }

    pub(super) fn step(&mut self, now: Instant) -> bool {
        if !self.moving {
            return false;
        }
        let dt = now.saturating_duration_since(self.stepped).as_secs_f64();
        if dt <= 0.0 {
            return false;
        }
        self.stepped = now;
        let goal = if self.target { 1.0 } else { 0.0 };
        let (away, velocity) = BAND_SPRING.after(self.position - goal, self.velocity, dt);
        self.velocity = velocity;
        self.position = (goal + away).clamp(0.0, 1.0);
        if away.abs() < NEAR && self.velocity.abs() < SLOW {
            self.position = goal;
            self.velocity = 0.0;
            self.moving = false;
            self.departing = None;
        }
        true
    }

    pub(super) fn can_step_from_frame_done(&self, now: Instant) -> bool {
        self.moving && now.saturating_duration_since(self.stepped) >= MIN_STEP
    }

    pub(super) fn invalidate_geometry(&mut self, current_area: Option<Rect>) {
        if self
            .departing
            .as_ref()
            .is_some_and(|departing| Some(departing.area) != current_area)
        {
            self.departing = None;
        }
    }

    pub(super) fn invalidate_atlas(&mut self, atlas_generation: u64) {
        if self
            .departing
            .as_ref()
            .is_some_and(|departing| departing.atlas_generation != atlas_generation)
        {
            self.departing = None;
        }
    }

    pub(super) fn departing_dividers(&self, area: Rect) -> &[(i32, i32)] {
        match &self.departing {
            Some(departing) if departing.area == area => &departing.dividers,
            _ => &[],
        }
    }

    pub(super) fn take_departing_jobs(
        &mut self,
        area: Rect,
        atlas_generation: u64,
    ) -> Vec<PaneJob> {
        if self.target {
            return Vec::new();
        }
        let alpha = self.departing_alpha();
        if alpha <= 0.0 {
            return Vec::new();
        }
        let Some(departing) = self.departing.as_mut() else {
            return Vec::new();
        };
        if departing.area != area || departing.atlas_generation != atlas_generation {
            self.departing = None;
            return Vec::new();
        }
        let clip_y = area.y as f32;
        departing
            .panes
            .iter_mut()
            .map(|pane| {
                let (row_lines, row_cells) = if pane.sent {
                    (Vec::new(), Vec::new())
                } else {
                    pane.sent = true;
                    ((0..pane.lines).collect(), pane.cells.clone())
                };
                let mut constants = pane.constants;
                constants.top_clip_y = clip_y;
                constants.top_alpha = alpha;
                PaneJob {
                    terminal: pane.terminal,
                    columns: pane.columns,
                    lines: pane.lines,
                    drawn: pane.lines,
                    area: pane.area,
                    moving: false,
                    row_lines,
                    row_cells,
                    constants,
                }
            })
            .collect()
    }

    fn next_capture_id(&mut self) -> u32 {
        self.capture_seq = self.capture_seq.wrapping_add(1);
        self.capture_seq
    }

    #[cfg(test)]
    pub(super) const fn position(&self) -> f64 {
        self.position
    }

    #[cfg(test)]
    pub(super) const fn has_departing(&self) -> bool {
        self.departing.is_some()
    }
}

impl App {
    pub(super) fn can_animate_top_band(&self) -> bool {
        self.top_inset() > 0 && !self.suspended && self.size.is_some()
    }

    pub(super) fn snap_top_band(&mut self) {
        self.top_band.snap(self.has_output_under_toolbar());
        self.top_band_timer = None;
    }

    pub(super) fn capture_departing_top_band(&mut self) -> Option<DepartingTopBand> {
        if !self.can_animate_top_band() {
            return None;
        }
        let area = self.area()?;
        let (width, height) = self.size?;
        let surface = (self.device(width), self.device(height));
        let band_height = (area.y.max(0) as u32).min(surface.1);
        if band_height == 0 {
            return None;
        }
        let placed = self.placed();
        let capture_id = self.top_band.next_capture_id();
        let panes = placed
            .panes
            .iter()
            .enumerate()
            .filter_map(|(slot, &(terminal, rect))| {
                self.departing_pane(slot, capture_id, terminal, rect, area, surface, band_height)
            })
            .collect();
        let dividers = placed
            .dividers
            .iter()
            .filter(|divider| divider.vertical && divider.gap.y == area.y)
            .map(|divider| (divider.gap.x, divider.gap.width))
            .collect();
        Some(DepartingTopBand {
            area,
            atlas_generation: self.atlas.generation,
            panes,
            dividers,
        })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "captures one departing top-row pane from the active layout geometry"
    )]
    fn departing_pane(
        &self,
        slot: usize,
        capture_id: u32,
        terminal: caret_protocol::TerminalId,
        rect: Rect,
        area: Rect,
        surface: (u32, u32),
        band_height: u32,
    ) -> Option<DepartingPane> {
        if rect.y != area.y {
            return None;
        }
        let grid = self.grid_of(terminal)?;
        if grid.mode.contains(Mode::ALT_SCREEN)
            || grid.above == 0
            || grid.columns == 0
            || !grid.has_output_above()
        {
            return None;
        }
        let cells = grid.cells.get(..grid.above.saturating_mul(grid.columns))?;
        let shift = self.glide_shift(terminal);
        let origin_y = rect.y - shift - (grid.above as i32) * self.fonts.cell().height;
        let mut constants = self.constants(grid, (rect.x, origin_y), false, surface);
        constants.cursor_column = -1;
        constants.cursor_line = -1;
        constants.cursor_shape = 0;
        constants.top_clip_y = area.y as f32;
        constants.top_alpha = 1.0;
        let offset_x = rect.x.clamp(0, surface.0 as i32);
        let extent_w = (rect.width.max(0) as u32).min(surface.0 - offset_x as u32);
        if extent_w == 0 {
            return None;
        }
        let synthetic =
            DEPARTING_TERMINAL_BIT | ((capture_id & 0x00ff_ffff) << 7) | (slot as u32 & 0x7f);
        Some(DepartingPane {
            terminal: synthetic,
            columns: grid.columns,
            lines: grid.above,
            area: vk::Rect2D {
                offset: vk::Offset2D { x: offset_x, y: 0 },
                extent: vk::Extent2D {
                    width: extent_w,
                    height: band_height,
                },
            },
            constants,
            cells: cells.to_vec(),
            sent: false,
        })
    }

    pub(super) fn finish_tab_band_transition(
        &mut self,
        was_under: bool,
        departing: Option<DepartingTopBand>,
    ) {
        let now_under = self.has_output_under_toolbar();
        self.set_scrolled_past_top(now_under);
        if was_under != now_under {
            if self.can_animate_top_band() {
                let outgoing = (!now_under).then_some(departing).flatten();
                let now = self.now();
                self.top_band.animate_to(now_under, outgoing, now);
                if self.top_band.is_moving() {
                    self.ensure_top_band_timer();
                } else {
                    self.top_band_timer = None;
                }
            } else {
                self.top_band.snap(now_under);
                self.top_band_timer = None;
            }
        } else if !self.top_band.is_moving() {
            self.top_band.snap(now_under);
            self.top_band_timer = None;
        }
    }

    fn ensure_top_band_timer(&mut self) {
        if self.top_band_timer.is_some() {
            return;
        }
        self.top_band_timer = Some(self.every(TICK, Self::tick_top_band));
    }

    pub(super) fn tick_top_band(&mut self) {
        if !self.waiting && !self.band_draw_deferred && self.step_top_band_at(self.now()) {
            self.dirty = true;
            self.draw();
        }
        if !self.top_band.is_moving() {
            self.top_band_timer = None;
        }
    }

    pub(super) fn step_top_band_from_frame_done(&mut self) {
        if self.band_draw_deferred {
            return;
        }
        let now = self.now();
        if self.top_band.can_step_from_frame_done(now) && self.step_top_band_at(now) {
            self.dirty = true;
        }
    }

    pub(super) fn step_top_band_at(&mut self, now: Instant) -> bool {
        let changed = self.top_band.step(now);
        if !self.top_band.is_moving() {
            self.top_band_timer = None;
        }
        changed
    }

    #[cfg(test)]
    pub(super) fn advance_top_band(&mut self, delta: Duration) -> bool {
        let now = self.advance_clock(delta);
        self.step_top_band_at(now)
    }
}

#[cfg(test)]
mod tests;
