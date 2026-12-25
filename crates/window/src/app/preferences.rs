//! Preferences dialog: native settings covering every key in `config.toml`,
//! updating the window live and persisting changes back to `config.toml` via `toml_edit`.

mod view;

use caret_protocol::CursorShape;

use super::App;
use super::confirm::{Confirm, Dialog};
use super::view::Message;
use crate::config::{self, ColorScheme, Config, ScrollBars, SessionClick, SessionListClick};
use crate::fonts::Fonts;
use crate::palette::Palette;
use crate::tr;

/// State of the open Preferences dialog.
#[derive(Debug, Clone)]
pub struct PreferencesState {
    pub search: String,
    pub font_search: String,
    pub font_families: Vec<String>,
    pub schemes: Vec<String>,
    pub light_palette: Palette,
    pub dark_palette: Palette,
    pub font_features_text: String,
    pub font_features_error: Option<String>,
    pub custom_command_text: String,
    pub custom_command_error: Option<String>,
    /// When the window runs under `--profile`, whether edits target that profile or global settings.
    pub edit_profile: bool,
}

/// User actions emitted by controls inside the Preferences dialog.
#[derive(Debug, Clone)]
pub enum PrefMsg {
    Search(String),
    FontSearch(String),
    FontSearchClear,
    ToggleTarget,
    ColorScheme(usize),
    LightScheme(usize),
    DarkScheme(usize),
    Opacity(f32, bool),
    TitleBar(bool),
    FontFamily(usize),
    FontSize(f64),
    ResetFontSize,
    Ligatures(bool),
    FontFeatures(String),
    CursorShape(usize),
    ScrollbackLines(f64),
    ScrollBars(usize),
    SmoothScroll(bool),
    ScrollSpeed(f64),
    ScrollOnKeystroke(bool),
    ScrollOnOutput(bool),
    ScrollUnderPointer(bool),
    CustomCommand(String),
    AudibleBell(bool),
    ProgramNotifications(bool),
    ProgramClipboard(bool),
    CloseDetaches(bool),
    DetachedHint(bool),
    SessionClick(usize),
    SessionListClick(usize),
    MiddleClickDetach(bool),
    SessionColors(bool),
    PaneLineWidth(f64),
    ActivePaneColor(bool),
    RoundedPaneRing(bool),
    OpenConfigFile,
    ResetSettings,
}

fn pref(msg: PrefMsg) -> Message {
    Message::Pref(Box::new(msg))
}

impl App {
    /// Opens the native Preferences dialog.
    pub(super) fn open_preferences(&mut self) {
        self.open_preferences_with_target(None);
    }

    pub(super) fn open_preferences_with_target(&mut self, edit_profile: Option<bool>) {
        self.close_menu();
        self.chrome.sessions = None;
        self.chrome.shortcut_list = false;
        self.chrome.about = false;
        let schemes = merged_schemes(&self.config);
        self.chrome.preferences = Some(PreferencesState {
            search: String::new(),
            font_search: String::new(),
            font_families: merged_font_families(&self.fonts, &self.config),
            schemes,
            light_palette: self.palette_for(&self.config.light_scheme, false),
            dark_palette: self.palette_for(&self.config.dark_scheme, true),
            font_features_text: config::format_features(&self.config.font_features),
            font_features_error: None,
            custom_command_text: self.config.custom_command.clone(),
            custom_command_error: None,
            edit_profile: self.profile.is_some() && edit_profile.unwrap_or(true),
        });
        self.changed();
    }

    /// Closes the Preferences dialog and returns keyboard focus to the terminal.
    pub(super) fn close_preferences(&mut self) {
        if self.chrome.preferences.take().is_some() {
            self.changed();
            self.focus_terminal_if_clear();
        }
    }

    /// Refreshes cached palette previews when session accent, surface tint, or schemes change.
    pub(super) fn refresh_preference_palettes(&mut self) {
        if self.chrome.preferences.is_none() {
            return;
        }
        let light_palette = self.palette_for(&self.config.light_scheme, false);
        let dark_palette = self.palette_for(&self.config.dark_scheme, true);
        if let Some(prefs) = &mut self.chrome.preferences {
            prefs.light_palette = light_palette;
            prefs.dark_palette = dark_palette;
        }
    }

