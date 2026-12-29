use caret_protocol::encode::{self, Modifiers, Press};
use caret_protocol::{Bytes, Question, Request, Scroll, Select};
use meridian_toolkit::{Keystroke, Modifiers as Held};

use super::{App, Asked};
use crate::panes::Direction;
use crate::shortcuts::Action;

/// The most steps the font can be zoomed in or out.
pub(super) const ZOOM_STEPS: i32 = 12;

impl App {
    /// Takes a key struck while the terminals have the keys, which take them all:
    /// shortcuts act, and the rest go to the focused pane's program.
    pub(super) fn keystroke(&mut self, keystroke: &Keystroke) -> bool {
        self.held_with(keystroke.modifiers);
        let press = match (keystroke.pressed, keystroke.repeat) {
            (false, _) => Press::Up,
            (true, true) => Press::Repeat,
            (true, false) => Press::Down,
        };
        self.key(keystroke, press);
        true
    }

    /// Takes the modifiers held, as a key or the pointer tells them.
    pub(super) fn held_with(&mut self, held: Held) {
        let modifiers = Modifiers {
            shift: held.shift,
            alt: held.alt,
            ctrl: held.control,
        };
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            self.show_link();
        }
    }

    pub(super) fn key(&mut self, event: &Keystroke, press: Press) {
        if press != Press::Up {
            self.restart_blink();
        }
        let latin = self.in_latin(event);
        let event = latin.as_ref().unwrap_or(event);
        if press != Press::Up {
            if self.control {
                self.control_key(event);
                return;
            }
            if let Some(action) = self.shortcuts.action(event.keysym, self.modifiers)
                && self.act(action)
            {
                return;
            }
        }
        let Some(terminal) = self.terminal() else {
            return;
        };
        let Modifiers { ctrl, alt, .. } = self.modifiers;
        // Text as the keymap and compose sequences make it, dead keys included; with Ctrl
        // or Alt the key itself counts.
        let typed = Some(event.text.as_str())
            .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
            .filter(|_| crate::keys::named(event.keysym).is_none());
        let bytes = match crate::keys::key(event.keysym) {
            Some(key) => encode::key_event(key, self.modifiers, press, typed, self.grid.mode),
            // Text that no single key types, as from a compose sequence.
            None => typed
                .filter(|_| press != Press::Up && !ctrl && !alt)
                .map(|text| text.as_bytes().to_vec()),
        };
        if let Some(bytes) = bytes {
            let bottom = press != Press::Up && self.config.scroll_on_keystroke;
            if bottom {
                self.stop_glide(terminal);
            }
            self.server.send(&Request::Input {
                terminal,
                bytes: Bytes(bytes),
                bottom,
            });
            if press == Press::Down {
                crate::timings::key();
            }
        }
    }

    /// `event` as the Latin letter its key types in another layout, where Ctrl is held
    /// and it types a letter of another script: Ctrl+C then interrupts, and shortcuts
    /// work, whatever the layout.
    fn in_latin(&self, event: &Keystroke) -> Option<Keystroke> {
        let typed = event.keysym.key_char()?;
        if !self.modifiers.ctrl || typed.is_ascii() || typed.is_control() {
            return None;
        }
        let keysym = event.latin_keysym?;
        let mut translated = event.clone();
        translated.keysym = keysym;
        translated.text = keysym.key_char().map(String::from).unwrap_or_default();
        Some(translated)
    }

    fn show_numbered_tab(&mut self, number: u8) {
        let keys = self.session_keys();
        if let Some(index) = usize::from(number)
            .checked_sub(1)
            .and_then(|at| keys.get(at))
            .and_then(|&key| self.tab_of(key))
        {
            self.show(index);
        }
    }

    fn act_window_or_edit(&mut self, action: Action) -> Option<Action> {
        match action {
            Action::NewWindow => self.new_window(self.profile.as_deref()),
            Action::CloseWindow => self.close(),
            Action::Copy => {
                if let Some(terminal) = self.terminal() {
                    let id = self.server.ask(Question::SelectionText { terminal });
                    self.asked.insert(id, Asked::Copy { primary: false });
                }
            }
            Action::Paste => self.paste(false),
            Action::SelectAll => self.select(Select::All),
            Action::Deselect => self.select(Select::Clear),
            Action::ZoomIn => self.zoom(Some(1)),
            Action::ZoomOut => self.zoom(Some(-1)),
            Action::ZoomReset => self.zoom(None),
            Action::Fullscreen => self.ui.fullscreen(!self.chrome.fullscreen),
            Action::TitleBar => self.set_title_bar(!self.config.title_bar),
            Action::NewTab => self.new_tab(),
            Action::NewSession => self.new_session(),
            Action::Find => self.open_search(),
            Action::CloseTab => self.close_tab(self.selected),
            Action::ProtectTab => self.toggle_protect_tab(),
            Action::SplitRight => self.split(true),
            Action::SplitDown => self.split(false),
            Action::ClosePane => {
                if let Some(terminal) = self.terminal() {
                    self.close_pane(terminal);
                }
            }
            Action::ControlMode => {
                if self.control {
                    self.leave_control();
                } else {
                    self.enter_control();
                }
            }
            Action::Sessions => self.ask_sessions(),
            Action::ShortcutList => self.open_shortcut_list(),
            Action::TerminalMenu => self.terminal_menu(self.cursor_menu_at(), None),
            Action::Preferences => self.open_preferences(),
            other => return Some(other),
        }
        None
    }

    /// Does what `action` says; false when it does nothing here and its keys go to the
    /// program.
    pub(super) fn act(&mut self, action: Action) -> bool {
        let Some(action) = self.act_window_or_edit(action) else {
            return true;
        };
        match action {
            Action::FocusLeft => return self.focus_towards(Direction::Left),
            Action::FocusRight => return self.focus_towards(Direction::Right),
            Action::FocusUp => return self.focus_towards(Direction::Up),
            Action::FocusDown => return self.focus_towards(Direction::Down),
            Action::NextTab => self.step_tab(1),
            Action::PreviousTab => self.step_tab(-1),
            Action::Preset(at) => self.use_preset(at),
            Action::ShowTab(number) => self.show_numbered_tab(number),
            Action::SessionTabs => {
                if let Some(session) = self.shown_session() {
                    self.session_popup(session);
                }
            }
            Action::NextSession => self.step_session(1),
            Action::PreviousSession => self.step_session(-1),
            Action::ShowSession(number) => self.nth_session(usize::from(number)),
            Action::PageUp => return self.scroll_view(Scroll::Page { up: true }),
            Action::PageDown => return self.scroll_view(Scroll::Page { up: false }),
            Action::PreviousPrompt => return self.scroll_view(Scroll::Prompt { up: true }),
            Action::NextPrompt => return self.scroll_view(Scroll::Prompt { up: false }),
            _ => debug_assert!(false, "unhandled window action"),
        }
        true
    }

    /// Scrolls the focused pane's view as `scroll` says; false without one.
    fn scroll_view(&mut self, scroll: Scroll) -> bool {
        let Some(terminal) = self.terminal() else {
            return false;
        };
        self.stop_glide(terminal);
        self.linger_bar(terminal);
        self.server.send(&Request::Scroll { terminal, scroll });
        true
    }

    /// Makes the font `steps` larger or smaller, or its size again.
    pub(super) fn zoom(&mut self, steps: Option<i32>) {
        let next = steps.map_or(0, |steps| {
            (self.zoom + steps).clamp(-ZOOM_STEPS, ZOOM_STEPS)
        });
        if next != self.zoom {
            self.zoom = next;
            self.changed();
        }
        self.load_fonts(None);
        self.fit();
        self.dirty = true;
        self.draw();
    }

    pub(super) fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
        self.restart_blink();
        if let Some(terminal) = self.terminal() {
            self.server.send(&Request::Focus { terminal, focused });
        }
        self.dirty = true;
        self.draw();
    }
}
