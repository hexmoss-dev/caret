use super::*;

#[test]
fn a_clients_colours_become_the_base() {
    let mut palette = fallback();
    palette.ansi.truncate(8);
    let base = base(&palette);
    assert_eq!(rgb(base.background), palette.background);
    assert_eq!(rgb(base.ansi[1]), palette.ansi[1]);
    assert_eq!(base.ansi[9], Base::default().ansi[9]);
}

#[test]
fn dim_colours_fade_towards_the_background() {
    let palette = fallback();
    let faded = dim(palette.foreground, palette.background);
    assert_eq!(faded, mix(palette.foreground, palette.background, 0.4));
    assert_ne!(faded, palette.foreground);
}
