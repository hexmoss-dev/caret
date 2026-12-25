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
    let glyphs = |grid: &Grid| -> Vec<u32> { grid.cells.iter().map(|cell| cell.glyph).collect() };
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
