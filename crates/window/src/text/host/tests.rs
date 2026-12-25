use super::*;

#[test]
fn named_keys_are_known_however_the_terminal_writes_them() {
    fn key(sequence: &[u8]) -> Input<'_> {
        next(sequence, false).0
    }
    let plain = |key| Input::Key(key, Modifiers::default());
    assert_eq!(key(b"\x1b[A"), plain(Key::Up));
    assert_eq!(key(b"\x1bOA"), plain(Key::Up));
    assert_eq!(key(b"\x1b[[A"), plain(Key::Function(1)));
    assert_eq!(key(b"\x1b[[E"), plain(Key::Function(5)));
    assert_eq!(key(b"\x1b[1~"), plain(Key::Home));
    assert_eq!(key(b"\x1b[4~"), plain(Key::End));
    assert_eq!(key(b"\x1b[17~"), plain(Key::Function(6)));
    assert_eq!(key(b"\x1b[24~"), plain(Key::Function(12)));
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    assert_eq!(key(b"\x1b[3;2~"), Input::Key(Key::Delete, shift));
    assert_eq!(key(b"\x1b[Z"), Input::Bytes(b"\x1b[Z"));
}

#[test]
fn answers_give_colours_and_keys_written_apart() {
    let (host, complete) =
        parse(b"\x1b]11;rgb:1d1d/1d1d/2020\x1b\\\x1b]4;1;rgb:c0/1c/28\x07a\x1b[?0u\x1b[?62;c");
    assert!(complete);
    assert!(host.enhanced);
    assert_eq!(host.background, Some(Rgb::from_u32(0x1d1d20)));
    assert_eq!(host.ansi[1], Some(Rgb::from_u32(0xc01c28)));
    assert_eq!(host.foreground, None);
    assert_eq!(host.typed, b"a");
    let (host, complete) = parse(b"\x1b]10;rgb:f/f/f\x07");
    assert!(!complete);
    assert_eq!(host.foreground, Some(Rgb::from_u32(0xffffff)));
}

#[test]
fn the_terminal_s_news_of_its_colours_is_not_taken_for_typing() {
    assert_eq!(next(b"\x1b[?997;2n", false).0, Input::SchemeChanged);
    assert_eq!(next(b"\x1b[?997;1n", true).0, Input::SchemeChanged);
    let answer = b"\x1b]11;rgb:ffff/ffff/ffff\x1b\\x";
    let (input, used) = next(answer, false);
    assert_eq!(input, Input::Color(b"11;rgb:ffff/ffff/ffff"));
    assert_eq!(used, answer.len() - 1);
    assert_eq!(next(b"\x1b[?62;22c", false).0, Input::Answered);

    let mut host = Host::default();
    host.take_color(b"11;rgb:ffff/ffff/ffff");
    assert_eq!(
        host.background,
        Some(Rgb {
            r: 255,
            g: 255,
            b: 255
        })
    );
}

#[test]
fn a_sequence_cut_short_waits_for_its_end() {
    assert!(unfinished(b"\x1b[<35;12;"));
    assert!(unfinished(b"\x1b["));
    assert!(unfinished(b"\x1bO"));
    assert!(unfinished(b"\x1b]11;rgb:0000/0000/0000\x1b"));
    assert!(!unfinished(b"\x1b[<35;12;5M"));
    assert!(!unfinished(b"\x1b]11;rgb:0000/0000/0000\x07"));
    assert!(!unfinished(b"\x1b]11;rgb:0000/0000/0000\x1b\\"));
    assert!(!unfinished(b"\x1b]11;rgb:0000/0000/0000\x1b[A"));
    assert!(!unfinished(b"\x1b[[A"));
    assert!(!unfinished(b"\x1b"));
    assert!(!unfinished(b"text"));
}

#[test]
fn input_splits_into_text_keys_and_mouse_reports() {
    assert_eq!(next(b"ab\x1b[A", false), (Input::Bytes(b"ab"), 2));
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(next(b"\x1b[1;5Ax", false), (Input::Key(Key::Up, ctrl), 6));
    assert_eq!(next(b"\x1d", false), (Input::Control, 1));
    assert_eq!(next(b"\x1b[200~text", false), (Input::PasteStart, 6));
    assert_eq!(next(b"\x1d", true), (Input::Bytes(b"\x1d"), 1));
    assert_eq!(next(b"\x1b[32;6u", true), (Input::Control, 7));
    let ctrl_c = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(
        next(b"\x1b[99;5u", true),
        (Input::Key(Key::Char('c'), ctrl_c), 7)
    );
    assert_eq!(
        next(b"\x1b[27u", true),
        (Input::Key(Key::Escape, Modifiers::default()), 5)
    );
    assert_eq!(next(b"\x1b[?1u", true), (Input::Bytes(&[]), 5));
    let (input, used) = next(b"\x1b[<40;3;7M", false);
    assert_eq!(used, 10);
    assert_eq!(
        input,
        Input::Mouse(Mouse {
            button: MouseButton::Left,
            action: MouseAction::Motion,
            modifiers: Modifiers {
                alt: true,
                ..Modifiers::default()
            },
            column: 2,
            line: 6,
        })
    );
}
