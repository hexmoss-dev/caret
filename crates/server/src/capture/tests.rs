use caret_term::Options;

use super::*;

fn term(text: &str) -> Term {
    let mut term = Term::new(20, 4, Options::default());
    term.advance(text.as_bytes());
    term
}

fn palette() -> Palette {
    let mut palette = Palette::default();
    palette.set_base(palette::base(&palette::fallback()));
    palette
}

fn text(row: &Row) -> String {
    row.cells
        .iter()
        .filter_map(|cell| match &cell.glyph.as_ref()?.text {
            GlyphText::Char(c) => Some(*c),
            GlyphText::Cluster(_) => None,
        })
        .collect()
}

/// What a client holds of a screen after the frames it was sent.
#[derive(Default)]
struct Client {
    sent: Sent,
    rows: Vec<Vec<Cell>>,
    frames: usize,
}

impl Client {
    fn take_frame(&mut self, term: &Term, view: &View, palette: &Palette, link: Option<&Link>) {
        let screen = capture(term, view, palette, true, link, &self.sent);
        let Some((frame, whole)) = screen.changes(&mut self.sent, None) else {
            return;
        };
        assert!(whole);
        self.frames += 1;
        self.rows.resize(usize::from(frame.lines) + 1, Vec::new());
        for row in frame.rows {
            self.rows[usize::from(row.line)] = row.cells;
        }
    }

    fn holds_what_a_new_client_is_sent(
        &self,
        term: &Term,
        view: &View,
        palette: &Palette,
        link: Option<&Link>,
        seed: u64,
    ) {
        let mut sent = Sent::new(self.sent.row_below);
        let new = capture(term, view, palette, true, link, &sent);
        let (whole, _) = new.changes(&mut sent, None).expect("all of it");
        assert!(whole.rows.len() >= term.lines(), "seed {seed}");
        for row in whole.rows {
            assert_eq!(
                self.rows[usize::from(row.line)],
                row.cells,
                "seed {seed}, line {}",
                row.line
            );
        }
    }
}

