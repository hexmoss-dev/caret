use std::time::{Duration, Instant};

use caret_protocol::TerminalId;
use meridian_toolkit::WindowGeometry;

use super::{App, Backend, PADDING, tabs};
use crate::gpu::shared::{ARGB8888, SharedGpu};
use crate::grid::{Grid, packed};
use crate::panes::Placed;
use crate::render::{RenderThread, Rendered, Shown, Target};
use crate::renderer::{CURSOR_FOCUSED, CURSOR_WIDE, Constants, Job, PaneJob, Quad};

/// How long after drawing on a new device the window ends rather than tries another, if
/// drawing fails again.
const RENEWED_RENDER_HOLDS: Duration = Duration::from_mins(1);

/// A pane as a frame draws it.
struct ShownPane {
    terminal: TerminalId,
    constants: Constants,
    area: ash::vk::Rect2D,
    /// It is drawn up from its place, which shows the row under its view.
    below: bool,
    moving: bool,
}

/// The rows that changed in each pane `shown`, drawn with its constants: `window`'s
/// cells for the focused pane of `tab`, the pane's own for the others.
fn pane_jobs(
    window: &mut Grid,
    mut tab: Option<&mut tabs::Tab>,
    shown: Vec<ShownPane>,
) -> Vec<PaneJob> {
    let mut window = Some(window);
    let focused = tab.as_ref().map(|tab| tab.focused);
    shown
        .into_iter()
        .filter_map(|pane| {
            let grid = if focused == Some(pane.terminal) {
                window.take()?
            } else if let Some(found) = tab
                .as_deref_mut()
                .and_then(|tab| tab.panes.get_mut(&pane.terminal))
            {
                &mut found.grid
            } else {
                window.take()?
            };
            let columns = grid.columns;
            let row_lines = grid.take_stale();
            let mut row_cells = Vec::with_capacity(row_lines.len() * columns);
            for &line in &row_lines {
                row_cells.extend_from_slice(&grid.cells[line * columns..(line + 1) * columns]);
            }
            Some(PaneJob {
                terminal: pane.terminal.0,
                columns,
                lines: grid.above + grid.lines + 1,
                drawn: grid.above + grid.lines + usize::from(pane.below),
                area: pane.area,
                moving: pane.moving,
                row_lines,
                row_cells,
                constants: pane.constants,
            })
        })
        .collect()
}

impl App {
    /// Whether the floating toolbar is currently shown.
    pub(super) fn toolbar_visible(&self) -> bool {
        self.chrome.header_bar && !self.chrome.fullscreen
    }

    /// Logical pixels reserved at the top of the window for the floating toolbar.
    pub(super) fn top_inset(&self) -> u32 {
        if self.toolbar_visible() {
            self.toolbar_height.round().max(0.0) as u32
        } else {
            0
        }
    }

    /// Scrollback rows needed above viewport row 0 to fill behind the floating toolbar.
    pub(super) fn above_rows(&self) -> usize {
        const MAX_ABOVE: usize = 16;
        let inset = self.top_inset();
        if inset == 0 {
            return 0;
        }
        let pixels = self.device(inset + PADDING);
        let cell = self.fonts.cell().height.max(1).unsigned_abs();
        (pixels.div_ceil(cell) as usize + 1).min(MAX_ABOVE)
    }

    /// Whether any top-row pane currently has scrollback rows flowing behind the toolbar.
    pub(super) fn has_output_under_toolbar(&self) -> bool {
        if !self.toolbar_visible() {
            return false;
        }
        let Some(area) = self.area() else {
            return false;
        };
        self.placed().panes.iter().any(|&(terminal, rect)| {
            rect.y == area.y
                && self.grid_of(terminal).is_some_and(|grid| {
                    !grid.mode.contains(caret_protocol::Mode::ALT_SCREEN) && grid.has_output_above()
                })
        })
    }

    pub(super) fn sync_scrolled_past_top(&mut self) {
        let past_top = self.has_output_under_toolbar();
        if self.top_band.target() != past_top {
            self.top_band.snap(past_top);
            self.top_band_timer = None;
        }
        self.set_scrolled_past_top(past_top);
    }

    pub(super) fn set_scrolled_past_top(&mut self, past_top: bool) {
        if self.chrome.scrolled_past_top != past_top {
            self.chrome.scrolled_past_top = past_top;
            self.changed();
            if !self.in_rebuild_update {
                self.band_draw_deferred = true;
            }
        }
    }

