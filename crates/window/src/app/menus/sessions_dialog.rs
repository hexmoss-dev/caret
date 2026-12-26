//! Sessions dialog actions, session list state, and detached-session menus.

use caret_protocol::{Question, Request, SessionEntry, SessionId, SessionInfo};

use super::{Choice, Item, act_item, item};
use crate::app::confirm::format_tab_pane_counts;
use crate::app::view::{SessionPlacement, SessionRow, SessionsSheet};
use crate::app::{App, Asked};
use crate::config::SessionListClick;
use crate::shortcuts::Action;
use crate::tr;

impl App {
    /// Asks for the sessions, to list them in a menu.
    pub(in super::super) fn ask_sessions(&mut self) {
        if self.server.version < 2 {
            self.toast(tr!("listing-sessions-needs-newer-server"));
            return;
        }
        if self.server.version >= 7 {
            let id = self.server.ask(Question::ProtectedTabs);
            self.asked.insert(id, Asked::ProtectedTabs);
        }
        let id = self.server.ask(Question::SessionList);
        self.asked.insert(id, Asked::SessionList);
    }

    /// Closes the Sessions dialog and returns focus to the terminal when nothing else is open.
    pub(in super::super) fn close_sessions_dialog(&mut self) {
        if self.chrome.sessions.take().is_some() {
            self.changed();
            self.focus_terminal_if_clear();
        }
    }

    /// Opens and focuses the search bar in the open Sessions dialog.
    pub(in super::super) fn open_session_search(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && !sheet.selecting
            && !sheet.rows.is_empty()
        {
            if !sheet.search_open {
                sheet.search_open = true;
                self.changed();
            }
            self.ui.focus("sessions-filter");
        }
    }

    /// Reveals the Sessions dialog search bar and appends typed text while moving the caret
    /// to the end so further typing continues cleanly.
    pub(in super::super) fn type_session_search(&mut self, text: &str) {
        if let Some(sheet) = &mut self.chrome.sessions
            && !sheet.selecting
            && !sheet.rows.is_empty()
        {
            sheet.search_open = true;
            sheet.filter.push_str(text);
            self.changed();
            self.ui.focus_typing("sessions-filter");
        }
    }

    /// Hides and clears the search bar in the open Sessions dialog.
    pub(in super::super) fn close_session_search(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && (sheet.search_open || !sheet.filter.is_empty())
        {
            sheet.search_open = false;
            sheet.filter.clear();
            self.changed();
        }
    }

    /// Updates the filter text in the open Sessions dialog.
    pub(in super::super) fn session_filter_changed(&mut self, filter: String) {
        if let Some(sheet) = &mut self.chrome.sessions
            && sheet.filter != filter
        {
            if !filter.is_empty() {
                sheet.search_open = true;
            }
            sheet.filter = filter;
            self.changed();
        }
    }

    /// Opens the first session matching the current Sessions filter on Enter.
    pub(in super::super) fn session_filter_submit(&mut self) {
        let first = self.chrome.sessions.as_ref().and_then(|sheet| {
            [
                SessionPlacement::Here,
                SessionPlacement::Elsewhere,
                SessionPlacement::Detached,
            ]
            .into_iter()
            .find_map(|placement| {
                sheet.rows.iter().find_map(|row| {
                    (row.placement == placement
                        && crate::app::view::sessions_sheet::session_row_matches(
                            row,
                            &sheet.filter,
                        ))
                    .then_some(row.session)
                })
            })
        });
        if let Some(session) = first {
            self.choose(Choice::ListedSession(session));
        }
    }

    /// Enters selection mode in the open Sessions dialog.
    pub(in super::super) fn start_session_selection(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && !sheet.selecting
        {
            sheet.selecting = true;
            sheet.search_open = false;
            sheet.filter.clear();
            sheet.selected.clear();
            self.changed();
        }
    }

    /// Leaves selection mode and clears the selection in the open Sessions dialog.
    pub(in super::super) fn exit_session_selection(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && (sheet.selecting || !sheet.selected.is_empty())
        {
            sheet.selecting = false;
            sheet.selected.clear();
            self.changed();
        }
    }

    /// Toggles `session` in the Sessions dialog selection.
    pub(in super::super) fn toggle_session_selection(&mut self, session: SessionId) {
        if let Some(sheet) = &mut self.chrome.sessions {
            sheet.selecting = true;
            if !sheet.selected.remove(&session) {
                sheet.selected.insert(session);
            }
            self.changed();
        }
    }

