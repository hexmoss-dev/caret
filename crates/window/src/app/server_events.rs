use std::collections::HashMap;
use std::os::unix::ffi::OsStringExt;

use caret_protocol::{
    Answer, Bytes, Command, Message, Question, Request, SessionId, Size, TerminalId,
};

use super::{App, Asked, presets, view};
use crate::cli::{Attach, Start};
use crate::connection::{self, Received};
use crate::state::WindowState;
use crate::tr;

/// Asks the server for a new session, or to show the one `start` names, and what the
/// first tab of a new one runs.
pub(super) fn begin(
    server: &mut connection::Connection,
    start: Start,
) -> (HashMap<u32, Asked>, Command) {
    let mut asked = HashMap::new();
    if let Attach::Session(session) = start.attach {
        server.send(&Request::Attach { session });
        return (asked, Command::default());
    }
    asked.insert(server.ask(Question::NewSession), Asked::Session);
    asked.insert(server.ask(Question::Sessions), Asked::DetachedHint);
    let directory = start.directory.map(|directory| {
        let directory = std::env::current_dir().unwrap_or_default().join(directory);
        Bytes(directory.into_os_string().into_vec())
    });
    let first = Command {
        hold: !start.command.is_empty(),
        argv: start.command,
        directory,
        env: Vec::new(),
    };
    (asked, first)
}

impl App {
    pub(super) fn received(&mut self, received: Received) {
        let message = match received {
            Received::Message(message) => message,
            Received::Lost(reason) => {
                tracing::error!("lost the terminal server: {reason}");
                self.quit();
                return;
            }
        };
        match message {
            Message::Answer { id, answer } => self.answered(id, answer),
            Message::Frame { terminal, frame } => self.tab_frame(terminal, frame),
            Message::Clipboard {
                terminal,
                primary,
                text,
            } if self.tab_of(terminal).is_some() => self.copy(text, primary),
            Message::Title { terminal, title } => self.tab_titled(terminal, title),
            Message::Bell { terminal } => self.bell(terminal),
            Message::Failed { terminal, reason } => {
                tracing::warn!("terminal {terminal:?} failed: {reason}");
                self.toast(tr!("terminal-program-failed"));
            }
            Message::Notification {
                terminal,
                title,
                body,
            } => self.program_notification(terminal, title, body),
            Message::CommandStarted { terminal } => self.command_started(terminal),
            Message::CommandFinished {
                terminal,
                seconds,
                status,
            } => {
                self.command_ended(terminal);
                self.command_finished(terminal, seconds, status);
            }
            Message::TabNamed { terminal, name } => self.tab_named(terminal, name),
            Message::TabProtected {
                terminal,
                protected,
            } => self.tab_protected(terminal, protected),
            Message::TabMoved {
                session,
                terminal,
                index,
            } if self.sessions.contains(&session) => self.tab_moved(terminal, index),
            // A window started on a session it was handed learns it is shown here.
            Message::Attached { session, tabs }
                if self.sessions.is_empty() || self.sessions.contains(&session) =>
            {
                if !self.sessions.contains(&session) {
                    self.sessions.push(session);
                }
                for (index, tab) in (0..).zip(tabs) {
                    self.tab_opened(session, index, tab);
                }
                self.open_first_tab();
                self.session_arrived();
            }
            Message::TabOpened {
                session,
                index,
                tab,
            } if self.sessions.contains(&session) => {
                self.tab_opened(session, index, tab);
                self.session_arrived();
            }
            Message::TabClosed { session, terminal } if self.sessions.contains(&session) => {
                self.tab_closed(terminal);
            }
            Message::SessionClosed { session } => self.session_closed(session),
            Message::DetachSession { session } if self.sessions.contains(&session) => {
                self.detach_session(session);
            }
            Message::Layout { session, tab, root } if self.sessions.contains(&session) => {
                self.tab_layout(tab, root);
            }
            Message::ShowSession { session } => self.show_session(session),
            Message::SessionNamed { session, name } => {
                match name {
                    Some(name) => self.session_names.insert(session, name),
                    None => self.session_names.remove(&session),
                };
                self.retitle();
            }
            Message::SessionColored { session, color } => {
                match color {
                    Some(color) => self.session_colors.insert(session, color),
                    None => self.session_colors.remove(&session),
                };
                self.retitle();
            }
            Message::SessionRemembered {
                session,
                tab,
                profile,
            } if self.sessions.contains(&session) => {
                self.take_up_session(session, tab, profile);
            }
            _ => {}
        }
    }

