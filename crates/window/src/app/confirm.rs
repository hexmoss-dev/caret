//! Dialogs: asking before what the user may not mean, closing a tab or the window while
//! programs run in it and pasting lines a program will run one by one, and asking for a
//! tab's or a session's name.

use caret_protocol::{Answer, Question, Request, SessionId, TerminalId, encode};
use gettextrs::gettext;

use super::{App, Asked, sessions};
use crate::i18n::{gettext_f, ngettext_f};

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
            &gettext("Rename Tab"),
            &gettext("Without a name, the tab shows the program’s title."),
            [&gettext("Cancel"), &gettext("Rename")],
            &custom,
        );
        dialog.field_label = gettext("Name");
        dialog.placeholder = placeholder;
        self.confirm(dialog, Confirm::Rename(terminal));
    }

    pub(super) fn rename_session(&mut self, session: SessionId) {
        if self.server.version < 2 {
            self.return_to_sessions = false;
            self.toast(gettext("Naming sessions needs a newer terminal server"));
            return;
        }
        let name = self
            .session_names
            .get(&session)
            .cloned()
            .unwrap_or_default();
        let mut dialog = Dialog::asking(
            &gettext("Rename Session"),
            &gettext("Without a name, the session is known by its number."),
            [&gettext("Cancel"), &gettext("Rename")],
            &name,
        );
        dialog.field_label = gettext("Name");
        dialog.placeholder = gettext_f("Session {number}", &[("number", &session.0.to_string())]);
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

    /// Closes `session`'s tabs and ends their programs, asking first with running programs
    /// and a Detach escape when attached.
    pub(super) fn close_session(&mut self, session: SessionId) {
        if self.session_is_protected(session) {
            self.return_to_sessions = false;
            self.toast(gettext(
                "This session has a protected tab. Unprotect it before closing.",
            ));
            return;
        }
        if self.server.version < 5 {
            self.confirm_close_session(session, None);
            return;
        }
        let id = self.server.ask(Question::ProgramNames { session });
        self.asked.insert(id, Asked::CloseSession(session));
    }

    pub(super) fn confirm_close_session(
        &mut self,
        session: SessionId,
        programs: Option<&[String]>,
    ) {
        let name = self.session_label(session);
        let summary = self
            .session_tab_pane_counts(session)
            .map(|(tabs, panes)| format_tab_pane_counts(tabs, panes));
        let body = close_session_body(&name, summary.as_deref(), programs);
        let cancel = gettext("Cancel");
        let close = gettext("Close Session");
        let heading = gettext_f("Close “{session}”?", &[("session", &name)]);
        let mut dialog = Dialog::new(&heading, &body, [&cancel, &close]);
        if self.sessions.contains(&session) {
            dialog.responses.insert(1, gettext("Detach"));
        }
        self.confirm(dialog, Confirm::CloseSession(session));
    }

    fn session_tab_pane_counts(&self, session: SessionId) -> Option<(u32, u32)> {
        if self.sessions.contains(&session) {
            let mut tabs = 0_u32;
            let mut panes = 0_u32;
            for tab in self.tabs.iter().filter(|tab| tab.session == session) {
                tabs += 1;
                panes += u32::try_from(tab.panes.len()).unwrap_or(u32::MAX);
            }
            if tabs > 0 {
                return Some((tabs, panes));
            }
        }
        self.session_counts.get(&session).copied()
    }

    /// Filters out protected sessions, counting skipped ones and warning if none remain.
    fn partition_closable_sessions(
        &mut self,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    ) -> Option<(Vec<SessionId>, u32)> {
        let mut closable = Vec::with_capacity(sessions.len());
        let mut skipped = skipped_protected;
        for session in sessions {
            if self.session_is_protected(session) {
                skipped = skipped.saturating_add(1);
            } else {
                closable.push(session);
            }
        }
        if closable.is_empty() {
            self.return_to_sessions = false;
            if skipped > 0 {
                self.toast(gettext(
                    "Protected sessions cannot be closed. Unprotect their tabs first.",
                ));
            }
            return None;
        }
        Some((closable, skipped))
    }

    /// Asks before ending the detached `sessions`, with how many programs run in them if the
    /// server can tell. Protected sessions are skipped.
    pub(super) fn close_detached(&mut self, sessions: Vec<SessionId>, skipped_protected: u32) {
        self.ask_bulk_close(BulkClose::Detached, sessions, skipped_protected);
    }

    pub(super) fn confirm_close_detached(
        &mut self,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
        programs: Option<u32>,
    ) {
        self.confirm_bulk_close(BulkClose::Detached, sessions, skipped_protected, programs);
    }

    /// Asks before ending the selected `sessions`, with how many programs run in them if the
    /// server can tell. Protected sessions are skipped.
    pub(super) fn close_selected_sessions(
        &mut self,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    ) {
        self.ask_bulk_close(BulkClose::Selected, sessions, skipped_protected);
    }

    pub(super) fn confirm_close_selected(
        &mut self,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
        programs: Option<u32>,
    ) {
        self.confirm_bulk_close(BulkClose::Selected, sessions, skipped_protected, programs);
    }

    fn ask_bulk_close(
        &mut self,
        kind: BulkClose,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    ) {
        let Some((closable, skipped)) =
            self.partition_closable_sessions(sessions, skipped_protected)
        else {
            return;
        };
        if kind == BulkClose::Selected && closable.len() == 1 && skipped == 0 {
            self.close_session(closable[0]);
            return;
        }
        if self.server.version < 3 {
            self.confirm_bulk_close(kind, closable, skipped, None);
            return;
        }
        let id = self.server.ask(Question::Programs {
            sessions: closable.clone(),
        });
        let asked = match kind {
            BulkClose::Detached => Asked::CloseDetached {
                sessions: closable,
                skipped_protected: skipped,
            },
            BulkClose::Selected => Asked::CloseSelected {
                sessions: closable,
                skipped_protected: skipped,
            },
        };
        self.asked.insert(id, asked);
    }

    fn confirm_bulk_close(
        &mut self,
        kind: BulkClose,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
        programs: Option<u32>,
    ) {
        let count = sessions.len() as u32;
        let (heading, ending, close_label) = match kind {
            BulkClose::Detached => (
                gettext("Close All Detached?"),
                ngettext_f(
                    "{count} detached session will end.",
                    "{count} detached sessions will end.",
                    count,
                    &[("count", &count.to_string())],
                ),
                gettext("Close All"),
            ),
            BulkClose::Selected => (
                gettext("Close Selected Sessions?"),
                ngettext_f(
                    "{count} selected session will end.",
                    "{count} selected sessions will end.",
                    count,
                    &[("count", &count.to_string())],
                ),
                gettext("Close Selected"),
            ),
        };
        let body = bulk_close_body(ending, programs, skipped_protected);
        let dialog = Dialog::new(&heading, &body, [&gettext("Cancel"), &close_label]);
        self.confirm(dialog, Confirm::CloseSessions(sessions));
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

    /// Closes the tab at `index`, asking first if a program runs in one of its panes.
    pub(super) fn close_tab(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if tab.protected {
            self.toast(gettext(
                "This tab is protected. Unprotect it before closing.",
            ));
            return;
        }
        let (key, panes) = (tab.key, tab.root.panes());
        if self.closing_tabs.iter().any(|closing| closing.key == key) {
            return;
        }
        self.closing_tabs.push(TabClosing {
            key,
            left: panes.len(),
            program: None,
        });
        for terminal in panes {
            let id = self.server.ask(Question::Busy { terminal });
            self.asked.insert(id, Asked::TabBusy(key));
        }
    }

    /// Counts a pane's answer to whether a program runs in it, and once every pane of
    /// the tab has answered, closes it or asks.
    pub(super) fn tab_busy(&mut self, key: TerminalId, answer: Answer) {
        let Some(at) = self
            .closing_tabs
            .iter()
            .position(|closing| closing.key == key)
        else {
            return;
        };
        let closing = &mut self.closing_tabs[at];
        closing.left -= 1;
        if let Answer::Busy {
            program: Some(program),
        } = answer
        {
            closing.program.get_or_insert(program);
        }
        if closing.left > 0 {
            return;
        }
        let program = self.closing_tabs.remove(at).program;
        self.finish_tab_close(key, program);
    }

    fn finish_tab_close(&mut self, key: TerminalId, program: Option<String>) {
        let Some(index) = self.tab_of(key) else {
            return;
        };
        if self.tabs[index].protected {
            return;
        }
        let session = self.tabs[index].session;
        let panes = self.tabs[index].panes.len() as u32;
        if self.is_last_tab_of_named_session(session) {
            self.confirm_close_last_named_tab(
                session,
                program.as_deref(),
                Confirm::CloseTab {
                    terminal: key,
                    detach_session: Some(session),
                },
            );
            return;
        }
        if let Some(program) = program {
            self.confirm_close_tab(key, &stopped(&program, false));
        } else if panes > 1 {
            let body = ngettext_f(
                "{count} pane in this tab will be closed.",
                "{count} panes in this tab will be closed.",
                panes,
                &[("count", &panes.to_string())],
            );
            self.confirm_close_tab(key, &body);
        } else {
            self.server.send(&Request::CloseTab { terminal: key });
        }
    }

    fn is_last_tab_of_named_session(&self, session: SessionId) -> bool {
        self.session_names.contains_key(&session)
            && self
                .tabs
                .iter()
                .filter(|tab| tab.session == session)
                .count()
                == 1
    }

    fn confirm_close_tab(&mut self, key: TerminalId, body: &str) {
        let dialog = Dialog::new(
            &gettext("Close Tab?"),
            body,
            [&gettext("Cancel"), &gettext("Close Tab")],
        );
        self.confirm(
            dialog,
            Confirm::CloseTab {
                terminal: key,
                detach_session: None,
            },
        );
    }

    /// Closes `terminal`'s pane, asking first if a program runs in it.
    pub(super) fn close_pane(&mut self, terminal: TerminalId) {
        if self
            .tab_of(terminal)
            .is_some_and(|index| self.tabs[index].protected)
        {
            self.toast(gettext(
                "This tab is protected. Unprotect it before closing.",
            ));
            return;
        }
        let id = self.server.ask(Question::Busy { terminal });
        self.asked.insert(id, Asked::Busy(terminal));
    }

    pub(super) fn busy(&mut self, terminal: TerminalId, answer: Answer) {
        let Some(index) = self.tab_of(terminal) else {
            return;
        };
        if self.tabs[index].protected {
            return;
        }
        let alone = self.tabs[index].panes.len() == 1;
        let session = self.tabs[index].session;
        let program = match answer {
            Answer::Busy { program } => program,
            _ => None,
        };
        if alone && self.is_last_tab_of_named_session(session) {
            self.confirm_close_last_named_tab(
                session,
                program.as_deref(),
                Confirm::ClosePane {
                    terminal,
                    detach_session: Some(session),
                },
            );
            return;
        }
        let Some(program) = program else {
            self.end_pane(terminal);
            return;
        };
        let (title, close_label) = if alone {
            (gettext("Close Tab?"), gettext("Close Tab"))
        } else {
            (gettext("Close Pane?"), gettext("Close Pane"))
        };
        let dialog = Dialog::new(
            &title,
            &stopped(&program, !alone),
            [&gettext("Cancel"), &close_label],
        );
        self.confirm(
            dialog,
            Confirm::ClosePane {
                terminal,
                detach_session: None,
            },
        );
    }

    fn confirm_close_last_named_tab(
        &mut self,
        session: SessionId,
        program: Option<&str>,
        confirm: Confirm,
    ) {
        let name = self.session_label(session);
        let body = match program {
            Some(program) if !program.is_empty() => gettext_f(
                "“{program}” is still running, and the session “{session}” will end with its last tab.",
                &[("program", program), ("session", &name)],
            ),
            Some(_) => gettext_f(
                "A program is still running, and the session “{session}” will end with its last tab.",
                &[("session", &name)],
            ),
            None => gettext_f(
                "The session “{session}” will end with its last tab.",
                &[("session", &name)],
            ),
        };
        let cancel = gettext("Cancel");
        let close = gettext("Close Session");
        let mut dialog = Dialog::new(&gettext("Close Session?"), &body, [&cancel, &close]);
        dialog.responses.insert(1, gettext("Detach"));
        self.confirm(dialog, confirm);
    }

    /// Ends `terminal`'s program and its pane, and the tab with its last pane.
    fn end_pane(&mut self, terminal: TerminalId) {
        // A server from before panes knows only tabs, of one terminal each.
        if self.server.version < 2 {
            self.server.send(&Request::CloseTab { terminal });
        } else {
            self.server.send(&Request::ClosePane { terminal });
        }
    }

    /// Closes the window, asking first if closing would stop programs, or end a session
    /// that is named or one of several. Sessions other clients show stay running.
    pub(super) fn close(&mut self) {
        if self.closing.is_some() {
            return;
        }
        if self.config.close_detaches || self.tabs.is_empty() {
            self.end(self.config.close_detaches);
            return;
        }
        let panes: Vec<TerminalId> = self.tabs.iter().flat_map(|tab| tab.root.panes()).collect();
        self.closing = Some(Closing {
            left: panes.len() + 1,
            busy: Vec::new(),
            shown_elsewhere: Vec::new(),
        });
        for terminal in panes {
            let id = self.server.ask(Question::Busy { terminal });
            self.asked.insert(id, Asked::Closing(terminal));
        }
        let id = self.server.ask(Question::Sessions);
        self.asked.insert(id, Asked::ClosingShared);
    }

    /// Counts a pane's answer to whether a program runs in it.
    pub(super) fn closing_busy(&mut self, terminal: TerminalId, answer: &Answer) {
        let Some(closing) = &mut self.closing else {
            return;
        };
        if let Answer::Busy { program: Some(_) } = answer {
            closing.busy.push(terminal);
        }
        self.closing_answered();
    }

    /// Notes the window's sessions that another client shows too.
    pub(super) fn closing_shared(&mut self, answer: &Answer) {
        let Some(closing) = &mut self.closing else {
            return;
        };
        if let Answer::Sessions { sessions } = answer {
            closing.shown_elsewhere = sessions
                .iter()
                .filter(|info| info.clients > 1 && self.sessions.contains(&info.session))
                .map(|info| info.session)
                .collect();
        }
        self.closing_answered();
    }

    /// Once every question is answered, closes the window or asks.
    fn closing_answered(&mut self) {
        let Some(closing) = &mut self.closing else {
            return;
        };
        closing.left -= 1;
        if closing.left > 0 {
            return;
        }
        let Some(closing) = self.closing.take() else {
            return;
        };
        let shown_elsewhere = closing.shown_elsewhere;
        let ending: Vec<SessionId> = self
            .sessions
            .iter()
            .copied()
            .filter(|session| !shown_elsewhere.contains(session))
            .collect();
        let (protected_tabs, ending_tabs, ending_panes) = self.ending_counts(&ending);
        if protected_tabs > 0 {
            self.confirm_protected_window_close(protected_tabs);
            return;
        }
        let busy = closing
            .busy
            .iter()
            .filter(|&&terminal| {
                self.tab_of(terminal)
                    .is_some_and(|index| ending.contains(&self.tabs[index].session))
            })
            .count() as u32;
        let several = ending.len() > 1;
        let named = ending
            .iter()
            .find_map(|session| self.session_names.get(session).cloned());
        let Some(body) = close_window_body(
            busy,
            several.then_some(ending.len() as u32),
            named.as_deref(),
            ending_tabs,
            ending_panes,
        ) else {
            self.end_keeping(false, &shown_elsewhere);
            return;
        };
        self.confirm_window_close(&body, several, shown_elsewhere);
    }

    fn confirm_window_close(&mut self, body: &str, several: bool, shown_elsewhere: Vec<SessionId>) {
        let close = if several {
            gettext("Close All")
        } else {
            gettext("Close Window")
        };
        let cancel = gettext("Cancel");
        let detach = gettext("Detach");
        let mut dialog = Dialog::new(&gettext("Close Window?"), body, [&cancel, &close]);
        dialog.responses.insert(1, detach);
        self.confirm(dialog, Confirm::CloseWindow(shown_elsewhere));
    }

    fn ending_counts(&self, ending: &[SessionId]) -> (u32, u32, u32) {
        let mut protected = 0_u32;
        let mut tabs = 0_u32;
        let mut panes = 0_u32;
        for tab in self.tabs.iter().filter(|tab| ending.contains(&tab.session)) {
            tabs = tabs.saturating_add(1);
            panes = panes.saturating_add(u32::try_from(tab.panes.len()).unwrap_or(u32::MAX));
            if tab.protected {
                protected = protected.saturating_add(1);
            }
        }
        (protected, tabs, panes)
    }

    fn confirm_protected_window_close(&mut self, protected_tabs: u32) {
        let heading = ngettext_f(
            "Protected Tab Open",
            "Protected Tabs Open",
            protected_tabs,
            &[],
        );
        let body = ngettext_f(
            "{count} protected tab prevents closing this window. Detach to keep it running, or unprotect the tab first.",
            "{count} protected tabs prevent closing this window. Detach to keep them running, or unprotect the tabs first.",
            protected_tabs,
            &[("count", &protected_tabs.to_string())],
        );
        let mut dialog = Dialog::new(&heading, &body, [&gettext("Cancel"), &gettext("Detach")]);
        dialog.appearance = Appearance::Suggested;
        self.confirm(dialog, Confirm::DetachOnlyWindow);
    }

    /// Pastes `text` into `terminal`, asking first if the program there would run each
    /// line as it arrives: one that does not mark pasted text.
    pub(super) fn paste_into(&mut self, terminal: TerminalId, text: &[u8], bracketed: bool) {
        if !bracketed && text.iter().any(|&byte| byte == b'\n' || byte == b'\r') {
            let dialog = Dialog::new(
                &gettext("Paste Several Lines?"),
                &gettext(
                    "The program here does not mark pasted text, so each line runs as if typed and entered.",
                ),
                [&gettext("Cancel"), &gettext("Paste")],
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum BulkClose {
    Detached,
    Selected,
}

fn trimmed_name(field: Option<String>) -> Option<String> {
    field
        .map(|text| text.trim().to_owned())
        .filter(|name| !name.is_empty())
}

fn close_session_body(name: &str, summary: Option<&str>, programs: Option<&[String]>) -> String {
    match (programs, summary) {
        (Some(running), Some(summary)) if !running.is_empty() => gettext_f(
            "“{session}” ({summary}) is running {programs}. Closing it will stop them.",
            &[
                ("session", name),
                ("summary", summary),
                ("programs", &format_program_list(running)),
            ],
        ),
        (Some(running), None) if !running.is_empty() => gettext_f(
            "“{session}” is running {programs}. Closing it will stop them.",
            &[
                ("session", name),
                ("programs", &format_program_list(running)),
            ],
        ),
        (Some(_), Some(summary)) => gettext_f(
            "“{session}” ({summary}) has no running programs and will be closed.",
            &[("session", name), ("summary", summary)],
        ),
        (Some(_), None) => gettext_f(
            "“{session}” has no running programs and will be closed.",
            &[("session", name)],
        ),
        (None, Some(summary)) => gettext_f(
            "The programs in “{session}” ({summary}) will be stopped.",
            &[("session", name), ("summary", summary)],
        ),
        (None, None) => gettext_f(
            "The programs in the tabs of “{session}” will be stopped.",
            &[("session", name)],
        ),
    }
}

/// Formats the body of a bulk session close dialog with optional running-program and
/// skipped-protected counts.
fn bulk_close_body(ending: String, programs: Option<u32>, skipped_protected: u32) -> String {
    let mut body = match programs.filter(|&programs| programs > 0) {
        Some(programs) => {
            let running = ngettext_f(
                "{count} program in them will be stopped.",
                "{count} programs in them will be stopped.",
                programs,
                &[("count", &programs.to_string())],
            );
            format!("{ending} {running}")
        }
        None => ending,
    };
    if skipped_protected > 0 {
        let kept = ngettext_f(
            "{count} protected session will stay open.",
            "{count} protected sessions will stay open.",
            skipped_protected,
            &[("count", &skipped_protected.to_string())],
        );
        body.push(' ');
        body.push_str(&kept);
    }
    body
}

/// Formats the Close Window alert body, returning `None` when closing needs no confirmation.
fn close_window_body(
    busy: u32,
    several: Option<u32>,
    named: Option<&str>,
    ending_tabs: u32,
    ending_panes: u32,
) -> Option<String> {
    if busy > 0 {
        return Some(close_window_busy_body(busy, several, named));
    }
    if let Some(count) = several {
        return Some(ngettext_f(
            "{count} session will end with this window.",
            "{count} sessions will end with this window.",
            count,
            &[("count", &count.to_string())],
        ));
    }
    if let Some(name) = named {
        return Some(gettext_f(
            "The session “{session}” will end with this window.",
            &[("session", name)],
        ));
    }
    if ending_tabs > 1 {
        return Some(ngettext_f(
            "{count} tab in this window will be closed.",
            "{count} tabs in this window will be closed.",
            ending_tabs,
            &[("count", &ending_tabs.to_string())],
        ));
    }
    if ending_panes > 1 {
        return Some(ngettext_f(
            "{count} pane in this window will be closed.",
            "{count} panes in this window will be closed.",
            ending_panes,
            &[("count", &ending_panes.to_string())],
        ));
    }
    None
}

fn close_window_busy_body(busy: u32, several: Option<u32>, named: Option<&str>) -> String {
    if let Some(count) = several {
        let ending_text = ngettext_f(
            "{count} session will end with this window.",
            "{count} sessions will end with this window.",
            count,
            &[("count", &count.to_string())],
        );
        let running_text = ngettext_f(
            "{count} program in them will be stopped.",
            "{count} programs in them will be stopped.",
            busy,
            &[("count", &busy.to_string())],
        );
        return format!("{ending_text} {running_text}");
    }
    if let Some(name) = named {
        let ending_text = gettext_f(
            "The session “{session}” will end with this window.",
            &[("session", name)],
        );
        let running_text = ngettext_f(
            "A program running in it will be stopped.",
            "{count} programs running in it will be stopped.",
            busy,
            &[("count", &busy.to_string())],
        );
        return format!("{ending_text} {running_text}");
    }
    ngettext_f(
        "A program is still running in this window and will be stopped.",
        "{count} programs are still running in this window and will be stopped.",
        busy,
        &[("count", &busy.to_string())],
    )
}

/// Formats tab and pane counts for confirmation and session descriptions.
pub(super) fn format_tab_pane_counts(tabs: u32, panes: u32) -> String {
    let tab_text = ngettext_f(
        "{count} tab",
        "{count} tabs",
        tabs,
        &[("count", &tabs.to_string())],
    );
    if panes <= tabs {
        tab_text
    } else {
        let pane_text = ngettext_f(
            "{count} pane",
            "{count} panes",
            panes,
            &[("count", &panes.to_string())],
        );
        gettext_f(
            "{tabs}, {panes}",
            &[("tabs", &tab_text), ("panes", &pane_text)],
        )
    }
}

/// Formats up to three running program names for confirmation prompts.
fn format_program_list(programs: &[String]) -> String {
    const SHOWN: usize = 3;
    let shown: Vec<&str> = programs.iter().take(SHOWN).map(String::as_str).collect();
    if programs.len() <= SHOWN {
        shown.join(", ")
    } else {
        let more = (programs.len() - SHOWN) as u32;
        gettext_f(
            "{programs} and {more} more",
            &[("programs", &shown.join(", ")), ("more", &more.to_string())],
        )
    }
}

/// Says `program` runs in the tab, or the `pane`, and will be stopped.
fn stopped(program: &str, pane: bool) -> String {
    let named = [("program", program)];
    match (program.is_empty(), pane) {
        (true, false) => gettext("A program is still running in this tab and will be stopped."),
        (true, true) => gettext("A program is still running in this pane and will be stopped."),
        (false, false) => gettext_f(
            "“{program}” is still running in this tab and will be stopped.",
            &named,
        ),
        (false, true) => gettext_f(
            "“{program}” is still running in this pane and will be stopped.",
            &named,
        ),
    }
}
