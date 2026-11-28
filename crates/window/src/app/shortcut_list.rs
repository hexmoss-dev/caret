//! The list of shortcuts: what each action is and the keys that do it, as bound.

use gettextrs::gettext;
use meridian_toolkit::ShortcutSection;

use super::App;
use crate::shortcuts::Action;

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
        }
    }

    /// Each section of the list, with the actions in it that have keys.
    pub(super) fn shortcut_sections(&self) -> Vec<ShortcutSection> {
        self.listed()
            .into_iter()
            .map(|(title, shortcuts)| ShortcutSection { title, shortcuts })
            .collect()
    }

    /// Each action the list shows, for the window's own list of shortcuts: its section,
    /// its name, one of its keys and the action.
    pub(super) fn documented_shortcuts(&self) -> Vec<(String, String, String, Action)> {
        let mut documented = Vec::new();
        for (title, shortcuts) in self.listed_actions() {
            for (label, action) in shortcuts {
                for accelerator in self.shortcuts.accelerators(action) {
                    documented.push((title.clone(), label.clone(), accelerator, action));
                }
            }
        }
        documented
    }

    fn listed(&self) -> Vec<Listed> {
        self.listed_actions()
            .into_iter()
            .map(|(title, actions)| {
                let shortcuts = actions
                    .into_iter()
                    .filter_map(|(label, action)| {
                        let mut keys = self.shortcuts.accelerators(action);
                        // A numbered action shows the keys of its first and its last, the
                        // label naming the range: the list has no way to write Alt+1…9.
                        let last = match action {
                            Action::ShowTab(1) => Some(Action::ShowTab(9)),
                            Action::ShowSession(1) => Some(Action::ShowSession(9)),
                            _ => None,
                        };
                        if let Some(last) = last {
                            keys.truncate(1);
                            keys.extend(self.shortcuts.accelerators(last).into_iter().take(1));
                        }
                        (!keys.is_empty()).then_some((label, keys))
                    })
                    .collect::<Vec<_>>();
                (title, shortcuts)
            })
            .filter(|(_, shortcuts)| !shortcuts.is_empty())
            .collect()
    }

    /// The actions the list shows, by section.
    fn listed_actions(&self) -> Vec<(String, Vec<(String, Action)>)> {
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
                    line(gettext("Next Tab"), Action::NextTab),
                    line(gettext("Previous Tab"), Action::PreviousTab),
                    numbered(gettext("Switch to Tab 1 to 9"), Action::ShowTab),
                    line(gettext("Full Screen"), Action::Fullscreen),
                    line(gettext("Show or Hide the Title Bar"), Action::TitleBar),
                ],
            ),
            section(
                gettext("Panes"),
                vec![
                    line(gettext("Split Right"), Action::SplitRight),
                    line(gettext("Split Down"), Action::SplitDown),
                    line(gettext("Close Pane"), Action::ClosePane),
                    line(gettext("Focus the Pane to the Left"), Action::FocusLeft),
                    line(gettext("Focus the Pane to the Right"), Action::FocusRight),
                    line(gettext("Focus the Pane Above"), Action::FocusUp),
                    line(gettext("Focus the Pane Below"), Action::FocusDown),
                    line(gettext("Move and Resize Panes"), Action::ControlMode),
                ],
            ),
            section(
                gettext("Presets"),
                self.config
                    .presets
                    .iter()
                    .enumerate()
                    .map(|(at, preset)| line(preset.name.clone(), Action::Preset(at)))
                    .collect(),
            ),
            section(
                gettext("Sessions"),
                vec![
                    line(gettext("Sessions…"), Action::Sessions),
                    line(gettext("Tabs of the Session"), Action::SessionTabs),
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
                    line(gettext("Scroll Up a Page"), Action::PageUp),
                    line(gettext("Scroll Down a Page"), Action::PageDown),
                    line(
                        gettext("Scroll to the Previous Prompt"),
                        Action::PreviousPrompt,
                    ),
                    line(gettext("Scroll to the Next Prompt"), Action::NextPrompt),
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
}
