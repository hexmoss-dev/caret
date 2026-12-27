//! What a client is sent of a terminal: the rows its view shows, in its colours, as the
//! cells the protocol carries.

use caret_protocol::{
    BOLD, Cell, CellFlags, Cursor, CursorShape, Frame, Glyph, GlyphText, Hovered, ITALIC, Mode,
    Point, Row, Selection,
};
use caret_term::Term;
use caret_term::grid::Text;
use caret_term::palette::{CURSOR, Palette};
use caret_term::style::{Color, Flags, Underline};
use caret_term::term::{CursorShape as Shape, MouseEncoding, MouseMode};
use caret_term::view::{Link, Place, Shown, Span, View};

use crate::palette;

/// Most scrollback rows above the view a client may request: covers a tall toolbar
/// at any display scale without letting a client force oversized frame buffers.
pub const MAX_ABOVE: usize = 16;

/// What a view shows, for a client that was last sent [`Sent`]: for every line its row, or
/// none where the client has that already.
pub struct Screen {
    frame: Frame,
    rows: Vec<Option<Row>>,
    /// Each line's [`stamp`](caret_term::grid::Row::stamp); zero for any line
    /// whose encoding depended on a hovered link so it always re-encodes when
    /// hover changes.
    stamps: Vec<u64>,
    palette: Option<Palette>,
}

fn link_affects_line(line: u64, span: Option<Span>) -> bool {
    match span {
        None => false,
        Some(Span::Written(first, last)) => (first.line..=last.line).contains(&line),
        Some(Span::Program(_)) => true,
    }
}

/// What the program asked of the terminal that changes what keys, the mouse and pastes
/// send it.
pub fn mode(term: &Term) -> Mode {
    let modes = term.modes();
    let mut mode = Mode::empty();
    for (on, flag) in [
        (modes.app_cursor, Mode::APP_CURSOR),
        (modes.app_keypad, Mode::APP_KEYPAD),
        (modes.line_feed_new_line, Mode::LINE_FEED_NEW_LINE),
        (modes.mouse == MouseMode::Click, Mode::MOUSE_REPORT_CLICK),
        (modes.mouse == MouseMode::Drag, Mode::MOUSE_DRAG),
        (modes.mouse == MouseMode::Motion, Mode::MOUSE_MOTION),
        (modes.mouse_encoding == MouseEncoding::Sgr, Mode::SGR_MOUSE),
        (
            modes.mouse_encoding == MouseEncoding::Utf8,
            Mode::UTF8_MOUSE,
        ),
        (modes.bracketed_paste, Mode::BRACKETED_PASTE),
        (modes.focus, Mode::FOCUS_IN_OUT),
        (term.alt_screen(), Mode::ALT_SCREEN),
        (modes.alternate_scroll, Mode::ALTERNATE_SCROLL),
    ] {
        if on {
            mode.insert(flag);
        }
    }
    mode.with_keyboard(term.keyboard_flags())
}