/// Whatever happened in between, the rows a client put together from its frames are
/// the ones a client new to the terminal would be sent.
#[test]
fn the_row_below_a_scrolled_view_comes_as_the_line_after_the_screen() {
    let term = term("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
    let mut view = View::default();
    let palette = palette();
    let mut sent = Sent::new(true);
    let frame = |view: &View, sent: &mut Sent| {
        capture(&term, view, &palette, true, None, sent)
            .changes(sent, None)
            .map(|(frame, _)| frame)
    };
    let bottom = frame(&view, &mut sent).expect("a first frame");
    assert!(bottom.rows.iter().all(|row| usize::from(row.line) < 4));
    view.scroll(&term, 1);
    let up = frame(&view, &mut sent).expect("a scrolled frame");
    let last = up
        .rows
        .iter()
        .find(|row| row.line == 4)
        .expect("the row below");
    assert_eq!(text(last), "7");
    assert_eq!(
        up.cursor.expect("the cursor").point.line,
        4,
        "in the row below"
    );
    assert!(frame(&view, &mut sent).is_none(), "nothing more to send");
    view.scroll(&term, -1);
    let down = frame(&view, &mut sent).expect("a frame at the bottom");
    assert!(down.rows.iter().all(|row| usize::from(row.line) < 4));
    assert_eq!(down.cursor.expect("the cursor").point.line, 3);
}

#[test]
fn a_client_of_an_older_version_is_sent_no_row_below() {
    let term = term("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
    let mut view = View::default();
    view.scroll(&term, 1);
    let mut sent = Sent::new(false);
    let (frame, _) = capture(&term, &view, &palette(), true, None, &sent)
        .changes(&mut sent, None)
        .expect("a frame");
    assert!(frame.rows.iter().all(|row| usize::from(row.line) < 4));
    assert!(frame.cursor.is_none(), "the cursor is below the view");
}

#[test]
fn frames_add_up_to_the_whole_screen() {
    const OUTPUT: [&str; 18] = [
        "hello ",
        "\r\n",
        "\x1b[31mred\x1b[0m",
        "\x1b[2;5H",
        "\x1b[2J",
        "\x1b[K",
        "\x1b[1L",
        "\x1b[1M",
        "\x1b[2;4r",
        "\x1b[r",
        "\x1b[?1049h",
        "\x1b[?1049l",
        "\x1bc",
        "\x1b]4;1;#102030\x07",
        "\x1b]104\x07",
        "日本語",
        "e\u{301}",
        "https://example.org/some/path ",
    ];
    for seed in 1..=64u64 {
        let mut random = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut below = |limit: usize| {
            random ^= random >> 12;
            random ^= random << 25;
            random ^= random >> 27;
            (random.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % limit
        };
        let mut term = Term::new(20, 6, Options::default());
        let mut view = View::default();
        let mut base = palette::base(&palette::fallback());
        // One takes every frame, and one takes a frame now and then.
        let (mut often, mut seldom) = (Client::default(), Client::default());
        let mut with_row_below = Client {
            sent: Sent::new(true),
            ..Client::default()
        };
        for _ in 0..300 {
            match below(24) {
                0 => term.resize(10 + below(20), 3 + below(6)),
                1 => view.scroll(&term, 2),
                2 => view.scroll_to_bottom(),
                3 => {
                    base.background = caret_term::palette::Rgb::from_u32(below(0xff) as u32);
                    term.set_palette_base(base.clone());
                }
                _ => term.advance(OUTPUT[below(OUTPUT.len())].as_bytes()),
            }
            let hovered = below(3) == 0;
            let link = hovered
                .then(|| view.link_at(&term, below(term.lines()), below(term.columns())))
                .flatten();
            let palette = term.palette().clone();
            often.take_frame(&term, &view, &palette, link.as_ref());
            with_row_below.take_frame(&term, &view, &palette, link.as_ref());
            if below(4) == 0 {
                seldom.take_frame(&term, &view, &palette, link.as_ref());
            }
            often.holds_what_a_new_client_is_sent(&term, &view, &palette, link.as_ref(), seed);
            with_row_below.holds_what_a_new_client_is_sent(
                &term,
                &view,
                &palette,
                link.as_ref(),
                seed,
            );
        }
        seldom.take_frame(&term, &view, &term.palette().clone(), None);
        seldom.holds_what_a_new_client_is_sent(&term, &view, term.palette(), None, seed);
        assert!(often.frames >= seldom.frames);
    }
}

#[test]
fn a_frame_with_nothing_new_is_not_sent() {
    let view = View::default();
    let mut term = term("one");
    let mut sent = Sent::default();
    let palette = palette();
    let frame = |term: &Term, sent: &mut Sent| {
        capture(term, &view, &palette, true, None, sent).changes(sent, None)
    };
    assert!(frame(&term, &mut sent).is_some());
    assert!(frame(&term, &mut sent).is_none());
    // Written over with what it held: the row changed, what it shows did not.
    term.advance(b"\rone");
    assert!(frame(&term, &mut sent).is_none());
    term.advance(b"\x08");
    let (moved, _) = frame(&term, &mut sent).expect("the cursor moved");
    assert_eq!(moved.rows, [] as [caret_protocol::Row; 0]);
}

#[test]
fn only_the_row_written_to_is_made_again() {
    let view = View::default();
    let mut term = term("one\r\ntwo\r\nthree");
    let mut sent = Sent::default();
    let palette = palette();
    let _ = capture(&term, &view, &palette, true, None, &sent).changes(&mut sent, None);
    term.advance(b"!");
    let screen = capture(&term, &view, &palette, true, None, &sent);
    let made: Vec<usize> = screen
        .rows
        .iter()
        .enumerate()
        .filter_map(|(line, row)| row.as_ref().map(|_| line))
        .collect();
    assert_eq!(made, [2]);
}

fn frame(term: &Term, view: &View, sent: &mut Sent) -> Frame {
    capture(term, view, &palette(), true, None, sent)
        .changes(sent, None)
        .map_or_else(Frame::default, |(frame, _)| frame)
}

#[test]
fn a_screen_past_what_a_frame_takes_goes_over_several() {
    let (columns, lines) = (20, 10);
    let limit = 2000;
    let mut term = Term::new(columns, lines, Options::default());
    let cell = "e\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}\u{301}";
    term.advance(cell.repeat(columns * lines - 1).as_bytes());
    let view = View::default();
    let mut sent = Sent::default();
    let mut got = vec![false; lines];
    let mut frames = 0;
    loop {
        let (frame, whole) = capture(&term, &view, &palette(), true, None, &sent)
            .changes_within(&mut sent, None, limit)
            .expect("rows remain");
        frames += 1;
        assert!(caret_protocol::wire::encode(&frame).len() < limit);
        for row in &frame.rows {
            assert!(!std::mem::replace(&mut got[usize::from(row.line)], true));
        }
        if whole {
            break;
        }
    }
    assert!(frames > 1);
    assert!(got.iter().all(|&line| line), "every row arrived");
    let next = capture(&term, &view, &palette(), true, None, &sent).changes(&mut sent, None);
    assert_eq!(next, None);
}

#[test]
fn only_rows_that_changed_are_sent_again() {
    let view = View::default();
    let mut sent = Sent::default();
    let mut term = term("one\r\ntwo");
    let first = frame(&term, &view, &mut sent);
    assert_eq!(first.rows.len(), 4);
    assert_eq!(text(&first.rows[1]), "two");

    term.advance(b"\r\nthree");
    let second = frame(&term, &view, &mut sent);
    assert_eq!(second.rows.len(), 1);
    assert_eq!(second.rows[0].line, 2);
    assert_eq!(text(&second.rows[0]), "three");
    assert_eq!(
        second.cursor.map(|cursor| cursor.point),
        Some(Point { line: 2, column: 5 })
    );
}

#[test]
fn every_row_is_sent_again_after_the_width_changes() {
    let view = View::default();
    let mut sent = Sent::default();
    let mut term = term("one\r\ntwo");
    frame(&term, &view, &mut sent);

    term.resize(30, 4);
    let wider = frame(&term, &view, &mut sent);
    assert_eq!(wider.columns, 30);
    assert_eq!(wider.rows.len(), 4);
    assert_eq!(text(&wider.rows[0]), "one");
}

#[test]
fn styles_and_lines_come_with_the_cells() {
    let palette = palette::fallback();
    let term = term("\x1b[1;3;4:3;9mx\x1b[0m\x1b[7my");
    let frame = frame(&term, &View::default(), &mut Sent::default());
    let cells = &frame.rows[0].cells;
    let x = &cells[0];
    assert_eq!(
        x.glyph.as_ref().map(|glyph| glyph.style),
        Some(BOLD | ITALIC)
    );
    assert!(
        x.flags
            .contains(CellFlags::UNDERCURL | CellFlags::STRIKEOUT)
    );
    let y = &cells[1];
    assert_eq!((y.fg, y.bg), (palette.background, palette.foreground));
}

#[test]
fn a_scrolled_view_shows_the_history_and_moves_the_cursor_down() {
    let term = term("1\r\n2\r\n3\r\n4\r\n5\r\n6");
    let mut view = View::default();
    view.scroll(&term, 1);
    let frame = frame(&term, &view, &mut Sent::default());
    assert_eq!(text(&frame.rows[0]), "2");
    assert_eq!((frame.history, frame.offset), (2, 1));
    assert_eq!(frame.cursor.map(|cursor| cursor.point.line), None);
    view.scroll(&term, -1);
    let (frame, _) = capture(&term, &view, &palette(), false, None, &Sent::default())
        .changes(&mut Sent::default(), None)
        .expect("the first frame");
    assert_eq!(
        frame.cursor.map(|cursor| (cursor.point.line, cursor.shape)),
        Some((3, CursorShape::HollowBlock))
    );
}

#[test]
fn rows_above_send_scrollback_diff_cleanly_and_clear_on_top_or_alt_screen() {
    let mut term = term("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
    let mut view = View::default();
    let palette = palette();
    let mut sent = Sent::new(true);
    assert!(sent.set_rows_above(3));
    assert!(!sent.set_rows_above(3));
    assert!(sent.set_rows_above(MAX_ABOVE + 5));
    assert_eq!(sent.rows_above, MAX_ABOVE);
    assert!(sent.set_rows_above(3));

    let next = |term: &Term, view: &View, sent: &mut Sent| {
        capture(term, view, &palette, true, None, sent)
            .changes(sent, None)
            .map(|(frame, _)| frame)
    };
    let first = next(&term, &view, &mut sent).expect("initial frame");
    let by_line = |frame: &Frame, line: u16| -> Option<String> {
        frame.rows.iter().find(|r| r.line == line).map(text)
    };
    // Viewport has 4 lines ("4", "5", "6", "7"); history has ["1", "2", "3"].
    assert_eq!(by_line(&first, 5).as_deref(), Some("3"));
    assert_eq!(by_line(&first, 6).as_deref(), Some("2"));
    assert_eq!(by_line(&first, 7).as_deref(), Some("1"));
    assert!(next(&term, &view, &mut sent).is_none(), "unchanged diff");

    // Scrolling to the top leaves 0 rows above; server sends empty rows to clear them.
    view.set_offset(&term, term.history().rows());
    let at_top = next(&term, &view, &mut sent).expect("top-of-history frame");
    assert_eq!(by_line(&at_top, 5).as_deref(), Some(""));
    assert_eq!(by_line(&at_top, 6).as_deref(), Some(""));
    assert_eq!(by_line(&at_top, 7).as_deref(), Some(""));
    assert!(next(&term, &view, &mut sent).is_none());

    // Returning to bottom restores rows_above; entering alt screen clears them again.
    view.scroll_to_bottom();
    let back = next(&term, &view, &mut sent).expect("back at bottom");
    assert_eq!(by_line(&back, 5).as_deref(), Some("3"));
    term.advance(b"\x1b[?1049h");
    let alt = next(&term, &view, &mut sent).expect("alt screen frame");
    assert_eq!(by_line(&alt, 5).as_deref(), Some(""));
    assert_eq!(by_line(&alt, 6).as_deref(), Some(""));
    assert_eq!(by_line(&alt, 7).as_deref(), Some(""));
}

#[test]
fn v7_clients_with_zero_rows_above_receive_no_lines_past_row_below() {
    let term = term("1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7");
    let view = View::default();
    let mut sent = Sent::new(true);
    let (frame, _) = capture(&term, &view, &palette(), true, None, &sent)
        .changes(&mut sent, None)
        .expect("first frame");
    assert!(frame.rows.iter().all(|row| usize::from(row.line) <= 4));
}

#[test]
fn hovering_written_url_keeps_stamp_fast_path_for_unaffected_rows() {
    let mut term = Term::new(40, 4, Options::default());
    term.advance(b"line zero\r\nhttps://example.org/page\r\nline two\r\nline three");
    let view = View::default();
    let pal = palette();
    let mut sent = Sent::default();
    let _ = capture(&term, &view, &pal, true, None, &sent).changes(&mut sent, None);

    let link = view
        .link_at(&term, 1, 5)
        .expect("url on line 1 is detected");
    let hovered = capture(&term, &view, &pal, true, Some(&link), &sent);
    assert!(
        hovered.palette.is_none(),
        "unchanged palette must not clone"
    );
    assert!(hovered.rows[0].is_none(), "line 0 keeps stamp fast-path");
    assert!(
        hovered.rows[1].is_some(),
        "line 1 re-encodes with underline"
    );
    assert!(hovered.rows[2].is_none(), "line 2 keeps stamp fast-path");
    assert!(hovered.rows[3].is_none(), "line 3 keeps stamp fast-path");

    let (frame, _) = hovered.changes(&mut sent, None).expect("hovered frame");
    assert_eq!(frame.rows.len(), 1);
    assert_eq!(frame.rows[0].line, 1);

    let unhovered = capture(&term, &view, &pal, true, None, &sent);
    assert!(unhovered.rows[0].is_none());
    assert!(unhovered.rows[1].is_some());
    assert!(unhovered.rows[2].is_none());
    assert!(unhovered.rows[3].is_none());
}