    pub(super) fn select_session_row(&mut self, session: SessionId) {
        if let Some(sheet) = &mut self.chrome.sessions {
            sheet.selecting = true;
            sheet.search_open = false;
            sheet.filter.clear();
            sheet.selected.insert(session);
            self.changed();
        }
    }

    /// Selects every session listed in the open Sessions dialog.
    pub(in super::super) fn select_all_sessions(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && !sheet.rows.is_empty()
        {
            sheet.selecting = true;
            sheet.search_open = false;
            sheet.filter.clear();
            sheet.selected = sheet.rows.iter().map(|row| row.session).collect();
            self.changed();
        }
    }

    /// Clears the selection while keeping selection mode open.
    pub(in super::super) fn deselect_all_sessions(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && !sheet.selected.is_empty()
        {
            sheet.selected.clear();
            self.changed();
        }
    }

    /// Detaches all selected sessions that are currently attached to this window.
    pub(super) fn detach_selected_sessions(&mut self, sessions: Vec<SessionId>) {
        let here: Vec<SessionId> = sessions
            .into_iter()
            .filter(|session| self.sessions.contains(session))
            .collect();
        for session in here {
            if !self.sessions.contains(&session) {
                continue;
            }
            let closing_window = self.sessions == [session];
            self.detach_session(session);
            if closing_window {
                return;
            }
        }
        self.exit_session_selection();
        if self.chrome.sessions.is_some() {
            self.ask_sessions();
        }
    }

    /// Updates running program names for `session` while the Sessions dialog is open.
    pub(in super::super) fn session_programs(&mut self, session: SessionId, programs: Vec<String>) {
        if let Some(sheet) = &mut self.chrome.sessions
            && let Some(row) = sheet.rows.iter_mut().find(|row| row.session == session)
        {
            row.programs = Some(programs);
            self.changed();
        }
    }

    /// Closes idle unnamed detached sessions that have no running programs.
    pub(super) fn close_idle_detached(&mut self, sessions: &[SessionId]) {
        let closable: Vec<SessionId> = sessions
            .iter()
            .copied()
            .filter(|&session| !self.session_is_protected(session))
            .collect();
        if closable.is_empty() {
            return;
        }
        let count = u32::try_from(closable.len()).unwrap_or(u32::MAX);
        for &session in &closable {
            self.server.send(&Request::CloseSession { session });
        }
        if let Some(sheet) = &mut self.chrome.sessions {
            sheet.rows.retain(|row| !closable.contains(&row.session));
            sheet.selected.retain(|session| !closable.contains(session));
        }
        self.chrome.detached = self.chrome.detached.saturating_sub(count);
        self.changed();
        let message = tr!("closed-idle-sessions", count = count);
        self.toast(message);
    }

    /// Opens the Sessions switcher dialog and queries running programs per session.
    pub(in super::super) fn sessions_menu(&mut self, sessions: &[SessionEntry]) {
        self.learn_sessions(sessions);
        self.close_menu();
        let shown = self.shown_session();
        let rows: Vec<SessionRow> = sessions
            .iter()
            .map(|entry| {
                let placement = if self.sessions.contains(&entry.session) {
                    SessionPlacement::Here
                } else if entry.clients > 0 {
                    SessionPlacement::Elsewhere
                } else {
                    SessionPlacement::Detached
                };
                let tabs = u32::try_from(entry.tabs.len()).unwrap_or(u32::MAX);
                let counts = format_tab_pane_counts(tabs, entry.panes);
                let listed_title = self.listed_title(entry);
                let subtitle = if listed_title.is_empty() {
                    counts
                } else {
                    format!("{listed_title} · {counts}")
                };
                SessionRow {
                    session: entry.session,
                    title: self.session_label(entry.session),
                    subtitle,
                    color: self.session_color(entry.session),
                    current: Some(entry.session) == shown,
                    placement,
                    named: entry.name.as_ref().is_some_and(|name| !name.is_empty()),
                    programs: None,
                    protected_tabs: self.session_protected_count(entry.session),
                }
            })
            .collect();
        let ids: Vec<SessionId> = rows.iter().map(|row| row.session).collect();
        self.chrome.sessions = Some(SessionsSheet {
            rows,
            filter: String::new(),
            search_open: false,
            selecting: false,
            selected: std::collections::BTreeSet::new(),
            list_click: self.config.session_list_click,
        });
        self.changed();
        if self.server.version >= 5 {
            for session in ids {
                let id = self.server.ask(Question::ProgramNames { session });
                self.asked.insert(id, Asked::SessionPrograms(session));
            }
        }
    }

