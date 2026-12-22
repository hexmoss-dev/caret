//! A window and the terminals it shows: the server's frames, keys, the pointer and
//! fingers, and the frames drawn on the render thread and put on screen through the
//! toolkit, which makes the rest of the window.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ffi::OsStr;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use caret_protocol::encode::{self, Modifiers, Press};
use caret_protocol::{
    Answer, Bytes, Command, Message, Options, Question, Request, Rgb, Scroll, Select, SessionId,
    Size, TerminalId,
};
use meridian_toolkit::{
    About, AccessHandle, Cursor, CursorHandle, Display, FrameSink, ImeHandle, Keystroke,
    Modifiers as Held, Program, Sender, WindowGeometry,
};

use crate::atlas::Atlas;
use crate::cli::{Attach, Start};
use crate::config::{self, Config, FontChoice};
use crate::connection::{self, Received};
use crate::desktop::{self, Desktop};
use crate::fonts::{self, Fonts};
use crate::gpu::shared::{ARGB8888, SharedGpu};
use crate::grid::{Grid, packed};
use crate::notifications::Notifier;
use crate::palette::Palette;
use crate::panes::{Direction, Placed};
use crate::presets::Preset;
use crate::render::{Presenter, Releaser, RenderThread, Rendered, Shown, Target};
use crate::renderer::{CURSOR_FOCUSED, CURSOR_WIDE, Constants, Job, PaneJob, Quad};
use crate::shortcuts::{Action, Shortcuts};
use crate::state::WindowState;
use crate::told;
use crate::tr;

/// The cells a window fits when it opens without a size of its own to open at.
const DEFAULT_CELLS: (u32, u32) = (80, 24);

/// How much larger the font is for each step it is zoomed in, and the most steps.
const ZOOM: f32 = 1.1;
const ZOOM_STEPS: i32 = 12;

/// How long the window waits, before its first frame, for the desktop's preferences,
/// from when it starts reading them. Without them it is drawn in the light style, so a
/// window on a dark desktop flashes light if they come later. A portal starting with the
/// session can take more than a second on a slow machine; a missing one answers at once,
/// and only one that hangs holds every window this long.
const DESKTOP_WAIT: Duration = Duration::from_secs(3);

/// How long the bars keep their style for the terminal's frame in new colours, which a
/// program that set a background of its own never sends.
const DARK_DUE: Duration = Duration::from_millis(100);

/// How long after drawing on a new device the window ends rather than tries another, if
/// drawing fails again.
const RENEWED_RENDER_HOLDS: Duration = Duration::from_mins(1);

/// Logical pixels between the terminals' edge and the cells.
const PADDING: u32 = 6;

/// Where Caret is made, which About offers to open.
const WEBSITE: &str = "https://github.com/hexmoss-dev/caret";

mod activation;
mod attention;
mod blink;
mod clipboard;
mod confirm;
mod control;
mod gliding;
mod menus;
mod pointer;
mod preferences;
mod presets;
mod screen_reader;
mod scroll_bars;
mod search;
pub(crate) mod sessions;
mod shortcut_list;
mod tabs;
mod text_input;
mod toast;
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
#[derive(Default)]
pub(crate) struct HeadlessBackend {
    pub frames: Vec<(Job, Target)>,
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
        let palette = palette(&config, &desktop, defaults.accent, defaults.surface_tint);
        server.send(&look(&config, &palette));
        let profile = start.profile.clone();
        let first_preset = start.preset.clone();
        let (asked, first) = begin(&mut server, start);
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
}

/// Asks the server for a new session, or to show the one `start` names, and what the
/// first tab of a new one runs.
fn begin(server: &mut connection::Connection, start: Start) -> (HashMap<u32, Asked>, Command) {
    let mut asked = HashMap::new();
    if let Attach::Session(session) = start.attach {
        server.send(&Request::Attach { session });
        return (asked, Command::default());
    }
    asked.insert(server.ask(Question::NewSession), Asked::Session);
    asked.insert(server.ask(Question::Sessions), Asked::DetachedHint);
    let directory = start.directory.map(|directory| {
        let directory = std::env::current_dir().unwrap_or_default().join(directory);
        Bytes(directory.into_os_string().into_vec())
    });
    let first = Command {
        hold: !start.command.is_empty(),
        argv: start.command,
        directory,
        env: Vec::new(),
    };
    (asked, first)
}

/// A pane as a frame draws it.
struct ShownPane {
    terminal: TerminalId,
    constants: Constants,
    area: ash::vk::Rect2D,
    /// It is drawn up from its place, which shows the row under its view.
    below: bool,
    moving: bool,
}

