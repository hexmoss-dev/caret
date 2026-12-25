use std::fmt::Write as _;

use super::{Progress, Search};
use crate::term::{Options, Term};
use crate::view::Place;

fn fed(columns: usize, lines: usize, input: &str) -> Term {
    let mut term = Term::new(columns, lines, Options::default());
    term.advance(input.as_bytes());
    term
}

fn finish(search: &mut Search, term: &Term, step: usize) -> Progress {
    loop {
        match search.step(term, step) {
            Progress::Going => {}
            done => return done,
        }
    }
}

fn found(line: u64, first: usize, last: usize) -> Progress {
    Progress::Found(Place { line, cell: first }, Place { line, cell: last })
}

#[test]
fn search_reuses_haystack_buffer_across_scrollback_lines() {
    let mut input = String::new();
    for idx in 0..40 {
        let _ = write!(input, "row {idx:02} filler text\r\n");
    }
    input.push_str("row 40 target text");
    let term = fed(32, 5, &input);
    let start = *term.serials().start();

    let mut search = Search::new(
        &term,
        "target",
        false,
        Place {
            line: start,
            cell: 0,
        },
    )
    .expect("non-empty needle");
    assert_eq!(search.step(&term, 1), Progress::Going);
    let initial_ptr = search.haystack.as_ptr();
    let initial_cap = search.haystack.capacity();
    assert!(initial_cap > 0);

    assert_eq!(
        finish(&mut search, &term, 5),
        found(*term.serials().end(), 7, 12)
    );
    assert_eq!(search.haystack.as_ptr(), initial_ptr);
    assert_eq!(search.haystack.capacity(), initial_cap);
}

#[test]
fn search_respects_forward_and_upward_bounds_with_wraparound() {
    let term = fed(32, 4, "foo bar FOO baz\r\nsecond Foo line");
    let first = *term.serials().start();
    let second = first + 1;
    let find = |text: &str, upwards: bool, line: u64, cell: usize| {
        let mut search = Search::new(&term, text, upwards, Place { line, cell }).unwrap();
        finish(&mut search, &term, 1)
    };

    // Forward bound is inclusive on the starting line.
    assert_eq!(find("foo", false, first, 0), found(first, 0, 2));
    assert_eq!(find("foo", false, first, 1), found(first, 8, 10));
    assert_eq!(find("foo", false, first, 9), found(second, 7, 9));
    assert_eq!(find("foo", false, second, 8), found(first, 0, 2));

    // Upward bound is strictly less than the starting cell.
    assert_eq!(find("foo", true, first, 9), found(first, 8, 10));
    assert_eq!(find("foo", true, first, 8), found(first, 0, 2));
    assert_eq!(find("foo", true, first, 0), found(second, 7, 9));
}

#[test]
fn search_handles_case_folding_empty_and_missing_needles() {
    let term = fed(32, 4, "foo bar FOO baz\r\nsecond Foo line");
    let first = *term.serials().start();
    let second = first + 1;
    let start = Place {
        line: first,
        cell: 0,
    };

    assert!(Search::new(&term, "", false, start).is_none());

    let mut exact = Search::new(&term, "Foo", false, start).unwrap();
    assert_eq!(finish(&mut exact, &term, 1), found(second, 7, 9));

    let mut missing = Search::new(&term, "missing", false, start).unwrap();
    assert_eq!(finish(&mut missing, &term, 1), Progress::Missing);
}
