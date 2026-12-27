//! Resizing and main-screen line reflow for [`Term`].

use super::{Cursor, Term};
use crate::grid::Row;
use crate::history::Line;
use crate::style::Style;

impl Term {
    /// Makes the terminal `columns` by `lines` cells. The main screen's lines are wrapped
    /// again; the history's are when they are next shown.
    pub fn resize(&mut self, columns: usize, lines: usize) {
        let columns = columns.max(1);
        let lines = lines.max(1);
        if (columns, lines) == (self.columns(), self.lines()) {
            return;
        }
        let main_cursor = if self.alt_active {
            self.saved[0].cursor
        } else {
            self.cursor
        };
        let (line, column) = self.reflow(columns, lines, main_cursor);
        if self.alt_active {
            self.saved[0].cursor.line = line;
            self.saved[0].cursor.column = column;
            self.saved[0].cursor.pending = false;
        } else {
            self.cursor.line = line;
            self.cursor.column = column;
            self.cursor.pending = false;
        }

        let mut rows = self.alt.take_rows();
        if !rows.is_empty() {
            rows.resize_with(lines, || Row::new(columns, Style::default()));
        }
        for row in &mut rows {
            row.resize(columns, Style::default());
            row.wrapped = false;
        }
        self.alt.set_rows(rows, columns);
        if self.alt_active {
            self.cursor.line = self.cursor.line.min(lines - 1);
            self.cursor.column = self.cursor.column.min(columns - 1);
            self.cursor.pending = false;
        }
        for saved in &mut self.saved {
            saved.cursor.line = saved.cursor.line.min(lines - 1);
            saved.cursor.column = saved.cursor.column.min(columns - 1);
        }
        self.top = 0;
        self.bottom = lines - 1;
        let old = self.tabs.len();
        self.tabs.resize(columns, false);
        for (column, tab) in self.tabs.iter_mut().enumerate().skip(old) {
            *tab = column % 8 == 0;
        }
        self.forget_last_cell();
    }

    /// Wraps the main screen's lines `columns` wide on a screen `lines` high, and gives the
    /// cursor's place, which moves with the text it was in.
    fn reflow(&mut self, columns: usize, lines: usize, cursor: Cursor) -> (usize, usize) {
        let old_lines = self.main.lines();
        let old_rows = self.main.take_rows();
        // Rows of text, with the line the newest history line went on in.
        let mut logical: Vec<Line> = Vec::new();
        let mut first_continues = false;
        if self.history.is_open()
            && let Some(line) = self.history.pop()
        {
            logical.push(line);
            first_continues = true;
        }
        let last_used = old_rows
            .iter()
            .rposition(|row| row.occupied() > 0 || row.prompt)
            .unwrap_or(0)
            .max(cursor.line);
        let mut cursor_at = (0, 0);
        let mut continues = first_continues;
        for (index, row) in old_rows.iter().enumerate().take(last_used + 1) {
            if !continues {
                logical.push(Line::default());
            }
            let current = logical.len() - 1;
            if index == cursor.line {
                // Text that reached the last column has the cursor after it.
                let column = cursor.column + usize::from(cursor.pending);
                cursor_at = (current, logical[current].width() + column);
            }
            logical[current].append(row);
            continues = row.wrapped;
        }

        let blank = Style::default();
        let mut rows: Vec<Row> = Vec::new();
        let mut cursor_row = 0;
        let mut cursor_column = 0;
        for (index, line) in logical.iter().enumerate() {
            let mut wrapped = line.wrap(columns, blank);
            if index == cursor_at.0 {
                let offset = cursor_at.1;
                let starts = line.row_starts(columns);
                let mut row = starts.partition_point(|&start| start <= offset).max(1) - 1;
                // Past the text, the cursor goes on in rows of blanks.
                let mut column = offset - starts[row];
                row += column / columns;
                column %= columns;
                while wrapped.len() <= row {
                    if let Some(last) = wrapped.last_mut() {
                        last.wrapped = true;
                    }
                    wrapped.push(Row::new(columns, blank));
                }
                if let Some(last) = wrapped.last_mut() {
                    last.wrapped = false;
                }
                cursor_row = rows.len() + row;
                cursor_column = column;
            }
            rows.extend(wrapped);
        }
        self.history.set_columns(columns);

        // The cursor keeps its distance from the bottom, less the blank rows a shorter
        // screen gives up first; rows come back from history to keep it on a taller one.
        let below = old_lines - 1 - cursor.line.min(old_lines - 1);
        let below = if lines < old_lines {
            below.saturating_sub(old_lines - lines)
        } else {
            below
        };
        let mut target = (lines - 1).saturating_sub(below);
        if target > cursor_row {
            let mut pulled = self.pull_history_rows(columns, blank, target - cursor_row);
            target = cursor_row + pulled.len();
            cursor_row += pulled.len();
            pulled.append(&mut rows);
            rows = pulled;
        }
        let excess = cursor_row.saturating_sub(target);
        for row in rows.drain(..excess) {
            self.history.push(&row);
        }
        cursor_row -= excess;
        rows.truncate(lines);
        rows.resize_with(lines, || Row::new(columns, blank));
        self.main.set_rows(rows, columns);
        (cursor_row, cursor_column.min(columns - 1))
    }

    fn pull_history_rows(&mut self, columns: usize, blank: Style, wanted: usize) -> Vec<Row> {
        let mut batches: Vec<Vec<Row>> = Vec::new();
        let mut pulled_len = 0;
        while pulled_len < wanted {
            let Some(line) = self.history.pop() else {
                break;
            };
            let wrapped = line.wrap(columns, blank);
            pulled_len += wrapped.len();
            batches.push(wrapped);
        }
        let mut pulled = Vec::with_capacity(pulled_len);
        for batch in batches.into_iter().rev() {
            pulled.extend(batch);
        }
        if pulled.len() > wanted {
            let keep = pulled.split_off(pulled.len() - wanted);
            for row in &pulled {
                self.history.push(row);
            }
            pulled = keep;
        }
        pulled
    }
}
