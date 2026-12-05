//! Split presets in the window: the menu items that list them, laying a tab out by one, and
//! saving a tab's layout as one.

use std::collections::HashMap;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use caret_protocol::layout::{Node, Plan};
use caret_protocol::{Answer, Bytes, Command, Question, TerminalId};
use gettextrs::gettext;

use super::confirm::Dialog;
use super::menus::{Choice, Item, item};
use super::{App, Asked};
use crate::config;
use crate::i18n::gettext_f;
use crate::panes::Placed;
use crate::presets::{self, Preset, Shape};
use crate::shortcuts::Action;

/// Since this version of the protocol, a server lays out a tab in one step.
const ARRANGING: u16 = 4;

/// What a tab being opened is to become.
pub struct Arrival {
    pub preset: Preset,
    /// What panes without their own command or directory start with.
    pub base: Command,
}

/// The answers so far about the panes of a layout being saved.
pub struct Saving {
    name: String,
    root: Node,
    focused: TerminalId,
    left: usize,
    programs: HashMap<TerminalId, String>,
    directories: HashMap<TerminalId, String>,
}

impl App {
    /// The item opening the presets: shown while there is one to list, or a layout to
    /// save as the first.
    pub(super) fn presets_item(&self) -> Option<(Item, Choice)> {
        if self.config.presets.is_empty() && !self.tab_is_split() {
            return None;
        }
        let presets: Vec<(Item, Choice)> = self
            .config
            .presets
            .iter()
            .enumerate()
            .map(|(at, preset)| {
                let mut item = item(&preset.name, Choice::Act(Action::Preset(at)), true);
                item.0.picture = Some(preset.picture());
                item
            })
            .collect();
        let save = self
            .tab_is_split()
            .then(|| item(&gettext("Save Layout as Preset"), Choice::SavePreset, true));
        let sections = vec![presets, save.into_iter().collect()];
        let mut item = item(&gettext("Presets"), Choice::Title, true);
        item.0.submenu = Some(sections);
        Some(item)
    }

    fn tab_is_split(&self) -> bool {
        self.tabs
            .get(self.selected)
            .is_some_and(|tab| matches!(tab.root, Node::Split { .. }))
    }

    /// Lays out by the preset at `at` of the settings: this tab if it has one pane, else a
    /// new one.
    pub(super) fn use_preset(&mut self, at: usize) {
        let Some(preset) = self.config.presets.get(at).cloned() else {
            return;
        };
        if self.server.version < ARRANGING {
            self.toast(gettext("Presets need a newer terminal server"));
            return;
        }
        let Some(terminal) = self.terminal() else {
            return;
        };
        let id = self.server.ask(Question::NextCommand { terminal });
        self.asked.insert(id, Asked::PresetBase(preset));
    }

    /// Goes on with `preset`, now that it is known what its panes start from.
    pub(super) fn preset_from(&mut self, preset: &Preset, base: Command) {
        if self.tab_is_split() || preset.opens_tab {
            let Some(session) = self.shown_session() else {
                return;
            };
            let kept = self.pane_command(preset.kept(), &base);
            let arrival = Arrival {
                preset: preset.clone(),
                base,
            };
            self.ask_tab(session, kept, Some(Box::new(arrival)));
        } else if let Some(terminal) = self.terminal() {
            self.arrange(terminal, preset, &base);
        }
    }

    /// Opens the window's first tab as the command line asked: running `first`, laid out by
    /// the preset `name`.
    pub(super) fn open_first_preset(&mut self, name: &str, mut first: Command) {
        let preset = self
            .config
            .presets
            .iter()
            .find(|preset| preset.name == name);
        let (Some(preset), Some(session), true) = (
            preset.cloned(),
            self.shown_session(),
            self.server.version >= ARRANGING,
        ) else {
            let message = if self.server.version < ARRANGING {
                gettext("Presets need a newer terminal server")
            } else {
                gettext_f("There is no preset “{name}”", &[("name", name)])
            };
            self.toast(message);
            self.open_tab(first);
            return;
        };
        if first.directory.is_none() {
            first.directory = std::env::current_dir().ok().as_deref().map(path_bytes);
        }
        let base = Command {
            directory: first.directory.clone(),
            ..Command::default()
        };
        if first.argv.is_empty() {
            first = self.pane_command(preset.kept(), &base);
        }
        let arrival = Arrival { preset, base };
        self.ask_tab(session, first, Some(Box::new(arrival)));
    }

