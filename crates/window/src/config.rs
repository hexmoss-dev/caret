//! The settings in `config.toml` and the split presets in `presets/`, in Caret's directory
//! of the user's configuration.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, OwnedFd};
use std::path::{Path, PathBuf};

use caret_protocol::CursorShape;
use harfrust::Feature;
use rustix::fs::inotify;
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use crate::palette;
use crate::presets::{Preset, PresetError, SavedPane};
use crate::shortcuts::{self, Action, Shortcut};

/// The directory of split presets, a file for each, beside `config.toml`.
/// As wide as the gap between two panes.
const MOST_PANE_LINE_WIDTH: u32 = 12;

const PRESETS: &str = "presets";

/// The font size when neither the settings nor the desktop name one.
const POINTS: f32 = 11.0;

/// The terminal's font as the settings and the desktop choose it.
#[derive(Debug, Clone, PartialEq)]
pub struct FontChoice {
    /// None for the family Caret picks.
    pub family: Option<String>,
    pub points: f32,
    pub features: Vec<Feature>,
    pub ligatures: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    /// As the desktop prefers.
    System,
    Light,
    Dark,
}

/// When a pane shows its scroll bar, which only one with history to scroll has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollBars {
    Hidden,
    Visible,
    /// While the pointer is on the bar, at the pane's right edge.
    Hover,
}

/// What a click on a session's tab does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionClick {
    /// Shows the session's last tab, or lists its tabs if it is shown already.
    Switch,
    /// Lists its tabs.
    Popup,
}

/// What a click on a session in the Sessions list does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionListClick {
    /// Adds it to the window and shows it.
    Add,
    /// Shows it in place of the shown session, which stays running.
    Replace,
}

#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a separate setting, on or off"
)]
pub struct Config {
    /// The terminal's font family and size; none for the desktop's.
    pub font: Option<String>,
    pub font_size: Option<f32>,
    /// OpenType features of the font turned on or off.
    pub font_features: Vec<Feature>,
    /// Symbols the font joins, such as `->` and `!=`, are drawn joined.
    pub ligatures: bool,
    pub color_scheme: ColorScheme,
    /// The names of the colour schemes of the light and the dark style.
    pub light_scheme: String,
    pub dark_scheme: String,
    /// How opaque the terminal's background is, from 0 to 1.
    pub opacity: f32,
    pub cursor_shape: CursorShape,
    pub scrollback_lines: u32,
    /// Run in new tabs instead of the shell; empty for the shell.
    pub custom_command: String,
    pub scroll_on_output: bool,
    pub scroll_on_keystroke: bool,
    pub scroll_under_pointer: bool,
    /// What the wheel and the touchpad scroll by is multiplied by this.
    pub scroll_speed: f64,
    /// The history moves by less than a row at a time.
    pub smooth_scroll: bool,
    pub scroll_bars: ScrollBars,
    /// Programs may set the clipboard, and show notifications while out of sight.
    pub program_clipboard: bool,
    pub program_notifications: bool,
    /// The bell a program rings makes a sound.
    pub audible_bell: bool,
    /// Closing a window leaves its programs running, to attach to again.
    pub close_detaches: bool,
    pub title_bar: bool,
    /// What a click on a session's tab does, while a window shows several.
    pub session_click: SessionClick,
    pub session_list_click: SessionListClick,
    /// Each session has a colour of its own, on its tab and around the panes.
    pub session_colors: bool,
    /// The ring around the focused pane in control mode has rounded corners.
    pub rounded_pane_ring: bool,
    /// The lines between panes, in logical pixels.
    pub pane_line_width: u32,
    /// The focused pane is marked in the session's colour, rather than by contrast alone.
    pub active_pane_color: bool,
    /// A new window says when sessions are detached.
    pub detached_hint: bool,
    /// A middle click on a session's tab detaches the session.
    pub middle_click_detach: bool,
    /// The keys of the actions bound to others than Caret's.
    pub keys: HashMap<Action, Vec<Shortcut>>,
    /// The names of the profiles, sets of settings windows may be opened with, in the
    /// file's order.
    pub profiles: Vec<String>,
    /// The layouts the window offers, in the file's order; those wrong are left out.
    pub presets: Vec<Preset>,
    /// The name of each preset that is wrong, and why.
    pub wrong_presets: Vec<(String, String)>,
    /// `config.toml` was there when these settings were read.
    pub found: bool,
    /// Why `config.toml` could not be read, leaving the settings as they were.
    pub unreadable: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font: None,
            font_size: None,
            font_features: Vec::new(),
            ligatures: true,
            color_scheme: ColorScheme::System,
            light_scheme: palette::OWN.to_owned(),
            dark_scheme: palette::OWN.to_owned(),
            opacity: 1.0,
            cursor_shape: CursorShape::Block,
            scrollback_lines: 10_000,
            custom_command: String::new(),
            scroll_on_output: false,
            scroll_on_keystroke: true,
            scroll_under_pointer: true,
            scroll_speed: 1.0,
            smooth_scroll: false,
            scroll_bars: ScrollBars::Hover,
            program_clipboard: true,
            program_notifications: true,
            audible_bell: true,
            close_detaches: false,
            title_bar: true,
            session_click: SessionClick::Switch,
            session_list_click: SessionListClick::Add,
            session_colors: true,
            rounded_pane_ring: true,
            pane_line_width: 1,
            active_pane_color: true,
            detached_hint: true,
            middle_click_detach: false,
            keys: HashMap::new(),
            profiles: Vec::new(),
            presets: Vec::new(),
            wrong_presets: Vec::new(),
            found: false,
            unreadable: None,
        }
    }
}

