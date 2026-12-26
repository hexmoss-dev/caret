use super::*;

const SCHEME: &str = "foreground = \"#eeeeee\"\nbackground = \"#101010\"\n\
    palette = [\"#000000\", \"#100000\", \"#200000\", \"#300000\", \"#400000\", \
    \"#500000\", \"#600000\", \"#700000\", \"#800000\", \"#900000\", \"#a00000\", \
    \"#b00000\", \"#c00000\", \"#d00000\", \"#e00000\", \"#ff0000\"]\n";

#[test]
fn a_scheme_file_gives_every_colour_and_tints_a_selection_it_lacks() {
    let tinted_dark = Style::new(Choices {
        scheme: Scheme::Dark,
        accent: 0x7856d8,
        surface_tint: 0.08,
        ..Choices::default()
    });
    let palette = Palette::parse(SCHEME, tinted_dark.selection()).expect("the scheme is whole");
    assert_eq!(palette.foreground, rgb(0xeeeeee));
    assert_eq!(palette.background, rgb(0x101010));
    assert_eq!(palette.ansi[15], rgb(0xff0000));
    assert_eq!(
        palette.selection,
        selection_over(rgb(0x101010), tinted_dark.selection())
    );
    let chosen = Palette::parse(
        &format!("{SCHEME}selection = \"#333333\"\n"),
        default_style(false).selection(),
    )
    .expect("explicit selection parses");
    assert_eq!(chosen.selection, rgb(0x333333));
}

#[test]
fn builtin_scheme_derives_ground_ink_and_selection_from_toolkit_style() {
    let plain = Style::new(Choices {
        scheme: Scheme::Dark,
        accent: 0x7856d8,
        surface_tint: 0.0,
        ..Choices::default()
    });
    let tinted = Style::new(Choices {
        scheme: Scheme::Dark,
        accent: 0x7856d8,
        surface_tint: 0.08,
        ..Choices::default()
    });
    let plain_palette = Palette::named_in(OWN, &plain);
    let tinted_palette = Palette::named_in(OWN, &tinted);
    assert_eq!(
        plain_palette.background,
        from_color(plain.dialog.background)
    );
    assert_eq!(
        plain_palette.foreground,
        from_color(plain.dialog.foreground)
    );
    assert_eq!(
        tinted_palette.background,
        from_color(tinted.dialog.background)
    );
    assert_ne!(plain_palette.background, tinted_palette.background);
    assert_eq!(
        tinted_palette.selection,
        selection_over(tinted_palette.background, tinted.selection())
    );

    let light_tinted = Style::new(Choices {
        scheme: Scheme::Light,
        accent: 0x2f6fed,
        surface_tint: 0.08,
        ..Choices::default()
    });
    let light_palette = Palette::named_in(OWN, &light_tinted);
    assert_eq!(
        light_palette.background,
        from_color(light_tinted.dialog.background)
    );
    assert_eq!(
        light_palette.foreground,
        from_color(light_tinted.dialog.foreground)
    );
}

#[test]
fn a_scheme_missing_a_colour_or_with_a_wrong_one_is_refused() {
    let selection = default_style(true).selection();
    assert!(matches!(
        Palette::parse(&SCHEME.replace("#eeeeee", "white"), selection),
        Err(PaletteError::InvalidColor { key: "foreground" })
    ));
    assert!(matches!(
        Palette::parse(&SCHEME.replace("\"#ff0000\"", ""), selection),
        Err(PaletteError::InvalidPalette)
    ));
    assert!(matches!(
        Palette::parse(&SCHEME.replace("foreground", "fg"), selection),
        Err(PaletteError::InvalidColor { key: "foreground" })
    ));
    assert!(matches!(
        Palette::parse(&format!("{SCHEME}selection = 3\n"), selection),
        Err(PaletteError::InvalidColor { key: "selection" })
    ));
    assert!(matches!(
        Palette::parse("foreground = ", selection),
        Err(PaletteError::Toml(_))
    ));
}

#[test]
fn palette_load_rejects_fifo_and_oversized_scheme_files() {
    let dir = std::env::temp_dir().join(format!(
        "caret-palette-bounds-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create test dir");

    let selection = default_style(true).selection();
    let oversized = dir.join("huge.toml");
    let mut body = String::from(SCHEME);
    while body.len() <= 1024 * 1024 {
        body.push_str("# padding line to exceed scheme size limit\n");
    }
    std::fs::write(&oversized, body).expect("write oversized scheme");
    assert!(
        matches!(
            Palette::load_at(&oversized, selection),
            Err(PaletteError::Read(_))
        ),
        "oversized scheme file must be rejected"
    );

    #[cfg(unix)]
    {
        use std::process::Command;

        let fifo = dir.join("pipe.toml");
        let status = Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("run mkfifo");
        assert!(status.success());

        let fifo_clone = fifo.clone();
        let result = crate::config::tests::run_without_blocking(&fifo, move || {
            Palette::load_at(&fifo_clone, selection)
        });
        assert!(
            matches!(result, Err(PaletteError::Read(_))),
            "FIFO scheme file must be rejected without blocking"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
