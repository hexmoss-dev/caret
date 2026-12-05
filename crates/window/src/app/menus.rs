//! The window's menus: the window menu on the toolbar, and the terminal's from a right
//! click, with what it can do where it was clicked.

use caret_protocol::{Question, Request, SessionEntry, SessionId, SessionInfo, TerminalId};
use gettextrs::gettext;

use super::confirm::format_tab_pane_counts;
use super::view::{SessionPlacement, SessionRow, SessionsSheet};
use super::{App, Asked};
use crate::config::SessionListClick;
use crate::i18n::{gettext_f, ngettext_f};
use crate::shortcuts::Action;

/// What a menu's item does.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    Act(Action),
    RenameTab(TerminalId),
    ProtectTab(TerminalId, bool),
    CloseTab(TerminalId),
    /// Moves the tab with this key to the end of a session.
    MoveTab(TerminalId, SessionId),
    /// Moves the tab with this key to a new session in this window.
    MoveTabToNew(TerminalId),
    /// A new window with the settings of a profile.
    Profile(String),
    Detach,
    RenameSession(SessionId),
    DetachSession(SessionId),
    CloseSession(SessionId),
    /// A row of the Sessions dialog, which goes to the session.
    ListedSession(SessionId),
    /// Replaces the currently shown session in this window with this session.
    ReplaceSession(SessionId),
    /// Opens every detached session in a window of its own.
    OpenDetached(Vec<SessionId>),
    /// Ends these detached sessions, asking first.
    CloseDetached {
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    },
    /// Immediately closes idle unnamed detached sessions verified to have no running programs.
    CloseIdleDetached(Vec<SessionId>),
    /// Enters selection mode in the Sessions dialog and selects `session`.
    SelectSession(SessionId),
    /// Selects all sessions in the Sessions dialog.
    SelectAllSessions,
    /// Detaches the selected attached sessions from this window.
    DetachSelectedSessions(Vec<SessionId>),
    /// Closes the selected sessions, asking first.
    CloseSelectedSessions {
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    },
    /// A line naming the items after it.
    Title,
    /// Asks for a name to save the tab's layout under.
    SavePreset,
    ShowSession(SessionId),
    SessionWindow(SessionId),
    /// A tab of a session's list of tabs, by its key.
    ShowTab(TerminalId),
    NewTabIn(SessionId),
    /// The window menu, for a window without its toolbar.
    MainMenu,
    /// Shows the About Caret dialog (used from the hidden-toolbar menu).
    About,
    OpenLink(String),
    CopyLink(String),
}

/// An item of a menu.
#[derive(Debug, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent menu-item attribute"
)]
pub struct Item {
    pub label: String,
    pub enabled: bool,
    /// A dot before the label in this colour, such as for a tab that wants attention.
    pub dot: Option<u32>,
    /// A check before the label, for what is on show.
    pub checked: bool,
    /// It names the items after it and cannot be chosen.
    pub title: bool,
    /// Styled in the destructive colour for actions that close or remove.
    pub destructive: bool,
    /// Shows a leading lock icon (e.g. a protected tab in a session popup).
    pub protected: bool,
    /// A drawing of a layout before the label: rectangles in a square of side 1.
    pub picture: Option<Vec<[f32; 4]>>,
    /// It opens these items beside it.
    pub submenu: Option<Vec<Vec<(Item, Choice)>>>,
}

/// A menu over the window.
pub struct Menu {
    pub sections: Vec<Vec<(Item, Choice)>>,
    /// The point it opens at, in logical pixels from the window's corner.
    pub at: (f32, f32),
    /// A line over the items saying what they are, and a colour beside it.
    pub heading: Option<(String, Option<u32>)>,
}

/// An item labelled `label` doing `choice`, shown dimmed and doing nothing unless
/// `enabled`.
pub(super) fn item(label: &str, choice: Choice, enabled: bool) -> (Item, Choice) {
    let item = Item {
        label: label.to_owned(),
        enabled,
        ..Item::default()
    };
    (item, choice)
}

fn act_item(label: &str, action: Action) -> (Item, Choice) {
    item(label, Choice::Act(action), true)
}

