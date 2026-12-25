//! A terminal: its screens, cursor, modes and history, as the program's output changes
//! them, and the replies and events that output asks for.

mod csi;
mod editing;
mod osc;
mod reflow;
#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::ops::{Range, RangeInclusive};
use std::path::PathBuf;

use crate::grid::{Grid, Row};
use crate::history::{History, Line};
use crate::palette::Palette;
use crate::parser::Parser;
use crate::style::{LinkId, Style};

/// How a terminal behaves where programs leave it to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Rows of history kept, at the terminal's width.
    pub scrollback: usize,
    pub cursor: CursorStyle,
    /// Programs may put text on the clipboard.
    pub copy_from_programs: bool,
    /// The name and version told to programs that ask.
    pub version: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            scrollback: 10_000,
            cursor: CursorStyle::default(),
            copy_from_programs: true,
            version: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Underline,
    Beam,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorStyle {
    pub shape: CursorShape,
    pub blinking: bool,
}

impl Default for CursorStyle {
    fn default() -> Self {
        Self {
            shape: CursorShape::Block,
            blinking: true,
        }
    }
}

/// Something the output asked for beyond the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The title changed; empty when a program reset it.
    Title(String),
    Bell,
    /// Text to put on the clipboard, or the primary selection.
    Clipboard {
        primary: bool,
        text: String,
    },
    Report(Report),
}