    /// What `pane` runs: its own command and directory, or `base`'s.
    fn pane_command(&self, pane: &presets::PresetPane, base: &Command) -> Command {
        let directory = pane.directory.as_deref().map(|directory| {
            let inherited = base
                .directory
                .as_ref()
                .map(|bytes| PathBuf::from(std::ffi::OsStr::from_bytes(&bytes.0)));
            path_bytes(&resolved(directory, inherited.as_deref()))
        });
        self.filled(Command {
            argv: if pane.command.is_empty() {
                base.argv.clone()
            } else {
                pane.command.clone()
            },
            directory: directory.or_else(|| base.directory.clone()),
            hold: !pane.command.is_empty(),
            env: base.env.clone(),
        })
    }

    /// Asks the server to lay out the tab whose one pane is `terminal`.
    pub(super) fn arrange(&mut self, terminal: TerminalId, preset: &Preset, base: &Command) {
        let tree = preset.shape.tree();
        let placed = self.lay_out(&tree);
        let terminals = tree.panes();
        let mut panes = terminals.iter().copied();
        let plan = self.plan(&preset.shape, base, &placed, &mut panes);
        let id = self.server.ask(Question::Arrange { terminal, plan });
        self.asked.insert(id, Asked::Arranged);
    }

    fn plan(
        &self,
        shape: &Shape,
        base: &Command,
        placed: &Placed,
        terminals: &mut impl Iterator<Item = TerminalId>,
    ) -> Plan {
        match shape {
            Shape::Pane(pane) => {
                let rect = terminals.next().and_then(|terminal| placed.rect(terminal));
                if pane.keep {
                    return Plan::Kept;
                }
                Plan::Run {
                    command: self.pane_command(pane, base),
                    size: self.size_of(rect.unwrap_or_default()),
                }
            }
            Shape::Split {
                vertical,
                share,
                first,
                second,
            } => {
                let first = self.plan(first, base, placed, terminals);
                let second = self.plan(second, base, placed, terminals);
                Plan::Split {
                    vertical: *vertical,
                    share: *share,
                    first: Box::new(first),
                    second: Box::new(second),
                }
            }
        }
    }

    /// Says what is wrong with the first preset that cannot be used; the log has them all.
    pub(super) fn tell_wrong_presets(&mut self) {
        if let Some((name, why)) = self.config.wrong_presets.first().cloned() {
            self.toast(gettext_f(
                "Preset “{name}” cannot be used: {why}",
                &[("name", &name), ("why", &why)],
            ));
        }
    }

    /// Asks for a name to save the tab's layout under.
    pub(super) fn ask_preset_name(&mut self) {
        let mut dialog = Dialog::asking(
            &gettext("Save Layout as Preset"),
            &gettext("Each pane keeps its directory and the program running in it."),
            [&gettext("Cancel"), &gettext("Save")],
            "",
        );
        dialog.field_label = gettext("Name");
        dialog.placeholder = gettext("dev");
        dialog.require_field = true;
        self.confirm(dialog, super::confirm::Confirm::SavePreset);
    }

    /// Validates a draft preset name for live inline error display.
    pub(super) fn validate_preset_name(&self, raw: &str) -> Option<String> {
        let name = raw.trim();
        if name.is_empty() {
            return None;
        }
        if !config::valid_preset_name(name) {
            return Some(gettext(
                "A preset name cannot start with a dot or contain a slash",
            ));
        }
        let in_use = self.config.presets.iter().any(|preset| preset.name == name)
            || self
                .config
                .wrong_presets
                .iter()
                .any(|(wrong, _)| wrong == name);
        in_use.then(|| gettext_f("There is already a preset “{name}”", &[("name", name)]))
    }