    /// The title `entry` is listed with: of the tab the window shows of it, as its tab on
    /// the toolbar has, or of its first.
    pub(super) fn listed_title(&self, entry: &SessionEntry) -> String {
        if let Some(index) = self.session_tab(entry.session) {
            return self.tabs[index].label();
        }
        entry.tabs.first().map_or_else(String::new, |tab| {
            tab.name
                .as_deref()
                .filter(|name| !name.is_empty())
                .unwrap_or(&tab.title)
                .to_owned()
        })
    }

    /// Goes to a session listed in the Sessions list, as the setting has it.
    pub(super) fn go_to_listed(&mut self, session: SessionId) {
        match self.config.session_list_click {
            SessionListClick::Add => self.show_session(session),
            SessionListClick::Replace => self.replace_session(session),
        }
    }

    /// Keeps the names, colours, counts, and detached total the server lists.
    pub(super) fn learn_sessions(&mut self, sessions: &[SessionEntry]) {
        let mut detached = 0_u32;
        for entry in sessions {
            match &entry.name {
                Some(name) => self.session_names.insert(entry.session, name.clone()),
                None => self.session_names.remove(&entry.session),
            };
            match entry.color {
                Some(color) => self.session_colors.insert(entry.session, color),
                None => self.session_colors.remove(&entry.session),
            };
            self.session_counts
                .insert(entry.session, (entry.tabs.len() as u32, entry.panes));
            if entry.clients == 0 && !entry.tabs.is_empty() {
                detached += 1;
            }
        }
        if self.chrome.detached != detached {
            self.chrome.detached = detached;
            self.changed();
        }
    }

    /// Asks for a session of its own in this window, with a tab.
    pub(in super::super) fn new_session(&mut self) {
        if self.server.version < 2 {
            self.toast(tr!("new-sessions-need-newer-server"));
            return;
        }
        if self.grid_size.is_none() {
            return;
        }
        let id = self.server.ask(Question::NewSession);
        self.asked.insert(id, Asked::SessionHere);
    }

    /// Asks for the sessions, to offer at `at` with a new one.
    pub(in super::super) fn open_new_menu(&mut self, at: (f32, f32)) {
        if self.server.version < 2 {
            return;
        }
        let id = self.server.ask(Question::SessionList);
        self.asked.insert(id, Asked::NewMenu(at));
    }

    /// The new tab button's menu at `at`: a new session in this window, and the sessions
    /// it does not show, to show them here.
    pub(in super::super) fn new_menu(&mut self, sessions: &[SessionEntry], at: (f32, f32)) {
        self.learn_sessions(sessions);
        let others: Vec<(Item, Choice)> = sessions
            .iter()
            .filter(|entry| !self.sessions.contains(&entry.session))
            .map(|entry| {
                let label = tr!(
                    "show-session-title",
                    session = self.session_label(entry.session),
                    title = self.listed_title(entry),
                );
                let mut item = item(&label, Choice::ShowSession(entry.session), true);
                item.0.dot = self.session_color(entry.session);
                item
            })
            .collect();
        let sections = vec![
            vec![act_item(&tr!("new-session"), Action::NewSession)],
            others,
        ];
        self.show_menu(sections, at);
    }

    /// Updates the toolbar's detached-session count from `sessions` and returns it.
    pub(in super::super) fn update_detached_count(&mut self, sessions: &[SessionInfo]) -> u32 {
        let count = sessions
            .iter()
            .filter(|session| session.clients == 0 && !session.tabs.is_empty())
            .count() as u32;
        if self.chrome.detached != count {
            self.chrome.detached = count;
            self.changed();
        }
        count
    }

    /// Says how many sessions are detached, if any, with a button that lists them.
    pub(in super::super) fn hint_detached(&mut self, sessions: &[SessionInfo]) {
        let count = self.update_detached_count(sessions);
        if count == 0 || !self.config.detached_hint {
            return;
        }
        let text = tr!("detached-session-count", count = count);
        self.toast_sessions(text, tr!("show"));
    }
}
