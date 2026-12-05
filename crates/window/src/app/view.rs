//! What the window shows around its terminals, as the toolkit's views: the toolbar with
//! the tab's title or the tabs, the window menu, the find bar, the status pill, menus and
//! dialogs; and the terminals' frames, whose keys, pointer and fingers go straight to the
//! window without a view being made again.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use caret_protocol::{SessionId, TerminalId};
use gettextrs::gettext;
use meridian_toolkit::prelude::*;
use meridian_toolkit::style::{Choices, Scheme};
use meridian_toolkit::{Side, ToolbarItem, about_dialog};

use super::confirm::{Appearance, Dialog};
use super::menus::{Choice, Item, Menu};
use super::preferences::{PrefMsg, PreferencesState};
use super::{App, about_info, sessions};
use crate::config::SessionListClick;
use crate::i18n::{gettext_f, ngettext_f};
use crate::shortcuts::Action;

pub use super::sessions::ACCENT;

/// What `#rrggbbaa` is to the toolkit.
fn rgba(color: u32) -> meridian_toolkit::style::Color {
    let [red, green, blue, alpha] = color.to_be_bytes();
    let channel = |value: u8| f32::from(value) / 255.0;
    [channel(red), channel(green), channel(blue), channel(alpha)]
}

/// Packs a toolkit RGBA colour back into `#rrggbbaa` for Vulkan quads.
fn pack_rgba(color: meridian_toolkit::style::Color) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    u32::from_be_bytes([
        channel(color[0]),
        channel(color[1]),
        channel(color[2]),
        channel(color[3]),
    ])
}

/// Stable identity for a toolbar tab or session tab across reorders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabKey {
    Tab(TerminalId),
    Session(SessionId),
}

/// A tab as the toolbar shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLabel {
    pub key: TabKey,
    pub title: String,
    pub tooltip: String,
    /// Something happened in the tab while it was out of sight.
    pub attention: bool,
    /// A command has run in it for a while.
    pub busy: bool,
    /// The tab (or a tab in this session) is protected from closing.
    pub protected: bool,
    /// It stands for a session, while the window shows several.
    pub session: Option<SessionLabel>,
}

/// What a session's tab shows beside its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionLabel {
    /// How many tabs it has.
    pub tabs: usize,
    pub color: Option<u32>,
}

/// The bar to find text in the history with.
#[derive(Debug, Default)]
pub struct Search {
    pub text: String,
    /// The text was found, or there is none to find.
    pub found: bool,
}

/// Where a session shown in the Sessions dialog currently lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPlacement {
    Here,
    Elsewhere,
    Detached,
}

/// A row shown in the Sessions switcher dialog.
#[derive(Debug, Clone)]
pub struct SessionRow {
    pub session: SessionId,
    pub title: String,
    pub subtitle: String,
    pub color: Option<u32>,
    pub current: bool,
    pub placement: SessionPlacement,
    pub named: bool,
    pub programs: Option<Vec<String>>,
    pub protected_tabs: u32,
}

/// The Sessions switcher dialog state.
#[derive(Debug, Clone)]
pub struct SessionsSheet {
    pub rows: Vec<SessionRow>,
    pub filter: String,
    pub search_open: bool,
    pub selecting: bool,
    pub selected: BTreeSet<SessionId>,
    pub list_click: SessionListClick,
}

/// The window's state as its views show it.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate part of how the window shows"
)]
pub struct Chrome {
    pub dark: bool,
    /// The window has the keyboard, or was used last.
    pub active: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    /// The toolbar is shown; hidden, the window keeps its other parts.
    pub header_bar: bool,
    /// Full window title for `xdg_toplevel::set_title` and screen readers.
    pub title: String,
    /// Single-tab toolbar title pill (omitted before any tab opens).
    pub page_title: Option<String>,
    /// Single-tab toolbar subtitle (shown when a single tab is in a named session).
    pub page_subtitle: Option<String>,
    /// Whether the currently shown tab is protected from closing.
    pub current_protected: bool,
    /// The tabs as the toolbar shows them, which one is shown, and any actively dragged slot.
    pub tabs: Vec<TabLabel>,
    pub selected: usize,
    pub dragged_tab: Option<usize>,
    /// The find bar, while it is open.
    pub search: Option<Search>,
    /// The address of the link under the pointer.
    pub link: Option<String>,
    /// A dialog over the window.
    pub dialog: Option<Dialog>,
    /// The Sessions switcher dialog, while it is open.
    pub sessions: Option<SessionsSheet>,
    /// The Preferences dialog, while it is open.
    pub preferences: Option<PreferencesState>,
    /// A menu over the window.
    pub menu: Option<Menu>,
    /// The list of shortcuts is open.
    pub shortcut_list: bool,
    /// The About Caret dialog is open (from the hidden-toolbar menu).
    pub about: bool,
    /// Known detached sessions on the server, for the toolbar Sessions indicator.
    pub detached: u32,
    /// The keys of a mode the window is in.
    pub hints: Option<String>,
}

/// What the views tell the window. Kept compact (<= 64 bytes) so deep view trees stay
/// small on the stack.
#[derive(Clone)]
pub enum Message {
    /// What the views show changed.
    Changed,
    /// Where the terminals' frame is laid out on the window, in logical pixels.
    Placed(f32, f32, f32, f32),
    /// The window's logical size, compositor state, or active output changed.
    Geometry(Box<WindowGeometry>),
    /// Display scale factor changed.
    Scale(f32),
    /// Session accent colour changed.
    Accent(u32),
    /// Session dark/light scheme changed.
    Scheme(bool),
    Act(Action),
    Chose(Box<Choice>),
    MenuClosed,
    ShowTab(usize),
    CloseTab(usize),
    TabMenu(usize, f32, f32),
    NewTabMenu(f32, f32),
    TabWheel(f32),
    TabDragged(usize, DragPhase),
    TabOver(usize),
    TabDetached(usize),
    Respond(usize),
    DialogText(String),
    Swatch(usize),
    SearchText(String),
    Find {
        upwards: bool,
    },
    CloseSearch,
    CloseSessions,
    SessionSearchOpen,
    SessionSearchType(String),
    SessionSearchClose,
    SessionFilter(String),
    SessionFilterSubmit,
    SessionSelectStart,
    SessionToggle(SessionId),
    SessionSelectAll,
    SessionDeselectAll,
    SessionSelectCancel,
    CloseShortcutList,
    CloseAbout,
    OpenUri(String),
    Pref(Box<PrefMsg>),
    ClosePreferences,
    Focused(bool),
    DropOver,
    Dropped(Box<DropData>),
    Pasted(Option<String>),
    Close,
}

