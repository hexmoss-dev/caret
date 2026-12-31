//! Headless unit and `AppDriver` UI tests for Caret's window, multiplexer state,
//! menus, dialogs, find bar, scaling, input routing, and rendered frame jobs.
//!
//! Runs with no Wayland compositor, no Vulkan device, and no physical display.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;

use caret_protocol::encode::Modifiers;
use caret_protocol::layout::Node;
use caret_protocol::{
    Answer, Cell as WireCell, CellFlags, Cursor as WireCursor, CursorShape, Frame, Glyph,
    GlyphText, Message, Mode, NEWEST, Point, Question, Request, Rgb, Row as WireRow, Scroll,
    Select, SessionEntry, SessionId, SessionInfo, Size, Tab as WireTab, TerminalId,
};
use meridian_toolkit::style::{Choices, Scheme};
use meridian_toolkit::testing::{AppDriver, Driver};
use meridian_toolkit::{
    AccessHandle, App as ToolkitApp, Cursor, CursorHandle, DragPhase, ImeHandle, Keystroke, Keysym,
    Modifiers as Held, Role, WindowState as ToolkitWindowState,
};

use super::appearance::palette;
use super::view::{self, Chrome, TabKey, Window};
use super::{App, Asked, Backend, HeadlessBackend, on_disk};
use crate::atlas::Atlas;
use crate::config::{Config, ScrollBars};
use crate::connection::{Connection, Received};
use crate::desktop::Desktop;
use crate::fonts::{self, Fonts};
use crate::grid::Grid;
use crate::shortcuts::{Action, Shortcuts};

/// A headless Caret window paired with the channel of encoded `Request`s it sends.
pub(super) struct Harness {
    pub(super) driver: AppDriver<Window>,
    sent: mpsc::Receiver<Vec<u8>>,
}

#[expect(
    clippy::too_many_lines,
    reason = "constructs full headless App test harness"
)]
fn build_window(
    config: Config,
    writer: mpsc::Sender<Vec<u8>>,
    version: u16,
    ui: meridian_toolkit::Sender<view::Message>,
) -> Window {
    let desktop = Desktop::default();
    let fonts = Fonts::new(
        fonts::installed(),
        &config.font_for(desktop.monospace.as_deref()),
        1.0,
    )
    .expect("monospace font installed");
    let defaults = Choices::default();
    let palette = palette(&config, &desktop, defaults.accent, defaults.surface_tint);
    let shortcuts = Shortcuts::new(
        &config.keys,
        config.presets.iter().map(|preset| preset.shortcut),
    );
    let server = Connection::from_channels(writer, version);
    let app = Rc::new_cyclic(|me| {
        RefCell::new(App {
            backend: Backend::Headless(HeadlessBackend::default()),
            me: me.clone(),
            ui,
            sources: Vec::new(),
            server,
            asked: HashMap::new(),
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
            first: None,
            first_preset: None,
            saving: None,
            profile: None,
            searches: 0,
            confirming: None,
            return_to_sessions: false,
            return_to_preferences: None,
            commands: 0,
            closing: None,
            fonts,
            zoom: 0,
            shortcuts,
            atlas: Atlas::default(),
            grid: Grid::empty(palette.background),
            palette,
            chrome: Chrome {
                title: crate::tr!("terminal"),
                header_bar: config.title_bar,
                dark: config.dark(desktop.dark),
                ..Chrome::default()
            },
            config,
            desktop,
            size: None,
            placed: (0.0, 0.0),
            floating_size: None,
            scale: 1.0,
            grid_size: None,
            notifier: None,
            modifiers: Modifiers::default(),
            blink: super::blink::Blink::default(),
            pointer: super::pointer::Pointer::default(),
            touch: super::touch::Touch::default(),
            focused: true,
            suspended: false,
            accent: super::pack_rgb(defaults.accent),
            session_accent: defaults.accent,
            surface_tint: defaults.surface_tint,
            tint_pending: None,
            dirty: true,
            top_band: super::top_band::TopBand::default(),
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
            told: super::screen_reader::Told::default(),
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
            drawn_scheme: Cell::new(None),
            tab_revealed: Cell::new(None),
            tab_drag: None,
        })
    });
    Window { app }
}

impl Harness {
    pub(super) fn new(config: Config) -> Self {
        Self::with_version(config, NEWEST)
    }

    pub(super) fn with_about(config: Config) -> Self {
        let (writer, sent) = mpsc::channel();
        let driver = AppDriver::with_about(super::about_info(), 960.0, 640.0, move |ui| {
            build_window(config, writer, NEWEST, ui)
        });
        Self { driver, sent }
    }

    fn with_version(config: Config, version: u16) -> Self {
        let (writer, sent) = mpsc::channel();
        let driver = AppDriver::new(move |ui| build_window(config, writer, version, ui));
        Self { driver, sent }
    }

    pub(super) fn with_app<R>(&self, f: impl FnOnce(&App) -> R) -> R {
        self.driver.with(|window| f(&window.app.borrow()))
    }

    pub(super) fn with_app_mut<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        let out = self.driver.with(|window| f(&mut window.app.borrow_mut()));
        self.driver.settle();
        out
    }

    fn dialog_responses(&self) -> Vec<String> {
        self.with_app(|app| {
            app.chrome
                .dialog
                .as_ref()
                .map_or_else(Vec::new, |d| d.responses.clone())
        })
    }

    pub(super) fn deliver(&mut self, message: Message) {
        self.with_app_mut(|app| app.received(Received::Message(message)));
    }

    pub(super) fn attach_single_tab(
        &mut self,
        session: SessionId,
        terminal: TerminalId,
        title: &str,
    ) {
        self.deliver(Message::Attached {
            session,
            tabs: vec![WireTab {
                terminal,
                title: title.to_owned(),
                name: None,
            }],
        });
        let _ = self.drain_requests();
    }

    pub(super) fn drain_requests(&self) -> Vec<Request> {
        let mut requests = Vec::new();
        while let Ok(bytes) = self.sent.try_recv() {
            if let Ok(Some(req)) = caret_protocol::receive::<Request>(&mut bytes.as_slice()) {
                requests.push(req);
            }
        }
        requests
    }

    fn last_ask_id(&self) -> Option<(u32, Question)> {
        self.drain_requests().into_iter().rev().find_map(|req| {
            if let Request::Ask { id, question } = req {
                Some((id, question))
            } else {
                None
            }
        })
    }

    fn frames_count(&self) -> usize {
        self.with_app(|app| match &app.backend {
            Backend::Headless(headless) => headless.frames.len(),
            Backend::Live(_) => 0,
        })
    }

    pub(super) fn take_frames(&mut self) -> Vec<(crate::renderer::Job, crate::render::Target)> {
        self.driver.with(|window| {
            let mut app = window.app.borrow_mut();
            match &mut app.backend {
                Backend::Headless(headless) => std::mem::take(&mut headless.frames),
                Backend::Live(_) => Vec::new(),
            }
        })
    }
}

pub(super) fn wire_frame(
    lines: &[&str],
    cursor: Option<(u16, u16)>,
    history: u32,
    offset: u32,
    mode: Mode,
) -> Frame {
    let columns = lines
        .iter()
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(1)
        .max(10) as u16;
    let rows = lines
        .iter()
        .enumerate()
        .map(|(line, text)| WireRow {
            line: line as u16,
            cells: text
                .chars()
                .enumerate()
                .filter(|&(_, c)| c != ' ')
                .map(|(column, c)| WireCell {
                    column: column as u16,
                    glyph: Some(Glyph {
                        text: GlyphText::Char(c),
                        style: 0,
                        wide: false,
                    }),
                    fg: Rgb::from_u32(0xffffff),
                    bg: Rgb::from_u32(0x1d1d20),
                    underline: Rgb::from_u32(0xffffff),
                    flags: CellFlags::empty(),
                })
                .collect(),
        })
        .collect();
    Frame {
        columns,
        lines: lines.len().max(1) as u16,
        background: Rgb::from_u32(0x1d1d20),
        rows,
        cursor: cursor.map(|(line, column)| WireCursor {
            point: Point { line, column },
            shape: CursorShape::Block,
            wide: false,
        }),
        cursor_color: Rgb::from_u32(0xffffff),
        cursor_blinks: false,
        mode,
        history,
        offset,
        hovered: None,
        selection: None,
    }
}

#[test]
fn a_program_an_update_replaced_is_started_from_its_path() {
    assert_eq!(
        on_disk(PathBuf::from("/usr/bin/caret (deleted)")),
        PathBuf::from("/usr/bin/caret")
    );
    assert_eq!(
        on_disk(PathBuf::from("/usr/bin/caret")),
        PathBuf::from("/usr/bin/caret")
    );
}

#[test]
fn view_message_stays_compact_for_deep_trees() {
    assert!(
        std::mem::size_of::<view::Message>() <= 64,
        "view::Message grew to {} bytes",
        std::mem::size_of::<view::Message>()
    );
}

#[test]
fn single_tab_toolbar_uses_dynamic_window_title_and_named_session_subtitle() {
    let mut h = Harness::new(Config::default());
    // Before any tab arrives, the window title is Terminal and no redundant page title is set.
    assert_eq!(h.driver.window_title(), Some("Terminal"));
    assert!(h.with_app(|app| app.chrome.page_title.is_none()));

    h.attach_single_tab(SessionId(1), TerminalId(10), "fish ~/src");
    assert_eq!(h.driver.window_title(), Some("fish ~/src"));
    assert!(h.driver.shows("fish ~/src"));
    assert!(h.driver.shows("New Tab"));

    // Naming the session shows the tab title as page title and session name as subtitle.
    h.deliver(Message::SessionNamed {
        session: SessionId(1),
        name: Some("work".to_owned()),
    });
    assert_eq!(h.driver.window_title(), Some("work — fish ~/src"));
    assert_eq!(
        h.with_app(|app| app.chrome.page_title.as_deref().map(str::to_owned)),
        Some("fish ~/src".to_owned())
    );
    assert_eq!(
        h.with_app(|app| app.chrome.page_subtitle.as_deref().map(str::to_owned)),
        Some("work".to_owned())
    );
    assert!(h.driver.shows("work"));

    // Pressing the single-tab New Tab button asks the server for the next command.
    h.driver.press("New Tab");
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Ask {
            question: Question::NextCommand {
                terminal: TerminalId(10)
            },
            ..
        }
    )));
}

#[test]
fn multi_tab_bar_switching_attention_and_closing() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "shell-1");
    h.deliver(Message::TabOpened {
        session: SessionId(1),
        index: 1,
        tab: WireTab {
            terminal: TerminalId(2),
            title: "editor-2".to_owned(),
            name: None,
        },
    });
    assert!(h.driver.shows("shell-1"));
    assert!(h.driver.shows("editor-2"));
    assert_eq!(h.with_app(|app| app.selected), 0);

    // Bell in background tab marks it for attention.
    h.deliver(Message::Bell {
        terminal: TerminalId(2),
    });
    assert!(h.with_app(|app| app.tabs[1].attention));

    // Selecting tab 2 clears its attention mark and updates the window title.
    h.driver.press_as(Role::Tab, "editor-2");
    assert_eq!(h.with_app(|app| app.selected), 1);
    assert!(!h.with_app(|app| app.tabs[1].attention));
    assert_eq!(h.driver.window_title(), Some("editor-2"));

    // Clicking tab 1 switches back.
    h.driver.press_as(Role::Tab, "shell-1");
    assert_eq!(h.with_app(|app| app.selected), 0);
    assert_eq!(h.driver.window_title(), Some("shell-1"));

    // Closing a busy tab asks confirmation; accepting sends Request::CloseTab.
    h.driver.send(view::Message::CloseTab(0));
    let (ask_id, question) = h.last_ask_id().expect("busy check asked");
    assert_eq!(
        question,
        Question::Busy {
            terminal: TerminalId(1)
        }
    );
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::Busy {
            program: Some("vim".to_owned()),
        },
    });
    assert!(h.driver.shows("Close Tab?"));
    assert!(h.driver.shows("Cancel"));
    assert!(h.driver.shows("Close Tab"));
    assert!(!h.driver.shows("Close"));
    h.driver.send(view::Message::Respond(1));
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::CloseTab {
            terminal: TerminalId(1)
        }
    )));
}

fn session_entry(
    session: u32,
    name: Option<&str>,
    color: Option<u8>,
    clients: u32,
    tab_id: u32,
    title: &str,
) -> SessionEntry {
    SessionEntry {
        session: SessionId(session),
        name: name.map(str::to_owned),
        color,
        clients,
        panes: 1,
        tabs: vec![WireTab {
            terminal: TerminalId(tab_id),
            title: title.to_owned(),
            name: None,
        }],
    }
}