/// An item styled in the destructive colour for closing or removing something.
pub(super) fn destructive_item(label: &str, choice: Choice, enabled: bool) -> (Item, Choice) {
    let mut built = item(label, choice, enabled);
    built.0.destructive = true;
    built
}

/// A menu item toggling close protection on the tab `key`.
pub(super) fn protect_tab_item(key: TerminalId, protected: bool) -> (Item, Choice) {
    let label = if protected {
        gettext("Unprotect Tab")
    } else {
        gettext("Protect Tab")
    };
    item(&label, Choice::ProtectTab(key, !protected), true)
}

/// A line naming the rows after it.
fn title_item(title: &str) -> (Item, Choice) {
    let mut item = item(title, Choice::Title, false);
    item.0.title = true;
    item
}

impl App {
    pub(super) fn show_menu(&mut self, sections: Vec<Vec<(Item, Choice)>>, at: (f32, f32)) {
        self.chrome.menu = Some(Menu {
            sections,
            at,
            heading: None,
        });
        self.changed();
    }

    /// What the window menu holds over the toolkit's own items.
    pub(super) fn main_sections(&self) -> Vec<Vec<(Item, Choice)>> {
        let mut sections = vec![vec![
            act_item(&gettext("New Window"), Action::NewWindow),
            act_item(&gettext("New Tab"), Action::NewTab),
            act_item(&gettext("New Session"), Action::NewSession),
        ]];
        sections[0].extend(self.presets_item());
        if !self.config.profiles.is_empty() {
            let profiles = self.config.profiles.iter().map(|profile| {
                let label = gettext_f("New “{profile}” Window", &[("profile", profile)]);
                item(&label, Choice::Profile(profile.clone()), true)
            });
            sections.push(profiles.collect());
        }
        let session = self.shown_session();
        let current_tab = self
            .tabs
            .get(self.selected)
            .map(|tab| (tab.key, tab.protected));
        let mut detach_items = Vec::new();
        if self.sessions.len() > 1
            && let Some(session) = session
        {
            detach_items.push(item(
                &gettext("Detach Session"),
                Choice::DetachSession(session),
                true,
            ));
        }
        detach_items.push(item(&gettext("Detach Window"), Choice::Detach, true));
        let mut session_section = vec![act_item(&gettext("Sessions"), Action::Sessions)];
        if let Some((key, protected)) = current_tab {
            session_section.push(protect_tab_item(key, protected));
        }
        session_section.push(item(
            &gettext("Rename Session"),
            Choice::RenameSession(session.unwrap_or(SessionId(0))),
            session.is_some(),
        ));
        session_section.extend(detach_items);
        sections.extend([
            session_section,
            vec![
                self.fullscreen_item(),
                act_item(&gettext("Preferences"), Action::Preferences),
            ],
        ]);
        sections
    }

    fn fullscreen_item(&self) -> (Item, Choice) {
        let mut fullscreen = act_item(&gettext("Full Screen"), Action::Fullscreen);
        fullscreen.0.checked = self.chrome.fullscreen;
        fullscreen
    }

    /// The window menu at `at`, for a window without its toolbar.
    pub(super) fn open_main_menu(&mut self, at: (f32, f32)) {
        let mut sections = self.main_sections();
        sections.push(vec![
            act_item(&gettext("Keyboard Shortcuts"), Action::ShortcutList),
            item(&gettext("About Caret"), Choice::About, true),
        ]);
        sections.push(vec![act_item(&gettext("Quit"), Action::CloseWindow)]);
        self.show_menu(sections, at);
    }

    /// Asks for the link under the pointer, to open the terminal's menu with it.
    pub(super) fn open_terminal_menu(&mut self) {
        let at = self.pointer_at();
        match (self.terminal(), self.pointer_cell()) {
            (Some(terminal), Some(point)) => {
                let id = self.server.ask(Question::LinkAt { terminal, point });
                self.asked.insert(id, Asked::Menu(at));
            }
            _ => self.terminal_menu(at, None),
        }
    }

