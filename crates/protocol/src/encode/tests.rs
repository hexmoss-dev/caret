use super::*;

const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: false,
};
const CTRL: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: true,
};

fn sent(bytes: Option<Vec<u8>>) -> String {
    String::from_utf8(bytes.expect("a sequence")).unwrap()
}

#[test]
fn arrows_follow_application_cursor_mode() {
    let normal = Mode::default();
    let application = normal | Mode::APP_CURSOR;
    assert_eq!(sent(key(Key::Up, NONE, normal)), "\x1b[A");
    assert_eq!(sent(key(Key::Up, NONE, application)), "\x1bOA");
    assert_eq!(sent(key(Key::Left, CTRL, application)), "\x1b[1;5D");
}

#[test]
fn modifiers_go_into_the_parameter() {
    let shift_alt = Modifiers {
        shift: true,
        alt: true,
        ctrl: false,
    };
    let mode = Mode::default();
    assert_eq!(sent(key(Key::Delete, NONE, mode)), "\x1b[3~");
    assert_eq!(sent(key(Key::PageUp, shift_alt, mode)), "\x1b[5;4~");
    assert_eq!(sent(key(Key::Function(1), NONE, mode)), "\x1bOP");
    assert_eq!(sent(key(Key::Function(5), CTRL, mode)), "\x1b[15;5~");
    assert_eq!(sent(key(Key::Function(12), NONE, mode)), "\x1b[24~");
}

fn told(bytes: Option<Vec<u8>>) -> String {
    bytes
        .map(|bytes| String::from_utf8(bytes).unwrap())
        .unwrap_or_default()
}

#[test]
fn without_enhancements_keys_and_text_are_as_before() {
    let none = Modifiers::default();
    let event = |key, press, text| told(key_event(key, none, press, text, Mode::empty()));
    assert_eq!(event(Key::Char('a'), Press::Down, Some("a")), "a");
    assert_eq!(event(Key::Char('a'), Press::Up, Some("a")), "");
    assert_eq!(event(Key::Escape, Press::Repeat, None), "\x1b");
}

#[test]
fn disambiguated_keys_are_told_apart() {
    let mode = Mode::empty().with_keyboard(DISAMBIGUATE);
    assert_eq!(mode.keyboard(), DISAMBIGUATE);
    let none = Modifiers::default();
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let event = |key, modifiers, text| told(key_event(key, modifiers, Press::Down, text, mode));
    assert_eq!(event(Key::Escape, none, None), "\x1b[27u");
    assert_eq!(event(Key::Char('a'), ctrl, Some("a")), "\x1b[97;5u");
    assert_eq!(event(Key::Char('a'), none, Some("a")), "a");
    assert_eq!(event(Key::Char('A'), shift, Some("A")), "A");
    assert_eq!(event(Key::Enter, none, None), "\r");
    assert_eq!(event(Key::Enter, shift, None), "\x1b[13;2u");
    assert_eq!(event(Key::Up, none, None), "\x1b[A");
    assert_eq!(event(Key::Up, ctrl, None), "\x1b[1;5A");
    assert_eq!(event(Key::Function(5), none, None), "\x1b[15~");
}

#[test]
fn repeats_and_releases_are_told_when_asked_for() {
    let mode = Mode::empty().with_keyboard(DISAMBIGUATE | EVENT_TYPES);
    let none = Modifiers::default();
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(
        told(key_event(Key::Up, none, Press::Up, None, mode)),
        "\x1b[1;1:3A"
    );
    assert_eq!(
        told(key_event(
            Key::Char('a'),
            ctrl,
            Press::Repeat,
            Some("a"),
            mode
        )),
        "\x1b[97;5:2u"
    );
    assert_eq!(
        told(key_event(Key::Char('a'), none, Press::Up, Some("a"), mode)),
        ""
    );
    assert_eq!(told(key_event(Key::Enter, none, Press::Up, None, mode)), "");
}

#[test]
fn every_key_can_be_an_escape_with_its_text() {
    let mode = Mode::empty()
        .with_keyboard(DISAMBIGUATE | ALL_AS_ESCAPES | ASSOCIATED_TEXT | ALTERNATE_KEYS);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    let none = Modifiers::default();
    let event = |key, modifiers, text| told(key_event(key, modifiers, Press::Down, text, mode));
    assert_eq!(event(Key::Char('a'), none, Some("a")), "\x1b[97;1;97u");
    assert_eq!(event(Key::Char('A'), shift, Some("A")), "\x1b[97:65;2;65u");
    assert_eq!(event(Key::Enter, none, None), "\x1b[13u");
}

