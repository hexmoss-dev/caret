use super::*;

#[test]
fn links_open_only_with_known_schemes() {
    assert!(openable("HTTPS://example.org"));
    assert!(openable("file:///tmp/x"));
    assert!(!openable("app://run/1"));
    assert!(!openable("javascript:alert(1)"));
    assert!(!openable("é"));
}

fn found(line: &str, column: usize) -> Option<String> {
    let text: Vec<char> = line.chars().collect();
    address_at(&text, column).map(|range| text[range].iter().collect())
}

#[test]
fn an_address_is_found_from_any_of_its_characters() {
    let line = "see https://example.org/a?b=c for more";
    assert_eq!(found(line, 4).as_deref(), Some("https://example.org/a?b=c"));
    assert_eq!(
        found(line, 20).as_deref(),
        Some("https://example.org/a?b=c")
    );
    assert_eq!(found(line, 1), None);
    assert_eq!(found(line, 3), None);
}

#[test]
fn surrounding_punctuation_is_left_out() {
    let line = "(read https://example.org/wiki/Rust_(language)).";
    assert_eq!(
        found(line, 10).as_deref(),
        Some("https://example.org/wiki/Rust_(language)")
    );
    assert_eq!(
        found("\"file:///tmp/x\",", 3).as_deref(),
        Some("file:///tmp/x")
    );
}

#[test]
fn text_before_the_scheme_is_not_part_of_it() {
    let line = "url=https://example.org";
    assert_eq!(found(line, 10).as_deref(), Some("https://example.org"));
    assert_eq!(found(line, 1), None);
    assert_eq!(found("https://", 2), None);
}