    /// The terminal's menu at `at`, offering `link` if one was clicked.
    pub(super) fn terminal_menu(&mut self, at: (f32, f32), link: Option<String>) {
        let selected = self.grid.has_selection();
        let mut sections = vec![vec![
            item(&gettext("Copy"), Choice::Act(Action::Copy), selected),
            act_item(&gettext("Paste"), Action::Paste),
            act_item(&gettext("Select All"), Action::SelectAll),
            item(
                &gettext("Deselect"),
                Choice::Act(Action::Deselect),
                selected,
            ),
        ]];
        if let Some(link) = link {
            sections.push(vec![
                item(&gettext("Open Link"), Choice::OpenLink(link.clone()), true),
                item(&gettext("Copy Link Address"), Choice::CopyLink(link), true),
            ]);
        }
        // What the toolbar holds, for when it is hidden.
        let bar = self.chrome.header_bar && !self.chrome.fullscreen;
        let mut window = Vec::new();
        if !bar {
            window.push(act_item(&gettext("New Window"), Action::NewWindow));
        }
        window.push(act_item(&gettext("New Tab"), Action::NewTab));
        window.push(act_item(&gettext("Find"), Action::Find));
        sections.push(window);
        sections.push(self.terminal_pane_items());
        if !bar {
            sections.push(vec![
                act_item(&gettext("Show Title Bar"), Action::TitleBar),
                self.fullscreen_item(),
            ]);
            sections.push(vec![
                item(&gettext("Main Menu"), Choice::MainMenu, true),
                destructive_item(&gettext("Quit"), Choice::Act(Action::CloseWindow), true),
            ]);
        }
        self.show_menu(sections, at);
    }

    fn terminal_pane_items(&self) -> Vec<(Item, Choice)> {
        let mut panes = vec![
            act_item(&gettext("Split Right"), Action::SplitRight),
            act_item(&gettext("Split Down"), Action::SplitDown),
        ];
        panes.extend(self.presets_item());
        if let Some(tab) = self.tabs.get(self.selected)
            && tab.panes.len() > 1
        {
            panes.push(destructive_item(
                &gettext("Close Pane"),
                Choice::Act(Action::ClosePane),
                !tab.protected,
            ));
        }
        panes
    }

    /// The menu of the tab at `index`, at `at`.
    pub(super) fn tab_menu(&mut self, index: usize, at: (f32, f32)) {
        let Some(terminal) = self.tabs.get(index).map(|tab| tab.key) else {
            return;
        };
        if self.server.version < 2 {
            let sections = self.tab_sections(terminal, &[]);
            self.show_menu(sections, at);
            return;
        }
        let id = self.server.ask(Question::SessionList);
        self.asked.insert(id, Asked::TabMenu(terminal, at));
    }

    /// The menu of the tab with this key, with the sessions to move it to.
    pub(super) fn tab_sections(
        &mut self,
        key: TerminalId,
        sessions: &[SessionEntry],
    ) -> Vec<Vec<(Item, Choice)>> {
        self.learn_sessions(sessions);
        let home = self.tab_of(key).map(|index| self.tabs[index].session);
        let tabs_at_home = self
            .tabs
            .iter()
            .filter(|tab| Some(tab.session) == home)
            .count();
        let mut targets = Vec::new();
        // A session's only tab would be just as alone in a new one.
        if !sessions.is_empty() && tabs_at_home > 1 {
            targets.push(item(
                &gettext("New Session"),
                Choice::MoveTabToNew(key),
                true,
            ));
        }
        for entry in sessions.iter().filter(|entry| Some(entry.session) != home) {
            let label = format!(
                "{} · {}",
                self.session_label(entry.session),
                self.listed_title(entry)
            );
            let mut item = item(&label, Choice::MoveTab(key, entry.session), true);
            item.0.dot = self.session_color(entry.session);
            targets.push(item);
        }
        let protected = self
            .tab_of(key)
            .is_some_and(|index| self.tabs[index].protected);
        let mut sections = vec![vec![
            item(&gettext("Rename Tab"), Choice::RenameTab(key), true),
            protect_tab_item(key, protected),
        ]];
        if !targets.is_empty() {
            let mut section = vec![title_item(&gettext("Move to Session"))];
            section.extend(targets);
            sections.push(section);
        }
        sections.push(vec![destructive_item(
            &gettext("Close Tab"),
            Choice::CloseTab(key),
            !protected,
        )]);
        sections
    }