/// Calls `then` with the window behind `me`, if it is still there and free.
pub(super) fn with<R>(me: &Weak<RefCell<App>>, then: impl FnOnce(&mut App) -> R) -> Option<R> {
    let app = me.upgrade()?;
    let mut app = app.try_borrow_mut().ok()?;
    Some(then(&mut app))
}

/// The window as the toolkit runs it.
pub struct Window {
    pub app: Rc<RefCell<App>>,
}

impl meridian_toolkit::App for Window {
    type Message = Message;

    fn update(&mut self, message: Message) {
        self.app.borrow_mut().update(message);
    }

    fn body(&self, cx: &Context) -> Body<Message> {
        self.app.borrow().body(cx)
    }

    fn choices(&self, session: Choices) -> Choices {
        let app = self.app.borrow();
        let scheme = match app.config.color_scheme {
            crate::config::ColorScheme::System => session.scheme,
            crate::config::ColorScheme::Light | crate::config::ColorScheme::Dark => {
                if app.chrome.dark {
                    Scheme::Dark
                } else {
                    Scheme::Light
                }
            }
        };
        Choices { scheme, ..session }
    }
}

impl App {
    pub(super) fn update(&mut self, message: Message) {
        self.change_sent = false;
        match message {
            Message::Changed | Message::DropOver | Message::Pasted(None) => {}
            Message::Placed(x, y, width, height) => self.placed_at((x, y), (width, height)),
            Message::Geometry(geometry) => self.geometry_changed(&geometry),
            Message::Scale(scale) => self.scale_changed(scale),
            Message::Accent(accent) => self.accent_changed(accent),
            Message::Scheme(dark) => self.scheme_changed(dark),
            Message::Act(action) => self.act_and_focus(action),
            Message::Chose(choice) => self.choose(*choice),
            Message::MenuClosed => self.close_menu(),
            Message::ShowTab(index) => {
                if self.grouped() {
                    self.session_clicked(index);
                } else {
                    self.show(index);
                }
            }
            Message::CloseTab(index) => {
                if !self.grouped() {
                    self.close_tab(index);
                } else if self.config.middle_click_detach
                    && let Some(&session) = self.sessions.get(index)
                {
                    self.detach_session(session);
                }
            }
            Message::TabMenu(index, x, y) => {
                if self.grouped() {
                    if let Some(&session) = self.sessions.get(index) {
                        self.session_popup_at(session, (x, y));
                    }
                } else {
                    self.tab_menu(index, (x, y));
                }
            }
            Message::NewTabMenu(x, y) => self.open_new_menu((x, y)),
            Message::TabWheel(turned) => self.turn_tabs(turned),
            Message::TabDragged(index, phase) => self.tab_dragged(index, phase),
            Message::TabOver(index) => self.tab_over(index),
            Message::TabDetached(index) => self.tab_detached(index),
            Message::Respond(index) => self.press_response(index),
            Message::DialogText(text) => self.dialog_text_changed(text),
            Message::Swatch(index) => self.pick_swatch(index),
            Message::SearchText(text) => self.search_typed(text),
            Message::Find { upwards } => self.find(upwards),
            Message::CloseSearch => self.close_search(),
            Message::CloseSessions => self.close_sessions_dialog(),
            Message::SessionSearchOpen => self.open_session_search(),
            Message::SessionSearchType(text) => self.type_session_search(&text),
            Message::SessionSearchClose => self.close_session_search(),
            Message::SessionFilter(query) => self.session_filter_changed(query),
            Message::SessionFilterSubmit => self.session_filter_submit(),
            Message::SessionSelectStart => self.start_session_selection(),
            Message::SessionToggle(session) => self.toggle_session_selection(session),
            Message::SessionSelectAll => self.select_all_sessions(),
            Message::SessionDeselectAll => self.deselect_all_sessions(),
            Message::SessionSelectCancel => self.exit_session_selection(),
            Message::CloseShortcutList => self.close_shortcut_list(),
            Message::CloseAbout => self.close_about(),
            Message::OpenUri(uri) => self.ui.open(uri),
            Message::Pref(msg) => self.handle_pref(*msg),
            Message::ClosePreferences => self.close_preferences(),
            Message::Focused(focused) => {
                if focused != self.focused {
                    self.set_focus(focused);
                }
            }
            Message::Dropped(data) => self.dropped(*data),
            Message::Pasted(Some(text)) => self.pasted(text.as_bytes()),
            Message::Close => self.close(),
        }
    }

    fn act_and_focus(&mut self, action: Action) {
        self.act(action);
        if matches!(action, Action::NewTab | Action::NewSession) {
            self.ui.focus("terminal");
        }
    }

    /// Has the views made again, once, for what changed.
    pub(super) fn changed(&mut self) {
        if !self.change_sent {
            self.change_sent = true;
            self.ui.send(Message::Changed);
        }
    }

    pub(super) fn body(&self, cx: &Context) -> Body<Message> {
        self.follow_style(cx);
        let page = self.main_page();
        let mut body = Body::page(page)
            .window_title(self.chrome.title.clone())
            .default_shortcuts(false)
            .menu(menu_items(&self.main_sections()))
            .menu_footer(vec![MenuItem::new(gettext("Quit"), Message::Close)])
            .on_window_change(|geometry| Message::Geometry(Box::new(geometry)))
            .on_close(Message::Close);
        for (accelerator, action) in self.window_shortcuts() {
            body = body.shortcut(&accelerator, Message::Act(action));
        }
        body.over(self.overlays())
    }

