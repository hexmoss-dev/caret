use super::*;

#[test]
fn a_key_that_types_a_character_has_no_name() {
    for keysym in [
        Keysym::a,
        Keysym::A,
        Keysym::exclam,
        Keysym::less,
        Keysym::space,
    ] {
        assert_eq!(named(keysym), None, "{keysym:?}");
        assert!(matches!(key(keysym), Some(Key::Char(_))), "{keysym:?}");
    }
    assert_eq!(named(Keysym::Return), Some(Key::Enter));
    assert_eq!(named(Keysym::F5), Some(Key::Function(5)));
}

#[test]
fn named_keys_function_keys_and_characters() {
    assert_eq!(key(Keysym::KP_Enter), Some(Key::Enter));
    assert_eq!(key(Keysym::F5), Some(Key::Function(5)));
    assert_eq!(key(Keysym::A), Some(Key::Char('A')));
    assert_eq!(key(Keysym::Cyrillic_a), Some(Key::Char('а')));
    assert_eq!(key(Keysym::Shift_L), None);
}