    pub(super) fn toolbar_height_changed(&mut self, height: f32) {
        if !height.is_finite() || height <= 0.0 || self.toolbar_height.to_bits() == height.to_bits()
        {
            return;
        }
        self.toolbar_height = height;
        self.fit();
        if self.chrome.search.is_some() {
            self.changed();
        }
        self.dirty = true;
        self.draw();
    }

    /// Fits the panes to the window, telling the server of those whose size changes.
    pub(super) fn fit(&mut self) {
        let Some(area) = self.area() else {
            return;
        };
        let size = self.size_of(area);
        for index in 0..self.tabs.len() {
            self.resize_panes(index);
        }
        if self.grid_size != Some(size) {
            self.grid_size = Some(size);
            self.open_first_tab();
        }
        if self.top_inset() == 0 {
            self.snap_top_band();
        } else {
            self.top_band.invalidate_geometry(Some(area));
        }
        self.sync_scrolled_past_top();
    }

    /// Device pixels to the logical one.
    pub(super) fn factor(&self) -> f64 {
        f64::from(self.scale)
    }

    /// The device pixels `logical` pixels take.
    pub(super) fn device(&self, logical: u32) -> u32 {
        (f64::from(logical) * self.factor()).round() as u32
    }

    /// Where the focused pane's first cell's top left is, in device pixels from the
    /// terminals' corner.
    pub(super) fn origin(&self) -> (i32, i32) {
        let placed = self.placed();
        self.terminal()
            .and_then(|terminal| placed.rect(terminal))
            .or_else(|| self.area())
            .map_or((0, 0), |rect| (rect.x, rect.y))
    }

    /// Takes how the compositor shows the window: active, maximized, full screen,
    /// suspended, its logical size (kept for the next window while it floats),
    /// and its display scale factor.
    pub(super) fn geometry_changed(&mut self, geometry: &WindowGeometry) {
        let state = geometry.state;
        let floating = !state.maximized && !state.fullscreen;
        if floating && geometry.width > 0.0 && geometry.height > 0.0 {
            self.floating_size = Some((
                geometry.width.round() as u32,
                geometry.height.round() as u32,
            ));
        }
        if (self.chrome.maximized, self.chrome.fullscreen) != (state.maximized, state.fullscreen) {
            let was_fullscreen = self.chrome.fullscreen;
            self.chrome.maximized = state.maximized;
            self.chrome.fullscreen = state.fullscreen;
            if self.chrome.fullscreen != was_fullscreen {
                self.fit();
                self.dirty = true;
                self.draw();
            }
            self.changed();
        }
        if state.active != self.chrome.active {
            self.chrome.active = state.active;
            if state.active {
                self.attended();
            }
        }
        if state.suspended != self.suspended {
            self.suspended = state.suspended;
            if self.suspended {
                self.snap_top_band();
            }
            self.restart_blink();
        }
        if geometry.scale.is_finite() && geometry.scale > 0.0 {
            self.scale_changed(geometry.scale);
        }
    }

    /// Takes where the toolkit laid the terminals out, in logical pixels on the window.
    pub(super) fn placed_at(&mut self, (x, y): (f32, f32), (width, height): (f32, f32)) {
        self.placed = (x, y);
        let size = (
            width.round().max(1.0) as u32,
            height.round().max(1.0) as u32,
        );
        if self.size != Some(size) {
            self.size = Some(size);
            self.fit();
            self.dirty = true;
            self.draw();
        }
    }

    /// What `grid`'s pane at `origin` is drawn with in a surface `width` by `height`, its
    /// cursor filled if it is `focused`.
    pub(super) fn constants(
        &self,
        grid: &Grid,
        (origin_x, origin_y): (i32, i32),
        focused: bool,
        (width, height): (u32, u32),
    ) -> Constants {
        let cell = self.fonts.cell();
        let (cursor_column, cursor_line, cursor_shape) = match grid.cursor {
            Some(cursor) => {
                let mut shape = cursor.shape as u32;
                if cursor.wide {
                    shape |= CURSOR_WIDE;
                }
                if focused && self.focused {
                    shape |= CURSOR_FOCUSED;
                }
                if shape & CURSOR_FOCUSED != 0 && grid.cursor_blinks && self.blink.hidden {
                    (-1, -1, 0)
                } else {
                    (
                        i32::from(cursor.point.column),
                        grid.above as i32 + i32::from(cursor.point.line),
                        shape,
                    )
                }
            }
            None => (-1, -1, 0),
        };
        Constants {
            viewport_width: width as f32,
            viewport_height: height as f32,
            cell_width: cell.width,
            cell_height: cell.height,
            origin_x,
            origin_y,
            columns: grid.columns as u32,
            pass: 0,
            cursor_column,
            cursor_line,
            cursor_shape,
            cursor_color: packed(grid.cursor_color),
            background: packed(grid.background),
            selection: packed(self.palette.selection),
            baseline: cell.baseline,
            underline_top: cell.underline,
            underline_thickness: cell.underline_thickness,
            strikeout_top: cell.strikeout,
            strikeout_thickness: cell.strikeout_thickness,
            first: 0,
            top_clip_y: 0.0,
            top_alpha: 1.0,
        }
    }