impl Config {
    /// The settings in `config.toml`, those of `profile` over the rest, defaults for
    /// those it lacks or gets wrong, and all defaults when there is no such file.
    pub fn load(profile: Option<&str>) -> Self {
        let Some(path) = path() else {
            return Self::default();
        };
        let mut config = match std::fs::read_to_string(&path) {
            Ok(text) => Self {
                found: true,
                ..Self::parse(&path, &text, profile)
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                tracing::warn!("reading {}: {error}", path.display());
                Self {
                    found: true,
                    unreadable: Some(error.to_string()),
                    ..Self::default()
                }
            }
        };
        if let Some(directory) = presets_directory() {
            config.read_presets(&directory);
        }
        config
    }

    /// What a window using these settings goes on with once the files read as `loaded`. A
    /// `config.toml` that cannot be read changes nothing but the presets, nor does one that
    /// has gone: some editors move it away for a moment as they save it.
    pub fn reloaded(&self, loaded: Self) -> Self {
        if loaded.unreadable.is_some() || (self.found && !loaded.found) {
            Self {
                presets: loaded.presets,
                wrong_presets: loaded.wrong_presets,
                unreadable: loaded.unreadable,
                ..self.clone()
            }
        } else {
            loaded
        }
    }

    /// The settings in `text`, read from `path`, with those of `profile` over the rest;
    /// each one missing or wrong, warned of, keeps its default.
    fn parse(path: &Path, text: &str, profile: Option<&str>) -> Self {
        let mut config = Self::default();
        let document = match text.parse::<DocumentMut>() {
            Ok(document) => document,
            Err(error) => {
                tracing::warn!("{}: {error}", path.display());
                config.unreadable = Some(problem(text, &error));
                return config;
            }
        };
        let profiles = document.get("profiles").and_then(Item::as_table_like);
        if let Some(profiles) = profiles {
            config.profiles = profiles.iter().map(|(name, _)| name.to_owned()).collect();
        } else if document.contains_key("profiles") {
            tracing::warn!("{}: `profiles` is not a table", path.display());
        }
        config.take(path, "", document.as_table());
        let Some(profile) = profile else {
            return config;
        };
        if let Some(settings) = profiles.and_then(|profiles| profiles.get(profile)?.as_table_like())
        {
            config.take(path, &format!("profiles.{profile}."), settings);
        } else {
            tracing::warn!("{}: there is no profile `{profile}`", path.display());
        }
        config
    }

