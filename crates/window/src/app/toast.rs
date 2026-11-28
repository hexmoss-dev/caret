//! Toasts: short messages over the bottom of the window that go after a while.

use super::App;
use super::view::Message;
use crate::shortcuts::Action;

impl App {
    /// Shows `text` in a toast with a button that lists the sessions.
    pub(super) fn toast_sessions(&self, text: String, button: String) {
        self.ui
            .toast_action(text, button, Message::Act(Action::Sessions));
    }

    /// Shows `text` in a toast, in place of the one showing.
    pub(super) fn toast(&self, text: String) {
        self.ui.toast(text);
    }
}
