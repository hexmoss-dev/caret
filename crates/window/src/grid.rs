//! The terminal's screen as the GPU draws it: the rows the server sent, turned into
//! cells of one size that index the glyph atlas, and which rows each copy on the GPU
//! still lacks.

use std::rc::Rc;

use caret_protocol::{
    Cell, Cursor, CursorShape, Frame, Glyph, GlyphText, Hovered, Mode, Rgb, Selection,
};

/// One cell as the shaders read it.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuCell {
    /// The atlas entry plus one; zero for none.
    pub glyph: u32,
    /// Colours as 0xRRGGBB.
    pub fg: u32,
    pub bg: u32,
    pub underline: u32,
    /// [`CellFlags`] in the low half, then [`HAS_BACKGROUND`] and [`SELECTED`].
    pub flags: u32,
}

/// The cell has a background of its own, not the terminal's.
pub const HAS_BACKGROUND: u32 = 1 << 16;
pub const SELECTED: u32 = 1 << 17;

/// Where the cells' glyphs are looked up.
pub trait Glyphs {
    /// The atlas entry of `glyph` plus one; zero for none.
    fn index(&mut self, glyph: &Glyph) -> u32;

    /// How a run of ASCII symbols of `style` divides into glyphs, as the lengths of its
    /// parts; none to keep each symbol its own.
    fn ligatures(&mut self, run: &str, style: u8) -> Option<Rc<[u8]>>;
}

impl<G: Glyphs> Glyphs for &mut G {
    fn index(&mut self, glyph: &Glyph) -> u32 {
        (**self).index(glyph)
    }

    fn ligatures(&mut self, run: &str, style: u8) -> Option<Rc<[u8]>> {
        (**self).ligatures(run, style)
    }
}

/// Glyphs left for later, for the cells of a tab out of sight: they are looked up when
/// it is shown.
pub struct Unresolved;

impl Glyphs for Unresolved {
    fn index(&mut self, _glyph: &Glyph) -> u32 {
        0
    }

    fn ligatures(&mut self, _run: &str, _style: u8) -> Option<Rc<[u8]>> {
        None
    }
}

pub fn packed(color: Rgb) -> u32 {
    (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b)
}

#[derive(Default)]
pub struct Grid {
    pub columns: usize,
    pub lines: usize,
    /// Scrollback rows prepended above viewport line 0 for under-toolbar glass rendering.
    pub above: usize,
    received_above: bool,
    pub cells: Vec<GpuCell>,
    pub cursor: Option<Cursor>,
    pub cursor_blinks: bool,
    pub background: Rgb,
    pub cursor_color: Rgb,
    pub mode: Mode,
    /// Rows of history above the screen, and how far up into it the view is.
    pub history: u32,
    pub offset: u32,
    /// The link under the pointer.
    pub hovered: Option<Hovered>,
    selection: Option<Selection>,
    /// Each line's cells as the server sent them, to resolve again when the atlas is, and
    /// one line more: the row under a view scrolled up.
    rows: Vec<Vec<Cell>>,
    /// The rows changed since they were last taken to be drawn.
    stale: Vec<bool>,
}

impl Grid {
    /// A grid with nothing in it yet. It is drawn until the terminal's first frame comes,
    /// so it has to be of the colour that frame will be.
    pub fn empty(background: Rgb) -> Self {
        Self {
            background,
            ..Self::default()
        }
    }

    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub fn has_output_above(&self) -> bool {
        if self.above > 0 && self.received_above {
            self.rows.iter().take(self.above).any(|row| !row.is_empty())
        } else {
            self.history > self.offset
        }
    }

    /// The characters of `line` as a screen reader reads them, left to right.
    pub fn characters(&self, line: usize) -> Vec<crate::access::Character> {
        let Some(row) = self.rows.get(self.above + line) else {
            return Vec::new();
        };
        row.iter()
            .filter_map(|cell| {
                let glyph = cell.glyph.as_ref()?;
                let text = match &glyph.text {
                    GlyphText::Char(c) => c.to_string(),
                    GlyphText::Cluster(text) => text.to_string(),
                };
                Some(crate::access::Character {
                    text,
                    column: cell.column,
                    cells: if glyph.wide { 2 } else { 1 },
                })
            })
            .collect()
    }

    /// The cursor, unless it is on the row under the view.
    pub fn cursor_in_view(&self) -> Option<Cursor> {
        self.cursor
            .filter(|cursor| usize::from(cursor.point.line) < self.lines)
    }