    fn main_page(&self) -> Page<Message> {
        let search = self.chrome.search.as_ref().map(find_bar);
        let content = column(vec![
            search_bar(search.is_some(), search.unwrap_or_else(empty)),
            self.terminal_view(),
        ]);
        let background = self.grid.background;
        let new_tab_button = icon_button("list-add-symbolic", gettext("New Tab"))
            .focusable(false)
            .on_press(Message::Act(Action::NewTab))
            .on_secondary_press(Message::NewTabMenu);
        let mut page = Page::new(content)
            .background([
                f32::from(background.r) / 255.0,
                f32::from(background.g) / 255.0,
                f32::from(background.b) / 255.0,
                self.config.opacity,
            ])
            .toolbar_hidden(!self.chrome.header_bar || self.chrome.fullscreen)
            .leading(self.sessions_toolbar_button())
            .leading(new_tab_button);
        if self.chrome.tabs.len() <= 1 && self.chrome.current_protected {
            page = page.action(Self::protected_toolbar_button());
        }
        page = page.action(self.find_toolbar_button());
        if self.chrome.tabs.len() > 1 {
            page = page.middle(self.tab_bar());
            // Keep the active tab in sight when tabs overflow horizontally.
            let active = self
                .chrome
                .tabs
                .get(self.chrome.selected)
                .map(|tab| tab.key);
            if self.tab_revealed.get() != active {
                self.tab_revealed.set(active);
                if let Some(key) = active {
                    self.ui.reveal(key);
                }
            }
        } else {
            self.tab_revealed.set(None);
            if let Some(title) = &self.chrome.page_title {
                page = page.title(title.clone());
            }
            if let Some(subtitle) = &self.chrome.page_subtitle {
                page = page.subtitle(subtitle.clone());
            }
        }
        page
    }

    fn sessions_toolbar_button(&self) -> View<Message> {
        let tooltip = if self.chrome.detached > 0 {
            ngettext_f(
                "Sessions ({count} detached)",
                "Sessions ({count} detached)",
                self.chrome.detached,
                &[("count", &self.chrome.detached.to_string())],
            )
        } else {
            gettext("Sessions")
        };
        let button = icon_button("focus-windows-symbolic", tooltip)
            .focusable(false)
            .on_press(Message::Act(Action::Sessions))
            .into_toolbar_item();
        if self.chrome.detached == 0 {
            return button;
        }
        let dot: View<Message> = empty()
            .background(paint::ACCENT)
            .min_size(6.0, 6.0)
            .max_width(6.0)
            .max_height(6.0)
            .radius(3.0)
            .inert()
            .align(Align::End, Align::Start)
            .margin(Insets::all(3.0));
        overlay(vec![button, dot]).into()
    }

    fn protected_toolbar_button() -> Button<Message> {
        icon_button("changes-prevent-symbolic", gettext("Unprotect Tab"))
            .focusable(false)
            .toggled(true)
            .background(paint::ACCENT_SOFT)
            .foreground(paint::ACCENT)
            .on_press(Message::Act(Action::ProtectTab))
    }

    fn find_toolbar_button(&self) -> Button<Message> {
        let search_open = self.chrome.search.is_some();
        let button = icon_button("system-search-symbolic", gettext("Find"))
            .focusable(false)
            .toggled(search_open)
            .on_press(if search_open {
                Message::CloseSearch
            } else {
                Message::Act(Action::Find)
            });
        if search_open {
            button
                .background(paint::ACCENT_SOFT)
                .foreground(paint::ACCENT)
        } else {
            button
        }
    }

    fn overlays(&self) -> Vec<View<Message>> {
        let mut over: Vec<View<Message>> = Vec::new();
        if let Some(prefs) = &self.chrome.preferences {
            over.push(self.preferences_view(prefs));
        }
        if let Some(sessions) = &self.chrome.sessions {
            over.push(self.sessions_dialog(sessions));
        }
        if let Some(dialog) = &self.chrome.dialog {
            over.push(dialog_view(dialog));
        }
        if self.chrome.shortcut_list {
            over.push(shortcuts_dialog(
                &self.shortcut_sections(),
                Message::CloseShortcutList,
            ));
        }
        if self.chrome.about {
            over.push(about_dialog(
                &about_info(),
                Message::CloseAbout,
                Message::OpenUri,
            ));
        }
        if let Some(menu) = &self.chrome.menu {
            over.push(menu_view(menu));
        }
        over
    }

    /// Syncs display scale and session accent from `cx` once per change.
    fn follow_style(&self, cx: &Context) {
        let scale = cx.scale();
        if self.scale_told.get() != Some(scale) {
            self.scale_told.set(Some(scale));
            self.ui.send(Message::Scale(scale));
        }
        let accent = pack_rgba(cx.style().accent.background);
        if self.accent_told.get() != Some(accent) {
            self.accent_told.set(Some(accent));
            self.ui.send(Message::Accent(accent));
        }
        #[cfg(test)]
        self.drawn_scheme.set(Some(cx.style().scheme));
        if self.config.color_scheme == crate::config::ColorScheme::System {
            let session_dark = cx.style().scheme == Scheme::Dark;
            if self.scheme_told.get() != Some(session_dark) {
                self.scheme_told.set(Some(session_dark));
                self.ui.send(Message::Scheme(session_dark));
            }
        } else {
            self.scheme_told.set(None);
        }
    }

    /// The terminals' frame, with the text being composed and the status pill over it.
    fn terminal_view(&self) -> View<Message> {
        let me = &self.me;
        let keys = me.clone();
        let composed = me.clone();
        let pointed = me.clone();
        let scrolled = me.clone();
        let rested = me.clone();
        let touched = me.clone();
        let described = me.clone();
        let surface = match self.frame_sink() {
            Some(sink) => frame_sink_exact(sink),
            None => empty(),
        };
        let frame = surface
            .expand()
            .key("terminal")
            .focusable(true)
            .autofocus()
            .on_key_direct(move |keystroke| {
                with(&keys, |app| app.keystroke(keystroke)).unwrap_or(false)
            })
            .text_input(TextPurpose::Terminal, self.ime.clone(), move |event| {
                with(&composed, |app| app.ime(event));
            })
            .on_pointer_direct(move |event| {
                with(&pointed, |app| app.pointer_event(event)).unwrap_or(false)
            })
            .on_scroll_direct(move |delta| {
                with(&scrolled, |app| app.scroll_event(&delta)).unwrap_or(false)
            })
            .on_scroll_end_direct(move || {
                with(&rested, App::scroll_ended);
            })
            .on_touch(move |touch| {
                with(&touched, |app| app.touched(&touch));
                None
            })
            .on_focus(Message::Focused)
            .on_drop(|event| match event.phase {
                DropPhase::Over => Some(Message::DropOver),
                DropPhase::Left => None,
                DropPhase::Dropped(data) => Some(Message::Dropped(Box::new(data))),
            })
            .on_placed(|placed| Message::Placed(placed.x, placed.y, placed.width, placed.height))
            .dynamic_cursor(self.cursor.clone())
            .accessible_terminal(self.access.clone(), move || {
                described
                    .upgrade()
                    .and_then(|app| app.try_borrow().ok().map(|app| app.described()))
                    .unwrap_or_default()
            });
        let mut layers = vec![frame];
        if let Some(preedit) = self.preedit_view() {
            layers.push(preedit);
        }
        if let Some(status) = self.chrome.hints.as_ref().or(self.chrome.link.as_ref()) {
            layers.push(
                pill(label(status.clone()).ellipsize(), Insets::xy(14.0, 0.0))
                    .inert()
                    .align(Align::Start, Align::End)
                    .margin(Insets::all(8.0))
                    .key("status"),
            );
        }
        overlay(layers).expand().into()
    }

