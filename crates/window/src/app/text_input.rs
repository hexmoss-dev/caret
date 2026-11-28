//! Input methods: text composed outside the keyboard's keymap, shown at the cursor while
//! it is composed and typed once it is done.

use meridian_toolkit::ImeEvent;

use super::App;

impl App {
    /// The cursor's cell, in logical pixels from the terminal's corner.
    pub(super) fn cursor_cell(&self) -> Option<(f32, f32, f32, f32)> {
        let cursor = self.grid.cursor_in_view()?;
        let scale = self.factor() as f32;
        let cell = self.fonts.cell();
        let (x, y) = self.origin();
        Some((
            (x + i32::from(cursor.point.column) * cell.width) as f32 / scale,
            (y + i32::from(cursor.point.line) * cell.height) as f32 / scale,
            (cell.width as f32 / scale).max(1.0),
            (cell.height as f32 / scale).max(1.0),
        ))
    }

    /// Tells the input method where the cursor is, for it to place what it shows there.
    pub(super) fn place_text_input(&mut self) {
        let Some(cell) = self.cursor_cell() else {
            return;
        };
        if self.ime_cell != Some(cell) {
            self.ime_cell = Some(cell);
            let (x, y, width, height) = cell;
            self.ime.set_cursor_rect(x, y, width, height);
            if self.preedit.is_some() {
                self.changed();
            }
        }
    }

    /// Takes what the input method sends: the text still being composed to show, and the
    /// text done to type.
    pub(super) fn ime(&mut self, event: ImeEvent) {
        match event {
            ImeEvent::Preedit { text, .. } => {
                let preedit = (!text.is_empty()).then_some(text);
                if preedit != self.preedit {
                    self.preedit = preedit;
                    self.changed();
                }
            }
            ImeEvent::Commit(text) => {
                if text.is_empty() {
                    return;
                }
                if let Some(terminal) = self.terminal() {
                    let bottom = self.config.scroll_on_keystroke;
                    if bottom {
                        self.stop_glide(terminal);
                    }
                    self.server.input(terminal, text.as_bytes(), bottom);
                }
            }
            ImeEvent::DeleteSurrounding { .. } => {}
            ImeEvent::Disabled => {
                if self.preedit.take().is_some() {
                    self.changed();
                }
            }
        }
    }
}
