//! The list of shortcuts: what each action is and the keys that do it, as bound.

use gettextrs::gettext;
use meridian_toolkit::ShortcutSection;

use super::App;
use crate::config::Config;
use crate::shortcuts::{Action, Shortcuts};

/// An action as the list has it: its section's title, its name and its keys.
type Listed = (String, Vec<(String, Vec<String>)>);

impl App {
    pub(super) fn open_shortcut_list(&mut self) {
        self.close_menu();
        self.chrome.shortcut_list = true;
        self.changed();
    }

    pub(super) fn close_shortcut_list(&mut self) {
        if std::mem::take(&mut self.chrome.shortcut_list) {
            self.changed();
            self.focus_terminal_if_clear();
        }
    }

    /// Each section of the list, with the actions in it that have keys.
    pub(super) fn shortcut_sections(&self) -> Vec<ShortcutSection> {
        sections_for(&self.config, &self.shortcuts)
    }

    /// Window-level shortcuts bound on the root so they still work outside the terminal
    /// (such as when the find bar has focus) without intercepting text-field keys.
    pub(super) fn window_shortcuts(&self) -> Vec<(String, Action)> {
        let mut actions = vec![
            Action::NewWindow,
            Action::CloseWindow,
            Action::NewTab,
            Action::NewSession,
            Action::CloseTab,
            Action::ProtectTab,
            Action::NextTab,
            Action::PreviousTab,
            Action::Fullscreen,
            Action::TitleBar,
            Action::Find,
            Action::Sessions,
            Action::SessionTabs,
            Action::NextSession,
            Action::PreviousSession,
            Action::Preferences,
            Action::ShortcutList,
        ];
        actions.extend((1..=9).map(Action::ShowTab));
        actions.extend((1..=9).map(Action::ShowSession));
        let mut bound = Vec::new();
        for action in actions {
            for accelerator in self.shortcuts.accelerators(action) {
                bound.push((accelerator, action));
            }
        }
        bound
    }
}

/// Each section of Caret's shortcut list for `config` and `shortcuts`, formatting
/// contiguous 1..9 bindings as `<Alt>1..9` ranges.
pub(super) fn sections_for(config: &Config, shortcuts: &Shortcuts) -> Vec<ShortcutSection> {
    listed(config, shortcuts)
        .into_iter()
        .map(|(title, shortcuts)| ShortcutSection { title, shortcuts })
        .collect()
}

fn listed(config: &Config, shortcuts: &Shortcuts) -> Vec<Listed> {
    listed_actions(config)
        .into_iter()
        .map(|(title, actions)| {
            let entries = actions
                .into_iter()
                .filter_map(|(label, action)| {
                    let keys = match action {
                        Action::ShowTab(1) => range_accelerators(shortcuts, Action::ShowTab),
                        Action::ShowSession(1) => {
                            range_accelerators(shortcuts, Action::ShowSession)
                        }
                        _ => shortcuts.accelerators(action),
                    };
                    (!keys.is_empty()).then_some((label, keys))
                })
                .collect::<Vec<_>>();
            (title, entries)
        })
        .filter(|(_, entries)| !entries.is_empty())
        .collect()
}

/// Formats a numbered 1..=9 action as a toolkit range (`<Alt>1..9`) when its first and
/// last bindings share the same modifiers, else lists the first and last apart.
fn range_accelerators(shortcuts: &Shortcuts, numbered: fn(u8) -> Action) -> Vec<String> {
    let Some(first) = shortcuts.accelerators(numbered(1)).into_iter().next() else {
        return Vec::new();
    };
    let Some(last) = shortcuts.accelerators(numbered(9)).into_iter().next() else {
        return vec![first];
    };
    let (first_mods, _) = split_accelerator(&first);
    let (last_mods, last_key) = split_accelerator(&last);
    if first_mods == last_mods && !last_key.is_empty() {
        vec![format!("{first}..{last_key}")]
    } else {
        vec![first, last]
    }
}

fn split_accelerator(accel: &str) -> (&str, &str) {
    match accel.rfind('>') {
        Some(at) => (&accel[..=at], &accel[at + 1..]),
        None => ("", accel),
    }
}

/// The actions the list shows, by section.
fn listed_actions(config: &Config) -> Vec<(String, Vec<(String, Action)>)> {
    let line = |label: String, action| Some((label, action));
    let numbered = |label: String, numbered: fn(u8) -> Action| Some((label, numbered(1)));
    let section = |title: String, lines: Vec<Option<(String, Action)>>| {
        (title, lines.into_iter().flatten().collect::<Vec<_>>())
    };
    vec![
        section(
            gettext("Windows and Tabs"),
            vec![
                line(gettext("New Window"), Action::NewWindow),
                line(gettext("Close Window"), Action::CloseWindow),
                line(gettext("New Tab"), Action::NewTab),
                line(gettext("New Session"), Action::NewSession),
                line(gettext("Close Tab"), Action::CloseTab),
                line(gettext("Protect Tab"), Action::ProtectTab),
                line(gettext("Next Tab"), Action::NextTab),
                line(gettext("Previous Tab"), Action::PreviousTab),
                numbered(gettext("Switch to Tab 1 to 9"), Action::ShowTab),
                line(gettext("Full Screen"), Action::Fullscreen),
                line(gettext("Toggle Title Bar"), Action::TitleBar),
            ],
        ),
        section(
            gettext("Panes"),
            vec![
                line(gettext("Split Right"), Action::SplitRight),
                line(gettext("Split Down"), Action::SplitDown),
                line(gettext("Close Pane"), Action::ClosePane),
                line(gettext("Focus Pane Left"), Action::FocusLeft),
                line(gettext("Focus Pane Right"), Action::FocusRight),
                line(gettext("Focus Pane Above"), Action::FocusUp),
                line(gettext("Focus Pane Below"), Action::FocusDown),
                line(gettext("Move and Resize Panes"), Action::ControlMode),
            ],
        ),
        section(
            gettext("Presets"),
            config
                .presets
                .iter()
                .enumerate()
                .map(|(at, preset)| line(preset.name.clone(), Action::Preset(at)))
                .collect(),
        ),
        section(
            gettext("Sessions"),
            vec![
                line(gettext("Sessions"), Action::Sessions),
                line(gettext("Session Tabs"), Action::SessionTabs),
                line(gettext("Next Session"), Action::NextSession),
                line(gettext("Previous Session"), Action::PreviousSession),
                numbered(gettext("Switch to Session 1 to 9"), Action::ShowSession),
            ],
        ),
        section(
            gettext("Terminal"),
            vec![
                line(gettext("Copy"), Action::Copy),
                line(gettext("Paste"), Action::Paste),
                line(gettext("Select All"), Action::SelectAll),
                line(gettext("Deselect"), Action::Deselect),
                line(gettext("Find"), Action::Find),
                line(gettext("Zoom In"), Action::ZoomIn),
                line(gettext("Zoom Out"), Action::ZoomOut),
                line(gettext("Original Size"), Action::ZoomReset),
                line(gettext("Scroll Page Up"), Action::PageUp),
                line(gettext("Scroll Page Down"), Action::PageDown),
                line(gettext("Previous Prompt"), Action::PreviousPrompt),
                line(gettext("Next Prompt"), Action::NextPrompt),
            ],
        ),
        section(
            gettext("General"),
            vec![
                line(gettext("Preferences"), Action::Preferences),
                line(gettext("Keyboard Shortcuts"), Action::ShortcutList),
            ],
        ),
    ]
}
