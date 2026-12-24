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
mod tests {
    use caret_protocol::{Cell, CellFlags, GlyphText, Point, Row};

    use super::*;

    /// Every glyph at one entry, none joined.
    struct Fixed(u32);

    impl Glyphs for Fixed {
        fn index(&mut self, _glyph: &Glyph) -> u32 {
            self.0
        }

        fn ligatures(&mut self, _run: &str, _style: u8) -> Option<Rc<[u8]>> {
            None
        }
    }

    /// Letters at entry 1 and joined symbols at 9, with a run that starts `->` joining
    /// those two.
    struct Arrows;

    impl Glyphs for Arrows {
        fn index(&mut self, glyph: &Glyph) -> u32 {
            match glyph.text {
                GlyphText::Cluster(_) => 9,
                GlyphText::Char(_) => 1,
            }
        }

        fn ligatures(&mut self, run: &str, _style: u8) -> Option<Rc<[u8]>> {
            let mut parts = vec![1; run.len()];
            if run.starts_with("->") {
                parts.splice(0..2, [2]);
            }
            Some(parts.into())
        }
    }

    fn frame(rows: Vec<Row>, selection: Option<Selection>) -> Frame {
        Frame {
            columns: 4,
            lines: 3,
            rows,
            selection,
            background: Rgb::from_u32(0x101010),
            ..Frame::default()
        }
    }

    fn row(line: u16, text: &str) -> Row {
        Row {
            line,
            cells: text
                .chars()
                .enumerate()
                .map(|(column, c)| Cell {
                    column: column as u16,
                    glyph: Some(Glyph {
                        text: GlyphText::Char(c),
                        style: 0,
                        wide: false,
                    }),
                    fg: Rgb::from_u32(0xffffff),
                    bg: Rgb::from_u32(0x101010),
                    underline: Rgb::from_u32(0xffffff),
                    flags: CellFlags::empty(),
                })
                .collect(),
        }
    }

    #[test]
    fn rows_sent_replace_theirs_and_are_stale_until_taken() {
        let mut grid = Grid::default();
        grid.apply(frame(vec![row(0, "ab"), row(1, "c")], None), Fixed(7));
        assert_eq!(grid.take_stale(), [0, 1, 2, 3]);
        assert_eq!(grid.take_stale(), Vec::<usize>::new());
        grid.apply(frame(vec![row(1, "")], None), Fixed(7));
        assert_eq!(grid.cells[4], GpuCell::default());
        assert_eq!(grid.cells[0].glyph, 7);
        assert_eq!(grid.cells[0].flags & HAS_BACKGROUND, 0);
        assert_eq!(grid.take_stale(), [1]);
    }

    #[test]
    fn what_is_on_the_row_under_the_view_is_not_in_view() {
        let mut grid = Grid::default();
        let mut under = frame(Vec::new(), None);
        under.cursor = Some(Cursor {
            point: Point { line: 3, column: 1 },
            shape: CursorShape::Block,
            wide: false,
        });
        under.selection = Some(Selection {
            start: Point { line: 2, column: 1 },
            end: Point { line: 3, column: 0 },
            block: false,
        });
        grid.apply(under.clone(), Fixed(1));
        assert_eq!(grid.cursor_in_view(), None);
        assert!(grid.cursor.is_some(), "it still draws as the view moves");
        assert_eq!(grid.selection(), Some(((2, 1), (2, 3))));
        under.selection = Some(Selection {
            start: Point { line: 3, column: 0 },
            end: Point { line: 3, column: 2 },
            block: false,
        });
        grid.apply(under, Fixed(1));
        assert_eq!(grid.selection(), None);
    }

    #[test]
    fn a_selection_marks_its_cells_and_leaves_them_when_it_goes() {
        let mut grid = Grid::default();
        let selection = Selection {
            start: Point { line: 0, column: 2 },
            end: Point { line: 1, column: 0 },
            block: false,
        };
        grid.apply(
            frame(vec![row(0, "abcd"), row(1, "efgh")], Some(selection)),
            Fixed(1),
        );
        let selected: Vec<bool> = grid.cells[..12]
            .iter()
            .map(|cell| cell.flags & SELECTED != 0)
            .collect();
        assert_eq!(
            selected,
            [
                false, false, true, true, true, false, false, false, false, false, false, false
            ]
        );
        grid.take_stale();
        grid.apply(frame(Vec::new(), None), Fixed(1));
        assert!(grid.cells.iter().all(|cell| cell.flags & SELECTED == 0));
        assert_eq!(grid.take_stale(), [0, 1]);
    }

    #[test]
    fn symbols_the_font_joins_are_drawn_from_their_first_cell_but_under_a_block_cursor() {
        let glyphs =
            |grid: &Grid| -> Vec<u32> { grid.cells.iter().map(|cell| cell.glyph).collect() };
        let mut grid = Grid::default();
        grid.apply(frame(vec![row(0, "a->"), row(1, "->!-")], None), Arrows);
        assert_eq!(glyphs(&grid)[..8], [1, 9, 0, 0, 9, 0, 1, 1]);
        let mut on_arrow = frame(Vec::new(), None);
        on_arrow.cursor = Some(Cursor {
            point: Point { line: 0, column: 2 },
            shape: CursorShape::Block,
            wide: false,
        });
        grid.apply(on_arrow, Arrows);
        assert_eq!(glyphs(&grid)[..4], [1, 1, 1, 0]);
        grid.apply(frame(Vec::new(), None), Arrows);
        assert_eq!(glyphs(&grid)[..4], [1, 9, 0, 0]);
    }

    #[test]
    fn rows_above_prepend_without_shifting_viewport_characters_or_selection() {
        let mut grid = Grid::default();
        grid.set_above(2);
        let selection = Selection {
            start: Point { line: 0, column: 0 },
            end: Point { line: 0, column: 1 },
            block: false,
        };
        // lines = 3 => row_below = 3, above k=0 => line 4 (nearest row 0), k=1 => line 5.
        grid.apply(
            frame(
                vec![row(0, "vp0"), row(4, "ab0"), row(5, "ab1")],
                Some(selection),
            ),
            Fixed(1),
        );
        // Grid order: [row 0: ab1, row 1: ab0, row 2: vp0, ...].
        assert_eq!(grid.cells[0].glyph, 1);
        assert_eq!(grid.cells[4].glyph, 1);
        assert_eq!(grid.cells[8].glyph, 1);
        // Selection applies only to viewport line 0 (grid row 2), never to rows_above.
        assert_eq!(grid.cells[0].flags & SELECTED, 0);
        assert_eq!(grid.cells[4].flags & SELECTED, 0);
        assert_ne!(grid.cells[8].flags & SELECTED, 0);
        assert_ne!(grid.cells[9].flags & SELECTED, 0);
        assert_eq!(grid.cells[10].flags & SELECTED, 0);
        // Screen reader characters remain viewport-indexed.
        let text: String = grid.characters(0).into_iter().map(|ch| ch.text).collect();
        assert_eq!(text, "vp0");

        // Changing above preserves viewport and overlapping scrollback rows.
        grid.set_above(1);
        assert_eq!(grid.cells[0].glyph, 1);
        assert_eq!(grid.cells[4].glyph, 1);
        let text: String = grid.characters(0).into_iter().map(|ch| ch.text).collect();
        assert_eq!(text, "vp0");
    }
}