    /// Syncs draft text fields and discovered schemes when `config.toml` reloads externally.
    pub(super) fn sync_preferences_from_config(&mut self) {
        let schemes = merged_schemes(&self.config);
        let font_families = merged_font_families(&self.fonts, &self.config);
        let light_palette = self.palette_for(&self.config.light_scheme, false);
        let dark_palette = self.palette_for(&self.config.dark_scheme, true);
        let features = config::format_features(&self.config.font_features);
        let command = self.config.custom_command.clone();
        if let Some(prefs) = &mut self.chrome.preferences {
            prefs.schemes = schemes;
            prefs.font_families = font_families;
            prefs.light_palette = light_palette;
            prefs.dark_palette = dark_palette;
            if prefs.font_features_error.is_none()
                && config::parse_features(&prefs.font_features_text).as_deref()
                    != Some(self.config.font_features.as_slice())
            {
                prefs.font_features_text = features;
            }
            if prefs.custom_command_error.is_none()
                && prefs.custom_command_text.trim() != command.trim()
            {
                prefs.custom_command_text = command;
            }
        }
    }

    fn editing_profile(&self) -> bool {
        self.chrome
            .preferences
            .as_ref()
            .is_some_and(|prefs| prefs.edit_profile)
    }

    /// Target profile for writes from Preferences (`None` for global `config.toml`).
    fn pref_target_profile(&self) -> Option<String> {
        self.editing_profile()
            .then(|| self.profile.clone())
            .flatten()
    }

    fn persist_setting(&mut self, key: &str, value: impl Into<toml_edit::Value>) {
        if matches!(self.backend, super::Backend::Live(_)) {
            let profile = self.pref_target_profile();
            if !config::write_in(profile.as_deref(), key, value) {
                self.toast(tr!("settings-save-failed"));
            }
        }
    }

    fn remove_setting(&mut self, key: &str) {
        if matches!(self.backend, super::Backend::Live(_)) {
            let profile = self.pref_target_profile();
            if !config::remove_in(profile.as_deref(), key) {
                self.toast(tr!("settings-save-failed"));
            }
        }
    }

    /// Opens `config.toml` in the desktop's editor (creating the starter file if missing).
    pub(super) fn open_config_file(&mut self) {
        match config::editable() {
            Some(path) => self.ui.open_file(path),
            None => self.toast(tr!("config-file-create-failed")),
        }
    }

    /// Resets Caret settings to defaults for `target` (called after confirmation).
    pub(super) fn apply_reset_settings(&mut self, target: Option<&str>) {
        let live = matches!(self.backend, super::Backend::Live(_));
        if live && !config::reset_settings(target) {
            self.toast(tr!("settings-save-failed"));
            return;
        }
        let before = self.style();
        self.config = if live {
            let loaded = Config::load(self.profile.as_deref());
            self.config.reloaded(loaded)
        } else {
            Config {
                keys: self.config.keys.clone(),
                profiles: self.config.profiles.clone(),
                presets: self.config.presets.clone(),
                wrong_presets: self.config.wrong_presets.clone(),
                found: self.config.found,
                ..Config::default()
            }
        };
        let was_header = self.chrome.header_bar;
        self.chrome.header_bar = self.config.title_bar;
        self.restyle(&before);
        if self.chrome.header_bar != was_header {
            self.fit();
            self.dirty = true;
            self.draw();
        }
        self.sync_preferences_from_config();
        self.toast(tr!("settings-reset-done"));
    }

    pub(super) fn apply_pref(&mut self, msg: PrefMsg) {
        match msg {
            PrefMsg::Search(_)
            | PrefMsg::FontSearch(_)
            | PrefMsg::FontSearchClear
            | PrefMsg::ToggleTarget => self.apply_dialog_pref(msg),
            PrefMsg::ColorScheme(_)
            | PrefMsg::LightScheme(_)
            | PrefMsg::DarkScheme(_)
            | PrefMsg::Opacity(_, _)
            | PrefMsg::TitleBar(_)
            | PrefMsg::CursorShape(_) => self.apply_appearance_pref(&msg),
            PrefMsg::FontFamily(_)
            | PrefMsg::FontSize(_)
            | PrefMsg::ResetFontSize
            | PrefMsg::Ligatures(_)
            | PrefMsg::FontFeatures(_) => self.apply_font_pref(&msg),
            PrefMsg::ScrollbackLines(_)
            | PrefMsg::ScrollBars(_)
            | PrefMsg::SmoothScroll(_)
            | PrefMsg::ScrollSpeed(_)
            | PrefMsg::ScrollOnKeystroke(_)
            | PrefMsg::ScrollOnOutput(_)
            | PrefMsg::ScrollUnderPointer(_) => self.apply_scrolling_pref(&msg),
            PrefMsg::CustomCommand(_)
            | PrefMsg::AudibleBell(_)
            | PrefMsg::ProgramNotifications(_)
            | PrefMsg::ProgramClipboard(_) => self.apply_shell_pref(msg),
            PrefMsg::CloseDetaches(_)
            | PrefMsg::DetachedHint(_)
            | PrefMsg::SessionClick(_)
            | PrefMsg::SessionListClick(_)
            | PrefMsg::MiddleClickDetach(_)
            | PrefMsg::SessionColors(_) => self.apply_sessions_pref(&msg),
            PrefMsg::PaneLineWidth(_)
            | PrefMsg::ActivePaneColor(_)
            | PrefMsg::RoundedPaneRing(_) => self.apply_panes_pref(&msg),
            PrefMsg::OpenConfigFile => self.open_config_file(),
            PrefMsg::ResetSettings => self.confirm_reset_settings(),
        }
    }