    /// What the render thread says of the frames it draws.
    pub(super) fn rendered(&mut self, rendered: Rendered) {
        let Some(live) = self.backend.live_mut() else {
            return;
        };
        match rendered {
            Rendered::Images { generation, images } => {
                if let Err(error) = live.presenter.take_images(generation, images) {
                    self.render_failed(&error.to_string());
                }
            }
            Rendered::Frame { generation, drawn } => {
                let shown =
                    live.presenter
                        .present(generation, drawn, &live.releaser, &live.render_told);
                match shown {
                    Ok(Shown::Ready) => self.frame_done(),
                    Ok(Shown::Waits) => {}
                    Err(error) => self.render_failed(&error.to_string()),
                }
            }
            Rendered::Unchanged => self.frame_done(),
            Rendered::Released { generation, image } => {
                if live.presenter.released(generation, image) {
                    self.frame_done();
                }
            }
            Rendered::Failed(error) => self.render_failed(&error),
        }
    }

    /// The last frame is on screen and the next can be drawn.
    fn frame_done(&mut self) {
        self.waiting = false;
        self.step_glides();
        self.step_top_band_from_frame_done();
        self.draw();
    }

    fn render_failed(&mut self, error: &str) {
        if !self.renew_render(error) {
            tracing::error!("drawing the window: {error}");
            self.quit();
        }
    }

    /// Draws on a new device after drawing failed, as it does once a suspend or a reset of
    /// the GPU loses the device; whether it could. Once in [`RENEWED_RENDER_HOLDS`], so
    /// that a device failing over and over ends the window.
    fn renew_render(&mut self, error: &str) -> bool {
        if self
            .render_renewed
            .is_some_and(|renewed| renewed.elapsed() < RENEWED_RENDER_HOLDS)
        {
            return false;
        }
        let Some(live) = self.backend.live_mut() else {
            return false;
        };
        tracing::warn!("drawing the window: {error}; starting again on a new device");
        live.render.stop();
        let feedback = live.display.dmabuf_feedback();
        let modifiers: Vec<u64> = feedback
            .iter()
            .flat_map(|feedback| &feedback.tranches)
            .flat_map(|tranche| &tranche.formats)
            .filter(|&&(format, _)| format == ARGB8888)
            .map(|&(_, modifier)| modifier)
            .collect();
        let gpu = match SharedGpu::new(feedback.map(|feedback| feedback.main_device), &modifiers) {
            Ok(gpu) => gpu,
            Err(error) => {
                tracing::error!("starting a new device: {error}");
                return false;
            }
        };
        let spawned =
            RenderThread::spawn(gpu, live.render_told.clone(), live.presenter.generation());
        live.render = match spawned {
            Ok(render) => render,
            Err(error) => {
                tracing::error!("starting to draw again: {error}");
                return false;
            }
        };
        live.releaser = live.render.releaser();
        self.render_renewed = Some(Instant::now());
        // The new device has none of the glyphs or rows the last one was sent.
        self.atlas = self.atlas.next();
        self.snap_top_band();
        self.refill_shown();
        self.waiting = false;
        self.dirty = true;
        self.draw();
        true
    }

