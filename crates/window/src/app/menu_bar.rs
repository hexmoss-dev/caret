//! Global menu bar definition for Caret windows, published over
//! `meridian-app-menu-v1` and folded into the in-window menu when no panel
//! host is active.

use caret_protocol::{SessionId, TerminalId};
use meridian_toolkit::{MenuItem, TopMenu};

use super::App;
use super::keyboard::ZOOM_STEPS;
use super::menus::Choice;
use super::view::Message;
use crate::shortcuts::Action;
use crate::tr;

pub(super) fn app_menu_preferences(app: &App) -> MenuItem<Message> {
    action_item(app, tr!("preferences"), Action::Preferences)
}

pub(super) fn build(app: &App) -> Vec<TopMenu<Message>> {
    vec![
        file_menu(app),
        edit_menu(app),
        view_menu(app),
        panes_menu(app),
        window_menu(app),
    ]
}

fn action_item(app: &App, label: String, action: Action) -> MenuItem<Message> {
    let item = MenuItem::new(label, Message::Act(action));
    match app.shortcuts.accelerators(action).into_iter().next() {
        Some(accel) => item.shortcut(accel),
        None => item,
    }
}

fn choice_item(label: String, choice: Choice) -> MenuItem<Message> {
    MenuItem::new(label, Message::Chose(Box::new(choice)))
}

fn file_menu(app: &App) -> TopMenu<Message> {
    let current = app.tabs.get(app.selected);
    let has_tab = current.is_some();
    let tab_key = current.map_or(TerminalId(0), |tab| tab.key);
    let protected = current.is_some_and(|tab| tab.protected);

    let mut sections = vec![vec![
        action_item(app, tr!("new-window"), Action::NewWindow),
        action_item(app, tr!("new-tab"), Action::NewTab),
        action_item(app, tr!("new-session"), Action::NewSession),
    ]];
    if !app.config.profiles.is_empty() {
        sections.push(
            app.config
                .profiles
                .iter()
                .map(|profile| {
                    choice_item(
                        tr!("new-profile-window", profile = profile),
                        Choice::Profile(profile.clone()),
                    )
                })
                .collect(),
        );
    }
    sections.push(vec![
        choice_item(tr!("rename-tab"), Choice::RenameTab(tab_key)).enabled(has_tab),
        action_item(app, tr!("protect-tab"), Action::ProtectTab)
            .checked(protected)
            .enabled(has_tab),
    ]);
    sections.push(vec![
        action_item(app, tr!("close-tab"), Action::CloseTab)
            .enabled(has_tab && !protected)
            .destructive(),
        action_item(app, tr!("close-window"), Action::CloseWindow).destructive(),
    ]);
    TopMenu::new(tr!("file"), sections).mnemonic('f')
}

fn edit_menu(app: &App) -> TopMenu<Message> {
    let has_tab = app.tabs.get(app.selected).is_some();
    let has_selection = has_tab && app.grid.has_selection();
    TopMenu::new(
        tr!("edit"),
        [
            vec![
                action_item(app, tr!("copy"), Action::Copy).enabled(has_selection),
                action_item(app, tr!("paste"), Action::Paste).enabled(has_tab),
            ],
            vec![
                action_item(app, tr!("select-all"), Action::SelectAll).enabled(has_tab),
                action_item(app, tr!("deselect"), Action::Deselect).enabled(has_selection),
            ],
            vec![action_item(app, tr!("find"), Action::Find).enabled(has_tab)],
        ],
    )
    .mnemonic('e')
}