    /// The text an input method is composing, over the cursor's cell.
    fn preedit_view(&self) -> Option<View<Message>> {
        let text = self.preedit.clone()?;
        let (x, y, _, height) = self.cursor_cell()?;
        let color = self.palette.foreground;
        let background = self.grid.background;
        let max_left = self
            .size
            .map_or(x, |(width, _)| (width as f32 - 32.0).max(0.0));
        let left = x.clamp(0.0, max_left);
        Some(
            label(text)
                .font(Font::MONOSPACE)
                .color(rgba(crate::grid::packed(color) << 8 | 0xff))
                .min_height(height)
                .background(rgba(crate::grid::packed(background) << 8 | 0xff))
                .border(1.0, paint::ACCENT)
                .radius(2.0)
                .inert()
                .align(Align::Start, Align::Start)
                .margin(Insets {
                    left,
                    top: y.max(0.0),
                    ..Insets::default()
                })
                .key("preedit")
                .into(),
        )
    }

    /// The tabs, or the sessions while the window shows several, on the toolbar.
    fn tab_bar(&self) -> View<Message> {
        let items = self.chrome.tabs.iter().map(|tab| {
            let mut item = TabItem::new(tab.title.clone())
                .tooltip(tab.tooltip.clone())
                .key(tab.key);
            let mut leading: Vec<View<Message>> = Vec::new();
            if tab.protected {
                leading.push(icon("changes-prevent-symbolic", 12.0).into());
            }
            if let Some(session) = &tab.session {
                item = item.closable(false);
                if let Some(color) = session.color {
                    item = item.accent(rgba(color));
                }
                if session.tabs > 1 {
                    let count = u32::try_from(session.tabs).unwrap_or(u32::MAX);
                    if tab.attention {
                        leading.push(badge(count.to_string(), BadgeKind::Accent));
                    } else if let Some(badge) = count_badge(count) {
                        leading.push(badge);
                    }
                } else if tab.attention {
                    leading.push(
                        empty()
                            .background(paint::ACCENT)
                            .min_size(8.0, 8.0)
                            .max_width(8.0)
                            .max_height(8.0)
                            .radius(4.0),
                    );
                }
            } else {
                if tab.protected {
                    item = item.closable(false);
                }
                if tab.busy {
                    leading.push(spinner().min_size(12.0, 12.0));
                } else if tab.attention {
                    leading.push(
                        empty()
                            .background(paint::ACCENT)
                            .min_size(8.0, 8.0)
                            .max_width(8.0)
                            .max_height(8.0)
                            .radius(4.0),
                    );
                }
            }
            match leading.len() {
                0 => {}
                1 => {
                    if let Some(only) = leading.pop() {
                        item = item.leading(only);
                    }
                }
                _ => {
                    item = item.leading(
                        row(leading)
                            .spacing(4.0)
                            .align(Align::Center, Align::Center),
                    );
                }
            }
            item
        });
        tab_bar_items(
            items,
            self.chrome.selected,
            Message::ShowTab,
            Message::CloseTab,
        )
        .focusable(false)
        .on_wheel(|_, dy| Message::TabWheel(dy))
        .menu(Message::TabMenu)
        .movable(Message::TabDragged, Message::TabOver)
        .dragged(self.chrome.dragged_tab)
        .detach(Message::TabDetached)
        .into()
    }
}

/// The find bar: a search pill with inline previous, next, and close controls.
fn find_bar(search: &Search) -> View<Message> {
    let has_text = !search.text.is_empty();
    let not_found = has_text && !search.found;
    let prev = icon_button("go-up-symbolic", gettext("Find Previous"))
        .flat()
        .small()
        .enabled(has_text)
        .on_press(Message::Find { upwards: true });
    let next = icon_button("go-down-symbolic", gettext("Find Next"))
        .flat()
        .small()
        .enabled(has_text)
        .on_press(Message::Find { upwards: false });
    let close = icon_button("window-close-symbolic", gettext("Close Find"))
        .flat()
        .small()
        .on_press(Message::CloseSearch);
    let mut field = search_entry(&search.text, gettext("Find"), Message::SearchText).autofocus();
    if not_found {
        field = field
            .suffix(badge(gettext("No matches"), BadgeKind::Error))
            .accessible_description(gettext("No matches"));
    }
    field
        .suffix(prev)
        .suffix(next)
        .suffix(close)
        .key("find")
        .on_key(|keystroke| {
            if !keystroke.pressed {
                return None;
            }
            match keystroke.keysym {
                Keysym::Escape => Some(Message::CloseSearch),
                Keysym::Return | Keysym::KP_Enter => Some(Message::Find {
                    upwards: !keystroke.modifiers.shift,
                }),
                _ => None,
            }
        })
        .expand_width()
        .into()
}

/// `sections` as the toolkit's menu items.
pub(super) fn menu_items(sections: &[Vec<(Item, Choice)>]) -> Vec<Vec<MenuItem<Message>>> {
    sections
        .iter()
        .map(|section| {
            section
                .iter()
                .map(|(item, choice)| menu_item(item, choice))
                .collect::<Vec<_>>()
        })
        .filter(|section| !section.is_empty())
        .collect()
}

