//! Dialogs: asking before what the user may not mean, closing a tab or the window while
//! programs run in it and pasting lines a program will run one by one, and asking for a
//! tab's or a session's name.

mod close;

use caret_protocol::{Request, SessionId, TerminalId, encode};

use super::{App, sessions};
use crate::tr;

/// A dialog over the window: asking before it does what the user may not mean, or for a
/// line of text.
#[derive(Debug)]
pub struct Dialog {
    pub heading: String,
    pub body: String,
    /// The buttons' labels: the first declines, the last does what was asked, and one
    /// between does what it says.
    pub responses: Vec<String>,
    pub appearance: Appearance,
    /// The line of text it asks for, as typed so far.
    pub field: Option<String>,
    /// Row label beside `field` in a form dialog.
    pub field_label: String,
    /// Placeholder text shown while `field` is empty.
    pub placeholder: String,
    /// Live validation error shown beneath `field`.
    pub field_error: Option<String>,
    /// Whether the confirming button stays disabled while `field` is blank.
    pub require_field: bool,
    /// The colours it offers to pick from under the field, and the one picked.
    pub swatches: Vec<u32>,
    pub picked: Option<usize>,
}

/// How the button that does what was asked looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    /// It stops or runs something, so it is coloured to warn.
    Destructive,
    /// It is what the dialog is for.
    Suggested,
}

impl Dialog {
    /// A dialog that asks to confirm.
    pub fn new(heading: &str, body: &str, responses: [&str; 2]) -> Self {
        Self {
            heading: heading.to_owned(),
            body: body.to_owned(),
            responses: responses.map(str::to_owned).to_vec(),
            appearance: Appearance::Destructive,
            field: None,
            field_label: String::new(),
            placeholder: String::new(),
            field_error: None,
            require_field: false,
            swatches: Vec::new(),
            picked: None,
        }
    }

    /// A dialog that asks for a line of text, starting from `text`.
    pub fn asking(heading: &str, body: &str, responses: [&str; 2], text: &str) -> Self {
        Self {
            appearance: Appearance::Suggested,
            field: Some(text.to_owned()),
            ..Self::new(heading, body, responses)
        }
    }

    /// Whether the button at `index` does what was asked.
    pub fn accepts(&self, index: usize) -> bool {
        index + 1 == self.responses.len()
    }
}

/// What the dialog open asks to confirm, or asks for.
pub enum Confirm {
    CloseTab {
        terminal: TerminalId,
        detach_session: Option<SessionId>,
    },
    ClosePane {
        terminal: TerminalId,
        detach_session: Option<SessionId>,
    },
    /// Closing the window, which leaves running the sessions other clients show.
    CloseWindow(Vec<SessionId>),
    /// Closing the window is blocked by protected tabs; only detaching is offered.
    DetachOnlyWindow,
    Paste {
        terminal: TerminalId,
        text: Vec<u8>,
    },
    Rename(TerminalId),
    RenameSession(SessionId),
    CloseSessions(Vec<SessionId>),
    CloseSession(SessionId),
    /// A name to save the tab's layout under.
    SavePreset,
    /// Reset Caret's settings to defaults for this target profile (`None` = global).
    ResetSettings(Option<String>),
}

/// The panes asked whether a program runs in them before the window closes, and the
/// server which sessions other clients show too: those stay running.
pub struct Closing {
    left: usize,
    busy: Vec<TerminalId>,
    shown_elsewhere: Vec<SessionId>,
}

/// The panes of a tab asked whether a program runs in them before it closes.
pub struct TabClosing {
    key: TerminalId,
    left: usize,
    /// The first program found running.
    program: Option<String>,
}

impl App {
    pub(super) fn confirm(&mut self, dialog: Dialog, confirm: Confirm) {
        // A menu, Sessions, or Preferences sheet would stand over or behind the prompt.
        self.close_menu();
        self.chrome.sessions = None;
        self.chrome.preferences = None;
        self.chrome.dialog = Some(dialog);
        self.confirming = Some(confirm);
        self.changed();
    }

    /// Updates the open form dialog's field and runs live validation where applicable.
    pub(super) fn dialog_text_changed(&mut self, text: String) {
        let error = match &self.confirming {
            Some(Confirm::SavePreset) => self.validate_preset_name(&text),
            _ => None,
        };
        if let Some(dialog) = &mut self.chrome.dialog {
            dialog.field = Some(text);
            dialog.field_error = error;
            self.changed();
        }
    }

