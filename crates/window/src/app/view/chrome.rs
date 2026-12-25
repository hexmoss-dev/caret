use meridian_toolkit::paint;
use meridian_toolkit::prelude::*;
use meridian_toolkit::style::control_radius;

use super::super::confirm::{Appearance, Dialog};
use super::super::menus::{Choice, Item, Menu};
use super::super::{App, sessions};
use super::sessions_sheet::session_color_dot;
use super::{Message, Search, TabLabel, rgba};
use crate::tr;

impl App {
    /// The tabs, or the sessions while the window shows several, on the toolbar.
    pub(super) fn tab_bar(&self) -> View<Message> {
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
    pub(super) fn narrow_tab_switcher(&self) -> View<Message> {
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
pub(super) fn find_bar(search: &Search) -> View<Message> {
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

pub(super) fn menu_view(menu: &Menu) -> View<Message> {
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

pub(super) fn dialog_view(dialog: &Dialog) -> View<Message> {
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
