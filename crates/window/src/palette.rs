//! The colours cells are drawn in: the 16 ANSI colours, which the server resolves the
//! cells' colours with, and the selection's. They come from a colour scheme, Caret's own
//! or one in a file of the user's.

use caret_protocol::Rgb;
use meridian_toolkit::style::{Choices, Color, Scheme, Style};
use toml_edit::DocumentMut;

use crate::config;

/// The name of Caret's own colour scheme.
pub const OWN: &str = "caret";

const fn rgb(value: u32) -> Rgb {
    Rgb::from_u32(value)
}

const DARK_ANSI: [Rgb; 16] = [
    rgb(0x241f31),
    rgb(0xc01c28),
    rgb(0x2ec27e),
    rgb(0xf5c211),
    rgb(0x1e78e4),
    rgb(0x9841bb),
    rgb(0x0ab9dc),
    rgb(0xc0bfbc),
    rgb(0x5e5c64),
    rgb(0xed333b),
    rgb(0x57e389),
    rgb(0xf8e45c),
    rgb(0x51a1ff),
    rgb(0xc061cb),
    rgb(0x4fd2fd),
    rgb(0xf6f5f4),
];

const LIGHT_ANSI: [Rgb; 16] = [
    rgb(0x241f31),
    rgb(0xc01c28),
    rgb(0x26a269),
    rgb(0xa67c00),
    rgb(0x1c71d8),
    rgb(0x813d9c),
    rgb(0x1a8a9c),
    rgb(0xdeddda),
    rgb(0x5e5c64),
    rgb(0xed333b),
    rgb(0x2ec27e),
    rgb(0xc88800),
    rgb(0x3584e4),
    rgb(0x9141ac),
    rgb(0x0ab9dc),
    rgb(0xf6f5f4),
];

/// Converts an sRGB toolkit color (`0.0..=1.0` channels) into an 8-bit `Rgb`.
pub(crate) fn from_color(color: Color) -> Rgb {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb {
        r: channel(color[0]),
        g: channel(color[1]),
        b: channel(color[2]),
    }
}

fn default_style(dark: bool) -> Style {
    Style::new(Choices {
        scheme: if dark { Scheme::Dark } else { Scheme::Light },
        ..Choices::default()
    })
}

fn selection_over(background: Rgb, tint: Color) -> Rgb {
    mix(background, from_color(tint), tint[3].clamp(0.0, 1.0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub foreground: Rgb,
    pub background: Rgb,
    pub ansi: [Rgb; 16],
    pub selection: Rgb,
}

impl Palette {
    /// Caret's built-in palette derived from a toolkit surface `style`.
    pub fn from_style(style: &Style) -> Self {
        let background = from_color(style.dialog.background);
        let ansi = if style.scheme == Scheme::Dark {
            DARK_ANSI
        } else {
            LIGHT_ANSI
        };
        Self {
            foreground: from_color(style.dialog.foreground),
            background,
            ansi,
            selection: selection_over(background, style.selection()),
        }
    }

    /// The colour scheme `name` in its dark or light form using default toolkit choices.
    pub fn named(name: &str, dark: bool) -> Self {
        Self::named_in(name, &default_style(dark))
    }

    /// The colour scheme `name` resolved against `style`: Caret's own takes the toolkit's
    /// surface ground, foreground ink, and accent selection; scheme files keep their own
    /// foreground and background and use `style`'s selection tint only when `selection` is
    /// omitted.
    pub fn named_in(name: &str, style: &Style) -> Self {
        let own = Self::from_style(style);
        if name == OWN {
            return own;
        }
        let Some(path) = config::scheme_path(name) else {
            return own;
        };
        let read = std::fs::read_to_string(&path).map_err(|error| error.to_string());
        match read.and_then(|text| Self::parse(&text, style.selection())) {
            Ok(palette) => palette,
            Err(error) => {
                tracing::warn!("{}: {error}", path.display());
                own
            }
        }
    }

    /// The scheme a file holds, tinting its selection with `selection_tint` when omitted.
    fn parse(text: &str, selection_tint: Color) -> Result<Self, String> {
        let document = text
            .parse::<DocumentMut>()
            .map_err(|error| error.to_string())?;
        let color = |key: &str| {
            document
                .get(key)
                .and_then(|item| hex(item.as_str()?))
                .ok_or_else(|| format!("`{key}` is not a colour such as \"#1d1d20\""))
        };
        let background = color("background")?;
        let ansi: Option<Vec<Rgb>> = document
            .get("palette")
            .and_then(|item| item.as_array())
            .and_then(|colors| colors.iter().map(|color| hex(color.as_str()?)).collect());
        let ansi = ansi
            .and_then(|ansi| <[Rgb; 16]>::try_from(ansi).ok())
            .ok_or("`palette` is not a list of 16 colours")?;
        let selection = if document.contains_key("selection") {
            color("selection")?
        } else {
            selection_over(background, selection_tint)
        };
        Ok(Self {
            foreground: color("foreground")?,
            background,
            ansi,
            selection,
        })
    }

    /// The colours the server shows cells in.
    pub fn colors(&self) -> caret_protocol::Palette {
        caret_protocol::Palette {
            foreground: self.foreground,
            background: self.background,
            ansi: self.ansi.to_vec(),
        }
    }
}

/// The colour `"#rrggbb"` names.
fn hex(text: &str) -> Option<Rgb> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    u32::from_str_radix(digits, 16).ok().map(Rgb::from_u32)
}

/// `from` moved `amount` of the way to `to`.
fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let channel =
        |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    Rgb {
        r: channel(from.r, to.r),
        g: channel(from.g, to.g),
        b: channel(from.b, to.b),
    }
}

#[cfg(test)]
mod tests {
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
        );
        assert_eq!(chosen.map(|palette| palette.selection), Ok(rgb(0x333333)));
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
        assert!(Palette::parse(&SCHEME.replace("#eeeeee", "white"), selection).is_err());
        assert!(Palette::parse(&SCHEME.replace("\"#ff0000\"", ""), selection).is_err());
        assert!(Palette::parse(&SCHEME.replace("foreground", "fg"), selection).is_err());
        assert!(Palette::parse(&format!("{SCHEME}selection = 3\n"), selection).is_err());
    }
}
