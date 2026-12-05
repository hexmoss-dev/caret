//! Passing the focus between Caret's windows: a window opened from another starts with
//! a token the compositor gave for the key or click that asked for it, which lets it
//! take the focus.

use super::App;

impl App {
    /// Opens another window with `arguments`, with a token to take the focus if the
    /// compositor gives one.
    pub(super) fn open_window(&self, arguments: &[String]) {
        let token = self
            .display()
            .and_then(|display| display.activation_token(Some(crate::APP_ID)));
        super::new_window(arguments, token.as_deref());
    }
}