    fn apply_dialog_pref(&mut self, msg: PrefMsg) {
        let Some(prefs) = &mut self.chrome.preferences else {
            return;
        };
        match msg {
            PrefMsg::Search(query) => {
                prefs.search = query;
                self.changed();
            }
            PrefMsg::FontSearch(query) => {
                prefs.font_search = query;
                self.changed();
            }
            PrefMsg::FontSearchClear if !prefs.font_search.is_empty() => {
                prefs.font_search.clear();
                self.changed();
            }
            PrefMsg::ToggleTarget if self.profile.is_some() => {
                prefs.edit_profile = !prefs.edit_profile;
                self.changed();
            }
            _ => {}
        }
    }

    fn apply_appearance_pref(&mut self, msg: &PrefMsg) {
        match *msg {
            PrefMsg::ColorScheme(index) => self.set_color_scheme(index),
            PrefMsg::LightScheme(index) => self.set_scheme(index, false),
            PrefMsg::DarkScheme(index) => self.set_scheme(index, true),
            PrefMsg::Opacity(value, held) => {
                let rounded = (f64::from(value.clamp(0.0, 1.0)) * 100.0).round() / 100.0;
                self.config.opacity = rounded as f32;
                if !held {
                    self.persist_setting("opacity", rounded);
                }
                self.changed();
            }
            PrefMsg::TitleBar(on) => self.set_title_bar(on),
            PrefMsg::CursorShape(index) => self.set_cursor_shape(index),
            _ => {}
        }
    }

    fn set_color_scheme(&mut self, index: usize) {
        let (scheme, value) = match index {
            1 => (ColorScheme::Light, "light"),
            2 => (ColorScheme::Dark, "dark"),
            _ => (ColorScheme::System, "system"),
        };
        let before = self.style();
        self.config.color_scheme = scheme;
        self.persist_setting("color-scheme", value);
        self.restyle(&before);
    }

    fn set_cursor_shape(&mut self, index: usize) {
        let (shape, name) = match index {
            1 => (CursorShape::Beam, "beam"),
            2 => (CursorShape::Underline, "underline"),
            _ => (CursorShape::Block, "block"),
        };
        let before = self.style();
        self.config.cursor_shape = shape;
        self.persist_setting("cursor-shape", name);
        self.restyle(&before);
    }

    fn set_scheme(&mut self, index: usize, dark: bool) {
        let Some(name) = self
            .chrome
            .preferences
            .as_ref()
            .and_then(|prefs| prefs.schemes.get(index))
            .cloned()
        else {
            return;
        };
        let before = self.style();
        if dark {
            self.config.dark_scheme.clone_from(&name);
            let resolved = self.palette_for(&name, true);
            if let Some(prefs) = &mut self.chrome.preferences {
                prefs.dark_palette = resolved;
            }
            self.persist_setting("dark-scheme", name);
        } else {
            self.config.light_scheme.clone_from(&name);
            let resolved = self.palette_for(&name, false);
            if let Some(prefs) = &mut self.chrome.preferences {
                prefs.light_palette = resolved;
            }
            self.persist_setting("light-scheme", name);
        }
        self.restyle(&before);
    }