    /// Does what the window asked the question `id` for with its answer.
    /// Does what the new `session` was asked for.
    fn session_made(&mut self, asked: &Asked, session: SessionId) {
        match *asked {
            Asked::Window(key) => self.tab_into_window(key, session),
            Asked::SessionHere => {
                if self.grid_size.is_none() {
                    self.server.send(&Request::CloseSession { session });
                    return;
                }
                self.arrive(session);
                self.sessions.push(session);
                self.server.send(&Request::Attach { session });
                self.open_tab_in(session, Command::default());
            }
            Asked::TabToSession(key) => {
                if self.tab_of(key).is_none() {
                    self.server.send(&Request::CloseSession { session });
                    return;
                }
                self.sessions.push(session);
                self.server.send(&Request::Attach { session });
                self.move_tab_to(key, session, 0);
            }
            _ => {}
        }
    }

    fn tab_opened_answer(
        &mut self,
        size: Size,
        arrival: Option<&presets::Arrival>,
        terminal: TerminalId,
    ) {
        self.opened = Some(terminal);
        if let Some(arrival) = arrival {
            self.arrange(terminal, &arrival.preset, &arrival.base);
        }
        // The window may have changed size while the tab was opening.
        if let Some(now) = self.grid_size.filter(|&now| now != size) {
            self.server.send(&Request::Resize {
                terminal,
                size: now,
            });
        }
    }

    fn apply_protected_tabs_answer(&mut self, tabs: Vec<(SessionId, TerminalId)>) {
        self.protected_tabs = tabs.into_iter().collect();
        if let Some(mut sheet) = self.chrome.sessions.take() {
            for row in &mut sheet.rows {
                row.protected_tabs = self.session_protected_count(row.session);
            }
            self.chrome.sessions = Some(sheet);
            self.changed();
        }
    }

    fn answer_session_question(&mut self, asked: Asked, answer: Answer) -> Option<(Asked, Answer)> {
        match (asked, answer) {
            (Asked::Session, Answer::Session { session }) => {
                self.sessions.push(session);
                self.server.send(&Request::Attach { session });
                self.open_first_tab();
            }
            (
                asked @ (Asked::Window(_) | Asked::SessionHere | Asked::TabToSession(_)),
                Answer::Session { session },
            ) => self.session_made(&asked, session),
            (Asked::NewMenu(at), Answer::SessionList { sessions }) => {
                self.new_menu(&sessions, at);
            }
            (Asked::TabMenu(key, at), Answer::SessionList { sessions }) => {
                let sections = self.tab_sections(key, &sessions);
                self.show_menu(sections, at);
            }
            (Asked::DetachedHint, Answer::Sessions { sessions }) => {
                self.hint_detached(&sessions);
            }
            (Asked::DetachedCount, Answer::Sessions { sessions }) => {
                self.update_detached_count(&sessions);
            }
            (Asked::SessionList, Answer::SessionList { sessions }) => {
                self.sessions_menu(&sessions);
            }
            (Asked::ProtectedTabs, Answer::ProtectedTabs { tabs }) => {
                self.apply_protected_tabs_answer(tabs);
            }
            (Asked::SessionPrograms(session), Answer::ProgramNames { programs }) => {
                self.session_programs(session, programs);
            }
            pair => return Some(pair),
        }
        None
    }

    fn answer_terminal_question(
        &mut self,
        asked: Asked,
        answer: Answer,
    ) -> Option<(Asked, Answer)> {
        match (asked, answer) {
            (Asked::NextCommand(None), Answer::Command { command }) => self.open_tab(command),
            (Asked::NextCommand(None), _) => self.open_tab(Command::default()),
            (Asked::NextCommand(Some(vertical)), Answer::Command { command }) => {
                self.open_pane(vertical, command);
            }
            (Asked::NextCommand(Some(vertical)), _) => {
                self.open_pane(vertical, Command::default());
            }
            (Asked::Pane, Answer::Opened { terminal }) => self.opened_pane = Some(terminal),
            (Asked::Find(search), Answer::Found { found }) => self.found(search, found),
            (Asked::Copy { primary }, Answer::Text { text }) => {
                if let Some(text) = text.filter(|text| !text.is_empty()) {
                    self.copy(text, primary);
                }
            }
            (Asked::PresetBase(preset), answer) => {
                let base = match answer {
                    Answer::Command { command } => command,
                    _ => Command::default(),
                };
                self.preset_from(&preset, base);
            }
            (Asked::SavedDirectory(terminal), answer) => self.saved_directory(terminal, answer),
            (Asked::SavedCommand(terminal), answer) => self.saved_command(terminal, answer),
            (Asked::Tab(size, arrival), Answer::Opened { terminal }) => {
                self.tab_opened_answer(size, arrival.as_deref(), terminal);
            }
            (Asked::Link, Answer::Link { uri }) => {
                if let Some(uri) = uri.filter(|uri| super::menus::is_openable_link(uri)) {
                    self.ui.open(uri);
                }
            }
            (Asked::Menu(at), Answer::Link { uri }) => self.terminal_menu(at, uri),
            (Asked::Menu(at), _) => self.terminal_menu(at, None),
            pair => return Some(pair),
        }
        None
    }

