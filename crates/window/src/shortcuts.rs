//! Shortcuts: keys that act on the window instead of going to the terminal, Caret's own
//! unless the `[keys]` table of `config.toml` binds others.

use std::collections::HashMap;

use caret_protocol::encode::Modifiers;
use xkbcommon::xkb::{self, Keysym};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    NewWindow,
    CloseWindow,
    Copy,
    Paste,
    SelectAll,
    Deselect,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Fullscreen,
    TitleBar,
    NewTab,
    /// A session of its own, in this window.
    NewSession,
    CloseTab,
    /// Protects the shown tab from closing, or clears its protection.
    ProtectTab,
    SplitRight,
    SplitDown,
    ClosePane,
    /// The preset at this place in the settings.
    Preset(usize),
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    /// Moves, resizes and closes panes from the keys until left.
    ControlMode,
    /// Lists the sessions, to show one here or in a window of its own.
    Sessions,
    Find,
    NextTab,
    PreviousTab,
    /// Shows the tab of this number, counted from one.
    ShowTab(u8),
    /// Lists the tabs of the session shown.
    SessionTabs,
    NextSession,
    PreviousSession,
    /// Shows the window's session of this number, counted from one.
    ShowSession(u8),
    /// Lists the actions and their keys.
    ShortcutList,
    PageUp,
    PageDown,
    /// Scrolls to the prompt before or after the one at the top of the view.
    PreviousPrompt,
    NextPrompt,
    /// Opens the terminal's menu.
    TerminalMenu,
    /// Opens the settings file.
    Preferences,
}

/// Each action, its name in `config.toml`, and the keys it has unless bound to others.
const ACTIONS: &[(Action, &str, &[&str])] = &[
    (Action::NewWindow, "new-window", &["Ctrl+Shift+N"]),
    (Action::CloseWindow, "close-window", &["Ctrl+Shift+Q"]),
    (Action::Copy, "copy", &["Ctrl+Shift+C"]),
    (Action::Paste, "paste", &["Ctrl+Shift+V"]),
    (Action::SelectAll, "select-all", &["Ctrl+Shift+A"]),
    (Action::Deselect, "deselect", &["Ctrl+Shift+D"]),
    (
        Action::ZoomIn,
        "zoom-in",
        &["Ctrl+plus", "Ctrl+equal", "Ctrl+KP_Add"],
    ),
    (
        Action::ZoomOut,
        "zoom-out",
        &["Ctrl+minus", "Ctrl+KP_Subtract"],
    ),
    (Action::ZoomReset, "zoom-reset", &["Ctrl+0", "Ctrl+KP_0"]),
    (Action::Fullscreen, "fullscreen", &["F11"]),
    (Action::TitleBar, "title-bar", &["Ctrl+Shift+H"]),
    (Action::NewTab, "new-tab", &["Ctrl+Shift+T"]),
    (Action::NewSession, "new-session", &["Ctrl+Shift+Alt+T"]),
    (Action::CloseTab, "close-tab", &[]),
    (Action::ProtectTab, "protect-tab", &["Ctrl+Shift+P"]),
    (Action::SplitRight, "split-right", &["Ctrl+Shift+E"]),
    (Action::SplitDown, "split-down", &["Ctrl+Shift+O"]),
    (Action::ClosePane, "close-pane", &["Ctrl+Shift+W"]),
    (Action::FocusLeft, "focus-left", &["Alt+Left"]),
    (Action::FocusRight, "focus-right", &["Alt+Right"]),
    (Action::FocusUp, "focus-up", &["Alt+Up"]),
    (Action::FocusDown, "focus-down", &["Alt+Down"]),
    (Action::ControlMode, "control-mode", &["Ctrl+Shift+space"]),
    (Action::Sessions, "sessions", &["Ctrl+Shift+S"]),
    (Action::Find, "find", &["Ctrl+Shift+F"]),
    (Action::NextTab, "next-tab", &["Ctrl+Page_Down", "Ctrl+Tab"]),
    (
        Action::PreviousTab,
        "previous-tab",
        &["Ctrl+Page_Up", "Ctrl+Shift+ISO_Left_Tab"],
    ),
    (Action::ShowTab(1), "tab-1", &["Alt+1"]),
    (Action::ShowTab(2), "tab-2", &["Alt+2"]),
    (Action::ShowTab(3), "tab-3", &["Alt+3"]),
    (Action::ShowTab(4), "tab-4", &["Alt+4"]),
    (Action::ShowTab(5), "tab-5", &["Alt+5"]),
    (Action::ShowTab(6), "tab-6", &["Alt+6"]),
    (Action::ShowTab(7), "tab-7", &["Alt+7"]),
    (Action::ShowTab(8), "tab-8", &["Alt+8"]),
    (Action::ShowTab(9), "tab-9", &["Alt+9"]),
    (Action::SessionTabs, "session-tabs", &["Ctrl+Shift+L"]),
    (
        Action::NextSession,
        "next-session",
        &["Ctrl+Shift+Page_Down"],
    ),
    (
        Action::PreviousSession,
        "previous-session",
        &["Ctrl+Shift+Page_Up"],
    ),
    (Action::ShowSession(1), "session-1", &["Ctrl+Alt+1"]),
    (Action::ShowSession(2), "session-2", &["Ctrl+Alt+2"]),
    (Action::ShowSession(3), "session-3", &["Ctrl+Alt+3"]),
    (Action::ShowSession(4), "session-4", &["Ctrl+Alt+4"]),
    (Action::ShowSession(5), "session-5", &["Ctrl+Alt+5"]),
    (Action::ShowSession(6), "session-6", &["Ctrl+Alt+6"]),
    (Action::ShowSession(7), "session-7", &["Ctrl+Alt+7"]),
    (Action::ShowSession(8), "session-8", &["Ctrl+Alt+8"]),
    (Action::ShowSession(9), "session-9", &["Ctrl+Alt+9"]),
    (Action::ShortcutList, "shortcuts", &["Ctrl+question"]),
    (Action::PageUp, "page-up", &["Shift+Page_Up"]),
    (Action::PageDown, "page-down", &["Shift+Page_Down"]),
    (
        Action::PreviousPrompt,
        "previous-prompt",
        &["Ctrl+Shift+Up"],
    ),
    (Action::NextPrompt, "next-prompt", &["Ctrl+Shift+Down"]),
    (Action::TerminalMenu, "terminal-menu", &["Menu"]),
    (Action::Preferences, "preferences", &["Ctrl+comma"]),
];

