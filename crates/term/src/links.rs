//! Addresses in a terminal's text, for a click to open.

use std::ops::Range;

const SCHEMES: [&str; 8] = [
    "https://",
    "http://",
    "file://",
    "ftp://",
    "sftp://",
    "ssh://",
    "gemini://",
    "mailto:",
];

/// Whether an address a program gave as a link is one Caret opens: of the schemes it
/// finds in text, so that a link cannot hand a file or an arbitrary handler to the desktop.
#[must_use]
pub fn openable(uri: &str) -> bool {
    SCHEMES.iter().any(|scheme| {
        uri.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

/// Whether an address can go on from the end of one line to the start of the next with
/// this character, where a program broke the line itself rather than let it wrap.
#[must_use]
pub fn continues_address(c: char) -> bool {
    c.is_ascii_graphic() && !ends_address(c)
}

/// Characters that end an address even without a space: quotes and brackets around it,
/// and those no address holds unescaped.
fn ends_address(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(
            c,
            '"' | '\'' | '`' | '<' | '>' | '{' | '}' | '|' | '\\' | '^'
        )
}

/// The address `column` is part of, as a range of `text`'s characters, one per column
/// with `'\0'` where there is none (the second half of a wide character, an empty cell).
#[must_use]
pub fn address_at(text: &[char], column: usize) -> Option<Range<usize>> {
    let at = |index: usize| text.get(index).copied().unwrap_or('\0');
    if column >= text.len() || at(column) == '\0' || ends_address(at(column)) {
        return None;
    }
    let mut start = column;
    while start > 0 && at(start - 1) != '\0' && !ends_address(at(start - 1)) {
        start -= 1;
    }
    let mut end = column + 1;
    while end < text.len() && at(end) != '\0' && !ends_address(at(end)) {
        end += 1;
    }

    let word: String = text[start..end].iter().collect();
    let (offset, _) = SCHEMES
        .iter()
        .filter_map(|scheme| word.find(scheme).map(|found| (found, scheme)))
        .filter(|&(found, scheme)| {
            // The scheme has to be followed by something.
            word[found + scheme.len()..].chars().next().is_some()
        })
        .min_by_key(|&(found, _)| found)?;
    // A byte offset in `word` back to a character count.
    let start = start + word[..offset].chars().count();

    // Punctuation after an address belongs to the sentence, as do closing brackets that
    // the address did not open.
    loop {
        match at(end - 1) {
            '.' | ',' | ':' | ';' | '!' | '?' => end -= 1,
            close @ (')' | ']') => {
                let open = if close == ')' { '(' } else { '[' };
                let opened = text[start..end].iter().filter(|&&c| c == open).count();
                let closed = text[start..end].iter().filter(|&&c| c == close).count();
                if closed > opened {
                    end -= 1;
                } else {
                    break;
                }
            }
            _ => break,
        }
    }
    (start..end).contains(&column).then_some(start..end)
}

#[cfg(test)]
mod tests;