#[test]
fn multi_session_grouping_sessions_menu_and_accessible_rename_swatches() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "tab-a");
    h.with_app_mut(|app| app.show_session(SessionId(2)));
    h.deliver(Message::Attached {
        session: SessionId(2),
        tabs: vec![WireTab {
            terminal: TerminalId(2),
            title: "tab-b".to_owned(),
            name: None,
        }],
    });
    assert!(h.with_app(App::grouped));
    assert_eq!(h.with_app(|app| app.chrome.tabs.len()), 2);

    // Open Sessions dialog and verify live running/idle badges, direct switching, and idle cleanup.
    h.driver.send(view::Message::Act(Action::Sessions));
    let (ask_id, question) = h.last_ask_id().expect("SessionList asked");
    assert_eq!(question, Question::SessionList);
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::SessionList {
            sessions: vec![
                session_entry(1, Some("alpha"), Some(2), 1, 1, "tab-a"),
                session_entry(2, Some("beta"), Some(4), 1, 2, "tab-b"),
                session_entry(3, None, None, 0, 3, "bg-idle"),
                session_entry(4, None, None, 0, 4, "bg-busy"),
            ],
        },
    });
    assert!(h.driver.shows("In This Window"));
    assert!(h.driver.shows("Detached"));
    assert!(h.driver.shows("Active"));
    assert!(h.driver.shows("Detached Session Actions"));
    assert_eq!(h.with_app(|app| app.chrome.detached), 2);

    // Answer per-session ProgramNames queries: session 3 is idle, session 4 runs nvim.
    let prog_asks: Vec<(u32, SessionId)> = h
        .drain_requests()
        .into_iter()
        .filter_map(|req| match req {
            Request::Ask {
                id,
                question: Question::ProgramNames { session },
            } => Some((id, session)),
            _ => None,
        })
        .collect();
    for (id, session) in prog_asks {
        let programs = if session == SessionId(4) {
            vec!["nvim".to_owned()]
        } else {
            Vec::new()
        };
        h.deliver(Message::Answer {
            id,
            answer: Answer::ProgramNames { programs },
        });
    }
    assert!(h.driver.shows("Idle"));
    assert!(h.driver.shows("nvim"));
    assert!(h.driver.shows("Close 1 Idle"));

    // One-click idle cleanup closes only the unnamed idle detached session (3), sparing busy (4),
    // and keeps the Sessions dialog open with the remaining sessions.
    h.driver.press("Close 1 Idle");
    let requests = h.drain_requests();
    assert!(requests.contains(&Request::CloseSession {
        session: SessionId(3)
    }));
    assert!(!requests.contains(&Request::CloseSession {
        session: SessionId(4)
    }));
    assert!(h.with_app(|app| app.chrome.sessions.is_some()));
    assert_eq!(h.with_app(|app| app.chrome.detached), 1);

    // Rename Session dialog exposes accessible named colour swatches.
    h.with_app_mut(|app| app.rename_session(SessionId(2)));
    assert!(h.driver.shows("Rename Session"));
    assert!(h.driver.shows("Blue"));
    assert!(h.driver.shows("Green"));
    h.driver.press_as(Role::RadioButton, "Green");
    h.driver.press("Rename");
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::ColorSession {
            session: SessionId(2),
            color: Some(2)
        }
    )));
}

#[test]
fn accidental_close_guards_protect_multitab_split_and_named_sessions() {
    // 1. Multi-tab idle window prompts with Cancel / Detach / Close instead of closing silently.
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "tab-1");
    h.deliver(Message::TabOpened {
        session: SessionId(1),
        index: 1,
        tab: WireTab {
            terminal: TerminalId(2),
            title: "tab-2".to_owned(),
            name: None,
        },
    });
    let _ = h.drain_requests();
    h.driver.send(view::Message::Close);
    for req in h.drain_requests() {
        match req {
            Request::Ask {
                id,
                question: Question::Busy { .. },
            } => h.deliver(Message::Answer {
                id,
                answer: Answer::Busy { program: None },
            }),
            Request::Ask {
                id,
                question: Question::Sessions,
            } => h.deliver(Message::Answer {
                id,
                answer: Answer::Sessions {
                    sessions: vec![SessionInfo {
                        session: SessionId(1),
                        tabs: Vec::new(),
                        clients: 1,
                    }],
                },
            }),
            _ => {}
        }
    }
    assert!(h.driver.shows("Close Window?"));
    assert!(h.driver.shows("2 tabs in this window will be closed."));
    assert_eq!(h.dialog_responses(), ["Cancel", "Detach", "Close"]);
    h.driver.press("Cancel");
    assert!(h.with_app(|app| app.chrome.dialog.is_none()));

    // 2. Closing the last idle tab of a named session asks with a Detach escape.
    let mut named = Harness::new(Config::default());
    named.attach_single_tab(SessionId(1), TerminalId(1), "shell");
    named.deliver(Message::SessionNamed {
        session: SessionId(1),
        name: Some("prod".to_owned()),
    });
    let _ = named.drain_requests();
    named.driver.send(view::Message::CloseTab(0));
    let (busy_id, _) = named.last_ask_id().expect("Busy asked");
    named.deliver(Message::Answer {
        id: busy_id,
        answer: Answer::Busy { program: None },
    });
    assert!(named.driver.shows("Close Session?"));
    assert_eq!(named.dialog_responses(), ["Cancel", "Detach", "Close"]);
    named.driver.press("Detach");
    let requests = named.drain_requests();
    assert!(requests.contains(&Request::Detach {
        session: SessionId(1)
    }));
    assert!(!requests.contains(&Request::CloseTab {
        terminal: TerminalId(1)
    }));
}

#[test]
fn close_session_dialog_queries_running_programs_and_offers_detach() {
    let mut session_close = Harness::new(Config::default());
    session_close.attach_single_tab(SessionId(1), TerminalId(1), "work");
    let _ = session_close.drain_requests();
    session_close.with_app_mut(|app| app.close_session(SessionId(1)));
    let (prog_id, question) = session_close.last_ask_id().expect("ProgramNames asked");
    assert_eq!(
        question,
        Question::ProgramNames {
            session: SessionId(1)
        }
    );
    session_close.deliver(Message::Answer {
        id: prog_id,
        answer: Answer::ProgramNames {
            programs: vec!["cargo".to_owned()],
        },
    });
    assert!(session_close.driver.shows("Close “Session 1”?"));
    assert_eq!(
        session_close.dialog_responses(),
        ["Cancel", "Detach", "Close"]
    );
    assert!(session_close.with_app(|app| {
        app.chrome
            .dialog
            .as_ref()
            .is_some_and(|d| d.body.contains("cargo"))
    }));
}

#[test]
fn split_panes_control_mode_focus_navigation_and_rendered_quads() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "left");
    let _ = h.take_frames();

    // Split into two panes side by side.
    let split = Node::Split {
        vertical: true,
        share: caret_protocol::layout::WHOLE / 2,
        first: Box::new(Node::Pane {
            terminal: TerminalId(1),
        }),
        second: Box::new(Node::Pane {
            terminal: TerminalId(2),
        }),
    };
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: split,
    });
    let frames = h.take_frames();
    assert!(!frames.is_empty(), "split layout triggers a rendered frame");
    let (job, target) = frames.last().unwrap();
    assert_eq!(job.panes.len(), 2);
    assert!(target.width > 0 && target.height > 0);
    // Divider line + active pane highlight edges are emitted as quads.
    assert!(job.quads.len() >= 2);

    // Directional focus moves to the right pane and returns false when none lies further.
    assert!(h.with_app_mut(|app| app.act(Action::FocusRight)));
    assert_eq!(h.with_app(App::terminal), Some(TerminalId(2)));
    assert!(!h.with_app_mut(|app| app.act(Action::FocusRight)));
    assert!(h.with_app_mut(|app| app.act(Action::FocusLeft)));
    assert_eq!(h.with_app(App::terminal), Some(TerminalId(1)));

    // Control mode shows hints pill, emits control ring quad, and toggles pane zoom.
    let _ = h.take_frames();
    h.driver.send(view::Message::Act(Action::ControlMode));
    assert!(h.with_app(|app| app.control && app.chrome.hints.is_some()));
    let frames = h.take_frames();
    assert!(
        frames
            .last()
            .unwrap()
            .0
            .quads
            .iter()
            .any(|quad| quad.cut[2] > 0.0 && quad.cut[3] > 0.0),
        "control mode renders the hollow ring quad around the focused pane"
    );

    // Pressing 'z' in control mode zooms the focused pane to fill the tab.
    h.driver.shortcut("z");
    assert!(h.with_app(|app| app.tabs[0].zoomed));
    let frames = h.take_frames();
    assert_eq!(frames.last().unwrap().0.panes.len(), 1);

    // Escape leaves control mode and clears hints.
    h.driver.shortcut("Escape");
    assert!(h.with_app(|app| !app.control && app.chrome.hints.is_none()));
}

#[test]
fn find_bar_search_flow_error_state_and_close_button() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    // Toolbar Find button opens the bar; pressing it again toggles the bar closed.
    h.driver.press("Find");
    assert!(h.with_app(|app| app.chrome.search.is_some()));
    h.driver.press("Find");
    assert!(h.with_app(|app| app.chrome.search.is_none()));

    // Action::Find (Ctrl+Shift+F) opens the bar and keeps it open when triggered again.
    h.driver.send(view::Message::Act(Action::Find));
    h.driver.send(view::Message::Act(Action::Find));
    assert!(h.with_app(|app| app.chrome.search.is_some()));
    assert!(h.driver.shows("Find"));
    assert!(h.driver.shows("Find Previous"));
    assert!(h.driver.shows("Find Next"));
    assert!(h.driver.shows("Close Find"));

    // Typing search text sends Question::Find.
    h.driver.type_into("Find", "needle");
    let (ask_id, question) = h.last_ask_id().expect("Find asked");
    assert_eq!(
        question,
        Question::Find {
            terminal: TerminalId(1),
            text: "needle".to_owned(),
            upwards: true,
        }
    );

    // Negative answer sets error state; positive answer clears it.
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::Found { found: false },
    });
    assert!(h.with_app(|app| app.chrome.search.as_ref().is_some_and(|s| !s.found)));

    h.driver.press("Find Next");
    let (ask_id, question) = h.last_ask_id().expect("Find Next asked");
    assert_eq!(
        question,
        Question::Find {
            terminal: TerminalId(1),
            text: "needle".to_owned(),
            upwards: false,
        }
    );
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::Found { found: true },
    });
    assert!(h.with_app(|app| app.chrome.search.as_ref().is_some_and(|s| s.found)));

    // Pressing the inline Close Find button closes the bar and clears selection.
    h.driver.press("Close Find");
    assert!(h.with_app(|app| app.chrome.search.is_none()));
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Select {
            terminal: TerminalId(1),
            select: Select::Clear
        }
    )));
}

#[test]
fn save_preset_dialog_requires_non_empty_name_before_confirming() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    let split = Node::Split {
        vertical: true,
        share: caret_protocol::layout::WHOLE / 2,
        first: Box::new(Node::Pane {
            terminal: TerminalId(1),
        }),
        second: Box::new(Node::Pane {
            terminal: TerminalId(2),
        }),
    };
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: split,
    });
    let _ = h.drain_requests();

    h.with_app_mut(App::ask_preset_name);
    assert!(h.driver.shows("Save Layout as Preset"));
    assert!(h.with_app(|app| app.chrome.dialog.as_ref().is_some_and(|d| d.require_field)));

    // Enter a name and confirm: triggers Directory + Foreground queries for both panes.
    h.driver
        .send(view::Message::DialogText("workspace".to_owned()));
    h.driver.press("Save");
    let requests = h.drain_requests();
    let asks = requests
        .iter()
        .filter(|req| {
            matches!(
                req,
                Request::Ask {
                    question: Question::Directory { .. } | Question::Foreground { .. },
                    ..
                }
            )
        })
        .count();
    assert_eq!(asks, 4);
}

#[test]
fn close_window_alert_offers_detach_and_cancel() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    h.driver.send(view::Message::Close);
    let requests = h.drain_requests();
    let mut busy_id = None;
    let mut sessions_id = None;
    for req in requests {
        if let Request::Ask { id, question } = req {
            match question {
                Question::Busy { .. } => busy_id = Some(id),
                Question::Sessions => sessions_id = Some(id),
                _ => {}
            }
        }
    }
    h.deliver(Message::Answer {
        id: busy_id.unwrap(),
        answer: Answer::Busy {
            program: Some("htop".to_owned()),
        },
    });
    h.deliver(Message::Answer {
        id: sessions_id.unwrap(),
        answer: Answer::Sessions {
            sessions: Vec::new(),
        },
    });
    assert!(h.driver.shows("Close Window?"));
    assert_eq!(h.dialog_responses(), ["Cancel", "Detach", "Close"]);

    // Cancel dismisses the dialog without detaching or closing.
    h.driver.press("Cancel");
    assert!(h.with_app(|app| app.chrome.dialog.is_none()));
    assert!(!h.driver.closed());

    // Ask again and choose Detach.
    h.driver.send(view::Message::Close);
    let requests = h.drain_requests();
    for req in requests {
        if let Request::Ask { id, question } = req {
            let answer = match question {
                Question::Busy { .. } => Answer::Busy {
                    program: Some("htop".to_owned()),
                },
                Question::Sessions => Answer::Sessions {
                    sessions: Vec::new(),
                },
                _ => continue,
            };
            h.deliver(Message::Answer { id, answer });
        }
    }
    h.driver.press("Detach");
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Detach {
            session: SessionId(1)
        }
    )));
}

