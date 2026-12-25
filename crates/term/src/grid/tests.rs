use super::*;

fn row(text: &str) -> Row {
    let mut row = Row::new(text.chars().count(), Style::default());
    for (column, c) in text.chars().enumerate() {
        row.set(
            column,
            Cell {
                c,
                style: Style::default(),
            },
        );
    }
    row
}

fn text(row: &Row) -> String {
    row.cells.iter().map(|cell| cell.c).collect()
}

#[test]
fn a_row_keeps_its_stamp_until_it_changes() {
    let mut grid = Grid::new(3, 3);
    let stamps = |grid: &Grid| -> Vec<u64> { grid.rows().iter().map(Row::stamp).collect() };
    let before = stamps(&grid);
    assert!(before.iter().all(|&stamp| stamp != 0));
    let _ = grid.row(1);
    assert_eq!(stamps(&grid), before);
    grid.row_mut(1);
    let after = stamps(&grid);
    assert_eq!((after[0], after[2]), (before[0], before[2]));
    assert_ne!(after[1], before[1]);

    grid.scroll_up(0, 2, 1, Style::default(), |_| {});
    let scrolled = stamps(&grid);
    assert_eq!(scrolled[..2], [after[1], after[2]]);
    assert!(!after.contains(&scrolled[2]));
    grid.scroll_down(0, 2, 1, Style::default());
    let back = stamps(&grid);
    assert_eq!(back[1..], scrolled[..2]);
    assert!(!scrolled.contains(&back[0]));
}

#[test]
fn no_two_grids_share_a_stamp() {
    let (one, other) = (Grid::new(3, 3), Grid::new(3, 3));
    let stamps: std::collections::HashSet<u64> = one
        .rows()
        .iter()
        .chain(other.rows())
        .map(Row::stamp)
        .collect();
    assert_eq!(stamps.len(), 6);
}

#[test]
fn inserting_and_deleting_moves_the_rest() {
    let mut line = row("abcdef");
    line.insert(1, 2, Style::default());
    assert_eq!(text(&line), "a  bcd");
    line.delete(0, 3, Style::default());
    assert_eq!(text(&line), "bcd   ");
}

#[test]
fn clearing_half_a_wide_character_clears_it_whole() {
    let mut line = row("a  b");
    let wide = Style {
        flags: Flags::WIDE,
        ..Style::default()
    };
    let spacer = Style {
        flags: Flags::SPACER,
        ..Style::default()
    };
    line.set(
        1,
        Cell {
            c: '日',
            style: wide,
        },
    );
    line.set(
        2,
        Cell {
            c: ' ',
            style: spacer,
        },
    );
    line.clear(2, 3, Style::default());
    assert_eq!(text(&line), "a  b");
    assert!(line.cells.iter().all(|cell| cell.style == Style::default()));
}

#[test]
fn marks_join_their_cell_and_move_with_it() {
    let mut line = row("ae  ");
    line.add_mark(1, '\u{301}');
    assert_eq!(line.text(1), Text::Cluster("e\u{301}"));
    line.insert(0, 1, Style::default());
    assert_eq!(line.text(2), Text::Cluster("e\u{301}"));
    assert_eq!(line.text(1), Text::Char('a'));
    line.delete(0, 3, Style::default());
    assert_eq!(line.text(0), Text::Char(' '));
    assert_eq!(line.clusters, [] as [(u16, Box<str>); 0]);
}

#[test]
fn scrolling_up_hands_back_the_rows_it_moves_off() {
    let mut grid = Grid::new(3, 3);
    for (line, c) in ['a', 'b', 'c'].into_iter().enumerate() {
        grid.row_mut(line).set(
            0,
            Cell {
                c,
                style: Style::default(),
            },
        );
    }
    let mut gone = Vec::new();
    grid.scroll_up(0, 2, 1, Style::default(), |row| gone.push(row.cells[0].c));
    assert_eq!(gone, ['a']);
    assert_eq!(grid.row(0).cells[0].c, 'b');
    assert_eq!(grid.row(2).cells[0].c, ' ');
}
