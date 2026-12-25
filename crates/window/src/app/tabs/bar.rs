//! Tab bar dragging, reordering, detaching, attention marks, and window/tab titles.

use caret_protocol::{Request, SessionId, TerminalId};
use meridian_toolkit::DragPhase;

use super::{Tab, TabDrag};
use crate::app::App;
use crate::app::view::{TabKey, TabLabel};
use crate::tr;

impl App {
    /// Moves `terminal`'s tab to `index` of its session's tabs, keeping the one shown.
    pub(in crate::app) fn tab_moved(&mut self, terminal: TerminalId, index: u32) {
        let Some(from) = self.tab_of(terminal) else {
            return;
        };
        let (start, count) = self.group(self.tabs[from].session);
        let max = count.saturating_sub(1);
        let to = start + usize::try_from(index).map_or(max, |index| index.min(max));
        self.move_tab_locally(from, to);
    }

    /// Shows the tab after or before the shown one, or the session's next or last tab
    /// while the window shows several, as the wheel turns over the tabs.
    pub(in crate::app) fn turn_tabs(&mut self, turned: f32) {
        let steps = if turned > 0.0 { 1 } else { -1 };
        if turned == 0.0 {
            return;
        }
        match self.shown_session().filter(|_| self.grouped()) {
            Some(session) => self.step_tab_of(session, steps),
            None => self.step_tab(steps as isize),
        }
    }

    fn tab_key_at(&self, index: usize) -> Option<TabKey> {
        if self.grouped() {
            self.sessions.get(index).copied().map(TabKey::Session)
        } else {
            self.tabs.get(index).map(|tab| TabKey::Tab(tab.key))
        }
    }

    fn dragged_tab_index(&self) -> Option<usize> {
        let drag = self.tab_drag?;
        match (self.grouped(), drag.key) {
            (true, TabKey::Session(session)) => {
                self.sessions.iter().position(|&shown| shown == session)
            }
            (false, TabKey::Tab(terminal)) => self.tab_of(terminal),
            _ => None,
        }
    }

