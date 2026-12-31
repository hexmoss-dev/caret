use std::time::Duration;

use caret_protocol::{Options, Request, Rgb};

use super::{App, pack_rgb};
use crate::config::{self, Config, FontChoice};
use crate::desktop::Desktop;
use crate::fonts::{self, Fonts};
use crate::palette::Palette;
use crate::shortcuts::Shortcuts;
use crate::tr;

/// How much larger the font is for each step it is zoomed in.
const ZOOM: f32 = 1.1;

/// How long the bars keep their style for the terminal's frame in new colours, which a
/// program that set a background of its own never sends.
const DARK_DUE: Duration = Duration::from_millis(100);

/// Toolkit style for `dark` polarity with the session's `accent` and `surface_tint`.
pub(super) fn surface_style(
    dark: bool,
    accent: u32,
    surface_tint: f32,
) -> meridian_toolkit::style::Style {
    meridian_toolkit::style::Style::new(meridian_toolkit::style::Choices {
        scheme: if dark {
            meridian_toolkit::style::Scheme::Dark
        } else {
            meridian_toolkit::style::Scheme::Light
        },
        accent,
        surface_tint,
        ..meridian_toolkit::style::Choices::default()
    })
}

/// The palette of the style the settings and the desktop choose.
pub(super) fn palette(
    config: &Config,
    desktop: &Desktop,
    accent: u32,
    surface_tint: f32,
) -> Palette {
    let dark = config.dark(desktop.dark);
    let name = if dark {
        &config.dark_scheme
    } else {
        &config.light_scheme
    };
    Palette::named_in(name, &surface_style(dark, accent, surface_tint))
}

/// Tells the server how to show the window's terminals.
pub(super) fn look(config: &Config, palette: &Palette) -> Request {
    Request::Look {
        palette: palette.colors(),
        options: options(config),
    }
}

/// How the settings want terminals to behave.
pub(crate) fn options(config: &Config) -> Options {
    Options {
        scrollback: config.scrollback_lines,
        cursor_shape: config.cursor_shape,
        cursor_blinks: true,
        copy_from_programs: config.program_clipboard,
        scroll_on_output: config.scroll_on_output,
    }
}

impl App {
    /// Starts the atlas again with what is on screen once glyphs scrolled away fill it.
    pub(super) fn renew_full_atlas(&mut self) {
        if !self.atlas.full {
            return;
        }
        tracing::debug!("starting the glyph atlas again");
        self.atlas = self.atlas.next();
        self.top_band.invalidate_atlas(self.atlas.generation);
        self.refill_shown();
        if self.atlas.full {
            tracing::warn!("the glyphs on screen do not fit the atlas");
            // Left set, every frame would start the atlas again to no avail.
            self.atlas.full = false;
        }
    }

    /// Goes by the settings files as they are now, if they can be read.
    pub(super) fn settings_changed(&mut self) {
        let loaded = Config::load(self.profile.as_deref());
        self.reconfigure(self.config.reloaded(loaded));
        self.tell_unreadable_settings();
    }

    /// Says why the settings file is not being used, if it is not.
    pub(super) fn tell_unreadable_settings(&mut self) {
        if let Some(why) = self.config.unreadable.clone() {
            self.toast(tr!("settings-unreadable", why = &why));
        }
    }

    /// Applies settings changed while the window is open; the others are read when used.
    pub(super) fn reconfigure(&mut self, config: Config) {
        let before = self.style();
        let was_header = self.chrome.header_bar;
        let old = std::mem::replace(&mut self.config, config);
        self.chrome.header_bar = self.config.title_bar;
        self.shortcuts = Shortcuts::new(
            &self.config.keys,
            self.config.presets.iter().map(|preset| preset.shortcut),
        );
        self.restyle(&before);
        if self.chrome.header_bar != was_header {
            self.fit();
            self.dirty = true;
            self.draw();
        }
        self.sync_preferences_from_config();
        if old.wrong_presets != self.config.wrong_presets {
            self.tell_wrong_presets();
        }
    }

    /// What the settings and the desktop make of the window: its font, and how the
    /// server is to show its terminals.
    pub(super) fn style(&self) -> (FontChoice, Request) {
        let font = self.config.font_for(self.desktop.monospace.as_deref());
        (font, look(&self.config, &self.palette))
    }

    /// Resolves `name` against the session's accent and surface tint for `dark` polarity.
    pub(super) fn palette_for(&self, name: &str, dark: bool) -> Palette {
        Palette::named_in(
            name,
            &surface_style(dark, self.session_accent, self.surface_tint),
        )
    }

    /// Whether the configured scheme for `dark` polarity is Caret's built-in surface palette.
    pub(super) fn uses_toolkit_surface_for(&self, dark: bool) -> bool {
        let name = if dark {
            &self.config.dark_scheme
        } else {
            &self.config.light_scheme
        };
        name == crate::palette::OWN
    }