    /// Takes the settings in `table` of the file at `path`, whose keys start with
    /// `prefix` there.
    fn take(&mut self, path: &Path, prefix: &str, table: &dyn TableLike) {
        for (key, item) in table.iter() {
            match key {
                "keys" => self.bind(path, prefix, item),
                // Read apart, by `parse`.
                "profiles" if prefix.is_empty() => {}
                _ => {
                    if let Err(expected) = self.set(key, item) {
                        tracing::warn!("{}: `{prefix}{key}` is not {expected}", path.display());
                    }
                }
            }
        }
    }

    /// Takes the valid presets among the files in `directory`, in the order of their names,
    /// warning of each of the others.
    fn read_presets(&mut self, directory: &Path) {
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(error) => {
                tracing::warn!("reading {}: {error}", directory.display());
                return;
            }
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|file| {
                file.extension()
                    .is_some_and(|extension| extension == "toml")
            })
            .collect();
        files.sort();
        for file in files {
            let Some(name) = file
                .file_stem()
                .and_then(OsStr::to_str)
                .filter(|name| valid_preset_name(name))
            else {
                tracing::warn!("{}: not a name for a preset", file.display());
                continue;
            };
            match read_preset(name, &file) {
                Ok(preset) => self.presets.push(preset),
                Err(why) => {
                    tracing::warn!("{}: {why}", file.display());
                    self.wrong_presets.push((name.to_owned(), why.to_string()));
                }
            }
        }
    }

    /// Binds the actions in the `[keys]` table `item` of the file at `path` to the keys
    /// it gives them, a key or a list of them; an empty list leaves an action unbound.
    fn bind(&mut self, path: &Path, prefix: &str, item: &Item) {
        let Some(table) = item.as_table_like() else {
            tracing::warn!("{}: `{prefix}keys` is not a table", path.display());
            return;
        };
        for (name, keys) in table.iter() {
            let Some(action) = Action::named(name) else {
                tracing::warn!("{}: `{prefix}keys.{name}` is not an action", path.display());
                continue;
            };
            let written: Option<Vec<&str>> = match keys.as_value() {
                Some(Value::String(key)) => Some(vec![key.value().as_str()]),
                Some(Value::Array(keys)) => keys.iter().map(Value::as_str).collect(),
                _ => None,
            };
            let shortcuts: Option<Vec<Shortcut>> =
                written.and_then(|keys| keys.into_iter().map(Shortcut::parse).collect());
            if let Some(shortcuts) = shortcuts {
                self.keys.insert(action, shortcuts);
            } else {
                tracing::warn!(
                    "{}: `{prefix}keys.{name}` is not a key such as \"Ctrl+Shift+T\" or a list of them",
                    path.display()
                );
            }
        }
    }

    /// Sets setting `key` to `item`, or says what it should have been.
    fn set(&mut self, key: &str, item: &Item) -> Result<(), &'static str> {
        let boolean = || item.as_bool().ok_or("true or false");
        match key {
            "font" => {
                let text = item.as_str().ok_or("a font name and size")?;
                (self.font, self.font_size) = font(text);
            }
            "font-features" => {
                self.font_features = item
                    .as_str()
                    .and_then(features)
                    .ok_or("OpenType features such as \"zero, ss01, calt=0\"")?;
            }
            "ligatures" => self.ligatures = boolean()?,
            "color-scheme" => {
                self.color_scheme = match item.as_str() {
                    Some("system") => ColorScheme::System,
                    Some("light") => ColorScheme::Light,
                    Some("dark") => ColorScheme::Dark,
                    _ => return Err("\"system\", \"light\" or \"dark\""),
                };
            }
            "light-scheme" | "dark-scheme" => {
                let name = item.as_str().ok_or("the name of a colour scheme")?;
                let scheme = if key == "light-scheme" {
                    &mut self.light_scheme
                } else {
                    &mut self.dark_scheme
                };
                name.clone_into(scheme);
            }
            "opacity" => {
                self.opacity = item
                    .as_float()
                    .or_else(|| item.as_integer().map(|opacity| opacity as f64))
                    .filter(|opacity| (0.0..=1.0).contains(opacity))
                    .ok_or("a number from 0 to 1")? as f32;
            }
            "cursor-shape" => {
                self.cursor_shape = match item.as_str() {
                    Some("block") => CursorShape::Block,
                    Some("underline") => CursorShape::Underline,
                    Some("beam") => CursorShape::Beam,
                    _ => return Err("\"block\", \"underline\" or \"beam\""),
                };
            }
            "scrollback-lines" => {
                self.scrollback_lines = item
                    .as_integer()
                    .and_then(|lines| u32::try_from(lines).ok())
                    .ok_or("a number of lines")?;
            }
            "custom-command" => {
                item.as_str()
                    .ok_or("a command line")?
                    .clone_into(&mut self.custom_command);
            }
            "scroll-on-output" => self.scroll_on_output = boolean()?,
            "scroll-on-keystroke" => self.scroll_on_keystroke = boolean()?,
            "scroll-under-pointer" => self.scroll_under_pointer = boolean()?,
            "smooth-scroll" => self.smooth_scroll = boolean()?,
            "scroll-bars" => self.scroll_bars = scroll_bars(item)?,
            "scroll-speed" => self.scroll_speed = scroll_speed(item)?,
            "program-clipboard" => self.program_clipboard = boolean()?,
            "program-notifications" => self.program_notifications = boolean()?,
            "audible-bell" => self.audible_bell = boolean()?,
            "close-detaches" => self.close_detaches = boolean()?,
            "title-bar" => self.title_bar = boolean()?,
            // Settings of earlier versions, read so that a file naming them is no error:
            // the window draws its frame itself, and a session's list has no pictures.
            "server-side-decorations" | "tab-previews" => {
                boolean()?;
            }
            "session-list-click" => {
                self.session_list_click = match item.as_str() {
                    Some("add") => SessionListClick::Add,
                    Some("replace") => SessionListClick::Replace,
                    _ => return Err("\"add\" or \"replace\""),
                };
            }
            "session-click" => {
                self.session_click = match item.as_str() {
                    Some("switch") => SessionClick::Switch,
                    Some("popup") => SessionClick::Popup,
                    _ => return Err("\"switch\" or \"popup\""),
                };
            }
            "session-colors" => self.session_colors = boolean()?,
            "rounded-pane-ring" => self.rounded_pane_ring = boolean()?,
            "pane-line-width" => {
                self.pane_line_width = item
                    .as_integer()
                    .and_then(|width| u32::try_from(width).ok())
                    .filter(|width| (1..=MOST_PANE_LINE_WIDTH).contains(width))
                    .ok_or("a number of pixels from 1 to 12")?;
            }
            "active-pane-color" => self.active_pane_color = boolean()?,
            "detached-hint" => self.detached_hint = boolean()?,
            "middle-click-detach" => self.middle_click_detach = boolean()?,
            _ => return Err("a setting Caret knows"),
        }
        Ok(())
    }

    /// The terminal's font: the family and size the settings name, else those of
    /// `desktop`'s monospace font, as `"Family Size"`. Without a family, Caret picks one.
    pub fn font_for(&self, desktop: Option<&str>) -> FontChoice {
        let (family, size) = desktop.map(font).unwrap_or_default();
        FontChoice {
            family: self.font.clone().or(family),
            points: self.font_size.or(size).unwrap_or(POINTS),
            features: self.font_features.clone(),
            ligatures: self.ligatures,
        }
    }

    /// Whether the window is dark, given whether `desktop` prefers dark styles.
    pub fn dark(&self, desktop: bool) -> bool {
        match self.color_scheme {
            ColorScheme::System => desktop,
            ColorScheme::Light => false,
            ColorScheme::Dark => true,
        }
    }

    /// The custom command split into its words; none for the shell. A line that does
    /// not split is run whole, so that the tab says it failed.
    pub fn argv(&self) -> Vec<String> {
        let line = self.custom_command.trim();
        if line.is_empty() {
            return Vec::new();
        }
        shlex::split(line).unwrap_or_else(|| vec![line.to_owned()])
    }
}