#[test]
fn paste_multiline_confirms_without_bracketed_paste_and_sends_directly_with_it() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    h.driver.set_clipboard_text(Some("echo one\necho two\n"));

    // Without BRACKETED_PASTE, multiline paste opens confirmation alert.
    h.driver.send(view::Message::Act(Action::Paste));
    assert!(h.driver.shows("Paste Several Lines?"));
    h.driver.press("Paste");
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Input {
            terminal: TerminalId(1),
            bytes,
            ..
        } if bytes.0 == b"echo one\recho two\r"
    )));

    // With BRACKETED_PASTE active, multiline paste goes straight to the terminal.
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["$ "], Some((0, 2)), 0, 0, Mode::BRACKETED_PASTE),
    });
    let _ = h.drain_requests();
    h.driver.send(view::Message::Act(Action::Paste));
    assert!(h.with_app(|app| app.chrome.dialog.is_none()));
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Input {
            terminal: TerminalId(1),
            bytes,
            ..
        } if bytes.0.starts_with(b"\x1b[200~") && bytes.0.ends_with(b"\x1b[201~")
    )));
}

#[test]
fn scaling_resize_narrow_toolbar_hidden_and_scheme_choices() {
    let config = Config {
        scroll_bars: ScrollBars::Visible,
        ..Config::default()
    };
    let mut h = Harness::new(config);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    let wide_size = h.with_app(|app| app.grid_size).expect("initial grid size");
    // Resize to narrow phone width (360x640): columns decrease and Request::Resize fires.
    h.driver.resize(360.0, 640.0);
    let narrow_size = h.with_app(|app| app.grid_size).expect("narrow grid size");
    assert!(narrow_size.columns < wide_size.columns);
    assert!(h.drain_requests().iter().any(|req| matches!(
        req,
        Request::Resize {
            terminal: TerminalId(1),
            size
        } if *size == narrow_size
    )));

    // Fractional scale 1.5x updates render target pixel dimensions and font cell size.
    let _ = h.take_frames();
    h.driver.send(view::Message::Scale(1.5));
    let frames = h.take_frames();
    let (_, target) = frames.last().expect("scaled frame drawn");
    assert_eq!(target.width, (360.0_f64 * 1.5).round() as u32);
    let cell_15 = h.with_app(|app| app.fonts.cell());
    h.driver.send(view::Message::Scale(2.0));
    let cell_20 = h.with_app(|app| app.fonts.cell());
    assert!(cell_20.width >= cell_15.width && cell_20.height >= cell_15.height);

    // Suspended state stops blinking; fullscreen hides toolbar and exposes hidden-bar menu.
    h.driver.set_window_state(
        ToolkitWindowState::default()
            .active(true)
            .fullscreen(true)
            .suspended(true),
    );
    assert!(h.with_app(|app| app.chrome.fullscreen && app.suspended));
    h.with_app_mut(|app| app.terminal_menu((20.0, 20.0), None));
    assert!(h.driver.shows("Show Title Bar"));
    assert!(h.driver.shows("Main Menu"));
    assert!(h.driver.shows("Quit"));

    // System color-scheme preserves the session scheme; explicit light/dark overrides it.
    let dark_session = Choices {
        scheme: Scheme::Dark,
        ..Choices::default()
    };
    let light_session = Choices {
        scheme: Scheme::Light,
        ..Choices::default()
    };
    assert_eq!(
        h.driver.with(|w| w.choices(dark_session)).scheme,
        Scheme::Dark
    );
    assert_eq!(
        h.driver.with(|w| w.choices(light_session)).scheme,
        Scheme::Light
    );
    h.driver.send(view::Message::Scheme(true));
    assert!(h.with_app(|app| app.chrome.dark));
    h.driver.send(view::Message::Scheme(false));
    assert!(!h.with_app(|app| app.chrome.dark));

    h.with_app_mut(|app| {
        let before = app.style();
        app.config.color_scheme = crate::config::ColorScheme::Dark;
        app.restyle(&before);
    });
    h.driver.send(view::Message::Changed);
    assert_eq!(
        h.driver.with(|w| w.choices(light_session)).scheme,
        Scheme::Dark
    );
    assert_eq!(h.with_app(|app| app.drawn_scheme.get()), Some(Scheme::Dark));

    h.with_app_mut(|app| {
        let before = app.style();
        app.config.color_scheme = crate::config::ColorScheme::Light;
        app.restyle(&before);
    });
    h.driver.send(view::Message::Changed);
    assert_eq!(
        h.driver.with(|w| w.choices(dark_session)).scheme,
        Scheme::Light
    );
    assert_eq!(
        h.with_app(|app| app.drawn_scheme.get()),
        Some(Scheme::Light)
    );
}

#[test]
fn shortcut_list_uses_ranges_and_keeps_terminal_keys_off_window_root() {
    let h = Harness::new(Config::default());
    let sections = h.with_app(App::shortcut_sections);
    let all_keys: Vec<(&str, &[String])> = sections
        .iter()
        .flat_map(|s| {
            s.shortcuts
                .iter()
                .map(|(label, keys)| (label.as_str(), keys.as_slice()))
        })
        .collect();
    assert!(
        all_keys
            .iter()
            .any(|(label, keys)| { *label == "Switch to Tab 1 to 9" && *keys == ["<Alt>1..9"] })
    );
    assert!(all_keys.iter().any(|(label, keys)| {
        *label == "Switch to Session 1 to 9" && *keys == ["<Control><Alt>1..9"]
    }));

    // Terminal-only editing/focus/scroll actions stay out of Body::shortcut.
    let window_actions: Vec<Action> = h
        .with_app(App::window_shortcuts)
        .into_iter()
        .map(|(_, action)| action)
        .collect();
    for terminal_only in [
        Action::Copy,
        Action::Paste,
        Action::SelectAll,
        Action::Deselect,
        Action::FocusLeft,
        Action::FocusRight,
        Action::PageUp,
        Action::PageDown,
    ] {
        assert!(
            !window_actions.contains(&terminal_only),
            "{terminal_only:?} should not be bound on window root"
        );
    }
}

#[test]
fn input_routing_non_latin_ctrl_and_file_drop_and_accessible_terminal() {
    let config = Config {
        scroll_bars: ScrollBars::Visible,
        ..Config::default()
    };
    let mut h = Harness::new(config);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    // Cyrillic 'с' with Ctrl held maps to Latin 'c' -> Ctrl+C (0x03).
    let cyrillic_c = make_keystroke(
        Keysym::Cyrillic_es,
        Some(Keysym::c),
        "с",
        Held {
            control: true,
            ..Held::default()
        },
    );
    h.with_app_mut(|app| {
        assert!(app.keystroke(&cyrillic_c));
    });
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Input {
            terminal: TerminalId(1),
            bytes,
            ..
        } if bytes.0 == [0x03]
    )));

    // Dropping files quotes paths with spaces for the shell.
    h.driver.send(view::Message::Dropped(Box::new(
        meridian_toolkit::DropData::Files(vec![
            "file:///tmp/my%20file.txt".to_owned(),
            "file:///tmp/plain.rs".to_owned(),
        ]),
    )));
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Input {
            terminal: TerminalId(1),
            bytes,
            ..
        } if bytes.0 == b"'/tmp/my file.txt' /tmp/plain.rs"
    )));

    // Feeding a frame with scrollback renders scrollbar quad and populates AT-SPI runs.
    let _ = h.take_frames();
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["$ echo hi", "hi"], Some((1, 2)), 120, 5, Mode::empty()),
    });
    assert!(h.frames_count() >= 1);
    let frames = h.take_frames();
    assert!(
        !frames.last().unwrap().0.quads.is_empty(),
        "visible scrollbar quad is drawn when history > 0"
    );
    let described = h.with_app(App::described);
    assert_eq!(described.name.as_deref(), Some("zsh"));
    assert_eq!(described.runs[0].text, "$ echo hi\n");
    assert_eq!(described.runs[1].text, "hi ");
    let (_, focus) = described
        .selection
        .expect("caret reported to screen reader");
    assert_eq!((focus.run_index, focus.character_index), (1, 2));
}

#[test]
fn size_and_scroll_requests_follow_grid_and_resize_bounds() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["line 1", "line 2"], Some((1, 6)), 50, 0, Mode::empty()),
    });
    let _ = h.drain_requests();

    assert!(h.with_app_mut(|app| app.act(Action::PageUp)));
    assert!(h.with_app_mut(|app| app.act(Action::PreviousPrompt)));
    let requests = h.drain_requests();
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Scroll {
            terminal: TerminalId(1),
            scroll: Scroll::Page { up: true }
        }
    )));
    assert!(requests.iter().any(|req| matches!(
        req,
        Request::Scroll {
            terminal: TerminalId(1),
            scroll: Scroll::Prompt { up: true }
        }
    )));
}

#[test]
fn size_of_default_grid_and_zero_size_clamp() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    // Degenerate zero-sized layout clamps safely to at least 1x1 without panic.
    h.driver.send(view::Message::Placed(0.0, 0.0, 0.0, 0.0));
    let size = h.with_app(|app| app.grid_size).unwrap();
    assert!(size.columns >= 1 && size.lines >= 1);
    assert!(size.cell_width >= 1 && size.cell_height >= 1);
}

#[test]
fn resize_preserves_multiplexer_tabs_across_sessions() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "one");
    h.deliver(Message::TabOpened {
        session: SessionId(1),
        index: 1,
        tab: WireTab {
            terminal: TerminalId(2),
            title: "two".to_owned(),
            name: None,
        },
    });
    let _ = h.drain_requests();
    h.driver.resize(1000.0, 700.0);
    let resized: Vec<TerminalId> = h
        .drain_requests()
        .into_iter()
        .filter_map(|req| match req {
            Request::Resize { terminal, .. } => Some(terminal),
            _ => None,
        })
        .collect();
    assert!(resized.contains(&TerminalId(1)));
    assert!(resized.contains(&TerminalId(2)));
    assert!(h.with_app(|app| app.grid_size.is_some_and(|s| s.columns > 0 && s.lines > 0)));
    assert_eq!(Size::default().columns, 0);
}

#[test]
fn sessions_selection_mode_context_menu_and_bulk_actions() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    h.with_app_mut(|app| app.show_session(SessionId(2)));
    h.deliver(Message::Attached {
        session: SessionId(2),
        tabs: vec![WireTab {
            terminal: TerminalId(2),
            title: "beta".to_owned(),
            name: None,
        }],
    });
    let _ = h.drain_requests();

    // Open Sessions dialog with 2 attached + 1 detached sessions.
    h.driver.send(view::Message::Act(Action::Sessions));
    let (ask_id, _) = h.last_ask_id().expect("SessionList asked");
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::SessionList {
            sessions: vec![
                session_entry(1, Some("alpha"), Some(1), 1, 1, "tab-a"),
                session_entry(2, Some("beta"), Some(2), 1, 2, "tab-b"),
                session_entry(3, None, None, 0, 3, "bg-idle"),
            ],
        },
    });
    let _ = h.drain_requests();

    // Row shows inline Rename / Detach / Close buttons alongside the 3-dot overflow menu.
    assert!(h.driver.shows("Rename beta"));
    assert!(h.driver.shows("Detach beta"));
    assert!(h.driver.shows("Close beta"));
    assert!(h.driver.shows("More Actions for beta"));

    // 3-dot overflow menu offers Open in New Window and Select / Select All without duplicating
    // inline Rename / Detach / Close.
    h.driver.press("More Actions for beta");
    assert!(h.driver.shows("Open in New Window"));
    assert!(h.driver.shows("Select"));
    assert!(h.driver.shows("Select All"));
    assert!(!h.driver.shows("Rename Session"));
    assert!(!h.driver.shows("Detach Session"));
    assert!(!h.driver.shows("Close Session"));
    h.driver.press_as(Role::MenuItem, "Select");
    assert!(h.with_app(|app| app.chrome.sessions.is_some()));
    assert!(h.driver.shows("1 Selected"));
    assert!(h.driver.shows("Select All"));
    assert!(h.driver.shows("Deselect All"));
    assert!(h.driver.shows("Close Selected (1)"));

    // Select All selects all three rows; clicking a row toggles it off; Deselect All clears;
    // Done exits selection mode.
    h.driver.press("Select All");
    assert!(h.driver.shows("3 Selected"));
    assert!(h.driver.shows("Close Selected (3)"));
    h.driver.press("alpha");
    assert!(h.driver.shows("2 Selected"));
    h.driver.press("Deselect All");
    assert!(h.driver.shows("Select Sessions"));
    assert!(h.driver.shows("Close Selected"));
    h.driver.press("Done");
    assert!(h.with_app(|app| app.chrome.sessions.as_ref().is_some_and(|s| !s.selecting)));

    // Bulk detach selected attached session works cleanly and keeps Sessions refreshed.
    h.driver.press("Select");
    h.driver.press("beta");
    assert!(h.driver.shows("Detach"));
    h.driver.press("Detach");
    assert!(h.with_app(|app| app.sessions == [SessionId(1)]));

    // Re-open Sessions dialog and bulk close two selected sessions with confirmation.
    h.driver.send(view::Message::Act(Action::Sessions));
    let (ask_id, _) = h.last_ask_id().expect("SessionList asked again");
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::SessionList {
            sessions: vec![
                session_entry(1, Some("alpha"), Some(1), 1, 1, "tab-a"),
                session_entry(2, Some("beta"), Some(2), 0, 2, "tab-b"),
                session_entry(3, None, None, 0, 3, "bg-idle"),
            ],
        },
    });
    let _ = h.drain_requests();
    h.driver.press("Select");
    h.driver.press("beta");
    h.driver.press("Session 3");
    assert!(h.driver.shows("2 Selected"));
    h.driver.press("Close Selected (2)");
    let (ask_id, question) = h
        .last_ask_id()
        .expect("Programs asked for selected sessions");
    assert_eq!(
        question,
        Question::Programs {
            sessions: vec![SessionId(2), SessionId(3)]
        }
    );
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::Programs { count: 1 },
    });
    assert!(h.driver.shows("Close Selected Sessions?"));
    h.driver.press("Close Selected");
    let requests = h.drain_requests();
    assert!(requests.contains(&Request::CloseSession {
        session: SessionId(2)
    }));
    assert!(requests.contains(&Request::CloseSession {
        session: SessionId(3)
    }));
}