/// The rows that changed in each pane `shown`, drawn with its constants: `window`'s
/// cells for the focused pane of `tab`, the pane's own for the others.
fn pane_jobs(
    window: &mut Grid,
    tab: Option<&mut tabs::Tab>,
    shown: Vec<ShownPane>,
) -> Vec<PaneJob> {
    let mut window = Some(window);
    let mut others: HashMap<TerminalId, &mut Grid> = tab
        .map(|tab| {
            let focused = tab.focused;
            tab.panes
                .iter_mut()
                .filter(|(terminal, _)| **terminal != focused)
                .map(|(terminal, pane)| (*terminal, &mut pane.grid))
                .collect()
        })
        .unwrap_or_default();
    shown
        .into_iter()
        .filter_map(|pane| {
            let grid = others.remove(&pane.terminal).or_else(|| window.take())?;
            let columns = grid.columns;
            let rows = grid
                .take_stale()
                .into_iter()
                .map(|line| {
                    (
                        line,
                        grid.cells[line * columns..(line + 1) * columns].to_vec(),
                    )
                })
                .collect();
            Some(PaneJob {
                terminal: pane.terminal.0,
                columns,
                lines: grid.above + grid.lines + 1,
                drawn: grid.above + grid.lines + usize::from(pane.below),
                area: pane.area,
                moving: pane.moving,
                rows,
                constants: pane.constants,
            })
        })
        .collect()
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
fn palette(config: &Config, desktop: &Desktop, accent: u32, surface_tint: f32) -> Palette {
    let dark = config.dark(desktop.dark);
    let name = if dark {
        &config.dark_scheme
    } else {
        &config.light_scheme
    };
    Palette::named_in(name, &surface_style(dark, accent, surface_tint))
}

/// Tells the server how to show the window's terminals.
fn look(config: &Config, palette: &Palette) -> Request {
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
    fn received(&mut self, received: Received) {
        let message = match received {
            Received::Message(message) => message,
            Received::Lost(reason) => {
                tracing::error!("lost the terminal server: {reason}");
                self.quit();
                return;
            }
        };
        match message {
            Message::Answer { id, answer } => self.answered(id, answer),
            Message::Frame { terminal, frame } => self.tab_frame(terminal, frame),
            Message::Clipboard {
                terminal,
                primary,
                text,
            } if self.tab_of(terminal).is_some() => self.copy(text, primary),
            Message::Title { terminal, title } => self.tab_titled(terminal, title),
            Message::Bell { terminal } => self.bell(terminal),
            Message::Failed { terminal, reason } => {
                tracing::warn!("terminal {terminal:?} failed: {reason}");
                self.toast(tr!("terminal-program-failed"));
            }
            Message::Notification {
                terminal,
                title,
                body,
            } => self.program_notification(terminal, title, body),
            Message::CommandStarted { terminal } => self.command_started(terminal),
            Message::CommandFinished {
                terminal,
                seconds,
                status,
            } => {
                self.command_ended(terminal);
                self.command_finished(terminal, seconds, status);
            }
            Message::TabNamed { terminal, name } => self.tab_named(terminal, name),
            Message::TabProtected {
                terminal,
                protected,
            } => self.tab_protected(terminal, protected),
            Message::TabMoved {
                session,
                terminal,
                index,
            } if self.sessions.contains(&session) => self.tab_moved(terminal, index),
            // A window started on a session it was handed learns it is shown here.
            Message::Attached { session, tabs }
                if self.sessions.is_empty() || self.sessions.contains(&session) =>
            {
                if !self.sessions.contains(&session) {
                    self.sessions.push(session);
                }
                for (index, tab) in (0..).zip(tabs) {
                    self.tab_opened(session, index, tab);
                }
                self.open_first_tab();
                self.session_arrived();
            }
            Message::TabOpened {
                session,
                index,
                tab,
            } if self.sessions.contains(&session) => {
                self.tab_opened(session, index, tab);
                self.session_arrived();
            }
            Message::TabClosed { session, terminal } if self.sessions.contains(&session) => {
                self.tab_closed(terminal);
            }
            Message::SessionClosed { session } => self.session_closed(session),
            Message::DetachSession { session } if self.sessions.contains(&session) => {
                self.detach_session(session);
            }
            Message::Layout { session, tab, root } if self.sessions.contains(&session) => {
                self.tab_layout(tab, root);
            }
            Message::ShowSession { session } => self.show_session(session),
            Message::SessionNamed { session, name } => {
                match name {
                    Some(name) => self.session_names.insert(session, name),
                    None => self.session_names.remove(&session),
                };
                self.retitle();
            }
            Message::SessionColored { session, color } => {
                match color {
                    Some(color) => self.session_colors.insert(session, color),
                    None => self.session_colors.remove(&session),
                };
                self.retitle();
            }
            Message::SessionRemembered {
                session,
                tab,
                profile,
            } if self.sessions.contains(&session) => {
                self.take_up_session(session, tab, profile);
            }
            _ => {}
        }
    }

    /// Does what the window asked the question `id` for with its answer.
    /// Does what the new `session` was asked for.
    fn session_made(&mut self, asked: &Asked, session: SessionId) {
        match *asked {
            Asked::Window(key) => self.tab_into_window(key, session),
            Asked::SessionHere => {
                if self.grid_size.is_none() {
                    self.server.send(&Request::CloseSession { session });
                    return;
                }
                self.arrive(session);
                self.sessions.push(session);
                self.server.send(&Request::Attach { session });
                self.open_tab_in(session, Command::default());
            }
            Asked::TabToSession(key) => {
                if self.tab_of(key).is_none() {
                    self.server.send(&Request::CloseSession { session });
                    return;
                }
                self.sessions.push(session);
                self.server.send(&Request::Attach { session });
                self.move_tab_to(key, session, 0);
            }
            _ => {}
        }
    }

    fn tab_opened_answer(
        &mut self,
        size: Size,
        arrival: Option<&presets::Arrival>,
        terminal: TerminalId,
    ) {
        self.opened = Some(terminal);
        if let Some(arrival) = arrival {
            self.arrange(terminal, &arrival.preset, &arrival.base);
        }
        // The window may have changed size while the tab was opening.
        if let Some(now) = self.grid_size.filter(|&now| now != size) {
            self.server.send(&Request::Resize {
                terminal,
                size: now,
            });
        }
    }

    fn apply_protected_tabs_answer(&mut self, tabs: Vec<(SessionId, TerminalId)>) {
        self.protected_tabs = tabs.into_iter().collect();
        if let Some(mut sheet) = self.chrome.sessions.take() {
            for row in &mut sheet.rows {
                row.protected_tabs = self.session_protected_count(row.session);
            }
            self.chrome.sessions = Some(sheet);
            self.changed();
        }
    }

    fn answer_session_question(&mut self, asked: Asked, answer: Answer) -> Option<(Asked, Answer)> {
        match (asked, answer) {
            (Asked::Session, Answer::Session { session }) => {
                self.sessions.push(session);
                self.server.send(&Request::Attach { session });
                self.open_first_tab();
            }
            (
                asked @ (Asked::Window(_) | Asked::SessionHere | Asked::TabToSession(_)),
                Answer::Session { session },
            ) => self.session_made(&asked, session),
            (Asked::NewMenu(at), Answer::SessionList { sessions }) => {
                self.new_menu(&sessions, at);
            }
            (Asked::TabMenu(key, at), Answer::SessionList { sessions }) => {
                let sections = self.tab_sections(key, &sessions);
                self.show_menu(sections, at);
            }
            (Asked::DetachedHint, Answer::Sessions { sessions }) => {
                self.hint_detached(&sessions);
            }
            (Asked::DetachedCount, Answer::Sessions { sessions }) => {
                self.update_detached_count(&sessions);
            }
            (Asked::SessionList, Answer::SessionList { sessions }) => {
                self.sessions_menu(&sessions);
            }
            (Asked::ProtectedTabs, Answer::ProtectedTabs { tabs }) => {
                self.apply_protected_tabs_answer(tabs);
            }
            (Asked::SessionPrograms(session), Answer::ProgramNames { programs }) => {
                self.session_programs(session, programs);
            }
            pair => return Some(pair),
        }
        None
    }

    fn answer_terminal_question(
        &mut self,
        asked: Asked,
        answer: Answer,
    ) -> Option<(Asked, Answer)> {
        match (asked, answer) {
            (Asked::NextCommand(None), Answer::Command { command }) => self.open_tab(command),
            (Asked::NextCommand(None), _) => self.open_tab(Command::default()),
            (Asked::NextCommand(Some(vertical)), Answer::Command { command }) => {
                self.open_pane(vertical, command);
            }
            (Asked::NextCommand(Some(vertical)), _) => {
                self.open_pane(vertical, Command::default());
            }
            (Asked::Pane, Answer::Opened { terminal }) => self.opened_pane = Some(terminal),
            (Asked::Find(search), Answer::Found { found }) => self.found(search, found),
            (Asked::Copy { primary }, Answer::Text { text }) => {
                if let Some(text) = text.filter(|text| !text.is_empty()) {
                    self.copy(text, primary);
                }
            }
            (Asked::PresetBase(preset), answer) => {
                let base = match answer {
                    Answer::Command { command } => command,
                    _ => Command::default(),
                };
                self.preset_from(&preset, base);
            }
            (Asked::SavedDirectory(terminal), answer) => self.saved_directory(terminal, answer),
            (Asked::SavedCommand(terminal), answer) => self.saved_command(terminal, answer),
            (Asked::Tab(size, arrival), Answer::Opened { terminal }) => {
                self.tab_opened_answer(size, arrival.as_deref(), terminal);
            }
            (Asked::Link, Answer::Link { uri }) => {
                if let Some(uri) = uri {
                    self.ui.open(uri);
                }
            }
            (Asked::Menu(at), Answer::Link { uri }) => self.terminal_menu(at, uri),
            (Asked::Menu(at), _) => self.terminal_menu(at, None),
            pair => return Some(pair),
        }
        None
    }

    fn answer_close_question(&mut self, asked: Asked, answer: Answer) {
        let count = match &answer {
            Answer::Programs { count } => Some(*count),
            _ => None,
        };
        match (asked, answer) {
            (Asked::Busy(terminal), answer) => self.busy(terminal, answer),
            (Asked::TabBusy(key), answer) => self.tab_busy(key, answer),
            (Asked::Closing(terminal), answer) => self.closing_busy(terminal, &answer),
            (Asked::ClosingShared, answer) => self.closing_shared(&answer),
            (
                Asked::CloseDetached {
                    sessions,
                    skipped_protected,
                },
                _,
            ) => self.confirm_close_detached(sessions, skipped_protected, count),
            (
                Asked::CloseSelected {
                    sessions,
                    skipped_protected,
                },
                _,
            ) => self.confirm_close_selected(sessions, skipped_protected, count),
            (Asked::CloseSession(session), Answer::ProgramNames { programs }) => {
                self.confirm_close_session(session, Some(&programs));
            }
            (Asked::CloseSession(session), _) => self.confirm_close_session(session, None),
            // The session may have closed before the server took the question up.
            (
                Asked::Copy { .. }
                | Asked::Find(_)
                | Asked::Link
                | Asked::Pane
                | Asked::Tab(..)
                | Asked::Arranged
                | Asked::DetachedCount
                | Asked::ProtectedTabs
                | Asked::SessionPrograms(_),
                _,
            ) => {}
            (_, answer) => {
                tracing::error!("the server answered {answer:?}");
                self.quit();
            }
        }
    }

    fn answered(&mut self, id: u32, answer: Answer) {
        let Some(asked) = self.asked.remove(&id) else {
            return;
        };
        let Some((asked, answer)) = self.answer_session_question(asked, answer) else {
            return;
        };
        let Some((asked, answer)) = self.answer_terminal_question(asked, answer) else {
            return;
        };
        self.answer_close_question(asked, answer);
    }

    /// Drops `session` from an open Sessions dialog and detaches its tabs if shown here.
    fn session_closed(&mut self, session: SessionId) {
        self.session_counts.remove(&session);
        self.protected_tabs.retain(|&(listed, _)| listed != session);
        let was_detached_row = self.chrome.sessions.as_ref().is_some_and(|sheet| {
            sheet.rows.iter().any(|row| {
                row.session == session && row.placement == view::SessionPlacement::Detached
            })
        });
        if let Some(sheet) = &mut self.chrome.sessions {
            sheet.rows.retain(|row| row.session != session);
            sheet.selected.remove(&session);
            self.changed();
        }
        if was_detached_row {
            self.chrome.detached = self.chrome.detached.saturating_sub(1);
            self.changed();
        }
        if self.sessions.contains(&session) {
            self.session_gone(session, false);
        } else {
            let id = self.server.ask(Question::Sessions);
            self.asked.insert(id, Asked::DetachedCount);
        }
    }

    /// Starts the atlas again with what is on screen once glyphs scrolled away fill it.
    fn renew_full_atlas(&mut self) {
        if !self.atlas.full {
            return;
        }
        tracing::debug!("starting the glyph atlas again");
        self.atlas = self.atlas.next();
        self.refill_shown();
        if self.atlas.full {
            tracing::warn!("the glyphs on screen do not fit the atlas");
            // Left set, every frame would start the atlas again to no avail.
            self.atlas.full = false;
        }
    }

    /// Goes by the settings files as they are now, if they can be read.
    fn settings_changed(&mut self) {
        let loaded = Config::load(self.profile.as_deref());
        self.reconfigure(self.config.reloaded(loaded));
        self.tell_unreadable_settings();
    }

    /// Says why the settings file is not being used, if it is not.
    fn tell_unreadable_settings(&mut self) {
        if let Some(why) = self.config.unreadable.clone() {
            self.toast(tr!("settings-unreadable", why = &why));
        }
    }

    /// Applies settings changed while the window is open; the others are read when used.
    fn reconfigure(&mut self, config: Config) {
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
    fn style(&self) -> (FontChoice, Request) {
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
    fn restyle(&mut self, before: &(FontChoice, Request)) {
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
    fn take_due_dark(&mut self) {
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
    fn load_fonts(&mut self, installed: Option<fontdb::Database>) {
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
                self.refill_shown();
            }
            Err(error) => tracing::error!("loading fonts at scale {}: {error}", self.factor()),
        }
    }

    /// Ends the window, and its session unless `detach` keeps it running for another
    /// window to show.
    fn end(&mut self, detach: bool) {
        self.end_keeping(detach, &[]);
    }

    /// Closes the window as `end` does, leaving the sessions in `shown_elsewhere` running.
    fn end_keeping(&mut self, detach: bool, shown_elsewhere: &[SessionId]) {
        WindowState {
            size: self.floating_size,
            maximized: self.chrome.maximized,
        }
        .save();
        for session in self.sessions.clone() {
            if detach || shown_elsewhere.contains(&session) || self.session_is_protected(session) {
                self.leave_session(session);
            } else {
                self.server.send(&Request::CloseSession { session });
            }
        }
        self.server.finish();
        self.quit();
    }

    /// Asks for the window's first tab once there is a session and a size to give it.
    fn open_first_tab(&mut self) {
        if self.sessions.is_empty() || self.grid_size.is_none() {
            return;
        }
        if !self.tabs.is_empty() {
            return;
        }
        if let Some(first) = self.first.take() {
            match self.first_preset.take() {
                Some(name) => self.open_first_preset(&name, first),
                None => self.open_tab(first),
            }
        }
    }

    /// Whether the floating toolbar is currently shown.
    pub(super) fn toolbar_visible(&self) -> bool {
        self.chrome.header_bar && !self.chrome.fullscreen
    }

    /// Logical pixels reserved at the top of the window for the floating toolbar.
    pub(super) fn top_inset(&self) -> u32 {
        if self.toolbar_visible() {
            self.toolbar_height.round().max(0.0) as u32
        } else {
            0
        }
    }

    /// Scrollback rows needed above viewport row 0 to fill behind the floating toolbar.
    pub(super) fn above_rows(&self) -> usize {
        const MAX_ABOVE: usize = 16;
        let inset = self.top_inset();
        if inset == 0 {
            return 0;
        }
        let pixels = self.device(inset + PADDING);
        let cell = self.fonts.cell().height.max(1).unsigned_abs();
        (pixels.div_ceil(cell) as usize + 1).min(MAX_ABOVE)
    }

    /// Whether any top-row pane currently has scrollback rows flowing behind the toolbar.
    pub(super) fn has_output_under_toolbar(&self) -> bool {
        if !self.toolbar_visible() {
            return false;
        }
        let Some(area) = self.area() else {
            return false;
        };
        self.placed().panes.iter().any(|&(terminal, rect)| {
            rect.y == area.y
                && self.grid_of(terminal).is_some_and(|grid| {
                    !grid.mode.contains(caret_protocol::Mode::ALT_SCREEN)
                        && grid.history > grid.offset
                })
        })
    }

    pub(super) fn sync_scrolled_past_top(&mut self) {
        let past_top = self.has_output_under_toolbar();
        if self.chrome.scrolled_past_top != past_top {
            self.chrome.scrolled_past_top = past_top;
            self.changed();
        }
    }

    pub(super) fn toolbar_height_changed(&mut self, height: f32) {
        if !height.is_finite() || height <= 0.0 || self.toolbar_height.to_bits() == height.to_bits()
        {
            return;
        }
        self.toolbar_height = height;
        self.fit();
        if self.chrome.search.is_some() {
            self.changed();
        }
        self.dirty = true;
        self.draw();
    }

    /// Fits the panes to the window, telling the server of those whose size changes.
    pub(super) fn fit(&mut self) {
        let Some(area) = self.area() else {
            return;
        };
        let size = self.size_of(area);
        for index in 0..self.tabs.len() {
            self.resize_panes(index);
        }
        if self.grid_size != Some(size) {
            self.grid_size = Some(size);
            self.open_first_tab();
        }
        self.sync_scrolled_past_top();
    }

    /// Device pixels to the logical one.
    fn factor(&self) -> f64 {
        f64::from(self.scale)
    }

    /// The device pixels `logical` pixels take.
    fn device(&self, logical: u32) -> u32 {
        (f64::from(logical) * self.factor()).round() as u32
    }

    /// Where the focused pane's first cell's top left is, in device pixels from the
    /// terminals' corner.
    fn origin(&self) -> (i32, i32) {
        let placed = self.placed();
        self.terminal()
            .and_then(|terminal| placed.rect(terminal))
            .or_else(|| self.area())
            .map_or((0, 0), |rect| (rect.x, rect.y))
    }

    /// Takes how the compositor shows the window: active, maximized, full screen,
    /// suspended, its logical size (kept for the next window while it floats),
    /// and its display scale factor.
    pub(super) fn geometry_changed(&mut self, geometry: &WindowGeometry) {
        let state = geometry.state;
        let floating = !state.maximized && !state.fullscreen;
        if floating && geometry.width > 0.0 && geometry.height > 0.0 {
            self.floating_size = Some((
                geometry.width.round() as u32,
                geometry.height.round() as u32,
            ));
        }
        if (self.chrome.maximized, self.chrome.fullscreen) != (state.maximized, state.fullscreen) {
            let was_fullscreen = self.chrome.fullscreen;
            self.chrome.maximized = state.maximized;
            self.chrome.fullscreen = state.fullscreen;
            if self.chrome.fullscreen != was_fullscreen {
                self.fit();
                self.dirty = true;
                self.draw();
            }
            self.changed();
        }
        if state.active != self.chrome.active {
            self.chrome.active = state.active;
            if state.active {
                self.attended();
            }
        }
        if state.suspended != self.suspended {
            self.suspended = state.suspended;
            self.restart_blink();
        }
        if geometry.scale.is_finite() && geometry.scale > 0.0 {
            self.scale_changed(geometry.scale);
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

    /// Takes where the toolkit laid the terminals out, in logical pixels on the window.
    fn placed_at(&mut self, (x, y): (f32, f32), (width, height): (f32, f32)) {
        self.placed = (x, y);
        let size = (
            width.round().max(1.0) as u32,
            height.round().max(1.0) as u32,
        );
        if self.size != Some(size) {
            self.size = Some(size);
            self.fit();
            self.dirty = true;
            self.draw();
        }
    }

    /// What `grid`'s pane at `origin` is drawn with in a surface `width` by `height`, its
    /// cursor filled if it is `focused`.
    fn constants(
        &self,
        grid: &Grid,
        (origin_x, origin_y): (i32, i32),
        focused: bool,
        (width, height): (u32, u32),
    ) -> Constants {
        let cell = self.fonts.cell();
        let (cursor_column, cursor_line, cursor_shape) = match grid.cursor {
            Some(cursor) => {
                let mut shape = cursor.shape as u32;
                if cursor.wide {
                    shape |= CURSOR_WIDE;
                }
                if focused && self.focused {
                    shape |= CURSOR_FOCUSED;
                }
                if shape & CURSOR_FOCUSED != 0 && grid.cursor_blinks && self.blink.hidden {
                    (-1, -1, 0)
                } else {
                    (
                        i32::from(cursor.point.column),
                        grid.above as i32 + i32::from(cursor.point.line),
                        shape,
                    )
                }
            }
            None => (-1, -1, 0),
        };
        Constants {
            viewport_width: width as f32,
            viewport_height: height as f32,
            cell_width: cell.width,
            cell_height: cell.height,
            origin_x,
            origin_y,
            columns: grid.columns as u32,
            pass: 0,
            cursor_column,
            cursor_line,
            cursor_shape,
            cursor_color: packed(grid.cursor_color),
            background: packed(grid.background),
            selection: packed(self.palette.selection),
            baseline: cell.baseline,
            underline_top: cell.underline,
            underline_thickness: cell.underline_thickness,
            strikeout_top: cell.strikeout,
            strikeout_thickness: cell.strikeout_thickness,
            first: 0,
        }
    }

    /// What the render thread says of the frames it draws.
    fn rendered(&mut self, rendered: Rendered) {
        let Some(live) = self.backend.live_mut() else {
            return;
        };
        match rendered {
            Rendered::Images { generation, images } => {
                if let Err(error) = live.presenter.take_images(generation, images) {
                    self.render_failed(&error.to_string());
                }
            }
            Rendered::Frame { generation, drawn } => {
                let shown =
                    live.presenter
                        .present(generation, drawn, &live.releaser, &live.render_told);
                match shown {
                    Ok(Shown::Ready) => self.frame_done(),
                    Ok(Shown::Waits) => {}
                    Err(error) => self.render_failed(&error.to_string()),
                }
            }
            Rendered::Unchanged => self.frame_done(),
            Rendered::Released { generation, image } => {
                if live.presenter.released(generation, image) {
                    self.frame_done();
                }
            }
            Rendered::Failed(error) => self.render_failed(&error),
        }
    }

    /// The last frame is on screen and the next can be drawn.
    fn frame_done(&mut self) {
        self.waiting = false;
        self.step_glides();
        self.draw();
    }

    fn render_failed(&mut self, error: &str) {
        if !self.renew_render(error) {
            tracing::error!("drawing the window: {error}");
            self.quit();
        }
    }

    /// Draws on a new device after drawing failed, as it does once a suspend or a reset of
    /// the GPU loses the device; whether it could. Once in [`RENEWED_RENDER_HOLDS`], so
    /// that a device failing over and over ends the window.
    fn renew_render(&mut self, error: &str) -> bool {
        if self
            .render_renewed
            .is_some_and(|renewed| renewed.elapsed() < RENEWED_RENDER_HOLDS)
        {
            return false;
        }
        let Some(live) = self.backend.live_mut() else {
            return false;
        };
        tracing::warn!("drawing the window: {error}; starting again on a new device");
        live.render.stop();
        let feedback = live.display.dmabuf_feedback();
        let modifiers: Vec<u64> = feedback
            .iter()
            .flat_map(|feedback| &feedback.tranches)
            .flat_map(|tranche| &tranche.formats)
            .filter(|&&(format, _)| format == ARGB8888)
            .map(|&(_, modifier)| modifier)
            .collect();
        let gpu = match SharedGpu::new(feedback.map(|feedback| feedback.main_device), &modifiers) {
            Ok(gpu) => gpu,
            Err(error) => {
                tracing::error!("starting a new device: {error}");
                return false;
            }
        };
        let spawned =
            RenderThread::spawn(gpu, live.render_told.clone(), live.presenter.generation());
        live.render = match spawned {
            Ok(render) => render,
            Err(error) => {
                tracing::error!("starting to draw again: {error}");
                return false;
            }
        };
        live.releaser = live.render.releaser();
        self.render_renewed = Some(Instant::now());
        // The new device has none of the glyphs or rows the last one was sent.
        self.atlas = self.atlas.next();
        self.refill_shown();
        self.waiting = false;
        self.dirty = true;
        self.draw();
        true
    }

    /// Hands the render thread a frame if one is due.
    fn draw(&mut self) {
        let Some((width, height)) = self.size else {
            return;
        };
        if !self.dirty || self.waiting || self.rows_due.is_some() {
            return;
        }
        self.waiting = true;
        self.dirty = false;
        let started = Instant::now();
        let (surface_width, surface_height) = (self.device(width), self.device(height));
        let placed = self.placed();
        let focused = self.terminal();
        let shown = self.shown_panes(&placed, (surface_width, surface_height));
        let constants = shown
            .iter()
            .find(|pane| Some(pane.terminal) == focused)
            .map_or(shown[0].constants, |pane| pane.constants);
        self.place_text_input();
        if self.atlas.full {
            self.renew_full_atlas();
        }
        let mut quads = self.dividers(&placed);
        quads.extend(self.bar_quads(&placed));
        quads.extend(self.control_ring(&placed));
        quads.extend(self.landing_quad(&placed));
        let panes = pane_jobs(&mut self.grid, self.tabs.get_mut(self.selected), shown);
        let (generation, sent) = self.sent_glyphs;
        let from = if generation == self.atlas.generation {
            sent
        } else {
            0
        };
        let job = Job {
            panes,
            generation: self.atlas.generation,
            entries: self.atlas.entries[from.min(self.atlas.entries.len())..].to_vec(),
            uploads: std::mem::take(&mut self.atlas.uploads),
            constants,
            quads,
            under: 0,
            // The page under the frame is the terminal's background, at its opacity.
            background: [0.0; 4],
        };
        self.sent_glyphs = (self.atlas.generation, self.atlas.entries.len());
        let target = Target {
            width: surface_width,
            height: surface_height,
            built: started.elapsed(),
        };
        match &mut self.backend {
            Backend::Live(live) => live.render.draw(job, target),
            #[cfg(test)]
            Backend::Headless(headless) => {
                headless.frames.push((job, target));
                self.waiting = false;
            }
        }
        // Drawn, so ready for the next.
        self.ask_frame();
        self.tell_reader();
    }

    /// Each pane shown and what it is drawn with, in a surface `size` big.
    fn shown_panes(&self, placed: &Placed, size: (u32, u32)) -> Vec<ShownPane> {
        let focused = self.terminal();
        let area_y = self.area().map(|area| area.y);
        let cell_height = self.fonts.cell().height;
        let mut shown = Vec::new();
        for &(terminal, rect) in &placed.panes {
            let grid = match self.tabs.get(self.selected) {
                Some(tab) if tab.focused != terminal => match tab.panes.get(&terminal) {
                    Some(pane) => &pane.grid,
                    None => continue,
                },
                _ => &self.grid,
            };
            let is_focused = focused == Some(terminal);
            let shift = self.glide_shift(terminal);
            let origin_y = rect.y - shift - (grid.above as i32) * cell_height;
            let under_top = Some(rect.y) == area_y && grid.above > 0;
            let (area_offset_y, area_extent_h) = if under_top {
                (0, (rect.y + rect.height).max(0) as u32)
            } else {
                (rect.y.max(0), rect.height.max(0) as u32)
            };
            shown.push(ShownPane {
                terminal,
                constants: self.constants(grid, (rect.x, origin_y), is_focused, size),
                area: ash::vk::Rect2D {
                    offset: ash::vk::Offset2D {
                        x: rect.x.max(0),
                        y: area_offset_y,
                    },
                    extent: ash::vk::Extent2D {
                        width: rect.width.max(0) as u32,
                        height: area_extent_h,
                    },
                },
                below: shift > 0,
                moving: self.is_gliding(terminal),
            });
        }
        // Before the first tab, the window's empty cells.
        if shown.is_empty() {
            shown.push(ShownPane {
                terminal: TerminalId(0),
                constants: self.constants(&self.grid, self.origin(), true, size),
                area: ash::vk::Rect2D {
                    offset: ash::vk::Offset2D::default(),
                    extent: ash::vk::Extent2D {
                        width: size.0,
                        height: size.1,
                    },
                },
                below: false,
                moving: false,
            });
        }
        shown
    }

    /// How thick the line between panes is, in device pixels.
    fn pane_line_thickness(&self) -> i32 {
        self.device(self.config.pane_line_width).max(1) as i32
    }

    /// What marks the focused pane: the session's colour, or else strong contrast.
    fn active_pane_color(&self) -> u32 {
        if !self.config.active_pane_color {
            return if self.chrome.dark {
                0xffff_ffcc
            } else {
                0x0000_00cc
            };
        }
        self.shown_session()
            .and_then(|session| self.session_color(session))
            .unwrap_or(self.accent)
    }

    /// A line along the middle of each divider between the panes shown, stronger along the
    /// sides of the focused pane. In control mode the ring marks that pane.
    fn dividers(&self, placed: &Placed) -> Vec<Quad> {
        // On whole pixels: across two, a thin line blends to half its colour.
        let line = |vertical: bool, gap: crate::panes::Rect, thickness: f32, color: u32| {
            let (x, y, width, height) = if vertical {
                let middle = gap.x as f32 + ((gap.width as f32 - thickness) / 2.0).floor();
                (middle, gap.y as f32, thickness, gap.height as f32)
            } else {
                let middle = gap.y as f32 + ((gap.height as f32 - thickness) / 2.0).floor();
                (gap.x as f32, middle, gap.width as f32, thickness)
            };
            Quad {
                x,
                y,
                width,
                height,
                color,
                ..Quad::default()
            }
        };
        let thickness = self.pane_line_thickness() as f32;
        let color = if self.chrome.dark {
            0xffff_ff26
        } else {
            0x0000_0026
        };
        let top_area = self.area();
        let top_inset = self.top_inset();
        let mut lines: Vec<Quad> = placed
            .dividers
            .iter()
            .map(|divider| {
                let mut gap = divider.gap;
                if divider.vertical && top_inset > 0 && top_area.is_some_and(|a| gap.y == a.y) {
                    gap.height += gap.y;
                    gap.y = 0;
                }
                line(divider.vertical, gap, thickness, color)
            })
            .collect();
        if !self.control
            && let Some(rect) = self.terminal().and_then(|terminal| placed.rect(terminal))
        {
            let color = self.active_pane_color();
            // Far enough past the pane's corners for two sides to join in the gaps' middle.
            let past = i32::midpoint(self.gap(), thickness as i32);
            let area = self.area().unwrap_or(rect);
            lines.extend(
                placed
                    .edges(rect)
                    .into_iter()
                    .map(|edge| line(edge.vertical, edge.reaching(past, area), thickness, color)),
            );
        }
        lines
    }

    /// Takes a key struck while the terminals have the keys, which take them all:
    /// shortcuts act, and the rest go to the focused pane's program.
    fn keystroke(&mut self, keystroke: &Keystroke) -> bool {
        self.held_with(keystroke.modifiers);
        let press = match (keystroke.pressed, keystroke.repeat) {
            (false, _) => Press::Up,
            (true, true) => Press::Repeat,
            (true, false) => Press::Down,
        };
        self.key(keystroke, press);
        true
    }

    /// Takes the modifiers held, as a key or the pointer tells them.
    fn held_with(&mut self, held: Held) {
        let modifiers = Modifiers {
            shift: held.shift,
            alt: held.alt,
            ctrl: held.control,
        };
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            self.show_link();
        }
    }

    fn key(&mut self, event: &Keystroke, press: Press) {
        if press != Press::Up {
            self.restart_blink();
        }
        let latin = self.in_latin(event);
        let event = latin.as_ref().unwrap_or(event);
        if press != Press::Up {
            if self.control {
                self.control_key(event);
                return;
            }
            if let Some(action) = self.shortcuts.action(event.keysym, self.modifiers)
                && self.act(action)
            {
                return;
            }
        }
        let Some(terminal) = self.terminal() else {
            return;
        };
        let Modifiers { ctrl, alt, .. } = self.modifiers;
        // Text as the keymap and compose sequences make it, dead keys included; with Ctrl
        // or Alt the key itself counts.
        let typed = Some(event.text.as_str())
            .filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
            .filter(|_| crate::keys::named(event.keysym).is_none());
        let bytes = match crate::keys::key(event.keysym) {
            Some(key) => encode::key_event(key, self.modifiers, press, typed, self.grid.mode),
            // Text that no single key types, as from a compose sequence.
            None => typed
                .filter(|_| press != Press::Up && !ctrl && !alt)
                .map(|text| text.as_bytes().to_vec()),
        };
        if let Some(bytes) = bytes {
            let bottom = press != Press::Up && self.config.scroll_on_keystroke;
            if bottom {
                self.stop_glide(terminal);
            }
            self.server.send(&Request::Input {
                terminal,
                bytes: Bytes(bytes),
                bottom,
            });
            if press == Press::Down {
                crate::timings::key();
            }
        }
    }

    /// `event` as the Latin letter its key types in another layout, where Ctrl is held
    /// and it types a letter of another script: Ctrl+C then interrupts, and shortcuts
    /// work, whatever the layout.
    fn in_latin(&self, event: &Keystroke) -> Option<Keystroke> {
        let typed = event.keysym.key_char()?;
        if !self.modifiers.ctrl || typed.is_ascii() || typed.is_control() {
            return None;
        }
        let keysym = event.latin_keysym?;
        let mut translated = event.clone();
        translated.keysym = keysym;
        translated.text = keysym.key_char().map(String::from).unwrap_or_default();
        Some(translated)
    }

    fn show_numbered_tab(&mut self, number: u8) {
        let keys = self.session_keys();
        if let Some(index) = usize::from(number)
            .checked_sub(1)
            .and_then(|at| keys.get(at))
            .and_then(|&key| self.tab_of(key))
        {
            self.show(index);
        }
    }

    fn act_window_or_edit(&mut self, action: Action) -> Option<Action> {
        match action {
            Action::NewWindow => self.new_window(self.profile.as_deref()),
            Action::CloseWindow => self.close(),
            Action::Copy => {
                if let Some(terminal) = self.terminal() {
                    let id = self.server.ask(Question::SelectionText { terminal });
                    self.asked.insert(id, Asked::Copy { primary: false });
                }
            }
            Action::Paste => self.paste(false),
            Action::SelectAll => self.select(Select::All),
            Action::Deselect => self.select(Select::Clear),
            Action::ZoomIn => self.zoom(Some(1)),
            Action::ZoomOut => self.zoom(Some(-1)),
            Action::ZoomReset => self.zoom(None),
            Action::Fullscreen => self.ui.fullscreen(!self.chrome.fullscreen),
            Action::TitleBar => self.set_title_bar(!self.config.title_bar),
            Action::NewTab => self.new_tab(),
            Action::NewSession => self.new_session(),
            Action::Find => self.open_search(),
            Action::CloseTab => self.close_tab(self.selected),
            Action::ProtectTab => self.toggle_protect_tab(),
            Action::SplitRight => self.split(true),
            Action::SplitDown => self.split(false),
            Action::ClosePane => {
                if let Some(terminal) = self.terminal() {
                    self.close_pane(terminal);
                }
            }
            Action::ControlMode => self.enter_control(),
            Action::Sessions => self.ask_sessions(),
            Action::ShortcutList => self.open_shortcut_list(),
            Action::TerminalMenu => self.terminal_menu(self.cursor_menu_at(), None),
            Action::Preferences => self.open_preferences(),
            other => return Some(other),
        }
        None
    }

    /// Does what `action` says; false when it does nothing here and its keys go to the
    /// program.
    fn act(&mut self, action: Action) -> bool {
        let Some(action) = self.act_window_or_edit(action) else {
            return true;
        };
        match action {
            Action::FocusLeft => return self.focus_towards(Direction::Left),
            Action::FocusRight => return self.focus_towards(Direction::Right),
            Action::FocusUp => return self.focus_towards(Direction::Up),
            Action::FocusDown => return self.focus_towards(Direction::Down),
            Action::NextTab => self.step_tab(1),
            Action::PreviousTab => self.step_tab(-1),
            Action::Preset(at) => self.use_preset(at),
            Action::ShowTab(number) => self.show_numbered_tab(number),
            Action::SessionTabs => {
                if let Some(session) = self.shown_session() {
                    self.session_popup(session);
                }
            }
            Action::NextSession => self.step_session(1),
            Action::PreviousSession => self.step_session(-1),
            Action::ShowSession(number) => self.nth_session(usize::from(number)),
            Action::PageUp => return self.scroll_view(Scroll::Page { up: true }),
            Action::PageDown => return self.scroll_view(Scroll::Page { up: false }),
            Action::PreviousPrompt => return self.scroll_view(Scroll::Prompt { up: true }),
            Action::NextPrompt => return self.scroll_view(Scroll::Prompt { up: false }),
            _ => debug_assert!(false, "unhandled window action"),
        }
        true
    }

    /// Scrolls the focused pane's view as `scroll` says; false without one.
    fn scroll_view(&mut self, scroll: Scroll) -> bool {
        let Some(terminal) = self.terminal() else {
            return false;
        };
        self.stop_glide(terminal);
        self.linger_bar(terminal);
        self.server.send(&Request::Scroll { terminal, scroll });
        true
    }

    /// Makes the font `steps` larger or smaller, or its size again.
    fn zoom(&mut self, steps: Option<i32>) {
        self.zoom = steps.map_or(0, |steps| {
            (self.zoom + steps).clamp(-ZOOM_STEPS, ZOOM_STEPS)
        });
        self.load_fonts(None);
        self.fit();
        self.dirty = true;
        self.draw();
    }

    fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
        self.restart_blink();
        if let Some(terminal) = self.terminal() {
            self.server.send(&Request::Focus { terminal, focused });
        }
        self.dirty = true;
        self.draw();
    }
}