/// The rows `view` shows of `term` in `palette`, with `link` underlined as the one a click
/// would open, and the cursor hollow while the client is not `focused`. Rows are made only
/// for the lines that may differ from what the client was `sent`: this runs for each frame,
/// and most frames change a row or two of a screen of thousands of cells.
#[expect(clippy::too_many_lines, reason = "one pass over the visible cells")]
pub fn capture(
    term: &Term,
    view: &View,
    palette: &Palette,
    focused: bool,
    link: Option<&Link>,
    sent: &Sent,
) -> Screen {
    let (columns, lines) = (term.columns(), term.lines());
    let background = palette::rgb(palette.resolve(Color::DEFAULT, true));
    let foreground = palette::rgb(palette.resolve(Color::DEFAULT, false));
    let offset = view.offset(term);
    let row_below = usize::from(sent.row_below && offset > 0);
    let style = term.cursor_style();
    let mut frame = Frame {
        columns: columns as u16,
        lines: lines as u16,
        cursor_blinks: style.blinking,
        background,
        cursor_color: palette.slot(CURSOR).map_or(foreground, palette::rgb),
        mode: mode(term),
        history: term.history().rows() as u32,
        offset: offset as u32,
        ..Frame::default()
    };
    frame.cursor = term.cursor().and_then(|(line, column)| {
        let line = line + offset;
        let shape = match style.shape {
            _ if !focused => CursorShape::HollowBlock,
            Shape::Block => CursorShape::Block,
            Shape::Underline => CursorShape::Underline,
            Shape::Beam => CursorShape::Beam,
        };
        (line < lines + row_below).then(|| Cursor {
            point: Point {
                line: line as u16,
                column: column as u16,
            },
            shape,
            wide: term.screen().row(line - offset).cells[column]
                .style
                .flags
                .contains(Flags::WIDE),
        })
    });
    let selected = if sent.row_below {
        view.selected_cells_and_below(term)
    } else {
        view.selected_cells(term)
    };
    frame.selection = selected.map(|(start, end)| {
        let point = |(line, column): (usize, usize)| Point {
            line: line as u16,
            column: column as u16,
        };
        Selection {
            start: point(start),
            end: point(end),
            block: false,
        }
    });

    // What a row's cells are made from beside the row itself.
    let above = if sent.row_below { sent.rows_above } else { 0 };
    let held = lines + usize::from(sent.row_below) + above;
    let palette_same = sent.palette.as_ref() == Some(palette);
    let link_span = link.map(|hovered| hovered.span);
    let same_base_look = sent.columns == columns as u16 && sent.rows.len() == held && palette_same;
    let shown_rows = if sent.row_below {
        view.shown_and_below(term)
    } else {
        view.shown(term)
    };
    let mut rows = Vec::with_capacity(held);
    let mut stamps = Vec::with_capacity(held);
    for (line, shown) in shown_rows.iter().enumerate() {
        let linked = link_affects_line(shown.place.line, link_span);
        let stamp = if linked { 0 } else { shown.row.stamp() };
        stamps.push(stamp);
        if same_base_look && stamp != 0 && sent.stamps.get(line) == Some(&stamp) {
            rows.push(None);
            continue;
        }
        rows.push(Some(encode_row(line, shown, palette, background, link)));
    }
    // At the bottom there is no row below: the client keeps what it has of that place, which
    // the zero stamp has compared again when a row comes back there.
    let visible_and_below = lines + usize::from(sent.row_below);
    rows.resize(visible_and_below, None);
    stamps.resize(visible_and_below, 0);
    if above > 0 {
        let above_rows = view.shown_above(term, above);
        for index in 0..above {
            let line = lines + 1 + index;
            if let Some(shown) = above_rows.get(index) {
                let stamp = shown.row.stamp();
                stamps.push(stamp);
                if same_base_look && stamp != 0 && sent.stamps.get(line) == Some(&stamp) {
                    rows.push(None);
                    continue;
                }
                rows.push(Some(encode_row(line, shown, palette, background, None)));
            } else {
                stamps.push(0);
                rows.push(Some(Row {
                    line: line as u16,
                    cells: Vec::new(),
                }));
            }
        }
    }
    Screen {
        frame,
        rows,
        stamps,
        palette: (!palette_same).then(|| palette.clone()),
    }
}

fn encode_row(
    line: usize,
    shown: &Shown<'_>,
    palette: &Palette,
    background: caret_protocol::Rgb,
    link: Option<&Link>,
) -> Row {
    let row = &shown.row;
    let slice = if link.is_some() {
        row.cells.as_slice()
    } else {
        &row.cells[..row.used()]
    };
    let mut cells = Vec::with_capacity(slice.len());
    for (column, cell) in slice.iter().enumerate() {
        let style = cell.style;
        let flags = style.flags;
        let text = match row.text(column) {
            _ if flags.intersects(Flags::SPACER | Flags::HIDDEN) => None,
            Text::Char(' ' | '\0') => None,
            Text::Char(c) => Some(GlyphText::Char(c)),
            Text::Cluster(text) => Some(GlyphText::Cluster(text.into())),
        };
        let mut lines_drawn = match flags.underline() {
            Underline::None => CellFlags::empty(),
            Underline::Single => CellFlags::UNDERLINE,
            Underline::Double => CellFlags::DOUBLE_UNDERLINE,
            Underline::Curly => CellFlags::UNDERCURL,
            Underline::Dotted => CellFlags::DOTTED_UNDERLINE,
            Underline::Dashed => CellFlags::DASHED_UNDERLINE,
        };
        let place = Place {
            line: shown.place.line,
            cell: shown.place.cell + column,
        };
        if lines_drawn == CellFlags::empty()
            && link.is_some_and(|link| link.span.covers(place, style.link))
        {
            lines_drawn = CellFlags::UNDERLINE;
        }
        if flags.contains(Flags::STRIKEOUT) {
            lines_drawn.insert(CellFlags::STRIKEOUT);
        }

        let mut fg = palette::rgb(palette.resolve(style.fg, false));
        let mut bg = palette::rgb(palette.resolve(style.bg, true));
        if flags.contains(Flags::DIM) {
            fg = palette::dim(fg, background);
        }
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        let underline = if style.underline == Color::DEFAULT {
            fg
        } else {
            palette::rgb(palette.resolve(style.underline, false))
        };
        if text.is_none() && bg == background && lines_drawn == CellFlags::empty() {
            continue;
        }
        let mut weight = 0;
        if flags.contains(Flags::BOLD) {
            weight |= BOLD;
        }
        if flags.contains(Flags::ITALIC) {
            weight |= ITALIC;
        }
        cells.push(Cell {
            column: column as u16,
            glyph: text.map(|text| Glyph {
                text,
                style: weight,
                wide: flags.contains(Flags::WIDE),
            }),
            fg,
            bg,
            underline,
            flags: lines_drawn,
        });
    }
    Row {
        line: line as u16,
        cells,
    }
}

