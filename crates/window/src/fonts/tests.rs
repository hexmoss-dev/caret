use super::*;

fn choice(family: Option<&str>, ligatures: bool) -> FontChoice {
    FontChoice {
        family: family.map(str::to_owned),
        points: 11.0,
        features: Vec::new(),
        ligatures,
    }
}

fn glyph(cluster: usize, id: u16) -> Shaped {
    Shaped {
        id,
        cluster,
        x: 0.0,
        y: 0.0,
        pen: 0.0,
        advance: 8.0,
    }
}

#[test]
fn an_emoji_drawn_from_colr_comes_in_colour_where_such_a_font_is_installed() {
    let Ok(mut fonts) = Fonts::new(installed(), &choice(None, true), 1.0) else {
        return;
    };
    let smile = Glyph {
        text: GlyphText::Char('\u{1F600}'),
        style: 0,
        wide: true,
    };
    let Some(raster) = fonts.raster(&smile).filter(|raster| raster.color) else {
        return;
    };
    let cell = fonts.cell();
    assert!(raster.width as i32 <= cell.width * 2 && raster.height as i32 <= cell.height);
    assert!(
        raster
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 200 && p[2] < 100 && p[3] > 200)
    );
}

#[test]
fn a_character_no_font_has_is_not_looked_for_again() {
    let Ok(fonts) = Fonts::new(installed(), &choice(None, true), 1.0) else {
        return;
    };
    let mut fallbacks = fonts.fallbacks.borrow_mut();
    // Private use, past anything a font is likely to give a glyph to.
    let (first, next) = ('\u{10fffd}', '\u{10fffc}');
    if fallbacks.face(first, false).is_some() {
        return;
    }
    let drawable = fallbacks.drawable.as_ref().expect("made by the search");
    assert!(!drawable.contains(first));
    assert!(!drawable.contains(next));
    assert!(fallbacks.face(next, false).is_none());
    // What a face has is still found, in those not yet looked in.
    let letter = fallbacks
        .database
        .faces()
        .find(|info| regular(info))
        .map(|info| info.id);
    if let Some(id) = letter {
        let has_a = face_has(&fallbacks.database, id, 'a', false);
        assert!(
            !has_a
                || fallbacks
                    .drawable
                    .as_ref()
                    .is_some_and(|set| set.contains('a'))
        );
    }
}

#[test]
fn a_set_of_characters_holds_what_was_put_in_it() {
    let mut set = CharSet::new();
    set.insert(u32::from(char::MAX));
    set.insert(0x41);
    set.insert(0x11_0000);
    assert!(set.contains(char::MAX) && set.contains('A'));
    assert!(!set.contains('B') && !set.contains('\0'));
}

#[test]
fn symbols_drawn_otherwise_together_are_joined() {
    let together = [glyph(0, 90), glyph(2, 7)];
    let alone = [vec![glyph(0, 5)], vec![glyph(0, 6)], vec![glyph(0, 7)]];
    assert_eq!(joined(&together, &alone), [true, true, false]);
}

#[test]
fn joined_neighbours_make_one_part() {
    assert_eq!(divide(&[false, true, true, false]), [1, 2, 1]);
    assert_eq!(divide(&[true, true, true]), [3]);
    assert_eq!(divide(&[false, false]), [1, 1]);
    assert_eq!(divide(&[]), [0u8; 0]);
    // One changed on its own, a contextual form, stays a part of one.
    assert_eq!(divide(&[true, false, true]), [1, 1, 1]);
    assert_eq!(
        divide(&[true; LONGEST_LIGATURE + 1]),
        [1; LONGEST_LIGATURE + 1]
    );
}

#[test]
fn a_font_with_ligatures_joins_an_arrow_while_they_are_on() {
    let database = installed();
    let families = ["Fira Code", "JetBrains Mono", "Cascadia Code"]
        .into_iter()
        .filter(|&family| choose_family(&database, Some(family)).as_deref() == Some(family));
    for family in families {
        let mut fonts = Fonts::new(database.clone(), &choice(Some(family), true), 1.0)
            .expect("it is installed");
        assert_eq!(fonts.ligatures("->", 0).as_deref(), Some(&[2][..]));
        assert_eq!(fonts.ligatures("()", 0).as_deref(), Some(&[1, 1][..]));
        let mut off = fonts
            .at(&choice(Some(family), false), 1.0)
            .expect("it loaded on");
        assert_eq!(off.ligatures("->", 0), None);
    }
}

#[test]
fn coverage_drawn_over_colour_adds_up_and_saturates() {
    let mut pixel = [100, 0, 0, 100];
    over(&mut pixel, [255, 255, 255, 255]);
    assert_eq!(pixel, [255, 255, 255, 255]);
    let mut pixel = [0, 0, 0, 0];
    over(&mut pixel, [64, 64, 64, 64]);
    assert_eq!(pixel, [64, 64, 64, 64]);
}

#[test]
fn shrinking_averages_the_pixels_each_one_covers() {
    let raster = Raster {
        width: 2,
        height: 2,
        left: 0,
        top: 0,
        pixels: [
            [255, 0, 0, 255],
            [0, 0, 0, 0],
            [0, 0, 0, 0],
            [255, 0, 0, 255],
        ]
        .concat(),
        color: true,
    };
    let small = shrink(&raster, 0.5);
    assert_eq!((small.width, small.height), (1, 1));
    assert_eq!(small.pixels, [127, 0, 0, 127]);
}

#[test]
fn a_cell_holds_its_letters_where_a_monospaced_font_is_installed() {
    let Ok(mut fonts) = Fonts::new(installed(), &choice(None, true), 1.0) else {
        return;
    };
    let cell = fonts.cell();
    assert!(cell.width > 3 && cell.height > cell.width);
    assert!(cell.underline < cell.height && cell.strikeout < cell.baseline);
    let letter = |c| Glyph {
        text: GlyphText::Char(c),
        style: 0,
        wide: false,
    };
    let m = fonts.raster(&letter('M')).expect("M has ink");
    assert!(!m.color && m.left >= 0 && m.top >= 0);
    assert!(m.width as i32 <= cell.width + 1 && m.top + m.height as i32 <= cell.baseline + 1);
    assert_eq!(fonts.raster(&letter(' ')), None);
}

#[test]
fn a_variable_face_is_made_bold_by_its_weight_axis() {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    let bold = face(
        &mut database,
        "Adwaita Sans",
        fontdb::Weight::BOLD,
        fontdb::Style::Normal,
    );
    let Some(bold) = bold else {
        return;
    };
    assert_eq!((bold.weight, bold.embolden), (Some(700.0), false));
}