fn menu_item(item: &Item, choice: &Choice) -> MenuItem<Message> {
    if item.title {
        return MenuItem::heading(item.label.clone());
    }
    let mut made = if let Some(sections) = &item.submenu {
        MenuItem::submenu(item.label.clone(), menu_items(sections)).enabled(item.enabled)
    } else {
        MenuItem::new(item.label.clone(), Message::Chose(Box::new(choice.clone())))
            .enabled(item.enabled)
    };
    if item.checked {
        made = made.checked(true);
    }
    if item.destructive {
        made = made.destructive();
    }
    if let Some(dot) = item.dot {
        made = made.swatch(rgba(dot));
    }
    if let Some(picture) = &item.picture {
        made = made.leading(diagram(picture));
    } else if item.protected {
        made = made.leading(icon("changes-prevent-symbolic", 14.0));
    }
    made
}

/// The side of a layout's picture beside its preset's name, in logical pixels.
const DIAGRAM: f32 = 16.0;

/// A layout's panes, as rectangles in a square of side 1, drawn small.
fn diagram(rects: &[[f32; 4]]) -> View<Message> {
    let gap = 1.0;
    let panes = rects.iter().map(|&[x, y, width, height]| {
        empty()
            .background(paint::ON_WINDOW.opacity(0.6))
            .radius(1.5)
            .min_size(
                (width * DIAGRAM - gap).max(1.0),
                (height * DIAGRAM - gap).max(1.0),
            )
            .max_width((width * DIAGRAM - gap).max(1.0))
            .max_height((height * DIAGRAM - gap).max(1.0))
            .align(Align::Start, Align::Start)
            .margin(Insets {
                left: x * DIAGRAM,
                top: y * DIAGRAM,
                ..Insets::default()
            })
    });
    overlay(panes.collect::<Vec<_>>())
        .min_size(DIAGRAM, DIAGRAM)
        .max_width(DIAGRAM)
        .max_height(DIAGRAM)
        .into()
}

fn menu_view(menu: &Menu) -> View<Message> {
    let sections = menu_items(&menu.sections);
    let shown = match &menu.heading {
        Some((heading, color)) => {
            let mut head: Vec<View<Message>> = Vec::new();
            if let Some(color) = color {
                head.push(
                    swatch(rgba(*color))
                        .min_size(10.0, 10.0)
                        .max_width(10.0)
                        .max_height(10.0)
                        .radius(5.0)
                        .align(Align::Center, Align::Center),
                );
            }
            head.push(
                label(heading.clone())
                    .font(Font::HEADING)
                    .ellipsize()
                    .into(),
            );
            headed_menu(
                row(head).spacing(8.0).margin(Insets::xy(12.0, 6.0)),
                sections,
            )
        }
        None => meridian_toolkit::menu(sections),
    };
    menu_at(menu.at, true, shown, Message::MenuClosed)
}

fn dialog_view(dialog: &Dialog) -> View<Message> {
    let last = dialog.responses.len().saturating_sub(1);
    if let Some(text) = &dialog.field {
        return form_dialog_view(dialog, text, last);
    }
    alert_dialog_view(dialog, last)
}

fn form_dialog_view(dialog: &Dialog, text: &str, last: usize) -> View<Message> {
    let can_accept =
        (!dialog.require_field || !text.trim().is_empty()) && dialog.field_error.is_none();
    let mut content: Vec<View<Message>> = Vec::new();
    if !dialog.body.is_empty() {
        content.push(
            label(dialog.body.clone())
                .wrap()
                .opacity(meridian_toolkit::style::DIM)
                .into(),
        );
    }
    content.push(dialog_field_section(dialog, text, last, can_accept));
    if !dialog.swatches.is_empty() {
        content.push(dialog_swatches_section(&dialog.swatches, dialog.picked));
    }
    let form = form_dialog(
        dialog.heading.clone(),
        column(content).spacing(16.0).margin(Insets {
            top: 4.0,
            right: 24.0,
            bottom: 20.0,
            left: 24.0,
        }),
    )
    .cancel(dialog.responses[0].clone(), Message::Respond(0));
    let accept = dialog.responses[last].clone();
    let confirmed = can_accept.then_some(Message::Respond(last));
    match dialog.appearance {
        Appearance::Destructive => form.destructive_confirm(accept, confirmed),
        Appearance::Suggested => form.confirm(accept, confirmed),
    }
    .into()
}

fn dialog_field_section(
    dialog: &Dialog,
    text: &str,
    last: usize,
    can_accept: bool,
) -> View<Message> {
    let mut field = entry(text)
        .on_input(Message::DialogText)
        .key("dialog-field")
        .focus_on_show();
    if !dialog.placeholder.is_empty() {
        field = field.placeholder(dialog.placeholder.clone());
    }
    if can_accept {
        field = field.on_submit(Message::Respond(last));
    }
    let field_label = if dialog.field_label.is_empty() {
        gettext("Name")
    } else {
        dialog.field_label.clone()
    };
    let mut row_view = entry_row(field_label, field);
    if let Some(error) = &dialog.field_error {
        row_view = row_view.error(error.clone());
    }
    section("").rows([row_view]).into()
}

fn dialog_swatches_section(swatches: &[u32], picked_index: Option<usize>) -> View<Message> {
    let items = swatches.iter().enumerate().map(|(index, &color)| {
        let picked = picked_index == Some(index);
        let name = sessions::color_name(index);
        let tick = picked.then(|| {
            icon("object-select-symbolic", 16.0)
                .foreground([1.0, 1.0, 1.0, 1.0])
                .align(Align::Center, Align::Center)
        });
        overlay(tick)
            .min_size(32.0, 32.0)
            .max_width(32.0)
            .max_height(32.0)
            .radius(16.0)
            .background(rgba(color))
            .border(1.0, Paint::Foreground(0.15))
            .press_scale()
            .role(Role::RadioButton)
            .selected(picked)
            .toggled(picked)
            .accessible_name(name.clone())
            .tooltip(name)
            .focusable(true)
            .on_press(Message::Swatch(index))
    });
    section(gettext("Colour"))
        .content(
            row(items.collect::<Vec<_>>())
                .spacing(8.0)
                .align(Align::Center, Align::Center)
                .role(Role::RadioGroup),
        )
        .into()
}