    pub(super) fn close_menu(&mut self) {
        self.popup = None;
        if self.chrome.menu.take().is_some() {
            self.changed();
            self.focus_terminal_if_clear();
        }
    }

    /// Closes the menu (and Sessions dialog unless the choice stays in Sessions) and does
    /// what `choice` says.
    pub(super) fn choose(&mut self, choice: Choice) {
        let at = self.chrome.menu.as_ref().map(|menu| menu.at);
        let from_sessions = self.chrome.sessions.is_some();
        self.close_menu();
        let Some(choice) = self.choose_in_sessions(choice, from_sessions) else {
            return;
        };
        let returns_to_sessions = from_sessions
            && matches!(
                choice,
                Choice::RenameSession(_)
                    | Choice::CloseSession(_)
                    | Choice::CloseDetached { .. }
                    | Choice::CloseSelectedSessions { .. }
            );
        self.close_sessions_dialog();
        self.return_to_sessions = returns_to_sessions;
        self.choose_action(choice, at);
    }

    fn choose_in_sessions(&mut self, choice: Choice, from_sessions: bool) -> Option<Choice> {
        match choice {
            Choice::SelectSession(session) => self.select_session_row(session),
            Choice::SelectAllSessions => self.select_all_sessions(),
            Choice::CloseIdleDetached(sessions) => self.close_idle_detached(&sessions),
            Choice::DetachSelectedSessions(sessions) => self.detach_selected_sessions(sessions),
            Choice::DetachSession(session) if from_sessions => {
                let closing_window = self.sessions == [session];
                self.detach_session(session);
                if !closing_window {
                    self.ask_sessions();
                }
            }
            other => return Some(other),
        }
        None
    }

    fn choose_action(&mut self, choice: Choice, at: Option<(f32, f32)>) {
        match choice {
            Choice::Act(action) => {
                self.act(action);
            }
            Choice::OpenLink(link) => self.ui.open(link),
            Choice::CopyLink(link) => self.copy(link, false),
            Choice::RenameTab(terminal) => self.rename_tab(terminal),
            Choice::ProtectTab(terminal, protected) => self.protect_tab(terminal, protected),
            Choice::CloseTab(terminal) => {
                if let Some(index) = self.tab_of(terminal) {
                    self.close_tab(index);
                }
            }
            Choice::MoveTab(key, session) => self.move_tab_to(key, session, usize::MAX),
            Choice::MoveTabToNew(key) => {
                let id = self.server.ask(Question::NewSession);
                self.asked.insert(id, Asked::TabToSession(key));
            }
            Choice::Profile(profile) => self.new_window(Some(&profile)),
            Choice::Detach => self.end(true),
            Choice::RenameSession(session) => self.rename_session(session),
            Choice::DetachSession(session) => self.detach_session(session),
            Choice::CloseSession(session) => self.close_session(session),
            Choice::ListedSession(session) => self.go_to_listed(session),
            Choice::ReplaceSession(session) => self.replace_session(session),
            Choice::OpenDetached(sessions) => {
                for session in sessions {
                    self.open_window(&["--session".into(), session.0.to_string()]);
                }
            }
            Choice::CloseDetached {
                sessions,
                skipped_protected,
            } => self.close_detached(sessions, skipped_protected),
            Choice::CloseSelectedSessions {
                sessions,
                skipped_protected,
            } => self.close_selected_sessions(sessions, skipped_protected),
            Choice::ShowSession(session) => self.show_session(session),
            Choice::SessionWindow(session) => {
                self.open_window(&["--session".into(), session.0.to_string()]);
            }
            Choice::ShowTab(key) => {
                if let Some(index) = self.tab_of(key) {
                    self.show(index);
                }
            }
            Choice::NewTabIn(session) => {
                self.show_session_tab(session);
                self.new_tab();
            }
            Choice::MainMenu => {
                let at = at.unwrap_or_else(|| self.keyed_menu_at());
                self.open_main_menu(at);
            }
            Choice::About => self.open_about(),
            Choice::SavePreset => self.ask_preset_name(),
            Choice::Title
            | Choice::SelectSession(_)
            | Choice::SelectAllSessions
            | Choice::CloseIdleDetached(_)
            | Choice::DetachSelectedSessions(_) => {}
        }
    }

