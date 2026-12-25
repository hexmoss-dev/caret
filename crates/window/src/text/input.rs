//! Keyboard, paste, control mode, pane manipulation, and mouse input for the text client.

use caret_protocol::encode::{self, Key, Modifiers, MouseAction, MouseButton, Press};
use caret_protocol::{Bytes, Command, Mode, Question, Request, Scroll, Size, TerminalId};

use super::host::{self, Input, Mouse};
use super::{Client, Drag, look};
use crate::panes::{self, Direction};

impl Client {
    /// Passes typed bytes on, or acts on them in control mode; false to detach. An escape
    /// sequence they end partway through waits for the rest to come with the next.
    pub(super) fn typed(&mut self, bytes: &[u8]) -> bool {
        let mut joined = std::mem::take(&mut self.typed_in_part);
        joined.extend_from_slice(bytes);
        self.take_typed(&joined, true)
    }

    /// Takes the start of an escape sequence whose rest did not come as it is.
    pub(super) fn typed_in_part(&mut self) -> bool {
        let held = std::mem::take(&mut self.typed_in_part);
        self.take_typed(&held, false)
    }

    fn take_typed(&mut self, bytes: &[u8], wait: bool) -> bool {
        let mut rest = bytes;
        while !rest.is_empty() {
            if self.pasted.is_some() {
                rest = self.take_pasted(rest, wait);
                continue;
            }
            if wait && host::unfinished(rest) {
                self.typed_in_part = rest.to_vec();
                break;
            }
            let (input, used) = host::next(rest, self.enhanced);
            rest = &rest[used.max(1).min(rest.len())..];
            match input {
                Input::Control => self.control = !self.control,
                Input::SchemeChanged => host::ask_again(),
                Input::Color(answer) => self.host.take_color(answer),
                Input::Answered => {
                    let looks = look(&self.host);
                    self.send(&looks);
                }
                Input::PasteStart => self.pasted = Some(Vec::new()),
                Input::Mouse(mouse) => self.mouse(mouse),
                Input::Key(key, modifiers) if self.control => {
                    let bytes = encode::key(key, modifiers, Mode::default()).unwrap_or_default();
                    if !self.control_keys(&bytes) {
                        return false;
                    }
                }
                Input::Bytes(bytes) if self.control => {
                    if !self.control_keys(bytes) {
                        return false;
                    }
                }
                Input::Key(key, modifiers) => self.key(key, modifiers),
                Input::Bytes(bytes) => {
                    if let Some(terminal) = self.focused() {
                        self.input(terminal, bytes, true);
                    }
                }
            }
        }
        true
    }