fn alert_dialog_view(dialog: &Dialog, last: usize) -> View<Message> {
    let answers = dialog.responses.iter().enumerate().map(|(index, label)| {
        let look = match (index == last && index > 0, dialog.appearance) {
            (false, _) => Answer::Plain,
            (true, Appearance::Destructive) => Answer::Destructive,
            (true, Appearance::Suggested) => Answer::Suggested,
        };
        (label.clone(), look, Message::Respond(index))
    });
    alert(dialog.heading.clone())
        .body(dialog.body.clone())
        .answers(answers.collect::<Vec<_>>())
        .escape(Message::Respond(0))
        .into()
}

/// Whether `row` matches the Sessions dialog search `query` (case-insensitive across
/// session title, subtitle, and running program names).
pub(super) fn session_row_matches(row: &SessionRow, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    row.title.to_lowercase().contains(&needle)
        || row.subtitle.to_lowercase().contains(&needle)
        || (row.protected_tabs > 0 && gettext("Protected").to_lowercase().contains(&needle))
        || row
            .programs
            .as_deref()
            .is_some_and(|programs| programs.iter().any(|p| p.to_lowercase().contains(&needle)))
}

impl App {
    fn sessions_dialog(&self, sheet: &SessionsSheet) -> View<Message> {
        let search_visible = !sheet.selecting && !sheet.rows.is_empty() && sheet.search_open;
        let filtering = search_visible && !sheet.filter.trim().is_empty();
        let groups = sessions_groups(sheet, filtering);
        let mut body: Vec<View<Message>> = Vec::new();
        if sheet.selecting {
            body.push(sessions_selection_bar(sheet));
        } else if !sheet.rows.is_empty() {
            body.push(revealer(
                search_visible,
                if search_visible {
                    sessions_filter_bar(&sheet.filter)
                } else {
                    empty()
                },
            ));
        }
        let list = scroll(
            Axis::Down,
            column(groups).spacing(16.0).margin(Insets {
                top: 4.0,
                right: 24.0,
                bottom: 12.0,
                left: 24.0,
            }),
        )
        .max_content_size(400.0);
        body.push(list.into());
        body.push(sessions_footer(sheet));
        let mut content: View<Message> = column(body).into();
        if sheet.selecting {
            content = content.shortcut("Escape", Message::SessionSelectCancel);
        } else if search_visible {
            content = content.shortcut("Escape", Message::SessionSearchClose);
        }
        let selecting = sheet.selecting;
        let can_search = !sheet.selecting && !sheet.rows.is_empty();
        let mut sheet_dialog = dialog(gettext("Sessions"), Message::CloseSessions, content)
            .width(540.0)
            .dismiss_on_scrim()
            .shortcut("<Control>a", Message::SessionSelectAll)
            .shortcut("<Control>f", Message::SessionSearchOpen)
            .on_key(move |keystroke| {
                sessions_dialog_key(keystroke, selecting, search_visible, can_search)
            });
        for accelerator in self.shortcuts.accelerators(Action::Find) {
            sheet_dialog = sheet_dialog.shortcut(&accelerator, Message::SessionSearchOpen);
        }
        sheet_dialog.into()
    }
}

/// Translates keystrokes reaching the Sessions dialog sheet into Escape or type-to-search
/// messages while leaving Space, control/navigation keys, and modifier combos untouched.
pub(super) fn sessions_dialog_key(
    keystroke: &Keystroke,
    selecting: bool,
    search_visible: bool,
    can_search: bool,
) -> Option<Message> {
    if !keystroke.pressed {
        return None;
    }
    if keystroke.keysym == Keysym::Escape {
        if selecting {
            return Some(Message::SessionSelectCancel);
        }
        if search_visible {
            return Some(Message::SessionSearchClose);
        }
        return None;
    }
    let held = keystroke.modifiers;
    if !can_search || held.control || held.alt || held.logo {
        return None;
    }
    let typed = if keystroke.text.is_empty() {
        keystroke.keysym.key_char().map(String::from)
    } else {
        Some(keystroke.text.clone())
    };
    let text = typed
        .filter(|text| !text.is_empty() && text != " " && text.chars().all(|c| !c.is_control()))?;
    Some(Message::SessionSearchType(text))
}

fn sessions_filter_bar(filter: &str) -> View<Message> {
    search_entry(filter, gettext("Filter sessions"), Message::SessionFilter)
        .on_submit(Message::SessionFilterSubmit)
        .on_key(|keystroke| {
            (keystroke.pressed && keystroke.keysym == Keysym::Escape)
                .then_some(Message::SessionSearchClose)
        })
        .key("sessions-filter")
        .margin(Insets {
            top: 0.0,
            right: 24.0,
            bottom: 8.0,
            left: 24.0,
        })
        .into()
}

fn sessions_groups(sheet: &SessionsSheet, filtering: bool) -> Vec<View<Message>> {
    let mut here = Vec::new();
    let mut elsewhere = Vec::new();
    let mut detached = Vec::new();
    let mut detached_ids = Vec::new();
    let mut closable_detached_ids = Vec::new();
    let mut protected_detached = 0_u32;
    let mut idle_detached_ids = Vec::new();
    for row_data in &sheet.rows {
        if filtering && !session_row_matches(row_data, &sheet.filter) {
            continue;
        }
        let selection = sheet
            .selecting
            .then(|| sheet.selected.contains(&row_data.session));
        let built = session_dialog_row(row_data, selection, sheet.list_click);
        match row_data.placement {
            SessionPlacement::Here => here.push(built),
            SessionPlacement::Elsewhere => elsewhere.push(built),
            SessionPlacement::Detached => {
                detached.push(built);
                detached_ids.push(row_data.session);
                if row_data.protected_tabs > 0 {
                    protected_detached += 1;
                } else {
                    closable_detached_ids.push(row_data.session);
                    if !row_data.named && row_data.programs.as_deref() == Some(&[]) {
                        idle_detached_ids.push(row_data.session);
                    }
                }
            }
        }
    }
    let mut groups: Vec<View<Message>> = Vec::new();
    if !here.is_empty() {
        groups.push(section(gettext("In This Window")).rows(here).into());
    }
    if !elsewhere.is_empty() {
        groups.push(section(gettext("In Other Windows")).rows(elsewhere).into());
    }
    if !detached.is_empty() {
        let mut group = section(gettext("Detached")).rows(detached);
        if !sheet.selecting
            && !filtering
            && let Some(suffix) = detached_section_suffix(
                idle_detached_ids,
                detached_ids,
                closable_detached_ids,
                protected_detached,
            )
        {
            group = group.suffix(suffix);
        }
        groups.push(group.into());
    }
    if groups.is_empty() {
        groups.push(sessions_empty_state(filtering));
    }
    groups
}

