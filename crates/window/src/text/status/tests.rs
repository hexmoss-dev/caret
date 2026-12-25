use super::*;

fn hint(key: &str, action: &str) -> [Span; 2] {
    [
        (key.to_owned(), Pen::default()),
        (action.to_owned(), Pen::default()),
    ]
}

fn text(line: &[Span]) -> String {
    line.iter().map(|(text, _)| text.as_str()).collect()
}

#[test]
fn hints_go_on_to_another_line_rather_than_being_cut() {
    let lead = vec![("mode ".to_owned(), Pen::default())];
    let hints = vec![hint("a ", "one "), hint("b ", "two "), hint("c ", "three ")];
    let lines = wrapped(lead, hints, 12);
    let lines: Vec<String> = lines.iter().map(|line| text(line)).collect();
    assert_eq!(lines, ["mode a one ", "b two ", "c three "]);
}

#[test]
fn a_hint_wider_than_the_screen_still_takes_one_line() {
    let lines = wrapped(Vec::new(), vec![hint("long key ", "long action")], 5);
    assert_eq!(lines.len(), 1);
}

#[test]
fn long_titles_are_cut_with_a_mark() {
    assert_eq!(shortened("short", 5), "short");
    assert_eq!(shortened("longer", 5), "long…");
}