    /// Hands the render thread a frame if one is due.
    pub(super) fn draw(&mut self) {
        let Some((width, height)) = self.size else {
            return;
        };
        if !self.dirty || self.waiting || self.rows_due.is_some() || self.band_draw_deferred {
            return;
        }
        self.waiting = true;
        self.dirty = false;
        let started = Instant::now();
        let (surface_width, surface_height) = (self.device(width), self.device(height));
        let placed = self.placed();
        let focused = self.terminal();
        let shown = self.shown_panes(&placed, (surface_width, surface_height));
        let constants = shown
            .iter()
            .find(|pane| Some(pane.terminal) == focused)
            .map_or(shown[0].constants, |pane| pane.constants);
        self.place_text_input();
        if self.atlas.full {
            self.renew_full_atlas();
        }
        let mut quads = self.dividers(&placed);
        quads.extend(self.bar_quads(&placed));
        quads.extend(self.control_ring(&placed));
        quads.extend(self.landing_quad(&placed));
        let mut panes = pane_jobs(&mut self.grid, self.tabs.get_mut(self.selected), shown);
        if let Some(area) = self.area() {
            panes.extend(
                self.top_band
                    .take_departing_jobs(area, self.atlas.generation),
            );
        }
        let (generation, sent) = self.sent_glyphs;
        let from = if generation == self.atlas.generation {
            sent
        } else {
            0
        };
        let job = Job {
            panes,
            generation: self.atlas.generation,
            entries: self.atlas.entries[from.min(self.atlas.entries.len())..].to_vec(),
            uploads: std::mem::take(&mut self.atlas.uploads),
            constants,
            quads,
            under: 0,
            // The page under the frame is the terminal's background, at its opacity.
            background: [0.0; 4],
        };
        self.sent_glyphs = (self.atlas.generation, self.atlas.entries.len());
        let target = Target {
            width: surface_width,
            height: surface_height,
            built: started.elapsed(),
        };
        match &mut self.backend {
            Backend::Live(live) => live.render.draw(job, target),
            #[cfg(test)]
            Backend::Headless(headless) => {
                headless.frames.push((job, target));
                self.waiting = false;
            }
        }
        // Drawn, so ready for the next.
        self.ask_frame();
        self.tell_reader();
    }

    /// Each pane shown and what it is drawn with, in a surface `size` big.
    fn shown_panes(&self, placed: &Placed, size: (u32, u32)) -> Vec<ShownPane> {
        let focused = self.terminal();
        let area_y = self.area().map(|area| area.y);
        let cell_height = self.fonts.cell().height;
        let mut shown = Vec::new();
        for &(terminal, rect) in &placed.panes {
            let grid = match self.tabs.get(self.selected) {
                Some(tab) if tab.focused != terminal => match tab.panes.get(&terminal) {
                    Some(pane) => &pane.grid,
                    None => continue,
                },
                _ => &self.grid,
            };
            let is_focused = focused == Some(terminal);
            let shift = self.glide_shift(terminal);
            let origin_y = rect.y - shift - (grid.above as i32) * cell_height;
            let alt_screen = grid.mode.contains(caret_protocol::Mode::ALT_SCREEN);
            let at_top = Some(rect.y) == area_y;
            let under_top = at_top && grid.above > 0 && !alt_screen;
            let (area_offset_y, area_extent_h) = if under_top {
                (0, (rect.y + rect.height).max(0) as u32)
            } else {
                (rect.y.max(0), rect.height.max(0) as u32)
            };
            let mut constants = self.constants(grid, (rect.x, origin_y), is_focused, size);
            if at_top && let Some(clip_y) = area_y {
                if alt_screen {
                    constants.top_clip_y = clip_y as f32;
                    constants.top_alpha = 0.0;
                } else if under_top && (self.top_band.is_moving() || !self.top_band.target()) {
                    constants.top_clip_y = clip_y as f32;
                    constants.top_alpha = self.top_band.live_alpha();
                }
            }
            shown.push(ShownPane {
                terminal,
                constants,
                area: ash::vk::Rect2D {
                    offset: ash::vk::Offset2D {
                        x: rect.x.max(0),
                        y: area_offset_y,
                    },
                    extent: ash::vk::Extent2D {
                        width: rect.width.max(0) as u32,
                        height: area_extent_h,
                    },
                },
                below: shift > 0,
                moving: self.is_gliding(terminal),
            });
        }
        // Before the first tab, the window's empty cells.
        if shown.is_empty() {
            shown.push(ShownPane {
                terminal: TerminalId(0),
                constants: self.constants(&self.grid, self.origin(), true, size),
                area: ash::vk::Rect2D {
                    offset: ash::vk::Offset2D::default(),
                    extent: ash::vk::Extent2D {
                        width: size.0,
                        height: size.1,
                    },
                },
                below: false,
                moving: false,
            });
        }
        shown
    }

