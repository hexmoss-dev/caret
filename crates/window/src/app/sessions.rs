//! The window's sessions while it shows several: one tab for each on the toolbar, which
//! shows the session's last tab or lists its tabs, and the keys between sessions.

use caret_protocol::{Question, Request, SessionId, TerminalId};
use gettextrs::gettext;

use super::confirm::format_tab_pane_counts;
use super::menus::{Choice, Item, Menu, destructive_item, item, protect_tab_item};
use super::view::{SessionLabel, TabKey, TabLabel};
use super::{App, Asked};
use crate::config::{Config, SessionClick};

/// The colours sessions take by their number, unless the user gave one another.
pub const COLORS: [u32; 9] = [
    0x3584_e4ff,
    0x2190_a4ff,
    0x3a94_4aff,
    0xc888_00ff,
    0xed5b_00ff,
    0xe62d_42ff,
    0xd561_99ff,
    0x9141_acff,
    0x6f83_96ff,
];

/// The colour of the focused pane's ring and a tab's mark, where sessions have none.
pub const ACCENT: u32 = COLORS[0];

/// Localized name of the session colour at `index`, for tooltips and assistive tech.
pub fn color_name(index: usize) -> String {
    match index % COLORS.len() {
        0 => gettext("Blue"),
        1 => gettext("Teal"),
        2 => gettext("Green"),
        3 => gettext("Yellow"),
        4 => gettext("Orange"),
        5 => gettext("Red"),
        6 => gettext("Pink"),
        7 => gettext("Purple"),
        _ => gettext("Slate"),
    }
}

/// The colour of `session`, `picked` for it or else the one by its number.
pub fn session_color(session: SessionId, picked: Option<u8>) -> u32 {
    picked.map_or(COLORS[automatic_color(session)], |index| {
        COLORS[usize::from(index) % COLORS.len()]
    })
}

/// The colour `session` takes when none was picked for it.
pub(super) fn automatic_color(session: SessionId) -> usize {
    session.0.saturating_sub(1) as usize % COLORS.len()
}

impl App {
    /// The window shows several sessions: the strip has a tab for each.
    pub(super) fn grouped(&self) -> bool {
        self.sessions.len() > 1
    }

    /// The colour of `session`, unless sessions go without.
    pub(super) fn session_color(&self, session: SessionId) -> Option<u32> {
        self.config
            .session_colors
            .then(|| COLORS[self.session_color_index(session)])
    }

    /// Which of the colours `session` has: the one picked for it, else one by its number.
    pub(super) fn session_color_index(&self, session: SessionId) -> usize {
        self.session_colors
            .get(&session)
            .map_or(automatic_color(session), |&index| {
                usize::from(index) % COLORS.len()
            })
    }

    /// The strip's tab for each session, in the window's order.
    pub(super) fn session_labels(&self) -> Vec<TabLabel> {
        self.sessions
            .iter()
            .map(|&session| {
                let mut tab_count = 0_usize;
                let mut pane_count = 0_u32;
                let mut attention = false;
                let mut busy = false;
                let mut protected = false;
                for tab in self.tabs.iter().filter(|tab| tab.session == session) {
                    tab_count += 1;
                    pane_count += u32::try_from(tab.panes.len()).unwrap_or(u32::MAX);
                    attention |= tab.attention;
                    busy |= tab.busy();
                    protected |= tab.protected;
                }
                let shown = self
                    .session_tab(session)
                    .map_or("", |index| self.tabs[index].label());
                let short_tag = self
                    .session_names
                    .get(&session)
                    .cloned()
                    .unwrap_or_else(|| format!("#{}", session.0));
                let counts = format_tab_pane_counts(
                    u32::try_from(tab_count).unwrap_or(u32::MAX),
                    pane_count,
                );
                let tooltip = if protected {
                    format!(
                        "{} · {shown} ({counts} · {})",
                        self.session_label(session),
                        gettext("Protected")
                    )
                } else {
                    format!("{} · {shown} ({counts})", self.session_label(session))
                };
                TabLabel {
                    key: TabKey::Session(session),
                    title: format!("{short_tag} · {shown}"),
                    tooltip,
                    attention,
                    busy,
                    protected,
                    session: Some(SessionLabel {
                        tabs: tab_count,
                        color: self.session_color(session),
                    }),
                }
            })
            .collect()
    }