    /// Opens the About Caret dialog (used from the hidden-toolbar menu).
    pub(super) fn open_about(&mut self) {
        self.close_menu();
        self.chrome.about = true;
        self.changed();
    }

    /// Closes the About Caret dialog and returns focus to the terminal.
    pub(super) fn close_about(&mut self) {
        if std::mem::take(&mut self.chrome.about) {
            self.changed();
            self.focus_terminal_if_clear();
        }
    }

    /// Where the terminal's menu opens from the keys: under the cursor, or where other
    /// menus the keys open go while it is out of sight.
    pub(super) fn cursor_menu_at(&self) -> (f32, f32) {
        let Some((x, y, _, height)) = self.cursor_cell() else {
            return self.keyed_menu_at();
        };
        (self.placed.0 + x, self.placed.1 + y + height)
    }

    /// Opens another window, with the settings of `profile` if one is named.
    pub(super) fn new_window(&self, profile: Option<&str>) {
        let arguments = profile.map(|profile| vec!["--profile".into(), profile.to_owned()]);
        self.open_window(&arguments.unwrap_or_default());
    }

    /// Asks for the sessions, to list them in a menu.
    pub(super) fn ask_sessions(&mut self) {
        if self.server.version < 2 {
            self.toast(gettext("Listing sessions needs a newer terminal server"));
            return;
        }
        if self.server.version >= 7 {
            let id = self.server.ask(Question::ProtectedTabs);
            self.asked.insert(id, Asked::ProtectedTabs);
        }
        let id = self.server.ask(Question::SessionList);
        self.asked.insert(id, Asked::SessionList);
    }

    /// Where a menu the keys opened goes: near the top of the terminals, across the
    /// middle.
    pub(super) fn keyed_menu_at(&self) -> (f32, f32) {
        let width = self.size.map_or(0, |(width, _)| width);
        let x = (width as f32 / 2.0 - 160.0).max(8.0);
        (self.placed.0 + x, self.placed.1 + 8.0)
    }

    /// Closes the Sessions dialog and returns focus to the terminal when nothing else is open.
    pub(super) fn close_sessions_dialog(&mut self) {
        if self.chrome.sessions.take().is_some() {
            self.changed();
            self.focus_terminal_if_clear();
        }
    }

