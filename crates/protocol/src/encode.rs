//! What the terminal writes to the program for keys, the mouse and pastes, in the
//! encodings xterm set and `xterm-256color` describes.

use std::fmt::Write as _;

use crate::Mode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Right,
    Left,
    Home,
    End,
    Insert,
    Delete,
    PageUp,
    PageDown,
    Function(u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Modifiers {
    /// The parameter xterm adds to a key's sequence, 1 for none.
    fn parameter(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }
}

/// The bytes for a key, or nothing for a key the terminal has no sequence for.
#[must_use]
pub fn key(key: Key, modifiers: Modifiers, mode: Mode) -> Option<Vec<u8>> {
    let parameter = modifiers.parameter();
    let bytes: Vec<u8> = match key {
        Key::Char(c) => return Some(char(c, modifiers)),
        Key::Enter if modifiers.alt => b"\x1b\r".to_vec(),
        Key::Enter if mode.contains(Mode::LINE_FEED_NEW_LINE) => b"\r\n".to_vec(),
        Key::Enter => b"\r".to_vec(),
        Key::Tab if modifiers.shift => b"\x1b[Z".to_vec(),
        Key::Tab if modifiers.alt => b"\x1b\t".to_vec(),
        Key::Tab => b"\t".to_vec(),
        Key::Backspace => {
            let erase = if modifiers.ctrl { 0x08 } else { 0x7f };
            if modifiers.alt {
                vec![0x1b, erase]
            } else {
                vec![erase]
            }
        }
        Key::Escape if modifiers.alt => b"\x1b\x1b".to_vec(),
        Key::Escape => b"\x1b".to_vec(),
        Key::Up | Key::Down | Key::Right | Key::Left | Key::Home | Key::End => {
            let letter = match key {
                Key::Up => 'A',
                Key::Down => 'B',
                Key::Right => 'C',
                Key::Left => 'D',
                Key::Home => 'H',
                _ => 'F',
            };
            if parameter > 1 {
                format!("\x1b[1;{parameter}{letter}").into_bytes()
            } else if mode.contains(Mode::APP_CURSOR) {
                format!("\x1bO{letter}").into_bytes()
            } else {
                format!("\x1b[{letter}").into_bytes()
            }
        }
        Key::Insert | Key::Delete | Key::PageUp | Key::PageDown => {
            let number = match key {
                Key::Insert => 2,
                Key::Delete => 3,
                Key::PageUp => 5,
                _ => 6,
            };
            tilde(number, parameter)
        }
        Key::Function(number @ 1..=4) => {
            let letter = char::from(b'P' + number - 1);
            if parameter > 1 {
                format!("\x1b[1;{parameter}{letter}").into_bytes()
            } else {
                format!("\x1bO{letter}").into_bytes()
            }
        }
        Key::Function(number @ 5..=12) => {
            const NUMBERS: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            tilde(NUMBERS[usize::from(number - 5)], parameter)
        }
        Key::Function(_) => return None,
    };
    Some(bytes)
}

fn tilde(number: u8, parameter: u8) -> Vec<u8> {
    if parameter > 1 {
        format!("\x1b[{number};{parameter}~").into_bytes()
    } else {
        format!("\x1b[{number}~").into_bytes()
    }
}

/// A character typed with Ctrl or Alt held, which no input method took. Ctrl turns
/// letters and the few symbols that have one into their control code; Alt puts an escape
/// in front.
fn char(c: char, modifiers: Modifiers) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(5);
    if modifiers.alt {
        bytes.push(0x1b);
    }
    let control = modifiers.ctrl.then(|| match c {
        ' ' | '@' | '2' => Some(0x00),
        'a'..='z' => Some(c as u8 - b'a' + 1),
        'A'..='Z' => Some(c as u8 - b'A' + 1),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '~' | '6' => Some(0x1e),
        '_' | '/' | '7' => Some(0x1f),
        '?' | '8' => Some(0x7f),
        _ => None,
    });
    match control.flatten() {
        Some(code) => bytes.push(code),
        None => bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
    }
    bytes
}

/// Whether a key went down, is held down and repeats, or came up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Press {
    #[default]
    Down,
    Repeat,
    Up,
}