/// Each action's name in `config.toml` and the keys it has unless bound to others.
pub fn defaults() -> impl Iterator<Item = (&'static str, &'static [&'static str])> {
    ACTIONS.iter().map(|(_, name, keys)| (*name, *keys))
}

impl Action {
    /// The action named `name` in `config.toml`.
    pub fn named(name: &str) -> Option<Self> {
        ACTIONS
            .iter()
            .find(|(_, known, _)| *known == name)
            .map(|(action, ..)| *action)
    }
}

/// A key and the modifiers held with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    key: Keysym,
    ctrl: bool,
    shift: bool,
    alt: bool,
}

impl Shortcut {
    /// The shortcut written as modifiers and a key name joined by `+`, such as
    /// `"Ctrl+Shift+T"` or `"F11"`.
    pub fn parse(text: &str) -> Option<Self> {
        let (modifiers, name) = text.trim().rsplit_once('+').unwrap_or(("", text.trim()));
        let key = xkb::keysym_from_name(name, xkb::KEYSYM_CASE_INSENSITIVE);
        if key == Keysym::NoSymbol {
            return None;
        }
        let mut held = Modifiers::default();
        for modifier in modifiers.split('+').filter(|modifier| !modifier.is_empty()) {
            match modifier.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => held.ctrl = true,
                "shift" => held.shift = true,
                "alt" => held.alt = true,
                _ => return None,
            }
        }
        Some(Self::pressed(key, held))
    }

    /// The shortcut a key pressed with `held` makes. Letters count the same in either
    /// case, and Shift does not count for the symbol it typed, so that `"Ctrl+plus"` is
    /// pressed with Shift where the plus sign is shifted; the space bar types the same
    /// with Shift, which counts.
    pub fn pressed(key: Keysym, held: Modifiers) -> Self {
        let typed = char::from_u32(xkb::keysym_to_utf32(key))
            .filter(|c| !c.is_control() && !c.is_whitespace());
        let (key, shift) = match typed {
            Some(c) if c.is_alphabetic() => (
                Keysym::from_char(c.to_lowercase().next().unwrap_or(c)),
                held.shift,
            ),
            Some(_) => (key, false),
            None => (key, held.shift),
        };
        Self {
            key,
            ctrl: held.ctrl,
            shift,
            alt: held.alt,
        }
    }

    /// The shortcut as the toolkit writes accelerators, such as `"<Control><Shift>t"`.
    fn accelerator(self) -> String {
        let mut written = String::new();
        for (held, name) in [
            (self.ctrl, "<Control>"),
            (self.shift, "<Shift>"),
            (self.alt, "<Alt>"),
        ] {
            if held {
                written.push_str(name);
            }
        }
        // Tab with Shift held types ISO_Left_Tab, which is shown as the Tab it is.
        if self.key == Keysym::ISO_Left_Tab {
            return written + "Tab";
        }
        written + &xkb::keysym_get_name(self.key)
    }
}

pub struct Shortcuts {
    actions: HashMap<Shortcut, Action>,
    /// Each action's shortcuts, the first of which it is shown by.
    keys: HashMap<Action, Vec<Shortcut>>,
}

