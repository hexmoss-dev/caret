//! A window and the terminals it shows: the server's frames, keys, the pointer and
//! fingers, and the frames drawn on the render thread and put on screen through the
//! toolkit, which makes the rest of the window.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use caret_protocol::encode::Modifiers;
use caret_protocol::{Command, Rgb, SessionId, Size, TerminalId};
use meridian_toolkit::{
    About, AccessHandle, Cursor, CursorHandle, Display, FrameSink, ImeHandle, Program, Sender,
};

use crate::atlas::Atlas;
use crate::cli::Start;
use crate::config::{self, Config};
use crate::connection;
use crate::desktop::{self, Desktop};
use crate::fonts::{self, Fonts};
use crate::gpu::shared::{ARGB8888, SharedGpu};
use crate::grid::Grid;
use crate::notifications::Notifier;
use crate::palette::Palette;
use crate::presets::Preset;
#[cfg(test)]
use crate::render::Target;
use crate::render::{Presenter, Releaser, RenderThread, Rendered};
#[cfg(test)]
use crate::renderer::Job;
use crate::shortcuts::Shortcuts;
use crate::state::WindowState;
use crate::told;
use crate::tr;

/// The cells a window fits when it opens without a size of its own to open at.
const DEFAULT_CELLS: (u32, u32) = (80, 24);

/// How long the window waits, before its first frame, for the desktop's preferences,
/// from when it starts reading them. Without them it is drawn in the light style, so a
/// window on a dark desktop flashes light if they come later. A portal starting with the
/// session can take more than a second on a slow machine; a missing one answers at once,
/// and only one that hangs holds every window this long.
const DESKTOP_WAIT: Duration = Duration::from_secs(3);

/// Logical pixels between the terminals' edge and the cells.
const PADDING: u32 = 6;

/// Where Caret is made, which About offers to open.
const WEBSITE: &str = "https://github.com/hexmoss-dev/caret";

mod activation;
pub(crate) mod appearance;
mod attention;
mod blink;
mod clipboard;
mod confirm;
mod control;
mod gliding;
mod keyboard;
mod menu_bar;
mod menus;
mod pointer;
mod preferences;
mod presets;
mod rendering;
mod screen_reader;
mod scroll_bars;
mod search;
mod server_events;
pub(crate) mod sessions;
mod shortcut_list;
mod tabs;
mod text_input;
mod toast;
mod top_band;
mod touch;
mod view;

#[cfg(test)]
mod tests;

/// A question the window is waiting for the answer to.
enum Asked {
    Session,
    /// A session for the tab with this key to move to, in a window of its own.
    Window(TerminalId),
    /// A session to show in the window, with a tab of its own.
    SessionHere,
    /// A session to show in the window, for the tab with this key to move to.
    TabToSession(TerminalId),
    /// The sessions, to offer in the menu of the tab with this key, at this place.
    TabMenu(TerminalId, (f32, f32)),
    /// The sessions, to offer those the window does not show from the new tab button's
    /// menu at this place.
    NewMenu((f32, f32)),
    /// The sessions, to say at the start how many are detached.
    DetachedHint,
    /// The sessions, to refresh the toolbar detached indicator without showing a toast.
    DetachedCount,
    /// How many programs run in these detached sessions, to ask before closing them.
    CloseDetached {
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    },
    /// How many programs run in these selected sessions, to ask before closing them.
    CloseSelected {
        sessions: Vec<SessionId>,
        skipped_protected: u32,
    },
    /// The tabs protected from closing across every session.
    ProtectedTabs,
    /// What programs run in this session, to show before closing it.
    CloseSession(SessionId),
    /// What programs run in this session, to display in the Sessions dialog.
    SessionPrograms(SessionId),
    /// A tab, opened at this size, and the preset it is to take.
    Tab(Size, Option<Box<presets::Arrival>>),
    /// Where to start the panes of this preset.
    PresetBase(Preset),
    /// A pane's directory, and the command line running in it, for a layout being saved.
    SavedDirectory(TerminalId),
    SavedCommand(TerminalId),
    /// What a new tab runs, or a new pane, beside the focused one or under it.
    NextCommand(Option<bool>),
    /// A pane split from the focused one.
    Pane,
    /// A tab laid out by a preset.
    Arranged,
    /// Whether the text of the search this counts was found.
    Find(u32),
    /// The selected text, to offer as the clipboard or the primary selection.
    Copy {
        primary: bool,
    },
    /// The address under the pointer, to open.
    Link,
    /// Whether a program runs in the terminal, to close its pane or ask first.
    Busy(TerminalId),
    /// Whether a program runs in a pane of the tab with this key, to close it or ask
    /// first.
    TabBusy(TerminalId),
    /// Whether a program runs in this pane of the window's, to close the window or ask
    /// first.
    Closing(TerminalId),
    /// The sessions, to leave running those another client shows too when the window
    /// closes.
    ClosingShared,
    /// The link where the terminal's menu opens, at this point of the window.
    Menu((f32, f32)),
    /// The sessions, to list in the Sessions dialog.
    SessionList,
}

