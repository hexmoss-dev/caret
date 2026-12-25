//! Starter configuration text, in-place TOML edits, scheme discovery, and preset files.

use std::fmt::Write as _;
use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use super::valid_preset_name;
use crate::palette;
use crate::presets::SavedPane;
use crate::shortcuts;

/// What `config.toml` starts as when it is opened to edit: every setting at its
/// default, commented out, so that the file says what can be set.
const STARTER: &str = r##"# Caret's settings. Take the # off a setting to change it; open windows follow
# the file as it is saved.

# The terminal's font family and size, such as "Adwaita Mono 11"; empty for the
# desktop's monospace font.
#font = ""
# OpenType features of the font to turn on or off, such as "zero, ss01, calt=0".
#font-features = ""
# Whether symbols the font joins, such as -> and !=, are drawn joined.
#ligatures = true
# "system", "light" or "dark".
#color-scheme = "system"
# The colours of the light and the dark style: "caret", Caret's own, or the name
# of a file in the schemes directory beside this file, "mine" for schemes/mine.toml.
# A scheme sets foreground, background and the 16 colours of palette, and may set
# selection, each as "#rrggbb".
#light-scheme = "caret"
#dark-scheme = "caret"
# How opaque the terminal's background is, from 0 for clear to 1.
#opacity = 1.0
# "block", "underline" or "beam".
#cursor-shape = "block"
#scrollback-lines = 10000
# What new tabs run instead of the shell, such as "fish --login".
#custom-command = ""
#scroll-on-output = false
#scroll-on-keystroke = true
# Whether the wheel scrolls the pane under the pointer, and not the focused one.
#scroll-under-pointer = true
# How fast the wheel and the touchpad scroll; 1 is three lines a notch of the wheel.
#scroll-speed = 1
# Whether the history glides under the wheel, a touchpad and a finger, not by whole lines.
#smooth-scroll = false
# When each pane with history to scroll shows its scroll bar: "hidden", "visible", or
# "hover" for while its history scrolls or the pointer is near the pane's right edge.
#scroll-bars = "hover"
# Whether programs may put text on the clipboard, and show notifications while
# their tab is out of sight.
#program-clipboard = true
#program-notifications = true
#audible-bell = true
# Whether closing a window leaves its programs running, to attach to again with
# caret --attach.
#close-detaches = false
#title-bar = true
# While a window shows several sessions, each has one tab. "switch": a click on
# another session's tab shows its last tab, and on the shown session's tab lists
# its tabs; "popup": every click lists them.
#session-click = "switch"
# A click on a session in the Sessions list. "add": adds it to this window and
# shows it; "replace": shows it in place of the shown session, which stays
# running. New sessions do the same.
#session-list-click = "add"
# Whether each session has a colour of its own, on its tab, its list of tabs and
# the ring of control mode.
#session-colors = true
# Whether the ring of control mode has rounded corners.
#rounded-pane-ring = true
# How thick the lines between panes are, in pixels, from 1 to 12.
#pane-line-width = 1
# Whether the lines along the focused pane and the ring of control mode take the
# session's colour; off, they stand out by contrast alone.
#active-pane-color = true
# Whether a new window says when sessions are detached, offering to list them.
#detached-hint = true
# Whether a middle click on a session's tab detaches the session.
#middle-click-detach = false

# Split presets lay out a tab: one with a single pane keeps its program in the pane
# with `keep`, or the first without a command. A tab with several panes, or a layout
# with a command in every pane, opens a new tab. A pane's name can be used twice. In
# `layout`, | is side by side, / is one under another, and a percent is a size. They
# are in the terminal's menu and the main menu, and with caret --preset NAME. Each is
# a file in the presets directory beside this one, such as presets/dev.toml:
# layout = "editor 60% | (logs / shell)"
# shortcut = "Ctrl+Alt+P"
# [panes.editor]
# command = "nvim"
# directory = "~/src/app"
# [panes.shell]
# keep = true

# Profiles are settings of their own for the windows opened with them, from the
# main menu or with caret --profile NAME. Each is a table of the settings above,
# such as:
# [profiles.work]
# font = "Adwaita Mono 13"
# custom-command = "ssh work"

# The keys of each action: a key such as "Ctrl+Shift+T", a list of them, or []
# for none.
#[keys]
"##;

pub(super) fn starter() -> String {
    let mut text = STARTER.to_owned();
    for (name, keys) in shortcuts::defaults() {
        let keys: Vec<String> = keys.iter().map(|key| format!("\"{key}\"")).collect();
        let keys = match keys.as_slice() {
            [key] => key.clone(),
            keys => format!("[{}]", keys.join(", ")),
        };
        let _ = writeln!(text, "#{name} = {keys}");
    }
    text
}

/// Every top-level setting key written by Caret's Preferences UI.
const SETTING_KEYS: &[&str] = &[
    "font",
    "font-features",
    "ligatures",
    "color-scheme",
    "light-scheme",
    "dark-scheme",
    "opacity",
    "cursor-shape",
    "scrollback-lines",
    "custom-command",
    "scroll-on-output",
    "scroll-on-keystroke",
    "scroll-under-pointer",
    "scroll-speed",
    "smooth-scroll",
    "scroll-bars",
    "program-clipboard",
    "program-notifications",
    "audible-bell",
    "close-detaches",
    "title-bar",
    "session-click",
    "session-list-click",
    "session-colors",
    "rounded-pane-ring",
    "pane-line-width",
    "active-pane-color",
    "detached-hint",
    "middle-click-detach",
];

