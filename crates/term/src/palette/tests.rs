use super::*;

#[test]
fn specs_in_both_forms_are_read() {
    let orange = Rgb {
        r: 0xff,
        g: 0x80,
        b: 0x00,
    };
    assert_eq!(parse(b"rgb:ff/80/00"), Some(orange));
    assert_eq!(parse(b"rgb:ffff/8080/0000"), Some(orange));
    assert_eq!(parse(b"#ff8000"), Some(orange));
    assert_eq!(
        parse(b"#f80"),
        Some(Rgb {
            r: 0xf0,
            g: 0x80,
            b: 0
        })
    );
    assert_eq!(parse(b"rgb:f/8/0").map(|color| color.r), Some(0xff));
    assert_eq!(parse(b"red"), None);
    assert_eq!(parse(b"rgb:ff/80"), None);
}

#[test]
fn the_cube_and_ramp_follow_the_sixteen() {
    let palette = Palette::default();
    assert_eq!(palette.slot(16), Some(Rgb::default()));
    assert_eq!(palette.slot(231), Some(Rgb::from_u32(0xffffff)));
    assert_eq!(palette.slot(232), Some(Rgb::from_u32(0x080808)));
    assert_eq!(palette.slot(CURSOR), None);
}

#[test]
fn changes_go_over_the_base_until_reset() {
    let mut palette = Palette::default();
    palette.set(1, Rgb::from_u32(0x123456));
    assert_eq!(
        palette.resolve(Color::indexed(1), false),
        Rgb::from_u32(0x123456)
    );
    palette.reset(1);
    assert_eq!(palette.slot(1), Some(Base::default().ansi[1]));
    assert_eq!(format(Rgb::from_u32(0x0a0b0c)), "rgb:0a0a/0b0b/0c0c");
}