#[derive(Debug, thiserror::Error)]
enum PresetLoadError {
    #[error(transparent)]
    Read(#[from] std::io::Error),
    #[error("{0}")]
    Toml(String),
    #[error(transparent)]
    Preset(#[from] PresetError),
}

/// The preset `name` in `file`, or what is wrong with it.
fn read_preset(name: &str, file: &Path) -> Result<Preset, PresetLoadError> {
    let text = std::fs::read_to_string(file)?;
    let document = text
        .parse::<DocumentMut>()
        .map_err(|error| PresetLoadError::Toml(problem(&text, &error)))?;
    Ok(Preset::read(name, document.as_table())?)
}

/// What is wrong with the TOML `text`, and on which line, in one line.
fn problem(text: &str, error: &toml_edit::TomlError) -> String {
    let message = error.message().trim();
    match error.span() {
        Some(span) => {
            let line = text[..span.start].matches('\n').count() + 1;
            format!("line {line}: {message}")
        }
        None => message.to_owned(),
    }
}

/// `config.toml` in Caret's configuration directory.
pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|base| Path::new(base).is_absolute())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".config")))?;
    Some(base.join("caret").join("config.toml"))
}

/// The directory of split presets.
fn presets_directory() -> Option<PathBuf> {
    Some(path()?.parent()?.join(PRESETS))
}

