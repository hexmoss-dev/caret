//! The window's menus: the window menu on the toolbar, and the terminal's from a right
//! click, with what it can do where it was clicked.

use caret_protocol::{Question, SessionEntry, SessionId, SessionInfo, TerminalId};
use gettextrs::gettext;

use super::{App, Asked};
use crate::config::{self, SessionListClick};
use crate::i18n::{gettext_f, ngettext_f};
use crate::shortcuts::Action;

/// What a menu's item does.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    Act(Action),
    RenameTab(TerminalId),
    CloseTab(TerminalId),
    /// Moves the tab with this key to the end of a session.
    MoveTab(TerminalId, SessionId),
    /// Moves the tab with this key to a new session in this window.
    MoveTabToNew(TerminalId),
    /// A new window with the settings of a profile.
    Profile(String),
    Detach,
    Reattach,
    RenameSession(SessionId),
    DetachSession(SessionId),
    CloseSession(SessionId),
    /// A row of the Sessions list, which goes to the session.
    ListedSession(SessionId),
    /// Shows the session in place of the shown one.
    ReplaceWith(SessionId),
    /// Ends these detached sessions, asking first.
    CloseDetached(Vec<SessionId>),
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
    OpenLink(String),
    CopyLink(String),
}

/// An item of a menu.
#[derive(Debug, Clone, Default)]
pub struct Item {
    pub label: String,
    pub enabled: bool,
    /// A dot before the label in this colour, such as for a tab that wants attention.
    pub dot: Option<u32>,
    /// A check before the label, for what is on show.
    pub checked: bool,
    /// It names the items after it and cannot be chosen.
    pub title: bool,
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
        sections.extend([
            vec![
                act_item(&gettext("Sessions…"), Action::Sessions),
                item(
                    &gettext("Rename Session…"),
                    Choice::RenameSession(session.unwrap_or(SessionId(0))),
                    session.is_some(),
                ),
            ]
            .into_iter()
            .chain(detach_items)
            .collect(),
            vec![
                act_item(&gettext("Full Screen"), Action::Fullscreen),
                act_item(&gettext("Preferences"), Action::Preferences),
            ],
        ]);
        sections
    }

    /// The window menu at `at`, for a window without its toolbar.
    pub(super) fn open_main_menu(&mut self, at: (f32, f32)) {
        let mut sections = self.main_sections();
        sections.push(vec![act_item(
            &gettext("Keyboard Shortcuts"),
            Action::ShortcutList,
        )]);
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
        window.push(act_item(&gettext("Find…"), Action::Find));
        sections.push(window);
        let mut panes = vec![
            act_item(&gettext("Split Right"), Action::SplitRight),
            act_item(&gettext("Split Down"), Action::SplitDown),
        ];
        panes.extend(self.presets_item());
        if self
            .tabs
            .get(self.selected)
            .is_some_and(|tab| tab.panes.len() > 1)
        {
            panes.push(act_item(&gettext("Close Pane"), Action::ClosePane));
        }
        sections.push(panes);
        if !bar {
            sections.push(vec![
                act_item(&gettext("Title Bar"), Action::TitleBar),
                act_item(&gettext("Full Screen"), Action::Fullscreen),
            ]);
            sections.push(vec![
                act_item(&gettext("Close Window"), Action::CloseWindow),
                item(&gettext("Main Menu"), Choice::MainMenu, true),
            ]);
        }
        self.show_menu(sections, at);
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
        let mut sections = vec![vec![item(
            &gettext("Rename Tab…"),
            Choice::RenameTab(key),
            true,
        )]];
        if !targets.is_empty() {
            let mut section = vec![title_item(&gettext("Move to Session"))];
            section.extend(targets);
            sections.push(section);
        }
        sections.push(vec![item(
            &gettext("Close Tab"),
            Choice::CloseTab(key),
            true,
        )]);
        sections
    }

    pub(super) fn close_menu(&mut self) {
        self.popup = None;
        if self.chrome.menu.take().is_some() {
            self.changed();
        }
    }

    /// Closes the menu and does what `choice` says.
    pub(super) fn choose(&mut self, choice: Choice) {
        let at = self.chrome.menu.as_ref().map(|menu| menu.at);
        self.close_menu();
        match choice {
            Choice::Act(action) => {
                self.act(action);
            }
            Choice::OpenLink(link) => self.ui.open(link),
            Choice::CopyLink(link) => self.copy(link, false),
            Choice::RenameTab(terminal) => self.rename_tab(terminal),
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
            Choice::ReplaceWith(session) => self.replace_session(session),
            Choice::CloseDetached(sessions) => self.close_detached(sessions),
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
            Choice::Reattach => {
                let id = self.server.ask(Question::Sessions);
                self.asked.insert(id, Asked::Reattach);
            }
            Choice::MainMenu => {
                let at = at.unwrap_or_else(|| self.keyed_menu_at());
                self.open_main_menu(at);
            }
            Choice::SavePreset => self.ask_preset_name(),
            Choice::Title => {}
        }
    }

    /// Opens the settings file with the program the desktop has for it.
    pub(super) fn open_preferences(&mut self) {
        match config::editable() {
            Some(path) => self.ui.open_file(path),
            None => self.toast(gettext("Could not make the settings file")),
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

    /// The Sessions list: where each session is, then New Session. Each session opens what
    /// can be done with it, going to it first.
    pub(super) fn sessions_menu(&mut self, sessions: &[SessionEntry]) {
        self.learn_sessions(sessions);
        let shown = self.shown_session();
        let (mut here, mut elsewhere, mut detached) = (Vec::new(), Vec::new(), Vec::new());
        let mut detached_sessions = Vec::new();
        for entry in sessions {
            let mut row = self.session_row(entry);
            row.0.checked = Some(entry.session) == shown;
            if self.sessions.contains(&entry.session) {
                here.push(row);
            } else if entry.clients > 0 {
                elsewhere.push(row);
            } else {
                detached.push(row);
                detached_sessions.push(entry.session);
            }
        }
        let mut sections = Vec::new();
        for (title, rows) in [
            (gettext("In This Window"), here),
            (gettext("In Other Windows"), elsewhere),
            (gettext("Detached"), detached),
        ] {
            if !rows.is_empty() {
                let mut section = vec![title_item(&title)];
                section.extend(rows);
                sections.push(section);
            }
        }
        if detached_sessions.len() > 1 {
            sections.push(vec![
                item(&gettext("Open All Detached"), Choice::Reattach, true),
                item(
                    &gettext("Close All Detached…"),
                    Choice::CloseDetached(detached_sessions),
                    true,
                ),
            ]);
        }
        sections.push(vec![act_item(&gettext("New Session"), Action::NewSession)]);
        let at = self.keyed_menu_at();
        self.show_menu(sections, at);
    }

    /// `entry`'s row in the Sessions list: its name, title and tabs, opening what can be
    /// done with it.
    fn session_row(&self, entry: &SessionEntry) -> (Item, Choice) {
        let tabs = entry.tabs.len() as u32;
        let count = ngettext_f(
            "{count} tab",
            "{count} tabs",
            tabs,
            &[("count", &tabs.to_string())],
        );
        let count = if entry.panes == tabs {
            count
        } else {
            let panes = ngettext_f(
                "{count} pane",
                "{count} panes",
                entry.panes,
                &[("count", &entry.panes.to_string())],
            );
            gettext_f("{tabs}, {panes}", &[("tabs", &count), ("panes", &panes)])
        };
        let label = gettext_f(
            "{session} · {title}",
            &[
                ("session", &self.session_label(entry.session)),
                ("title", &self.listed_title(entry)),
            ],
        );
        let mut row = item(
            &format!("{label} ({count})"),
            Choice::ListedSession(entry.session),
            true,
        );
        row.0.dot = self.session_color(entry.session);
        row.0.submenu = Some(self.session_menu(entry.session));
        row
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

    /// Keeps the names and colours the server lists, for sessions not shown here too.
    fn learn_sessions(&mut self, sessions: &[SessionEntry]) {
        for entry in sessions {
            match &entry.name {
                Some(name) => self.session_names.insert(entry.session, name.clone()),
                None => self.session_names.remove(&entry.session),
            };
            match entry.color {
                Some(color) => self.session_colors.insert(entry.session, color),
                None => self.session_colors.remove(&entry.session),
            };
        }
    }

    /// Asks for a session of its own in this window, with a tab.
    pub(super) fn new_session(&mut self) {
        if self.server.version < 2 {
            self.toast(gettext("New sessions need a newer terminal server"));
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

    /// What can be done with `session`: going to it as the setting has it first.
    fn session_menu(&self, session: SessionId) -> Vec<Vec<(Item, Choice)>> {
        let here = self.sessions.contains(&session);
        let (go, other_action) = match self.config.session_list_click {
            SessionListClick::Add => (
                item(&gettext("Show"), Choice::ShowSession(session), true),
                item(
                    &gettext("Replace This Window"),
                    Choice::ReplaceWith(session),
                    !here,
                ),
            ),
            SessionListClick::Replace => (
                item(&gettext("Show"), Choice::ReplaceWith(session), true),
                item(
                    &gettext("Add to This Window"),
                    Choice::ShowSession(session),
                    !here,
                ),
            ),
        };
        vec![
            vec![
                go,
                item(
                    &gettext("Open in New Window"),
                    Choice::SessionWindow(session),
                    true,
                ),
                other_action,
            ],
            vec![item(
                &gettext("Rename…"),
                Choice::RenameSession(session),
                true,
            )],
            vec![
                item(&gettext("Detach"), Choice::DetachSession(session), here),
                item(&gettext("Close…"), Choice::CloseSession(session), true),
            ],
        ]
    }

    /// Says how many sessions are detached, if any, with a button that lists them.
    pub(super) fn hint_detached(&mut self, sessions: &[SessionInfo]) {
        let count = sessions
            .iter()
            .filter(|session| session.clients == 0 && !session.tabs.is_empty())
            .count() as u32;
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

    /// Opens a window for each session no window shows, or says there is none.
    pub(super) fn reattach(&mut self, sessions: &[SessionInfo]) {
        let mut detached = sessions
            .iter()
            .filter(|session| session.clients == 0 && !session.tabs.is_empty())
            .peekable();
        if detached.peek().is_none() {
            self.toast(gettext("No windows were detached"));
        }
        for session in detached {
            self.open_window(&["--session".into(), session.session.0.to_string()]);
        }
    }
}