    fn answer_close_question(&mut self, asked: Asked, answer: Answer) {
        let count = match &answer {
            Answer::Programs { count } => Some(*count),
            _ => None,
        };
        match (asked, answer) {
            (Asked::Busy(terminal), answer) => self.busy(terminal, answer),
            (Asked::TabBusy(key), answer) => self.tab_busy(key, answer),
            (Asked::Closing(terminal), answer) => self.closing_busy(terminal, &answer),
            (Asked::ClosingShared, answer) => self.closing_shared(&answer),
            (
                Asked::CloseDetached {
                    sessions,
                    skipped_protected,
                },
                _,
            ) => self.confirm_close_detached(sessions, skipped_protected, count),
            (
                Asked::CloseSelected {
                    sessions,
                    skipped_protected,
                },
                _,
            ) => self.confirm_close_selected(sessions, skipped_protected, count),
            (Asked::CloseSession(session), Answer::ProgramNames { programs }) => {
                self.confirm_close_session(session, Some(&programs));
            }
            (Asked::CloseSession(session), _) => self.confirm_close_session(session, None),
            // The session may have closed before the server took the question up.
            (
                Asked::Copy { .. }
                | Asked::Find(_)
                | Asked::Link
                | Asked::Pane
                | Asked::Tab(..)
                | Asked::Arranged
                | Asked::DetachedCount
                | Asked::ProtectedTabs
                | Asked::SessionPrograms(_),
                _,
            ) => {}
            (_, answer) => {
                tracing::error!("the server answered {answer:?}");
                self.quit();
            }
        }
    }

    pub(super) fn answered(&mut self, id: u32, answer: Answer) {
        let Some(asked) = self.asked.remove(&id) else {
            return;
        };
        let Some((asked, answer)) = self.answer_session_question(asked, answer) else {
            return;
        };
        let Some((asked, answer)) = self.answer_terminal_question(asked, answer) else {
            return;
        };
        self.answer_close_question(asked, answer);
    }

    /// Drops `session` from an open Sessions dialog and detaches its tabs if shown here.
    fn session_closed(&mut self, session: SessionId) {
        self.session_counts.remove(&session);
        self.protected_tabs.retain(|&(listed, _)| listed != session);
        let was_detached_row = self.chrome.sessions.as_ref().is_some_and(|sheet| {
            sheet.rows.iter().any(|row| {
                row.session == session && row.placement == view::SessionPlacement::Detached
            })
        });
        if let Some(sheet) = &mut self.chrome.sessions {
            sheet.rows.retain(|row| row.session != session);
            sheet.selected.remove(&session);
            self.changed();
        }
        if was_detached_row {
            self.chrome.detached = self.chrome.detached.saturating_sub(1);
            self.changed();
        }
        if self.sessions.contains(&session) {
            self.session_gone(session, false);
        } else {
            let id = self.server.ask(Question::Sessions);
            self.asked.insert(id, Asked::DetachedCount);
        }
    }

    /// Ends the window, and its session unless `detach` keeps it running for another
    /// window to show.
    pub(super) fn end(&mut self, detach: bool) {
        self.end_keeping(detach, &[]);
    }

    /// Closes the window as `end` does, leaving the sessions in `shown_elsewhere` running.
    pub(super) fn end_keeping(&mut self, detach: bool, shown_elsewhere: &[SessionId]) {
        WindowState {
            size: self.floating_size,
            maximized: self.chrome.maximized,
        }
        .save();
        for session in self.sessions.clone() {
            if detach || shown_elsewhere.contains(&session) || self.session_is_protected(session) {
                self.leave_session(session);
            } else {
                self.server.send(&Request::CloseSession { session });
            }
        }
        self.server.finish();
        self.quit();
    }

    /// Asks for the window's first tab once there is a session and a size to give it.
    pub(super) fn open_first_tab(&mut self) {
        if self.sessions.is_empty() || self.grid_size.is_none() {
            return;
        }
        if !self.tabs.is_empty() {
            return;
        }
        if let Some(first) = self.first.take() {
            match self.first_preset.take() {
                Some(name) => self.open_first_preset(&name, first),
                None => self.open_tab(first),
            }
        }
    }
}