pub(super) fn write_in_at(
    path: &Path,
    profile: Option<&str>,
    key: &str,
    value: impl Into<Value>,
) -> bool {
    let value = toml_edit::value(value);
    edit_at(path, |document| match profile {
        None => {
            document[key] = value;
            true
        }
        Some(name) => {
            if !document.contains_key("profiles") {
                let mut profiles = Table::new();
                profiles.set_implicit(true);
                document["profiles"] = Item::Table(profiles);
            }
            let Some(profiles) = document["profiles"].as_table_like_mut() else {
                tracing::warn!("{}: `profiles` is not a table", path.display());
                return false;
            };
            if !profiles.contains_key(name) {
                profiles.insert(name, Item::Table(Table::new()));
            }
            let Some(table) = profiles.get_mut(name).and_then(Item::as_table_like_mut) else {
                tracing::warn!("{}: `profiles.{name}` is not a table", path.display());
                return false;
            };
            table.insert(key, value);
            true
        }
    })
}

pub(super) fn remove_in_at(path: &Path, profile: Option<&str>, key: &str) -> bool {
    edit_at(path, |document| match profile {
        None => {
            document.remove(key);
            true
        }
        Some(name) => match profile_table_for_edit(document, path, name) {
            Ok(Some(table)) => {
                table.remove(key);
                true
            }
            Ok(None) => true,
            Err(()) => false,
        },
    })
}

pub(super) fn reset_settings_at(path: &Path, profile: Option<&str>) -> bool {
    edit_at(path, |document| match profile {
        None => {
            for key in SETTING_KEYS {
                document.remove(key);
            }
            true
        }
        Some(name) => match profile_table_for_edit(document, path, name) {
            Ok(Some(table)) => {
                for key in SETTING_KEYS {
                    table.remove(key);
                }
                true
            }
            Ok(None) => true,
            Err(()) => false,
        },
    })
}

fn profile_table_for_edit<'a>(
    document: &'a mut DocumentMut,
    path: &Path,
    name: &str,
) -> Result<Option<&'a mut dyn TableLike>, ()> {
    let Some(profiles_item) = document.get_mut("profiles") else {
        return Ok(None);
    };
    let Some(profiles) = profiles_item.as_table_like_mut() else {
        tracing::warn!("{}: `profiles` is not a table", path.display());
        return Err(());
    };
    let Some(profile_item) = profiles.get_mut(name) else {
        return Ok(None);
    };
    let Some(table) = profile_item.as_table_like_mut() else {
        tracing::warn!("{}: `profiles.{name}` is not a table", path.display());
        return Err(());
    };
    Ok(Some(table))
}

pub(super) fn available_schemes_in(directory: &Path) -> Vec<String> {
    let mut names = vec![palette::OWN.to_owned()];
    let Ok(entries) = std::fs::read_dir(directory) else {
        return names;
    };
    let mut extra: Vec<String> = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|file| file.extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|file| {
            let stem = file.file_stem()?.to_str()?;
            (stem != palette::OWN && valid_preset_name(stem)).then(|| stem.to_owned())
        })
        .collect();
    extra.sort();
    extra.dedup();
    names.extend(extra);
    names
}

pub(super) fn write_preset(
    directory: &Path,
    name: &str,
    layout: &str,
    panes: &[SavedPane],
) -> bool {
    if !valid_preset_name(name) {
        return false;
    }
    let file = directory.join(format!("{name}.toml"));
    if file.exists() {
        tracing::warn!("not writing {}: it is there already", file.display());
        return false;
    }
    // Written beside it and renamed to it, so that no reader sees half a file.
    let written = directory.join(format!("{name}.toml.new"));
    let saved = std::fs::create_dir_all(directory)
        .and_then(|()| std::fs::write(&written, preset_text(layout, panes)))
        .and_then(|()| std::fs::rename(&written, &file));
    if let Err(error) = saved {
        tracing::warn!("writing {}: {error}", file.display());
        return false;
    }
    true
}

fn preset_text(layout: &str, panes: &[SavedPane]) -> String {
    let mut document = DocumentMut::new();
    document["layout"] = toml_edit::value(layout);
    let mut tables = Table::new();
    tables.set_implicit(true);
    for pane in panes {
        let mut table = Table::new();
        if let Some(command) = &pane.command {
            table["command"] = toml_edit::value(command);
        }
        if let Some(directory) = &pane.directory {
            table["directory"] = toml_edit::value(directory);
        }
        if pane.keep {
            table["keep"] = toml_edit::value(true);
        }
        if !table.is_empty() {
            tables[&pane.name] = Item::Table(table);
        }
    }
    if !tables.is_empty() {
        document["panes"] = Item::Table(tables);
    }
    document.to_string()
}

/// Changes `path` with `change`, keeping the rest of the file as it is; whether it was
/// changed.
fn edit_at(path: &Path, change: impl FnOnce(&mut DocumentMut) -> bool) -> bool {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => {
            tracing::warn!("reading {}: {error}", path.display());
            return false;
        }
    };
    let mut document = match text.parse::<DocumentMut>() {
        Ok(document) => document,
        Err(error) => {
            tracing::warn!("not changing {}: {error}", path.display());
            return false;
        }
    };
    if !change(&mut document) {
        return false;
    }
    // Written beside it and renamed over it, so that no reader sees half a file.
    let written = path.with_extension("toml.new");
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&written, document.to_string()))
        .and_then(|()| std::fs::rename(&written, path));
    if let Err(error) = saved {
        tracing::warn!("writing {}: {error}", path.display());
        return false;
    }
    true
}