#[test]
fn window_menu_has_quit_and_hidden_bar_menu_has_about_and_quit() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    // Window menu button opens popover containing Preferences and trailing Quit.
    h.driver.press("Window Menu");
    assert!(h.driver.shows("Preferences"));
    assert!(h.driver.shows("Quit"));

    // Hidden-toolbar main menu exposes Keyboard Shortcuts, About Terminal, and Quit.
    h.with_app_mut(|app| app.open_main_menu((12.0, 12.0)));
    assert!(h.driver.shows("Keyboard Shortcuts"));
    assert!(h.driver.shows("About Terminal"));
    assert!(h.driver.shows("Quit"));
    h.driver.press_as(Role::MenuItem, "About Terminal");
    assert!(h.with_app(|app| app.chrome.about));
    h.driver.send(view::Message::CloseAbout);
    assert!(h.with_app(|app| !app.chrome.about));
}

#[test]
fn sessions_escape_in_selection_active_programs_and_return_on_cancel() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    h.driver.send(view::Message::Act(Action::Sessions));
    let (ask_id, _) = h.last_ask_id().expect("SessionList asked");
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::SessionList {
            sessions: vec![
                session_entry(1, Some("alpha"), Some(0), 1, 1, "tab-a"),
                session_entry(2, None, None, 0, 2, "bg-1"),
                session_entry(3, None, None, 0, 3, "bg-2"),
            ],
        },
    });
    for req in h.drain_requests() {
        if let Request::Ask {
            id,
            question: Question::ProgramNames { session },
        } = req
        {
            let programs = if session == SessionId(1) {
                vec!["cargo".to_owned()]
            } else {
                Vec::new()
            };
            h.deliver(Message::Answer {
                id,
                answer: Answer::ProgramNames { programs },
            });
        }
    }
    // Active session still displays its running program badge alongside Active.
    assert!(h.driver.shows("Active"));
    assert!(h.driver.shows("cargo"));

    // Exiting selection mode leaves Sessions open; Done button exits selection mode.
    h.driver.press("Select");
    assert!(h.with_app(|app| app.chrome.sessions.as_ref().is_some_and(|s| s.selecting)));
    h.driver.press("Done");
    assert!(h.with_app(|app| app.chrome.sessions.as_ref().is_some_and(|s| !s.selecting)));

    // Filter narrows rows by running program and shows an empty state with Clear Filter on miss.
    h.driver
        .send(view::Message::SessionFilter("cargo".to_owned()));
    assert!(h.driver.shows("alpha"));
    assert!(!h.driver.shows("Session 2"));
    h.driver
        .send(view::Message::SessionFilter("nomatch".to_owned()));
    assert!(h.driver.shows("No Matching Sessions"));
    h.driver.press("Clear Filter");
    assert!(h.driver.shows("Session 2"));

    // Detached row overflow menu offers Replace Current Session (since default is Add);
    // inline Rename opens Rename Session and Cancel returns to Sessions.
    h.driver.press("More Actions for Session 2");
    assert!(h.driver.shows("Replace Current Session"));
    h.driver.press("Rename Session 2");
    assert!(h.driver.shows("Rename Session"));
    h.driver.press("Cancel");
    assert!(h.drain_requests().iter().any(|req| matches!(
        req,
        Request::Ask {
            question: Question::SessionList,
            ..
        }
    )));
}

#[test]
fn form_dialogs_inline_validation_and_rename_tab_empty_custom_name() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "fish ~/src");
    // Unnamed tab opens Rename Tab with empty draft and live title as placeholder.
    h.with_app_mut(|app| app.rename_tab(TerminalId(1)));
    assert!(h.with_app(|app| {
        let d = app.chrome.dialog.as_ref().expect("rename dialog open");
        d.field.as_deref() == Some("") && d.placeholder == "fish ~/src"
    }));
    h.driver.press("Cancel");

    // Save Layout as Preset validates invalid names live and keeps Save disabled.
    h.with_app_mut(App::ask_preset_name);
    h.driver
        .send(view::Message::DialogText(".hidden".to_owned()));
    assert!(h.with_app(|app| {
        app.chrome
            .dialog
            .as_ref()
            .is_some_and(|d| d.field_error.is_some())
    }));
    assert!(
        h.driver
            .shows("A preset name cannot start with a dot or contain a slash")
    );
    h.driver.send(view::Message::DialogText("valid".to_owned()));
    assert!(h.with_app(|app| {
        app.chrome
            .dialog
            .as_ref()
            .is_some_and(|d| d.field_error.is_none())
    }));
}

#[test]
fn preferences_dialog_live_updates_search_validation_and_reset() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    // Open Preferences via Action::Preferences.
    h.driver.send(view::Message::Act(Action::Preferences));
    assert!(h.with_app(|app| app.chrome.preferences.is_some()));
    assert!(h.driver.shows("Preferences"));
    assert!(h.driver.shows("Appearance"));
    assert!(h.driver.shows("Terminal"));
    assert!(h.driver.shows("Sessions"));
    assert!(h.driver.shows("Palette Preview"));
    assert!(h.driver.shows("Preview"));

    // Pinning Colour Scheme to Light disables Dark Palette while keeping Light Palette active.
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::ColorScheme(1),
    )));
    assert_eq!(
        h.with_app(|app| app.config.color_scheme),
        crate::config::ColorScheme::Light
    );

    // Toggle Ligatures live updates Config immediately.
    assert!(h.with_app(|app| app.config.ligatures));
    h.driver.press("Ligatures");
    assert!(h.with_app(|app| !app.config.ligatures));

    // Invalid OpenType features shows inline error without corrupting config.
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::FontFeatures("zero, =".to_owned()),
    )));
    assert!(
        h.driver
            .shows("Use OpenType tags such as zero, ss01, calt=0")
    );
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::FontFeatures("zero, ss01".to_owned()),
    )));
    assert_eq!(h.with_app(|app| app.config.font_features.len()), 2);

    // Invalid Custom Command quoting shows inline error without persisting broken command.
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::CustomCommand("fish -c 'unclosed".to_owned()),
    )));
    assert!(h.with_app(|app| {
        app.chrome
            .preferences
            .as_ref()
            .is_some_and(|p| p.custom_command_error.is_some())
            && app.config.custom_command.is_empty()
    }));
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::CustomCommand("fish -l".to_owned()),
    )));
    assert!(h.with_app(|app| {
        app.chrome
            .preferences
            .as_ref()
            .is_some_and(|p| p.custom_command_error.is_none())
            && app.config.custom_command == "fish -l"
    }));

    // Search filters sections across pages (e.g. "Smooth Scrolling" from Terminal page).
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::Search("smooth".to_owned()),
    )));
    assert!(h.driver.shows("Smooth Scrolling"));
    h.driver.press("Smooth Scrolling");
    assert!(h.with_app(|app| app.config.smooth_scroll));

    // Reset Settings asks for confirmation and resets settings while returning to Preferences.
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::ResetSettings,
    )));
    assert!(h.driver.shows("Reset Settings?"));
    h.driver.press("Reset");
    assert!(h.with_app(|app| app.config.ligatures && !app.config.smooth_scroll));
    assert!(h.with_app(|app| app.chrome.preferences.is_some()));

    // Closing Preferences returns cleanly.
    h.driver.send(view::Message::ClosePreferences);
    assert!(h.with_app(|app| app.chrome.preferences.is_none()));
}

#[test]
fn preferences_profile_reset_preserves_target_and_session_colors_redraws() {
    let config = Config {
        font: Some("CustomNonMonoFont".to_owned()),
        ..Config::default()
    };
    let mut h = Harness::new(config);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    h.with_app_mut(|app| app.profile = Some("work".to_owned()));

    h.driver.send(view::Message::Act(Action::Preferences));
    // Custom configured font stays listed so the combo row never hides it.
    assert!(h.with_app(|app| {
        app.chrome
            .preferences
            .as_ref()
            .is_some_and(|p| p.font_families.iter().any(|f| f == "CustomNonMonoFont"))
    }));

    // Toggling Session Colours marks dirty and draws a frame even in a single-session window.
    let _ = h.take_frames();
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::SessionColors(false),
    )));
    assert!(h.with_app(|app| !app.config.session_colors));
    assert!(h.frames_count() >= 1);

    // Reset in profile mode captures Some("work") into Confirm::ResetSettings even after
    // confirm() clears chrome.preferences, and preserves edit_profile on return.
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::ResetSettings,
    )));
    assert!(h.with_app(|app| {
        app.chrome.preferences.is_none()
            && matches!(
                app.confirming,
                Some(super::confirm::Confirm::ResetSettings(Some(ref name))) if name == "work"
            )
    }));
    h.driver.press("Reset");
    assert!(h.with_app(|app| {
        app.chrome
            .preferences
            .as_ref()
            .is_some_and(|p| p.edit_profile)
    }));

    // Switching to Edit Global and cancelling Reset preserves edit_profile = false.
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::ToggleTarget,
    )));
    assert!(h.with_app(|app| {
        app.chrome
            .preferences
            .as_ref()
            .is_some_and(|p| !p.edit_profile)
    }));
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::ResetSettings,
    )));
    assert!(h.with_app(|app| {
        matches!(
            app.confirming,
            Some(super::confirm::Confirm::ResetSettings(None))
        )
    }));
    h.driver.press("Cancel");
    assert!(h.with_app(|app| {
        app.chrome
            .preferences
            .as_ref()
            .is_some_and(|p| !p.edit_profile)
    }));
}

#[test]
fn close_session_detach_from_sessions_detaches_before_refreshing_list() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    h.with_app_mut(|app| app.show_session(SessionId(2)));
    h.deliver(Message::Attached {
        session: SessionId(2),
        tabs: vec![WireTab {
            terminal: TerminalId(2),
            title: "beta".to_owned(),
            name: None,
        }],
    });
    let _ = h.drain_requests();

    // Open Sessions, click inline Close on beta, confirm via Detach.
    h.driver.send(view::Message::Act(Action::Sessions));
    let (ask_id, _) = h.last_ask_id().expect("SessionList asked");
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::SessionList {
            sessions: vec![
                session_entry(1, Some("alpha"), Some(1), 1, 1, "alpha"),
                session_entry(2, Some("beta"), Some(2), 1, 2, "beta"),
            ],
        },
    });
    let _ = h.drain_requests();

    h.driver.press("Close beta");
    let (prog_id, _) = h.last_ask_id().expect("ProgramNames asked");
    h.deliver(Message::Answer {
        id: prog_id,
        answer: Answer::ProgramNames {
            programs: vec!["vim".to_owned()],
        },
    });
    let _ = h.drain_requests();

    h.driver.press("Detach");
    let requests = h.drain_requests();
    let detach_pos = requests
        .iter()
        .position(|req| {
            matches!(
                req,
                Request::Detach {
                    session: SessionId(2)
                }
            )
        })
        .expect("Detach sent");
    let list_pos = requests
        .iter()
        .position(|req| {
            matches!(
                req,
                Request::Ask {
                    question: Question::SessionList,
                    ..
                }
            )
        })
        .expect("SessionList asked to return to Sessions");
    assert!(
        detach_pos < list_pos,
        "Detach must precede SessionList refresh: {requests:?}"
    );
}