    /// Whether the focused grid's background still matches `expected` rather than an OSC 11 override.
    pub(super) fn grid_follows_background(&self, expected: Rgb) -> bool {
        self.grid.background == expected || self.tint_pending == Some(self.grid.background)
    }

    /// Applies what changed of the window's style since it was `before`.
    pub(super) fn restyle(&mut self, before: &(FontChoice, Request)) {
        if self.config.font_for(self.desktop.monospace.as_deref()) != before.0 {
            // A font named in the settings may have been installed since.
            self.load_fonts(Some(fonts::installed()));
        }
        let old_background = self.palette.background;
        let was_surface = self.uses_toolkit_surface_for(self.chrome.dark);
        let dark = self.config.dark(self.desktop.dark);
        let now_surface = self.uses_toolkit_surface_for(dark);
        // Read again, as a scheme's file may have changed without the settings.
        let palette = palette(
            &self.config,
            &self.desktop,
            self.session_accent,
            self.surface_tint,
        );
        let look = look(&self.config, &palette);
        let recolored = palette.background != old_background;
        if look != before.1 || palette != self.palette {
            self.palette = palette;
            self.server.send(&look);
        }
        if recolored && !self.grid.cells.is_empty() {
            let same_surface = was_surface
                && now_surface
                && dark == self.chrome.dark
                && self.grid_follows_background(old_background);
            self.tint_pending = same_surface.then_some(self.grid.background);
            self.await_dark(dark);
        } else {
            self.tint_pending = None;
            if recolored {
                self.grid.background = self.palette.background;
            }
            self.chrome.dark = dark;
        }
        self.refresh_preference_palettes();
        self.fit();
        self.changed();
        self.dirty = true;
        self.draw();
    }

    /// Gives the bars the `dark` style or not once the focused terminal's frame in the
    /// palette's colours comes, or a while later.
    fn await_dark(&mut self, dark: bool) {
        if self.dark_due.is_none() {
            self.dark_timer = Some(self.later(DARK_DUE, |app| {
                app.dark_timer = None;
                app.tint_pending = None;
                if let Some((dark, _)) = app.dark_due.take() {
                    app.chrome.dark = dark;
                    app.changed();
                    app.dirty = true;
                    app.draw();
                }
            }));
        }
        self.dark_due = Some((dark, self.grid.background));
    }

    /// Gives the bars the style they wait for once the focused terminal's colours changed.
    pub(super) fn take_due_dark(&mut self) {
        if let Some((dark, background)) = self.dark_due
            && self.grid.background != background
        {
            self.chrome.dark = dark;
            self.dark_due = None;
            self.dark_timer = None;
            self.changed();
        }
    }

    /// Loads the font the settings or the desktop name at the window's scale, among the
    /// fonts `installed` or those found before, drawing every glyph again.
    pub(super) fn load_fonts(&mut self, installed: Option<fontdb::Database>) {
        let mut choice = self.config.font_for(self.desktop.monospace.as_deref());
        choice.points *= ZOOM.powi(self.zoom);
        let scale = self.factor() as f32;
        let loaded = match installed {
            Some(installed) => Fonts::new(installed, &choice, scale),
            None => self.fonts.at(&choice, scale),
        };
        match loaded {
            Ok(fonts) => {
                self.fonts = fonts;
                self.atlas = self.atlas.next();
                self.top_band.invalidate_atlas(self.atlas.generation);
                self.refill_shown();
            }
            Err(error) => tracing::error!("loading fonts at scale {}: {error}", self.factor()),
        }
    }

    /// Takes a change in display scale factor and re-rasterises glyphs at the new scale.
    pub(super) fn scale_changed(&mut self, scale: f32) {
        let scale = scale.max(0.5);
        if (scale - self.scale).abs() > f32::EPSILON {
            self.scale = scale;
            self.load_fonts(None);
            self.fit();
            self.dirty = true;
            self.draw();
        }
    }

    /// Takes the desktop session's accent (`0xRRGGBB`) and surface tint fraction.
    pub(super) fn surface_changed(&mut self, accent: u32, tint: f32) {
        let tint = tint.clamp(0.0, 1.0);
        if self.session_accent == accent && self.surface_tint.to_bits() == tint.to_bits() {
            return;
        }
        let before = self.style();
        self.session_accent = accent;
        self.surface_tint = tint;
        self.accent = pack_rgb(accent);
        self.restyle(&before);
    }

    /// Takes the desktop session's dark/light scheme while `color-scheme = "system"`.
    pub(super) fn scheme_changed(&mut self, dark: bool) {
        if self.config.color_scheme == config::ColorScheme::System && self.desktop.dark != dark {
            let before = self.style();
            self.desktop.dark = dark;
            self.restyle(&before);
        }
    }
}
