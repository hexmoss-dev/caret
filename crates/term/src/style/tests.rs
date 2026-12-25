use super::*;

#[test]
fn cells_stay_small() {
    assert_eq!(size_of::<Cell>(), 20);
}

#[test]
fn a_color_gives_back_what_it_was_made_of() {
    assert_eq!(Color::default(), Color::DEFAULT);
    assert_eq!(Color::DEFAULT.kind(), ColorKind::Default);
    assert_eq!(Color::indexed(0).kind(), ColorKind::Indexed(0));
    assert_eq!(Color::indexed(255).kind(), ColorKind::Indexed(255));
    assert_eq!(Color::rgb(0, 0, 0).kind(), ColorKind::Rgb(0, 0, 0));
    assert_eq!(Color::rgb(1, 2, 3).kind(), ColorKind::Rgb(1, 2, 3));
    assert_ne!(Color::indexed(0), Color::DEFAULT);
    assert_ne!(Color::rgb(0, 0, 0), Color::indexed(0));
}

#[test]
fn underline_kinds_share_their_bits() {
    let mut flags = Flags::BOLD;
    flags.set_underline(Underline::Curly);
    assert_eq!(flags.underline(), Underline::Curly);
    flags.set_underline(Underline::Single);
    assert_eq!(flags.underline(), Underline::Single);
    assert!(flags.contains(Flags::BOLD));
    flags.set_underline(Underline::None);
    assert_eq!(flags, Flags::BOLD);
}