    /// Opens and focuses the search bar in the open Sessions dialog.
    pub(super) fn open_session_search(&mut self) {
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
    pub(super) fn type_session_search(&mut self, text: &str) {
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
    pub(super) fn close_session_search(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && (sheet.search_open || !sheet.filter.is_empty())
        {
            sheet.search_open = false;
            sheet.filter.clear();
            self.changed();
        }
    }

    /// Updates the filter text in the open Sessions dialog.
    pub(super) fn session_filter_changed(&mut self, filter: String) {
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
    pub(super) fn session_filter_submit(&mut self) {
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
                        && super::view::session_row_matches(row, &sheet.filter))
                    .then_some(row.session)
                })
            })
        });
        if let Some(session) = first {
            self.choose(Choice::ListedSession(session));
        }
    }

    /// Enters selection mode in the open Sessions dialog.
    pub(super) fn start_session_selection(&mut self) {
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
    pub(super) fn exit_session_selection(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && (sheet.selecting || !sheet.selected.is_empty())
        {
            sheet.selecting = false;
            sheet.selected.clear();
            self.changed();
        }
    }

    /// Toggles `session` in the Sessions dialog selection.
    pub(super) fn toggle_session_selection(&mut self, session: SessionId) {
        if let Some(sheet) = &mut self.chrome.sessions {
            sheet.selecting = true;
            if !sheet.selected.remove(&session) {
                sheet.selected.insert(session);
            }
            self.changed();
        }
    }

    fn select_session_row(&mut self, session: SessionId) {
        if let Some(sheet) = &mut self.chrome.sessions {
            sheet.selecting = true;
            sheet.search_open = false;
            sheet.filter.clear();
            sheet.selected.insert(session);
            self.changed();
        }
    }

    /// Selects every session listed in the open Sessions dialog.
    pub(super) fn select_all_sessions(&mut self) {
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
    pub(super) fn deselect_all_sessions(&mut self) {
        if let Some(sheet) = &mut self.chrome.sessions
            && !sheet.selected.is_empty()
        {
            sheet.selected.clear();
            self.changed();
        }
    }

    /// Detaches all selected sessions that are currently attached to this window.
    fn detach_selected_sessions(&mut self, sessions: Vec<SessionId>) {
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
    pub(super) fn session_programs(&mut self, session: SessionId, programs: Vec<String>) {
        if let Some(sheet) = &mut self.chrome.sessions
            && let Some(row) = sheet.rows.iter_mut().find(|row| row.session == session)
        {
            row.programs = Some(programs);
            self.changed();
        }
    }

    /// Closes idle unnamed detached sessions that have no running programs.
    fn close_idle_detached(&mut self, sessions: &[SessionId]) {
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
        let message = ngettext_f(
            "Closed {count} idle session",
            "Closed {count} idle sessions",
            count,
            &[("count", &count.to_string())],
        );
        self.toast(message);
    }

    /// Opens the Sessions switcher dialog and queries running programs per session.
    pub(super) fn sessions_menu(&mut self, sessions: &[SessionEntry]) {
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
    fn listed_title(&self, entry: &SessionEntry) -> String {
        if let Some(index) = self.session_tab(entry.session) {
            return self.tabs[index].label().to_owned();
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
    fn go_to_listed(&mut self, session: SessionId) {
        match self.config.session_list_click {
            SessionListClick::Add => self.show_session(session),
            SessionListClick::Replace => self.replace_session(session),
        }
    }

    /// Keeps the names, colours, counts, and detached total the server lists.
    fn learn_sessions(&mut self, sessions: &[SessionEntry]) {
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
    pub(super) fn new_session(&mut self) {
        if self.server.version < 2 {
            self.toast(gettext("New sessions need a newer terminal server"));
            return;
        }
        if self.grid_size.is_none() {
            return;
        }
        let id = self.server.ask(Question::NewSession);
        self.asked.insert(id, Asked::SessionHere);
    }

    /// Asks for the sessions, to offer at `at` with a new one.
    pub(super) fn open_new_menu(&mut self, at: (f32, f32)) {
        if self.server.version < 2 {
            return;
        }
        let id = self.server.ask(Question::SessionList);
        self.asked.insert(id, Asked::NewMenu(at));
    }

    /// The new tab button's menu at `at`: a new session in this window, and the sessions
    /// it does not show, to show them here.
    pub(super) fn new_menu(&mut self, sessions: &[SessionEntry], at: (f32, f32)) {
        self.learn_sessions(sessions);
        let others: Vec<(Item, Choice)> = sessions
            .iter()
            .filter(|entry| !self.sessions.contains(&entry.session))
            .map(|entry| {
                let label = gettext_f(
                    "Show {session} · {title}",
                    &[
                        ("session", &self.session_label(entry.session)),
                        ("title", &self.listed_title(entry)),
                    ],
                );
                let mut item = item(&label, Choice::ShowSession(entry.session), true);
                item.0.dot = self.session_color(entry.session);
                item
            })
            .collect();
        let sections = vec![
            vec![act_item(&gettext("New Session"), Action::NewSession)],
            others,
        ];
        self.show_menu(sections, at);
    }

    /// Updates the toolbar's detached-session count from `sessions` and returns it.
    pub(super) fn update_detached_count(&mut self, sessions: &[SessionInfo]) -> u32 {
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
    pub(super) fn hint_detached(&mut self, sessions: &[SessionInfo]) {
        let count = self.update_detached_count(sessions);
        if count == 0 || !self.config.detached_hint {
            return;
        }
        let text = ngettext_f(
            "{count} detached session",
            "{count} detached sessions",
            count,
            &[("count", &count.to_string())],
        );
        self.toast_sessions(text, gettext("Show"));
    }
}