#[test]
fn close_selected_gone_answer_opens_confirmation_without_quitting() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    let _ = h.drain_requests();

    h.with_app_mut(|app| app.close_selected_sessions(vec![SessionId(2), SessionId(3)], 0));
    let (ask_id, _) = h.last_ask_id().expect("Programs asked");
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::Gone,
    });
    assert!(!h.driver.closed());
    assert!(h.driver.shows("Close Selected Sessions?"));
}

#[test]
fn tab_protection_blocks_tab_pane_session_and_window_close_with_detach_only() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    let _ = h.drain_requests();

    // Toggling protection sends ProtectTab and reflects in single-tab toolbar indicator.
    h.driver.send(view::Message::Act(Action::ProtectTab));
    assert!(h.drain_requests().contains(&Request::ProtectTab {
        terminal: TerminalId(1),
        protected: true,
    }));
    h.deliver(Message::TabProtected {
        terminal: TerminalId(1),
        protected: true,
    });
    assert!(h.with_app(|app| app.chrome.current_protected));
    assert!(h.driver.shows("Unprotect Tab"));

    // CloseTab, ClosePane, and CloseSession are blocked without sending close requests.
    h.driver.send(view::Message::Act(Action::CloseTab));
    h.driver.send(view::Message::Act(Action::ClosePane));
    h.with_app_mut(|app| app.close_session(SessionId(1)));
    let requests = h.drain_requests();
    assert!(
        requests.is_empty(),
        "protected close sent requests: {requests:?}"
    );

    // Closing the window warns and offers only Cancel and Detach (no Close).
    h.driver.send(view::Message::Close);
    let asks = h.drain_requests();
    for req in asks {
        if let Request::Ask { id, question } = req {
            let answer = match question {
                Question::Busy { .. } => Answer::Busy { program: None },
                Question::Sessions => Answer::Sessions {
                    sessions: vec![SessionInfo {
                        session: SessionId(1),
                        tabs: vec![WireTab {
                            terminal: TerminalId(1),
                            title: "alpha".to_owned(),
                            name: None,
                        }],
                        clients: 1,
                    }],
                },
                other => panic!("unexpected question: {other:?}"),
            };
            h.deliver(Message::Answer { id, answer });
        }
    }
    assert!(h.driver.shows("Protected Tab Open"));
    assert_eq!(h.dialog_responses(), ["Cancel", "Detach"]);

    // Cancel keeps the window open; opening again and pressing Detach detaches instead of closing.
    h.driver.press("Cancel");
    assert!(!h.driver.closed());
    h.driver.send(view::Message::Close);
    for req in h.drain_requests() {
        if let Request::Ask { id, question } = req {
            let answer = match question {
                Question::Busy { .. } => Answer::Busy { program: None },
                Question::Sessions => Answer::Sessions {
                    sessions: vec![SessionInfo {
                        session: SessionId(1),
                        tabs: vec![WireTab {
                            terminal: TerminalId(1),
                            title: "alpha".to_owned(),
                            name: None,
                        }],
                        clients: 1,
                    }],
                },
                other => panic!("unexpected question: {other:?}"),
            };
            h.deliver(Message::Answer { id, answer });
        }
    }
    h.driver.press("Detach");
    let requests = h.drain_requests();
    assert!(requests.contains(&Request::Detach {
        session: SessionId(1),
    }));
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, Request::CloseSession { .. }))
    );
    assert!(h.driver.closed());
}

#[test]
fn sessions_dialog_marks_protected_sessions_and_skips_them_in_bulk_close() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    let _ = h.drain_requests();

    h.driver.send(view::Message::Act(Action::Sessions));
    let asks = h.drain_requests();
    let mut protected_id = None;
    let mut list_id = None;
    for req in asks {
        match req {
            Request::Ask {
                id,
                question: Question::ProtectedTabs,
            } => protected_id = Some(id),
            Request::Ask {
                id,
                question: Question::SessionList,
            } => list_id = Some(id),
            _ => {}
        }
    }
    h.deliver(Message::Answer {
        id: protected_id.expect("ProtectedTabs asked"),
        answer: Answer::ProtectedTabs {
            tabs: vec![(SessionId(2), TerminalId(2))],
        },
    });
    h.deliver(Message::Answer {
        id: list_id.expect("SessionList asked"),
        answer: Answer::SessionList {
            sessions: vec![
                session_entry(1, Some("alpha"), Some(0), 1, 1, "tab-a"),
                session_entry(2, None, None, 0, 2, "bg-protected"),
                session_entry(3, None, None, 0, 3, "bg-idle"),
            ],
        },
    });
    for req in h.drain_requests() {
        if let Request::Ask {
            id,
            question: Question::ProgramNames { .. },
        } = req
        {
            h.deliver(Message::Answer {
                id,
                answer: Answer::ProgramNames {
                    programs: Vec::new(),
                },
            });
        }
    }

    // Session 2 is marked Protected and excluded from Close Idle (only Session 3 is idle-closable).
    assert!(h.driver.shows("Protected"));
    assert!(h.driver.shows("Close 1 Idle"));
    assert!(!h.driver.shows("Close 2 Idle"));

    // Selecting both detached sessions skips the protected one in Close Selected confirmation.
    h.driver.send(view::Message::SessionSelectStart);
    h.driver.send(view::Message::SessionToggle(SessionId(2)));
    h.driver.send(view::Message::SessionToggle(SessionId(3)));
    assert!(h.driver.shows("Close Selected (1)"));
    h.driver.press("Close Selected (1)");
    let (ask_id, _) = h.last_ask_id().expect("Programs asked");
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::Programs { count: 0 },
    });
    assert!(h.driver.shows("Close Selected Sessions?"));
    assert!(
        h.driver
            .shows("1 selected session will end. 1 protected session will stay open.")
    );
}

#[test]
fn sessions_dialog_search_is_hidden_by_default_and_opens_on_typing_and_shortcuts() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    h.driver.send(view::Message::Act(Action::Sessions));
    let asks = h.drain_requests();
    for req in asks {
        match req {
            Request::Ask {
                id,
                question: Question::ProtectedTabs,
            } => h.deliver(Message::Answer {
                id,
                answer: Answer::ProtectedTabs { tabs: Vec::new() },
            }),
            Request::Ask {
                id,
                question: Question::SessionList,
            } => h.deliver(Message::Answer {
                id,
                answer: Answer::SessionList {
                    sessions: vec![
                        session_entry(1, Some("alpha"), Some(0), 1, 1, "tab-a"),
                        session_entry(2, Some("beta"), Some(1), 0, 2, "tab-b"),
                    ],
                },
            }),
            _ => {}
        }
    }
    let _ = h.drain_requests();

    // Search bar is hidden by default when Sessions opens.
    assert!(h.with_app(|app| app.chrome.sessions.as_ref().is_some_and(|s| !s.search_open)));
    assert!(!h.driver.shows("Filter sessions"));

    // Default search shortcut (Action::Find / Ctrl+Shift+F) opens Sessions search, not terminal Find.
    h.driver.send(view::Message::Act(Action::Find));
    assert!(h.with_app(|app| app.chrome.search.is_none()));
    assert!(h.with_app(|app| app.chrome.sessions.as_ref().is_some_and(|s| s.search_open)));
    assert!(h.driver.shows("Filter sessions"));

    // Closing search hides the bar while keeping Sessions open.
    h.driver.send(view::Message::SessionSearchClose);
    assert!(h.with_app(|app| app.chrome.sessions.as_ref().is_some_and(|s| !s.search_open)));
    assert!(!h.driver.shows("Filter sessions"));

    // Typing opens search automatically, appends characters, and filters the list.
    h.driver
        .send(view::Message::SessionSearchType("b".to_owned()));
    h.driver
        .send(view::Message::SessionSearchType("e".to_owned()));
    assert!(h.with_app(|app| {
        app.chrome
            .sessions
            .as_ref()
            .is_some_and(|s| s.search_open && s.filter == "be")
    }));
    assert!(h.driver.shows("Filter sessions"));
    assert!(h.driver.shows("beta"));
    assert!(!h.driver.shows("Rename alpha"));

    // Closing search clears the filter and restores all rows.
    h.driver.send(view::Message::SessionSearchClose);
    assert!(h.driver.shows("Rename alpha"));
    assert!(h.driver.shows("beta"));
}

#[test]
fn sessions_dialog_key_routes_typing_and_escape_without_stealing_space_or_modifiers() {
    let key = |keysym, text: &str, modifiers: Held| make_keystroke(keysym, None, text, modifiers);
    let none = Held::default();
    let ctrl = Held {
        control: true,
        ..Held::default()
    };

    assert!(matches!(
        view::sessions_sheet::sessions_dialog_key(&key(Keysym::b, "b", none), false, false, true),
        Some(view::Message::SessionSearchType(ref s)) if s == "b"
    ));
    // Space, modifier combos, and navigation keys do not open search.
    assert!(
        view::sessions_sheet::sessions_dialog_key(
            &key(Keysym::space, " ", none),
            false,
            false,
            true
        )
        .is_none()
    );
    assert!(
        view::sessions_sheet::sessions_dialog_key(&key(Keysym::f, "f", ctrl), false, false, true)
            .is_none()
    );
    assert!(
        view::sessions_sheet::sessions_dialog_key(&key(Keysym::Down, "", none), false, false, true)
            .is_none()
    );
    // Escape cancels selection first, then closes search, then lets the dialog close.
    assert!(matches!(
        view::sessions_sheet::sessions_dialog_key(
            &key(Keysym::Escape, "", none),
            true,
            false,
            false
        ),
        Some(view::Message::SessionSelectCancel)
    ));
    assert!(matches!(
        view::sessions_sheet::sessions_dialog_key(
            &key(Keysym::Escape, "", none),
            false,
            true,
            true
        ),
        Some(view::Message::SessionSearchClose)
    ));
    assert!(
        view::sessions_sheet::sessions_dialog_key(
            &key(Keysym::Escape, "", none),
            false,
            false,
            true
        )
        .is_none()
    );
}

#[test]
fn detaching_or_moving_protected_tab_retains_protection_state() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "alpha");
    h.with_app_mut(|app| app.show_session(SessionId(2)));
    h.deliver(Message::Attached {
        session: SessionId(2),
        tabs: vec![WireTab {
            terminal: TerminalId(2),
            title: "beta".to_owned(),
            name: None,
        }],
    });
    h.deliver(Message::TabProtected {
        terminal: TerminalId(2),
        protected: true,
    });
    let _ = h.drain_requests();

    // Detaching session 2 keeps its protected status known so CloseSession stays blocked.
    h.with_app_mut(|app| app.detach_session(SessionId(2)));
    assert!(h.with_app(|app| app.session_is_protected(SessionId(2))));
    let _ = h.drain_requests();
    h.with_app_mut(|app| app.close_session(SessionId(2)));
    assert_eq!(h.drain_requests(), [] as [Request; 0]);

    // Moving a protected tab into a non-attached session tracks protection on the destination.
    h.deliver(Message::TabProtected {
        terminal: TerminalId(1),
        protected: true,
    });
    h.with_app_mut(|app| app.move_tab_to(TerminalId(1), SessionId(3), 0));
    assert!(h.with_app(|app| app.session_is_protected(SessionId(3))));
}

fn three_tab_harness() -> Harness {
    let mut h = Harness::new(Config::default());
    h.deliver(Message::Attached {
        session: SessionId(1),
        tabs: vec![
            WireTab {
                terminal: TerminalId(1),
                title: "alpha".to_owned(),
                name: None,
            },
            WireTab {
                terminal: TerminalId(2),
                title: "beta".to_owned(),
                name: None,
            },
            WireTab {
                terminal: TerminalId(3),
                title: "gamma".to_owned(),
                name: None,
            },
        ],
    });
    h.driver.send(view::Message::ShowTab(1));
    let _ = h.drain_requests();
    h
}

fn toolbar_keys(h: &Harness) -> Vec<TabKey> {
    h.with_app(|app| app.chrome.tabs.iter().map(|tab| tab.key).collect())
}