/// The window's display and rendering backend: live Vulkan + Wayland in production,
/// or an in-memory frame recorder in headless tests.
enum Backend {
    Live(Box<LiveBackend>),
    #[cfg(test)]
    Headless(HeadlessBackend),
}

impl Backend {
    #[cfg_attr(
        not(test),
        expect(
            clippy::unnecessary_wraps,
            reason = "test builds also have a Headless backend"
        )
    )]
    fn live_mut(&mut self) -> Option<&mut LiveBackend> {
        match self {
            Self::Live(live) => Some(live),
            #[cfg(test)]
            Self::Headless(_) => None,
        }
    }
}

struct LiveBackend {
    /// Ends first, letting go of its device.
    render: RenderThread,
    presenter: Presenter,
    releaser: Releaser,
    /// Where a render thread tells the window of its frames.
    render_told: told::Sender<Rendered>,
    display: Display,
}

#[cfg(test)]
pub(crate) struct HeadlessBackend {
    pub frames: Vec<(Job, Target)>,
    pub now: Instant,
}

#[cfg(test)]
impl Default for HeadlessBackend {
    fn default() -> Self {
        Self {
            frames: Vec::new(),
            now: Instant::now(),
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate part of the window's state"
)]
pub(crate) struct App {
    /// Ends first, letting go of its device.
    backend: Backend,
    /// The window itself, for what is left until later to reach it.
    me: Weak<RefCell<App>>,
    ui: Sender<view::Message>,
    /// What the loop follows for the window for as long as it is open.
    sources: Vec<meridian_loop::Source>,
    server: connection::Connection,
    asked: HashMap<u32, Asked>,
    /// The sessions whose tabs the window shows, each one's together in this order: the
    /// first is the one the window started with.
    sessions: Vec<SessionId>,
    /// The names the user gave sessions.
    session_names: HashMap<SessionId, String>,
    /// The colours the user gave sessions, by their place among those there are.
    session_colors: HashMap<SessionId, u8>,
    /// Last known `(tabs, panes)` counts for sessions listed by the server.
    session_counts: HashMap<SessionId, (u32, u32)>,
    /// Tabs known to be protected from closing, across every session.
    protected_tabs: BTreeSet<(SessionId, TerminalId)>,
    /// The key of each session's tab shown last, to show again when the session is.
    last_tabs: HashMap<SessionId, TerminalId>,
    /// The session whose tabs the menu open lists.
    popup: Option<SessionId>,
    /// A session on its way to this window, to show once it has a tab, and the session it
    /// takes the place of.
    arriving: Option<(SessionId, Option<SessionId>)>,
    tabs: Vec<tabs::Tab>,
    selected: usize,
    /// The tab the window opened, to show when the server tells of it.
    opened: Option<TerminalId>,
    /// The pane the window split off, to focus when the server tells of it.
    opened_pane: Option<TerminalId>,
    /// The pane the window took out to a tab of its own, to show when the server
    /// tells of it.
    moved_pane: Option<TerminalId>,
    /// Keys move, resize and close panes until the mode is left.
    control: bool,
    /// The tabs about to close once their panes say whether programs run in them.
    closing_tabs: Vec<confirm::TabClosing>,
    /// What the window's first tab runs, from the command line, until that is asked for.
    first: Option<Command>,
    /// The preset the window's first tab takes, from the command line.
    first_preset: Option<String>,
    /// A layout being saved, while its panes are asked about.
    saving: Option<presets::Saving>,
    /// The profile whose settings the window has over the others.
    profile: Option<String>,
    /// Counts searches, so that answers to ones the window moved past are dropped.
    searches: u32,
    /// What the dialog open asks to confirm.
    confirming: Option<confirm::Confirm>,
    /// Re-open the Sessions dialog when the current confirmation/rename dialog closes.
    return_to_sessions: bool,
    /// Re-open Preferences (with this `edit_profile` target) when the current confirmation closes.
    return_to_preferences: Option<bool>,
    /// Counts the commands started, so that a command's timer marks only its own.
    commands: u32,
    /// The window is about to close once its tabs say whether programs run in them.
    closing: Option<confirm::Closing>,
    fonts: Fonts,
    /// Steps the font is zoomed in, or out for fewer than none.
    zoom: i32,
    shortcuts: Shortcuts,
    atlas: Atlas,
    grid: Grid,
    palette: Palette,
    chrome: view::Chrome,
    config: Config,
    desktop: Desktop,
    /// The terminals' size in logical pixels, as the toolkit lays them out; none before
    /// it has.
    size: Option<(u32, u32)>,
    /// Where the terminals' corner is on the window, in logical pixels.
    placed: (f32, f32),
    /// The window's size the last time it was neither maximized nor full screen, to keep
    /// for the next window.
    floating_size: Option<(u32, u32)>,
    /// Device pixels to the logical one.
    scale: f32,
    /// The size of the grid the window fits, as last told to the server.
    grid_size: Option<Size>,
    /// Sends desktop notifications, from the first on.
    notifier: Option<Notifier>,
    modifiers: Modifiers,
    blink: blink::Blink,
    pointer: pointer::Pointer,
    touch: touch::Touch,
    /// The terminals have the keys.
    focused: bool,
    /// The compositor suspended the window (minimized or off-workspace).
    suspended: bool,
    /// The desktop's accent colour, packed as `#rrggbbaa`.
    accent: u32,
    /// The session accent (`0xRRGGBB`) and surface tint fraction from toolkit choices.
    session_accent: u32,
    surface_tint: f32,
    /// Previous grid background while waiting for a same-polarity surface-tint frame.
    tint_pending: Option<Rgb>,
    /// Something changed since the last frame was drawn.
    dirty: bool,
    /// Under-toolbar scrollback and split-divider transition across tab switches.
    top_band: top_band::TopBand,
    /// Fallback timer stepping `top_band` while a tab-switch band transition runs.
    top_band_timer: Option<meridian_loop::Source>,
    /// True inside a rebuilding `dispatch_message` call so `FrameSink` and `body()` stay in step.
    in_rebuild_update: bool,
    /// Defers `draw()` until the queued `Message::Changed` rebuilds `scrolled-header-band`.
    band_draw_deferred: bool,
    /// The timer that ends a scroll left between two rows.
    glide_rest: Option<meridian_loop::Source>,
    /// The frame held back for rows asked for, by its number, until they come or a timer
    /// lets it go.
    rows_due: Option<u32>,
    /// The style the bars take once the focused terminal's colours change from the
    /// background given, so that the two change in one frame.
    dark_due: Option<(bool, Rgb)>,
    dark_timer: Option<meridian_loop::Source>,
    /// How many frames have been held back, to tell the current hold from an earlier one
    /// whose timer still runs.
    rows_holds: u32,
    /// A frame is with the render thread, or on screen holding back the next until the
    /// compositor is done with the one before.
    waiting: bool,
    /// The atlas whose entries the render thread has, and how many of them.
    sent_glyphs: (u64, usize),
    /// When drawing last started again on a new device.
    render_renewed: Option<Instant>,
    told: screen_reader::Told,
    /// Where the input method shows what it composes, and the text it composes.
    ime: ImeHandle,
    ime_cell: Option<(f32, f32, f32, f32)>,
    preedit: Option<String>,
    cursor: CursorHandle,
    access: AccessHandle,
    /// The views were asked to be made again, and have not been since.
    change_sent: bool,
    /// The session accent and surface tint last sent from `Window::choices`.
    surface_told: Cell<Option<(u32, u32)>>,
    /// The session dark/light scheme last sent from view description while following system.
    scheme_told: Cell<Option<bool>>,
    /// Current floating toolbar height in logical pixels, tracked from style density and corners.
    toolbar_height: f32,
    /// The toolbar height bits last sent from `follow_style`.
    toolbar_height_told: Cell<Option<u32>>,
    #[cfg(test)]
    /// The style scheme last received in `body(cx)`, for verifying live toolkit restyling.
    pub(super) drawn_scheme: Cell<Option<meridian_toolkit::style::Scheme>>,
    /// The tab, or session, and window width last brought into sight on the toolbar.
    tab_revealed: Cell<Option<(view::TabKey, u32)>>,
    /// Active drag of a tab or session tab on the toolbar.
    tab_drag: Option<tabs::TabDrag>,
}

/// Runs a window for what `start` asks, until it closes.
pub fn run(start: Start) -> ExitCode {
    let profile = start.profile.clone();
    let config = Config::load(profile.as_deref());
    let window_state = WindowState::load();
    let (desktop_changes, desktop_changed) = match told::channel() {
        Ok(channel) => channel,
        Err(error) => {
            eprintln!("caret: following the desktop's preferences: {error}");
            return ExitCode::FAILURE;
        }
    };
    let reading = Instant::now();
    let first_desktop = desktop::follow(desktop_changes);
    let installed = fonts::installed();
    let desktop = match first_desktop.recv_timeout(DESKTOP_WAIT.saturating_sub(reading.elapsed())) {
        Ok(desktop) => desktop,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            tracing::warn!(
                "the settings portal did not answer within {DESKTOP_WAIT:?}: the window opens \
                 in the light style until it does"
            );
            Desktop::default()
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Desktop::default(),
    };
    let fonts = match Fonts::new(
        installed,
        &config.font_for(desktop.monospace.as_deref()),
        1.0,
    ) {
        Ok(fonts) => fonts,
        Err(error) => {
            eprintln!("caret: fonts: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (width, height) = window_state
        .size
        .unwrap_or_else(|| fitting(&fonts, DEFAULT_CELLS));
    let mut start = Some((start, config, desktop, fonts, desktop_changed, window_state));
    Program::new(crate::APP_ID)
        .name(tr!("terminal"))
        .size(width, height)
        .min_size(360, 200)
        .maximized(window_state.maximized)
        .about(about_info())
        .multi_instance()
        .run_on(move |ui, display| {
            let (start, config, desktop, fonts, desktop_changed, window_state) =
                start.take().expect("the window is made once");
            match App::new(start, config, desktop, fonts, &ui, display, window_state) {
                Ok(app) => {
                    App::listen(&app, desktop_changed);
                    view::Window { app }
                }
                Err(error) => {
                    eprintln!("caret: {error}");
                    std::process::exit(1);
                }
            }
        })
}

/// Metadata shared between `Program::about` and the hidden-toolbar About dialog.
pub(super) fn about_info() -> About {
    About::default()
        .icon(crate::APP_ID)
        .name(tr!("terminal"))
        .version(env!("CARGO_PKG_VERSION"))
        .website(WEBSITE)
        .issues(format!("{WEBSITE}/issues"))
        .license("GPL-3.0-or-later")
        .comments(tr!("about-summary"))
}

/// The window's size in logical pixels that fits `columns` by `lines` cells of `fonts`
/// at a scale of one, under the toolbar.
fn fitting(fonts: &Fonts, (columns, lines): (u32, u32)) -> (u32, u32) {
    let cell = fonts.cell();
    let toolbar =
        meridian_toolkit::toolbar_height(meridian_toolkit::style::Choices::default().corner_scale)
            .round() as u32;
    (
        columns * cell.width.unsigned_abs() + 2 * PADDING,
        lines * cell.height.unsigned_abs() + 2 * PADDING + toolbar,
    )
}

/// What keeps a window from opening.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("the terminal server: {0}")]
    Server(#[from] caret_protocol::client::ConnectError),
    #[error("Vulkan: {0}")]
    Gpu(#[from] crate::gpu::GpuError),
    #[error("starting the render thread: {0}")]
    Render(std::io::Error),
}

impl App {
    #[expect(
        clippy::too_many_lines,
        reason = "the window's state is set up field by field"
    )]
    fn new(
        start: Start,
        config: Config,
        desktop: Desktop,
        fonts: Fonts,
        ui: &Sender<view::Message>,
        display: &Display,
        window_state: WindowState,
    ) -> Result<Rc<RefCell<Self>>, AppError> {
        let (mut server, received) = connection::Connection::open(crate::APP_ID)?;
        let feedback = display.dmabuf_feedback();
        let modifiers: Vec<u64> = feedback
            .iter()
            .flat_map(|feedback| &feedback.tranches)
            .flat_map(|tranche| &tranche.formats)
            .filter(|&&(format, _)| format == ARGB8888)
            .map(|&(_, modifier)| modifier)
            .collect();
        let gpu = SharedGpu::new(feedback.map(|feedback| feedback.main_device), &modifiers)?;
        let (render_told, rendered) = told::channel().map_err(AppError::Render)?;
        let render = RenderThread::spawn(gpu, render_told.clone(), 0).map_err(AppError::Render)?;
        let releaser = render.releaser();
        let defaults = meridian_toolkit::style::Choices::default();
        let palette =
            appearance::palette(&config, &desktop, defaults.accent, defaults.surface_tint);
        server.send(&appearance::look(&config, &palette));
        let profile = start.profile.clone();
        let first_preset = start.preset.clone();
        let (asked, first) = server_events::begin(&mut server, start);
        let app = Rc::new_cyclic(|me| {
            RefCell::new(Self {
                backend: Backend::Live(Box::new(LiveBackend {
                    render,
                    presenter: Presenter::new(display.frame_sink()),
                    releaser,
                    render_told,
                    display: display.clone(),
                })),
                me: me.clone(),
                ui: ui.clone(),
                sources: Vec::new(),
                server,
                asked,
                sessions: Vec::new(),
                session_names: HashMap::new(),
                session_colors: HashMap::new(),
                session_counts: HashMap::new(),
                protected_tabs: BTreeSet::new(),
                last_tabs: HashMap::new(),
                popup: None,
                arriving: None,
                tabs: Vec::new(),
                selected: 0,
                opened: None,
                opened_pane: None,
                moved_pane: None,
                control: false,
                closing_tabs: Vec::new(),
                first: Some(first),
                first_preset,
                saving: None,
                profile,
                searches: 0,
                confirming: None,
                return_to_sessions: false,
                return_to_preferences: None,
                commands: 0,
                closing: None,
                fonts,
                zoom: 0,
                shortcuts: Shortcuts::new(
                    &config.keys,
                    config.presets.iter().map(|preset| preset.shortcut),
                ),
                atlas: Atlas::default(),
                grid: Grid::empty(palette.background),
                palette,
                chrome: view::Chrome {
                    title: tr!("terminal"),
                    header_bar: config.title_bar,
                    dark: config.dark(desktop.dark),
                    ..view::Chrome::default()
                },
                config,
                desktop,
                size: None,
                placed: (0.0, 0.0),
                floating_size: window_state.size,
                scale: 1.0,
                grid_size: None,
                notifier: None,
                modifiers: Modifiers::default(),
                blink: blink::Blink::default(),
                pointer: pointer::Pointer::default(),
                touch: touch::Touch::default(),
                focused: false,
                suspended: false,
                accent: pack_rgb(defaults.accent),
                session_accent: defaults.accent,
                surface_tint: defaults.surface_tint,
                tint_pending: None,
                dirty: true,
                top_band: top_band::TopBand::default(),
                top_band_timer: None,
                in_rebuild_update: false,
                band_draw_deferred: false,
                glide_rest: None,
                rows_due: None,
                dark_due: None,
                dark_timer: None,
                rows_holds: 0,
                waiting: false,
                sent_glyphs: (0, 0),
                render_renewed: None,
                told: screen_reader::Told::default(),
                ime: ImeHandle::new(),
                ime_cell: None,
                preedit: None,
                cursor: CursorHandle::new(Cursor::Text),
                access: AccessHandle::new(),
                change_sent: false,
                surface_told: Cell::new(None),
                scheme_told: Cell::new(None),
                toolbar_height: meridian_toolkit::toolbar_height(defaults.corner_scale),
                toolbar_height_told: Cell::new(None),
                #[cfg(test)]
                drawn_scheme: Cell::new(None),
                tab_revealed: Cell::new(None),
                tab_drag: None,
            })
        });
        {
            let mut window = app.borrow_mut();
            let me = window.me.clone();
            window.follow(rendered, move |rendered| {
                view::with(&me, |app| app.rendered(rendered));
            });
            let me = window.me.clone();
            window.follow(received, move |received| {
                view::with(&me, |app| app.received(received));
            });
        }
        Ok(app)
    }

    /// Hands what comes through `receiver` to `take` for as long as the window is open.
    fn follow<T: 'static>(&mut self, receiver: told::Receiver<T>, take: impl FnMut(T) + 'static) {
        match receiver.on(take) {
            Ok(source) => self.sources.push(source),
            Err(error) => tracing::warn!("waiting for what the window is told: {error}"),
        }
    }

    /// Takes changes to the settings and the desktop's preferences in the loop, and says
    /// at the start what is wrong with the settings.
    fn listen(app: &Rc<RefCell<Self>>, desktop_changed: told::Receiver<Desktop>) {
        let mut window = app.borrow_mut();
        let me = window.me.clone();
        window.follow(desktop_changed, move |desktop| {
            view::with(&me, |app| {
                let before = app.style();
                app.desktop = Desktop {
                    dark: app.scheme_told.get().unwrap_or(desktop.dark),
                    ..desktop
                };
                app.restyle(&before);
                app.restart_blink();
            });
        });
        match config::watch() {
            Ok(watch) => match watch.try_clone() {
                Ok(waited) => {
                    let me = window.me.clone();
                    let watched = meridian_loop::readable(waited, move || {
                        if config::changed(&watch) {
                            view::with(&me, App::settings_changed);
                        }
                        true
                    });
                    match watched {
                        Ok(source) => window.sources.push(source),
                        Err(error) => tracing::warn!("watching the settings: {error}"),
                    }
                }
                Err(error) => tracing::warn!("watching the settings: {error}"),
            },
            Err(error) => tracing::warn!("watching the settings: {error}"),
        }
        window.tell_wrong_presets();
        window.tell_unreadable_settings();
    }

    /// Calls `then` with the window after `delay`, for as long as the source it gives is
    /// kept.
    pub(super) fn later(
        &self,
        delay: Duration,
        then: impl FnOnce(&mut Self) + 'static,
    ) -> meridian_loop::Source {
        let me = self.me.clone();
        meridian_loop::after(delay, move || {
            view::with(&me, then);
        })
    }

    /// Calls `tick` with the window every `period`, for as long as the source it gives is
    /// kept.
    pub(super) fn every(
        &self,
        period: Duration,
        mut tick: impl FnMut(&mut Self) + 'static,
    ) -> meridian_loop::Source {
        let me = self.me.clone();
        meridian_loop::every(period, move || {
            view::with(&me, &mut tick);
        })
    }

    /// What hands the window a value later, once the loop is free: for what may answer at
    /// once, while the window is still busy asking.
    pub(super) fn deferred<T: 'static>(
        &self,
        then: impl FnOnce(&mut Self, T) + 'static,
    ) -> impl FnOnce(T) + 'static {
        let me = self.me.clone();
        move |value| {
            meridian_loop::idle(move || {
                view::with(&me, |app| then(app, value));
            });
        }
    }