/// Whether a preset can be called `name`, which names its file.
pub fn valid_preset_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\0'])
}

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

/// The path of `config.toml`, made as [`STARTER`] if it is missing, to open to edit.
pub fn editable() -> Option<PathBuf> {
    let path = path()?;
    if !path.exists() {
        let made = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, starter()));
        if let Err(error) = made {
            tracing::warn!("writing {}: {error}", path.display());
            return None;
        }
    }
    Some(path)
}

fn starter() -> String {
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

/// Sets `key` to `value` in `config.toml` (globally or under `[profiles.<profile>]`),
/// keeping the rest of the file intact.
pub fn write_in(profile: Option<&str>, key: &str, value: impl Into<Value>) -> bool {
    let Some(path) = path() else {
        return false;
    };
    write_in_at(&path, profile, key, value)
}

fn write_in_at(path: &Path, profile: Option<&str>, key: &str, value: impl Into<Value>) -> bool {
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

/// Removes `key` from `config.toml` (globally or under `[profiles.<profile>]`) so it falls
/// back to its default.
pub fn remove_in(profile: Option<&str>, key: &str) -> bool {
    let Some(path) = path() else {
        return false;
    };
    remove_in_at(&path, profile, key)
}

fn remove_in_at(path: &Path, profile: Option<&str>, key: &str) -> bool {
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

/// Removes all Caret setting keys from `config.toml` (globally or for `profile`), keeping
/// `[keys]`, other `[profiles]`, and comments intact.
pub fn reset_settings(profile: Option<&str>) -> bool {
    let Some(path) = path() else {
        return false;
    };
    reset_settings_at(&path, profile)
}

fn reset_settings_at(path: &Path, profile: Option<&str>) -> bool {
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

/// Formats a font point size without a trailing `.0` for whole numbers.
pub fn format_points(points: f32) -> String {
    if (points - points.round()).abs() < 0.01 {
        format!("{:.0}", points.round())
    } else {
        format!("{points:.1}")
    }
}

/// Formats an optional font family and size as Caret's `font` setting string.
pub fn format_font(family: Option<&str>, size: Option<f32>) -> String {
    let size = size.map(format_points);
    match (family.filter(|f| !f.trim().is_empty()), size) {
        (Some(family), Some(size)) => format!("{} {size}", family.trim()),
        (Some(family), None) => family.trim().to_owned(),
        (None, Some(size)) => size,
        (None, None) => String::new(),
    }
}

/// Formats parsed OpenType features back into Caret's `font-features` string syntax.
pub fn format_features(features: &[Feature]) -> String {
    features
        .iter()
        .map(|feature| {
            if feature.value == 1 {
                feature.tag.to_string()
            } else {
                format!("{}={}", feature.tag, feature.value)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Parses OpenType features from `text`, returning `None` if any token is invalid.
pub fn parse_features(text: &str) -> Option<Vec<Feature>> {
    features(text)
}

/// Parses `"Family Size"` into `(family, size)` the same way `config.toml` does.
pub fn parse_font(text: &str) -> (Option<String>, Option<f32>) {
    font(text)
}

/// Available colour schemes: Caret's built-in `"caret"` followed by sorted `.toml` scheme
/// files in `~/.config/caret/schemes/`.
pub fn available_schemes() -> Vec<String> {
    let Some(directory) = path().and_then(|path| Some(path.parent()?.join("schemes"))) else {
        return vec![palette::OWN.to_owned()];
    };
    available_schemes_in(&directory)
}

fn available_schemes_in(directory: &Path) -> Vec<String> {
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

/// Writes the preset `name` to its file; whether it is there now. One already there stays.
pub fn add_preset(name: &str, layout: &str, panes: &[SavedPane]) -> bool {
    presets_directory().is_some_and(|directory| write_preset(&directory, name, layout, panes))
}

fn write_preset(directory: &Path, name: &str, layout: &str, panes: &[SavedPane]) -> bool {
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

/// The file of the colour scheme `name`.
pub fn scheme_path(name: &str) -> Option<PathBuf> {
    Some(
        path()?
            .parent()?
            .join("schemes")
            .join(format!("{name}.toml")),
    )
}

/// Watches the directory `config.toml` is in and those of colour schemes and presets in it, made
/// if they are missing, so that changes to the files are seen however an editor saves
/// them.
pub fn watch() -> std::io::Result<OwnedFd> {
    let path = path().ok_or_else(|| std::io::Error::other("no home directory"))?;
    let directory = path.parent().unwrap_or(&path);
    let schemes = directory.join("schemes");
    let presets = directory.join(PRESETS);
    std::fs::create_dir_all(&schemes)?;
    std::fs::create_dir_all(&presets)?;
    let watch = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?;
    for directory in [directory, &schemes, &presets] {
        inotify::add_watch(
            &watch,
            directory,
            inotify::WatchFlags::CLOSE_WRITE
                | inotify::WatchFlags::MOVED_TO
                | inotify::WatchFlags::MOVED_FROM
                | inotify::WatchFlags::DELETE,
        )?;
    }
    Ok(watch)
}

/// Reads every event waiting on `watch`, saying whether one was about `config.toml`, a
/// colour scheme's file or a preset's.
pub fn changed(watch: impl AsFd) -> bool {
    let mut buffer = [MaybeUninit::uninit(); 4096];
    let mut events = inotify::Reader::new(watch, &mut buffer);
    let mut changed = false;
    loop {
        match events.next() {
            Ok(event) => {
                changed |= event
                    .file_name()
                    .is_some_and(|name| name.to_bytes().ends_with(b".toml"));
            }
            Err(rustix::io::Errno::AGAIN) => return changed,
            Err(error) => {
                tracing::warn!("watching the settings: {error}");
                return changed;
            }
        }
    }
}

/// The family and size a font such as `"Adwaita Mono 11"` names.
fn font(text: &str) -> (Option<String>, Option<f32>) {
    let text = text.trim();
    let size = |size: &str| size.parse::<f32>().ok().filter(|&size| size > 0.0);
    let (family, size) = match text.rsplit_once(' ') {
        Some((family, last)) => match size(last) {
            Some(size) => (family.trim(), Some(size)),
            None => (text, None),
        },
        None => match size(text) {
            Some(size) => ("", Some(size)),
            None => (text, None),
        },
    };
    let family = (!family.is_empty()).then(|| family.to_owned());
    (family, size)
}

/// The OpenType features a list such as `"zero, ss01, calt=0"` turns on or off; none if
/// one of them is not a feature.
fn features(text: &str) -> Option<Vec<Feature>> {
    text.split(',')
        .map(str::trim)
        .filter(|feature| !feature.is_empty())
        .map(|feature| feature.parse().ok())
        .collect()
}

fn scroll_bars(item: &Item) -> Result<ScrollBars, &'static str> {
    match item.as_str() {
        Some("hidden") => Ok(ScrollBars::Hidden),
        Some("visible") => Ok(ScrollBars::Visible),
        Some("hover") => Ok(ScrollBars::Hover),
        _ => Err("\"hidden\", \"visible\" or \"hover\""),
    }
}

fn scroll_speed(item: &Item) -> Result<f64, &'static str> {
    item.as_float()
        .or_else(|| item.as_integer().map(|speed| speed as f64))
        .filter(|speed| (0.1..=10.0).contains(speed))
        .ok_or("a number from 0.1 to 10")
}

#[cfg(test)]
mod tests;
