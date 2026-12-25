use super::*;

const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: true,
    alt: false,
};

#[test]
fn every_default_shortcut_parses() {
    for (_, name, keys) in ACTIONS {
        for key in *keys {
            assert!(Shortcut::parse(key).is_some(), "{name}: {key}");
        }
    }
}

#[test]
fn letters_match_in_either_case_and_symbols_without_their_shift() {
    let shortcuts = Shortcuts::new(&HashMap::new(), []);
    assert_eq!(shortcuts.action(Keysym::C, CTRL_SHIFT), Some(Action::Copy));
    assert_eq!(shortcuts.action(Keysym::c, Modifiers::default()), None);
    assert_eq!(
        shortcuts.action(Keysym::plus, CTRL_SHIFT),
        Some(Action::ZoomIn)
    );
    assert_eq!(
        shortcuts.action(Keysym::F11, Modifiers::default()),
        Some(Action::Fullscreen)
    );
    assert_eq!(
        shortcuts.action(Keysym::space, CTRL_SHIFT),
        Some(Action::ControlMode)
    );
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(shortcuts.action(Keysym::space, ctrl), None);
}

#[test]
fn the_history_scrolls_by_the_page_and_between_prompts() {
    let shortcuts = Shortcuts::new(&HashMap::new(), []);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    assert_eq!(
        shortcuts.action(Keysym::Page_Up, shift),
        Some(Action::PageUp)
    );
    assert_eq!(
        shortcuts.action(Keysym::Page_Up, Modifiers::default()),
        None
    );
    assert_eq!(
        shortcuts.action(Keysym::Down, CTRL_SHIFT),
        Some(Action::NextPrompt)
    );
    assert_eq!(
        shortcuts.action(Keysym::Menu, Modifiers::default()),
        Some(Action::TerminalMenu)
    );
}

#[test]
fn sessions_are_stepped_with_shift_and_picked_with_alt() {
    let shortcuts = Shortcuts::new(&HashMap::new(), []);
    assert_eq!(
        shortcuts.action(Keysym::Page_Down, CTRL_SHIFT),
        Some(Action::NextSession)
    );
    let ctrl_alt = Modifiers {
        ctrl: true,
        alt: true,
        ..Modifiers::default()
    };
    assert_eq!(
        shortcuts.action(Keysym::_2, ctrl_alt),
        Some(Action::ShowSession(2))
    );
}

#[test]
fn an_action_s_keys_are_written_as_the_toolkit_reads_accelerators() {
    let shortcuts = Shortcuts::new(&HashMap::new(), []);
    assert_eq!(shortcuts.accelerators(Action::Copy), ["<Control><Shift>c"]);
    assert_eq!(
        shortcuts.accelerators(Action::NextTab),
        ["<Control>Next", "<Control>Tab"]
    );
    assert_eq!(
        shortcuts.accelerators(Action::PreviousTab),
        ["<Control>Prior", "<Control><Shift>Tab"]
    );
    assert_eq!(shortcuts.accelerators(Action::Fullscreen), ["F11"]);
    assert_eq!(
        shortcuts.accelerators(Action::ShortcutList),
        ["<Control>question"]
    );
    assert_eq!(
        shortcuts.action(Keysym::question, CTRL_SHIFT),
        Some(Action::ShortcutList)
    );
    assert_eq!(
        shortcuts.accelerators(Action::CloseTab),
        Vec::<String>::new()
    );
}

#[test]
fn binding_an_action_replaces_its_keys() {
    let bound = HashMap::from([(
        Action::Copy,
        vec![Shortcut::parse("Ctrl+Insert").expect("a key")],
    )]);
    let shortcuts = Shortcuts::new(&bound, []);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    assert_eq!(shortcuts.action(Keysym::Insert, ctrl), Some(Action::Copy));
    assert_eq!(shortcuts.action(Keysym::C, CTRL_SHIFT), None);
    assert_eq!(Shortcut::parse("Hyper+X"), None);
    assert_eq!(Shortcut::parse("Ctrl+NoSuchKey"), None);
}