    /// Closes the window, the program with it.
    fn quit(&self) {
        self.ui.close();
    }

    fn no_overlay_open(&self) -> bool {
        self.chrome.dialog.is_none()
            && self.chrome.sessions.is_none()
            && self.chrome.preferences.is_none()
            && self.chrome.menu.is_none()
            && self.chrome.search.is_none()
            && !self.chrome.about
            && !self.chrome.shortcut_list
    }

    /// Returns keyboard focus to the terminal when no overlay or find bar is open.
    pub(super) fn focus_terminal_if_clear(&self) {
        if !self.no_overlay_open() {
            return;
        }
        self.ui.focus("terminal");
    }

    #[cfg_attr(
        not(test),
        expect(
            clippy::unnecessary_wraps,
            reason = "test builds also have a Headless backend"
        )
    )]
    pub(super) fn display(&self) -> Option<&Display> {
        match &self.backend {
            Backend::Live(live) => Some(&live.display),
            #[cfg(test)]
            Backend::Headless(_) => None,
        }
    }

    #[cfg_attr(
        not(test),
        expect(
            clippy::unnecessary_wraps,
            reason = "test builds also have a Headless backend"
        )
    )]
    pub(super) fn frame_sink(&self) -> Option<&FrameSink> {
        match &self.backend {
            Backend::Live(live) => Some(&live.presenter.sink),
            #[cfg(test)]
            Backend::Headless(_) => None,
        }
    }

    pub(super) fn now(&self) -> Instant {
        match &self.backend {
            Backend::Live(_) => Instant::now(),
            #[cfg(test)]
            Backend::Headless(headless) => headless.now,
        }
    }

    #[cfg(test)]
    pub(super) fn advance_clock(&mut self, delta: Duration) -> Instant {
        match &mut self.backend {
            Backend::Live(_) => Instant::now(),
            Backend::Headless(headless) => {
                headless.now += delta;
                headless.now
            }
        }
    }
}

