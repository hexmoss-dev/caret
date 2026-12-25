//! The terminal's screen as cells, so that a frame writes only what changed: a console
//! takes long over a whole screen, and many terminals show a clear before what follows.

use std::fmt::Write as _;

use caret_protocol::{Cell, CellFlags, GlyphText, Rgb};

pub const UNDERLINE: u8 = 1 << 4;
pub const STRIKEOUT: u8 = 1 << 5;
pub const DIM: u8 = 1 << 6;
pub const REVERSE: u8 = 1 << 7;

/// The colours of a Linux console until a program changes them, in their ANSI order. It
/// takes a 24-bit colour by its strongest components alone, which turns most colours into
/// another, so it is given its own by number.
pub const CONSOLE_COLORS: [Rgb; 16] = [
    Rgb {
        r: 0x00,
        g: 0x00,
        b: 0x00,
    },
    Rgb {
        r: 0xaa,
        g: 0x00,
        b: 0x00,
    },
    Rgb {
        r: 0x00,
        g: 0xaa,
        b: 0x00,
    },
    Rgb {
        r: 0xaa,
        g: 0x55,
        b: 0x00,
    },
    Rgb {
        r: 0x00,
        g: 0x00,
        b: 0xaa,
    },
    Rgb {
        r: 0xaa,
        g: 0x00,
        b: 0xaa,
    },
    Rgb {
        r: 0x00,
        g: 0xaa,
        b: 0xaa,
    },
    Rgb {
        r: 0xaa,
        g: 0xaa,
        b: 0xaa,
    },
    Rgb {
        r: 0x55,
        g: 0x55,
        b: 0x55,
    },
    Rgb {
        r: 0xff,
        g: 0x55,
        b: 0x55,
    },
    Rgb {
        r: 0x55,
        g: 0xff,
        b: 0x55,
    },
    Rgb {
        r: 0xff,
        g: 0xff,
        b: 0x55,
    },
    Rgb {
        r: 0x55,
        g: 0x55,
        b: 0xff,
    },
    Rgb {
        r: 0xff,
        g: 0x55,
        b: 0xff,
    },
    Rgb {
        r: 0x55,
        g: 0xff,
        b: 0xff,
    },
    Rgb {
        r: 0xff,
        g: 0xff,
        b: 0xff,
    },
];

/// What colours the terminal draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colors {
    True,
    /// A Linux console: sixteen for text, the first eight for backgrounds.
    Console,
}

/// The nearest of `colors` to `color`, by its place among them.
fn nearest(color: Rgb, colors: &[Rgb]) -> usize {
    let distance = |other: &Rgb| {
        let part = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        part(color.r, other.r) + part(color.g, other.g) + part(color.b, other.b)
    };
    colors
        .iter()
        .enumerate()
        .min_by_key(|(_, other)| distance(other))
        .map_or(0, |(index, _)| index)
}

/// The numbers of the console's text and background colours for `fg` and `bg`. Text in
/// two colours the console has one for stays readable.
fn console_pair(fg: Option<Rgb>, bg: Option<Rgb>) -> (Option<usize>, Option<usize>) {
    let back = bg.map(|bg| nearest(bg, &CONSOLE_COLORS[..8]));
    let text = fg.map(|fg| {
        let index = nearest(fg, &CONSOLE_COLORS);
        if Some(index) == back && Some(fg) != bg {
            if index == 0 { 7 } else { 0 }
        } else {
            index
        }
    });
    (text, back)
}

/// How a cell is written: its colours, none for the terminal's own, and its attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pen {
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    /// `caret_protocol::BOLD`, `caret_protocol::ITALIC`, [`UNDERLINE`], [`STRIKEOUT`],
    /// [`DIM`], [`REVERSE`].
    pub style: u8,
}