/// What the shell tells beside its output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    Directory(PathBuf),
    Notification {
        title: String,
        body: String,
    },
    CommandStarted,
    /// With the command's exit status, when the shell gave it.
    CommandFinished(Option<i32>),
    /// A toolbox or distrobox container the shell entered, by name and by the tool that
    /// runs it.
    ContainerEntered {
        name: String,
        runtime: String,
    },
    ContainerLeft,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MouseMode {
    #[default]
    Off,
    /// Presses and releases.
    Click,
    /// Moves too, while a button is held.
    Drag,
    /// Every move.
    Motion,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MouseEncoding {
    #[default]
    Default,
    Utf8,
    Sgr,
}

/// The modes programs set and reset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a separate mode a program sets"
)]
pub struct Modes {
    pub app_cursor: bool,
    pub app_keypad: bool,
    pub line_feed_new_line: bool,
    pub insert: bool,
    pub autowrap: bool,
    pub origin: bool,
    pub show_cursor: bool,
    pub mouse: MouseMode,
    pub mouse_encoding: MouseEncoding,
    pub focus: bool,
    pub alternate_scroll: bool,
    pub bracketed_paste: bool,
    /// The program is drawing: the screen is shown once it ends.
    pub synchronized: bool,
    /// Characters are grouped into grapheme clusters, each as wide as Unicode says.
    pub graphemes: bool,
    /// The program is told when the colours go from dark to light or back.
    pub color_scheme_reports: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            app_cursor: false,
            app_keypad: false,
            line_feed_new_line: false,
            insert: false,
            autowrap: true,
            origin: false,
            show_cursor: true,
            mouse: MouseMode::Off,
            mouse_encoding: MouseEncoding::Default,
            focus: false,
            alternate_scroll: true,
            bracketed_paste: false,
            synchronized: false,
            graphemes: false,
            color_scheme_reports: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Charset {
    #[default]
    Ascii,
    /// DEC's special graphics: line drawing in place of lower-case letters.
    Graphics,
    /// ASCII with a pound sign for `#`.
    British,
}

impl Charset {
    fn map(self, c: char) -> char {
        match self {
            Charset::British if c == '#' => '£',
            Charset::Ascii | Charset::British => c,
            Charset::Graphics => match c {
                '_' => ' ',
                '`' => '◆',
                'a' => '▒',
                'b' => '␉',
                'c' => '␌',
                'd' => '␍',
                'e' => '␊',
                'f' => '°',
                'g' => '±',
                'h' => '␤',
                'i' => '␋',
                'j' => '┘',
                'k' => '┐',
                'l' => '┌',
                'm' => '└',
                'n' => '┼',
                'o' => '⎺',
                'p' => '⎻',
                'q' => '─',
                'r' => '⎼',
                's' => '⎽',
                't' => '├',
                'u' => '┤',
                'v' => '┴',
                'w' => '┬',
                'x' => '│',
                'y' => '≤',
                'z' => '≥',
                '{' => 'π',
                '|' => '≠',
                '}' => '£',
                '~' => '·',
                c => c,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Cursor {
    line: usize,
    column: usize,
    /// The last character went in the last column: the next one wraps first.
    pending: bool,
    style: Style,
    charsets: [Charset; 4],
    /// Which of the four is in use.
    shifted: usize,
    /// One for the next character only.
    single_shift: Option<usize>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Saved {
    cursor: Cursor,
    origin: bool,
}

/// The links programs gave text, numbered for the cells to refer to.
#[derive(Debug, Clone, Default)]
struct Links {
    /// Index 0 is no link.
    uris: Vec<Box<str>>,
    /// Links by what a program named them, if it did, and address: its separate pieces of
    /// text share one, and a program listing the same addresses again takes no more numbers.
    named: HashMap<(Box<str>, Box<str>), LinkId>,
    /// Numbers given back by links no text has any more.
    free: Vec<LinkId>,
    /// What the addresses and names kept take.
    bytes: usize,
    /// New links to go through before looking through every cell again. With every link
    /// still in use, looking at each would stall the terminal on the whole history.
    patience: usize,
}

impl Links {
    fn number(&self, id: &str, uri: &str) -> Option<LinkId> {
        self.named.get(&(id.into(), uri.into())).copied()
    }

    fn is_full(&self) -> bool {
        self.bytes > MAX_LINK_TABLE_BYTES
            || (self.free.is_empty() && self.uris.len() > usize::from(LinkId::MAX))
    }

    /// Whether a new link should look for numbers to take back first.
    fn wants_collecting(&mut self) -> bool {
        let due = self.patience == 0;
        self.patience = self.patience.saturating_sub(1);
        due && self.is_full()
    }

    /// Takes back every link but those marked in `used`, by number.
    fn keep_only(&mut self, used: &[bool]) {
        let Self {
            uris,
            named,
            free,
            bytes,
            patience,
        } = self;
        named.retain(|(id, uri), link| {
            let kept = used[usize::from(*link)];
            if !kept {
                *bytes -= id.len() + 2 * uri.len();
                uris[usize::from(*link)] = "".into();
                free.push(*link);
            }
            kept
        });
        *patience = named.len() / 2;
    }

    fn add(&mut self, id: &str, uri: &str) -> LinkId {
        // Out of room: the text shows without its link.
        if self.is_full() {
            return 0;
        }
        if self.uris.is_empty() {
            self.uris.push("".into());
        }
        let link = if let Some(link) = self.free.pop() {
            self.uris[usize::from(link)] = uri.into();
            link
        } else {
            let Ok(link) = LinkId::try_from(self.uris.len()) else {
                return 0;
            };
            self.uris.push(uri.into());
            link
        };
        self.bytes += id.len() + 2 * uri.len();
        self.named.insert((id.into(), uri.into()), link);
        link
    }
}

/// Keyboard enhancement flags a program pushed, for each screen.
const MAX_KEYBOARD_STACK: usize = 16;
/// Titles a program pushed to restore later.
const MAX_TITLES: usize = 16;
/// Bytes of a title or of a notification's text kept, which clients have to lay out and the
/// server to send on each change. Commands can be far longer, for copies to the clipboard.
const MAX_TEXT_BYTES: usize = 4096;
/// Bytes of a link's address: every one is kept for as long as the terminal lives, so a
/// longer one is shown as text without a link.
const MAX_LINK_BYTES: usize = 4096;
/// Bytes of a terminal's links, so that long addresses take back those no text has any more
/// well before the numbers run out, which would be half a gigabyte.
const MAX_LINK_TABLE_BYTES: usize = 64 << 20;

pub struct Term {
    parser: Parser,
    main: Grid,
    /// Without rows until a program first uses it, as most terminals' shells never do.
    alt: Grid,
    alt_active: bool,
    history: History,
    cursor: Cursor,
    /// The cursor DECSC saved, for each screen.
    saved: [Saved; 2],
    /// The scrolling region's first and last line.
    top: usize,
    bottom: usize,
    tabs: Vec<bool>,
    modes: Modes,
    /// The cursor a program chose, or None for the user's.
    cursor_style: Option<CursorStyle>,
    /// The keyboard enhancement flags in force, and those pushed, for each screen.
    keyboard: [u8; 2],
    keyboard_stack: [VecDeque<u8>; 2],
    title: String,
    titles: VecDeque<String>,
    palette: Palette,
    links: Links,
    options: Options,
    /// A cell's size in pixels, for programs that ask for the window's.
    cell_size: (u16, u16),
    /// The last character shown and where, for REP and for marks that join it; the line is
    /// past the screen once the cell is forgotten.
    last: Option<(char, usize, usize)>,
    dcs: Option<osc::Dcs>,
    replies: Vec<u8>,
    events: Vec<Event>,
}

impl Term {
    #[must_use]
    pub fn new(columns: usize, lines: usize, options: Options) -> Self {
        let columns = columns.max(1);
        let lines = lines.max(1);
        Self {
            parser: Parser::new(),
            main: Grid::new(columns, lines),
            alt: Grid::new(columns, 0),
            alt_active: false,
            history: History::new(columns, options.scrollback),
            cursor: Cursor::default(),
            saved: [Saved::default(); 2],
            top: 0,
            bottom: lines - 1,
            tabs: default_tabs(columns),
            modes: Modes::default(),
            cursor_style: None,
            keyboard: [0; 2],
            keyboard_stack: [VecDeque::new(), VecDeque::new()],
            title: String::new(),
            titles: VecDeque::new(),
            palette: Palette::default(),
            links: Links::default(),
            options,
            cell_size: (0, 0),
            last: None,
            dcs: None,
            replies: Vec::new(),
            events: Vec::new(),
        }
    }

    /// Takes in a program's output.
    pub fn advance(&mut self, bytes: &[u8]) {
        let mut parser = std::mem::take(&mut self.parser);
        parser.advance(self, bytes);
        self.parser = parser;
    }

    /// What to write back to the program: replies to its questions.
    pub fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.replies)
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    #[must_use]
    pub fn columns(&self) -> usize {
        self.main.columns()
    }

    #[must_use]
    pub fn lines(&self) -> usize {
        self.main.lines()
    }

    /// The screen shown: the alternate one while a program uses it.
    #[must_use]
    pub fn screen(&self) -> &Grid {
        if self.alt_active {
            &self.alt
        } else {
            &self.main
        }
    }

    #[must_use]
    pub fn history(&self) -> &History {
        &self.history
    }

    /// The serial number of the line each row of the screen shown is in, and the cell of
    /// that line the row starts with. Lines go on from the history's.
    #[must_use]
    pub fn screen_places(&self) -> Vec<(u64, usize)> {
        let mut place = self.first_place();
        let mut places = Vec::with_capacity(self.lines());
        for row in self.screen().rows() {
            places.push(place);
            place = place_after(place, row);
        }
        places
    }

    /// Where the screen's first row is, as [`Term::screen_places`] gives it.
    fn first_place(&self) -> (u64, usize) {
        let next = self.history.serial(self.history.len());
        if !self.history.is_open() || self.alt_active {
            return (next, 0);
        }
        // Without history, the start of the line is gone.
        let width = self.history.len().checked_sub(1);
        (
            next - 1,
            width.map_or(0, |last| self.history.line(last).width()),
        )
    }

    /// The serial numbers of the lines there are: the history's and the screen's, or only
    /// the screen's while the alternate one is shown.
    #[must_use]
    pub fn serials(&self) -> RangeInclusive<u64> {
        let places = self.screen_places();
        let first = places.first().map_or(0, |place| place.0);
        let last = places.last().map_or(0, |place| place.0);
        if self.alt_active || self.history.is_empty() {
            first..=last
        } else {
            self.history.serial(0)..=last
        }
    }

    /// The line with serial number `serial`, from the history or the screen.
    #[must_use]
    pub fn line(&self, serial: u64) -> Option<Cow<'_, Line>> {
        let next = self.history.serial(self.history.len());
        let open = self.history.is_open() && !self.alt_active;
        if serial < next - u64::from(open) {
            let index = self.history.index_of(serial)?;
            return Some(Cow::Borrowed(self.history.line(index)));
        }
        let places = self.screen_places();
        let mut rows = places
            .iter()
            .zip(self.screen().rows())
            .filter(|((line, _), _)| *line == serial)
            .map(|(_, row)| row)
            .peekable();
        rows.peek()?;
        let mut line = match self.history.index_of(serial) {
            Some(index) => self.history.line(index).clone(),
            None => Line::default(),
        };
        for row in rows {
            line.append(row);
        }
        Some(Cow::Owned(line))
    }

    /// How many cells the line with serial number `serial` has.
    #[must_use]
    pub fn line_width(&self, serial: u64) -> Option<usize> {
        self.line_cells(serial, 0..0).map(|(width, _)| width)
    }

    /// How many cells the line with serial number `serial` has, and the first character and
    /// the style of its cells `wanted`, with `'\0'` for one with no text. What
    /// [`Term::line`] gives without copying the line, which can be as long as the history.
    #[must_use]
    pub fn line_cells(
        &self,
        serial: u64,
        wanted: Range<usize>,
    ) -> Option<(usize, Vec<(char, Style)>)> {
        let first_char =
            |(text, style): (&str, Style)| (text.chars().next().unwrap_or('\0'), style);
        let next = self.history.serial(self.history.len());
        let open = self.history.is_open() && !self.alt_active;
        let kept = self
            .history
            .index_of(serial)
            .map(|index| self.history.line(index));
        if serial < next - u64::from(open) {
            let line = kept?;
            let cells = line.cells_in(wanted).into_iter().map(first_char).collect();
            return Some((line.width(), cells));
        }
        let places = self.screen_places();
        let mut on_screen = Line::default();
        let mut found = false;
        for (_, row) in places
            .iter()
            .zip(self.screen().rows())
            .filter(|((line, _), _)| *line == serial)
        {
            on_screen.append(row);
            found = true;
        }
        if !found {
            return None;
        }
        let before = kept.map_or(0, Line::width);
        let mut cells: Vec<_> = kept
            .map(|line| line.cells_in(wanted.clone()))
            .unwrap_or_default()
            .into_iter()
            .map(first_char)
            .collect();
        let rest = wanted.start.saturating_sub(before)..wanted.end.saturating_sub(before);
        cells.extend(on_screen.cells_in(rest).into_iter().map(first_char));
        Some((before + on_screen.width(), cells))
    }

    /// The serial number of the highest line output wrote to since this was last called,
    /// or one below it.
    pub fn take_written(&mut self) -> Option<u64> {
        let main = self.main.take_written();
        let alt = self.alt.take_written();
        let written = if self.alt_active { alt } else { main }?;
        let first = self.first_place();
        Some(match usize::try_from(written) {
            Ok(row) => {
                let rows = self.screen().rows();
                let above = rows.iter().take(row.min(rows.len() - 1));
                above.fold(first, place_after).0
            }
            // Each row above the screen is at most a line.
            Err(_) => first.0.saturating_sub(written.unsigned_abs() as u64),
        })
    }

    #[must_use]
    pub fn alt_screen(&self) -> bool {
        self.alt_active
    }

    #[must_use]
    pub fn modes(&self) -> &Modes {
        &self.modes
    }

    /// The keyboard enhancement flags the program asked for.
    #[must_use]
    pub fn keyboard_flags(&self) -> u8 {
        self.keyboard[usize::from(self.alt_active)]
    }

    /// Where the cursor is, shown or not.
    #[must_use]
    pub fn cursor_at(&self) -> (usize, usize) {
        (self.cursor.line, self.cursor.column)
    }

    /// Where the cursor is, if it is shown.
    #[must_use]
    pub fn cursor(&self) -> Option<(usize, usize)> {
        self.modes
            .show_cursor
            .then_some((self.cursor.line, self.cursor.column))
    }

    #[must_use]
    pub fn cursor_style(&self) -> CursorStyle {
        self.cursor_style.unwrap_or(self.options.cursor)
    }

    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    #[must_use]
    pub fn palette(&self) -> &Palette {
        &self.palette
    }

    pub fn set_palette_base(&mut self, base: crate::palette::Base) {
        if *self.palette.base() != base {
            let flipped = self.palette.base().is_dark() != base.is_dark();
            self.palette.set_base(base);
            if flipped && self.modes.color_scheme_reports {
                self.report_color_scheme();
            }
        }
    }

    /// The number of a link, taking back those no text has any more when out of room.
    fn link_number(&mut self, id: &str, uri: &str) -> LinkId {
        if let Some(link) = self.links.number(id, uri) {
            return link;
        }
        if self.links.wants_collecting() {
            let used = self.links_in_use();
            self.links.keep_only(&used);
        }
        self.links.add(id, uri)
    }

    /// Which link numbers text has, or the next text will.
    fn links_in_use(&self) -> Vec<bool> {
        let mut used = vec![false; self.links.uris.len()];
        let on_screens = (self.main.rows().iter().chain(self.alt.rows()))
            .flat_map(|row| row.cells.iter().map(|cell| cell.style));
        let cursors =
            [self.cursor, self.saved[0].cursor, self.saved[1].cursor].map(|cursor| cursor.style);
        for style in on_screens.chain(self.history.styles()).chain(cursors) {
            used[usize::from(style.link)] = true;
        }
        used
    }

    /// The address of link `link`, or None for none.
    #[must_use]
    pub fn link(&self, link: LinkId) -> Option<&str> {
        (link != 0)
            .then(|| self.links.uris.get(usize::from(link)).map(|uri| &**uri))
            .flatten()
    }

    pub fn set_options(&mut self, options: Options) {
        self.history.set_limit(options.scrollback);
        self.options = options;
    }

    pub fn set_cell_size(&mut self, width: u16, height: u16) {
        self.cell_size = (width, height);
    }

    /// Ends a synchronized update the program did not end in time.
    pub fn end_synchronized(&mut self) {
        self.modes.synchronized = false;
    }

    fn grid(&mut self) -> &mut Grid {
        if self.alt_active {
            &mut self.alt
        } else {
            &mut self.main
        }
    }

    fn row(&mut self) -> &mut Row {
        let line = self.cursor.line;
        self.grid().row_mut(line)
    }

    /// The style of blanks that erasing leaves.
    fn blank(&self) -> Style {
        self.cursor.style.erased()
    }

    fn reply(&mut self, text: &str) {
        self.replies.extend_from_slice(text.as_bytes());
    }
}

/// Where the row after `row` is, `row` being at `place`.
fn place_after(place: (u64, usize), row: &Row) -> (u64, usize) {
    if row.wrapped {
        (place.0, place.1 + row.line_cells())
    } else {
        (place.0 + 1, 0)
    }
}

fn default_tabs(columns: usize) -> Vec<bool> {
    (0..columns).map(|column| column % 8 == 0).collect()
}
