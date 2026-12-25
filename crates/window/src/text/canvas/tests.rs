use super::*;

fn canvas(columns: usize, lines: usize) -> Canvas {
    let mut canvas = Canvas::default();
    canvas.reset(columns, lines);
    canvas
}

fn letter(c: char) -> GlyphText {
    GlyphText::Char(c)
}

fn changes(new: &Canvas, old: &Canvas) -> String {
    let mut out = String::new();
    new.write_changes(old, Colors::True, &mut out);
    out
}

fn on_console(fg: Rgb, bg: Rgb) -> String {
    let pen = Pen {
        fg: Some(fg),
        bg: Some(bg),
        style: 0,
    };
    let mut out = String::new();
    pen.write(&mut out, Colors::Console);
    out
}

#[test]
fn the_console_gets_its_own_colours_by_number() {
    let green = Rgb {
        r: 0x20,
        g: 0xb0,
        b: 0x20,
    };
    let black = CONSOLE_COLORS[0];
    assert_eq!(on_console(green, black), "\x1b[0;32;40m");
    assert_eq!(on_console(CONSOLE_COLORS[12], black), "\x1b[0;94;40m");
    assert_eq!(on_console(black, CONSOLE_COLORS[15]), "\x1b[0;30;47m");
}

#[test]
fn text_the_console_would_draw_in_its_background_stays_readable() {
    let dark = Rgb {
        r: 0x10,
        g: 0x10,
        b: 0x10,
    };
    let darker = Rgb {
        r: 0x08,
        g: 0x08,
        b: 0x08,
    };
    assert_eq!(on_console(dark, darker), "\x1b[0;37;40m");
}

#[test]
fn the_same_screen_writes_nothing() {
    let (mut old, mut new) = (canvas(4, 2), canvas(4, 2));
    old.put(1, 1, Some(letter('a')), Pen::default(), false);
    new.put(1, 1, Some(letter('a')), Pen::default(), false);
    assert_eq!(changes(&new, &old), "");
}

#[test]
fn one_changed_cell_writes_only_that_cell() {
    let old = canvas(4, 2);
    let mut new = canvas(4, 2);
    new.put(2, 1, Some(letter('a')), Pen::default(), false);
    assert_eq!(changes(&new, &old), "\x1b[2;3H\x1b[0ma\x1b[0m");
}

#[test]
fn neighbours_of_one_pen_share_a_move_and_a_colour() {
    let old = canvas(4, 1);
    let mut new = canvas(4, 1);
    let pen = Pen {
        fg: Some(Rgb { r: 1, g: 2, b: 3 }),
        bg: None,
        style: DIM,
    };
    new.put(0, 0, Some(letter('a')), pen, false);
    new.put(1, 0, Some(letter('b')), pen, false);
    assert_eq!(
        changes(&new, &old),
        "\x1b[1;1H\x1b[0;2;38;2;1;2;3mab\x1b[0m"
    );
}

#[test]
fn after_a_wide_character_and_at_the_line_end_the_cursor_moves_again() {
    let old = canvas(4, 2);
    let mut new = canvas(4, 2);
    new.put(0, 0, Some(letter('好')), Pen::default(), true);
    new.put(2, 0, Some(letter('a')), Pen::default(), false);
    new.put(3, 0, Some(letter('b')), Pen::default(), false);
    new.put(0, 1, Some(letter('c')), Pen::default(), false);
    assert_eq!(
        changes(&new, &old),
        "\x1b[1;1H\x1b[0m好\x1b[1;3Hab\x1b[2;1Hc\x1b[0m"
    );
}

#[test]
fn a_wide_character_at_the_line_end_is_a_blank() {
    let old = canvas(2, 1);
    let mut new = canvas(2, 1);
    new.put(1, 0, Some(letter('好')), Pen::default(), true);
    assert_eq!(changes(&new, &old), "");
}

#[test]
fn replacing_a_wide_character_writes_both_its_cells() {
    let mut old = canvas(3, 1);
    old.put(0, 0, Some(letter('好')), Pen::default(), true);
    let new = canvas(3, 1);
    assert_eq!(changes(&new, &old), "\x1b[1;1H\x1b[0m  \x1b[0m");
}

#[test]
fn what_falls_outside_goes_nowhere() {
    let old = canvas(2, 1);
    let mut new = canvas(2, 1);
    new.put(5, 0, Some(letter('a')), Pen::default(), false);
    new.put(0, 3, Some(letter('a')), Pen::default(), false);
    new.put(-1, 0, Some(letter('a')), Pen::default(), false);
    assert_eq!(changes(&new, &old), "");
}