    /// Does what the dialog's button at `index` says.
    pub(super) fn press_response(&mut self, index: usize) {
        let accepts = self
            .chrome
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.accepts(index));
        if index > 0 && !accepts {
            match self.confirming {
                Some(Confirm::CloseWindow(_)) => {
                    self.dismiss_dialog();
                    self.end(true);
                    return;
                }
                Some(
                    Confirm::CloseSession(session)
                    | Confirm::CloseTab {
                        detach_session: Some(session),
                        ..
                    }
                    | Confirm::ClosePane {
                        detach_session: Some(session),
                        ..
                    },
                ) => {
                    let (_, _, return_sessions, return_preferences) = self.dismiss_dialog();
                    let closing_window = self.sessions == [session];
                    self.detach_session(session);
                    if !closing_window {
                        self.after_dialog(return_preferences, return_sessions);
                    }
                    return;
                }
                _ => {}
            }
        }
        self.respond(accepts);
    }

    fn dismiss_dialog(&mut self) -> (Option<String>, Option<usize>, bool, Option<bool>) {
        let (field, picked) = self
            .chrome
            .dialog
            .take()
            .map_or((None, None), |dialog| (dialog.field, dialog.picked));
        self.confirming = None;
        let return_sessions = std::mem::take(&mut self.return_to_sessions);
        let return_preferences = self.return_to_preferences.take();
        self.changed();
        (field, picked, return_sessions, return_preferences)
    }

    fn after_dialog(&mut self, return_preferences: Option<bool>, return_sessions: bool) {
        if let Some(edit_profile) = return_preferences {
            self.open_preferences_with_target(Some(edit_profile));
        } else if return_sessions {
            self.ask_sessions();
        } else {
            self.focus_terminal_if_clear();
        }
    }

    /// Closes the dialog, doing what it asked if `accepted`.
    pub(super) fn respond(&mut self, accepted: bool) {
        let confirm = self.confirming.take();
        let (field, picked, return_sessions, return_preferences) = self.dismiss_dialog();
        let closing_window = if accepted && let Some(confirm) = confirm {
            self.apply_confirmation(confirm, field, picked)
        } else {
            false
        };
        if !closing_window {
            self.after_dialog(return_preferences, return_sessions);
        }
    }

    fn apply_confirmation(
        &mut self,
        confirm: Confirm,
        field: Option<String>,
        picked: Option<usize>,
    ) -> bool {
        match confirm {
            Confirm::CloseTab { terminal, .. } => {
                self.server.send(&Request::CloseTab { terminal });
            }
            Confirm::ClosePane { terminal, .. } => self.end_pane(terminal),
            Confirm::CloseWindow(shown_elsewhere) => {
                self.end_keeping(false, &shown_elsewhere);
                return true;
            }
            Confirm::DetachOnlyWindow => {
                self.end(true);
                return true;
            }
            Confirm::Paste { terminal, text } => {
                self.server
                    .input(terminal, &encode::paste(&text, false), true);
            }
            Confirm::Rename(terminal) => {
                self.server.send(&Request::NameTab {
                    terminal,
                    name: trimmed_name(field),
                });
            }
            Confirm::CloseSession(session) => {
                let closing_window = self.sessions == [session];
                self.server.send(&Request::CloseSession { session });
                return closing_window;
            }
            Confirm::CloseSessions(sessions) => {
                let closing_window =
                    !self.sessions.is_empty() && self.sessions.iter().all(|s| sessions.contains(s));
                for session in sessions {
                    self.server.send(&Request::CloseSession { session });
                }
                return closing_window;
            }
            Confirm::SavePreset => {
                self.save_preset(trimmed_name(field).unwrap_or_default());
            }
            Confirm::RenameSession(session) => {
                self.rename_session_confirmed(session, field, picked);
            }
            Confirm::ResetSettings(target) => self.apply_reset_settings(target.as_deref()),
        }
        false
    }

    fn rename_session_confirmed(
        &mut self,
        session: SessionId,
        field: Option<String>,
        picked: Option<usize>,
    ) {
        self.server.send(&Request::NameSession {
            session,
            name: trimmed_name(field),
        });
        if let Some(picked) = picked
            && picked != self.session_color_index(session)
        {
            let color = (picked != sessions::automatic_color(session))
                .then(|| u8::try_from(picked).unwrap_or_default());
            self.server.send(&Request::ColorSession { session, color });
        }
    }

    /// Asks for a name for `terminal`'s tab, starting from its custom name (if set).
    pub(super) fn rename_tab(&mut self, terminal: TerminalId) {
        let custom = self.tab_custom_name(terminal).unwrap_or_default();
        let placeholder = self.tab_program_title(terminal);
        let mut dialog = Dialog::asking(
            &tr!("rename-tab"),
            &tr!("rename-tab-body"),
            [&tr!("cancel"), &tr!("rename")],
            &custom,
        );
        dialog.field_label = tr!("name");
        dialog.placeholder = placeholder;
        self.confirm(dialog, Confirm::Rename(terminal));
    }

    pub(super) fn rename_session(&mut self, session: SessionId) {
        if self.server.version < 2 {
            self.return_to_sessions = false;
            self.toast(tr!("naming-sessions-needs-newer-server"));
            return;
        }
        let name = self
            .session_names
            .get(&session)
            .cloned()
            .unwrap_or_default();
        let mut dialog = Dialog::asking(
            &tr!("rename-session"),
            &tr!("rename-session-body"),
            [&tr!("cancel"), &tr!("rename")],
            &name,
        );
        dialog.field_label = tr!("name");
        dialog.placeholder = tr!("session-number", number = session.0);
        if self.config.session_colors {
            dialog.swatches = sessions::COLORS.to_vec();
            dialog.picked = Some(self.session_color_index(session));
        }
        self.confirm(dialog, Confirm::RenameSession(session));
    }

    /// Picks the dialog's colour at `index`.
    pub(super) fn pick_swatch(&mut self, index: usize) {
        if let Some(dialog) = &mut self.chrome.dialog {
            dialog.picked = Some(index);
            self.changed();
        }
    }

    /// Dismisses any pending close prompt for a tab, pane, or session that became protected.
    pub(super) fn cancel_protected_close(&mut self, tab_key: TerminalId) {
        let Some(target) = self.tab_of(tab_key) else {
            return;
        };
        let target_session = self.tabs[target].session;
        let matches = match self.confirming {
            Some(Confirm::CloseTab { terminal, .. } | Confirm::ClosePane { terminal, .. }) => {
                self.tab_of(terminal) == Some(target)
            }
            Some(Confirm::CloseSession(session)) => session == target_session,
            Some(Confirm::CloseSessions(ref sessions)) => sessions.contains(&target_session),
            _ => false,
        };
        if matches {
            self.respond(false);
        }
    }

    /// Closes a dialog about `terminal`, which has gone.
    pub(super) fn forget_confirming(&mut self, terminal: TerminalId) {
        if let Some(
            Confirm::CloseTab {
                terminal: asked, ..
            }
            | Confirm::ClosePane {
                terminal: asked, ..
            }
            | Confirm::Rename(asked)
            | Confirm::Paste {
                terminal: asked, ..
            },
        ) = self.confirming
            && asked == terminal
        {
            self.respond(false);
        }
    }

    /// Pastes `text` into `terminal`, asking first if the program there would run each
    /// line as it arrives: one that does not mark pasted text.
    pub(super) fn paste_into(&mut self, terminal: TerminalId, text: &[u8], bracketed: bool) {
        if !bracketed && text.iter().any(|&byte| byte == b'\n' || byte == b'\r') {
            let dialog = Dialog::new(
                &tr!("paste-several-lines-heading"),
                &tr!("paste-several-lines-body"),
                [&tr!("cancel"), &tr!("paste")],
            );
            let text = text.to_vec();
            self.confirm(dialog, Confirm::Paste { terminal, text });
            return;
        }
        self.stop_glide(terminal);
        self.server
            .input(terminal, &encode::paste(text, bracketed), true);
    }
}

fn trimmed_name(field: Option<String>) -> Option<String> {
    field
        .map(|text| text.trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// Formats tab and pane counts for confirmation and session descriptions.
pub(super) fn format_tab_pane_counts(tabs: u32, panes: u32) -> String {
    let tab_text = tr!("tab-count", count = tabs);
    if panes <= tabs {
        tab_text
    } else {
        let pane_text = tr!("pane-count", count = panes);
        tr!("tab-pane-counts", tabs = &tab_text, panes = &pane_text)
    }
}