#[test]
fn tab_drag_live_shuffles_commits_on_drop_and_rolls_back_on_refusal() {
    let mut h = three_tab_harness();
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Tab(TerminalId(1)),
            TabKey::Tab(TerminalId(2)),
            TabKey::Tab(TerminalId(3)),
        ]
    );
    assert_eq!(h.with_app(|app| app.chrome.selected), 1);
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), None);

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Began));
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), Some(0));

    h.driver.send(view::Message::TabOver(2));
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Tab(TerminalId(2)),
            TabKey::Tab(TerminalId(1)),
            TabKey::Tab(TerminalId(3)),
        ]
    );
    assert_eq!(h.with_app(|app| app.chrome.selected), 0);
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), Some(1));
    assert_eq!(h.drain_requests(), [] as [Request; 0]);

    h.driver.send(view::Message::TabOver(3));
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Tab(TerminalId(2)),
            TabKey::Tab(TerminalId(3)),
            TabKey::Tab(TerminalId(1)),
        ]
    );
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), Some(2));
    assert_eq!(h.drain_requests(), [] as [Request; 0]);

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Refused));
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Tab(TerminalId(1)),
            TabKey::Tab(TerminalId(2)),
            TabKey::Tab(TerminalId(3)),
        ]
    );
    assert_eq!(h.with_app(|app| app.chrome.selected), 1);
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), None);
    assert_eq!(h.drain_requests(), [] as [Request; 0]);

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Began));
    h.driver.send(view::Message::TabOver(3));
    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Ended));
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), None);
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Tab(TerminalId(2)),
            TabKey::Tab(TerminalId(3)),
            TabKey::Tab(TerminalId(1)),
        ]
    );
    assert_eq!(
        h.drain_requests(),
        vec![Request::MoveTab {
            terminal: TerminalId(1),
            session: SessionId(1),
            index: 2,
        }]
    );

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Began));
    h.driver.send(view::Message::TabOver(2));
    h.driver.send(view::Message::TabOver(0));
    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Ended));
    assert_eq!(h.drain_requests(), [] as [Request; 0]);
}

#[test]
fn tab_drag_detaches_by_key_and_clears_on_remote_close() {
    let mut h = three_tab_harness();

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Began));
    h.driver.send(view::Message::TabOver(2));
    assert_eq!(toolbar_keys(&h)[0], TabKey::Tab(TerminalId(2)));
    h.driver.send(view::Message::TabDetached(0));
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), None);
    let (ask_id, question) = h.last_ask_id().expect("NewSession ask for detach");
    assert!(matches!(question, Question::NewSession));
    assert!(h.with_app(|app| matches!(app.asked.get(&ask_id), Some(Asked::Window(TerminalId(1))))));
    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Ended));
    assert_eq!(h.drain_requests(), [] as [Request; 0]);

    h.driver
        .send(view::Message::TabDragged(2, DragPhase::Began));
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), Some(2));
    h.deliver(Message::TabClosed {
        session: SessionId(1),
        terminal: TerminalId(3),
    });
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), None);
    h.driver.send(view::Message::TabOver(0));
    h.driver
        .send(view::Message::TabDragged(2, DragPhase::Ended));
    assert_eq!(h.drain_requests(), [] as [Request; 0]);
}

#[test]
fn session_drag_live_shuffles_commits_on_drop_and_rolls_back_on_refusal() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "one");
    for (session, terminal, title) in [
        (SessionId(2), TerminalId(2), "two"),
        (SessionId(3), TerminalId(3), "three"),
    ] {
        h.with_app_mut(|app| app.show_session(session));
        h.deliver(Message::Attached {
            session,
            tabs: vec![WireTab {
                terminal,
                title: title.to_owned(),
                name: None,
            }],
        });
    }
    h.driver.send(view::Message::ShowTab(1));
    let _ = h.drain_requests();

    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Session(SessionId(1)),
            TabKey::Session(SessionId(2)),
            TabKey::Session(SessionId(3)),
        ]
    );
    assert_eq!(h.with_app(|app| app.chrome.selected), 1);

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Began));
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), Some(0));

    h.driver.send(view::Message::TabOver(3));
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Session(SessionId(2)),
            TabKey::Session(SessionId(3)),
            TabKey::Session(SessionId(1)),
        ]
    );
    assert_eq!(h.with_app(|app| app.chrome.selected), 0);
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), Some(2));
    assert_eq!(
        h.with_app(|app| app.tabs[app.selected].session),
        SessionId(2)
    );

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Refused));
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Session(SessionId(1)),
            TabKey::Session(SessionId(2)),
            TabKey::Session(SessionId(3)),
        ]
    );
    assert_eq!(h.with_app(|app| app.chrome.selected), 1);
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), None);

    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Began));
    h.driver.send(view::Message::TabOver(2));
    h.driver
        .send(view::Message::TabDragged(0, DragPhase::Ended));
    assert_eq!(
        toolbar_keys(&h),
        vec![
            TabKey::Session(SessionId(2)),
            TabKey::Session(SessionId(1)),
            TabKey::Session(SessionId(3)),
        ]
    );
    assert_eq!(
        h.with_app(|app| app.sessions.clone()),
        vec![SessionId(2), SessionId(1), SessionId(3)]
    );
    assert_eq!(h.with_app(|app| app.chrome.selected), 0);
    assert_eq!(h.with_app(|app| app.chrome.dragged_tab), None);
}

#[test]
fn detaching_all_selected_sessions_ends_window_without_reopening_sessions_list() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "one");
    h.with_app_mut(|app| app.show_session(SessionId(2)));
    h.deliver(Message::Attached {
        session: SessionId(2),
        tabs: vec![WireTab {
            terminal: TerminalId(2),
            title: "two".to_owned(),
            name: None,
        }],
    });
    h.with_app_mut(|app| {
        app.sessions_menu(&[
            session_entry(1, None, None, 1, 1, "one"),
            session_entry(2, None, None, 1, 2, "two"),
        ]);
    });
    let _ = h.drain_requests();
    h.with_app_mut(|app| app.asked.clear());

    h.driver.send(view::Message::Chose(Box::new(
        super::menus::Choice::DetachSelectedSessions(vec![SessionId(1), SessionId(2)]),
    )));

    let requests = h.drain_requests();
    assert!(requests.iter().any(|request| matches!(
        request,
        Request::Detach {
            session: SessionId(1)
        }
    )));
    assert!(requests.iter().any(|request| matches!(
        request,
        Request::Detach {
            session: SessionId(2)
        }
    )));
    assert!(
        h.with_app(|app| !app
            .asked
            .values()
            .any(|asked| matches!(asked, Asked::SessionList))),
        "window closing on last detached session must not re-query SessionList"
    );
}

#[test]
fn session_closed_does_not_retain_protected_tabs_and_protection_cancels_close_session() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "work");
    h.with_app_mut(|app| app.show_session(SessionId(2)));
    h.deliver(Message::Attached {
        session: SessionId(2),
        tabs: vec![WireTab {
            terminal: TerminalId(2),
            title: "other".to_owned(),
            name: None,
        }],
    });
    h.with_app_mut(|app| app.confirm_close_session(SessionId(1), None));
    assert!(h.with_app(|app| matches!(
        app.confirming,
        Some(super::confirm::Confirm::CloseSession(SessionId(1)))
    )));

    // Protecting a tab in session 1 dismisses an open CloseSession confirmation.
    h.deliver(Message::TabProtected {
        terminal: TerminalId(1),
        protected: true,
    });
    assert!(h.with_app(|app| app.confirming.is_none() && app.chrome.dialog.is_none()));
    assert!(h.with_app(|app| app.session_is_protected(SessionId(1))));

    // Protecting a tab in session 2 also dismisses an open bulk CloseSessions confirmation.
    h.with_app_mut(|app| {
        app.confirm_close_selected(vec![SessionId(1), SessionId(2)], 0, None);
    });
    assert!(h.with_app(|app| matches!(
        app.confirming,
        Some(super::confirm::Confirm::CloseSessions(_))
    )));
    h.deliver(Message::TabProtected {
        terminal: TerminalId(2),
        protected: true,
    });
    assert!(
        h.with_app(|app| app.confirming.is_none() && app.chrome.dialog.is_none()),
        "protecting a tab in a targeted session must dismiss an open CloseSessions dialog"
    );

    // Closing session 1 clears its protected state instead of re-inserting it on teardown.
    h.deliver(Message::SessionClosed {
        session: SessionId(1),
    });
    assert!(h.with_app(|app| !app.session_is_protected(SessionId(1))));
    assert!(h.with_app(|app| {
        !app.protected_tabs
            .iter()
            .any(|&(session, _)| session == SessionId(1))
    }));
}

#[test]
fn busy_answer_for_departed_pane_does_not_close_it() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "one");
    let _ = h.drain_requests();

    h.with_app_mut(|app| app.close_pane(TerminalId(1)));
    let (ask_id, question) = h.last_ask_id().expect("Busy ask");
    assert!(matches!(
        question,
        Question::Busy {
            terminal: TerminalId(1)
        }
    ));

    // Pane leaves this window before the Busy answer returns.
    h.deliver(Message::TabClosed {
        session: SessionId(1),
        terminal: TerminalId(1),
    });
    let _ = h.drain_requests();

    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::Busy {
            program: Some("vim".to_owned()),
        },
    });
    assert!(
        h.drain_requests().is_empty(),
        "stale Busy answer must not send ClosePane for a pane no longer in the window"
    );
}

#[test]
fn protect_tab_on_older_server_warns_and_title_bar_action_and_whitespace_command_update_state() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "shell");
    let _ = h.drain_requests();

    h.with_app_mut(|app| app.server.version = 6);
    h.driver.send(view::Message::Act(Action::ProtectTab));
    assert_eq!(h.drain_requests(), [] as [Request; 0]);

    h.driver.send(view::Message::Act(Action::TitleBar));
    assert!(h.with_app(|app| !app.config.title_bar && !app.chrome.header_bar));

    h.with_app_mut(App::open_preferences);
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::CustomCommand("fish -l".to_owned()),
    )));
    assert_eq!(
        h.with_app(|app| app.config.custom_command.clone()),
        "fish -l"
    );
    h.driver.send(view::Message::Pref(Box::new(
        super::preferences::PrefMsg::CustomCommand("   ".to_owned()),
    )));
    assert_eq!(h.with_app(|app| app.config.custom_command.clone()), "");
}

fn dark_harness_with_frame(background: Rgb) -> Harness {
    let mut h = Harness::new(Config {
        color_scheme: crate::config::ColorScheme::Dark,
        ..Config::default()
    });
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    let mut frame = wire_frame(&["hi"], None, 0, 0, Mode::default());
    frame.background = background;
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame,
    });
    let _ = h.drain_requests();
    h
}

#[test]
fn builtin_scheme_follows_toolkit_surface_tint_and_accent() {
    use crate::palette::from_color;
    use meridian_toolkit::style::Style;

    let base_style = Style::new(Choices {
        scheme: Scheme::Dark,
        ..Choices::default()
    });
    let base_bg = from_color(base_style.dialog.background);
    let mut h = dark_harness_with_frame(base_bg);
    assert_eq!(h.with_app(|app| app.palette.background), base_bg);
    assert_eq!(
        h.with_app(|app| app.palette.foreground),
        from_color(base_style.dialog.foreground)
    );
    h.with_app_mut(App::open_preferences);

    let tinted = Choices {
        scheme: Scheme::Dark,
        accent: 0x7856d8,
        surface_tint: 0.08,
        ..Choices::default()
    };
    let tinted_dark = Style::new(tinted);
    let tinted_light = Style::new(Choices {
        scheme: Scheme::Light,
        ..tinted
    });
    let tinted_bg = from_color(tinted_dark.dialog.background);
    let tinted_fg = from_color(tinted_dark.dialog.foreground);

    // Window::choices forwards session accent and surface tint before AppDriver reverts to default.
    let _ = h.driver.with(|w| w.choices(tinted));
    h.driver.settle();
    assert!(h.drain_requests().iter().any(|req| matches!(
        req,
        Request::Look { palette, .. }
            if palette.background == tinted_bg && palette.foreground == tinted_fg
    )));
    assert_eq!(h.with_app(|app| app.palette.background), base_bg);

    h.driver
        .send(view::Message::Surface(tinted.accent, tinted.surface_tint));
    assert_eq!(h.with_app(|app| app.palette.background), tinted_bg);
    assert_eq!(h.with_app(|app| app.palette.foreground), tinted_fg);
    assert_eq!(h.with_app(|app| app.accent), 0x7856_d8ff);
    assert!(h.drain_requests().iter().any(|req| matches!(
        req,
        Request::Look { palette, .. }
            if palette.background == tinted_bg && palette.foreground == tinted_fg
    )));
    h.with_app(|app| {
        let prefs = app.chrome.preferences.as_ref().expect("preferences open");
        assert_eq!(prefs.dark_palette.background, tinted_bg);
        assert_eq!(
            prefs.light_palette.background,
            from_color(tinted_light.dialog.background)
        );
    });
}

