//! Pane cell mirroring, glyph reach, and incremental surface damage tracking.

use ash::vk;

use super::{Constants, Job, PaneJob, Renderer};
use crate::atlas::GpuGlyph;
use crate::grid::GpuCell;

/// A pane's cells as the renderer keeps them, with the rows each frame's copy lacks.
pub(super) struct Mirror {
    columns: usize,
    lines: usize,
    pub(super) cells: Vec<GpuCell>,
    pub(super) stale: Vec<Vec<bool>>,
    /// The rows changed since a frame last went to the surface.
    changed: Vec<bool>,
    /// What it was drawn with then; none for a size it has not been shown at.
    presented: Option<Constants>,
}

/// What the last frame on the surface showed besides the panes' cells.
pub(super) struct Presented {
    extent: vk::Extent2D,
    generation: u64,
    /// What the frame was cleared to, each part as its bits.
    background: [u32; 4],
    quads: Vec<super::Quad>,
    under: usize,
    panes: Vec<u32>,
}

impl Constants {
    /// The same with what depends only on the cursor left out, and on where the pane's
    /// cells are in the buffer, which does not show.
    pub(super) fn without_cursor(self) -> Self {
        Self {
            pass: 0,
            first: 0,
            cursor_column: 0,
            cursor_line: 0,
            cursor_shape: 0,
            cursor_color: 0,
            ..self
        }
    }

    fn without_origin_y(self) -> Self {
        Self {
            origin_y: 0,
            ..self
        }
    }

    pub(super) fn without_top_band(self) -> Self {
        Self {
            top_clip_y: 0.0,
            top_alpha: 0.0,
            ..self
        }
    }

    fn cursor(self) -> (i32, i32, u32, u32) {
        (
            self.cursor_column,
            self.cursor_line,
            self.cursor_shape,
            self.cursor_color,
        )
    }
}

/// How far glyphs reach above and below the top of their cell, in device pixels. They are
/// not cut off at their cell, so what changes in a row can show in the rows around it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Reach {
    pub(super) above: i32,
    pub(super) below: i32,
}

impl Reach {
    pub(super) fn take_in(&mut self, glyph: &GpuGlyph) {
        let top = i32::from((glyph.offset >> 16) as i16);
        let height = (glyph.size >> 16) as i32;
        self.above = self.above.max(-top);
        self.below = self.below.max(top + height);
    }
}

/// The parts of an `extent` image that show the `lines` marked in a pane drawn with
/// `constants`, the whole width of the image for each: glyphs reach past their cells.
pub(super) fn changed_rects(
    lines: impl Iterator<Item = bool>,
    constants: &Constants,
    reach: Reach,
    extent: vk::Extent2D,
) -> Vec<vk::RectLayerKHR> {
    let mut rects: Vec<vk::RectLayerKHR> = Vec::new();
    let mut add = |line: i32| {
        let row = constants.origin_y + line * constants.cell_height;
        let top = (row - reach.above).clamp(0, extent.height as i32);
        let below = reach.below.max(constants.cell_height);
        let bottom = (row + below).clamp(0, extent.height as i32);
        if bottom <= top {
            return;
        }
        if let Some(last) = rects.last_mut()
            && last.offset.y + last.extent.height as i32 >= top
        {
            last.extent.height = (bottom - last.offset.y) as u32;
            return;
        }
        rects.push(vk::RectLayerKHR {
            offset: vk::Offset2D { x: 0, y: top },
            extent: vk::Extent2D {
                width: extent.width,
                height: (bottom - top) as u32,
            },
            layer: 0,
        });
    };
    for (line, changed) in lines.enumerate() {
        if changed {
            add(line as i32);
        }
    }
    rects
}

pub(super) fn top_band_change_rect(
    before: Constants,
    after: Constants,
    extent: vk::Extent2D,
) -> Option<vk::RectLayerKHR> {
    if before.top_clip_y.to_bits() == after.top_clip_y.to_bits()
        && before.top_alpha.to_bits() == after.top_alpha.to_bits()
    {
        return None;
    }
    let top_h = (before.top_clip_y.max(after.top_clip_y).ceil() as u32).min(extent.height);
    (top_h > 0).then_some(vk::RectLayerKHR {
        offset: vk::Offset2D { x: 0, y: 0 },
        extent: vk::Extent2D {
            width: extent.width,
            height: top_h,
        },
        layer: 0,
    })
}