#[test]
fn ctrl_makes_control_codes() {
    let mode = Mode::default();
    assert_eq!(key(Key::Char('c'), CTRL, mode), Some(vec![0x03]));
    assert_eq!(key(Key::Char('C'), CTRL, mode), Some(vec![0x03]));
    assert_eq!(key(Key::Char(' '), CTRL, mode), Some(vec![0x00]));
    assert_eq!(key(Key::Char('['), CTRL, mode), Some(vec![0x1b]));
    assert_eq!(key(Key::Char('1'), CTRL, mode), Some(b"1".to_vec()));
    let alt = Modifiers { alt: true, ..NONE };
    assert_eq!(key(Key::Char('x'), alt, mode), Some(b"\x1bx".to_vec()));
    assert_eq!(key(Key::Backspace, CTRL, mode), Some(vec![0x08]));
}

#[test]
fn sgr_mouse_reports_press_and_release() {
    let mode = Mode::MOUSE_REPORT_CLICK | Mode::SGR_MOUSE;
    let press = mouse(MouseButton::Left, MouseAction::Press, NONE, 4, 9, mode);
    assert_eq!(sent(press), "\x1b[<0;5;10M");
    let release = mouse(MouseButton::Left, MouseAction::Release, NONE, 4, 9, mode);
    assert_eq!(sent(release), "\x1b[<0;5;10m");
    let wheel = mouse(MouseButton::WheelDown, MouseAction::Press, CTRL, 0, 0, mode);
    assert_eq!(sent(wheel), "\x1b[<81;1;1M");
}

#[test]
fn motion_is_reported_only_when_asked_for() {
    let click = Mode::MOUSE_REPORT_CLICK | Mode::SGR_MOUSE;
    let drag = click | Mode::MOUSE_DRAG;
    let any = click | Mode::MOUSE_MOTION;
    let held = |mode| mouse(MouseButton::Left, MouseAction::Motion, NONE, 0, 0, mode);
    let hover = |mode| mouse(MouseButton::None, MouseAction::Motion, NONE, 0, 0, mode);
    assert_eq!(held(click), None);
    assert_eq!(sent(held(drag)), "\x1b[<32;1;1M");
    assert_eq!(hover(drag), None);
    assert_eq!(sent(hover(any)), "\x1b[<35;1;1M");
}

#[test]
fn the_old_mouse_encoding_offsets_by_32_and_gives_up_past_223() {
    let mode = Mode::MOUSE_REPORT_CLICK;
    let press = mouse(MouseButton::Right, MouseAction::Press, NONE, 0, 1, mode);
    assert_eq!(press, Some(vec![0x1b, b'[', b'M', 34, 33, 34]));
    let release = mouse(MouseButton::Right, MouseAction::Release, NONE, 0, 1, mode);
    assert_eq!(release, Some(vec![0x1b, b'[', b'M', 35, 33, 34]));
    assert_eq!(
        mouse(MouseButton::Left, MouseAction::Press, NONE, 300, 0, mode),
        None
    );
    let utf8 = mode | Mode::UTF8_MOUSE;
    let far = mouse(MouseButton::Left, MouseAction::Press, NONE, 300, 0, utf8).unwrap();
    assert_eq!(&far[4..6], "ō".as_bytes());
}

#[test]
fn dropped_paths_are_quoted_only_when_needed() {
    assert_eq!(shell_quoted(b"/tmp/notes.txt"), b"/tmp/notes.txt");
    assert_eq!(shell_quoted(b"/tmp/my notes"), b"'/tmp/my notes'");
    assert_eq!(shell_quoted(b"it's"), br"'it'\''s'");
    assert_eq!(shell_quoted(b"/tmp/caf\xe9"), b"'/tmp/caf\xe9'");
}

#[test]
fn pastes_cannot_escape_their_brackets() {
    let bytes = paste(b"ls\x1b[201~; rm -rf ~\n", true);
    assert_eq!(bytes, b"\x1b[200~ls[201~; rm -rf ~\n\x1b[201~");
    let bytes = paste("a\u{9b}201~b".as_bytes(), true);
    assert_eq!(bytes, b"\x1b[200~a201~b\x1b[201~");
    assert_eq!(paste(b"a\r\nb\nc", false), b"a\rb\rc");
}