fn sessions_empty_state(filtering: bool) -> View<Message> {
    let view = if filtering {
        empty_state("system-search-symbolic", gettext("No Matching Sessions"))
            .description(gettext(
                "Try a different session name, tab title, or running program.",
            ))
            .action(
                gettext("Clear Filter"),
                Message::SessionFilter(String::new()),
            )
    } else {
        empty_state("focus-windows-symbolic", gettext("No Active Sessions")).description(gettext(
            "Start a new session to run programs in the background.",
        ))
    };
    view.min_size(0.0, 180.0).into()
}

fn detached_section_suffix(
    idle_detached_ids: Vec<SessionId>,
    detached_ids: Vec<SessionId>,
    closable_detached_ids: Vec<SessionId>,
    protected_detached: u32,
) -> Option<View<Message>> {
    let mut actions: Vec<View<Message>> = Vec::new();
    if !idle_detached_ids.is_empty() {
        let count = u32::try_from(idle_detached_ids.len()).unwrap_or(u32::MAX);
        let text = ngettext_f(
            "Close {count} Idle",
            "Close {count} Idle",
            count,
            &[("count", &count.to_string())],
        );
        actions.push(
            button(text)
                .flat()
                .small()
                .on_press(Message::Chose(Box::new(Choice::CloseIdleDetached(
                    idle_detached_ids,
                ))))
                .into(),
        );
    }
    if detached_ids.len() > 1 {
        let open_ids = detached_ids;
        let close_ids = closable_detached_ids;
        actions.push(
            icon_button(
                "view-more-horizontal-symbolic",
                gettext("Detached Session Actions"),
            )
            .flat()
            .small()
            .popover_on_press_lazy(
                Side::Bottom,
                move || {
                    meridian_toolkit::menu(vec![
                        vec![MenuItem::new(
                            gettext("Open All Detached"),
                            Message::Chose(Box::new(Choice::OpenDetached(open_ids.clone()))),
                        )],
                        vec![
                            MenuItem::new(
                                gettext("Close All Detached"),
                                Message::Chose(Box::new(Choice::CloseDetached {
                                    sessions: close_ids.clone(),
                                    skipped_protected: protected_detached,
                                })),
                            )
                            .enabled(!close_ids.is_empty())
                            .destructive(),
                        ],
                    ])
                },
                None,
            )
            .popover_align(Align::End)
            .into(),
        );
    }
    (!actions.is_empty()).then(|| row(actions).spacing(4.0).into())
}

fn sessions_selection_bar(sheet: &SessionsSheet) -> View<Message> {
    let count = u32::try_from(sheet.selected.len()).unwrap_or(u32::MAX);
    let status = if count == 0 {
        gettext("Select Sessions")
    } else {
        ngettext_f(
            "{count} Selected",
            "{count} Selected",
            count,
            &[("count", &count.to_string())],
        )
    };
    let mut controls: Vec<View<Message>> = vec![
        label(status)
            .font(Font::HEADING)
            .align(Align::Start, Align::Center)
            .into(),
        empty().expand_width(),
    ];
    if sheet.selected.len() < sheet.rows.len() {
        controls.push(
            button(gettext("Select All"))
                .flat()
                .small()
                .on_press(Message::SessionSelectAll)
                .into(),
        );
    }
    if !sheet.selected.is_empty() {
        controls.push(
            button(gettext("Deselect All"))
                .flat()
                .small()
                .on_press(Message::SessionDeselectAll)
                .into(),
        );
    }
    controls.push(
        button(gettext("Done"))
            .flat()
            .small()
            .on_press(Message::SessionSelectCancel)
            .into(),
    );
    row(controls)
        .spacing(6.0)
        .margin(Insets {
            top: 0.0,
            right: 24.0,
            bottom: 8.0,
            left: 24.0,
        })
        .into()
}

fn sessions_footer(sheet: &SessionsSheet) -> View<Message> {
    let footer = if sheet.selecting {
        sessions_selection_footer(sheet)
    } else {
        sessions_default_footer(sheet)
    };
    row(footer)
        .spacing(8.0)
        .margin(Insets {
            top: 8.0,
            right: 24.0,
            bottom: 20.0,
            left: 24.0,
        })
        .into()
}

fn sessions_selection_footer(sheet: &SessionsSheet) -> Vec<View<Message>> {
    let mut closable_ids = Vec::new();
    let mut skipped_protected = 0_u32;
    for row in &sheet.rows {
        if !sheet.selected.contains(&row.session) {
            continue;
        }
        if row.protected_tabs > 0 {
            skipped_protected += 1;
        } else {
            closable_ids.push(row.session);
        }
    }
    let selected_here: Vec<SessionId> = sheet
        .rows
        .iter()
        .filter(|row| {
            row.placement == SessionPlacement::Here && sheet.selected.contains(&row.session)
        })
        .map(|row| row.session)
        .collect();
    let detach_button = if selected_here.is_empty() {
        button(gettext("Detach")).enabled(false)
    } else {
        button(gettext("Detach")).on_press(Message::Chose(Box::new(
            Choice::DetachSelectedSessions(selected_here),
        )))
    };
    let close_label = if closable_ids.is_empty() {
        gettext("Close Selected")
    } else {
        gettext_f(
            "Close Selected ({count})",
            &[("count", &closable_ids.len().to_string())],
        )
    };
    let close_button = if closable_ids.is_empty() {
        button(close_label).enabled(false)
    } else {
        button(close_label)
            .destructive()
            .on_press(Message::Chose(Box::new(Choice::CloseSelectedSessions {
                sessions: closable_ids,
                skipped_protected,
            })))
    };
    vec![
        detach_button.into(),
        empty().expand_width(),
        close_button.into(),
    ]
}