    /// The first and last cell selected in the view, as line and column.
    pub fn selection(&self) -> Option<((u16, u16), (u16, u16))> {
        let selection = self.selection?;
        let lines = u16::try_from(self.lines).ok()?;
        if selection.start.line >= lines {
            return None;
        }
        let end = if selection.end.line < lines {
            (selection.end.line, selection.end.column)
        } else {
            let last_column = u16::try_from(self.columns.saturating_sub(1)).ok()?;
            (lines - 1, last_column)
        };
        Some(((selection.start.line, selection.start.column), end))
    }

    /// Changes how many scrollback rows are prepended above viewport row 0, preserving
    /// existing viewport rows and overlapping scrollback rows.
    pub fn set_above(&mut self, above: usize) {
        if self.above == above {
            return;
        }
        if self.columns == 0 || self.lines == 0 {
            self.above = above;
            return;
        }
        let old_above = self.above;
        let total = above + self.lines + 1;
        let mut new_rows = vec![Vec::new(); total];
        let mut new_cells = vec![GpuCell::default(); self.columns * total];
        let kept_above = old_above.min(above);
        for offset in 0..kept_above {
            let old_idx = old_above - 1 - offset;
            let new_idx = above - 1 - offset;
            new_rows[new_idx] = std::mem::take(&mut self.rows[old_idx]);
            let old_start = old_idx * self.columns;
            let new_start = new_idx * self.columns;
            new_cells[new_start..new_start + self.columns]
                .copy_from_slice(&self.cells[old_start..old_start + self.columns]);
        }
        for line in 0..=self.lines {
            let old_idx = old_above + line;
            let new_idx = above + line;
            if let Some(slot) = self.rows.get_mut(old_idx) {
                new_rows[new_idx] = std::mem::take(slot);
            }
            let old_start = old_idx * self.columns;
            let new_start = new_idx * self.columns;
            if old_start + self.columns <= self.cells.len() {
                new_cells[new_start..new_start + self.columns]
                    .copy_from_slice(&self.cells[old_start..old_start + self.columns]);
            }
        }
        self.above = above;
        if above == 0 {
            self.received_above = false;
        }
        self.rows = new_rows;
        self.cells = new_cells;
        self.stale = vec![true; total];
    }

    /// Takes in what changed, as the server sent it, with `glyphs` giving each glyph's
    /// atlas entry.
    pub fn apply(&mut self, frame: Frame, mut glyphs: impl Glyphs) {
        let (columns, lines) = (usize::from(frame.columns), usize::from(frame.lines));
        let total = self.above + lines + 1;
        if (columns, lines) != (self.columns, self.lines) || self.rows.len() != total {
            self.columns = columns;
            self.lines = lines;
            self.cells = vec![GpuCell::default(); columns * total];
            self.rows = vec![Vec::new(); total];
            self.stale = vec![true; total];
        }
        let old_selection = std::mem::replace(&mut self.selection, frame.selection);
        let old_cursor = std::mem::replace(&mut self.cursor, frame.cursor);
        // Which cells have a background of their own depends on the terminal's.
        let recolored = frame.background != self.background;
        self.background = frame.background;
        for row in frame.rows {
            let line = usize::from(row.line);
            let target = if line <= lines {
                self.above + line
            } else {
                self.received_above = true;
                let offset = line - (lines + 1);
                if offset >= self.above {
                    continue;
                }
                self.above - 1 - offset
            };
            self.rows[target] = row.cells;
            if !recolored {
                self.fill(target, &mut glyphs);
            }
        }
        if recolored {
            self.refill(&mut glyphs);
        }
        if self.selection != old_selection {
            for line in lines_of(old_selection).chain(lines_of(self.selection)) {
                if line <= lines {
                    let target = self.above + line;
                    self.select_line(target);
                    self.mark(target);
                }
            }
        }
        // Symbols under a block cursor are drawn apart from those they join.
        if self.cursor != old_cursor && !recolored {
            let blocks = [old_cursor, self.cursor]
                .into_iter()
                .flatten()
                .filter(|cursor| cursor.shape == CursorShape::Block);
            for cursor in blocks {
                let line = usize::from(cursor.point.line);
                if line <= lines {
                    self.fill(self.above + line, &mut glyphs);
                }
            }
        }
        self.cursor_blinks = frame.cursor_blinks;
        self.cursor_color = frame.cursor_color;
        self.mode = frame.mode;
        self.history = frame.history;
        self.offset = frame.offset;
        self.hovered = frame.hovered;
    }

    /// Resolves every cell again, with `glyphs` giving glyphs' entries in a new atlas.
    pub fn refill(&mut self, mut glyphs: impl Glyphs) {
        for line in 0..self.rows.len() {
            self.fill(line, &mut glyphs);
        }
    }

