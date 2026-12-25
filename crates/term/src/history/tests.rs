use super::*;
use crate::style::Color;

fn row(text: &str, columns: usize, wrapped: bool) -> Row {
    let mut row = Row::new(columns, Style::default());
    let mut column = 0;
    for c in text.chars() {
        if c == '日' {
            let wide = Style {
                flags: Flags::WIDE,
                ..Style::default()
            };
            row.set(column, Cell { c, style: wide });
            let spacer = Style {
                flags: Flags::SPACER,
                ..Style::default()
            };
            row.set(column + 1, Cell::blank(spacer));
            column += 2;
        } else {
            row.set(
                column,
                Cell {
                    c,
                    style: Style::default(),
                },
            );
            column += 1;
        }
    }
    row.wrapped = wrapped;
    row
}

fn texts(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            row.cells
                .iter()
                .filter(|cell| !cell.style.flags.contains(Flags::SPACER))
                .map(|cell| cell.c)
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

#[test]
fn wrapped_rows_join_into_one_line() {
    let mut history = History::new(4, 100);
    history.push(&row("abcd", 4, true));
    history.push(&row("ef", 4, false));
    history.push(&row("gh", 4, false));
    assert_eq!(history.len(), 2);
    assert_eq!(history.line(0).width(), 6);
    assert_eq!(history.rows(), 3);
    assert_eq!(
        texts(&history.line(0).wrap(3, Style::default())),
        ["abc", "def"]
    );
    assert_eq!(
        texts(&history.line(0).wrap(8, Style::default())),
        ["abcdef"]
    );
}

#[test]
fn wide_characters_and_marks_survive_wrapping() {
    let mut line = Line::default();
    let mut marked = row("a日b", 5, false);
    marked.add_mark(3, '\u{301}');
    line.append(&marked);
    let rows = line.wrap(2, Style::default());
    assert_eq!(texts(&rows), ["a", "日", "b"]);
    assert!(rows[0].cells[1].style.flags.contains(Flags::SPACER));
    assert_eq!(rows[2].text(0), Text::Cluster("b\u{301}"));
    let mut again = Line::default();
    for row in &rows {
        again.append(row);
    }
    assert_eq!(again, line);
}

#[test]
fn some_rows_of_a_line_are_the_same_as_when_all_are_made() {
    let red = Style {
        fg: Color::indexed(1),
        ..Style::default()
    };
    let mut styled = row("abcdefghijkl", 12, true);
    for cell in &mut styled.cells[3..8] {
        cell.style = red;
    }
    let mut marked = row("ab", 12, true);
    marked.add_mark(1, '\u{301}');
    for (name, rows) in [
        ("plain", vec![row("abcdefghijklmnopqrstuvwxyz", 40, false)]),
        ("runs", vec![styled.clone(), styled]),
        ("wide", vec![row("a日b日日c日日日日d", 40, false)]),
        ("marks", vec![marked, row("cd", 12, false)]),
        ("non-ASCII", vec![row("éèêëāăą", 12, false)]),
        ("empty", vec![row("", 12, false)]),
    ] {
        let mut line = Line {
            prompt: true,
            ..Line::default()
        };
        for row in &rows {
            line.append(row);
        }
        for columns in 1..14 {
            let all = line.wrap(columns, Style::default());
            let starts = line.row_starts(columns);
            let same = |one: &Row, other: &Row| {
                assert_eq!(one.cells, other.cells, "{name} at {columns}");
                assert_eq!(one.wrapped, other.wrapped, "{name} at {columns}");
                assert_eq!(one.prompt, other.prompt, "{name} at {columns}");
                assert!(one.is_consistent());
                for column in 0..one.len() {
                    assert_eq!(one.text(column), other.text(column), "{name} at {columns}");
                }
            };
            for first in 0..all.len() {
                for count in 1..=all.len() - first {
                    let some = line.wrap_rows(columns, Style::default(), first..first + count);
                    assert_eq!(some.len(), count, "{name} at {columns}: {first}, {count}");
                    for (one, other) in some.iter().zip(&all[first..]) {
                        same(one, other);
                    }
                    assert_eq!(
                        line.row_starts_in(columns, first..first + count),
                        starts[first..first + count],
                        "{name} at {columns}"
                    );
                }
            }
        }
    }
}

#[test]
fn some_cells_of_a_line_are_the_same_as_when_all_are_read() {
    let mut marked = row("ae", 12, false);
    marked.add_mark(1, '\u{301}');
    for rows in [
        vec![row("abcdefghij", 12, false)],
        vec![row("a日b日日c", 40, false)],
        vec![marked],
        vec![row("éèêëā", 12, false)],
        vec![row("", 12, false)],
    ] {
        let mut line = Line::default();
        for row in &rows {
            line.append(row);
        }
        let all = line.cells();
        for start in 0..=all.len() + 1 {
            for end in start..=all.len() + 2 {
                let expected = all.get(start..end.min(all.len())).unwrap_or_default();
                assert_eq!(line.cells_in(start..end), expected, "{start}..{end}");
            }
        }
    }
}

#[test]
fn styles_are_kept_as_runs() {
    let mut styled = row("abcd", 4, false);
    let red = Style {
        fg: Color::indexed(1),
        ..Style::default()
    };
    styled.cells[1].style = red;
    styled.cells[2].style = red;
    let mut line = Line::default();
    line.append(&styled);
    assert_eq!(line.runs().count(), 3);
    let rows = line.wrap(4, Style::default());
    assert_eq!(rows[0].cells[2].style, red);
    assert_eq!(rows[0].cells[3].style, Style::default());
}

#[test]
fn a_line_of_one_style_holds_nothing_beside_its_text() {
    let mut line = Line::default();
    line.append(&row("plain text", 40, false));
    assert!(line.rest.is_none());
    assert!(size_of::<Line>() <= 64);
}

#[test]
fn the_oldest_lines_go_past_the_limit() {
    let mut history = History::new(4, 3);
    for text in ["a", "b", "c", "d"] {
        history.push(&row(text, 4, false));
    }
    assert_eq!(history.len(), 3);
    assert_eq!(history.serial(0), 1);
    assert_eq!(history.index_of(0), None);
    assert_eq!(history.index_of(3), Some(2));
}

#[test]
fn a_line_that_never_ends_keeps_to_the_limit() {
    let mut history = History::new(4, 3);
    for _ in 0..10 {
        history.push(&row("abcd", 4, true));
        assert!(history.rows() <= 3, "{} rows", history.rows());
    }
    assert_eq!(history.line(history.len() - 1).width(), 4);
}

#[test]
fn rows_joined_to_a_line_are_counted_as_its_wrapping_makes_them() {
    let output = "日a日日日日bc日日日日日日日日日日d\r\n\
                  abcdefghijklmnopqrstuvwxyz\x1b[K\r\nabc\x1b[2K\r\n日日日日日\r\n";
    for columns in 2..9 {
        let mut term = crate::Term::new(columns, 2, crate::Options::default());
        term.advance(output.repeat(3).as_bytes());
        let history = term.history();
        let laid_out: usize = history.lines().map(|line| line.rows(columns)).sum();
        assert_eq!(history.rows(), laid_out, "at {columns} columns");
    }
}

#[test]
fn a_line_with_shorter_rows_is_counted_as_it_wraps_in_the_history() {
    // Each wide character that does not fit leaves a row one cell short, so the rows
    // after it take up room in those before when wrapped again.
    let mut term = crate::Term::new(3, 1, crate::Options::default());
    term.advance("ab日\rab日日".as_bytes());
    let history = term.history();
    let laid_out: usize = history.lines().map(|line| line.rows(3)).sum();
    assert_eq!(history.rows(), laid_out);
}

#[test]
fn rows_are_counted_as_wrapping_makes_them() {
    for text in [
        "",
        "abc",
        "日日日",
        "a日b日日c",
        "ab日日日日日d",
        "日a日a日a日a",
    ] {
        let mut line = Line::default();
        line.append(&row(text, 40, false));
        for columns in 1..12 {
            let rows = line.wrap(columns, Style::default());
            assert_eq!(line.rows(columns), rows.len(), "{text} at {columns}");
            // One column wide, wide characters are left out of the rows.
            if columns == 1 {
                continue;
            }
            let mut again = Line::default();
            let mut starts = Vec::new();
            for row in &rows {
                starts.push(again.width());
                again.append(row);
            }
            assert_eq!(line.row_starts(columns), starts, "{text} at {columns}");
        }
    }
}

#[test]
fn a_narrower_width_counts_more_rows() {
    let mut history = History::new(10, 100);
    history.push(&row("abcdefgh", 10, false));
    assert_eq!(history.rows(), 1);
    history.set_columns(3);
    assert_eq!(history.rows(), 3);
}