fn view_menu(app: &App) -> TopMenu<Message> {
    let has_tab = app.tabs.get(app.selected).is_some();
    TopMenu::new(
        tr!("view"),
        [
            vec![
                action_item(app, tr!("zoom-in"), Action::ZoomIn).enabled(app.zoom < ZOOM_STEPS),
                action_item(app, tr!("zoom-out"), Action::ZoomOut).enabled(app.zoom > -ZOOM_STEPS),
                action_item(app, tr!("original-size"), Action::ZoomReset).enabled(app.zoom != 0),
            ],
            vec![
                action_item(app, tr!("scroll-page-up"), Action::PageUp).enabled(has_tab),
                action_item(app, tr!("scroll-page-down"), Action::PageDown).enabled(has_tab),
                action_item(app, tr!("previous-prompt"), Action::PreviousPrompt).enabled(has_tab),
                action_item(app, tr!("next-prompt"), Action::NextPrompt).enabled(has_tab),
            ],
            vec![
                action_item(app, tr!("show-title-bar"), Action::TitleBar)
                    .checked(app.chrome.header_bar),
                action_item(app, tr!("full-screen"), Action::Fullscreen)
                    .checked(app.chrome.fullscreen),
            ],
        ],
    )
    .mnemonic('v')
}

fn panes_menu(app: &App) -> TopMenu<Message> {
    let current = app.tabs.get(app.selected);
    let has_tab = current.is_some();
    let protected = current.is_some_and(|tab| tab.protected);
    let is_split = app.tab_is_split();
    let mut sections = vec![
        vec![
            action_item(app, tr!("split-right"), Action::SplitRight).enabled(has_tab),
            action_item(app, tr!("split-down"), Action::SplitDown).enabled(has_tab),
            action_item(app, tr!("close-pane"), Action::ClosePane)
                .enabled(is_split && !protected)
                .destructive(),
        ],
        vec![
            action_item(app, tr!("focus-pane-left"), Action::FocusLeft).enabled(is_split),
            action_item(app, tr!("focus-pane-right"), Action::FocusRight).enabled(is_split),
            action_item(app, tr!("focus-pane-above"), Action::FocusUp).enabled(is_split),
            action_item(app, tr!("focus-pane-below"), Action::FocusDown).enabled(is_split),
            action_item(app, tr!("move-and-resize-panes"), Action::ControlMode)
                .checked(app.control)
                .enabled(has_tab),
        ],
    ];
    if let Some(presets) = presets_submenu(app, is_split) {
        sections.push(vec![presets]);
    }
    TopMenu::new(tr!("panes"), sections).mnemonic('p')
}

fn presets_submenu(app: &App, is_split: bool) -> Option<MenuItem<Message>> {
    if app.config.presets.is_empty() && !is_split {
        return None;
    }
    let presets: Vec<MenuItem<Message>> = app
        .config
        .presets
        .iter()
        .enumerate()
        .map(|(at, preset)| action_item(app, preset.name.clone(), Action::Preset(at)))
        .collect();
    let mut sections = Vec::new();
    if !presets.is_empty() {
        sections.push(presets);
    }
    if is_split {
        sections.push(vec![choice_item(
            tr!("save-layout-as-preset"),
            Choice::SavePreset,
        )]);
    }
    Some(MenuItem::submenu(tr!("presets"), sections))
}

fn window_menu(app: &App) -> TopMenu<Message> {
    let shown_session = app.shown_session();
    let session_tabs = shown_session.map_or(0, |session| app.group(session).1);
    let multi_session = app.sessions.len() > 1;
    let session = shown_session.unwrap_or(SessionId(0));
    TopMenu::new(
        tr!("window"),
        [
            vec![
                action_item(app, tr!("next-tab"), Action::NextTab).enabled(session_tabs > 1),
                action_item(app, tr!("previous-tab"), Action::PreviousTab)
                    .enabled(session_tabs > 1),
            ],
            vec![
                action_item(app, tr!("sessions"), Action::Sessions),
                action_item(app, tr!("session-tabs"), Action::SessionTabs)
                    .enabled(shown_session.is_some()),
                action_item(app, tr!("next-session"), Action::NextSession).enabled(multi_session),
                action_item(app, tr!("previous-session"), Action::PreviousSession)
                    .enabled(multi_session),
            ],
            vec![
                choice_item(tr!("rename-session"), Choice::RenameSession(session))
                    .enabled(shown_session.is_some()),
                choice_item(tr!("detach-session"), Choice::DetachSession(session))
                    .enabled(multi_session && shown_session.is_some()),
                choice_item(tr!("detach-window"), Choice::Detach),
            ],
        ],
    )
    .mnemonic('w')
}

#[cfg(test)]
mod tests;
