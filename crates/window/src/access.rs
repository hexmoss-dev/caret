//! What screen readers are told of the terminal: its rows as text, with the selection, or
//! the cursor as the caret where nothing is selected. The toolkit tells them of the rest
//! of the window.

use meridian_toolkit::{AccessibleTerminal, AccessibleTextPosition, AccessibleTextRun};

/// The characters a text run holds at most: its characters' lengths are bytes.
const RUN: usize = 255;

/// A character of a row: its text, which may carry marks, the column it starts in and
/// the columns it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub text: String,
    pub column: u16,
    pub cells: u16,
}

/// The terminal as it is drawn: its rows, the cursor and the selection in cells, where
/// its cells start and how big a cell is, in logical pixels from the terminal's corner.
#[derive(Debug, Default, PartialEq)]
pub struct Terminal {
    pub rows: Vec<Vec<Character>>,
    pub cursor: Option<(u16, u16)>,
    /// The first and the last cell selected, as line and column.
    pub selection: Option<((u16, u16), (u16, u16))>,
    pub origin: (f32, f32),
    pub cell: (f32, f32),
}

/// `terminal` as the toolkit tells it, named `name`.
pub fn described(terminal: &Terminal, name: Option<String>) -> AccessibleTerminal {
    let mut runs = Vec::new();
    // Each line's runs, by the run's index and the column it starts at.
    let mut starts: Vec<Vec<(u16, usize)>> = Vec::new();
    let last = terminal.rows.len().saturating_sub(1);
    for (line, row) in terminal.rows.iter().enumerate() {
        // The caret goes on the cell the cursor is on, which may be past the text.
        let reach = terminal
            .cursor
            .filter(|&(cursor_line, _)| usize::from(cursor_line) == line)
            .map_or(0, |(_, column)| column + 1);
        let row = filled(row, reach);
        let chunks: Vec<&[Character]> = if row.is_empty() {
            vec![&[]]
        } else {
            row.chunks(RUN).collect()
        };
        let mut line_starts = Vec::new();
        for (part, chunk) in chunks.iter().enumerate() {
            let ends_line = part == chunks.len() - 1 && line < last;
            let top = terminal.origin.1 + line as f32 * terminal.cell.1;
            line_starts.push((
                chunk.first().map_or(0, |character| character.column),
                runs.len(),
            ));
            runs.push(run(
                chunk,
                ends_line,
                (terminal.origin.0, top),
                terminal.cell,
            ));
        }
        starts.push(line_starts);
    }
    let place = |(line, column): (u16, u16)| -> Option<AccessibleTextPosition> {
        let row = terminal.rows.get(usize::from(line))?;
        let line_starts = starts.get(usize::from(line))?;
        let row = filled(row, column + 1);
        let at = row
            .iter()
            .position(|character| character.column + character.cells > column)
            .unwrap_or(row.len());
        let part = at / RUN;
        let run_index = line_starts.get(part).or(line_starts.last())?.1;
        Some(AccessibleTextPosition {
            run_index,
            character_index: at - part * RUN,
        })
    };
    let selection = match (terminal.selection, terminal.cursor) {
        (Some((first, last)), _) => place(first).zip(place((last.0, last.1 + 1))),
        (None, Some(cursor)) => place(cursor).zip(place(cursor)),
        (None, None) => None,
    };
    let mut terminal_view = match name {
        Some(name) => AccessibleTerminal::new(name),
        None => AccessibleTerminal::default(),
    }
    .runs(runs);
    if let Some((anchor, focus)) = selection {
        terminal_view = terminal_view.selection(anchor, focus);
    }
    terminal_view
}

/// `row` with a blank for each cell between its characters and up to `columns`, which
/// read as the spaces they show.
fn filled(row: &[Character], columns: u16) -> Vec<Character> {
    let mut filled = Vec::with_capacity(row.len());
    let mut end = 0;
    let blank = |column| Character {
        text: " ".to_owned(),
        column,
        cells: 1,
    };
    for character in row {
        filled.extend((end..character.column).map(blank));
        end = character.column + character.cells;
        filled.push(character.clone());
    }
    filled.extend((end..columns).map(blank));
    filled
}

/// A run of `characters`, ending with the line's break if `ends_line`, its line's top
/// left corner at `origin`.
fn run(
    characters: &[Character],
    ends_line: bool,
    origin: (f32, f32),
    (cell_width, cell_height): (f32, f32),
) -> AccessibleTextRun {
    let mut text = String::new();
    let mut lengths = Vec::new();
    let mut positions = Vec::new();
    let mut widths = Vec::new();
    let start = characters.first().map_or(0, |character| character.column);
    for character in characters {
        text.push_str(&character.text);
        lengths.push(u8::try_from(character.text.len()).unwrap_or(u8::MAX));
        positions.push(f32::from(character.column - start) * cell_width);
        widths.push(f32::from(character.cells) * cell_width);
    }
    let width = widths.iter().sum::<f32>();
    if ends_line {
        text.push('\n');
        lengths.push(1);
        positions.push(width);
        widths.push(0.0);
    }
    AccessibleTextRun::new(
        text,
        [
            origin.0 + f32::from(start) * cell_width,
            origin.1,
            width,
            cell_height,
        ],
        lengths,
        positions,
        widths,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(text: &str) -> Vec<Character> {
        text.chars()
            .enumerate()
            .filter(|(_, c)| *c != ' ')
            .map(|(column, c)| Character {
                text: c.to_string(),
                column: column as u16,
                cells: 1,
            })
            .collect()
    }

    fn terminal(rows: &[&str], cursor: (u16, u16)) -> Terminal {
        Terminal {
            rows: rows.iter().map(|text| row(text)).collect(),
            cursor: Some(cursor),
            cell: (8.0, 16.0),
            ..Terminal::default()
        }
    }

    #[test]
    fn each_row_is_a_line_of_text_with_the_caret_at_the_cursor() {
        let told = described(&terminal(&["$ ls  -l", "a"], (1, 3)), None);
        // The gap between letters reads as the spaces it shows.
        assert_eq!(told.runs[0].text, "$ ls  -l\n");
        assert_eq!(told.runs[1].text, "a   ");
        let bounds = [0.0, 16.0, 32.0, 16.0];
        assert!(
            told.runs[1]
                .bounds
                .iter()
                .zip(bounds)
                .all(|(told, bound)| (told - bound).abs() < f32::EPSILON),
            "{:?}",
            told.runs[1].bounds
        );
        let (anchor, focus) = told.selection.expect("a caret");
        assert_eq!((focus.run_index, focus.character_index), (1, 3));
        assert_eq!(
            (anchor.run_index, anchor.character_index),
            (focus.run_index, focus.character_index)
        );
    }

    #[test]
    fn a_selection_runs_from_its_first_cell_to_after_its_last() {
        let mut shown = terminal(&["one two"], (0, 0));
        shown.selection = Some(((0, 4), (0, 6)));
        let (anchor, focus) = described(&shown, None).selection.expect("a selection");
        assert_eq!(anchor.character_index, 4);
        assert_eq!(focus.character_index, 7);
    }

    #[test]
    fn a_row_wider_than_a_run_takes_several() {
        let wide = "x".repeat(300);
        let told = described(&terminal(&[&wide], (0, 299)), Some("zsh".to_owned()));
        assert_eq!(told.name.as_deref(), Some("zsh"));
        assert_eq!(told.runs[0].text.len(), RUN);
        let (_, focus) = told.selection.expect("a caret");
        assert_eq!(focus.run_index, 1);
        assert_eq!(focus.character_index, 299 - RUN);
    }
}
