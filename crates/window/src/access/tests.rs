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
