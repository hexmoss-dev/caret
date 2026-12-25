//! JSON for scripts, of which Caret only ever writes.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use caret_protocol::{SessionEntry, SessionId, TerminalId};

/// `text` as a JSON string.
pub fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            letter if u32::from(letter) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(letter));
            }
            letter => out.push(letter),
        }
    }
    out.push('"');
    out
}

fn optional(text: Option<&str>) -> String {
    text.map_or_else(|| "null".to_owned(), quoted)
}

/// `{"ok":true}` with `fields` in it, each already written as `"name":value`.
pub fn ok(fields: &[String]) -> String {
    let mut out = "{\"ok\":true".to_owned();
    for field in fields {
        out.push(',');
        out.push_str(field);
    }
    out.push('}');
    out
}

pub fn error(text: &str) -> String {
    format!("{{\"ok\":false,\"error\":{}}}", quoted(text))
}

pub fn sessions(
    sessions: &[SessionEntry],
    protected: &BTreeSet<(SessionId, TerminalId)>,
) -> String {
    let rows: Vec<String> = sessions
        .iter()
        .map(|entry| session(entry, protected))
        .collect();
    format!("\"sessions\":[{}]", rows.join(","))
}

fn session(entry: &SessionEntry, protected: &BTreeSet<(SessionId, TerminalId)>) -> String {
    let session_protected = entry
        .tabs
        .iter()
        .any(|tab| protected.contains(&(entry.session, tab.terminal)));
    let tabs: Vec<String> = entry
        .tabs
        .iter()
        .map(|tab| {
            let tab_protected = protected.contains(&(entry.session, tab.terminal));
            format!(
                "{{\"terminal\":{},\"title\":{},\"name\":{},\"protected\":{tab_protected}}}",
                tab.terminal.0,
                quoted(&tab.title),
                optional(tab.name.as_deref()),
            )
        })
        .collect();
    format!(
        "{{\"session\":{},\"name\":{},\"color\":{},\"panes\":{},\"clients\":{},\"protected\":{session_protected},\"tabs\":[{}]}}",
        entry.session.0,
        optional(entry.name.as_deref()),
        entry
            .color
            .map_or_else(|| "null".to_owned(), |color| color.to_string()),
        entry.panes,
        entry.clients,
        tabs.join(","),
    )
}

#[cfg(test)]
mod tests;