    fn move_tab_locally(&mut self, from: usize, to: usize) {
        let shown = self.tabs.get(self.selected).map(|tab| tab.key);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to.min(self.tabs.len()), tab);
        if let Some(index) = shown.and_then(|shown| self.tab_of(shown)) {
            self.selected = index;
        }
        self.retitle();
    }

    fn restore_dragged_tab(&mut self, drag: TabDrag) {
        match drag.key {
            TabKey::Session(session) => {
                if self.sessions.contains(&session) {
                    self.move_session(session, drag.origin);
                }
            }
            TabKey::Tab(terminal) => {
                if let Some(now) = self.tab_of(terminal) {
                    let (start, count) = self.group(self.tabs[now].session);
                    let to = start + drag.origin.min(count.saturating_sub(1));
                    self.move_tab_locally(now, to);
                }
            }
        }
    }

    /// Live-shuffles the dragged tab or session into the slot before `before`.
    pub(in crate::app) fn tab_over(&mut self, before: usize) {
        let Some(drag) = self.tab_drag else {
            return;
        };
        let Some(now) = self.dragged_tab_index() else {
            self.tab_drag = None;
            self.retitle();
            return;
        };
        let len = if self.grouped() {
            self.sessions.len()
        } else {
            self.tabs.len()
        };
        let clamped = before.min(len);
        let to = if clamped > now { clamped - 1 } else { clamped };
        if to == now || to >= len {
            return;
        }
        match drag.key {
            TabKey::Session(session) => self.move_session(session, to),
            TabKey::Tab(_) => self.move_tab_locally(now, to),
        }
        if let Some(drag) = &mut self.tab_drag {
            drag.moved = true;
        }
    }

    /// Follows the drag of the tab, or the session's tab, at `index` on the toolbar:
    /// recesses its slot while dragging, commits a live-shuffled tab move on drop,
    /// and restores its origin slot on refusal.
    pub(in crate::app) fn tab_dragged(&mut self, index: usize, phase: DragPhase) {
        match phase {
            DragPhase::Moved => {}
            DragPhase::Began => {
                if let Some(key) = self.tab_key_at(index) {
                    self.tab_drag = Some(TabDrag {
                        key,
                        origin: index,
                        moved: false,
                    });
                    self.retitle();
                }
            }
            DragPhase::Refused => {
                let Some(drag) = self.tab_drag.take() else {
                    return;
                };
                if drag.moved {
                    self.restore_dragged_tab(drag);
                }
                self.retitle();
            }
            DragPhase::Ended => {
                if let Some(drag) = self.tab_drag.take() {
                    self.commit_tab_drag(drag);
                    self.retitle();
                }
            }
        }
    }

    fn commit_tab_drag(&mut self, drag: TabDrag) {
        if !drag.moved {
            return;
        }
        let TabKey::Tab(terminal) = drag.key else {
            return;
        };
        let Some(now) = self.tab_of(terminal) else {
            return;
        };
        let session = self.tabs[now].session;
        let (start, _) = self.group(session);
        let at = now - start;
        if at != drag.origin {
            self.move_tab_to(terminal, session, at);
        }
    }

    /// Gives the tab, or the session's tab, dragged out of the window a window of its own.
    pub(in crate::app) fn tab_detached(&mut self, index: usize) {
        let target = self
            .tab_drag
            .take()
            .map(|drag| drag.key)
            .or_else(|| self.tab_key_at(index));
        self.retitle();
        match target {
            Some(TabKey::Session(session)) => self.session_to_window(session),
            Some(TabKey::Tab(key)) => self.tab_to_window(key),
            None => {}
        }
    }

    /// Puts `terminal`'s tab at `index` of `session`'s tabs, which the window may not
    /// show.
    pub(in crate::app) fn move_tab_to(
        &mut self,
        terminal: TerminalId,
        session: SessionId,
        index: usize,
    ) {
        let Some(from) = self.tab_of(terminal) else {
            return;
        };
        self.server.send(&Request::MoveTab {
            terminal,
            session,
            index: u32::try_from(index).unwrap_or(u32::MAX),
        });
        if self.tabs[from].session == session {
            return;
        }
        // The server tells only the other clients of a tab moved between sessions.
        if !self.sessions.contains(&session) {
            let (key, protected) = (self.tabs[from].key, self.tabs[from].protected);
            self.tab_closed(terminal);
            if protected {
                self.protected_tabs.insert((session, key));
            }
            self.retitle();
            return;
        }
        let shown = self.tabs.get(self.selected).map(|tab| tab.key);
        let mut tab = self.tabs.remove(from);
        let old_session = tab.session;
        tab.session = session;
        if tab.protected {
            self.protected_tabs.remove(&(old_session, tab.key));
            self.protected_tabs.insert((session, tab.key));
        }
        let (start, count) = self.group(session);
        self.tabs.insert(start + index.min(count), tab);
        if let Some(index) = shown.and_then(|shown| self.tab_of(shown)) {
            self.selected = index;
        }
        self.retitle();
    }

    pub(in crate::app) fn tab_title(&self, terminal: TerminalId) -> String {
        self.tab_of(terminal)
            .map_or_else(String::new, |index| self.tabs[index].label())
    }

    pub(in crate::app) fn tab_custom_name(&self, terminal: TerminalId) -> Option<String> {
        let index = self.tab_of(terminal)?;
        self.tabs[index]
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    }

    pub(in crate::app) fn tab_program_title(&self, terminal: TerminalId) -> String {
        self.tab_of(terminal)
            .and_then(|index| {
                let tab = &self.tabs[index];
                tab.panes
                    .get(&tab.focused)
                    .map(|pane| pane.title.as_str())
                    .filter(|title| !title.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| tr!("terminal"))
    }

    /// Whether `terminal`'s pane is in sight: in the tab shown, in the window that has
    /// the focus.
    pub(in crate::app) fn seen(&self, terminal: TerminalId) -> bool {
        self.chrome.active
            && self
                .tabs
                .get(self.selected)
                .is_some_and(|tab| tab.root.contains(terminal))
    }

    /// Marks `terminal`'s tab for something that happened in it, unless it is in sight;
    /// whether it was out of sight.
    pub(in crate::app) fn draw_attention(&mut self, terminal: TerminalId) -> bool {
        let Some(index) = self.tab_of(terminal).filter(|_| !self.seen(terminal)) else {
            return false;
        };
        if !self.tabs[index].attention {
            self.tabs[index].attention = true;
            self.retitle();
        }
        true
    }

    /// Takes the mark off the shown tab, which is in sight again.
    pub(in crate::app) fn attended(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.selected)
            && std::mem::take(&mut tab.attention)
        {
            self.retitle();
        }
    }

    /// Shows the shown tab's title on the toolbar, or there every tab's, or every
    /// session's while the window shows several.
    pub(in crate::app) fn retitle(&mut self) {
        let shown = self.tabs.get(self.selected);
        let (title, page_title, page_subtitle) = self.window_title_parts(shown);
        let current_protected = shown.is_some_and(|tab| tab.protected);
        if title != self.chrome.title
            || page_title != self.chrome.page_title
            || page_subtitle != self.chrome.page_subtitle
            || current_protected != self.chrome.current_protected
        {
            self.chrome.title = title;
            self.chrome.page_title = page_title;
            self.chrome.page_subtitle = page_subtitle;
            self.chrome.current_protected = current_protected;
            self.changed();
        }
        let (labels, selected) = if self.grouped() {
            let session = self.shown_session();
            let selected = self
                .sessions
                .iter()
                .position(|&shown| Some(shown) == session)
                .unwrap_or(0);
            (self.session_labels(), selected)
        } else {
            (self.tabs.iter().map(tab_label).collect(), self.selected)
        };
        let dragged_tab = self.dragged_tab_index();
        if (&labels, selected, dragged_tab)
            != (
                &self.chrome.tabs,
                self.chrome.selected,
                self.chrome.dragged_tab,
            )
        {
            self.chrome.tabs = labels;
            self.chrome.selected = selected;
            self.chrome.dragged_tab = dragged_tab;
            self.changed();
        }
        self.refresh_popup();
        self.dirty = true;
        self.draw();
    }

    fn window_title_parts(&self, shown: Option<&Tab>) -> (String, Option<String>, Option<String>) {
        match shown {
            None => (tr!("terminal"), None, None),
            Some(tab) if self.grouped() => {
                let label = tab.label();
                (
                    format!("{} · {label}", self.session_label(tab.session)),
                    Some(label),
                    Some(self.session_label(tab.session)),
                )
            }
            Some(tab) => {
                let label = tab.label();
                match self.session_names.get(&tab.session) {
                    Some(name) => (format!("{name} — {label}"), Some(label), Some(name.clone())),
                    None => (label.clone(), Some(label), None),
                }
            }
        }
    }
}

fn tab_label(tab: &Tab) -> TabLabel {
    let title = tab.label();
    let panes = u32::try_from(tab.panes.len()).unwrap_or(u32::MAX);
    let tooltip = if panes > 1 {
        let pane_text = tr!("pane-count", count = panes);
        if tab.protected {
            format!("{title} ({pane_text} · {})", tr!("protected"))
        } else {
            format!("{title} ({pane_text})")
        }
    } else if tab.protected {
        format!("{title} · {}", tr!("protected"))
    } else {
        title.clone()
    };
    TabLabel {
        key: TabKey::Tab(tab.key),
        title,
        tooltip,
        attention: tab.attention,
        busy: tab.busy(),
        protected: tab.protected,
        session: None,
    }
}