    /// Takes what `bytes` hold of the paste going on, up to its end, and gives what is left
    /// after that. The end's first bytes closing them wait for the rest, while `wait`.
    fn take_pasted<'a>(&mut self, bytes: &'a [u8], wait: bool) -> &'a [u8] {
        let end = bytes
            .windows(host::PASTE_END.len())
            .position(|window| window == host::PASTE_END);
        let pasted = self.pasted.get_or_insert_default();
        if let Some(end) = end {
            pasted.extend_from_slice(&bytes[..end]);
            let text = self.pasted.take().unwrap_or_default();
            self.paste(&text);
            return &bytes[end + host::PASTE_END.len()..];
        }
        let held = if wait {
            (1..host::PASTE_END.len())
                .rev()
                .find(|&length| bytes.ends_with(&host::PASTE_END[..length]))
                .unwrap_or(0)
        } else {
            0
        };
        let (text, rest) = bytes.split_at(bytes.len() - held);
        pasted.extend_from_slice(text);
        self.typed_in_part = rest.to_vec();
        &[]
    }

    /// Gives the focused pane's program `text` as pasted, marked if it asked for that.
    fn paste(&mut self, text: &[u8]) {
        if let Some(terminal) = self.focused() {
            let bracketed = self.mode(terminal).contains(Mode::BRACKETED_PASTE);
            self.input(terminal, &encode::paste(text, bracketed), true);
        }
    }

    fn focused(&self) -> Option<TerminalId> {
        self.tab().map(|tab| tab.focused)
    }

    fn mode(&self, terminal: TerminalId) -> Mode {
        self.screens
            .get(&terminal)
            .map_or(Mode::default(), |screen| screen.mode)
    }

    fn input(&mut self, terminal: TerminalId, bytes: &[u8], bottom: bool) {
        for piece in bytes.chunks(crate::connection::INPUT_PIECE) {
            self.send(&Request::Input {
                terminal,
                bytes: Bytes(piece.to_vec()),
                bottom,
            });
        }
    }

    /// A key the terminal wrote apart, encoded as the focused pane's program wants it.
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let Some(terminal) = self.focused() else {
            return;
        };
        let text = match key {
            Key::Char(c) if !modifiers.ctrl && !modifiers.alt => Some(c.to_string()),
            _ => None,
        };
        let mode = self.mode(terminal);
        if let Some(bytes) = encode::key_event(key, modifiers, Press::Down, text.as_deref(), mode) {
            self.input(terminal, &bytes, true);
        }
    }

    fn control_byte(&mut self, byte: u8) -> Option<bool> {
        match byte {
            b'h' => self.focus_towards(Direction::Left),
            b'j' => self.focus_towards(Direction::Down),
            b'k' => self.focus_towards(Direction::Up),
            b'l' => self.focus_towards(Direction::Right),
            b'H' => self.swap_towards(Direction::Left),
            b'J' => self.swap_towards(Direction::Down),
            b'K' => self.swap_towards(Direction::Up),
            b'L' => self.swap_towards(Direction::Right),
            b'n' => self.step_tab(1),
            b'p' => self.step_tab(self.tabs.len().saturating_sub(1)),
            b'v' => self.split(true),
            b's' => self.split(false),
            b'x' => {
                if !self.tab().is_some_and(|tab| tab.protected)
                    && let Some(terminal) = self.focused()
                {
                    self.send(&Request::ClosePane { terminal });
                }
            }
            b'P' => {
                if let Some(tab) = self.tab() {
                    self.send(&Request::ProtectTab {
                        terminal: tab.key,
                        protected: !tab.protected,
                    });
                }
            }
            b'z' => {
                self.zoomed = !self.zoomed;
                self.resize();
            }
            b't' => {
                if let Some(terminal) = self.focused() {
                    self.pane_to_tab(terminal);
                }
            }
            b'd' => return Some(false),
            _ => {
                self.control = false;
                return Some(true);
            }
        }
        None
    }

    /// Does what keys say in control mode, an escape sequence whole or else each byte;
    /// false to detach. A key it does not know leaves the mode, and the rest are dropped.
    fn control_keys(&mut self, bytes: &[u8]) -> bool {
        if bytes.first() == Some(&0x1b) {
            match arrow(bytes) {
                Some((direction, 1)) => self.focus_towards(direction),
                Some((direction, 2)) => self.swap_towards(direction),
                Some((direction, 5)) => self.resize_towards(direction),
                _ => self.control = false,
            }
            return true;
        }
        for &byte in bytes {
            if let Some(keep_running) = self.control_byte(byte) {
                return keep_running;
            }
        }
        true
    }

    fn pane_to_tab(&mut self, terminal: TerminalId) {
        if self.tab().is_some_and(|tab| tab.root.panes().len() > 1) {
            self.moved = Some(terminal);
            self.send(&Request::PaneToTab { terminal });
        }
    }

    fn swap_towards(&mut self, direction: Direction) {
        let Some(terminal) = self.focused() else {
            return;
        };
        if let Some(other) = panes::neighbour(&self.placed(), terminal, direction) {
            self.send(&Request::SwapPanes { terminal, other });
        }
    }

    fn resize_towards(&mut self, direction: Direction) {
        let Some(terminal) = self.focused() else {
            return;
        };
        if let Some((divider, share)) =
            panes::resized(&self.placed(), terminal, direction, (1.0, 1.0), 1)
        {
            self.send(&Request::Divide {
                terminal: divider.before,
                share,
            });
        }
    }

    fn focus(&mut self, terminal: TerminalId) {
        if let Some(tab) = self.tabs.get_mut(self.selected)
            && tab.focused != terminal
        {
            tab.focused = terminal;
            self.send(&Request::Focus {
                terminal,
                focused: true,
            });
        }
    }

    fn mouse(&mut self, mouse: Mouse) {
        let point = (f64::from(mouse.column) + 0.5, f64::from(mouse.line) + 0.5);
        let placed = self.placed();
        let left = mouse.button == MouseButton::Left;
        let on_tabs = mouse.line + 1 >= self.size.1;
        match mouse.action {
            MouseAction::Press
                if matches!(mouse.button, MouseButton::WheelUp | MouseButton::WheelDown) =>
            {
                if let Some(terminal) = placed.pane_at(point) {
                    self.wheel(terminal, mouse);
                }
            }
            MouseAction::Press if on_tabs => {
                if let Some(index) = self.tab_at(mouse.column).filter(|_| left && !self.control) {
                    self.show_tab(index);
                }
            }
            MouseAction::Press => {
                let dividers = placed.dividers_at(point, 0.0);
                if left && !dividers.is_empty() {
                    self.drag = Some(Drag::Dividers(dividers));
                    return;
                }
                let Some(terminal) = placed.pane_at(point) else {
                    return;
                };
                self.focus(terminal);
                if left && (self.control || mouse.modifiers.alt) {
                    self.drag = Some(Drag::Pane(terminal));
                } else if self.report(terminal, mouse) {
                    self.drag = Some(Drag::Program(terminal));
                }
            }
            MouseAction::Motion => match self.drag.clone() {
                Some(Drag::Dividers(dividers)) => {
                    for divider in dividers {
                        self.send(&Request::Divide {
                            terminal: divider.before,
                            share: divider.share_under(point, 1),
                        });
                    }
                }
                Some(Drag::Program(terminal)) => {
                    self.report(terminal, mouse);
                }
                _ => {}
            },
            MouseAction::Release => match self.drag.take() {
                Some(Drag::Pane(terminal)) if on_tabs => self.pane_to_tab(terminal),
                Some(Drag::Pane(terminal)) => {
                    if let Some(target) = placed.pane_at(point).filter(|&target| target != terminal)
                        && let Some(rect) = placed.rect(target)
                    {
                        self.send(&match panes::side_near(rect, point) {
                            Some(side) => Request::MovePane {
                                terminal,
                                beside: target,
                                side,
                            },
                            None => Request::SwapPanes {
                                terminal,
                                other: target,
                            },
                        });
                    }
                }
                Some(Drag::Program(terminal)) => {
                    self.report(terminal, mouse);
                }
                _ => {}
            },
        }
    }

    /// Tells the pane's program of a mouse event, if it asked for them: whether it did.
    fn report(&mut self, terminal: TerminalId, mouse: Mouse) -> bool {
        let Some(rect) = self.placed().rect(terminal) else {
            return false;
        };
        let column = (i32::from(mouse.column) - rect.x).clamp(0, rect.width - 1);
        let line = (i32::from(mouse.line) - rect.y).clamp(0, rect.height - 1);
        let bytes = encode::mouse(
            mouse.button,
            mouse.action,
            mouse.modifiers,
            usize::try_from(column).unwrap_or(0),
            usize::try_from(line).unwrap_or(0),
            self.mode(terminal),
        );
        let reported = bytes.is_some();
        if let Some(bytes) = bytes {
            self.input(terminal, &bytes, false);
        }
        reported
    }

    /// Scrolls the pane under the wheel, as its program or the view takes it.
    fn wheel(&mut self, terminal: TerminalId, mouse: Mouse) {
        const LINES: usize = 3;
        if self.report(terminal, mouse) {
            return;
        }
        let up = mouse.button == MouseButton::WheelUp;
        let mode = self.mode(terminal);
        if mode.contains(Mode::ALT_SCREEN | Mode::ALTERNATE_SCROLL) {
            // Programs on the alternate screen have no history to scroll: they get arrows.
            let key = if up { Key::Up } else { Key::Down };
            if let Some(bytes) = encode::key(key, Modifiers::default(), mode) {
                self.input(terminal, &bytes.repeat(LINES), false);
            }
        } else {
            let lines = LINES as i32;
            self.send(&Request::Scroll {
                terminal,
                scroll: Scroll::Lines {
                    lines: if up { lines } else { -lines },
                },
            });
        }
    }

    /// Shows the tab `steps` after the one shown, round from the last to the first.
    fn step_tab(&mut self, steps: usize) {
        if !self.tabs.is_empty() {
            self.show_tab((self.selected + steps) % self.tabs.len());
        }
    }

    fn focus_towards(&mut self, direction: Direction) {
        let placed = self.placed();
        let Some(tab) = self.tabs.get_mut(self.selected) else {
            return;
        };
        if let Some(next) = panes::neighbour(&placed, tab.focused, direction) {
            tab.focused = next;
            self.send(&Request::Focus {
                terminal: next,
                focused: true,
            });
        }
    }

    fn split(&mut self, vertical: bool) {
        let Some(terminal) = self.tab().map(|tab| tab.focused) else {
            return;
        };
        let size = self.sizes.get(&terminal).copied().unwrap_or(Size {
            columns: 80,
            lines: 24,
            cell_width: 0,
            cell_height: 0,
        });
        self.asked += 1;
        let question = Question::Split {
            terminal,
            vertical,
            command: Command {
                env: std::env::vars().collect(),
                ..Command::default()
            },
            size,
        };
        let id = self.asked;
        self.send(&Request::Ask { id, question });
    }
}

/// The direction and xterm modifier parameter of an arrow key's sequence: 1 for none, 2
/// with Shift, 5 with Ctrl.
fn arrow(sequence: &[u8]) -> Option<(Direction, u8)> {
    let (&last, inner) = sequence.strip_prefix(b"\x1b")?.split_last()?;
    let direction = match last {
        b'A' => Direction::Up,
        b'B' => Direction::Down,
        b'C' => Direction::Right,
        b'D' => Direction::Left,
        _ => return None,
    };
    let modifier = match inner {
        b"[" | b"O" => 1,
        _ => std::str::from_utf8(inner.strip_prefix(b"[1;")?)
            .ok()?
            .parse()
            .ok()?,
    };
    Some((direction, modifier))
}