impl Shortcuts {
    /// Caret's shortcuts, with those of the actions in `bound` replaced, and the keys of
    /// the presets in the settings' order, which go before any other's.
    pub fn new(
        bound: &HashMap<Action, Vec<Shortcut>>,
        presets: impl IntoIterator<Item = Option<Shortcut>>,
    ) -> Self {
        let mut actions = HashMap::new();
        let mut all = HashMap::new();
        for (action, _, keys) in ACTIONS {
            let keys: Vec<Shortcut> = match bound.get(action) {
                Some(keys) => keys.clone(),
                None => keys.iter().filter_map(|key| Shortcut::parse(key)).collect(),
            };
            actions.extend(keys.iter().map(|&shortcut| (shortcut, *action)));
            all.insert(*action, keys);
        }
        for (at, key) in presets.into_iter().enumerate() {
            if let Some(key) = key {
                all.insert(Action::Preset(at), vec![key]);
                actions.insert(key, Action::Preset(at));
            }
        }
        Self { actions, keys: all }
    }

    /// The action a key pressed with `held` does, if any.
    pub fn action(&self, key: Keysym, held: Modifiers) -> Option<Action> {
        self.actions.get(&Shortcut::pressed(key, held)).copied()
    }

    /// `action`'s shortcuts as the toolkit writes accelerators.
    pub fn accelerators(&self, action: Action) -> Vec<String> {
        self.keys
            .get(&action)
            .map(|keys| keys.iter().map(|&key| key.accelerator()).collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL_SHIFT: Modifiers = Modifiers {
        shift: true,
        ctrl: true,
        alt: false,
    };

    #[test]
    fn every_default_shortcut_parses() {
        for (_, name, keys) in ACTIONS {
            for key in *keys {
                assert!(Shortcut::parse(key).is_some(), "{name}: {key}");
            }
        }
    }

    #[test]
    fn letters_match_in_either_case_and_symbols_without_their_shift() {
        let shortcuts = Shortcuts::new(&HashMap::new(), []);
        assert_eq!(shortcuts.action(Keysym::C, CTRL_SHIFT), Some(Action::Copy));
        assert_eq!(shortcuts.action(Keysym::c, Modifiers::default()), None);
        assert_eq!(
            shortcuts.action(Keysym::plus, CTRL_SHIFT),
            Some(Action::ZoomIn)
        );
        assert_eq!(
            shortcuts.action(Keysym::F11, Modifiers::default()),
            Some(Action::Fullscreen)
        );
        assert_eq!(
            shortcuts.action(Keysym::space, CTRL_SHIFT),
            Some(Action::ControlMode)
        );
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert_eq!(shortcuts.action(Keysym::space, ctrl), None);
    }

    #[test]
    fn the_history_scrolls_by_the_page_and_between_prompts() {
        let shortcuts = Shortcuts::new(&HashMap::new(), []);
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(
            shortcuts.action(Keysym::Page_Up, shift),
            Some(Action::PageUp)
        );
        assert_eq!(
            shortcuts.action(Keysym::Page_Up, Modifiers::default()),
            None
        );
        assert_eq!(
            shortcuts.action(Keysym::Down, CTRL_SHIFT),
            Some(Action::NextPrompt)
        );
        assert_eq!(
            shortcuts.action(Keysym::Menu, Modifiers::default()),
            Some(Action::TerminalMenu)
        );
    }

    #[test]
    fn sessions_are_stepped_with_shift_and_picked_with_alt() {
        let shortcuts = Shortcuts::new(&HashMap::new(), []);
        assert_eq!(
            shortcuts.action(Keysym::Page_Down, CTRL_SHIFT),
            Some(Action::NextSession)
        );
        let ctrl_alt = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::default()
        };
        assert_eq!(
            shortcuts.action(Keysym::_2, ctrl_alt),
            Some(Action::ShowSession(2))
        );
    }

    #[test]
    fn an_action_s_keys_are_written_as_the_toolkit_reads_accelerators() {
        let shortcuts = Shortcuts::new(&HashMap::new(), []);
        assert_eq!(shortcuts.accelerators(Action::Copy), ["<Control><Shift>c"]);
        assert_eq!(
            shortcuts.accelerators(Action::NextTab),
            ["<Control>Next", "<Control>Tab"]
        );
        assert_eq!(
            shortcuts.accelerators(Action::PreviousTab),
            ["<Control>Prior", "<Control><Shift>Tab"]
        );
        assert_eq!(shortcuts.accelerators(Action::Fullscreen), ["F11"]);
        assert_eq!(
            shortcuts.accelerators(Action::ShortcutList),
            ["<Control>question"]
        );
        assert_eq!(
            shortcuts.action(Keysym::question, CTRL_SHIFT),
            Some(Action::ShortcutList)
        );
        assert_eq!(
            shortcuts.accelerators(Action::CloseTab),
            Vec::<String>::new()
        );
    }

    #[test]
    fn binding_an_action_replaces_its_keys() {
        let bound = HashMap::from([(
            Action::Copy,
            vec![Shortcut::parse("Ctrl+Insert").expect("a key")],
        )]);
        let shortcuts = Shortcuts::new(&bound, []);
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert_eq!(shortcuts.action(Keysym::Insert, ctrl), Some(Action::Copy));
        assert_eq!(shortcuts.action(Keysym::C, CTRL_SHIFT), None);
        assert_eq!(Shortcut::parse("Hyper+X"), None);
        assert_eq!(Shortcut::parse("Ctrl+NoSuchKey"), None);
    }
}
