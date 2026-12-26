//! Printing, cursor motion, scrolling, screen switches, and parser dispatch for [`Term`].

use std::collections::VecDeque;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::{Charset, Cursor, Event, Modes, Saved, Term, default_tabs, osc};
use crate::grid::{Grid, MAX_CLUSTER_BYTES, Row, Text};
use crate::parser::{Params, Perform};
use crate::style::{Cell, Flags, Style};

impl Term {
    pub(super) fn put(&mut self, c: char) {
        let charset = self
            .cursor
            .single_shift
            .take()
            .unwrap_or(self.cursor.shifted);
        let c = self.cursor.charsets[charset].map(c);
        if self.modes.graphemes && self.join_cluster(c) {
            return;
        }
        let width = c.width().unwrap_or(0);
        if width == 0 {
            self.add_mark(c);
            return;
        }
        self.place(c, width);
    }

    /// Writes `c`, `width` cells wide, wrapping first where it does not fit.
    pub(super) fn place(&mut self, c: char, width: usize) {
        let columns = self.columns();
        if self.cursor.pending && self.modes.autowrap {
            self.wrap();
        }
        if width == 2 && self.cursor.column + 1 >= columns {
            if columns < 2 {
                return;
            }
            if self.modes.autowrap {
                // The last cell stays blank, and the line goes on in the next row.
                let column = self.cursor.column;
                // Drawn as the text around it is, so that a coloured bar goes on.
                let mut padding = Cell::blank(self.cursor.style);
                padding.style.flags.insert(Flags::SPACER);
                let row = self.row();
                row.split_wide(column, column + 1);
                row.set(column, padding);
                self.wrap();
            } else {
                self.cursor.column = columns - 2;
            }
        }
        self.write(c, width);
    }

    /// Puts `c`, `width` cells wide, at the cursor and moves past it.
    fn write(&mut self, c: char, width: usize) {
        let columns = self.columns();
        let (line, column) = (self.cursor.line, self.cursor.column);
        let insert = self.modes.insert;
        let blank = self.blank();
        let mut style = self.cursor.style;
        let row = self.row();
        if insert {
            row.insert(column, width, blank);
        }
        row.split_wide(column, (column + width).min(columns));
        if width == 2 {
            style.flags.insert(Flags::WIDE);
            row.set(column, Cell { c, style });
            style.flags.remove(Flags::WIDE);
            style.flags.insert(Flags::SPACER);
            row.set(column + 1, Cell::blank(style));
        } else {
            row.set(column, Cell { c, style });
        }
        self.last = Some((c, line, column));
        if column + width >= columns {
            self.cursor.column = columns - 1;
            self.cursor.pending = self.modes.autowrap;
        } else {
            self.cursor.column = column + width;
        }
    }

    /// Joins `c` to the cell the last character went in: a combining mark, or another
    /// part of its emoji.
    fn add_mark(&mut self, c: char) {
        let Some((_, line, column)) = self.last else {
            return;
        };
        if line >= self.lines() {
            return;
        }
        self.grid().row_mut(line).add_mark(column, c);
    }

    /// Keeps the last character for REP, and forgets where it went: marks after this do
    /// not join it.
    pub(super) fn forget_last_cell(&mut self) {
        if let Some(last) = &mut self.last {
            last.1 = usize::MAX;
        }
    }