/// Keyboard enhancement flags a program can ask for: keys that would read the same as
/// others in the old encoding are written apart.
pub const DISAMBIGUATE: u8 = 1;
/// Repeats and releases are told too.
pub const EVENT_TYPES: u8 = 2;
/// The shifted character is told beside the key's own.
pub const ALTERNATE_KEYS: u8 = 4;
/// Every key is an escape sequence, text-typing ones included.
pub const ALL_AS_ESCAPES: u8 = 8;
/// With every key an escape sequence, the text it types is told in it.
pub const ASSOCIATED_TEXT: u8 = 16;

/// The bytes for a key event, `text` being what the key types: as [`key`] writes them,
/// or as the keyboard enhancements the program asked for in `mode` write them. Nothing
/// for an event the program is not told of.
#[must_use]
pub fn key_event(
    key: Key,
    modifiers: Modifiers,
    press: Press,
    text: Option<&str>,
    mode: Mode,
) -> Option<Vec<u8>> {
    let flags = mode.keyboard();
    let typed = text.filter(|_| !modifiers.ctrl && !modifiers.alt);
    if flags == 0 {
        if press == Press::Up {
            return None;
        }
        return match typed {
            Some(text) => Some(text.as_bytes().to_vec()),
            None => self::key(key, modifiers, mode),
        };
    }
    if press == Press::Up && flags & EVENT_TYPES == 0 {
        return None;
    }
    if flags & ALL_AS_ESCAPES == 0 {
        // Text stays text, and so do the keys that are not told apart from anything, all
        // without being told when they come up.
        let plain = modifiers == Modifiers::default()
            && matches!(key, Key::Enter | Key::Tab | Key::Backspace);
        if let Some(text) = typed.filter(|_| matches!(key, Key::Char(_))) {
            return (press != Press::Up).then(|| text.as_bytes().to_vec());
        }
        if plain {
            return (press != Press::Up)
                .then(|| self::key(key, modifiers, mode))
                .flatten();
        }
    }

    let mut field = String::new();
    let parameter = modifiers.parameter();
    let event = match press {
        _ if flags & EVENT_TYPES == 0 => "",
        Press::Down => "",
        Press::Repeat => ":2",
        Press::Up => ":3",
    };
    if parameter > 1 || !event.is_empty() {
        let _ = write!(field, "{parameter}{event}");
    }
    let legacy = |letter: char| {
        if field.is_empty() {
            format!("\x1b[{letter}")
        } else {
            format!("\x1b[1;{field}{letter}")
        }
    };
    let tilde = |number: u8| {
        if field.is_empty() {
            format!("\x1b[{number}~")
        } else {
            format!("\x1b[{number};{field}~")
        }
    };
    let sequence = match key {
        Key::Up => legacy('A'),
        Key::Down => legacy('B'),
        Key::Right => legacy('C'),
        Key::Left => legacy('D'),
        Key::Home => legacy('H'),
        Key::End => legacy('F'),
        Key::Function(1) => legacy('P'),
        Key::Function(2) => legacy('Q'),
        Key::Function(3) => tilde(13),
        Key::Function(4) => legacy('S'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::Function(number @ 5..=12) => {
            const NUMBERS: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            tilde(NUMBERS[usize::from(number - 5)])
        }
        _ => csi_u(key, modifiers, press, text, flags, &field)?,
    };
    Some(sequence.into_bytes())
}

/// A key as `CSI code u`, with `field` its modifiers and event type when it has any.
fn csi_u(
    key: Key,
    modifiers: Modifiers,
    press: Press,
    text: Option<&str>,
    flags: u8,
    field: &str,
) -> Option<String> {
    let (code, shifted) = match key {
        Key::Escape => (27, None),
        Key::Enter => (13, None),
        Key::Tab => (9, None),
        Key::Backspace => (127, None),
        // The key's own character is the unshifted one.
        Key::Char(c) if c.is_uppercase() => {
            let lower = c.to_lowercase().next().unwrap_or(c);
            (u32::from(lower), Some(u32::from(c)))
        }
        Key::Char(c) => (u32::from(c), None),
        Key::Function(number @ 13..=35) => (57_376 + u32::from(number - 13), None),
        _ => return None,
    };
    let mut sequence = format!("\x1b[{code}");
    if let Some(shifted) = shifted.filter(|_| flags & ALTERNATE_KEYS != 0 && modifiers.shift) {
        let _ = write!(sequence, ":{shifted}");
    }
    let text = text.filter(|_| {
        flags & ALL_AS_ESCAPES != 0 && flags & ASSOCIATED_TEXT != 0 && press != Press::Up
    });
    if !field.is_empty() || text.is_some() {
        let modifiers = if field.is_empty() { "1" } else { field };
        let _ = write!(sequence, ";{modifiers}");
    }
    if let Some(text) = text {
        let codes: Vec<String> = text.chars().map(|c| u32::from(c).to_string()).collect();
        let _ = write!(sequence, ";{}", codes.join(":"));
    }
    sequence.push('u');
    Some(sequence)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    /// Motion with no button held.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Motion,
}

/// A mouse event for a program that asked for them, at a 0-based cell. Nothing when the
/// modes in force do not report it, or the cell is past what the old encoding can say.
#[must_use]
pub fn mouse(
    button: MouseButton,
    action: MouseAction,
    modifiers: Modifiers,
    column: usize,
    line: usize,
    mode: Mode,
) -> Option<Vec<u8>> {
    let wheel = matches!(button, MouseButton::WheelUp | MouseButton::WheelDown);
    let reported = match action {
        MouseAction::Press => mode.intersects(Mode::MOUSE_MODE),
        MouseAction::Release => !wheel && mode.intersects(Mode::MOUSE_MODE),
        MouseAction::Motion if button == MouseButton::None => mode.contains(Mode::MOUSE_MOTION),
        MouseAction::Motion => mode.intersects(Mode::MOUSE_MOTION | Mode::MOUSE_DRAG),
    };
    if !reported {
        return None;
    }

    let mut code: u32 = match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::None => 3,
        MouseButton::WheelUp => 64,
        MouseButton::WheelDown => 65,
    };
    code += 4 * u32::from(modifiers.shift) + 8 * u32::from(modifiers.alt);
    code += 16 * u32::from(modifiers.ctrl);
    if action == MouseAction::Motion {
        code += 32;
    }

    if mode.contains(Mode::SGR_MOUSE) {
        let end = if action == MouseAction::Release {
            'm'
        } else {
            'M'
        };
        let mut sequence = String::with_capacity(16);
        // Writing to a String cannot fail.
        let _ = write!(sequence, "\x1b[<{code};{};{}{end}", column + 1, line + 1);
        return Some(sequence.into_bytes());
    }

    // The old encoding does not say which button went up.
    if action == MouseAction::Release {
        code = (code & !3) | 3;
    }
    let mut bytes = b"\x1b[M".to_vec();
    for value in [code, column as u32 + 1, line as u32 + 1] {
        let value = value + 32;
        if mode.contains(Mode::UTF8_MOUSE) && value >= 0x80 {
            let c = char::from_u32(value).filter(|_| value < 0x800)?;
            bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        } else {
            bytes.push(u8::try_from(value).ok()?);
        }
    }
    Some(bytes)
}