impl Pen {
    fn write(self, out: &mut String, colors: Colors) {
        out.push_str("\x1b[0");
        for (bit, code) in [
            (caret_protocol::BOLD, ";1"),
            (DIM, ";2"),
            (caret_protocol::ITALIC, ";3"),
            (UNDERLINE, ";4"),
            (REVERSE, ";7"),
            (STRIKEOUT, ";9"),
        ] {
            if self.style & bit != 0 {
                out.push_str(code);
            }
        }
        match colors {
            Colors::True => {
                if let Some(Rgb { r, g, b }) = self.fg {
                    let _ = write!(out, ";38;2;{r};{g};{b}");
                }
                if let Some(Rgb { r, g, b }) = self.bg {
                    let _ = write!(out, ";48;2;{r};{g};{b}");
                }
            }
            Colors::Console => {
                let (text, back) = console_pair(self.fg, self.bg);
                if let Some(text) = text {
                    let code = if text < 8 { 30 + text } else { 90 + text - 8 };
                    let _ = write!(out, ";{code}");
                }
                if let Some(back) = back {
                    let _ = write!(out, ";{}", 40 + back);
                }
            }
        }
        out.push('m');
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Spot {
    /// Nothing is a space.
    text: Option<GlyphText>,
    pen: Pen,
    wide: bool,
    /// The right half of the wide character to its left.
    covered: bool,
}

#[derive(Debug, Default)]
pub struct Canvas {
    columns: usize,
    lines: usize,
    spots: Vec<Spot>,
}

impl Canvas {
    pub fn size(&self) -> (usize, usize) {
        (self.columns, self.lines)
    }

    /// Blank, at this size.
    pub fn reset(&mut self, columns: usize, lines: usize) {
        self.columns = columns;
        self.lines = lines;
        self.spots.clear();
        self.spots.resize(columns * lines, Spot::default());
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        (x < self.columns && y < self.lines).then_some(y * self.columns + x)
    }

    /// Puts text at a cell; outside the screen it goes nowhere, and a wide character
    /// without room for its right half is a blank.
    pub fn put(&mut self, x: i32, y: i32, text: Option<GlyphText>, pen: Pen, wide: bool) {
        let Some(index) = self.index(x, y) else {
            return;
        };
        let right = wide.then(|| self.index(x + 1, y)).flatten();
        if wide && right.is_none() {
            self.spots[index] = Spot {
                pen,
                ..Spot::default()
            };
            return;
        }
        self.spots[index] = Spot {
            text,
            pen,
            wide,
            covered: false,
        };
        if let Some(right) = right {
            self.spots[right] = Spot {
                pen,
                covered: true,
                ..Spot::default()
            };
        }
    }

    /// A pane's line of cells, `width` wide from `x`, its background where it has no cell.
    pub fn put_row(&mut self, (x, y): (i32, i32), row: &[Cell], width: i32, background: Rgb) {
        let blank = Pen {
            bg: Some(background),
            ..Pen::default()
        };
        for column in 0..width {
            self.put(x + column, y, None, blank, false);
        }
        for cell in row {
            let column = i32::from(cell.column);
            let wide = cell.glyph.as_ref().is_some_and(|glyph| glyph.wide);
            if column + i32::from(wide) >= width {
                continue;
            }
            let mut style = cell.glyph.as_ref().map_or(0, |glyph| glyph.style)
                & (caret_protocol::BOLD | caret_protocol::ITALIC);
            if cell.flags.intersects(CellFlags::ALL_UNDERLINES) {
                style |= UNDERLINE;
            }
            if cell.flags.contains(CellFlags::STRIKEOUT) {
                style |= STRIKEOUT;
            }
            let pen = Pen {
                fg: Some(cell.fg),
                bg: Some(cell.bg),
                style,
            };
            let text = cell.glyph.as_ref().map(|glyph| glyph.text.clone());
            self.put(x + column, y, text, pen, wide);
        }
    }

    /// Writes what differs from `old`, a canvas of the same size that is on the screen.
    pub fn write_changes(&self, old: &Self, colors: Colors, out: &mut String) {
        let mut pen = None;
        // Where the terminal's cursor is known to be. A wide character or a cluster may
        // take another width there than here, and the last column leaves it pending.
        let mut at = None;
        for (index, (spot, before)) in self.spots.iter().zip(&old.spots).enumerate() {
            if spot == before || spot.covered {
                continue;
            }
            let (y, x) = (index / self.columns, index % self.columns);
            if at != Some(index) {
                let _ = write!(out, "\x1b[{};{}H", y + 1, x + 1);
            }
            if pen != Some(spot.pen) {
                spot.pen.write(out, colors);
                pen = Some(spot.pen);
            }
            let simple = match &spot.text {
                Some(GlyphText::Char(c)) => {
                    out.push(*c);
                    true
                }
                Some(GlyphText::Cluster(text)) => {
                    out.push_str(text);
                    false
                }
                None => {
                    out.push(' ');
                    true
                }
            };
            at = (simple && !spot.wide && x + 1 < self.columns).then_some(index + 1);
        }
        if pen.is_some() {
            out.push_str("\x1b[0m");
        }
    }
}

#[cfg(test)]
mod tests;
