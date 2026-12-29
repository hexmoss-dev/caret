//! The window's menus: the window menu on the toolbar, and the terminal's from a right
//! click, with what it can do where it was clicked.

mod sessions_dialog;

use caret_protocol::{Question, SessionEntry, SessionId, TerminalId};

use super::{App, Asked};
use crate::shortcuts::Action;
use crate::tr;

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
    /// A line over the items saying what they are.
    pub heading: Option<String>,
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
        tr!("unprotect-tab")
    } else {
        tr!("protect-tab")
    };
    item(&label, Choice::ProtectTab(key, !protected), true)
}

/// A line naming the rows after it.
fn title_item(title: &str) -> (Item, Choice) {
    let mut item = item(title, Choice::Title, false);
    item.0.title = true;
    item
}

pub(super) fn is_openable_link(uri: &str) -> bool {
    if uri.is_empty() || uri.chars().any(char::is_control) {
        return false;
    }
    let Some((scheme, rest)) = uri.split_once(':') else {
        return false;
    };
    if scheme.eq_ignore_ascii_case("http")
        || scheme.eq_ignore_ascii_case("https")
        || scheme.eq_ignore_ascii_case("ftp")
        || scheme.eq_ignore_ascii_case("ftps")
    {
        return rest.starts_with("//") && rest.len() > 2;
    }
    if scheme.eq_ignore_ascii_case("mailto") {
        return !rest.is_empty();
    }
    if scheme.eq_ignore_ascii_case("file") {
        let Some(after) = rest.strip_prefix("//") else {
            return false;
        };
        let Some(slash) = after.find('/') else {
            return false;
        };
        let host = &after[..slash];
        return host.is_empty()
            || host.eq_ignore_ascii_case("localhost")
            || std::fs::read_to_string("/proc/sys/kernel/hostname")
                .is_ok_and(|name| name.trim_end().eq_ignore_ascii_case(host));
    }
    false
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

    fn profile_items(&self) -> Vec<(Item, Choice)> {
        self.config
            .profiles
            .iter()
            .map(|profile| {
                let label = tr!("new-profile-window", profile = profile);
                item(&label, Choice::Profile(profile.clone()), true)
            })
            .collect()
    }

    /// What the window menu holds over the toolkit's own items.
    pub(super) fn main_sections(&self) -> Vec<Vec<(Item, Choice)>> {
        let mut sections = vec![vec![
            act_item(&tr!("new-window"), Action::NewWindow),
            act_item(&tr!("new-tab"), Action::NewTab),
            act_item(&tr!("new-session"), Action::NewSession),
        ]];
        sections[0].extend(self.presets_item());
        let profiles = self.profile_items();
        if !profiles.is_empty() {
            sections.push(profiles);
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
                &tr!("detach-session"),
                Choice::DetachSession(session),
                true,
            ));
        }
        detach_items.push(item(&tr!("detach-window"), Choice::Detach, true));
        let mut session_section = vec![act_item(&tr!("sessions"), Action::Sessions)];
        if let Some((key, protected)) = current_tab {
            session_section.push(protect_tab_item(key, protected));
        }
        session_section.push(item(
            &tr!("rename-session"),
            Choice::RenameSession(session.unwrap_or(SessionId(0))),
            session.is_some(),
        ));
        session_section.extend(detach_items);
        sections.extend([
            session_section,
            vec![
                self.fullscreen_item(),
                act_item(&tr!("preferences"), Action::Preferences),
            ],
        ]);
        sections
    }

    /// Compact quick actions kept in the toolbar window menu alongside the
    /// global menu bar (and its folded submenus when no panel host is active).
    pub(super) fn toolbar_sections(&self) -> Vec<Vec<(Item, Choice)>> {
        let mut sections = vec![vec![
            act_item(&tr!("new-window"), Action::NewWindow),
            act_item(&tr!("new-session"), Action::NewSession),
        ]];
        sections[0].extend(self.presets_item());
        let profiles = self.profile_items();
        if !profiles.is_empty() {
            sections.push(profiles);
        }
        let mut window_section = Vec::new();
        if let Some(tab) = self.tabs.get(self.selected) {
            window_section.push(protect_tab_item(tab.key, tab.protected));
        }
        window_section.push(item(&tr!("detach-window"), Choice::Detach, true));
        sections.push(window_section);
        sections.push(vec![self.fullscreen_item()]);
        sections
    }

    fn fullscreen_item(&self) -> (Item, Choice) {
        let mut fullscreen = act_item(&tr!("full-screen"), Action::Fullscreen);
        fullscreen.0.checked = self.chrome.fullscreen;
        fullscreen
    }

    /// The window menu at `at`, for a window without its toolbar.
    pub(super) fn open_main_menu(&mut self, at: (f32, f32)) {
        let mut sections = self.main_sections();
        sections.push(vec![
            act_item(&tr!("keyboard-shortcuts"), Action::ShortcutList),
            item(&tr!("about-caret"), Choice::About, true),
        ]);
        sections.push(vec![act_item(&tr!("quit"), Action::CloseWindow)]);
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
            item(&tr!("copy"), Choice::Act(Action::Copy), selected),
            act_item(&tr!("paste"), Action::Paste),
            act_item(&tr!("select-all"), Action::SelectAll),
            item(&tr!("deselect"), Choice::Act(Action::Deselect), selected),
        ]];
        if let Some(link) = link {
            let mut link_items = Vec::new();
            if is_openable_link(&link) {
                link_items.push(item(
                    &tr!("open-link"),
                    Choice::OpenLink(link.clone()),
                    true,
                ));
            }
            link_items.push(item(
                &tr!("copy-link-address"),
                Choice::CopyLink(link),
                true,
            ));
            sections.push(link_items);
        }
        // What the toolbar holds, for when it is hidden.
        let bar = self.chrome.header_bar && !self.chrome.fullscreen;
        let mut window = Vec::new();
        if !bar {
            window.push(act_item(&tr!("new-window"), Action::NewWindow));
        }
        window.push(act_item(&tr!("new-tab"), Action::NewTab));
        window.push(act_item(&tr!("find"), Action::Find));
        sections.push(window);
        sections.push(self.terminal_pane_items());
        if !bar {
            sections.push(vec![
                act_item(&tr!("show-title-bar"), Action::TitleBar),
                self.fullscreen_item(),
            ]);
            sections.push(vec![
                item(&tr!("main-menu"), Choice::MainMenu, true),
                destructive_item(&tr!("quit"), Choice::Act(Action::CloseWindow), true),
            ]);
        }
        self.show_menu(sections, at);
    }

    fn terminal_pane_items(&self) -> Vec<(Item, Choice)> {
        let mut panes = vec![
            act_item(&tr!("split-right"), Action::SplitRight),
            act_item(&tr!("split-down"), Action::SplitDown),
        ];
        panes.extend(self.presets_item());
        if let Some(tab) = self.tabs.get(self.selected)
            && tab.panes.len() > 1
        {
            panes.push(destructive_item(
                &tr!("close-pane"),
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
            targets.push(item(&tr!("new-session"), Choice::MoveTabToNew(key), true));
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
            item(&tr!("rename-tab"), Choice::RenameTab(key), true),
            protect_tab_item(key, protected),
        ]];
        if !targets.is_empty() {
            let mut section = vec![title_item(&tr!("move-to-session"))];
            section.extend(targets);
            sections.push(section);
        }
        sections.push(vec![destructive_item(
            &tr!("close-tab"),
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
            Choice::OpenLink(link) => {
                if is_openable_link(&link) {
                    self.ui.open(link);
                }
            }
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

    /// Where a menu the keys opened goes: near the top of the terminals, across the
    /// middle.
    pub(super) fn keyed_menu_at(&self) -> (f32, f32) {
        let width = self.size.map_or(0, |(width, _)| width);
        let x = (width as f32 / 2.0 - 160.0).max(8.0);
        (
            self.placed.0 + x,
            self.placed.1 + self.top_inset() as f32 + 8.0,
        )
    }
}