    /// With grapheme clusters on, joins `c` to the last character when it continues its
    /// cluster, widening the cell when the cluster turns two cells wide. Whether it did.
    fn join_cluster(&mut self, c: char) -> bool {
        let Some((_, line, column)) = self.last else {
            return false;
        };
        if line >= self.lines() {
            return false;
        }
        let row = self.grid().row(line);
        let mut text = match row.text(column) {
            Text::Char(first) => String::from(first),
            Text::Cluster(text) => text.to_owned(),
        };
        text.push(c);
        if text.graphemes(true).count() > 1 {
            return false;
        }
        if text.len() > MAX_CLUSTER_BYTES {
            return true;
        }
        let narrow = !row.cells[column].style.flags.contains(Flags::WIDE);
        let columns = self.columns();
        let widen = narrow && cluster_width(&text) == 2 && column + 1 < columns;
        let row = self.grid().row_mut(line);
        let mut cell = row.cells[column];
        if widen {
            row.split_wide(column + 1, column + 2);
            cell.style.flags.insert(Flags::WIDE);
            let mut spacer = Cell::blank(cell.style);
            spacer.style.flags.remove(Flags::WIDE | Flags::CLUSTER);
            spacer.style.flags.insert(Flags::SPACER);
            row.set(column + 1, spacer);
        }
        row.set_cluster(column, cell, &text);
        // The cursor was after the cell, and stays after it now that it is wider.
        if widen && self.cursor.line == line && self.cursor.column == column + 1 {
            if column + 2 >= columns {
                self.cursor.pending = self.modes.autowrap;
            } else {
                self.cursor.column = column + 2;
            }
        }
        true
    }

    /// Moves to the start of the next row, the line going on in it.
    fn wrap(&mut self) {
        self.row().wrapped = true;
        self.cursor.column = 0;
        self.cursor.pending = false;
        self.index();
    }

    /// Moves down a line, scrolling the region up at its bottom.
    pub(super) fn index(&mut self) {
        if self.cursor.line == self.bottom {
            self.scroll_up(1);
        } else if self.cursor.line + 1 < self.lines() {
            self.cursor.line += 1;
        }
    }

    /// Moves up a line, scrolling the region down at its top.
    pub(super) fn reverse_index(&mut self) {
        if self.cursor.line == self.top {
            self.scroll_down(1);
        } else if self.cursor.line > 0 {
            self.cursor.line -= 1;
        }
    }

    pub(super) fn scroll_up(&mut self, count: usize) {
        let (top, bottom) = (self.top, self.bottom);
        let blank = self.blank();
        if self.alt_active {
            self.alt.scroll_up(top, bottom, count, blank, |_| {});
            self.alt.wrote(top);
        } else if top == 0 {
            let history = &mut self.history;
            self.main
                .scroll_up(top, bottom, count, blank, |row| history.push(row));
        } else {
            self.main.scroll_up(top, bottom, count, blank, |_| {});
        }
        self.forget_last_cell();
    }

    pub(super) fn scroll_down(&mut self, count: usize) {
        let (top, bottom) = (self.top, self.bottom);
        let blank = self.blank();
        self.grid().scroll_down(top, bottom, count, blank);
        self.forget_last_cell();
    }

    /// Moves down a line. Text that reached the last column still wraps before the next
    /// character, as it does after the other ways down without a carriage return.
    fn line_feed(&mut self) {
        self.index();
        if self.modes.line_feed_new_line {
            self.cursor.column = 0;
        }
    }

    fn carriage_return(&mut self) {
        self.cursor.column = 0;
        self.cursor.pending = false;
    }

    /// Puts the cursor at `line` and `column`, counted from the region's top in origin
    /// mode, and kept on the screen or in the region.
    pub(super) fn goto(&mut self, line: usize, column: usize) {
        let (top, bottom) = if self.modes.origin {
            (self.top, self.bottom)
        } else {
            (0, self.lines() - 1)
        };
        self.cursor.line = (top + line).min(bottom);
        self.cursor.column = column.min(self.columns() - 1);
        self.cursor.pending = false;
    }

    /// The cursor's line as origin mode counts it.
    pub(super) fn origin_line(&self) -> usize {
        if self.modes.origin {
            self.cursor.line.saturating_sub(self.top)
        } else {
            self.cursor.line
        }
    }

    pub(super) fn move_up(&mut self, count: usize) {
        let limit = if self.cursor.line >= self.top {
            self.top
        } else {
            0
        };
        self.cursor.line = self.cursor.line.saturating_sub(count).max(limit);
        self.cursor.pending = false;
    }

    pub(super) fn move_down(&mut self, count: usize) {
        let limit = if self.cursor.line <= self.bottom {
            self.bottom
        } else {
            self.lines() - 1
        };
        self.cursor.line = (self.cursor.line + count).min(limit);
        self.cursor.pending = false;
    }