/// Bytes of a frame's rows, about, past which the rest wait for the next frame. A client
/// is hung up on for a message past [`caret_protocol::LONGEST`], which a large screen of
/// long clusters would be, and the rows of a smaller message arrive just as well.
const FRAME_BYTES: usize = 16 << 20;

/// About what `row` takes in a message.
fn row_bytes(row: &Row) -> usize {
    let glyphs: usize = row
        .cells
        .iter()
        .map(|cell| match &cell.glyph {
            Some(Glyph {
                text: GlyphText::Cluster(text),
                ..
            }) => text.len(),
            _ => 0,
        })
        .sum();
    row.cells.len() * 24 + glyphs
}

/// What a client was last sent of a screen.
#[derive(Debug, Default)]
pub struct Sent {
    /// The client also keeps the row under its view, while the view is scrolled up.
    row_below: bool,
    /// Scrollback rows above the view the client wants, clamped to [`MAX_ABOVE`].
    rows_above: usize,
    columns: u16,
    rows: Vec<Row>,
    /// The stamp of the row each line showed; zero for one that is still to be sent.
    stamps: Vec<u64>,
    palette: Option<Palette>,
    /// All but the rows of its last frame.
    last: Frame,
}

impl Sent {
    /// What a new client was sent, nothing yet, who may be sent the row under its view.
    pub fn new(row_below: bool) -> Self {
        Self {
            row_below,
            ..Self::default()
        }
    }

    /// Sets how many scrollback rows above the view to include, clamped to [`MAX_ABOVE`].
    /// Returns whether the count changed.
    pub fn set_rows_above(&mut self, rows: usize) -> bool {
        let clamped = rows.min(MAX_ABOVE);
        if self.rows_above == clamped {
            return false;
        }
        self.rows_above = clamped;
        true
    }
}

impl Screen {
    /// The frame for a client that was last sent `sent`, which becomes this screen's rows:
    /// only the rows that differ, or all of them after the size changed. And whether that
    /// is all of them: past [`FRAME_BYTES`], the rest go in the next frame. None when the
    /// client has all of it already, so that what it draws stays as it is.
    pub fn changes(self, sent: &mut Sent, hovered: Option<Hovered>) -> Option<(Frame, bool)> {
        self.changes_within(sent, hovered, FRAME_BYTES)
    }

    fn changes_within(
        self,
        sent: &mut Sent,
        hovered: Option<Hovered>,
        limit: usize,
    ) -> Option<(Frame, bool)> {
        let Self {
            mut frame,
            rows,
            stamps,
            palette,
        } = self;
        let all = sent.columns != frame.columns || sent.rows.len() != rows.len();
        if all {
            sent.columns = frame.columns;
            sent.rows = vec![Row::default(); rows.len()];
            sent.stamps = vec![0; rows.len()];
        }
        let mut bytes = 0;
        let mut whole = true;
        let mut changed = Vec::new();
        for (line, (row, stamp)) in rows.into_iter().zip(stamps).enumerate() {
            let Some(row) = row else {
                sent.stamps[line] = stamp;
                continue;
            };
            if !all && sent.rows[line] == row {
                sent.stamps[line] = stamp;
                continue;
            }
            bytes += row_bytes(&row);
            if bytes > limit && !changed.is_empty() {
                whole = false;
                // Differs from any row there is, so it is sent next time.
                sent.rows[line] = Row {
                    line: u16::MAX,
                    cells: Vec::new(),
                };
                sent.stamps[line] = 0;
            } else {
                sent.rows[line].clone_from(&row);
                changed.push(row);
                sent.stamps[line] = stamp;
            }
        }
        if let Some(palette) = palette {
            sent.palette = Some(palette);
        }
        frame.hovered = hovered;
        if changed.is_empty() && frame == sent.last {
            return None;
        }
        sent.last.clone_from(&frame);
        frame.rows = changed;
        Some((frame, whole))
    }
}

#[cfg(test)]
mod tests;