    fn apply_font_pref(&mut self, msg: &PrefMsg) {
        match msg {
            PrefMsg::FontFamily(index) => {
                let family = (*index > 0).then(|| {
                    self.chrome
                        .preferences
                        .as_ref()
                        .and_then(|prefs| prefs.font_families.get(index - 1))
                        .cloned()
                });
                let before = self.style();
                self.config.font = family.flatten();
                self.persist_font();
                self.restyle(&before);
            }
            PrefMsg::FontSize(size) => {
                let clamped = (size.clamp(6.0, 48.0) * 2.0).round() as f32 / 2.0;
                let before = self.style();
                self.config.font_size = Some(clamped);
                self.persist_font();
                self.restyle(&before);
            }
            PrefMsg::ResetFontSize => {
                let before = self.style();
                self.config.font_size = None;
                self.persist_font();
                self.restyle(&before);
            }
            PrefMsg::Ligatures(on) => {
                let before = self.style();
                self.config.ligatures = *on;
                self.persist_setting("ligatures", *on);
                self.restyle(&before);
            }
            PrefMsg::FontFeatures(text) => self.set_font_features(text),
            _ => {}
        }
    }

    fn set_font_features(&mut self, text: &str) {
        let parsed = config::parse_features(text);
        if let Some(prefs) = &mut self.chrome.preferences {
            text.clone_into(&mut prefs.font_features_text);
            prefs.font_features_error = parsed.is_none().then(|| tr!("font-features-invalid"));
        }
        let Some(features) = parsed else {
            self.changed();
            return;
        };
        let before = self.style();
        self.config.font_features = features;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.remove_setting("font-features");
        } else {
            self.persist_setting("font-features", trimmed);
        }
        self.restyle(&before);
    }

    fn apply_scrolling_pref(&mut self, msg: &PrefMsg) {
        match *msg {
            PrefMsg::ScrollbackLines(lines) => {
                let lines = lines.clamp(0.0, 1_000_000.0).round() as u32;
                let before = self.style();
                self.config.scrollback_lines = lines;
                self.persist_setting("scrollback-lines", i64::from(lines));
                self.restyle(&before);
            }
            PrefMsg::ScrollBars(index) => self.set_scroll_bars(index),
            PrefMsg::SmoothScroll(on) => {
                self.config.smooth_scroll = on;
                self.persist_and_change("smooth-scroll", on);
            }
            PrefMsg::ScrollSpeed(speed) => {
                let speed = (speed.clamp(0.1, 10.0) * 10.0).round() / 10.0;
                self.config.scroll_speed = speed;
                self.persist_and_change("scroll-speed", speed);
            }
            PrefMsg::ScrollOnKeystroke(on) => {
                self.config.scroll_on_keystroke = on;
                self.persist_and_change("scroll-on-keystroke", on);
            }
            PrefMsg::ScrollOnOutput(on) => {
                let before = self.style();
                self.config.scroll_on_output = on;
                self.persist_setting("scroll-on-output", on);
                self.restyle(&before);
            }
            PrefMsg::ScrollUnderPointer(on) => {
                self.config.scroll_under_pointer = on;
                self.persist_and_change("scroll-under-pointer", on);
            }
            _ => {}
        }
    }

    fn set_scroll_bars(&mut self, index: usize) {
        let (mode, name) = match index {
            1 => (ScrollBars::Visible, "visible"),
            2 => (ScrollBars::Hidden, "hidden"),
            _ => (ScrollBars::Hover, "hover"),
        };
        self.config.scroll_bars = mode;
        self.persist_and_redraw("scroll-bars", name);
    }

    fn apply_shell_pref(&mut self, msg: PrefMsg) {
        match msg {
            PrefMsg::CustomCommand(text) => self.set_custom_command(text),
            PrefMsg::AudibleBell(on) => {
                self.config.audible_bell = on;
                self.persist_and_change("audible-bell", on);
            }
            PrefMsg::ProgramNotifications(on) => {
                self.config.program_notifications = on;
                self.persist_and_change("program-notifications", on);
            }
            PrefMsg::ProgramClipboard(on) => {
                let before = self.style();
                self.config.program_clipboard = on;
                self.persist_setting("program-clipboard", on);
                self.restyle(&before);
            }
            _ => {}
        }
    }

    fn set_custom_command(&mut self, text: String) {
        let trimmed = text.trim();
        let error = (!trimmed.is_empty() && shlex::split(trimmed).is_none())
            .then(|| tr!("custom-command-unclosed-quote"));
        if let Some(prefs) = &mut self.chrome.preferences {
            prefs.custom_command_text.clone_from(&text);
            prefs.custom_command_error.clone_from(&error);
        }
        if error.is_none() {
            if trimmed.is_empty() {
                self.config.custom_command.clear();
                self.remove_setting("custom-command");
            } else {
                self.config.custom_command.clone_from(&text);
                self.persist_setting("custom-command", text);
            }
        }
        self.changed();
    }

    fn apply_sessions_pref(&mut self, msg: &PrefMsg) {
        match *msg {
            PrefMsg::CloseDetaches(on) => {
                self.config.close_detaches = on;
                self.persist_and_change("close-detaches", on);
            }
            PrefMsg::DetachedHint(on) => {
                self.config.detached_hint = on;
                self.persist_and_change("detached-hint", on);
            }
            PrefMsg::SessionClick(index) => {
                let (mode, name) = if index == 1 {
                    (SessionClick::Popup, "popup")
                } else {
                    (SessionClick::Switch, "switch")
                };
                self.config.session_click = mode;
                self.persist_and_change("session-click", name);
            }
            PrefMsg::SessionListClick(index) => {
                let (mode, name) = if index == 1 {
                    (SessionListClick::Replace, "replace")
                } else {
                    (SessionListClick::Add, "add")
                };
                self.config.session_list_click = mode;
                self.persist_and_change("session-list-click", name);
            }
            PrefMsg::MiddleClickDetach(on) => {
                self.config.middle_click_detach = on;
                self.persist_and_change("middle-click-detach", on);
            }
            PrefMsg::SessionColors(on) => {
                self.config.session_colors = on;
                self.retitle();
                self.persist_and_redraw("session-colors", on);
            }
            _ => {}
        }
    }

    fn apply_panes_pref(&mut self, msg: &PrefMsg) {
        match *msg {
            PrefMsg::PaneLineWidth(width) => {
                let width = width.clamp(1.0, 12.0).round() as u32;
                self.config.pane_line_width = width;
                self.persist_and_redraw("pane-line-width", i64::from(width));
            }
            PrefMsg::ActivePaneColor(on) => {
                self.config.active_pane_color = on;
                self.persist_and_redraw("active-pane-color", on);
            }
            PrefMsg::RoundedPaneRing(on) => {
                self.config.rounded_pane_ring = on;
                self.persist_and_redraw("rounded-pane-ring", on);
            }
            _ => {}
        }
    }

    fn persist_and_change(&mut self, key: &str, value: impl Into<toml_edit::Value>) {
        self.persist_setting(key, value);
        self.changed();
    }

    fn persist_and_redraw(&mut self, key: &str, value: impl Into<toml_edit::Value>) {
        self.persist_setting(key, value);
        self.changed();
        self.dirty = true;
        self.draw();
    }

    fn confirm_reset_settings(&mut self) {
        let target = self.pref_target_profile();
        let edit_profile = self.editing_profile();
        let body = match &target {
            Some(name) => tr!("reset-profile-settings-body", profile = name),
            None => tr!("reset-all-settings-body"),
        };
        let dialog = Dialog::new(
            &tr!("reset-settings-heading"),
            &body,
            [&tr!("cancel"), &tr!("reset")],
        );
        self.return_to_preferences = Some(edit_profile);
        self.confirm(dialog, Confirm::ResetSettings(target));
    }

    pub(super) fn set_title_bar(&mut self, on: bool) {
        self.config.title_bar = on;
        let changed = self.chrome.header_bar != on;
        self.chrome.header_bar = on;
        self.persist_setting("title-bar", on);
        if changed {
            self.fit();
            self.dirty = true;
            self.draw();
        }
        self.changed();
    }

    fn persist_font(&mut self) {
        let formatted = config::format_font(self.config.font.as_deref(), self.config.font_size);
        if formatted.is_empty() {
            self.remove_setting("font");
        } else {
            self.persist_setting("font", formatted);
        }
    }
}

/// Discovered colour schemes plus any configured custom scheme names so the combo row
/// never hides the active value.
fn merged_schemes(config: &Config) -> Vec<String> {
    let mut schemes = config::available_schemes();
    for configured in [&config.light_scheme, &config.dark_scheme] {
        if !configured.is_empty() && !schemes.iter().any(|name| name == configured) {
            schemes.push(configured.clone());
        }
    }
    schemes
}

/// Monospace font families plus any configured custom font family so the combo row never
/// hides the active value.
fn merged_font_families(fonts: &Fonts, config: &Config) -> Vec<String> {
    let mut families = fonts.monospace_families();
    if let Some(configured) = config
        .font
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        && !families
            .iter()
            .any(|family| family.eq_ignore_ascii_case(configured))
    {
        families.push(configured.to_owned());
    }
    families
}
