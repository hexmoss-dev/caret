use caret_protocol::SessionId;
use meridian_toolkit::paint;
use meridian_toolkit::prelude::*;

use super::super::App;
use super::super::menus::Choice;
use super::chrome::narrow_tabs_width;
use super::{Message, SessionPlacement, SessionRow, SessionsSheet, rgba};
use crate::config::SessionListClick;
use crate::shortcuts::Action;
use crate::tr;

/// Whether `row` matches the Sessions dialog search `query` (case-insensitive across
/// session title, subtitle, and running program names).
pub(in crate::app) fn session_row_matches(row: &SessionRow, query: &str) -> bool {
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
    pub(super) fn sessions_dialog(&self, sheet: &SessionsSheet, cx: &Context) -> View<Message> {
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
pub(in crate::app) fn sessions_dialog_key(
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

pub(super) fn session_color_dot(color: u32) -> View<Message> {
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