    /// Asks what the panes of the tab shown run, to save them under `name`.
    pub(super) fn save_preset(&mut self, name: String) {
        if name.is_empty() || self.saving.is_some() {
            return;
        }
        if !config::valid_preset_name(&name) {
            self.toast(gettext(
                "A preset’s name cannot start with a dot or hold a slash",
            ));
            return;
        }
        let in_use = self.config.presets.iter().any(|preset| preset.name == name)
            || self
                .config
                .wrong_presets
                .iter()
                .any(|(wrong, _)| *wrong == name);
        if in_use {
            self.toast(gettext_f(
                "There is already a preset “{name}”",
                &[("name", &name)],
            ));
            return;
        }
        let Some(tab) = self.tabs.get(self.selected) else {
            return;
        };
        let (root, focused) = (tab.root.clone(), tab.focused);
        let panes = root.panes();
        self.saving = Some(Saving {
            name,
            left: 2 * panes.len(),
            root,
            focused,
            programs: HashMap::new(),
            directories: HashMap::new(),
        });
        for terminal in panes {
            let id = self.server.ask(Question::Directory { terminal });
            self.asked.insert(id, Asked::SavedDirectory(terminal));
            let id = self.server.ask(Question::Foreground { terminal });
            self.asked.insert(id, Asked::SavedCommand(terminal));
        }
    }

    pub(super) fn saved_directory(&mut self, terminal: TerminalId, answer: Answer) {
        if let (Answer::Directory { path: Some(path) }, Some(saving)) = (answer, &mut self.saving) {
            saving
                .directories
                .insert(terminal, String::from_utf8_lossy(&path.0).into_owned());
        }
        self.saved_answer();
    }

    pub(super) fn saved_command(&mut self, terminal: TerminalId, answer: Answer) {
        if let (Answer::Command { command }, Some(saving)) = (answer, &mut self.saving)
            && !command.argv.is_empty()
            && let Ok(line) = shlex::try_join(command.argv.iter().map(String::as_str))
        {
            saving.programs.insert(terminal, line);
        }
        self.saved_answer();
    }

    /// Writes the preset once every pane has been heard about.
    fn saved_answer(&mut self) {
        let Some(saving) = &mut self.saving else {
            return;
        };
        saving.left -= 1;
        if saving.left > 0 {
            return;
        }
        let Some(saving) = self.saving.take() else {
            return;
        };
        let (layout, panes) = presets::saved(
            &saving.root,
            saving.focused,
            &saving.programs,
            &saving.directories,
        );
        let message = if config::add_preset(&saving.name, &layout, &panes) {
            gettext_f("Saved preset “{name}”", &[("name", &saving.name)])
        } else {
            gettext("Could not write the preset")
        };
        self.toast(message);
    }
}

fn path_bytes(path: &Path) -> Bytes {
    Bytes(path.as_os_str().as_bytes().to_vec())
}

/// `directory` as a preset writes it: from the home directory after `~`, and from
/// `inherited` if it is relative.
fn resolved(directory: &str, inherited: Option<&Path>) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let under_home = match directory {
        "~" => Some(""),
        _ => directory.strip_prefix("~/"),
    };
    match (under_home, home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => inherited.map_or_else(|| PathBuf::from(directory), |from| from.join(directory)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_s_directory_goes_from_home_or_where_the_pane_is() {
        let from = Path::new("/srv/app");
        assert_eq!(resolved("/tmp", Some(from)), Path::new("/tmp"));
        assert_eq!(resolved("logs", Some(from)), Path::new("/srv/app/logs"));
        assert_eq!(resolved("logs", None), Path::new("logs"));
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            assert_eq!(resolved("~/src", Some(from)), home.join("src"));
            assert_eq!(resolved("~", Some(from)), home);
        }
    }
}