    pub(super) fn move_to_column(&mut self, column: usize) {
        self.cursor.column = column.min(self.columns() - 1);
        self.cursor.pending = false;
    }

    pub(super) fn tab(&mut self, count: usize) {
        if self.cursor.pending {
            return;
        }
        let columns = self.columns();
        for _ in 0..count {
            if self.cursor.column == columns - 1 {
                break;
            }
            let next = (self.cursor.column + 1..columns).find(|&column| self.tabs[column]);
            self.cursor.column = next.unwrap_or(columns - 1);
        }
        self.cursor.pending = false;
    }

    pub(super) fn back_tab(&mut self, count: usize) {
        for _ in 0..count {
            if self.cursor.column == 0 {
                break;
            }
            let previous = (0..self.cursor.column)
                .rev()
                .find(|&column| self.tabs[column]);
            self.cursor.column = previous.unwrap_or(0);
        }
        self.cursor.pending = false;
    }

    pub(super) fn save_cursor(&mut self) {
        self.saved[usize::from(self.alt_active)] = Saved {
            cursor: self.cursor,
            origin: self.modes.origin,
        };
    }

    pub(super) fn restore_cursor(&mut self) {
        let saved = self.saved[usize::from(self.alt_active)];
        self.cursor = saved.cursor;
        self.modes.origin = saved.origin;
        self.cursor.line = self.cursor.line.min(self.lines() - 1);
        self.cursor.column = self.cursor.column.min(self.columns() - 1);
    }

    pub(super) fn enter_alt_screen(&mut self, clear: bool) {
        if self.alt_active {
            return;
        }
        self.alt_active = true;
        if clear || self.alt.lines() == 0 {
            let blank = if clear {
                self.blank()
            } else {
                Style::default()
            };
            let (columns, lines) = (self.columns(), self.lines());
            self.alt
                .set_rows(vec![Row::new(columns, blank); lines], columns);
        }
        self.alt.wrote(0);
        self.forget_last_cell();
    }

    pub(super) fn leave_alt_screen(&mut self) {
        if !self.alt_active {
            return;
        }
        self.alt_active = false;
        self.main.wrote(0);
        self.forget_last_cell();
    }

    /// Back to how a new terminal starts, keeping its history.
    pub(super) fn reset(&mut self) {
        let (columns, lines) = (self.columns(), self.lines());
        self.leave_alt_screen();
        self.main = Grid::new(columns, lines);
        self.alt = Grid::new(columns, 0);
        self.cursor = Cursor::default();
        self.saved = [Saved::default(); 2];
        self.top = 0;
        self.bottom = lines - 1;
        self.tabs = default_tabs(columns);
        self.modes = Modes::default();
        self.cursor_style = None;
        self.keyboard = [0; 2];
        self.keyboard_stack = [VecDeque::new(), VecDeque::new()];
        self.palette.reset_all();
        self.history.end_line();
        self.last = None;
        if !self.title.is_empty() {
            self.title.clear();
            self.events.push(Event::Title(String::new()));
        }
    }
}

/// How many cells a grapheme cluster takes: as its first character does, but two for
/// emoji shown as pictures.
fn cluster_width(text: &str) -> usize {
    if text.contains('\u{fe0f}') {
        return 2;
    }
    if text.contains('\u{fe0e}') {
        return 1;
    }
    let first = text.chars().next().map_or(1, |c| c.width().unwrap_or(1));
    first.max(text.width().min(2)).min(2)
}

impl Perform for Term {
    fn print(&mut self, c: char) {
        self.put(c);
    }