    /// The tab of `session` it shows: the one shown last, or its first.
    pub(super) fn session_tab(&self, session: SessionId) -> Option<usize> {
        self.last_tabs
            .get(&session)
            .and_then(|&key| self.tab_of(key))
            .filter(|&index| self.tabs[index].session == session)
            .or_else(|| self.tabs.iter().position(|tab| tab.session == session))
    }

    /// Detaches from `session`, leaving its last tab and the window's profile for the
    /// next window to take up.
    pub(super) fn leave_session(&mut self, session: SessionId) {
        self.remember_tab();
        self.server.send(&Request::RememberSession {
            session,
            tab: self.last_tabs.get(&session).copied(),
            profile: self.profile.clone(),
        });
        self.server.send(&Request::Detach { session });
    }

    /// Goes back to what the window before this one had of `session`: its tab, and its
    /// profile when no other was asked for and this is the window's own session.
    pub(super) fn take_up_session(
        &mut self,
        session: SessionId,
        tab: Option<TerminalId>,
        profile: Option<String>,
    ) {
        if let Some(tab) = tab {
            self.last_tabs.insert(session, tab);
            let showing = self.tabs.get(self.selected).map(|tab| tab.session);
            if let Some(index) = self.tab_of(tab).filter(|_| showing == Some(session)) {
                self.show(index);
            }
        }
        if self.profile.is_none() && profile.is_some() && self.sessions.first() == Some(&session) {
            self.profile = profile;
            self.reconfigure(Config::load(self.profile.as_deref()));
        }
    }

    /// Remembers the tab shown as its session's last.
    pub(super) fn remember_tab(&mut self) {
        if let Some(tab) = self.tabs.get(self.selected) {
            self.last_tabs.insert(tab.session, tab.key);
        }
    }

    /// Shows `session`'s last tab.
    pub(super) fn show_session_tab(&mut self, session: SessionId) {
        if let Some(index) = self.session_tab(session) {
            self.show(index);
        }
    }

    /// A click on the strip's tab of the session at `index`: shows its last tab, or lists
    /// its tabs if the settings say so. A right click lists them whatever these say.
    pub(super) fn session_clicked(&mut self, index: usize) {
        let Some(&session) = self.sessions.get(index) else {
            return;
        };
        if self.config.session_click == SessionClick::Popup || self.shown_session() == Some(session)
        {
            self.session_popup(session);
        } else {
            self.show_session_tab(session);
        }
    }

    /// Shows the tab `steps` after `session`'s last, round from its last tab to its first.
    pub(super) fn step_tab_of(&mut self, session: SessionId, steps: i32) {
        let indices: Vec<usize> = (0..self.tabs.len())
            .filter(|&index| self.tabs[index].session == session)
            .collect();
        let Some(last) = self.session_tab(session) else {
            return;
        };
        let Some(at) = indices.iter().position(|&index| index == last) else {
            return;
        };
        let count = indices.len() as i64;
        let next = (at as i64 + i64::from(steps)).rem_euclid(count);
        self.show(indices[next as usize]);
    }

    /// Shows the last tab of the session `steps` after the shown one, round from the
    /// last to the first.
    pub(super) fn step_session(&mut self, steps: isize) {
        let Some(shown) = self.shown_session() else {
            return;
        };
        let (Some(at), Ok(count)) = (
            self.sessions.iter().position(|&session| session == shown),
            isize::try_from(self.sessions.len()),
        ) else {
            return;
        };
        let Ok(at) = isize::try_from(at) else {
            return;
        };
        let next = self.sessions[(at + steps).rem_euclid(count).unsigned_abs()];
        self.show_session_tab(next);
    }

    /// Shows the last tab of the window's session numbered `number` from 1.
    pub(super) fn nth_session(&mut self, number: usize) {
        if let Some(&session) = number.checked_sub(1).and_then(|at| self.sessions.get(at)) {
            self.show_session_tab(session);
        }
    }

    /// The keys of the shown session's tabs, in order.
    pub(super) fn session_keys(&self) -> Vec<TerminalId> {
        let session = self.shown_session();
        self.tabs
            .iter()
            .filter(|tab| Some(tab.session) == session)
            .map(|tab| tab.key)
            .collect()
    }

    /// Lists `session`'s tabs near the top of the window, with what can be done with it.
    pub(super) fn session_popup(&mut self, session: SessionId) {
        let at = self.keyed_menu_at();
        self.session_popup_at(session, at);
    }

