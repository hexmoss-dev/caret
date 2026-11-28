//! What the window shows around its terminals, as the toolkit's views: the toolbar with
//! the tab's title or the tabs, the window menu, the find bar, the status pill, menus and
//! dialogs; and the terminals' frames, whose keys, pointer and fingers go straight to the
//! window without a view being made again.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gettextrs::gettext;
use meridian_toolkit::prelude::*;
use meridian_toolkit::style::{Choices, Scheme};

use super::App;
use super::confirm::{Appearance, Dialog};
use super::menus::{Choice, Item, Menu};
use crate::shortcuts::Action;

pub use super::sessions::ACCENT;

/// What `#rrggbbaa` is to the toolkit.
fn rgba(color: u32) -> meridian_toolkit::style::Color {
    let [red, green, blue, alpha] = color.to_be_bytes();
    let channel = |value: u8| f32::from(value) / 255.0;
    [channel(red), channel(green), channel(blue), channel(alpha)]
}

/// A tab as the toolbar shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLabel {
    pub title: String,
    /// Something happened in the tab while it was out of sight.
    pub attention: bool,
    /// A command has run in it for a while.
    pub busy: bool,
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
    pub title: String,
    /// The tabs as the toolbar shows them, and which one is shown.
    pub tabs: Vec<TabLabel>,
    pub selected: usize,
    /// The find bar, while it is open.
    pub search: Option<Search>,
    /// The address of the link under the pointer.
    pub link: Option<String>,
    /// A dialog over the window.
    pub dialog: Option<Dialog>,
    /// A menu over the window.
    pub menu: Option<Menu>,
    /// The list of shortcuts is open.
    pub shortcut_list: bool,
    /// The keys of a mode the window is in.
    pub hints: Option<String>,
}

/// How the compositor shows the window: its scale, whether it is active, maximized and
/// full screen, and its size.
pub type Shown = (f32, bool, bool, bool, Option<(f32, f32)>);

/// What the views tell the window.
#[derive(Clone)]
pub enum Message {
    /// What the views show changed.
    Changed,
    /// Where the terminals' frame is laid out on the window, in logical pixels.
    Placed(f32, f32, f32, f32),
    /// How the compositor shows the window: its scale, whether it is active,
    /// maximized and full screen, and its size.
    Window {
        scale: f32,
        active: bool,
        maximized: bool,
        fullscreen: bool,
        size: Option<(f32, f32)>,
    },
    Act(Action),
    Chose(Choice),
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
    CloseShortcutList,
    Focused(bool),
    DropOver,
    Dropped(DropData),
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
        let dark = self.app.borrow().chrome.dark;
        Choices {
            scheme: if dark { Scheme::Dark } else { Scheme::Light },
            ..session
        }
    }
}