fn sessions_default_footer(sheet: &SessionsSheet) -> Vec<View<Message>> {
    let mut footer: Vec<View<Message>> = Vec::new();
    if !sheet.rows.is_empty() {
        footer.push(
            button(gettext("Select"))
                .on_press(Message::SessionSelectStart)
                .into(),
        );
    }
    footer.push(empty().expand_width());
    footer.push(
        button(gettext("New Session"))
            .suggested()
            .on_press(Message::Chose(Box::new(Choice::Act(Action::NewSession))))
            .into(),
    );
    footer
}

fn session_dialog_row(
    data: &SessionRow,
    selection: Option<bool>,
    list_click: SessionListClick,
) -> View<Message> {
    let session = data.session;
    let mut item = list_row(data.title.clone())
        .subtitle(data.subtitle.clone())
        .ellipsize();
    let is_selected = selection == Some(true);
    if let Some(selected) = selection {
        item = item.prefix(check(selected));
    }
    if let Some(color) = data.color {
        item = item.prefix(session_color_dot(color));
    }
    if data.protected_tabs > 0 {
        item = item.suffix(badge(gettext("Protected"), BadgeKind::Neutral));
    }
    if let Some(status_badge) = session_program_badge(data) {
        item = item.suffix(status_badge);
    }
    if data.current {
        item = item.suffix(badge(gettext("Active"), BadgeKind::Accent));
    }
    if selection.is_none() {
        item = item.suffix(session_row_actions(data, list_click));
    }
    let press = if selection.is_some() {
        Message::SessionToggle(session)
    } else {
        Message::Chose(Box::new(Choice::ListedSession(session)))
    };
    let mut row_view: View<Message> = item.on_press(press).into();
    if selection.is_none() {
        row_view =
            row_view.on_middle_press(Message::Chose(Box::new(Choice::SessionWindow(session))));
    }
    if is_selected {
        row_view = row_view.background(paint::ACCENT_SOFT);
    }
    row_view
}

fn session_color_dot(color: u32) -> View<Message> {
    swatch(rgba(color))
        .min_size(10.0, 10.0)
        .max_width(10.0)
        .max_height(10.0)
        .radius(5.0)
        .align(Align::Center, Align::Center)
}

fn session_program_badge(data: &SessionRow) -> Option<View<Message>> {
    let programs = data.programs.as_deref()?;
    if !programs.is_empty() {
        let text = if programs.len() == 1 {
            programs[0].clone()
        } else {
            let count = u32::try_from(programs.len()).unwrap_or(u32::MAX);
            ngettext_f(
                "{count} running",
                "{count} running",
                count,
                &[("count", &count.to_string())],
            )
        };
        Some(badge(text, BadgeKind::Warning))
    } else if !data.current && data.placement == SessionPlacement::Detached {
        Some(badge(gettext("Idle"), BadgeKind::Neutral))
    } else {
        None
    }
}

fn session_row_actions(data: &SessionRow, list_click: SessionListClick) -> View<Message> {
    let session = data.session;
    let mut buttons: Vec<View<Message>> = vec![
        icon_button(
            "document-edit-symbolic",
            gettext_f("Rename {session}", &[("session", &data.title)]),
        )
        .flat()
        .small()
        .on_press(Message::Chose(Box::new(Choice::RenameSession(session))))
        .into(),
    ];
    if data.placement == SessionPlacement::Here {
        buttons.push(
            icon_button(
                "media-eject-symbolic",
                gettext_f("Detach {session}", &[("session", &data.title)]),
            )
            .flat()
            .small()
            .on_press(Message::Chose(Box::new(Choice::DetachSession(session))))
            .into(),
        );
    }
    let close_tip = if data.protected_tabs > 0 {
        gettext("Protected tab prevents closing")
    } else {
        gettext_f("Close {session}", &[("session", &data.title)])
    };
    buttons.push(
        icon_button("window-close-symbolic", close_tip)
            .flat()
            .small()
            .enabled(data.protected_tabs == 0)
            .on_press(Message::Chose(Box::new(Choice::CloseSession(session))))
            .into(),
    );
    let menu_title = data.title.clone();
    let menu_color = data.color;
    let menu_placement = data.placement;
    let more_tip = gettext_f("More Actions for {session}", &[("session", &data.title)]);
    buttons.push(
        icon_button("view-more-horizontal-symbolic", more_tip)
            .flat()
            .small()
            .popover_on_press_lazy(
                Side::Bottom,
                move || {
                    session_row_overflow_menu(
                        session,
                        &menu_title,
                        menu_color,
                        menu_placement,
                        list_click,
                    )
                },
                None,
            )
            .popover_align(Align::End)
            .into(),
    );
    row(buttons).spacing(2.0).into()
}

fn menu_header(title: &str, color: Option<u32>) -> View<Message> {
    let mut head: Vec<View<Message>> = Vec::new();
    if let Some(color) = color {
        head.push(
            swatch(rgba(color))
                .min_size(10.0, 10.0)
                .max_width(10.0)
                .max_height(10.0)
                .radius(5.0)
                .align(Align::Center, Align::Center),
        );
    }
    head.push(
        label(title.to_owned())
            .font(Font::HEADING)
            .ellipsize()
            .into(),
    );
    row(head).spacing(8.0).margin(Insets::xy(12.0, 6.0)).into()
}

fn session_row_overflow_menu(
    session: SessionId,
    title: &str,
    color: Option<u32>,
    placement: SessionPlacement,
    list_click: SessionListClick,
) -> View<Message> {
    let mut open_actions = Vec::new();
    if placement != SessionPlacement::Here {
        let alt = match list_click {
            SessionListClick::Add => MenuItem::new(
                gettext("Replace Current Session"),
                Message::Chose(Box::new(Choice::ReplaceSession(session))),
            ),
            SessionListClick::Replace => MenuItem::new(
                gettext("Add to This Window"),
                Message::Chose(Box::new(Choice::ShowSession(session))),
            ),
        };
        open_actions.push(alt);
    }
    open_actions.push(MenuItem::new(
        gettext("Open in New Window"),
        Message::Chose(Box::new(Choice::SessionWindow(session))),
    ));
    let sections = vec![
        open_actions,
        vec![
            MenuItem::new(
                gettext("Select"),
                Message::Chose(Box::new(Choice::SelectSession(session))),
            ),
            MenuItem::new(
                gettext("Select All"),
                Message::Chose(Box::new(Choice::SelectAllSessions)),
            ),
        ],
    ];
    headed_menu(menu_header(title, color), sections)
}
