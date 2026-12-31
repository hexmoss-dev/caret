//! What the window shows around its terminals, as the toolkit's views: the toolbar with
//! the tab's title or the tabs, the window menu, the find bar, the status pill, menus and
//! dialogs; and the terminals' frames, whose keys, pointer and fingers go straight to the
//! window without a view being made again.

mod chrome;
pub(super) mod sessions_sheet;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use caret_protocol::{SessionId, TerminalId};
use meridian_toolkit::prelude::*;
use meridian_toolkit::style::{Choices, Color, Scheme, Style};
use meridian_toolkit::{about_dialog, paint, shortcuts_dialog};

use super::confirm::Dialog;
use super::menus::{Choice, Menu};
use super::preferences::{PrefMsg, PreferencesState};
use super::{App, about_info};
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
            self.in_rebuild_update = true;
        }
        self.handle_message(message);
        if rebuilds {
            self.in_rebuild_update = false;
            if std::mem::take(&mut self.band_draw_deferred) {
                let now = self.now();
                self.top_band.anchor(now);
                self.draw();
            }
        }
    }

    fn handle_message(&mut self, message: Message) {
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
            .menu(chrome::menu_items(&self.toolbar_sections()))
            .menu_bar(super::menu_bar::build(self))
            .app_menu_preferences(super::menu_bar::app_menu_preferences(self))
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
        let search = self.chrome.search.as_ref().map(chrome::find_bar);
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
            .is_some_and(|(w, _)| w < chrome::narrow_tabs_width(cx.style().corner_scale))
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
            over.push(chrome::dialog_view(dialog));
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
            over.push(chrome::menu_view(menu));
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
}