#[test]
fn page_background_handles_opacity_polarity_osc11_and_custom_scheme() {
    use crate::palette::from_color;
    use meridian_toolkit::style::Style;

    let base_bg = from_color(
        Style::new(Choices {
            scheme: Scheme::Dark,
            ..Choices::default()
        })
        .dialog
        .background,
    );
    let mut h = dark_harness_with_frame(base_bg);
    let tinted = Choices {
        scheme: Scheme::Dark,
        accent: 0x7856d8,
        surface_tint: 0.08,
        ..Choices::default()
    };
    let tinted_dark = Style::new(tinted);
    let tinted_light = Style::new(Choices {
        scheme: Scheme::Light,
        ..tinted
    });
    h.driver
        .send(view::Message::Surface(tinted.accent, tinted.surface_tint));
    assert_eq!(h.with_app(|app| app.page_background(&tinted_dark)), None);

    h.with_app_mut(|app| app.config.opacity = 0.85);
    let translucent = h
        .with_app(|app| app.page_background(&tinted_dark))
        .expect("translucent override");
    assert_eq!(translucent[..3], tinted_dark.dialog.background[..3]);
    assert!((translucent[3] - 0.85).abs() < f32::EPSILON);
    h.with_app_mut(|app| app.config.opacity = 1.0);
    assert!(
        h.with_app(|app| app.page_background(&tinted_light))
            .is_some()
    );

    let mut tinted_frame = wire_frame(&["hi"], None, 0, 0, Mode::default());
    tinted_frame.background = from_color(tinted_dark.dialog.background);
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: tinted_frame,
    });
    assert!(h.with_app(|app| app.tint_pending.is_none()));

    let osc11_bg = Rgb::from_u32(0x282c34);
    let mut osc11_frame = wire_frame(&["hi"], None, 0, 0, Mode::default());
    osc11_frame.background = osc11_bg;
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: osc11_frame,
    });
    let retinted_dark = Style::new(Choices {
        accent: 0xe0552b,
        surface_tint: 0.06,
        ..tinted
    });
    h.driver.send(view::Message::Surface(0xe0552b, 0.06));
    assert!(h.with_app(|app| app.tint_pending.is_none()));
    assert_eq!(
        from_color(
            h.with_app(|app| app.page_background(&retinted_dark))
                .expect("OSC 11 background preserved")
        ),
        osc11_bg
    );

    h.with_app_mut(|app| app.config.dark_scheme = "custom".to_owned());
    assert_eq!(
        from_color(
            h.with_app(|app| app.page_background(&retinted_dark))
                .expect("custom scheme uses explicit background")
        ),
        osc11_bg
    );
}

#[test]
fn narrow_tab_switcher_reveals_active_tab_and_switches_tabs() {
    let mut h = Harness::new(Config::default());
    h.deliver(Message::Attached {
        session: SessionId(1),
        tabs: vec![
            WireTab {
                terminal: TerminalId(1),
                title: "alpha".to_owned(),
                name: None,
            },
            WireTab {
                terminal: TerminalId(2),
                title: "beta".to_owned(),
                name: None,
            },
        ],
    });
    h.driver.send(view::Message::ShowTab(1));

    h.driver.resize(1040.0, 680.0);
    assert!(h.driver.shows("alpha"));
    assert!(h.driver.shows("beta"));
    assert_eq!(
        h.with_app(|app| app.tab_revealed.get()),
        Some((TabKey::Tab(TerminalId(2)), 1040))
    );

    h.driver.resize(720.0, 640.0);
    assert_eq!(
        h.with_app(|app| app.tab_revealed.get()),
        Some((TabKey::Tab(TerminalId(2)), 720))
    );

    h.driver.resize(360.0, 640.0);
    assert_eq!(h.with_app(|app| app.tab_revealed.get()), None);
    assert!(h.driver.shows("beta (2)"));
    assert!(h.driver.shows("2"));

    h.driver.press("beta (2)");
    assert!(h.driver.shows("alpha"));
    assert!(h.driver.shows("Close Tab"));
    h.driver.press("alpha");
    assert_eq!(h.with_app(|app| app.selected), 0);
    assert!(h.driver.shows("alpha (2)"));
}

#[test]
fn preferences_and_rename_session_use_us_english_and_live_shortcuts() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "shell");

    h.driver.send(view::Message::Act(Action::Preferences));
    assert!(h.driver.shows("Color Scheme"));
    assert!(!h.driver.shows("Colour Scheme"));
    h.driver.press_as(Role::Tab, "Sessions");
    assert!(h.driver.shows("Session Colors"));
    assert!(h.driver.shows("Highlight Focused Pane in Session Color"));
    assert!(!h.driver.shows("Session Colours"));
    h.driver.send(view::Message::ClosePreferences);

    h.with_app_mut(|app| app.rename_session(SessionId(1)));
    assert!(h.driver.shows("Color"));
    assert!(!h.driver.shows("Colour"));
    h.driver.press("Cancel");

    let mut updated = Config::default();
    updated.keys.insert(
        Action::NewTab,
        vec![crate::shortcuts::Shortcut::parse("Ctrl+Alt+F9").expect("valid shortcut")],
    );
    h.with_app_mut(|app| app.reconfigure(updated));
    h.driver.press("Window Menu");
    h.driver.press("Keyboard Shortcuts");
    assert!(h.driver.shows("New Tab"));
    assert!(h.driver.shows("F9"));
}

pub(super) fn make_keystroke(
    keysym: Keysym,
    latin_keysym: Option<Keysym>,
    text: &str,
    modifiers: Held,
) -> Keystroke {
    static BASE: std::sync::OnceLock<Keystroke> = std::sync::OnceLock::new();
    let mut stroke = BASE
        .get_or_init(|| {
            std::thread::spawn(|| {
                struct Capture(Option<Keystroke>);
                impl meridian_toolkit::surface::Component for Capture {
                    type Message = Keystroke;
                    fn update(&mut self, msg: Keystroke) {
                        self.0 = Some(msg);
                    }
                    fn view(
                        &self,
                        _cx: &meridian_toolkit::Context,
                    ) -> Vec<meridian_toolkit::surface::Surface<Keystroke>> {
                        use meridian_toolkit::prelude::*;
                        vec![meridian_toolkit::surface::window(
                            "capture",
                            meridian_toolkit::surface::WindowOptions::default(),
                            empty()
                                .focusable(true)
                                .autofocus()
                                .on_key(|keystroke| Some(keystroke.clone())),
                        )]
                    }
                }
                let mut driver = Driver::new(|_| Capture(None));
                driver.shortcut("a");
                driver.with(|c| c.0.clone()).expect("captured keystroke")
            })
            .join()
            .expect("keystroke helper thread")
        })
        .clone();
    stroke.keysym = keysym;
    stroke.plain = keysym;
    stroke.latin_keysym = latin_keysym;
    stroke.keycode = 0;
    stroke.text = text.to_owned();
    stroke.modifiers = modifiers;
    stroke.pressed = true;
    stroke.repeat = false;
    stroke
}

#[test]
fn update_changed_skips_no_op_and_frame_only_messages() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "shell");
    let app = h.driver.with(|w| Rc::clone(&w.app));
    let mut window = Window { app };
    assert!(!window.update_changed(view::Message::DropOver));
    assert!(!window.update_changed(view::Message::Pasted(None)));
    assert!(!window.update_changed(view::Message::Placed(0.0, 44.0, 800.0, 556.0)));
    assert!(!window.update_changed(view::Message::Scale(1.0)));
    assert!(!window.update_changed(view::Message::Focused(true)));
    assert!(window.update_changed(view::Message::Changed));
}

#[test]
fn narrow_sessions_dialog_collapses_row_actions_into_overflow_menu() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "shell");
    h.deliver(Message::TabProtected {
        terminal: TerminalId(1),
        protected: true,
    });
    h.driver.send(view::Message::Act(Action::Sessions));
    let (ask_id, _) = h.last_ask_id().expect("SessionList asked");
    h.deliver(Message::Answer {
        id: ask_id,
        answer: Answer::SessionList {
            sessions: vec![SessionEntry {
                session: SessionId(1),
                name: Some("work".to_owned()),
                color: None,
                clients: 1,
                panes: 2,
                tabs: vec![WireTab {
                    terminal: TerminalId(1),
                    title: "shell".to_owned(),
                    name: None,
                }],
            }],
        },
    });
    assert!(h.driver.shows("Protected"));
    assert!(h.driver.shows("Rename work"));
    assert!(h.driver.shows("Detach work"));
    assert!(h.driver.shows("More Actions for work"));

    h.driver.resize(360.0, 640.0);
    assert!(h.driver.shows("Protected"));
    assert!(!h.driver.shows("Rename work"));
    assert!(!h.driver.shows("Detach work"));
    assert!(h.driver.shows("More Actions for work"));

    h.driver.press("More Actions for work");
    assert!(h.driver.shows("Rename"));
    assert!(h.driver.shows("Detach"));
    assert!(h.driver.shows("Close"));
    h.driver.press("Rename");
    assert!(h.driver.shows("Rename Session"));
}

#[test]
fn display_scale_updates_via_window_geometry_and_set_scale() {
    use meridian_toolkit::WindowGeometry;

    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    h.driver.resize(360.0, 640.0);
    let _ = h.take_frames();

    h.driver.set_scale(1.5);
    assert!((h.with_app(|app| app.scale) - 1.5).abs() <= f32::EPSILON);
    let frames = h.take_frames();
    let (_, target) = frames.last().expect("scaled frame drawn");
    assert_eq!(target.width, (360.0_f64 * 1.5).round() as u32);
    let cell_15 = h.with_app(|app| app.fonts.cell());

    h.driver.send(view::Message::Geometry(Box::new(
        WindowGeometry::new(360.0, 640.0).scale(2.0),
    )));
    assert!((h.with_app(|app| app.scale) - 2.0).abs() <= f32::EPSILON);
    let cell_20 = h.with_app(|app| app.fonts.cell());
    assert!(cell_20.width >= cell_15.width && cell_20.height >= cell_15.height);

    for invalid in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        h.driver.send(view::Message::Geometry(Box::new(
            WindowGeometry::new(360.0, 640.0).scale(invalid),
        )));
    }
    assert!((h.with_app(|app| app.scale) - 2.0).abs() <= f32::EPSILON);
}

#[test]
fn under_toolbar_places_terminal_at_origin_and_find_never_resizes_pty() {
    let mut h = Harness::new(Config::default());
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    h.driver.resize(800.0, 600.0);
    let _ = h.drain_requests();

    assert_eq!(
        h.with_app(|app| app.placed),
        (0.0, 0.0),
        "under_toolbar must place terminal surface at (0, 0)"
    );
    let toolbar_h =
        meridian_toolkit::toolbar_height(Choices::default().corner_scale).round() as i32;
    let area = h.with_app(App::area).expect("pane area");
    assert_eq!(
        area.y,
        toolbar_h + super::PADDING as i32,
        "pane area.y must clear live toolbar height plus padding"
    );

    let before_lines = h.with_app(|app| app.grid_size).expect("grid size").lines;
    let before_bgs: Vec<_> = h
        .driver
        .drawn_backgrounds()
        .into_iter()
        .map(|bg| bg.rect)
        .collect();
    h.driver.send(view::Message::Act(Action::Find));
    assert!(
        !h.drain_requests()
            .iter()
            .any(|req| matches!(req, Request::Resize { .. })),
        "opening floating Find overlay must not send Request::Resize"
    );
    let find_rect = h
        .driver
        .drawn_backgrounds()
        .into_iter()
        .map(|bg| bg.rect)
        .find(|rect| rect.width > 300.0 && !before_bgs.contains(rect))
        .expect("Find bar glass surface drawn");
    assert!(
        find_rect.y >= toolbar_h as f32 - 0.5,
        "Find overlay y={} must sit below floating toolbar ({toolbar_h})",
        find_rect.y
    );

    h.driver.send(view::Message::Act(Action::TitleBar));
    let hidden_find_rect = h
        .driver
        .drawn_backgrounds()
        .into_iter()
        .map(|bg| bg.rect)
        .find(|rect| {
            rect.width > 300.0
                && rect.height < 100.0
                && (rect.height - find_rect.height).abs() < 2.0
        })
        .expect("Find bar drawn with hidden toolbar");
    assert!(
        hidden_find_rect.y < toolbar_h as f32,
        "Find overlay y={} should shift to top when toolbar is hidden",
        hidden_find_rect.y
    );
    h.driver.send(view::Message::Act(Action::TitleBar));
    let _ = h.drain_requests();

    h.driver.send(view::Message::CloseSearch);
    assert!(
        !h.drain_requests()
            .iter()
            .any(|req| matches!(req, Request::Resize { .. })),
        "closing floating Find overlay must not send Request::Resize"
    );
    assert_eq!(
        h.with_app(|app| app.grid_size).expect("grid size").lines,
        before_lines
    );
}