    /// Lists `session`'s tabs at `at`, with what can be done with it.
    pub(super) fn session_popup_at(&mut self, session: SessionId, at: (f32, f32)) {
        let sections = self.popup_sections(session);
        self.chrome.menu = Some(Menu {
            sections,
            at,
            heading: Some((self.session_label(session), self.session_color(session))),
        });
        self.popup = Some(session);
        self.changed();
    }

    /// `session`'s tabs, then actions for its active tab and for the session itself.
    fn popup_sections(&self, session: SessionId) -> Vec<Vec<(Item, Choice)>> {
        let mut tab_actions = vec![item(&gettext("New Tab"), Choice::NewTabIn(session), true)];
        if let Some(key) = self.session_tab(session).map(|index| self.tabs[index].key) {
            let active_protected = self
                .tab_of(key)
                .is_some_and(|index| self.tabs[index].protected);
            tab_actions.push(item(&gettext("Rename Tab"), Choice::RenameTab(key), true));
            tab_actions.push(protect_tab_item(key, active_protected));
            tab_actions.push(destructive_item(
                &gettext("Close Tab"),
                Choice::CloseTab(key),
                !active_protected,
            ));
        }
        let session_protected = self.session_is_protected(session);
        vec![
            self.popup_tab_items(session),
            tab_actions,
            vec![
                item(
                    &gettext("Rename Session"),
                    Choice::RenameSession(session),
                    true,
                ),
                item(
                    &gettext("Detach Session"),
                    Choice::DetachSession(session),
                    true,
                ),
            ],
            vec![destructive_item(
                &gettext("Close Session"),
                Choice::CloseSession(session),
                !session_protected,
            )],
        ]
    }

    fn popup_tab_items(&self, session: SessionId) -> Vec<(Item, Choice)> {
        let shown = self.tabs.get(self.selected).map(|tab| tab.key);
        self.tabs
            .iter()
            .filter(|tab| tab.session == session)
            .map(|tab| {
                let item = Item {
                    label: tab.label().to_owned(),
                    enabled: true,
                    dot: tab.attention.then_some(ACCENT),
                    checked: Some(tab.key) == shown,
                    protected: tab.protected,
                    ..Item::default()
                };
                (item, Choice::ShowTab(tab.key))
            })
            .collect()
    }

    /// Lists the tabs again as they are now, if a session's list is open.
    pub(super) fn refresh_popup(&mut self) {
        let Some(session) = self.popup else {
            return;
        };
        if !self.sessions.contains(&session) {
            self.close_menu();
            return;
        }
        let sections = self.popup_sections(session);
        if let Some(menu) = &mut self.chrome.menu {
            menu.sections = sections;
            self.changed();
        }
    }

    /// Puts `session` at `place` among the window's sessions.
    pub(super) fn move_session(&mut self, session: SessionId, place: usize) {
        self.sessions.retain(|&shown| shown != session);
        self.sessions
            .insert(place.min(self.sessions.len()), session);
        self.keep_tabs_with_sessions();
    }

    /// Each session's tabs stay together, in the sessions' order.
    fn keep_tabs_with_sessions(&mut self) {
        let shown = self.tabs.get(self.selected).map(|tab| tab.key);
        let order = self.sessions.clone();
        self.tabs
            .sort_by_key(|tab| order.iter().position(|&s| s == tab.session));
        if let Some(index) = shown.and_then(|shown| self.tab_of(shown)) {
            self.selected = index;
        }
        self.retitle();
    }

    /// Gives `session` a window of its own, leaving this one.
    pub(super) fn session_to_window(&mut self, session: SessionId) {
        if self.sessions.len() > 1 {
            self.open_window(&["--session".into(), session.0.to_string()]);
            self.detach_session(session);
        }
    }

    /// Moves `key`'s tab to a new session, in a window of its own.
    pub(super) fn tab_to_window(&mut self, key: TerminalId) {
        if self.server.version < 2 || self.tabs.len() < 2 {
            return;
        }
        let id = self.server.ask(Question::NewSession);
        self.asked.insert(id, Asked::Window(key));
    }

    /// Moves `key`'s tab into `session`, new, and opens a window on it.
    pub(super) fn tab_into_window(&mut self, key: TerminalId, session: SessionId) {
        if self.tab_of(key).is_none() {
            self.server.send(&Request::CloseSession { session });
            return;
        }
        self.move_tab_to(key, session, 0);
        self.open_window(&["--session".into(), session.0.to_string()]);
    }
}
