//! Preferences dialog: native settings covering every key in `config.toml`,
//! updating the window live and persisting changes back to `config.toml` via `toml_edit`.

use caret_protocol::CursorShape;
use meridian_toolkit::prelude::*;
use meridian_toolkit::{Choice as ComboChoice, Steps, banner, search_combo_row, settings_dialog};

use super::App;
use super::confirm::{Confirm, Dialog};
use super::view::Message;
use crate::config::{self, ColorScheme, Config, ScrollBars, SessionClick, SessionListClick};
use crate::fonts::Fonts;
use crate::palette::{self, Palette};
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

    /// Builds the Preferences `SettingsDialog` view.
    pub(super) fn preferences_view(&self, state: &PreferencesState) -> View<Message> {
        let appearance = self.appearance_sections(state);
        let terminal = self.terminal_sections(state);
        let sessions = self.sessions_sections(state);
        settings_dialog(tr!("preferences"), Message::ClosePreferences)
            .search(state.search.clone(), |q| pref(PrefMsg::Search(q)))
            .page(tr!("appearance"), appearance)
            .page(tr!("terminal"), terminal)
            .page(tr!("sessions"), sessions)
            .into()
    }

    fn profile_banner(&self, state: &PreferencesState) -> Option<Section<Message>> {
        let profile = self.profile.as_deref()?;
        let (text, action_label) = if state.edit_profile {
            (
                tr!("editing-profile-settings", profile = profile),
                tr!("edit-global"),
            )
        } else {
            (
                tr!("editing-global-settings-with-profile", profile = profile),
                tr!("edit-profile"),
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
        let scheme_choices = vec![
            tr!("color-scheme-system"),
            tr!("color-scheme-light"),
            tr!("color-scheme-dark"),
        ];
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
        section(tr!("style")).rows([
            View::from(combo_row(
                tr!("color-scheme"),
                &scheme_choices,
                scheme_index,
                |index| pref(PrefMsg::ColorScheme(index)),
            )),
            View::from(
                combo_row(
                    tr!("light-palette"),
                    &palette_labels,
                    light_index,
                    |index| pref(PrefMsg::LightScheme(index)),
                )
                .subtitle(tr!("light-palette-subtitle"))
                .enabled(light_active),
            ),
            View::from(
                combo_row(tr!("dark-palette"), &palette_labels, dark_index, |index| {
                    pref(PrefMsg::DarkScheme(index))
                })
                .subtitle(tr!("dark-palette-subtitle"))
                .enabled(dark_active),
            ),
            palette_preview_row(state, light_active, dark_active),
            opacity_row(self.config.opacity),
            View::from(switch_row(
                tr!("show-title-bar"),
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
                    tr!("font-family"),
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
                    tr!("font-size"),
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
                tr!("ligatures"),
                self.config.ligatures,
                pref(PrefMsg::Ligatures(!self.config.ligatures)),
            )
            .subtitle(tr!("ligatures-subtitle")),
        ));
        rows.push(font_features_row(state));
        let active_palette = if self.chrome.dark {
            &state.dark_palette
        } else {
            &state.light_palette
        };
        rows.push(font_preview_row(&self.config, desktop_font, active_palette));
        section(tr!("font")).rows(rows)
    }

    fn cursor_section(&self) -> Section<Message> {
        let cursor_choices = vec![
            tr!("cursor-block"),
            tr!("cursor-beam"),
            tr!("cursor-underline"),
        ];
        let cursor_index = match self.config.cursor_shape {
            CursorShape::Block | CursorShape::HollowBlock => 0,
            CursorShape::Beam => 1,
            CursorShape::Underline => 2,
        };
        section(tr!("cursor")).rows([View::from(
            combo_row(
                tr!("cursor-shape"),
                &cursor_choices,
                cursor_index,
                |index| pref(PrefMsg::CursorShape(index)),
            )
            .subtitle(tr!("cursor-shape-subtitle")),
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

    fn scroll_bars_row(&self) -> View<Message> {
        let bar_choices = vec![
            tr!("scroll-bars-hover"),
            tr!("scroll-bars-visible"),
            tr!("scroll-bars-hidden"),
        ];
        let bar_index = match self.config.scroll_bars {
            ScrollBars::Hover => 0,
            ScrollBars::Visible => 1,
            ScrollBars::Hidden => 2,
        };
        View::from(combo_row(
            tr!("scroll-bars"),
            &bar_choices,
            bar_index,
            |index| pref(PrefMsg::ScrollBars(index)),
        ))
    }

    fn scrolling_section(&self) -> Section<Message> {
        section(tr!("scrolling")).rows([
            View::from(
                spin_row(
                    tr!("scrollback-lines"),
                    f64::from(self.config.scrollback_lines),
                    Steps::new(0.0, 1_000_000.0, 1000.0),
                    |value| pref(PrefMsg::ScrollbackLines(value)),
                )
                .subtitle(tr!("scrollback-lines-subtitle")),
            ),
            self.scroll_bars_row(),
            pref_switch_row(
                tr!("smooth-scrolling"),
                tr!("smooth-scrolling-subtitle"),
                self.config.smooth_scroll,
                PrefMsg::SmoothScroll,
            ),
            View::from(
                spin_row(
                    tr!("scroll-speed"),
                    self.config.scroll_speed,
                    Steps::new(0.1, 10.0, 0.1),
                    |value| pref(PrefMsg::ScrollSpeed(value)),
                )
                .subtitle(tr!("scroll-speed-subtitle")),
            ),
            pref_switch_row(
                tr!("scroll-on-keystroke"),
                tr!("scroll-on-keystroke-subtitle"),
                self.config.scroll_on_keystroke,
                PrefMsg::ScrollOnKeystroke,
            ),
            pref_switch_row(
                tr!("scroll-on-output"),
                tr!("scroll-on-output-subtitle"),
                self.config.scroll_on_output,
                PrefMsg::ScrollOnOutput,
            ),
            pref_switch_row(
                tr!("scroll-pane-under-pointer"),
                tr!("scroll-pane-under-pointer-subtitle"),
                self.config.scroll_under_pointer,
                PrefMsg::ScrollUnderPointer,
            ),
        ])
    }

    fn shell_section(&self, state: &PreferencesState) -> Section<Message> {
        let command_field = entry(&state.custom_command_text)
            .placeholder(tr!("custom-command-placeholder"))
            .on_input(|text| pref(PrefMsg::CustomCommand(text)));
        let mut command_row = entry_row(tr!("custom-command"), command_field);
        if let Some(error) = &state.custom_command_error {
            command_row = command_row.error(error.clone());
        }
        section(tr!("shell-and-programs"))
            .description(tr!("shell-and-programs-description"))
            .rows([
                View::from(command_row),
                View::from(
                    switch_row(
                        tr!("audible-bell"),
                        self.config.audible_bell,
                        pref(PrefMsg::AudibleBell(!self.config.audible_bell)),
                    )
                    .subtitle(tr!("audible-bell-subtitle")),
                ),
                View::from(
                    switch_row(
                        tr!("program-notifications"),
                        self.config.program_notifications,
                        pref(PrefMsg::ProgramNotifications(
                            !self.config.program_notifications,
                        )),
                    )
                    .subtitle(tr!("program-notifications-subtitle")),
                ),
                View::from(
                    switch_row(
                        tr!("program-clipboard-access"),
                        self.config.program_clipboard,
                        pref(PrefMsg::ProgramClipboard(!self.config.program_clipboard)),
                    )
                    .subtitle(tr!("program-clipboard-access-subtitle")),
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

    fn session_click_rows(&self) -> [View<Message>; 2] {
        let session_click_choices = vec![tr!("session-click-switch"), tr!("session-click-popup")];
        let session_click_index = match self.config.session_click {
            SessionClick::Switch => 0,
            SessionClick::Popup => 1,
        };
        let list_click_choices = vec![
            tr!("session-list-click-add"),
            tr!("session-list-click-replace"),
        ];
        let list_click_index = match self.config.session_list_click {
            SessionListClick::Add => 0,
            SessionListClick::Replace => 1,
        };
        [
            View::from(combo_row(
                tr!("session-tab-click"),
                &session_click_choices,
                session_click_index,
                |index| pref(PrefMsg::SessionClick(index)),
            )),
            View::from(combo_row(
                tr!("sessions-list-click"),
                &list_click_choices,
                list_click_index,
                |index| pref(PrefMsg::SessionListClick(index)),
            )),
        ]
    }

    fn sessions_behavior_section(&self) -> Section<Message> {
        let [tab_click_row, list_click_row] = self.session_click_rows();
        section(tr!("sessions")).rows([
            pref_switch_row(
                tr!("detach-on-window-close"),
                tr!("detach-on-window-close-subtitle"),
                self.config.close_detaches,
                PrefMsg::CloseDetaches,
            ),
            pref_switch_row(
                tr!("detached-sessions-notice"),
                tr!("detached-sessions-notice-subtitle"),
                self.config.detached_hint,
                PrefMsg::DetachedHint,
            ),
            tab_click_row,
            list_click_row,
            View::from(switch_row(
                tr!("middle-click-detach"),
                self.config.middle_click_detach,
                pref(PrefMsg::MiddleClickDetach(!self.config.middle_click_detach)),
            )),
            pref_switch_row(
                tr!("session-colors"),
                tr!("session-colors-subtitle"),
                self.config.session_colors,
                PrefMsg::SessionColors,
            ),
        ])
    }

    fn panes_section(&self) -> Section<Message> {
        section(tr!("panes")).rows([
            View::from(
                spin_row(
                    tr!("pane-divider-width"),
                    f64::from(self.config.pane_line_width),
                    Steps::new(1.0, 12.0, 1.0),
                    |value| pref(PrefMsg::PaneLineWidth(value)),
                )
                .subtitle(tr!("pane-divider-width-subtitle")),
            ),
            View::from(
                switch_row(
                    tr!("active-pane-session-color"),
                    self.config.active_pane_color,
                    pref(PrefMsg::ActivePaneColor(!self.config.active_pane_color)),
                )
                .subtitle(tr!("active-pane-session-color-subtitle")),
            ),
            View::from(
                switch_row(
                    tr!("rounded-control-ring"),
                    self.config.rounded_pane_ring,
                    pref(PrefMsg::RoundedPaneRing(!self.config.rounded_pane_ring)),
                )
                .subtitle(tr!("rounded-control-ring-subtitle")),
            ),
        ])
    }
}

fn pref_switch_row(
    title: String,
    subtitle: String,
    value: bool,
    make_msg: fn(bool) -> PrefMsg,
) -> View<Message> {
    switch_row(title, value, pref(make_msg(!value)))
        .subtitle(subtitle)
        .into()
}

fn configuration_section() -> Section<Message> {
    let path_hint = config::path().map_or_else(
        || "config.toml".to_owned(),
        |path| path.display().to_string(),
    );
    section(tr!("configuration"))
        .description(tr!("configuration-description"))
        .rows([
            View::from(
                list_row(tr!("open-configuration-file"))
                    .subtitle(path_hint)
                    .ellipsize()
                    .suffix(icon("external-link-symbolic", 16.0))
                    .on_press(pref(PrefMsg::OpenConfigFile)),
            ),
            View::from(
                list_row(tr!("reset-settings-to-defaults"))
                    .subtitle(tr!("reset-settings-to-defaults-subtitle"))
                    .suffix(
                        button(tr!("reset"))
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
                tr!("palette-caret")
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
    list_row(tr!("palette-preview"))
        .in_form()
        .suffix(
            row([
                palette_chip(
                    &state.light_palette,
                    tr!("color-scheme-light"),
                    light_active,
                ),
                palette_chip(&state.dark_palette, tr!("color-scheme-dark"), dark_active),
            ])
            .spacing(6.0),
        )
        .into()
}

fn opacity_row(opacity: f32) -> View<Message> {
    let opacity_pct = (opacity * 100.0).round() as u32;
    list_row(tr!("background-opacity"))
        .subtitle(tr!("opacity-percent", percent = opacity_pct))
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
        Some(family) => tr!("system-default-font", family = family),
        None => tr!("system-default"),
    };
    let mut choices = Vec::with_capacity(families.len() + 1);
    choices.push(ComboChoice::new(default_label));
    for family in families {
        choices.push(ComboChoice::new(family.clone()));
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
        (None, Some(size)) => tr!(
            "following-system-font-size",
            size = config::format_points(size),
        ),
        (None, None) => tr!("following-default-font-size"),
        (Some(_), _) => tr!("custom-font-size"),
    }
}

fn reset_font_size_row() -> View<Message> {
    list_row(tr!("use-system-font-size"))
        .subtitle(tr!("use-system-font-size-subtitle"))
        .suffix(
            button(tr!("reset"))
                .flat()
                .small()
                .on_press(pref(PrefMsg::ResetFontSize)),
        )
        .into()
}

fn font_features_row(state: &PreferencesState) -> View<Message> {
    let field = entry(&state.font_features_text)
        .placeholder(tr!("font-features-placeholder"))
        .on_input(|text| pref(PrefMsg::FontFeatures(text)));
    let mut row = entry_row(tr!("opentype-features"), field);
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
    list_row(tr!("preview")).in_form().suffix(sample).into()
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