/// Text from the clipboard as it goes to the program. Bracketed, it is stripped of escapes
/// (ESC, and CSI as UTF-8) so it cannot end the bracket early and run as keys; otherwise
/// newlines become the carriage returns Enter sends.
#[must_use]
pub fn paste(text: &[u8], bracketed: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + 12);
    if bracketed {
        bytes.extend_from_slice(b"\x1b[200~");
        let mut rest = text;
        while let Some((&byte, tail)) = rest.split_first() {
            rest = match (byte, tail) {
                (0x1b, _) => tail,
                (0xc2, [0x9b, after @ ..]) => after,
                _ => {
                    bytes.push(byte);
                    tail
                }
            };
        }
        bytes.extend_from_slice(b"\x1b[201~");
    } else {
        let mut after_return = false;
        for &byte in text {
            if byte != b'\n' {
                bytes.push(byte);
            } else if !after_return {
                bytes.push(b'\r');
            }
            after_return = byte == b'\r';
        }
    }
    bytes
}

/// A path dropped on the terminal, quoted for a POSIX shell when it needs to be. Bytes,
/// since a file's name need not be UTF-8.
#[must_use]
pub fn shell_quoted(path: &[u8]) -> Vec<u8> {
    let plain = !path.is_empty()
        && path
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || b"/._-+:@%,=".contains(&byte));
    if plain {
        return path.to_vec();
    }
    let mut quoted = vec![b'\''];
    for &byte in path {
        if byte == b'\'' {
            quoted.extend_from_slice(br"'\''");
        } else {
            quoted.push(byte);
        }
    }
    quoted.push(b'\'');
    quoted
}

#[cfg(test)]
mod tests;