#[test]
fn header_bar_fullscreen_and_toolbar_height_changes_refit_and_update_rows_above() {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    let visible_lines = h.with_app(|app| app.grid_size).expect("grid size").lines;
    let visible_above = h.with_app(App::above_rows);
    assert!(visible_above > 0);
    assert_eq!(h.with_app(|app| app.grid.above), visible_above);

    // Hiding the title bar drops top_inset to 0, grows grid lines, and clears rows_above.
    h.driver.send(view::Message::Act(Action::TitleBar));
    let hidden_reqs = h.drain_requests();
    assert_eq!(h.with_app(App::top_inset), 0);
    let hidden_lines = h.with_app(|app| app.grid_size).expect("grid size").lines;
    assert!(hidden_lines > visible_lines);
    assert_eq!(h.with_app(|app| app.grid.above), 0);
    assert!(hidden_reqs.contains(&Request::Above {
        terminal: TerminalId(1),
        rows: 0,
    }));

    // Restoring title bar and entering fullscreen also collapses top_inset and grows lines.
    h.driver.send(view::Message::Act(Action::TitleBar));
    let _ = h.drain_requests();
    assert_eq!(
        h.with_app(|app| app.grid_size).expect("grid size").lines,
        visible_lines
    );
    h.driver
        .set_window_state(ToolkitWindowState::default().active(true).fullscreen(true));
    let fs_reqs = h.drain_requests();
    assert_eq!(h.with_app(App::top_inset), 0);
    assert_eq!(
        h.with_app(|app| app.grid_size).expect("grid size").lines,
        hidden_lines
    );
    assert!(fs_reqs.contains(&Request::Above {
        terminal: TerminalId(1),
        rows: 0,
    }));

    // Exiting fullscreen and changing toolbar height reactively updates top_inset and area.y.
    h.driver
        .set_window_state(ToolkitWindowState::default().active(true).fullscreen(false));
    h.driver.send(view::Message::ToolbarHeight(58.0));
    assert_eq!(h.with_app(App::top_inset), 58);
    assert_eq!(
        h.with_app(App::area).expect("area").y,
        58 + super::PADDING as i32
    );
}

#[test]
fn scrolled_past_top_mounts_toolbar_header_band_only_with_scrollback() {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["prompt"], Some((0, 6)), 0, 0, Mode::empty()),
    });
    assert!(
        h.driver
            .drawn_background_of_key("scrolled-header-band")
            .is_none()
    );

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["prompt"], Some((0, 6)), 5, 0, Mode::empty()),
    });
    assert!(
        h.driver
            .drawn_background_of_key("scrolled-header-band")
            .is_some(),
        "scrolled terminal must mount the frosted toolbar header band"
    );

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["oldest"], None, 5, 5, Mode::empty()),
    });
    assert!(
        h.driver
            .drawn_background_of_key("scrolled-header-band")
            .is_none()
    );

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["vim"], Some((0, 0)), 5, 0, Mode::ALT_SCREEN),
    });
    assert!(
        h.driver
            .drawn_background_of_key("scrolled-header-band")
            .is_none()
    );
}

#[test]
fn scrolled_past_top_tracks_top_row_scrollback_alt_screen_and_splits() {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["prompt"], Some((0, 6)), 0, 0, Mode::empty()),
    });
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));

    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["prompt"], Some((0, 6)), 5, 0, Mode::empty()),
    });
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));

    // At the top of history (offset == history), no rows remain above line 0.
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["oldest"], None, 5, 5, Mode::empty()),
    });
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));

    // Alternate screen never shows main scrollback under the toolbar.
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["vim"], Some((0, 0)), 5, 0, Mode::ALT_SCREEN),
    });
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));

    // Horizontal split: bottom pane scrollback does not trigger top-row scrolled_past_top
    // and requests 0 rows_above, while top pane requests above_rows().
    let hsplit = Node::Split {
        vertical: false,
        share: caret_protocol::layout::WHOLE / 2,
        first: Box::new(Node::Pane {
            terminal: TerminalId(1),
        }),
        second: Box::new(Node::Pane {
            terminal: TerminalId(2),
        }),
    };
    let _ = h.drain_requests();
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: hsplit,
    });
    let reqs = h.drain_requests();
    assert!(reqs.contains(&Request::Above {
        terminal: TerminalId(2),
        rows: 0,
    }));
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: wire_frame(&["top"], Some((0, 3)), 0, 0, Mode::empty()),
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(2),
        frame: wire_frame(&["bottom"], Some((0, 6)), 10, 0, Mode::empty()),
    });
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));

    // Vertical split: top-touching vertical divider extends to y = 0 behind the glass toolbar.
    let vsplit = Node::Split {
        vertical: true,
        share: caret_protocol::layout::WHOLE / 2,
        first: Box::new(Node::Pane {
            terminal: TerminalId(1),
        }),
        second: Box::new(Node::Pane {
            terminal: TerminalId(2),
        }),
    };
    let _ = h.take_frames();
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: vsplit,
    });
    let frames = h.take_frames();
    let (job, _) = frames.last().expect("vertical split frame");
    assert!(
        job.quads
            .iter()
            .any(|quad| quad.y == 0.0 && quad.height > 100.0),
        "top-touching vertical split divider must extend to y = 0 behind the toolbar"
    );
    let top_pane = job.panes.first().expect("top pane job");
    assert_eq!(top_pane.area.offset.y, 0);
    assert!(top_pane.constants.origin_y < h.with_app(App::area).unwrap().y);
}

#[test]
fn scrolled_past_top_syncs_on_tab_close_zoom_and_cleared_above_rows() {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    h.attach_single_tab(SessionId(1), TerminalId(1), "zsh");

    // Server sends non-empty v8 above row -> scrolled_past_top true; cleared empty above rows -> false.
    let mut populated = wire_frame(&["prompt"], Some((0, 6)), 5, 0, Mode::empty());
    let above_line = populated.lines + 1;
    populated.rows.push(WireRow {
        line: above_line,
        cells: vec![WireCell {
            column: 0,
            glyph: Some(Glyph {
                text: GlyphText::Char('x'),
                style: 0,
                wide: false,
            }),
            fg: Rgb::from_u32(0xffffff),
            bg: Rgb::from_u32(0x1d1d20),
            underline: Rgb::from_u32(0xffffff),
            flags: CellFlags::empty(),
        }],
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: populated,
    });
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));

    let mut cleared = wire_frame(&["prompt"], Some((0, 6)), 5, 0, Mode::empty());
    cleared.rows.push(WireRow {
        line: above_line,
        cells: Vec::new(),
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(1),
        frame: cleared,
    });
    assert!(
        !h.with_app(|app| app.chrome.scrolled_past_top),
        "empty rows_above after Ctrl+L clear must turn off scrolled_past_top"
    );

    // Zooming a scrolled bottom horizontal-split pane moves it into the top row -> true; unzooming -> false.
    let hsplit = Node::Split {
        vertical: false,
        share: caret_protocol::layout::WHOLE / 2,
        first: Box::new(Node::Pane {
            terminal: TerminalId(1),
        }),
        second: Box::new(Node::Pane {
            terminal: TerminalId(2),
        }),
    };
    h.deliver(Message::Layout {
        session: SessionId(1),
        tab: TerminalId(1),
        root: hsplit,
    });
    h.deliver(Message::Frame {
        terminal: TerminalId(2),
        frame: wire_frame(&["bottom"], Some((0, 6)), 10, 0, Mode::empty()),
    });
    h.with_app_mut(|app| app.focus_pane(TerminalId(2)));
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));
    h.with_app_mut(App::toggle_zoom);
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));
    h.with_app_mut(|app| app.focus_pane(TerminalId(1)));
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));

    // Closing a scrolled active tab syncs scrolled_past_top to the revealed unscrolled tab.
    h.deliver(Message::TabOpened {
        session: SessionId(1),
        index: 1,
        tab: WireTab {
            terminal: TerminalId(3),
            title: "bash".to_owned(),
            name: None,
        },
    });
    h.with_app_mut(|app| app.show(1));
    h.deliver(Message::Frame {
        terminal: TerminalId(3),
        frame: wire_frame(&["scrolled"], Some((0, 8)), 8, 0, Mode::empty()),
    });
    assert!(h.with_app(|app| app.chrome.scrolled_past_top));
    h.deliver(Message::TabClosed {
        session: SessionId(1),
        terminal: TerminalId(3),
    });
    assert!(!h.with_app(|app| app.chrome.scrolled_past_top));
}

#[test]
fn keyed_menu_at_clears_toolbar_when_visible_and_collapses_when_hidden() {
    let mut h = Harness::new(Config::default());
    h.driver.resize(800.0, 600.0);
    let top_inset = h.with_app(App::top_inset) as f32;
    assert!(top_inset > 0.0);
    assert!((h.with_app(App::keyed_menu_at).1 - (top_inset + 8.0)).abs() < 0.5);

    h.driver.send(view::Message::Act(Action::TitleBar));
    assert_eq!(h.with_app(App::top_inset), 0);
    assert!((h.with_app(App::keyed_menu_at).1 - 8.0).abs() < 0.5);
}

#[test]
fn narrow_tab_switcher_scales_with_density_tiers() {
    use meridian_toolkit::Density;

    struct DensityWindow {
        density: Density,
        inner: Window,
    }

    impl ToolkitApp for DensityWindow {
        type Message = view::Message;

        fn choices(&self, session: Choices) -> Choices {
            Choices {
                density: self.density,
                ..self.inner.choices(session)
            }
        }

        fn update(&mut self, message: view::Message) {
            self.inner.update(message);
        }

        fn body(&self, cx: &meridian_toolkit::Context) -> meridian_toolkit::Body<view::Message> {
            self.inner.body(cx)
        }
    }

    for density in [Density::Compact, Density::Default, Density::Comfortable] {
        let expected_h = density.metrics().capsule_height;
        let (writer, _sent) = mpsc::channel();
        let mut driver = AppDriver::with_size(360.0, 480.0, move |ui| DensityWindow {
            density,
            inner: build_window(Config::default(), writer, NEWEST, ui),
        });
        driver.with(|w| {
            w.inner
                .app
                .borrow_mut()
                .received(Received::Message(Message::Attached {
                    session: SessionId(1),
                    tabs: vec![
                        WireTab {
                            terminal: TerminalId(1),
                            title: "one".to_owned(),
                            name: None,
                        },
                        WireTab {
                            terminal: TerminalId(2),
                            title: "two".to_owned(),
                            name: None,
                        },
                    ],
                }));
        });
        driver.settle();
        let pill = driver
            .drawn_background_of_key("narrow-tab-switcher")
            .expect("narrow tab switcher drawn")
            .rect;
        assert!(
            (pill.height - expected_h).abs() < 0.5,
            "density={density:?}: narrow tab switcher height {} must match capsule_height {expected_h}",
            pill.height
        );
        // At 485 px, Comfortable density collapses to the switcher instead of clipping two tabs.
        if density == Density::Comfortable {
            driver.resize(485.0, 480.0);
            assert!(
                driver.shows("one (2)"),
                "Comfortable density at 485 px should use narrow tab switcher"
            );
        }
    }

    // Older v7 servers receive no Request::Above and leave grid.above at 0.
    let mut legacy = Harness::with_version(Config::default(), 7);
    legacy.driver.resize(800.0, 600.0);
    legacy.attach_single_tab(SessionId(1), TerminalId(1), "zsh");
    assert_eq!(legacy.with_app(|app| app.grid.above), 0);
    legacy.driver.send(view::Message::Act(Action::TitleBar));
    assert!(
        !legacy
            .drain_requests()
            .iter()
            .any(|req| matches!(req, Request::Above { .. })),
        "v7 server must not be sent Request::Above"
    );
}

#[test]
fn blink_timer_stays_disarmed_for_steady_hidden_or_suspended_cursor() {
    let mut harness = Harness::new(Config::default());
    harness.with_app_mut(|app| {
        app.focused = true;
        app.suspended = false;
        app.desktop.steady_cursor = false;

        // Hidden cursor must not arm a blink timer.
        app.grid.cursor = None;
        app.grid.cursor_blinks = true;
        app.restart_blink();
        assert!(
            !app.blink.has_timer(),
            "hidden cursor must not arm a 600ms blink timer"
        );

        // Steady cursor must not arm a blink timer.
        app.grid.cursor = Some(WireCursor {
            point: Point { line: 0, column: 0 },
            shape: CursorShape::Block,
            wide: false,
        });
        app.grid.cursor_blinks = false;
        app.restart_blink();
        assert!(
            !app.blink.has_timer(),
            "steady cursor must not arm a 600ms blink timer"
        );

        // Blinking visible cursor arms the timer, and suspend immediately disarms it.
        app.grid.cursor_blinks = true;
        app.restart_blink();
        assert!(app.blink.has_timer(), "blinking cursor must arm timer");

        app.suspended = true;
        app.restart_blink();
        assert!(
            !app.blink.has_timer(),
            "suspending window must drop the blink timer immediately"
        );
    });
}

#[test]
fn openable_link_filter_restricts_schemes_and_remote_file_hosts() {
    use crate::app::menus::is_openable_link;

    for allowed in [
        "https://example.com/path?a=1",
        "http://example.com",
        "HTTPS://EXAMPLE.COM/test",
        "mailto:user@example.com",
        "ftp://files.example.com/pub",
        "ftps://files.example.com/pub",
        "file:///tmp/foo.rs",
        "file://localhost/tmp/foo.rs",
    ] {
        assert!(is_openable_link(allowed), "expected allowed URI: {allowed}");
    }

    for rejected in [
        "",
        "smb://attacker/share",
        "ssh://host/cmd",
        "sftp://host/file",
        "dav://host/share",
        "javascript:alert(1)",
        "file://remote-host/share",
        "https://example.com/\nfoo",
        "https://example.com/\0foo",
        "https://example.com/\x1bfoo",
    ] {
        assert!(
            !is_openable_link(rejected),
            "expected rejected URI: {rejected:?}"
        );
    }
}
