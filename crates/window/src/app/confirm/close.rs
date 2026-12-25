//! Close confirmation flows for tabs, panes, sessions, and windows.

use caret_protocol::{Answer, Question, Request, SessionId, TerminalId};

use super::{Appearance, Closing, Confirm, Dialog, TabClosing, format_tab_pane_counts};
use crate::app::{App, Asked};
use crate::tr;

impl App {
    /// Closes `session`'s tabs and ends their programs, asking first with running programs
    /// and a Detach escape when attached.
    pub(in crate::app) fn close_session(&mut self, session: SessionId) {
        if self.session_is_protected(session) {
            self.return_to_sessions = false;
            self.toast(tr!("session-protected-cannot-close"));
            return;
        }
        if self.server.version < 5 {
            self.confirm_close_session(session, None);
            return;
        }
        let id = self.server.ask(Question::ProgramNames { session });
        self.asked.insert(id, Asked::CloseSession(session));
    }

    pub(in crate::app) fn confirm_close_session(
        &mut self,
        session: SessionId,
        programs: Option<&[String]>,
    ) {
        let name = self.session_label(session);
        let summary = self
            .session_tab_pane_counts(session)
            .map(|(tabs, panes)| format_tab_pane_counts(tabs, panes));
        let body = close_session_body(&name, summary.as_deref(), programs);
        let cancel = tr!("cancel");
        let close = tr!("close");
        let heading = tr!("close-session-named-heading", session = &name);
        let mut dialog = Dialog::new(&heading, &body, [&cancel, &close]);
        if self.sessions.contains(&session) {
            dialog.responses.insert(1, tr!("detach"));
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
                self.toast(tr!("protected-sessions-cannot-close"));
            }
            return None;
        }
        Some((closable, skipped))
    }

    /// Asks before ending the detached `sessions`, with how many programs run in them if the
    /// server can tell. Protected sessions are skipped.
    pub(in crate::app) fn close_detached(
        &mut self,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    ) {
        self.ask_bulk_close(BulkClose::Detached, sessions, skipped_protected);
    }

    pub(in crate::app) fn confirm_close_detached(
        &mut self,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
        programs: Option<u32>,
    ) {
        self.confirm_bulk_close(BulkClose::Detached, sessions, skipped_protected, programs);
    }

    /// Asks before ending the selected `sessions`, with how many programs run in them if the
    /// server can tell. Protected sessions are skipped.
    pub(in crate::app) fn close_selected_sessions(
        &mut self,
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    ) {
        self.ask_bulk_close(BulkClose::Selected, sessions, skipped_protected);
    }

    pub(in crate::app) fn confirm_close_selected(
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
                tr!("close-all-detached-heading"),
                tr!("detached-sessions-will-end", count = count),
                tr!("close-all"),
            ),
            BulkClose::Selected => (
                tr!("close-selected-sessions-heading"),
                tr!("selected-sessions-will-end", count = count),
                tr!("close-selected"),
            ),
        };
        let body = bulk_close_body(ending, programs, skipped_protected);
        let dialog = Dialog::new(&heading, &body, [&tr!("cancel"), &close_label]);
        self.confirm(dialog, Confirm::CloseSessions(sessions));
    }

    /// Closes the tab at `index`, asking first if a program runs in one of its panes.
    pub(in crate::app) fn close_tab(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if tab.protected {
            self.toast(tr!("tab-protected-cannot-close"));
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
    pub(in crate::app) fn tab_busy(&mut self, key: TerminalId, answer: Answer) {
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
            let body = tr!("tab-panes-will-close", count = panes);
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
            &tr!("close-tab-heading"),
            body,
            [&tr!("cancel"), &tr!("close-tab")],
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
    pub(in crate::app) fn close_pane(&mut self, terminal: TerminalId) {
        if self
            .tab_of(terminal)
            .is_some_and(|index| self.tabs[index].protected)
        {
            self.toast(tr!("tab-protected-cannot-close"));
            return;
        }
        let id = self.server.ask(Question::Busy { terminal });
        self.asked.insert(id, Asked::Busy(terminal));
    }

    pub(in crate::app) fn busy(&mut self, terminal: TerminalId, answer: Answer) {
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
            (tr!("close-tab-heading"), tr!("close-tab"))
        } else {
            (tr!("close-pane-heading"), tr!("close-pane"))
        };
        let dialog = Dialog::new(
            &title,
            &stopped(&program, !alone),
            [&tr!("cancel"), &close_label],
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
            Some(program) if !program.is_empty() => {
                tr!(
                    "program-running-session-ends",
                    program = program,
                    session = &name
                )
            }
            Some(_) => tr!("unnamed-program-running-session-ends", session = &name),
            None => tr!("session-ends-with-last-tab", session = &name),
        };
        let cancel = tr!("cancel");
        let close = tr!("close");
        let mut dialog = Dialog::new(&tr!("close-session-heading"), &body, [&cancel, &close]);
        dialog.responses.insert(1, tr!("detach"));
        self.confirm(dialog, confirm);
    }

    /// Ends `terminal`'s program and its pane, and the tab with its last pane.
    pub(super) fn end_pane(&mut self, terminal: TerminalId) {
        // A server from before panes knows only tabs, of one terminal each.
        if self.server.version < 2 {
            self.server.send(&Request::CloseTab { terminal });
        } else {
            self.server.send(&Request::ClosePane { terminal });
        }
    }

    /// Closes the window, asking first if closing would stop programs, or end a session
    /// that is named or one of several. Sessions other clients show stay running.
    pub(in crate::app) fn close(&mut self) {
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
    pub(in crate::app) fn closing_busy(&mut self, terminal: TerminalId, answer: &Answer) {
        let Some(closing) = &mut self.closing else {
            return;
        };
        if let Answer::Busy { program: Some(_) } = answer {
            closing.busy.push(terminal);
        }
        self.closing_answered();
    }

    /// Notes the window's sessions that another client shows too.
    pub(in crate::app) fn closing_shared(&mut self, answer: &Answer) {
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
            tr!("close-all")
        } else {
            tr!("close")
        };
        let cancel = tr!("cancel");
        let detach = tr!("detach");
        let mut dialog = Dialog::new(&tr!("close-window-heading"), body, [&cancel, &close]);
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
        let heading = tr!("protected-tabs-open-heading", count = protected_tabs);
        let body = tr!(
            "protected-tabs-prevent-window-close",
            count = protected_tabs
        );
        let mut dialog = Dialog::new(&heading, &body, [&tr!("cancel"), &tr!("detach")]);
        dialog.appearance = Appearance::Suggested;
        self.confirm(dialog, Confirm::DetachOnlyWindow);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BulkClose {
    Detached,
    Selected,
}

fn close_session_body(name: &str, summary: Option<&str>, programs: Option<&[String]>) -> String {
    match (programs, summary) {
        (Some(running), Some(summary)) if !running.is_empty() => tr!(
            "close-session-running-summary",
            session = name,
            summary = summary,
            programs = format_program_list(running),
        ),
        (Some(running), None) if !running.is_empty() => tr!(
            "close-session-running",
            session = name,
            programs = format_program_list(running),
        ),
        (Some(_), Some(summary)) => {
            tr!(
                "close-session-idle-summary",
                session = name,
                summary = summary
            )
        }
        (Some(_), None) => tr!("close-session-idle", session = name),
        (None, Some(summary)) => {
            tr!(
                "close-session-programs-summary",
                session = name,
                summary = summary
            )
        }
        (None, None) => tr!("close-session-programs", session = name),
    }
}

/// Formats the body of a bulk session close dialog with optional running-program and
/// skipped-protected counts.
fn bulk_close_body(ending: String, programs: Option<u32>, skipped_protected: u32) -> String {
    let mut body = match programs.filter(|&programs| programs > 0) {
        Some(programs) => {
            let running = tr!("programs-in-sessions-will-stop", count = programs);
            format!("{ending} {running}")
        }
        None => ending,
    };
    if skipped_protected > 0 {
        let kept = tr!("protected-sessions-stay-open", count = skipped_protected);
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
        return Some(tr!("sessions-end-with-window", count = count));
    }
    if let Some(name) = named {
        return Some(tr!("session-ends-with-window", session = name));
    }
    if ending_tabs > 1 {
        return Some(tr!("window-tabs-will-close", count = ending_tabs));
    }
    if ending_panes > 1 {
        return Some(tr!("window-panes-will-close", count = ending_panes));
    }
    None
}

fn close_window_busy_body(busy: u32, several: Option<u32>, named: Option<&str>) -> String {
    if let Some(count) = several {
        let ending_text = tr!("sessions-end-with-window", count = count);
        let running_text = tr!("programs-in-sessions-will-stop", count = busy);
        return format!("{ending_text} {running_text}");
    }
    if let Some(name) = named {
        let ending_text = tr!("session-ends-with-window", session = name);
        let running_text = tr!("programs-in-session-will-stop", count = busy);
        return format!("{ending_text} {running_text}");
    }
    tr!("programs-in-window-will-stop", count = busy)
}

/// Formats up to three running program names for confirmation prompts.
fn format_program_list(programs: &[String]) -> String {
    const SHOWN: usize = 3;
    let shown: Vec<&str> = programs.iter().take(SHOWN).map(String::as_str).collect();
    if programs.len() <= SHOWN {
        shown.join(", ")
    } else {
        let more = (programs.len() - SHOWN) as u32;
        tr!(
            "programs-and-more",
            programs = shown.join(", "),
            more = more
        )
    }
}

/// Says `program` runs in the tab, or the `pane`, and will be stopped.
fn stopped(program: &str, pane: bool) -> String {
    match (program.is_empty(), pane) {
        (true, false) => tr!("unnamed-program-running-in-tab"),
        (true, true) => tr!("unnamed-program-running-in-pane"),
        (false, false) => tr!("program-running-in-tab", program = program),
        (false, true) => tr!("program-running-in-pane", program = program),
    }
}
