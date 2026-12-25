//! Preferences dialog view construction and live palette/font previews.

use caret_protocol::CursorShape;
use meridian_toolkit::prelude::*;
use meridian_toolkit::{Choice as ComboChoice, Steps, banner, search_combo_row, settings_dialog};

use super::{PrefMsg, PreferencesState, pref};
use crate::app::App;
use crate::app::view::Message;
use crate::config::{self, ColorScheme, Config, ScrollBars, SessionClick, SessionListClick};
use crate::palette::{self, Palette};
use crate::tr;

impl App {
    /// Builds the Preferences `SettingsDialog` view.
    pub(in crate::app) fn preferences_view(&self, state: &PreferencesState) -> View<Message> {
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
