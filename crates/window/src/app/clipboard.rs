//! The clipboard and the primary selection: what the window offers others, and what
//! it pastes from them; and what is dropped on it, typed as a paste is.

use caret_protocol::{Mode, encode};
use gettextrs::gettext;
use meridian_toolkit::DropData;

use super::App;

/// The most of another program's text typed at once: half a paste could run half of what
/// was meant.
const LONGEST_PASTE: usize = 256 << 20;

impl App {
    /// Offers `text` as the clipboard, or as the primary selection.
    pub(super) fn copy(&self, text: String, primary: bool) {
        if primary {
            if let Some(display) = self.display() {
                display.copy_primary(text);
            }
        } else {
            self.ui.copy_text(text);
        }
    }

    /// Reads the clipboard, or the primary selection, and types it.
    pub(super) fn paste(&self, primary: bool) {
        if primary {
            let done = self.deferred(|app: &mut App, text: Option<String>| {
                if let Some(text) = text {
                    app.pasted(text.as_bytes());
                }
            });
            if let Some(display) = self.display() {
                display.read_primary_text(done);
            }
        } else {
            self.ui.read_clipboard_text(super::view::Message::Pasted);
        }
    }

    /// Types text read from a selection, marked as pasted for a program that asks.
    pub(super) fn pasted(&mut self, bytes: &[u8]) {
        if bytes.len() > LONGEST_PASTE {
            self.toast(gettext("The text is too long to paste"));
            return;
        }
        let Some(terminal) = self.terminal() else {
            return;
        };
        let bracketed = self.grid.mode.contains(Mode::BRACKETED_PASTE);
        self.paste_into(terminal, bytes, bracketed);
    }

    /// Types what was dropped on the terminal: files as their paths, quoted for the
    /// shell, or the text.
    pub(super) fn dropped(&mut self, dropped: DropData) {
        match dropped {
            DropData::Files(uris) => self.pasted(&paths(uris.join("\n").as_bytes())),
            DropData::Text(text) => self.pasted(text.as_bytes()),
            DropData::Internal(_) => {}
        }
    }
}

/// The files of a `text/uri-list` as a line of their paths, each quoted for the shell;
/// an address not of a file is kept as it is written.
fn paths(list: &[u8]) -> Vec<u8> {
    let quoted: Vec<Vec<u8>> = list
        .split(|&byte| byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !line.is_empty() && !line.starts_with(b"#"))
        .map(|uri| {
            let path = uri
                .strip_prefix(b"file://")
                .and_then(|rest| {
                    rest.iter()
                        .position(|&byte| byte == b'/')
                        .map(|at| &rest[at..])
                })
                .map_or_else(|| uri.to_vec(), unescaped);
            encode::shell_quoted(&path)
        })
        .collect();
    quoted.join(&b' ')
}

/// `text` with each `%XX` turned back into the byte it stands for.
fn unescaped(text: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((&byte, tail)) = rest.split_first() {
        let escaped = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        if let Some(escaped) = escaped {
            bytes.push(escaped);
            rest = &tail[2..];
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_become_their_quoted_paths() {
        let list = b"# from a file manager\r\nfile:///home/me/My%20Notes.txt\r\n\
            file://host/tmp/plain\r\nhttps://example.org/a\r\n";
        assert_eq!(
            paths(list),
            b"'/home/me/My Notes.txt' /tmp/plain https://example.org/a"
        );
        assert_eq!(unescaped(b"100%25 %zz%4"), b"100% %zz%4");
    }
}
