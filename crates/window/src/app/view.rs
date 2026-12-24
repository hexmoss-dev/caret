//! What the window shows around its terminals, as the toolkit's views: the toolbar with
//! the tab's title or the tabs, the window menu, the find bar, the status pill, menus and
//! dialogs; and the terminals' frames, whose keys, pointer and fingers go straight to the
//! window without a view being made again.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use caret_protocol::{SessionId, TerminalId};
use meridian_toolkit::prelude::*;
use meridian_toolkit::style::{Choices, Color, Scheme, Style, control_radius};
use meridian_toolkit::{about_dialog, paint, shortcuts_dialog};

use super::confirm::{Appearance, Dialog};
use super::menus::{Choice, Item, Menu};
use super::preferences::{PrefMsg, PreferencesState};
use super::{App, about_info, sessions};
use crate::config::SessionListClick;
use crate::shortcuts::Action;
use crate::tr;

/// What `#rrggbbaa` is to the toolkit.
fn rgba(color: u32) -> Color {
    let [red, green, blue, alpha] = color.to_be_bytes();
    let channel = |value: u8| f32::from(value) / 255.0;
    [channel(red), channel(green), channel(blue), channel(alpha)]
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
    /// A top-row pane has scrollback flowing behind the floating toolbar.
    pub scrolled_past_top: bool,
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
    /// The window's logical size, display scale, compositor state, or active output changed.
    Geometry(Box<WindowGeometry>),
    /// Display scale factor changed.
    #[cfg(test)]
    Scale(f32),
    /// Session accent (`0xRRGGBB`) or surface tint strength changed.
    Surface(u32, f32),
    /// Session dark/light scheme changed.
    Scheme(bool),
    /// Live floating toolbar height changed with density or corner scale.
    ToolbarHeight(f32),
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

    fn update_changed(&mut self, message: Message) -> bool {
        self.app.borrow_mut().update_changed(message)
    }

    fn body(&self, cx: &Context) -> Body<Message> {
        self.app.borrow().body(cx)
    }

    fn choices(&self, session: Choices) -> Choices {
        let app = self.app.borrow();
        app.follow_choices(session);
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
    fn route_tab_bar_message(&mut self, message: Message) -> Option<Message> {
        match message {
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
            other => return Some(other),
        }
        None
    }

    fn route_dialog_message(&mut self, message: Message) -> Option<Message> {
        match message {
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
            Message::Pref(msg) => self.apply_pref(*msg),
            Message::ClosePreferences => self.close_preferences(),
            other => return Some(other),
        }
        None
    }

    pub(super) fn update_changed(&mut self, message: Message) -> bool {
        let skip_if_unchanged = match &message {
            Message::DropOver
            | Message::Pasted(None)
            | Message::Placed(..)
            | Message::Geometry(_)
            | Message::ToolbarHeight(_)
            | Message::Focused(_) => true,
            #[cfg(test)]
            Message::Scale(_) => true,
            _ => false,
        };
        let preedit_moved = matches!(message, Message::Placed(..)) && self.preedit.is_some();
        let rebuilds = !skip_if_unchanged || preedit_moved;
        self.dispatch_message(message, rebuilds);
        rebuilds
    }

    pub(super) fn update(&mut self, message: Message) {
        self.dispatch_message(message, true);
    }

    fn dispatch_message(&mut self, message: Message, rebuilds: bool) {
        if rebuilds {
            self.change_sent = false;
        }
        let Some(message) = self.route_tab_bar_message(message) else {
            return;
        };
        let Some(message) = self.route_dialog_message(message) else {
            return;
        };
        match message {
            Message::Changed | Message::DropOver | Message::Pasted(None) => {}
            Message::Placed(x, y, width, height) => self.placed_at((x, y), (width, height)),
            Message::Geometry(geometry) => self.geometry_changed(&geometry),
            #[cfg(test)]
            Message::Scale(scale) => self.scale_changed(scale),
            Message::Surface(accent, tint) => self.surface_changed(accent, tint),
            Message::Scheme(dark) => self.scheme_changed(dark),
            Message::ToolbarHeight(height) => self.toolbar_height_changed(height),
            Message::Act(action) => self.act_and_focus(action),
            Message::Chose(choice) => self.choose(*choice),
            Message::MenuClosed => self.close_menu(),
            Message::OpenUri(uri) => self.ui.open(uri),
            Message::Focused(focused) => {
                if focused != self.focused {
                    self.set_focus(focused);
                }
            }
            Message::Dropped(data) => self.dropped(*data),
            Message::Pasted(Some(text)) => self.pasted(text.as_bytes()),
            Message::Close => self.close(),
            _ => debug_assert!(false, "unhandled window message"),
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
        let page = self.main_page(cx);
        let mut body = Body::page(page)
            .window_title(self.chrome.title.clone())
            .default_shortcuts(false)
            .shortcuts(self.shortcut_sections())
            .menu(menu_items(&self.main_sections()))
            .menu_footer(vec![MenuItem::new(tr!("quit"), Message::Close)])
            .on_window_change(|geometry| Message::Geometry(Box::new(geometry)))
            .on_close(Message::Close);
        for (accelerator, action) in self.window_shortcuts() {
            body = body.shortcut(&accelerator, Message::Act(action));
        }
        body.over(self.overlays(cx))
    }

    /// Explicit page background override, or `None` to let the page use `paint::WINDOW`.
    pub(super) fn page_background(&self, style: &Style) -> Option<Color> {
        let polarity_matches = (style.scheme == Scheme::Dark) == self.chrome.dark;
        if self.uses_toolkit_surface_for(self.chrome.dark)
            && polarity_matches
            && self.grid_follows_background(self.palette.background)
        {
            return (self.config.opacity < 1.0).then_some([
                style.dialog.background[0],
                style.dialog.background[1],
                style.dialog.background[2],
                self.config.opacity,
            ]);
        }
        let background = self.grid.background;
        Some([
            f32::from(background.r) / 255.0,
            f32::from(background.g) / 255.0,
            f32::from(background.b) / 255.0,
            self.config.opacity,
        ])
    }

    fn main_page(&self, cx: &Context) -> Page<Message> {
        let search = self.chrome.search.as_ref().map(find_bar);
        let find_overlay = search_bar(search.is_some(), search.unwrap_or_else(empty))
            .align(Align::Fill, Align::Start)
            .margin(Insets {
                top: self.top_inset() as f32,
                ..Insets::default()
            })
            .key("find-overlay");
        let content = overlay![self.terminal_view().expand(), find_overlay].expand();
        let new_tab_button = icon_button("list-add-symbolic", tr!("new-tab"))
            .focusable(false)
            .on_press(Message::Act(Action::NewTab))
            .on_secondary_press(Message::NewTabMenu);
        let mut page = Page::new(content)
            .under_toolbar()
            .scrolled_past_top(self.chrome.scrolled_past_top)
            .key("terminal")
            .toolbar_hidden(!self.chrome.header_bar || self.chrome.fullscreen)
            .leading(self.sessions_toolbar_button())
            .leading(new_tab_button);
        if let Some(background) = self.page_background(cx.style()) {
            page = page.background(background);
        }
        if self.chrome.tabs.len() <= 1 && self.chrome.current_protected {
            page = page.action(Self::protected_toolbar_button());
        }
        page = page.action(self.find_toolbar_button());
        if self.chrome.tabs.len() > 1 {
            page = page.middle(self.multi_tab_middle(cx));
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

    fn multi_tab_middle(&self, cx: &Context) -> View<Message> {
        let width = cx.size().map_or(0, |(width, _)| width.round() as u32);
        if cx
            .size()
            .is_some_and(|(w, _)| w < narrow_tabs_width(cx.style().corner_scale))
        {
            self.tab_revealed.set(None);
            return self.narrow_tab_switcher();
        }
        // Keep the active tab in sight when tabs overflow or the window narrows.
        let active = self
            .chrome
            .tabs
            .get(self.chrome.selected)
            .map(|tab| (tab.key, width));
        if self.tab_revealed.get() != active {
            self.tab_revealed.set(active);
            if let Some((key, _)) = active {
                self.ui.reveal(key);
            }
        }
        self.tab_bar()
    }

    fn sessions_toolbar_button(&self) -> View<Message> {
        let tooltip = if self.chrome.detached > 0 {
            tr!("sessions-detached-tooltip", count = self.chrome.detached)
        } else {
            tr!("sessions")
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
        icon_button("changes-prevent-symbolic", tr!("unprotect-tab"))
            .focusable(false)
            .active(true)
            .on_press(Message::Act(Action::ProtectTab))
    }

    fn find_toolbar_button(&self) -> Button<Message> {
        let search_open = self.chrome.search.is_some();
        icon_button("system-search-symbolic", tr!("find"))
            .focusable(false)
            .active(search_open)
            .on_press(if search_open {
                Message::CloseSearch
            } else {
                Message::Act(Action::Find)
            })
    }

    fn overlays(&self, cx: &Context) -> Vec<View<Message>> {
        let mut over: Vec<View<Message>> = Vec::new();
        if let Some(prefs) = &self.chrome.preferences {
            over.push(self.preferences_view(prefs));
        }
        if let Some(sessions) = &self.chrome.sessions {
            over.push(self.sessions_dialog(sessions, cx));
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

    /// Syncs session accent and surface tint from `Window::choices` once per change.
    fn follow_choices(&self, session: Choices) {
        let tint = session.surface_tint.clamp(0.0, 1.0);
        let key = (session.accent, tint.to_bits());
        if self.surface_told.get() != Some(key) {
            self.surface_told.set(Some(key));
            if key != (self.session_accent, self.surface_tint.to_bits()) {
                self.ui.send(Message::Surface(session.accent, tint));
            }
        }
    }

    /// Syncs session scheme and live toolbar height from `cx` once per change.
    fn follow_style(&self, cx: &Context) {
        #[cfg(test)]
        self.drawn_scheme.set(Some(cx.style().scheme));
        let toolbar_height = meridian_toolkit::toolbar_height(cx.style().corner_scale);
        let height_bits = toolbar_height.to_bits();
        if self.toolbar_height_told.get() != Some(height_bits) {
            self.toolbar_height_told.set(Some(height_bits));
            if height_bits != self.toolbar_height.to_bits() {
                self.ui.send(Message::ToolbarHeight(toolbar_height));
            }
        }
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
        let items = self.chrome.tabs.iter().map(tab_bar_item);
        tab_bar_items(
            items,
            self.chrome.selected,
            Message::ShowTab,
            Message::CloseTab,
        )
        .focusable(false)
        .on_wheel(|_, dy| Message::TabWheel(dy))
        .on_context_menu(Message::TabMenu)
        .on_move(Message::TabDragged, Message::TabOver)
        .dragged(self.chrome.dragged_tab)
        .on_detach(Message::TabDetached)
        .into()
    }

    /// Compact toolbar tab switcher shown when the window is too narrow for two tab pills.
    fn narrow_tab_switcher(&self) -> View<Message> {
        let selected = self.chrome.selected;
        let Some(active) = self.chrome.tabs.get(selected) else {
            return empty();
        };
        let tabs = self.chrome.tabs.clone();
        let grouped = self.grouped();
        let count = u32::try_from(tabs.len()).unwrap_or(u32::MAX);
        let other_attention = tabs
            .iter()
            .enumerate()
            .any(|(index, tab)| index != selected && tab.attention);
        let count_pill = badge(
            count.to_string(),
            if other_attention {
                BadgeKind::Accent
            } else {
                BadgeKind::Neutral
            },
        );
        let mut parts: Vec<View<Message>> = active
            .session
            .as_ref()
            .and_then(|s| s.color)
            .map(session_color_dot)
            .into_iter()
            .chain(tab_leading_icons(active))
            .collect();
        parts.extend([
            label(active.title.clone())
                .ellipsize()
                .align(Align::Start, Align::Center)
                .into(),
            count_pill.align(Align::Center, Align::Center),
            icon("pan-down-symbolic", 12.0)
                .opacity(meridian_toolkit::style::DIM)
                .align(Align::Center, Align::Center)
                .into(),
        ]);
        let metrics = meridian_toolkit::density_metrics();
        let face = overlay([row(parts)
            .spacing(6.0)
            .align(Align::Center, Align::Center)
            .margin(Insets::xy(10.0, 0.0))])
        .min_height(metrics.small_button)
        .radius_within(metrics.capsule_radius, 3.0)
        .hover_background(Paint::Foreground(0.06))
        .pressed_background(Paint::Foreground(0.12))
        .color_transition(Spring::QUICK)
        .focusable(false)
        .role(Role::Button)
        .accessible_name(format!("{} ({count})", active.title))
        .tooltip(active.tooltip.clone())
        .popover_on_press_lazy(
            Side::Bottom,
            move || narrow_tab_menu(&tabs, selected, grouped),
            None,
        )
        .on_wheel(|_, dy| Message::TabWheel(dy))
        .on_middle_press(Message::CloseTab(selected))
        .on_secondary_press(move |x, y| Message::TabMenu(selected, x, y));
        pill(face, Insets::all(3.0)).key("narrow-tab-switcher")
    }
}

/// Logical window width below which two minimum-width tab pills cannot fit beside
/// Caret's toolbar controls at the active density and corner scale.
pub(super) fn narrow_tabs_width(corner_scale: f32) -> f32 {
    const TWO_TABS: f32 = 2.0 * 120.0 + 6.0;
    const WINDOW_CONTROLS: f32 = 60.0 + 13.0;
    const GAPS: f32 = 8.0 * 4.0;
    let metrics = meridian_toolkit::density_metrics();
    let edge_insets = meridian_toolkit::toolbar_height(corner_scale) - metrics.capsule_height;
    let leading = 2.0 * metrics.small_button + 9.0;
    let trailing = 2.0 * metrics.capsule_height + WINDOW_CONTROLS;
    leading + trailing + edge_insets + GAPS + TWO_TABS
}

fn narrow_tab_menu(tabs: &[TabLabel], selected: usize, grouped: bool) -> View<Message> {
    let items: Vec<MenuItem<Message>> = tabs
        .iter()
        .enumerate()
        .map(|(index, tab)| {
            let mut entry = MenuItem::new(tab.title.clone(), Message::ShowTab(index))
                .checked(index == selected);
            if let Some(color) = tab.session.as_ref().and_then(|s| s.color) {
                entry = entry.swatch(rgba(color));
            } else if tab.attention {
                entry = entry.swatch(rgba(sessions::ACCENT));
            }
            if tab.protected {
                entry = entry.leading(icon("changes-prevent-symbolic", 14.0));
            }
            entry
        })
        .collect();
    let mut sections = vec![items];
    if !grouped {
        let protected = tabs.get(selected).is_some_and(|tab| tab.protected);
        sections.push(vec![
            MenuItem::new(tr!("close-tab"), Message::CloseTab(selected))
                .enabled(!protected)
                .destructive(),
        ]);
    }
    meridian_toolkit::menu(sections)
}

fn tab_leading_icons(tab: &TabLabel) -> Vec<View<Message>> {
    let mut leading: Vec<View<Message>> = Vec::new();
    if tab.protected {
        leading.push(icon("changes-prevent-symbolic", 12.0).into());
    }
    if let Some(session) = &tab.session {
        leading.extend(session_tab_leading(session.tabs, tab.attention));
    } else if tab.busy {
        leading.push(spinner().min_size(12.0, 12.0));
    } else if tab.attention {
        leading.push(attention_dot());
    }
    leading
}

fn attention_dot() -> View<Message> {
    empty()
        .background(paint::ACCENT)
        .min_size(8.0, 8.0)
        .max_width(8.0)
        .max_height(8.0)
        .radius(4.0)
}

fn tab_bar_item(tab: &TabLabel) -> TabItem<Message> {
    let mut item = TabItem::new(tab.title.clone())
        .tooltip(tab.tooltip.clone())
        .key(tab.key);
    let mut leading = tab_leading_icons(tab);
    if let Some(session) = &tab.session {
        item = item.closable(false);
        if let Some(color) = session.color {
            item = item.accent(rgba(color));
        }
    } else if tab.protected {
        item = item.closable(false);
    }
    match leading.len() {
        0 => item,
        1 => match leading.pop() {
            Some(only) => item.leading(only),
            None => item,
        },
        _ => item.leading(
            row(leading)
                .spacing(4.0)
                .align(Align::Center, Align::Center),
        ),
    }
}

fn session_tab_leading(tabs: usize, attention: bool) -> Option<View<Message>> {
    if tabs > 1 {
        let count = u32::try_from(tabs).unwrap_or(u32::MAX);
        if attention {
            Some(badge(count.to_string(), BadgeKind::Accent))
        } else {
            count_badge(count)
        }
    } else {
        attention.then(attention_dot)
    }
}

/// The find bar: a search pill with inline previous, next, and close controls.
fn find_bar(search: &Search) -> View<Message> {
    let has_text = !search.text.is_empty();
    let not_found = has_text && !search.found;
    let prev = icon_button("go-up-symbolic", tr!("find-previous"))
        .flat()
        .small()
        .enabled(has_text)
        .on_press(Message::Find { upwards: true });
    let next = icon_button("go-down-symbolic", tr!("find-next"))
        .flat()
        .small()
        .enabled(has_text)
        .on_press(Message::Find { upwards: false });
    let close = icon_button("window-close-symbolic", tr!("close-find"))
        .flat()
        .small()
        .on_press(Message::CloseSearch);
    let mut field = search_entry(&search.text, tr!("find"), Message::SearchText).autofocus();
    if not_found {
        field = field
            .suffix(badge(tr!("find-no-matches"), BadgeKind::Error))
            .accessible_description(tr!("find-no-matches"));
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
    let mut sections = menu_items(&menu.sections);
    if let Some(heading) = &menu.heading {
        sections.insert(0, vec![MenuItem::heading(heading.clone())]);
    }
    menu_at(
        menu.at,
        true,
        meridian_toolkit::menu(sections),
        Message::MenuClosed,
    )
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
        tr!("name")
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
            .radius(control_radius(32.0))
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
    section(tr!("color"))
        .content(
            wrap_box(items.collect::<Vec<_>>())
                .spacing(6.0)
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
        || (row.protected_tabs > 0 && tr!("protected").to_lowercase().contains(&needle))
        || row
            .programs
            .as_deref()
            .is_some_and(|programs| programs.iter().any(|p| p.to_lowercase().contains(&needle)))
}

impl App {
    fn sessions_dialog(&self, sheet: &SessionsSheet, cx: &Context) -> View<Message> {
        let narrow = cx
            .size()
            .is_some_and(|(w, _)| w < narrow_tabs_width(cx.style().corner_scale));
        let side_margin = if narrow { 16.0 } else { 24.0 };
        let search_visible = !sheet.selecting && !sheet.rows.is_empty() && sheet.search_open;
        let filtering = search_visible && !sheet.filter.trim().is_empty();
        let groups = sessions_groups(sheet, filtering, narrow);
        let mut body: Vec<View<Message>> = Vec::new();
        if sheet.selecting {
            body.push(sessions_selection_bar(sheet, side_margin));
        } else if !sheet.rows.is_empty() {
            body.push(revealer(
                search_visible,
                if search_visible {
                    sessions_filter_bar(&sheet.filter, side_margin)
                } else {
                    empty()
                },
            ));
        }
        let list = scroll(
            Axis::Down,
            column(groups).spacing(16.0).margin(Insets {
                top: 4.0,
                right: side_margin,
                bottom: 12.0,
                left: side_margin,
            }),
        )
        .max_content_size(400.0);
        body.push(list.into());
        body.push(sessions_footer(sheet, side_margin));
        let mut content: View<Message> = column(body).into();
        if sheet.selecting {
            content = content.shortcut("Escape", Message::SessionSelectCancel);
        } else if search_visible {
            content = content.shortcut("Escape", Message::SessionSearchClose);
        }
        let selecting = sheet.selecting;
        let can_search = !sheet.selecting && !sheet.rows.is_empty();
        let mut sheet_dialog = dialog(tr!("sessions"), Message::CloseSessions, content)
            .width(580.0)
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

fn sessions_filter_bar(filter: &str, side_margin: f32) -> View<Message> {
    search_entry(filter, tr!("filter-sessions"), Message::SessionFilter)
        .on_submit(Message::SessionFilterSubmit)
        .on_key(|keystroke| {
            (keystroke.pressed && keystroke.keysym == Keysym::Escape)
                .then_some(Message::SessionSearchClose)
        })
        .key("sessions-filter")
        .margin(Insets {
            top: 0.0,
            right: side_margin,
            bottom: 8.0,
            left: side_margin,
        })
        .into()
}

#[derive(Default)]
struct SessionGroups {
    here: Vec<View<Message>>,
    elsewhere: Vec<View<Message>>,
    detached: Vec<View<Message>>,
    detached_ids: Vec<SessionId>,
    closable_detached_ids: Vec<SessionId>,
    protected_detached: u32,
    idle_detached_ids: Vec<SessionId>,
}

fn partition_sessions(sheet: &SessionsSheet, filtering: bool, narrow: bool) -> SessionGroups {
    let mut grouped = SessionGroups::default();
    for entry in &sheet.rows {
        if filtering && !session_row_matches(entry, &sheet.filter) {
            continue;
        }
        let selection = sheet
            .selecting
            .then(|| sheet.selected.contains(&entry.session));
        let built = session_dialog_row(entry, selection, sheet.list_click, narrow);
        match entry.placement {
            SessionPlacement::Here => grouped.here.push(built),
            SessionPlacement::Elsewhere => grouped.elsewhere.push(built),
            SessionPlacement::Detached => record_detached_session(&mut grouped, entry, built),
        }
    }
    grouped
}

fn record_detached_session(grouped: &mut SessionGroups, entry: &SessionRow, built: View<Message>) {
    grouped.detached.push(built);
    grouped.detached_ids.push(entry.session);
    if entry.protected_tabs > 0 {
        grouped.protected_detached += 1;
        return;
    }
    grouped.closable_detached_ids.push(entry.session);
    if !entry.named && entry.programs.as_deref() == Some(&[]) {
        grouped.idle_detached_ids.push(entry.session);
    }
}

fn sessions_groups(sheet: &SessionsSheet, filtering: bool, narrow: bool) -> Vec<View<Message>> {
    let grouped = partition_sessions(sheet, filtering, narrow);
    let mut groups: Vec<View<Message>> = Vec::new();
    if !grouped.here.is_empty() {
        groups.push(
            section(tr!("sessions-in-this-window"))
                .rows(grouped.here)
                .into(),
        );
    }
    if !grouped.elsewhere.is_empty() {
        groups.push(
            section(tr!("sessions-in-other-windows"))
                .rows(grouped.elsewhere)
                .into(),
        );
    }
    if !grouped.detached.is_empty() {
        let mut group = section(tr!("sessions-detached")).rows(grouped.detached);
        if !sheet.selecting
            && !filtering
            && let Some(suffix) = detached_section_suffix(
                grouped.idle_detached_ids,
                grouped.detached_ids,
                grouped.closable_detached_ids,
                grouped.protected_detached,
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
        empty_state("system-search-symbolic", tr!("no-matching-sessions"))
            .description(tr!("no-matching-sessions-description"))
            .action(tr!("clear-filter"), Message::SessionFilter(String::new()))
    } else {
        empty_state("focus-windows-symbolic", tr!("no-active-sessions"))
            .description(tr!("no-active-sessions-description"))
    };
    view.min_size(0.0, 180.0).into()
}

fn small_flat_button(text: String, on_press: Message) -> View<Message> {
    button(text).flat().small().on_press(on_press).into()
}

fn detached_overflow_menu(
    open_ids: Vec<SessionId>,
    close_ids: Vec<SessionId>,
    protected_detached: u32,
) -> View<Message> {
    icon_button(
        "view-more-horizontal-symbolic",
        tr!("detached-session-actions"),
    )
    .flat()
    .small()
    .popover_on_press_lazy(
        Side::Bottom,
        move || {
            meridian_toolkit::menu(vec![
                vec![MenuItem::new(
                    tr!("open-all-detached"),
                    Message::Chose(Box::new(Choice::OpenDetached(open_ids.clone()))),
                )],
                vec![
                    MenuItem::new(
                        tr!("close-all-detached"),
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
    .into()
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
        let text = tr!("close-idle-sessions-button", count = count);
        actions.push(small_flat_button(
            text,
            Message::Chose(Box::new(Choice::CloseIdleDetached(idle_detached_ids))),
        ));
    }
    if detached_ids.len() > 1 {
        actions.push(detached_overflow_menu(
            detached_ids,
            closable_detached_ids,
            protected_detached,
        ));
    }
    (!actions.is_empty()).then(|| row(actions).spacing(4.0).into())
}

fn sessions_selection_bar(sheet: &SessionsSheet, side_margin: f32) -> View<Message> {
    let count = u32::try_from(sheet.selected.len()).unwrap_or(u32::MAX);
    let status = if count == 0 {
        tr!("select-sessions")
    } else {
        tr!("sessions-selected-count", count = count)
    };
    let mut controls: Vec<View<Message>> = vec![
        label(status)
            .font(Font::HEADING)
            .align(Align::Start, Align::Center)
            .into(),
        empty().expand_width(),
    ];
    if sheet.selected.len() < sheet.rows.len() {
        controls.push(small_flat_button(
            tr!("select-all"),
            Message::SessionSelectAll,
        ));
    }
    if !sheet.selected.is_empty() {
        controls.push(small_flat_button(
            tr!("deselect-all"),
            Message::SessionDeselectAll,
        ));
    }
    controls.push(small_flat_button(tr!("done"), Message::SessionSelectCancel));
    row(controls)
        .spacing(6.0)
        .margin(Insets {
            top: 0.0,
            right: side_margin,
            bottom: 8.0,
            left: side_margin,
        })
        .into()
}

fn sessions_footer(sheet: &SessionsSheet, side_margin: f32) -> View<Message> {
    let footer = if sheet.selecting {
        sessions_selection_footer(sheet)
    } else {
        sessions_default_footer(sheet)
    };
    row(footer)
        .spacing(8.0)
        .margin(Insets {
            top: 8.0,
            right: side_margin,
            bottom: 20.0,
            left: side_margin,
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
        button(tr!("detach")).enabled(false)
    } else {
        button(tr!("detach")).on_press(Message::Chose(Box::new(Choice::DetachSelectedSessions(
            selected_here,
        ))))
    };
    let close_label = if closable_ids.is_empty() {
        tr!("close-selected")
    } else {
        tr!("close-selected-count", count = closable_ids.len())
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
            button(tr!("select"))
                .on_press(Message::SessionSelectStart)
                .into(),
        );
    }
    footer.push(empty().expand_width());
    footer.push(
        button(tr!("new-session"))
            .suggested()
            .on_press(Message::Chose(Box::new(Choice::Act(Action::NewSession))))
            .into(),
    );
    footer
}

fn session_dialog_row(
    entry: &SessionRow,
    selection: Option<bool>,
    list_click: SessionListClick,
    narrow: bool,
) -> View<Message> {
    let session = entry.session;
    let mut item = list_row(entry.title.clone())
        .subtitle(entry.subtitle.clone())
        .ellipsize();
    let is_selected = selection == Some(true);
    if let Some(selected) = selection {
        item = item.prefix(check(selected));
    }
    if let Some(color) = entry.color {
        item = item.prefix(session_color_dot(color));
    }
    item = append_session_badges(item, entry, narrow);
    if selection.is_none() {
        item = item.suffix(session_row_actions(entry, list_click, narrow));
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

fn append_session_badges(
    mut item: ListRow<Message>,
    entry: &SessionRow,
    narrow: bool,
) -> ListRow<Message> {
    if entry.protected_tabs > 0 {
        item = item.suffix(
            icon("changes-prevent-symbolic", 14.0)
                .opacity(meridian_toolkit::style::DIM)
                .tooltip(tr!("protected"))
                .accessible_name(tr!("protected")),
        );
    }
    if narrow {
        if entry.current {
            item = item.suffix(badge(tr!("session-active"), BadgeKind::Accent));
        } else if let Some(status_badge) = session_program_badge(entry) {
            item = item.suffix(status_badge);
        }
        return item;
    }
    if let Some(status_badge) = session_program_badge(entry) {
        item = item.suffix(status_badge);
    }
    if entry.current {
        item = item.suffix(badge(tr!("session-active"), BadgeKind::Accent));
    }
    item
}

fn session_color_dot(color: u32) -> View<Message> {
    swatch(rgba(color))
        .min_size(10.0, 10.0)
        .max_width(10.0)
        .max_height(10.0)
        .radius(5.0)
        .align(Align::Center, Align::Center)
}

fn session_program_badge(entry: &SessionRow) -> Option<View<Message>> {
    let programs = entry.programs.as_deref()?;
    if !programs.is_empty() {
        let text = if programs.len() == 1 {
            programs[0].clone()
        } else {
            let count = u32::try_from(programs.len()).unwrap_or(u32::MAX);
            tr!("running-programs-badge", count = count)
        };
        Some(badge(text, BadgeKind::Warning))
    } else if !entry.current && entry.placement == SessionPlacement::Detached {
        Some(badge(tr!("session-idle"), BadgeKind::Neutral))
    } else {
        None
    }
}

fn session_action_icon(
    name: &str,
    tooltip: String,
    choice: Choice,
    enabled: bool,
) -> View<Message> {
    icon_button(name, tooltip)
        .flat()
        .small()
        .enabled(enabled)
        .on_press(Message::Chose(Box::new(choice)))
        .into()
}

fn session_row_actions(
    entry: &SessionRow,
    list_click: SessionListClick,
    narrow: bool,
) -> View<Message> {
    if narrow {
        return session_row_more_button(entry, list_click, true);
    }
    let session = entry.session;
    let mut buttons = vec![session_action_icon(
        "document-edit-symbolic",
        tr!("rename-session-tooltip", session = &entry.title),
        Choice::RenameSession(session),
        true,
    )];
    if entry.placement == SessionPlacement::Here {
        buttons.push(session_action_icon(
            "media-eject-symbolic",
            tr!("detach-session-tooltip", session = &entry.title),
            Choice::DetachSession(session),
            true,
        ));
    }
    let close_tip = if entry.protected_tabs > 0 {
        tr!("protected-tab-prevents-closing")
    } else {
        tr!("close-session-tooltip", session = &entry.title)
    };
    buttons.push(session_action_icon(
        "window-close-symbolic",
        close_tip,
        Choice::CloseSession(session),
        entry.protected_tabs == 0,
    ));
    buttons.push(session_row_more_button(entry, list_click, false));
    row(buttons).spacing(2.0).into()
}

fn session_row_more_button(
    entry: &SessionRow,
    list_click: SessionListClick,
    include_row_actions: bool,
) -> View<Message> {
    let session = entry.session;
    let menu_title = entry.title.clone();
    let menu_placement = entry.placement;
    let protected = entry.protected_tabs > 0;
    let more_tip = tr!("more-actions-for-session", session = &entry.title);
    icon_button("view-more-horizontal-symbolic", more_tip)
        .flat()
        .small()
        .popover_on_press_lazy(
            Side::Bottom,
            move || {
                session_row_overflow_menu(
                    session,
                    &menu_title,
                    menu_placement,
                    list_click,
                    include_row_actions,
                    protected,
                )
            },
            None,
        )
        .popover_align(Align::End)
        .into()
}

fn session_row_overflow_menu(
    session: SessionId,
    title: &str,
    placement: SessionPlacement,
    list_click: SessionListClick,
    include_row_actions: bool,
    protected: bool,
) -> View<Message> {
    let mut open_actions = Vec::new();
    if placement != SessionPlacement::Here {
        let alt = match list_click {
            SessionListClick::Add => MenuItem::new(
                tr!("session-list-click-replace"),
                Message::Chose(Box::new(Choice::ReplaceSession(session))),
            ),
            SessionListClick::Replace => MenuItem::new(
                tr!("session-list-click-add"),
                Message::Chose(Box::new(Choice::ShowSession(session))),
            ),
        };
        open_actions.push(alt);
    }
    open_actions.push(MenuItem::new(
        tr!("open-in-new-window"),
        Message::Chose(Box::new(Choice::SessionWindow(session))),
    ));
    let mut sections = vec![vec![MenuItem::heading(title)], open_actions];
    if include_row_actions {
        let mut manage = vec![MenuItem::new(
            tr!("rename"),
            Message::Chose(Box::new(Choice::RenameSession(session))),
        )];
        if placement == SessionPlacement::Here {
            manage.push(MenuItem::new(
                tr!("detach"),
                Message::Chose(Box::new(Choice::DetachSession(session))),
            ));
        }
        sections.push(manage);
    }
    sections.push(vec![
        MenuItem::new(
            tr!("select"),
            Message::Chose(Box::new(Choice::SelectSession(session))),
        ),
        MenuItem::new(
            tr!("select-all"),
            Message::Chose(Box::new(Choice::SelectAllSessions)),
        ),
    ]);
    if include_row_actions {
        sections.push(vec![
            MenuItem::new(
                tr!("close"),
                Message::Chose(Box::new(Choice::CloseSession(session))),
            )
            .enabled(!protected)
            .destructive(),
        ]);
    }
    meridian_toolkit::menu(sections)
}