    /// How thick the line between panes is, in device pixels.
    pub(super) fn pane_line_thickness(&self) -> i32 {
        self.device(self.config.pane_line_width).max(1) as i32
    }

    /// What marks the focused pane: the session's colour, or else strong contrast.
    pub(super) fn active_pane_color(&self) -> u32 {
        if !self.config.active_pane_color {
            return if self.chrome.dark {
                0xffff_ffcc
            } else {
                0x0000_00cc
            };
        }
        self.shown_session()
            .and_then(|session| self.session_color(session))
            .unwrap_or(self.accent)
    }

    /// A line along the middle of each divider between the panes shown, stronger along the
    /// sides of the focused pane. In control mode the ring marks that pane.
    pub(super) fn dividers(&self, placed: &Placed) -> Vec<Quad> {
        // On whole pixels: across two, a thin line blends to half its colour.
        let line = |vertical: bool, gap: crate::panes::Rect, thickness: f32, color: u32| {
            let (x, y, width, height) = if vertical {
                let middle = gap.x as f32 + ((gap.width as f32 - thickness) / 2.0).floor();
                (middle, gap.y as f32, thickness, gap.height as f32)
            } else {
                let middle = gap.y as f32 + ((gap.height as f32 - thickness) / 2.0).floor();
                (gap.x as f32, middle, gap.width as f32, thickness)
            };
            Quad {
                x,
                y,
                width,
                height,
                color,
                ..Quad::default()
            }
        };
        let thickness = self.pane_line_thickness() as f32;
        let color = if self.chrome.dark {
            0xffff_ff26
        } else {
            0x0000_0026
        };
        let top_area = self.area();
        let top_moving = self.top_band.is_moving();
        let extend_full = self.top_inset() > 0 && !top_moving && self.has_output_under_toolbar();
        let mut lines: Vec<Quad> = placed
            .dividers
            .iter()
            .map(|divider| {
                let mut gap = divider.gap;
                if divider.vertical && extend_full && top_area.is_some_and(|a| gap.y == a.y) {
                    gap.height += gap.y;
                    gap.y = 0;
                }
                line(divider.vertical, gap, thickness, color)
            })
            .collect();
        if self.top_inset() > 0
            && top_moving
            && let Some(area) = top_area
        {
            self.append_fading_top_dividers(placed, area, thickness, color, &mut lines, &line);
        }
        if !self.control
            && let Some(rect) = self.terminal().and_then(|terminal| placed.rect(terminal))
        {
            let color = self.active_pane_color();
            // Far enough past the pane's corners for two sides to join in the gaps' middle.
            let past = i32::midpoint(self.gap(), thickness as i32);
            let area = self.area().unwrap_or(rect);
            lines.extend(
                placed
                    .edges(rect)
                    .into_iter()
                    .map(|edge| line(edge.vertical, edge.reaching(past, area), thickness, color)),
            );
        }
        lines
    }

    fn append_fading_top_dividers(
        &self,
        placed: &Placed,
        area: crate::panes::Rect,
        thickness: f32,
        color: u32,
        lines: &mut Vec<Quad>,
        line: &impl Fn(bool, crate::panes::Rect, f32, u32) -> Quad,
    ) {
        if self.top_band.target() {
            let Some(faded) = scale_alpha(color, self.top_band.live_alpha()) else {
                return;
            };
            for divider in &placed.dividers {
                if divider.vertical && divider.gap.y == area.y {
                    let top_gap = crate::panes::Rect {
                        x: divider.gap.x,
                        y: 0,
                        width: divider.gap.width,
                        height: area.y,
                    };
                    lines.push(line(true, top_gap, thickness, faded));
                }
            }
            return;
        }
        let Some(faded) = scale_alpha(color, self.top_band.departing_alpha()) else {
            return;
        };
        for &(x, width) in self.top_band.departing_dividers(area) {
            let top_gap = crate::panes::Rect {
                x,
                y: 0,
                width,
                height: area.y,
            };
            lines.push(line(true, top_gap, thickness, faded));
        }
    }
}

fn scale_alpha(color: u32, factor: f32) -> Option<u32> {
    let alpha = (((color & 0xff) as f32 * factor.clamp(0.0, 1.0)).round() as u32).min(0xff);
    (alpha > 0).then_some((color & 0xffff_ff00) | alpha)
}

#[cfg(test)]
mod tests;