impl App {
    pub(super) fn update(&mut self, message: Message) {
        self.change_sent = false;
        match message {
            Message::Changed | Message::DropOver => {}
            Message::Placed(x, y, width, height) => self.placed_at((x, y), (width, height)),
            Message::Window {
                scale,
                active,
                maximized,
                fullscreen,
                size,
            } => self.window_changed(scale, active, maximized, fullscreen, size),
            Message::Act(action) => {
                self.act(action);
                if matches!(action, Action::NewTab | Action::NewSession) {
                    self.ui.focus("terminal");
                }
            }
            Message::Chose(choice) => self.choose(choice),
            Message::MenuClosed => self.close_menu(),
            // Pressing a tab or the new-tab button gives it the keyboard; typing goes on
            // into the terminal.
            Message::ShowTab(index) => {
                if self.grouped() {
                    self.session_clicked(index);
                } else {
                    self.show(index);
                }
                self.ui.focus("terminal");
            }
            Message::CloseTab(index) => {
                if !self.grouped() {
                    self.close_tab(index);
                } else if self.config.middle_click_detach
                    && let Some(&session) = self.sessions.get(index)
                {
                    self.detach_session(session);
                }
                self.ui.focus("terminal");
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
            Message::TabOver(index) => self.tab_over = Some(index),
            Message::TabDetached(index) => self.tab_detached(index),
            Message::Respond(index) => self.press_response(index),
            Message::DialogText(text) => {
                if let Some(dialog) = &mut self.chrome.dialog {
                    dialog.field = Some(text);
                }
            }
            Message::Swatch(index) => self.pick_swatch(index),
            Message::SearchText(text) => self.search_typed(text),
            Message::Find { upwards } => self.find(upwards),
            Message::CloseSearch => self.close_search(),
            Message::CloseShortcutList => self.close_shortcut_list(),
            Message::Focused(focused) => {
                if focused != self.focused {
                    self.set_focus(focused);
                }
            }
            Message::Dropped(data) => self.dropped(data),
            Message::Close => self.close(),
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
        self.follow_window(cx);
        let terminal = self.terminal_view();
        let search = self.chrome.search.as_ref().map(find_bar);
        let content = column(vec![
            search_bar(search.is_some(), search.unwrap_or_else(empty)),
            terminal,
        ]);
        let background = self.grid.background;
        let opacity = self.config.opacity;
        let mut page = Page::new(content)
            .background([
                f32::from(background.r) / 255.0,
                f32::from(background.g) / 255.0,
                f32::from(background.b) / 255.0,
                opacity,
            ])
            .toolbar_hidden(!self.chrome.header_bar || self.chrome.fullscreen);
        if self.chrome.tabs.len() > 1 {
            page = page.middle(self.tab_bar());
            // The strip does not follow the tab shown; one past its edge is scrolled to.
            if self.tab_revealed.get() != Some(self.chrome.selected) {
                self.tab_revealed.set(Some(self.chrome.selected));
                self.ui.reveal(self.chrome.selected);
            }
        } else {
            self.tab_revealed.set(None);
            page = page.title(self.chrome.title.clone()).action(
                icon_button("tab-new-symbolic", gettext("New Tab"))
                    .on_press(Message::Act(Action::NewTab)),
            );
        }
        let mut body = Body::page(page)
            .default_shortcuts(false)
            .menu(menu_items(&self.main_sections()))
            .on_close(Message::Close);
        for (section, label, accelerator, action) in self.documented_shortcuts() {
            body = body.shortcut_in(section, label, &accelerator, Message::Act(action));
        }
        let mut over: Vec<View<Message>> = Vec::new();
        if let Some(menu) = &self.chrome.menu {
            over.push(menu_view(menu));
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
        body.over(over)
    }

    /// Tells the window of what changed in how the compositor shows it, once for each
    /// change: a view is made from it, and the window then changes.
    fn follow_window(&self, cx: &Context) {
        let state = cx.window_state();
        let seen = (
            cx.scale(),
            state.active,
            state.maximized,
            state.fullscreen,
            cx.size(),
        );
        if self.window_told.get() != Some(seen) {
            self.window_told.set(Some(seen));
            self.ui.send(Message::Window {
                scale: seen.0,
                active: seen.1,
                maximized: seen.2,
                fullscreen: seen.3,
                size: seen.4,
            });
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
        let frame = frame_sink_exact(&self.presenter.sink)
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
                DropPhase::Dropped(data) => Some(Message::Dropped(data)),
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
        Some(
            label(text)
                .font(Font::MONOSPACE)
                .color(rgba(crate::grid::packed(color) << 8 | 0xff))
                .min_height(height)
                .background(rgba(crate::grid::packed(background) << 8 | 0xff))
                .inert()
                .align(Align::Start, Align::Start)
                .margin(Insets {
                    left: x,
                    top: y,
                    ..Insets::default()
                })
                .key("preedit")
                .into(),
        )
    }

    /// The tabs, or the sessions while the window shows several, on the toolbar.
    fn tab_bar(&self) -> View<Message> {
        let grouped = self.grouped();
        let items = self.chrome.tabs.iter().map(|tab| {
            let mut item = TabItem::new(tab.title.clone());
            if let Some(session) = &tab.session {
                item = item.closable(false);
                if let Some(color) = session.color {
                    item = item.accent(rgba(color));
                }
                if let Some(badge) = count_badge(u32::try_from(session.tabs).unwrap_or(u32::MAX)) {
                    item = item.leading(badge);
                }
            } else if tab.busy {
                item = item.leading(spinner().min_size(12.0, 12.0));
            } else if tab.attention {
                item = item.leading(swatch(rgba(ACCENT)).min_size(8.0, 8.0).radius(4.0));
            }
            item
        });
        let bar = tab_bar_items(
            items,
            self.chrome.selected,
            Message::ShowTab,
            Message::CloseTab,
        )
        .menu(Message::TabMenu)
        .new_tab(Message::Act(if grouped {
            Action::NewSession
        } else {
            Action::NewTab
        }))
        .new_tab_menu(Message::NewTabMenu)
        .movable(Message::TabDragged, Message::TabOver)
        .detach(Message::TabDetached);
        // The toolbar gives its middle the room the middle measures, and the tabs scroll
        // in a view measured as wide as nothing: asking for the window's width has the
        // middle take all the toolbar's ends leave it.
        let width = self.size.map_or(0.0, |(width, _)| width as f32);
        // The tabs scroll in a view of the bar's own, which would take the wheel over them:
        // laid over them, a view taking only the wheel turns from tab to tab instead,
        // and presses go on to the tabs under it.
        let wheel = empty().expand().on_wheel(|_, dy| Message::TabWheel(dy));
        overlay(vec![bar.into(), wheel]).min_width(width).into()
    }
}

/// The find bar: its field, with buttons to find upwards and downwards.
fn find_bar(search: &Search) -> View<Message> {
    let mut field = search_entry(&search.text, gettext("Find"), Message::SearchText)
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
        });
    if !search.found {
        field = field.border(1.0, rgba(0xe01b_24ff));
    }
    row(vec![
        field.expand_width(),
        icon_button("go-up-symbolic", gettext("Find Previous"))
            .on_press(Message::Find { upwards: true })
            .into(),
        icon_button("go-down-symbolic", gettext("Find Next"))
            .on_press(Message::Find { upwards: false })
            .into(),
    ])
    .spacing(6.0)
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
    if let Some(sections) = &item.submenu {
        return MenuItem::submenu(item.label.clone(), menu_items(sections)).enabled(item.enabled);
    }
    let mut made = MenuItem::new(item.label.clone(), Message::Chose(choice.clone()))
        .enabled(item.enabled && !item.title);
    if item.checked {
        made = made.checked(true);
    }
    if let Some(dot) = item.dot {
        made = made.swatch(rgba(dot));
    }
    if let Some(picture) = &item.picture {
        made = made.leading(diagram(picture));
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
        let mut content: Vec<View<Message>> = Vec::new();
        if !dialog.body.is_empty() {
            content.push(label(dialog.body.clone()).wrap().into());
        }
        content.push(
            entry(text)
                .on_input(Message::DialogText)
                .on_submit(Message::Respond(last))
                .key("dialog-field")
                .focus_on_show()
                .into(),
        );
        if !dialog.swatches.is_empty() {
            let swatches = dialog.swatches.iter().enumerate().map(|(index, &color)| {
                let picked = dialog.picked == Some(index);
                swatch(rgba(color))
                    .min_size(24.0, 24.0)
                    .max_width(24.0)
                    .max_height(24.0)
                    .radius(12.0)
                    .border(if picked { 3.0 } else { 0.0 }, paint::ON_WINDOW)
                    .on_press(Message::Swatch(index))
            });
            content.push(row(swatches.collect::<Vec<_>>()).spacing(8.0).into());
        }
        let form = form_dialog(dialog.heading.clone(), column(content).spacing(12.0))
            .cancel(dialog.responses[0].clone(), Message::Respond(0));
        let accept = dialog.responses[last].clone();
        return match dialog.appearance {
            Appearance::Destructive => {
                form.destructive_confirm(accept, Some(Message::Respond(last)))
            }
            Appearance::Suggested => form.confirm(accept, Some(Message::Respond(last))),
        }
        .into();
    }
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
        .shortcut("Escape", Message::Respond(0))
        .into()
}