/// A pane's `area` as the part of an `extent` image it shows on.
fn area_rect(area: vk::Rect2D, extent: vk::Extent2D) -> vk::RectLayerKHR {
    let x = area.offset.x.clamp(0, extent.width as i32);
    let y = area.offset.y.clamp(0, extent.height as i32);
    vk::RectLayerKHR {
        offset: vk::Offset2D { x, y },
        extent: vk::Extent2D {
            width: area.extent.width.min(extent.width - x as u32),
            height: area.extent.height.min(extent.height - y as u32),
        },
        layer: 0,
    }
}

impl Renderer {
    /// Takes the rows the panes sent into their mirrors, forgetting the panes not drawn
    /// now.
    pub(super) fn take_in(&mut self, panes: &mut [PaneJob]) {
        let copies = self.cells.len();
        self.mirrors
            .retain(|terminal, _| panes.iter().any(|pane| pane.terminal == *terminal));
        for pane in panes {
            let mirror = self.mirrors.entry(pane.terminal).or_insert_with(|| Mirror {
                columns: 0,
                lines: 0,
                cells: Vec::new(),
                stale: vec![Vec::new(); copies],
                changed: Vec::new(),
                presented: None,
            });
            if (mirror.columns, mirror.lines) != (pane.columns, pane.lines) {
                mirror.columns = pane.columns;
                mirror.lines = pane.lines;
                mirror.cells = vec![GpuCell::default(); pane.columns * pane.lines];
                mirror.stale = vec![vec![true; pane.lines]; copies];
                mirror.changed = vec![true; pane.lines];
                mirror.presented = None;
            }
            let row_lines = std::mem::take(&mut pane.row_lines);
            let row_cells = std::mem::take(&mut pane.row_cells);
            let cols = mirror.columns;
            for (index, line) in row_lines.into_iter().enumerate() {
                let Some(row) = row_cells.get(index * cols..(index + 1) * cols) else {
                    break;
                };
                let start = line * cols;
                let Some(cells) = mirror.cells.get_mut(start..start + cols) else {
                    continue;
                };
                cells.copy_from_slice(row);
                for stale in &mut mirror.stale {
                    stale[line] = true;
                }
                mirror.changed[line] = true;
            }
        }
    }

    /// What `job`, drawn in `extent` of an image, changes from the last frame on the
    /// surface, for the compositor to compose only that; none when it may be anything.
    /// Empty when the frame would look the same.
    pub fn changes(&self, job: &Job, extent: vk::Extent2D) -> Option<Vec<vk::RectLayerKHR>> {
        let presented = self.presented.as_ref()?;
        let same = presented.extent == extent
            && presented.generation == job.generation
            && presented.background == job.background.map(f32::to_bits)
            && presented.under == job.under
            && presented.quads == job.quads
            && presented
                .panes
                .iter()
                .copied()
                .eq(job.panes.iter().map(|pane| pane.terminal));
        if !same {
            return None;
        }
        let mut rects = Vec::new();
        for pane in &job.panes {
            let mirror = self.mirrors.get(&pane.terminal)?;
            let before = mirror.presented?;
            let at_rest = before.origin_y == pane.constants.origin_y;
            if before
                .without_cursor()
                .without_origin_y()
                .without_top_band()
                != pane
                    .constants
                    .without_cursor()
                    .without_origin_y()
                    .without_top_band()
            {
                return None;
            }
            if let Some(band) = top_band_change_rect(before, pane.constants, extent) {
                rects.push(band);
            }
            if pane.moving || !at_rest {
                rects.push(area_rect(pane.area, extent));
                continue;
            }
            let moved = before.cursor() != pane.constants.cursor();
            let lines = mirror.changed[..pane.drawn]
                .iter()
                .enumerate()
                .map(|(line, &changed)| {
                    let line = line as i32;
                    changed
                        || (moved
                            && (line == before.cursor_line || line == pane.constants.cursor_line))
                });
            rects.extend(changed_rects(lines, &pane.constants, self.reach, extent));
        }
        Some(rects)
    }

    /// `job` went to the surface in `extent` of an image.
    pub fn presented(&mut self, job: &mut Job, extent: vk::Extent2D) {
        for pane in &job.panes {
            if let Some(mirror) = self.mirrors.get_mut(&pane.terminal) {
                mirror.changed.fill(false);
                mirror.presented = Some(pane.constants);
            }
        }
        self.presented = Some(Presented {
            extent,
            generation: job.generation,
            background: job.background.map(f32::to_bits),
            quads: std::mem::take(&mut job.quads),
            under: job.under,
            panes: job.panes.iter().map(|pane| pane.terminal).collect(),
        });
    }

    /// The surface takes images of another swapchain from now on.
    pub fn forget_presented(&mut self) {
        self.presented = None;
    }
}