/// Opens another window, a program of its own, which takes the focus with `token`.
pub fn new_window(arguments: &[impl AsRef<OsStr>], token: Option<&str>) {
    let started = std::env::current_exe().and_then(|program| {
        let mut command = std::process::Command::new(on_disk(program));
        command.args(arguments).process_group(0);
        match token {
            Some(token) => command.env("XDG_ACTIVATION_TOKEN", token),
            None => command.env_remove("XDG_ACTIVATION_TOKEN"),
        };
        command.spawn()
    });
    match started {
        // Waited for, so that it leaves no zombie when it ends.
        Ok(mut window) => {
            std::thread::spawn(move || window.wait());
        }
        Err(error) => tracing::warn!("opening a window: {error}"),
    }
}

/// Where the running program's file is now. Once an update has replaced it, the kernel
/// names the old one's path with ` (deleted)` after it, and the new one is at the path.
fn on_disk(program: PathBuf) -> PathBuf {
    match program.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
        Some(path) => PathBuf::from(OsStr::from_bytes(path)),
        None => program,
    }
}

/// Packs a `0xRRGGBB` color as opaque `#rrggbbaa` for Vulkan quads.
pub(super) const fn pack_rgb(color: u32) -> u32 {
    ((color & 0x00ff_ffff) << 8) | 0xff
}