    fn print_ascii(&mut self, text: &[u8]) {
        let plain = self.cursor.single_shift.is_none()
            && self.cursor.charsets[self.cursor.shifted] == Charset::Ascii
            && !self.modes.insert;
        if !plain {
            for &byte in text {
                self.put(char::from(byte));
            }
            return;
        }
        let columns = self.columns();
        let mut rest = text;
        // Only its first letter can continue a cluster: no ASCII character joins the next.
        if self.modes.graphemes
            && let Some((&first, after)) = rest.split_first()
        {
            self.put(char::from(first));
            rest = after;
        }
        while !rest.is_empty() {
            if self.cursor.pending && self.modes.autowrap {
                self.wrap();
            }
            let column = self.cursor.column;
            let room = columns - column;
            let count = rest.len().min(room);
            let style = self.cursor.style;
            let line = self.cursor.line;
            let row = self.row();
            row.split_wide(column, column + count);
            row.set_ascii(column, &rest[..count], style);
            self.last = Some((char::from(rest[count - 1]), line, column + count - 1));
            if column + count >= columns {
                self.cursor.column = columns - 1;
                self.cursor.pending = self.modes.autowrap;
                if !self.modes.autowrap {
                    // Without wrapping the rest goes over the last column, the last of
                    // it staying.
                    let last = rest[rest.len() - 1];
                    self.row().set(
                        columns - 1,
                        Cell {
                            c: char::from(last),
                            style,
                        },
                    );
                    self.last = Some((char::from(last), line, columns - 1));
                    return;
                }
            } else {
                self.cursor.column = column + count;
            }
            rest = &rest[count..];
        }
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            // Only one of a run in the same read reaches anyone, and a byte each would add
            // up to tens of megabytes before it is taken.
            0x07 if self.events.last() == Some(&Event::Bell) => {}
            0x07 => self.events.push(Event::Bell),
            0x08 => {
                self.cursor.column = self.cursor.column.saturating_sub(1);
                self.cursor.pending = false;
                self.forget_last_cell();
            }
            // Past the last column, a tab goes on to the next line, as the text would.
            0x09 if self.cursor.pending => {
                self.wrap();
                self.forget_last_cell();
            }
            0x09 => {
                self.tab(1);
                self.forget_last_cell();
            }
            0x0a..=0x0c => {
                self.line_feed();
                self.forget_last_cell();
            }
            0x0d => {
                self.carriage_return();
                self.forget_last_cell();
            }
            0x0e => self.cursor.shifted = 1,
            0x0f => self.cursor.shifted = 0,
            _ => {}
        }
    }

    fn csi(&mut self, params: &Params, intermediates: &[u8], ignored: bool, action: u8) {
        if !ignored {
            self.control(params, intermediates, action);
        }
    }

    fn esc(&mut self, intermediates: &[u8], ignored: bool, byte: u8) {
        if ignored {
            return;
        }
        match (intermediates, byte) {
            ([], b'7') => self.save_cursor(),
            ([], b'8') => {
                self.restore_cursor();
                self.forget_last_cell();
            }
            ([], b'D') => {
                self.index();
                self.forget_last_cell();
            }
            ([], b'E') => {
                self.carriage_return();
                self.index();
                self.forget_last_cell();
            }
            ([], b'H') => {
                let column = self.cursor.column;
                self.tabs[column] = true;
            }
            ([], b'M') => {
                self.reverse_index();
                self.forget_last_cell();
            }
            ([], b'N') => self.cursor.single_shift = Some(2),
            ([], b'O') => self.cursor.single_shift = Some(3),
            ([], b'c') => self.reset(),
            ([], b'=') => self.modes.app_keypad = true,
            ([], b'>') => self.modes.app_keypad = false,
            ([slot @ (b'(' | b')' | b'*' | b'+')], set) => {
                let charset = match set {
                    b'0' => Charset::Graphics,
                    b'A' => Charset::British,
                    _ => Charset::Ascii,
                };
                self.cursor.charsets[usize::from(slot - b'(')] = charset;
            }
            ([b'#'], b'8') => self.align(),
            _ => {}
        }
    }

    fn osc(&mut self, fields: &[&[u8]], bell: bool) {
        self.command(fields, bell);
    }

    fn hook(&mut self, params: &Params, intermediates: &[u8], ignored: bool, action: u8) {
        self.dcs = (!ignored)
            .then(|| osc::Dcs::start(params, intermediates, action))
            .flatten();
    }

    fn put(&mut self, byte: u8) {
        if let Some(dcs) = &mut self.dcs {
            dcs.push(byte);
        }
    }

    fn unhook(&mut self) {
        if let Some(dcs) = self.dcs.take() {
            self.device_control(&dcs);
        }
    }
}
