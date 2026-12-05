//! Preferences dialog: native settings covering every key in `config.toml`,
//! updating the window live and persisting changes back to `config.toml` via `toml_edit`.

use caret_protocol::CursorShape;
use gettextrs::gettext;
use meridian_toolkit::prelude::*;
use meridian_toolkit::{Choice as ComboChoice, Steps, banner, search_combo_row, settings_dialog};

use super::App;
use super::confirm::{Confirm, Dialog};
use super::view::Message;
use crate::config::{self, ColorScheme, Config, ScrollBars, SessionClick, SessionListClick};
use crate::fonts::Fonts;
use crate::i18n::gettext_f;
use crate::palette::{self, Palette};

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
            light_palette: Palette::named(&self.config.light_scheme, false),
            dark_palette: Palette::named(&self.config.dark_scheme, true),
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

    /// Syncs draft text fields and discovered schemes when `config.toml` reloads externally.
    pub(super) fn sync_preferences_from_config(&mut self) {
        let schemes = merged_schemes(&self.config);
        let font_families = merged_font_families(&self.fonts, &self.config);
        let light_palette = Palette::named(&self.config.light_scheme, false);
        let dark_palette = Palette::named(&self.config.dark_scheme, true);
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

    /// Target profile for writes from Preferences (`None` for global `config.toml`).
    fn pref_target_profile(&self) -> Option<String> {
        let edit_profile = self
            .chrome
            .preferences
            .as_ref()
            .is_some_and(|prefs| prefs.edit_profile);
        edit_profile.then(|| self.profile.clone()).flatten()
    }

    fn persist_setting(&mut self, key: &str, value: impl Into<toml_edit::Value>) {
        if matches!(self.backend, super::Backend::Live(_)) {
            let profile = self.pref_target_profile();
            if !config::write_in(profile.as_deref(), key, value) {
                self.toast(gettext("Could not save settings"));
            }
        }
    }

    fn remove_setting(&mut self, key: &str) {
        if matches!(self.backend, super::Backend::Live(_)) {
            let profile = self.pref_target_profile();
            if !config::remove_in(profile.as_deref(), key) {
                self.toast(gettext("Could not save settings"));
            }
        }
    }

    /// Opens `config.toml` in the desktop's editor (creating the starter file if missing).
    pub(super) fn open_config_file(&mut self) {
        match config::editable() {
            Some(path) => self.ui.open_file(path),
            None => self.toast(gettext("Could not create the configuration file")),
        }
    }

    /// Resets Caret settings to defaults for `target` (called after confirmation).
    pub(super) fn apply_reset_settings(&mut self, target: Option<&str>) {
        let live = matches!(self.backend, super::Backend::Live(_));
        if live && !config::reset_settings(target) {
            self.toast(gettext("Could not save settings"));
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
        self.chrome.header_bar = self.config.title_bar;
        self.restyle(&before);
        self.sync_preferences_from_config();
        self.toast(gettext("Settings reset to defaults"));
    }

    pub(super) fn handle_pref(&mut self, msg: PrefMsg) {
        match msg {
            PrefMsg::Search(_)
            | PrefMsg::FontSearch(_)
            | PrefMsg::FontSearchClear
            | PrefMsg::ToggleTarget => self.handle_dialog_pref(msg),
            PrefMsg::ColorScheme(_)
            | PrefMsg::LightScheme(_)
            | PrefMsg::DarkScheme(_)
            | PrefMsg::Opacity(_, _)
            | PrefMsg::TitleBar(_)
            | PrefMsg::CursorShape(_) => self.handle_appearance_pref(&msg),
            PrefMsg::FontFamily(_)
            | PrefMsg::FontSize(_)
            | PrefMsg::ResetFontSize
            | PrefMsg::Ligatures(_)
            | PrefMsg::FontFeatures(_) => self.handle_font_pref(&msg),
            PrefMsg::ScrollbackLines(_)
            | PrefMsg::ScrollBars(_)
            | PrefMsg::SmoothScroll(_)
            | PrefMsg::ScrollSpeed(_)
            | PrefMsg::ScrollOnKeystroke(_)
            | PrefMsg::ScrollOnOutput(_)
            | PrefMsg::ScrollUnderPointer(_) => self.handle_scrolling_pref(&msg),
            PrefMsg::CustomCommand(_)
            | PrefMsg::AudibleBell(_)
            | PrefMsg::ProgramNotifications(_)
            | PrefMsg::ProgramClipboard(_) => self.handle_shell_pref(msg),
            PrefMsg::CloseDetaches(_)
            | PrefMsg::DetachedHint(_)
            | PrefMsg::SessionClick(_)
            | PrefMsg::SessionListClick(_)
            | PrefMsg::MiddleClickDetach(_)
            | PrefMsg::SessionColors(_)
            | PrefMsg::PaneLineWidth(_)
            | PrefMsg::ActivePaneColor(_)
            | PrefMsg::RoundedPaneRing(_) => self.handle_sessions_pref(&msg),
            PrefMsg::OpenConfigFile => self.open_config_file(),
            PrefMsg::ResetSettings => self.confirm_reset_settings(),
        }
    }

    fn handle_dialog_pref(&mut self, msg: PrefMsg) {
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

    fn handle_appearance_pref(&mut self, msg: &PrefMsg) {
        match *msg {
            PrefMsg::ColorScheme(index) => {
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
            PrefMsg::CursorShape(index) => {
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
            _ => {}
        }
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
            if let Some(prefs) = &mut self.chrome.preferences {
                prefs.dark_palette = Palette::named(&name, true);
            }
            self.persist_setting("dark-scheme", name);
        } else {
            self.config.light_scheme.clone_from(&name);
            if let Some(prefs) = &mut self.chrome.preferences {
                prefs.light_palette = Palette::named(&name, false);
            }
            self.persist_setting("light-scheme", name);
        }
        self.restyle(&before);
    }

    fn handle_font_pref(&mut self, msg: &PrefMsg) {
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
            prefs.font_features_error = parsed
                .is_none()
                .then(|| gettext("Use OpenType tags such as zero, ss01, calt=0"));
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

    fn handle_scrolling_pref(&mut self, msg: &PrefMsg) {
        match *msg {
            PrefMsg::ScrollbackLines(lines) => {
                let lines = lines.clamp(0.0, 1_000_000.0).round() as u32;
                let before = self.style();
                self.config.scrollback_lines = lines;
                self.persist_setting("scrollback-lines", i64::from(lines));
                self.restyle(&before);
            }
            PrefMsg::ScrollBars(index) => {
                let (mode, name) = match index {
                    1 => (ScrollBars::Visible, "visible"),
                    2 => (ScrollBars::Hidden, "hidden"),
                    _ => (ScrollBars::Hover, "hover"),
                };
                self.config.scroll_bars = mode;
                self.persist_setting("scroll-bars", name);
                self.changed();
                self.dirty = true;
                self.draw();
            }
            PrefMsg::SmoothScroll(on) => {
                self.config.smooth_scroll = on;
                self.persist_setting("smooth-scroll", on);
                self.changed();
            }
            PrefMsg::ScrollSpeed(speed) => {
                let speed = (speed.clamp(0.1, 10.0) * 10.0).round() / 10.0;
                self.config.scroll_speed = speed;
                self.persist_setting("scroll-speed", speed);
                self.changed();
            }
            PrefMsg::ScrollOnKeystroke(on) => {
                self.config.scroll_on_keystroke = on;
                self.persist_setting("scroll-on-keystroke", on);
                self.changed();
            }
            PrefMsg::ScrollOnOutput(on) => {
                let before = self.style();
                self.config.scroll_on_output = on;
                self.persist_setting("scroll-on-output", on);
                self.restyle(&before);
            }
            PrefMsg::ScrollUnderPointer(on) => {
                self.config.scroll_under_pointer = on;
                self.persist_setting("scroll-under-pointer", on);
                self.changed();
            }
            _ => {}
        }
    }

    fn handle_shell_pref(&mut self, msg: PrefMsg) {
        match msg {
            PrefMsg::CustomCommand(text) => {
                let trimmed = text.trim();
                let error = (!trimmed.is_empty() && shlex::split(trimmed).is_none())
                    .then(|| gettext("Unclosed quote in command"));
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
            PrefMsg::AudibleBell(on) => {
                self.config.audible_bell = on;
                self.persist_setting("audible-bell", on);
                self.changed();
            }
            PrefMsg::ProgramNotifications(on) => {
                self.config.program_notifications = on;
                self.persist_setting("program-notifications", on);
                self.changed();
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

    fn handle_sessions_pref(&mut self, msg: &PrefMsg) {
        match *msg {
            PrefMsg::CloseDetaches(on) => {
                self.config.close_detaches = on;
                self.persist_setting("close-detaches", on);
                self.changed();
            }
            PrefMsg::DetachedHint(on) => {
                self.config.detached_hint = on;
                self.persist_setting("detached-hint", on);
                self.changed();
            }
            PrefMsg::SessionClick(index) => {
                let (mode, name) = if index == 1 {
                    (SessionClick::Popup, "popup")
                } else {
                    (SessionClick::Switch, "switch")
                };
                self.config.session_click = mode;
                self.persist_setting("session-click", name);
                self.changed();
            }
            PrefMsg::SessionListClick(index) => {
                let (mode, name) = if index == 1 {
                    (SessionListClick::Replace, "replace")
                } else {
                    (SessionListClick::Add, "add")
                };
                self.config.session_list_click = mode;
                self.persist_setting("session-list-click", name);
                self.changed();
            }
            PrefMsg::MiddleClickDetach(on) => {
                self.config.middle_click_detach = on;
                self.persist_setting("middle-click-detach", on);
                self.changed();
            }
            PrefMsg::SessionColors(on) => {
                self.config.session_colors = on;
                self.persist_setting("session-colors", on);
                self.retitle();
                self.changed();
                self.dirty = true;
                self.draw();
            }
            PrefMsg::PaneLineWidth(width) => {
                let width = width.clamp(1.0, 12.0).round() as u32;
                self.config.pane_line_width = width;
                self.persist_setting("pane-line-width", i64::from(width));
                self.changed();
                self.dirty = true;
                self.draw();
            }
            PrefMsg::ActivePaneColor(on) => {
                self.config.active_pane_color = on;
                self.persist_setting("active-pane-color", on);
                self.changed();
                self.dirty = true;
                self.draw();
            }
            PrefMsg::RoundedPaneRing(on) => {
                self.config.rounded_pane_ring = on;
                self.persist_setting("rounded-pane-ring", on);
                self.changed();
                self.dirty = true;
                self.draw();
            }
            _ => {}
        }
    }

    fn confirm_reset_settings(&mut self) {
        let target = self.pref_target_profile();
        let edit_profile = self
            .chrome
            .preferences
            .as_ref()
            .is_some_and(|prefs| prefs.edit_profile);
        let body = match &target {
            Some(name) => gettext_f(
                "Settings for profile “{profile}” will return to global defaults.",
                &[("profile", name)],
            ),
            None => gettext(
                "All settings will return to their defaults. Profiles and custom keyboard shortcuts will be kept.",
            ),
        };
        let dialog = Dialog::new(
            &gettext("Reset Settings?"),
            &body,
            [&gettext("Cancel"), &gettext("Reset")],
        );
        self.return_to_preferences = Some(edit_profile);
        self.confirm(dialog, Confirm::ResetSettings(target));
    }

    pub(super) fn set_title_bar(&mut self, on: bool) {
        self.config.title_bar = on;
        self.chrome.header_bar = on;
        self.persist_setting("title-bar", on);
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

    /// Builds the Preferences `SettingsDialog` view.
    pub(super) fn preferences_view(&self, state: &PreferencesState) -> View<Message> {
        let appearance = self.appearance_sections(state);
        let terminal = self.terminal_sections(state);
        let sessions = self.sessions_sections(state);
        settings_dialog(gettext("Preferences"), Message::ClosePreferences)
            .search(state.search.clone(), |q| pref(PrefMsg::Search(q)))
            .page(gettext("Appearance"), appearance)
            .page(gettext("Terminal"), terminal)
            .page(gettext("Sessions"), sessions)
            .into()
    }

    fn profile_banner(&self, state: &PreferencesState) -> Option<Section<Message>> {
        let profile = self.profile.as_deref()?;
        let (text, action_label) = if state.edit_profile {
            (
                gettext_f(
                    "Editing settings for profile “{profile}”",
                    &[("profile", profile)],
                ),
                gettext("Edit Global"),
            )
        } else {
            (
                gettext_f(
                    "Editing global settings (window uses profile “{profile}”)",
                    &[("profile", profile)],
                ),
                gettext("Edit Profile"),
            )
        };
        Some(section("").content(banner(text).action(action_label, pref(PrefMsg::ToggleTarget))))
    }

    fn appearance_sections(&self, state: &PreferencesState) -> Vec<Section<Message>> {
        let mut out = Vec::new();
        if let Some(banner_sec) = self.profile_banner(state) {
            out.push(banner_sec);
        }
        out.push(self.style_section(state));
        out.push(self.font_section(state));
        out.push(self.cursor_section());
        out
    }

    fn style_section(&self, state: &PreferencesState) -> Section<Message> {
        let scheme_choices = vec![gettext("System"), gettext("Light"), gettext("Dark")];
        let scheme_index = match self.config.color_scheme {
            ColorScheme::System => 0,
            ColorScheme::Light => 1,
            ColorScheme::Dark => 2,
        };
        let palette_labels = palette_choice_labels(&state.schemes);
        let light_index = scheme_position(&state.schemes, &self.config.light_scheme);
        let dark_index = scheme_position(&state.schemes, &self.config.dark_scheme);
        let light_active = self.config.color_scheme != ColorScheme::Dark;
        let dark_active = self.config.color_scheme != ColorScheme::Light;
        section(gettext("Style")).rows([
            View::from(combo_row(
                gettext("Colour Scheme"),
                &scheme_choices,
                scheme_index,
                |index| pref(PrefMsg::ColorScheme(index)),
            )),
            View::from(
                combo_row(
                    gettext("Light Palette"),
                    &palette_labels,
                    light_index,
                    |index| pref(PrefMsg::LightScheme(index)),
                )
                .subtitle(gettext("Used when the window is in light style"))
                .enabled(light_active),
            ),
            View::from(
                combo_row(
                    gettext("Dark Palette"),
                    &palette_labels,
                    dark_index,
                    |index| pref(PrefMsg::DarkScheme(index)),
                )
                .subtitle(gettext("Used when the window is in dark style"))
                .enabled(dark_active),
            ),
            palette_preview_row(state, light_active, dark_active),
            opacity_row(self.config.opacity),
            View::from(switch_row(
                gettext("Show Title Bar"),
                self.config.title_bar,
                pref(PrefMsg::TitleBar(!self.config.title_bar)),
            )),
        ])
    }

    fn font_section(&self, state: &PreferencesState) -> Section<Message> {
        let desktop_font = self.desktop.monospace.as_deref();
        let (desktop_family, desktop_size) =
            desktop_font.map(config::parse_font).unwrap_or_default();
        let (family_choices, chosen_family) = font_family_choices(
            &state.font_families,
            desktop_family.as_deref(),
            self.config.font.as_deref(),
        );
        let effective_size = f64::from(self.config.font_for(desktop_font).points);
        let mut rows: Vec<View<Message>> = vec![
            View::from(
                search_combo_row(
                    gettext("Font Family"),
                    &family_choices,
                    chosen_family,
                    &state.font_search,
                    |q| pref(PrefMsg::FontSearch(q)),
                    |index| pref(PrefMsg::FontFamily(index)),
                )
                .on_close(pref(PrefMsg::FontSearchClear)),
            ),
            View::from(
                spin_row(
                    gettext("Font Size"),
                    effective_size,
                    Steps::new(6.0, 48.0, 0.5),
                    |value| pref(PrefMsg::FontSize(value)),
                )
                .subtitle(font_size_subtitle(self.config.font_size, desktop_size)),
            ),
        ];
        if self.config.font_size.is_some() {
            rows.push(reset_font_size_row());
        }
        rows.push(View::from(
            switch_row(
                gettext("Ligatures"),
                self.config.ligatures,
                pref(PrefMsg::Ligatures(!self.config.ligatures)),
            )
            .subtitle(gettext("Join symbol sequences such as -> and !=")),
        ));
        rows.push(font_features_row(state));
        let active_palette = if self.chrome.dark {
            &state.dark_palette
        } else {
            &state.light_palette
        };
        rows.push(font_preview_row(&self.config, desktop_font, active_palette));
        section(gettext("Font")).rows(rows)
    }

    fn cursor_section(&self) -> Section<Message> {
        let cursor_choices = vec![gettext("Block"), gettext("Beam"), gettext("Underline")];
        let cursor_index = match self.config.cursor_shape {
            CursorShape::Block | CursorShape::HollowBlock => 0,
            CursorShape::Beam => 1,
            CursorShape::Underline => 2,
        };
        section(gettext("Cursor")).rows([View::from(
            combo_row(
                gettext("Cursor Shape"),
                &cursor_choices,
                cursor_index,
                |index| pref(PrefMsg::CursorShape(index)),
            )
            .subtitle(gettext("Default shape before a program changes it")),
        )])
    }

    fn terminal_sections(&self, state: &PreferencesState) -> Vec<Section<Message>> {
        let mut out = Vec::new();
        if let Some(banner_sec) = self.profile_banner(state) {
            out.push(banner_sec);
        }
        out.push(self.scrolling_section());
        out.push(self.shell_section(state));
        out.push(configuration_section());
        out
    }

    fn scrolling_section(&self) -> Section<Message> {
        let bar_choices = vec![
            gettext("When Scrolling or Hovering"),
            gettext("Always Visible"),
            gettext("Hidden"),
        ];
        let bar_index = match self.config.scroll_bars {
            ScrollBars::Hover => 0,
            ScrollBars::Visible => 1,
            ScrollBars::Hidden => 2,
        };
        section(gettext("Scrolling")).rows([
            View::from(
                spin_row(
                    gettext("Scrollback Lines"),
                    f64::from(self.config.scrollback_lines),
                    Steps::new(0.0, 1_000_000.0, 1000.0),
                    |value| pref(PrefMsg::ScrollbackLines(value)),
                )
                .subtitle(gettext("Lines of history kept per newly opened terminal")),
            ),
            View::from(combo_row(
                gettext("Scroll Bars"),
                &bar_choices,
                bar_index,
                |index| pref(PrefMsg::ScrollBars(index)),
            )),
            View::from(
                switch_row(
                    gettext("Smooth Scrolling"),
                    self.config.smooth_scroll,
                    pref(PrefMsg::SmoothScroll(!self.config.smooth_scroll)),
                )
                .subtitle(gettext("Move history by pixel instead of whole lines")),
            ),
            View::from(
                spin_row(
                    gettext("Scroll Speed"),
                    self.config.scroll_speed,
                    Steps::new(0.1, 10.0, 0.1),
                    |value| pref(PrefMsg::ScrollSpeed(value)),
                )
                .subtitle(gettext("Multiplier for wheel and touchpad scrolling")),
            ),
            View::from(
                switch_row(
                    gettext("Scroll on Keystroke"),
                    self.config.scroll_on_keystroke,
                    pref(PrefMsg::ScrollOnKeystroke(!self.config.scroll_on_keystroke)),
                )
                .subtitle(gettext("Jump to the bottom when typing")),
            ),
            View::from(
                switch_row(
                    gettext("Scroll on Output"),
                    self.config.scroll_on_output,
                    pref(PrefMsg::ScrollOnOutput(!self.config.scroll_on_output)),
                )
                .subtitle(gettext("Jump to the bottom when new output arrives")),
            ),
            View::from(
                switch_row(
                    gettext("Scroll Pane Under Pointer"),
                    self.config.scroll_under_pointer,
                    pref(PrefMsg::ScrollUnderPointer(
                        !self.config.scroll_under_pointer,
                    )),
                )
                .subtitle(gettext("Scroll the hovered pane without changing focus")),
            ),
        ])
    }

    fn shell_section(&self, state: &PreferencesState) -> Section<Message> {
        let command_field = entry(&state.custom_command_text)
            .placeholder(gettext("Default shell (new tabs and panes)"))
            .on_input(|text| pref(PrefMsg::CustomCommand(text)));
        let mut command_row = entry_row(gettext("Custom Command"), command_field);
        if let Some(error) = &state.custom_command_error {
            command_row = command_row.error(error.clone());
        }
        section(gettext("Shell and Programs"))
            .description(gettext(
                "Custom command applies to newly opened tabs and panes.",
            ))
            .rows([
                View::from(command_row),
                View::from(
                    switch_row(
                        gettext("Audible Bell"),
                        self.config.audible_bell,
                        pref(PrefMsg::AudibleBell(!self.config.audible_bell)),
                    )
                    .subtitle(gettext("Play a sound when a program rings the bell")),
                ),
                View::from(
                    switch_row(
                        gettext("Program Notifications"),
                        self.config.program_notifications,
                        pref(PrefMsg::ProgramNotifications(
                            !self.config.program_notifications,
                        )),
                    )
                    .subtitle(gettext(
                        "Allow background tabs to send desktop notifications",
                    )),
                ),
                View::from(
                    switch_row(
                        gettext("Program Clipboard Access"),
                        self.config.program_clipboard,
                        pref(PrefMsg::ProgramClipboard(!self.config.program_clipboard)),
                    )
                    .subtitle(gettext("Allow programs to copy text to the clipboard")),
                ),
            ])
    }

    fn sessions_sections(&self, state: &PreferencesState) -> Vec<Section<Message>> {
        let mut out = Vec::new();
        if let Some(banner_sec) = self.profile_banner(state) {
            out.push(banner_sec);
        }
        out.push(self.sessions_behavior_section());
        out.push(self.panes_section());
        out
    }

    fn sessions_behavior_section(&self) -> Section<Message> {
        let session_click_choices =
            vec![gettext("Switch to Session"), gettext("Show Session Tabs")];
        let session_click_index = match self.config.session_click {
            SessionClick::Switch => 0,
            SessionClick::Popup => 1,
        };
        let list_click_choices = vec![
            gettext("Add to This Window"),
            gettext("Replace Current Session"),
        ];
        let list_click_index = match self.config.session_list_click {
            SessionListClick::Add => 0,
            SessionListClick::Replace => 1,
        };
        section(gettext("Sessions")).rows([
            View::from(
                switch_row(
                    gettext("Detach on Window Close"),
                    self.config.close_detaches,
                    pref(PrefMsg::CloseDetaches(!self.config.close_detaches)),
                )
                .subtitle(gettext(
                    "Keep programs running in the background when closing a window",
                )),
            ),
            View::from(
                switch_row(
                    gettext("Detached Sessions Notice"),
                    self.config.detached_hint,
                    pref(PrefMsg::DetachedHint(!self.config.detached_hint)),
                )
                .subtitle(gettext(
                    "Show a toast in new windows when detached sessions exist",
                )),
            ),
            View::from(combo_row(
                gettext("Session Tab Click"),
                &session_click_choices,
                session_click_index,
                |index| pref(PrefMsg::SessionClick(index)),
            )),
            View::from(combo_row(
                gettext("Sessions List Click"),
                &list_click_choices,
                list_click_index,
                |index| pref(PrefMsg::SessionListClick(index)),
            )),
            View::from(switch_row(
                gettext("Middle-Click Session Tab to Detach"),
                self.config.middle_click_detach,
                pref(PrefMsg::MiddleClickDetach(!self.config.middle_click_detach)),
            )),
            View::from(
                switch_row(
                    gettext("Session Colours"),
                    self.config.session_colors,
                    pref(PrefMsg::SessionColors(!self.config.session_colors)),
                )
                .subtitle(gettext(
                    "Assign each session an accent colour on tabs and borders",
                )),
            ),
        ])
    }

    fn panes_section(&self) -> Section<Message> {
        section(gettext("Panes")).rows([
            View::from(
                spin_row(
                    gettext("Pane Divider Width"),
                    f64::from(self.config.pane_line_width),
                    Steps::new(1.0, 12.0, 1.0),
                    |value| pref(PrefMsg::PaneLineWidth(value)),
                )
                .subtitle(gettext("Thickness of lines between split panes in pixels")),
            ),
            View::from(
                switch_row(
                    gettext("Highlight Focused Pane in Session Colour"),
                    self.config.active_pane_color,
                    pref(PrefMsg::ActivePaneColor(!self.config.active_pane_color)),
                )
                .subtitle(gettext(
                    "Off uses high contrast instead of the session colour",
                )),
            ),
            View::from(
                switch_row(
                    gettext("Rounded Control Mode Ring"),
                    self.config.rounded_pane_ring,
                    pref(PrefMsg::RoundedPaneRing(!self.config.rounded_pane_ring)),
                )
                .subtitle(gettext(
                    "Round the corners of the highlight ring in control mode",
                )),
            ),
        ])
    }
}

fn configuration_section() -> Section<Message> {
    let path_hint = config::path().map_or_else(
        || "config.toml".to_owned(),
        |path| path.display().to_string(),
    );
    section(gettext("Configuration"))
        .description(gettext(
            "Changes apply immediately to all open Caret windows. Profiles, custom colour schemes, split presets, and key bindings can be edited in the configuration file.",
        ))
        .rows([
            View::from(
                list_row(gettext("Open Configuration File"))
                    .subtitle(path_hint)
                    .ellipsize()
                    .suffix(icon("external-link-symbolic", 16.0))
                    .on_press(pref(PrefMsg::OpenConfigFile)),
            ),
            View::from(
                list_row(gettext("Reset Settings to Defaults"))
                    .subtitle(gettext(
                        "Restore all settings above while keeping profiles and shortcuts",
                    ))
                    .suffix(
                        button(gettext("Reset"))
                            .destructive()
                            .small()
                            .on_press(pref(PrefMsg::ResetSettings)),
                    ),
            ),
        ])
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

fn palette_choice_labels(schemes: &[String]) -> Vec<String> {
    schemes
        .iter()
        .map(|name| {
            if name == palette::OWN {
                gettext("Caret")
            } else {
                name.clone()
            }
        })
        .collect()
}

fn scheme_position(schemes: &[String], active: &str) -> usize {
    schemes.iter().position(|name| name == active).unwrap_or(0)
}

fn palette_preview_row(
    state: &PreferencesState,
    light_active: bool,
    dark_active: bool,
) -> View<Message> {
    list_row(gettext("Palette Preview"))
        .in_form()
        .suffix(
            row([
                palette_chip(&state.light_palette, gettext("Light"), light_active),
                palette_chip(&state.dark_palette, gettext("Dark"), dark_active),
            ])
            .spacing(6.0),
        )
        .into()
}

fn opacity_row(opacity: f32) -> View<Message> {
    let opacity_pct = (opacity * 100.0).round() as u32;
    list_row(gettext("Background Opacity"))
        .subtitle(gettext_f(
            "{percent}%",
            &[("percent", &opacity_pct.to_string())],
        ))
        .in_form()
        .suffix(slider(opacity, |value, held| {
            pref(PrefMsg::Opacity(value, held))
        }))
        .into()
}

fn font_family_choices(
    families: &[String],
    desktop_family: Option<&str>,
    configured: Option<&str>,
) -> (Vec<ComboChoice>, Option<usize>) {
    let default_label = match desktop_family {
        Some(family) => gettext_f("System Default ({family})", &[("family", family)]),
        None => gettext("System Default"),
    };
    let mut choices = Vec::with_capacity(families.len() + 1);
    choices.push(ComboChoice {
        icon: None,
        name: default_label,
    });
    for family in families {
        choices.push(ComboChoice {
            icon: None,
            name: family.clone(),
        });
    }
    let chosen = match configured {
        None => Some(0),
        Some(name) => families
            .iter()
            .position(|family| family.eq_ignore_ascii_case(name))
            .map(|index| index + 1)
            .or(Some(0)),
    };
    (choices, chosen)
}

fn font_size_subtitle(custom: Option<f32>, desktop: Option<f32>) -> String {
    match (custom, desktop) {
        (None, Some(size)) => gettext_f(
            "Following system default ({size} pt)",
            &[("size", &config::format_points(size))],
        ),
        (None, None) => gettext("Following default size in points"),
        (Some(_), _) => gettext("Custom size in points"),
    }
}

fn reset_font_size_row() -> View<Message> {
    list_row(gettext("Use System Font Size"))
        .subtitle(gettext("Clear custom font size override"))
        .suffix(
            button(gettext("Reset"))
                .flat()
                .small()
                .on_press(pref(PrefMsg::ResetFontSize)),
        )
        .into()
}

fn font_features_row(state: &PreferencesState) -> View<Message> {
    let field = entry(&state.font_features_text)
        .placeholder(gettext("zero, ss01, calt=0"))
        .on_input(|text| pref(PrefMsg::FontFeatures(text)));
    let mut row = entry_row(gettext("OpenType Features"), field);
    if let Some(error) = &state.font_features_error {
        row = row.error(error.clone());
    }
    row.into()
}

fn rgb_color(rgb: caret_protocol::Rgb) -> meridian_toolkit::style::Color {
    [
        f32::from(rgb.r) / 255.0,
        f32::from(rgb.g) / 255.0,
        f32::from(rgb.b) / 255.0,
        1.0,
    ]
}

fn palette_chip(palette: &Palette, tooltip_text: String, active: bool) -> View<Message> {
    let mut items: Vec<View<Message>> = vec![
        label("Aa")
            .font(Font::MONOSPACE.bold())
            .color(rgb_color(palette.foreground))
            .align(Align::Center, Align::Center)
            .into(),
    ];
    for rgb in &palette.ansi[1..=6] {
        items.push(
            swatch(rgb_color(*rgb))
                .min_size(8.0, 8.0)
                .max_width(8.0)
                .max_height(8.0)
                .radius(4.0)
                .align(Align::Center, Align::Center),
        );
    }
    let chip = overlay([row(items).spacing(4.0).margin(Insets::xy(8.0, 5.0))])
        .background(rgb_color(palette.background))
        .border(1.0, Paint::Foreground(0.15))
        .radius(8.0)
        .tooltip(tooltip_text);
    if active {
        chip.into()
    } else {
        chip.opacity(0.4).into()
    }
}

fn font_preview_row(
    config: &Config,
    desktop_font: Option<&str>,
    palette: &Palette,
) -> View<Message> {
    let font = preview_font(config, desktop_font);
    let sample = overlay([label("0O 1lI -> != >= === fn()")
        .font(font)
        .color(rgb_color(palette.foreground))
        .ellipsize()
        .margin(Insets::xy(12.0, 8.0))])
    .background(rgb_color(palette.background))
    .border(1.0, Paint::Foreground(0.15))
    .radius(8.0);
    list_row(gettext("Preview")).in_form().suffix(sample).into()
}

fn preview_font(config: &Config, desktop_font: Option<&str>) -> Font {
    let resolved = config.font_for(desktop_font);
    let points = resolved.points.clamp(8.0, 24.0);
    let family = resolved.family.as_deref().map_or_else(
        || "monospace".to_owned(),
        |name| format!("{name}, monospace"),
    );
    let mut features: Vec<String> = Vec::new();
    if !config.ligatures {
        let has_calt = config
            .font_features
            .iter()
            .any(|feature| feature.tag.into_bytes() == *b"calt");
        let has_liga = config
            .font_features
            .iter()
            .any(|feature| feature.tag.into_bytes() == *b"liga");
        if !has_calt {
            features.push("calt=0".to_owned());
        }
        if !has_liga {
            features.push("liga=0".to_owned());
        }
    }
    for feature in &config.font_features {
        features.push(format!("{}={}", feature.tag, feature.value));
    }
    let description = if features.is_empty() {
        format!("{family} {points:.1}")
    } else {
        format!("{family} {points:.1} #{}", features.join(","))
    };
    Font::from_description(&description)
}