    /// Makes `line`'s cells from the ones the server sent for it.
    fn fill(&mut self, line: usize, glyphs: &mut impl Glyphs) {
        let columns = self.columns;
        let start = line * columns;
        self.cells[start..start + columns].fill(GpuCell::default());
        for cell in &self.rows[line] {
            let column = usize::from(cell.column);
            if column >= columns {
                continue;
            }
            let has_background = if cell.bg == self.background {
                0
            } else {
                HAS_BACKGROUND
            };
            self.cells[start + column] = GpuCell {
                glyph: cell.glyph.as_ref().map_or(0, |glyph| glyphs.index(glyph)),
                fg: packed(cell.fg),
                bg: packed(cell.bg),
                underline: packed(cell.underline),
                flags: u32::from(cell.flags.0) | has_background,
            };
        }
        self.join(line, glyphs);
        self.select_line(line);
        self.mark(line);
    }

    /// Draws symbols side by side on `line` that the font joins as one glyph, in the
    /// first of their cells.
    fn join(&mut self, line: usize, glyphs: &mut impl Glyphs) {
        let columns = self.columns;
        let row = &self.rows[line];
        let apart = self
            .cursor
            .filter(|cursor| cursor.shape == CursorShape::Block)
            .filter(|cursor| self.above + usize::from(cursor.point.line) == line)
            .map(|cursor| cursor.point.column);
        let symbol = |cell: &Cell| match &cell.glyph {
            Some(Glyph {
                text: GlyphText::Char(c),
                style,
                wide: false,
            }) if c.is_ascii_punctuation()
                && usize::from(cell.column) < columns
                && Some(cell.column) != apart =>
            {
                Some((*c, *style))
            }
            _ => None,
        };
        let mut run = String::new();
        let mut index = 0;
        while index < row.len() {
            let first = &row[index];
            run.clear();
            let Some((c, style)) = symbol(first) else {
                index += 1;
                continue;
            };
            run.push(c);
            // Symbols side by side in one colour and style, which the font may join.
            while let Some(next) = row.get(index + run.len())
                && usize::from(next.column) == usize::from(first.column) + run.len()
                && next.fg == first.fg
                && let Some((c, next_style)) = symbol(next)
                && next_style == style
            {
                run.push(c);
            }
            index += run.len();
            if run.len() < 2 {
                continue;
            }
            let Some(parts) = glyphs.ligatures(&run, style) else {
                continue;
            };
            let mut at = 0;
            for length in parts.iter().map(|&length| usize::from(length)) {
                if length > 1 && at + length <= run.len() {
                    let joined = Glyph {
                        text: GlyphText::Cluster(run[at..at + length].into()),
                        style,
                        wide: false,
                    };
                    let start = line * columns + usize::from(first.column) + at;
                    self.cells[start].glyph = glyphs.index(&joined);
                    for cell in &mut self.cells[start + 1..start + length] {
                        cell.glyph = 0;
                    }
                }
                at += length;
            }
        }
    }

    /// The rows changed since they were last taken, now counted as drawn.
    pub fn take_stale(&mut self) -> Vec<usize> {
        let rows = (0..self.stale.len())
            .filter(|&line| self.stale[line])
            .collect();
        self.stale.fill(false);
        rows
    }

    fn mark(&mut self, line: usize) {
        if let Some(row) = self.stale.get_mut(line) {
            *row = true;
        }
    }

    /// Sets the selected flag on the cells of `line` that the selection covers.
    fn select_line(&mut self, line: usize) {
        let columns = self.columns;
        let row = &mut self.cells[line * columns..(line + 1) * columns];
        let Some(view_line) = line.checked_sub(self.above) else {
            for cell in row.iter_mut() {
                cell.flags &= !SELECTED;
            }
            return;
        };
        for (column, cell) in row.iter_mut().enumerate() {
            let selected = self
                .selection
                .is_some_and(|selection| covers(&selection, view_line, column));
            if selected {
                cell.flags |= SELECTED;
            } else {
                cell.flags &= !SELECTED;
            }
        }
    }
}

/// The lines `selection` reaches.
fn lines_of(selection: Option<Selection>) -> impl Iterator<Item = usize> {
    selection
        .into_iter()
        .flat_map(|selection| usize::from(selection.start.line)..=usize::from(selection.end.line))
}

fn covers(selection: &Selection, line: usize, column: usize) -> bool {
    let (start, end) = (selection.start, selection.end);
    let (first, last) = (usize::from(start.line), usize::from(end.line));
    if line < first || line > last {
        return false;
    }
    let (from, to) = (usize::from(start.column), usize::from(end.column));
    if selection.block {
        return (from.min(to)..=from.max(to)).contains(&column);
    }
    (line > first || column >= from) && (line < last || column <= to)
}

#[cfg(test)]
mod tests;
