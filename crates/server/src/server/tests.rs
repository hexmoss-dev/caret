use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use caret_protocol::layout::{MOST_PANES, Plan, Side};
use caret_protocol::{Bytes, Command, Frame, GlyphText, Question, Scroll};
use caret_term::Report;

use super::panes::MOST_CONTAINERS;
use super::*;

/// A server with one client, and what that client is sent.
struct Harness {
    server: Server,
    inputs: mpsc::Receiver<Input>,
    sent: mpsc::Receiver<Vec<u8>>,
}

const CLIENT: ClientId = ClientId(1);

const SIZE: Size = Size {
    columns: 40,
    lines: 5,
    cell_width: 8,
    cell_height: 16,
};

/// An outbox, and the messages sent to it.
fn outbox() -> (Outbox, mpsc::Receiver<Vec<u8>>) {
    let (socket, _) = UnixStream::pair().expect("a socket pair");
    let (outbox, queued) = Outbox::new(socket);
    (outbox, queued.messages)
}

fn harness() -> Harness {
    let (events, inputs) = mpsc::channel();
    let mut server = Server::new(events);
    let (writer, sent) = outbox();
    server.handle(Input::Connected {
        client: CLIENT,
        version: caret_protocol::NEWEST,
        writer,
    });
    Harness {
        server,
        inputs,
        sent,
    }
}

impl Harness {
    fn request(&mut self, request: Request) {
        self.server.handle(Input::Request(CLIENT, request));
    }

    /// The next message for the client, letting the terminals' events through while
    /// it waits.
    fn next(&mut self, wanted: impl Fn(&Message) -> bool) -> Message {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            while let Ok(bytes) = self.sent.try_recv() {
                let message = caret_protocol::receive::<Message>(&mut bytes.as_slice())
                    .unwrap()
                    .unwrap();
                if wanted(&message) {
                    return message;
                }
            }
            assert!(Instant::now() < deadline, "no message came");
            if let Ok(input) = self.inputs.recv_timeout(Duration::from_millis(20)) {
                self.server.handle(input);
            }
        }
    }

    fn new_session(&mut self) -> SessionId {
        self.request(Request::Ask {
            id: 1,
            question: Question::NewSession,
        });
        match self.next(|message| matches!(message, Message::Answer { .. })) {
            Message::Answer {
                answer: Answer::Session { session },
                ..
            } => session,
            other => panic!("{other:?}"),
        }
    }

    fn split(&mut self, at: TerminalId, argv: &[&str]) -> TerminalId {
        self.request(Request::Ask {
            id: 3,
            question: Question::Split {
                terminal: at,
                vertical: true,
                command: Command {
                    argv: argv.iter().map(|&arg| arg.to_owned()).collect(),
                    ..Command::default()
                },
                size: SIZE,
            },
        });
        let Message::Answer {
            answer: Answer::Opened { terminal },
            ..
        } = self.next(|message| matches!(message, Message::Answer { id: 3, .. }))
        else {
            panic!("no pane opened");
        };
        terminal
    }

    /// The panes of the next layout the client is sent.
    fn panes(&mut self) -> Vec<TerminalId> {
        match self.next(|message| matches!(message, Message::Layout { .. })) {
            Message::Layout { root, .. } => root.panes(),
            _ => unreachable!(),
        }
    }

    fn open(&mut self, session: SessionId, argv: &[&str]) -> TerminalId {
        self.request(Request::Ask {
            id: 2,
            question: Question::OpenTab {
                session,
                index: 0,
                command: Command {
                    argv: argv.iter().map(|&arg| arg.to_owned()).collect(),
                    hold: true,
                    ..Command::default()
                },
                size: SIZE,
            },
        });
        let Message::Answer {
            answer: Answer::Opened { terminal },
            ..
        } = self.next(|message| matches!(message, Message::Answer { id: 2, .. }))
        else {
            panic!("no terminal opened");
        };
        match self.next(|message| matches!(message, Message::TabOpened { .. })) {
            Message::TabOpened { tab, .. } => assert_eq!(tab.terminal, terminal),
            other => panic!("{other:?}"),
        }
        terminal
    }

    /// Lets what the terminals reported by now reach the loop.
    fn reports(&mut self) {
        std::thread::sleep(Duration::from_millis(10));
        while let Ok(input) = self.inputs.try_recv() {
            self.server.handle(input);
        }
    }

    /// Frames until one shows `text` somewhere.
    fn frame_with(&mut self, terminal: TerminalId, text: &str) -> Frame {
        let mut screen: Vec<String> = Vec::new();
        loop {
            self.request(Request::Frame { terminal });
            let Message::Frame { frame, .. } =
                self.next(|message| matches!(message, Message::Frame { .. }))
            else {
                unreachable!()
            };
            screen.resize(usize::from(frame.lines), String::new());
            for row in &frame.rows {
                screen[usize::from(row.line)] = row
                    .cells
                    .iter()
                    .filter_map(|cell| match &cell.glyph.as_ref()?.text {
                        GlyphText::Char(c) => Some(*c),
                        GlyphText::Cluster(_) => None,
                    })
                    .collect();
            }
            if screen.iter().any(|line| line.contains(text)) {
                return frame;
            }
        }
    }
}

#[test]
fn a_directory_the_shell_told_of_is_answered_while_it_is_there() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let there = std::env::temp_dir();
    let script = format!(
        "printf '\\033]7;file://localhost{}\\007'; \
         read line; printf '\\033]7;file://localhost/no/such/directory\\007'; \
         read line",
        there.display()
    );
    let terminal = harness.open(session, &["sh", "-c", &script]);
    let mut asked = 100;
    let mut directory = |harness: &mut Harness| {
        asked += 1;
        let id = asked;
        harness.request(Request::Ask {
            id,
            question: Question::Directory { terminal },
        });
        match harness
            .next(|message| matches!(message, Message::Answer { id: got, .. } if *got == id))
        {
            Message::Answer {
                answer: Answer::Directory { path },
                ..
            } => path.map_or_else(PathBuf::new, |path| {
                PathBuf::from(OsStr::from_bytes(&path.0))
            }),
            other => panic!("{other:?}"),
        }
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while directory(&mut harness) != there {
        assert!(
            Instant::now() < deadline,
            "the shell's directory never came"
        );
        harness.reports();
    }
    harness.request(Request::Input {
        terminal,
        bytes: Bytes(b"\n".to_vec()),
        bottom: false,
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    while directory(&mut harness) == there {
        assert!(
            Instant::now() < deadline,
            "the shell's new directory never came"
        );
        harness.reports();
    }
    // Gone, so where the program is takes its place.
    assert_ne!(directory(&mut harness), Path::new("/no/such/directory"));
    assert!(directory(&mut harness).is_dir());
}

#[test]
fn a_tab_shows_its_program_and_closes_with_it() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["sh", "-c", "echo hello; read line"]);
    harness.frame_with(terminal, "hello");

    harness.request(Request::Input {
        terminal,
        bytes: Bytes(b"x\n".to_vec()),
        bottom: true,
    });
    harness.next(|message| matches!(message, Message::TabClosed { .. }));
    harness.next(|message| matches!(message, Message::SessionClosed { .. }));
    assert!(harness.server.sessions.is_empty());
}

#[test]
fn a_named_program_tells_its_command_line() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["sleep", "30"]);
    // The program takes over the terminal's process group only once started.
    let mut argv = Vec::new();
    for _ in 0..50 {
        harness.request(Request::Ask {
            id: 6,
            question: Question::Foreground { terminal },
        });
        let answer = harness.next(|message| matches!(message, Message::Answer { id: 6, .. }));
        let Message::Answer {
            answer: Answer::Command { command },
            ..
        } = answer
        else {
            panic!("{answer:?}");
        };
        argv = command.argv;
        if argv.first().is_some_and(|program| program == "sleep") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(argv, ["sleep", "30"]);
}

/// What `Busy` answers for a terminal running `argv` once the answer is `wanted`, or
/// the last answer after a second of asking.
fn busy_once(argv: &[&str], wanted: Option<&str>) -> Option<String> {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, argv);
    let mut program = None;
    for _ in 0..50 {
        harness.request(Request::Ask {
            id: 7,
            question: Question::Busy { terminal },
        });
        let answer = harness.next(|message| matches!(message, Message::Answer { id: 7, .. }));
        let Message::Answer {
            answer: Answer::Busy { program: answered },
            ..
        } = answer
        else {
            panic!("{answer:?}");
        };
        program = answered;
        if program.as_deref() == wanted {
            break;
        }
        harness.reports();
    }
    program
}

#[test]
fn a_program_a_terminal_was_started_with_is_busy() {
    assert_eq!(
        busy_once(&["sleep", "30"], Some("sleep")).as_deref(),
        Some("sleep")
    );
}

#[test]
fn a_job_behind_the_prompt_is_busy() {
    let job = "set -m; sleep 30 & while :; do read -r line; done";
    assert_eq!(
        busy_once(&["sh", "-c", job], Some("sleep")).as_deref(),
        Some("sleep")
    );
}

#[test]
fn a_tab_started_in_a_container_is_not_busy() {
    // The shell inside reports the container it entered, as toolbox's profile does.
    let entered = "printf '\\033]777;container;push;box;toolbox\\033\\\\'; exec sleep 30";
    let idle = busy_once(&["sh", "-c", entered], Some("never"));
    assert_eq!(idle, None);
}

#[test]
fn an_idle_shell_is_not_busy() {
    // Long enough for a wrong answer to have shown itself.
    let idle = busy_once(&["sh", "-c", "read -r line"], Some("never"));
    assert_eq!(idle, None);
}

#[test]
fn a_tab_of_one_pane_takes_a_whole_plan_at_once() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let kept = harness.open(session, &["sleep", "30"]);
    let run = |text: &str| {
        Box::new(Plan::Run {
            command: Command {
                argv: vec![
                    "sh".to_owned(),
                    "-c".to_owned(),
                    format!("echo {text}; sleep 30"),
                ],
                ..Command::default()
            },
            size: SIZE,
        })
    };
    let plan = Plan::Split {
        vertical: true,
        share: 3000,
        first: run("left"),
        second: Box::new(Plan::Split {
            vertical: false,
            share: 5000,
            first: Box::new(Plan::Kept),
            second: run("below"),
        }),
    };
    let arrange = |plan: Plan| Request::Ask {
        id: 5,
        question: Question::Arrange {
            terminal: kept,
            plan,
        },
    };
    harness.request(arrange(*run("nothing kept")));
    assert!(matches!(
        harness.next(|message| matches!(message, Message::Answer { id: 5, .. })),
        Message::Answer {
            answer: Answer::Gone,
            ..
        }
    ));

    harness.request(arrange(plan.clone()));
    let Message::Layout { tab, root, .. } =
        harness.next(|message| matches!(message, Message::Layout { .. }))
    else {
        unreachable!();
    };
    assert_eq!(tab, kept);
    let panes = root.panes();
    assert_eq!(panes.len(), 3);
    assert_eq!(panes[1], kept);
    assert_eq!(root.share(panes[1]), Some(3000));
    harness.frame_with(panes[0], "left");
    harness.frame_with(panes[2], "below");

    harness.request(arrange(plan));
    assert!(matches!(
        harness.next(|message| matches!(message, Message::Answer { id: 5, .. })),
        Message::Answer {
            answer: Answer::Gone,
            ..
        }
    ));
}

#[test]
fn of_the_titles_a_program_sets_at_once_only_the_last_is_sent() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    harness.open(
        session,
        &[
            "sh",
            "-c",
            "printf '\\033]0;one\\007\\033]0;two\\007'; sleep 30",
        ],
    );
    let set = |message: &Message| matches!(message, Message::Title { title, .. } if title == "one" || title == "two");
    match harness.next(set) {
        Message::Title { title, .. } => assert_eq!(title, "two"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_detached_session_keeps_running_and_shows_again_when_attached() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(
        session,
        &["sh", "-c", "echo first; sleep 1; echo second; sleep 30"],
    );
    harness.frame_with(terminal, "first");
    harness.server.handle(Input::Disconnected(CLIENT));
    assert!(harness.server.sessions.contains_key(&session));

    let (writer, sent) = outbox();
    harness.server.handle(Input::Connected {
        client: CLIENT,
        version: caret_protocol::NEWEST,
        writer,
    });
    harness.sent = sent;
    harness.request(Request::Attach { session });
    match harness.next(|message| matches!(message, Message::Attached { .. })) {
        Message::Attached { tabs, .. } => assert_eq!(tabs[0].terminal, terminal),
        other => panic!("{other:?}"),
    }
    harness.frame_with(terminal, "second");
    harness.request(Request::CloseSession { session });
    harness.next(|message| matches!(message, Message::SessionClosed { .. }));
}

#[test]
fn a_held_program_that_fails_keeps_its_tab() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["sh", "-c", "echo oops; exit 3"]);
    match harness.next(|message| matches!(message, Message::Ended { .. })) {
        Message::Ended { code, .. } => assert_eq!(code, Some(3)),
        other => panic!("{other:?}"),
    }
    harness.request(Request::Annotate {
        terminal,
        text: "sh exited with status 3".to_owned(),
    });
    harness.frame_with(terminal, "exitedwithstatus3");
    harness.request(Request::CloseTab { terminal });
    harness.next(|message| matches!(message, Message::SessionClosed { .. }));
}

#[test]
fn a_terminal_says_which_session_it_is_in() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["cat"]);
    harness.request(Request::Ask {
        id: 8,
        question: Question::SessionOf { terminal },
    });
    assert!(matches!(
        harness.next(|message| matches!(message, Message::Answer { id: 8, .. })),
        Message::Answer { answer: Answer::Session { session: found }, .. } if found == session
    ));
    harness.request(Request::Ask {
        id: 9,
        question: Question::SessionOf {
            terminal: TerminalId(9999),
        },
    });
    assert!(matches!(
        harness.next(|message| matches!(message, Message::Answer { id: 9, .. })),
        Message::Answer {
            answer: Answer::Gone,
            ..
        }
    ));
}

#[test]
fn a_program_named_at_the_start_counts_as_running_and_an_idle_shell_does_not() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    harness.open(session, &["sleep", "30"]);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        harness.request(Request::Ask {
            id: 8,
            question: Question::ProgramNames { session },
        });
        let answer = harness.next(|message| matches!(message, Message::Answer { id: 8, .. }));
        let Message::Answer {
            answer: Answer::ProgramNames { programs },
            ..
        } = answer
        else {
            panic!("{answer:?}");
        };
        if programs == ["sleep"] {
            break;
        }
        assert!(Instant::now() < deadline, "it runs {programs:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let idle = harness.new_session();
    harness.request(Request::Attach { session: idle });
    let shell = Command {
        argv: Vec::new(),
        ..Command::default()
    };
    harness.request(Request::Ask {
        id: 10,
        question: Question::OpenTab {
            session: idle,
            index: 0,
            command: shell,
            size: SIZE,
        },
    });
    harness.next(|message| matches!(message, Message::Answer { id: 10, .. }));
    std::thread::sleep(Duration::from_millis(200));
    harness.request(Request::Ask {
        id: 11,
        question: Question::ProgramNames { session: idle },
    });
    assert!(matches!(
        harness.next(|message| matches!(message, Message::Answer { id: 11, .. })),
        Message::Answer { answer: Answer::ProgramNames { programs }, .. } if programs.is_empty()
    ));
}

#[test]
fn every_client_showing_a_session_is_asked_to_let_it_go() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    harness.open(session, &["cat"]);
    harness.request(Request::DetachEveryone { session });
    assert!(matches!(
        harness.next(|message| matches!(message, Message::DetachSession { .. })),
        Message::DetachSession { session: told } if told == session
    ));
    assert!(harness.server.sessions.contains_key(&session));
}

#[test]
fn a_program_that_cannot_start_is_reported() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["/nonexistent/program"]);
    assert!(matches!(
        harness.next(|message| matches!(message, Message::Failed { .. })),
        Message::Failed { .. }
    ));
    harness.frame_with(terminal, "/nonexistent/program:Nosuch");
    harness.request(Request::CloseTab { terminal });
    harness.next(|message| matches!(message, Message::SessionClosed { .. }));
}

#[test]
fn a_terminal_that_crashes_is_replaced_by_one_saying_so() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["cat"]);
    let crashed = Event::Crashed("The terminal crashed".to_owned());
    harness.server.handle(Input::Terminal(terminal, crashed));
    assert!(matches!(
        harness.next(|message| matches!(message, Message::Failed { .. })),
        Message::Failed { .. }
    ));
    harness.frame_with(terminal, "Theterminalcrashed");
    harness.request(Request::CloseTab { terminal });
    harness.next(|message| matches!(message, Message::SessionClosed { .. }));
}

#[test]
fn a_terminal_that_crashes_again_is_not_replaced_again() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["cat"]);
    for _ in 0..2 {
        let crashed = Event::Crashed("The terminal crashed".to_owned());
        harness.server.handle(Input::Terminal(terminal, crashed));
    }
    assert!(harness.server.running(terminal).is_none());
}

#[test]
fn a_tab_moved_to_another_session_leaves_the_first_once_empty() {
    let mut harness = harness();
    let first = harness.new_session();
    harness.request(Request::Attach { session: first });
    let terminal = harness.open(first, &["sh", "-c", "echo moved; sleep 30"]);
    let second = harness.new_session();
    harness.request(Request::Attach { session: second });
    harness.request(Request::MoveTab {
        terminal,
        session: second,
        index: 0,
    });
    harness
        .next(|message| matches!(message, Message::SessionClosed { session } if *session == first));
    assert_eq!(harness.server.sessions[&second].tabs[0].key, terminal);
    harness.frame_with(terminal, "moved");
    harness.request(Request::CloseSession { session: second });
}

#[test]
fn a_frame_asked_for_comes_after_its_tab_moves_between_sessions_the_client_shows() {
    let mut harness = harness();
    let first = harness.new_session();
    harness.request(Request::Attach { session: first });
    let terminal = harness.open(
        first,
        &["sh", "-c", "echo before; read _; echo after; sleep 30"],
    );
    let second = harness.new_session();
    harness.request(Request::Attach { session: second });
    harness.frame_with(terminal, "before");
    harness.request(Request::Frame { terminal });
    harness.request(Request::MoveTab {
        terminal,
        session: second,
        index: 0,
    });
    harness.request(Request::Input {
        terminal,
        bytes: Bytes(b"\n".to_vec()),
        bottom: false,
    });
    harness.next(
        |message| matches!(message, Message::Frame { terminal: framed, .. } if *framed == terminal),
    );
    harness.request(Request::CloseSession { session: second });
}

#[test]
fn found_text_is_selected() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["sh", "-c", "echo a needle here; sleep 30"]);
    harness.frame_with(terminal, "needle");
    harness.request(Request::Ask {
        id: 9,
        question: Question::Find {
            terminal,
            text: "needle".to_owned(),
            upwards: true,
        },
    });
    match harness.next(|message| matches!(message, Message::Answer { id: 9, .. })) {
        Message::Answer { answer, .. } => assert_eq!(answer, Answer::Found { found: true }),
        other => panic!("{other:?}"),
    }
    harness.request(Request::Ask {
        id: 10,
        question: Question::SelectionText { terminal },
    });
    match harness.next(|message| matches!(message, Message::Answer { id: 10, .. })) {
        Message::Answer { answer, .. } => assert_eq!(
            answer,
            Answer::Text {
                text: Some("needle".to_owned())
            }
        ),
        other => panic!("{other:?}"),
    }
    harness.request(Request::CloseSession { session });
}

#[test]
fn a_tab_of_panes_closes_with_its_last() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let first = harness.open(session, &["sh", "-c", "echo left; sleep 30"]);
    let second = harness.split(first, &["sh", "-c", "echo right; sleep 30"]);
    assert_eq!(harness.panes(), [first, second]);
    harness.frame_with(second, "right");

    harness.request(Request::ClosePane { terminal: first });
    assert_eq!(harness.panes(), [second]);
    // The tab keeps the name it was opened with.
    harness.request(Request::ClosePane { terminal: second });
    match harness.next(|message| matches!(message, Message::TabClosed { .. })) {
        Message::TabClosed { terminal, .. } => assert_eq!(terminal, first),
        other => panic!("{other:?}"),
    }
    harness.next(|message| matches!(message, Message::SessionClosed { .. }));
}

#[test]
fn panes_trade_places_move_and_go_to_tabs_of_their_own() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let first = harness.open(session, &["sh", "-c", "sleep 30"]);
    let second = harness.split(first, &["sh", "-c", "sleep 30"]);
    assert_eq!(harness.panes(), [first, second]);
    let third = harness.split(second, &["sh", "-c", "sleep 30"]);
    assert_eq!(harness.panes(), [first, second, third]);

    harness.request(Request::SwapPanes {
        terminal: first,
        other: third,
    });
    assert_eq!(harness.panes(), [third, second, first]);
    harness.request(Request::MovePane {
        terminal: third,
        beside: first,
        side: Side::Below,
    });
    assert_eq!(harness.panes(), [second, first, third]);

    let opened = |harness: &mut Harness| match harness
        .next(|message| matches!(message, Message::TabOpened { .. }))
    {
        Message::TabOpened { index, tab, .. } => (index, tab.terminal),
        _ => unreachable!(),
    };
    harness.request(Request::PaneToTab { terminal: second });
    assert_eq!(harness.panes(), [first, third]);
    let (index, key) = opened(&mut harness);
    assert_eq!(index, 1);
    match harness.next(|message| matches!(message, Message::Layout { .. })) {
        Message::Layout { tab, root, .. } => {
            assert_eq!((tab, root.panes()), (key, vec![second]));
        }
        _ => unreachable!(),
    }

    // The tab keeps the pane it is known by, and the others leave it.
    harness.request(Request::PaneToTab { terminal: first });
    assert_eq!(harness.panes(), [first]);
    let (index, key) = opened(&mut harness);
    assert_eq!(index, 0);
    match harness.next(|message| matches!(message, Message::Layout { .. })) {
        Message::Layout { tab, root, .. } => {
            assert_eq!((tab, root.panes()), (key, vec![third]));
        }
        _ => unreachable!(),
    }
    harness.request(Request::CloseSession { session });
}

#[test]
fn a_named_session_is_listed_and_attached_with_its_name_and_colour() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    harness.open(session, &["sh", "-c", "sleep 30"]);
    harness.request(Request::NameSession {
        session,
        name: Some("build".to_owned()),
    });
    harness.request(Request::ColorSession {
        session,
        color: Some(3),
    });
    harness.request(Request::Ask {
        id: 4,
        question: Question::SessionList,
    });
    match harness.next(|message| matches!(message, Message::Answer { id: 4, .. })) {
        Message::Answer {
            answer: Answer::SessionList { sessions },
            ..
        } => {
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].name.as_deref(), Some("build"));
            assert_eq!(sessions[0].color, Some(3));
            assert_eq!((sessions[0].tabs.len(), sessions[0].panes), (1, 1));
        }
        other => panic!("{other:?}"),
    }
    // Attaching again, the name comes after the tabs.
    harness.request(Request::Detach { session });
    harness.request(Request::Attach { session });
    harness.next(|message| matches!(message, Message::Attached { .. }));
    match harness.next(|message| matches!(message, Message::SessionNamed { .. })) {
        Message::SessionNamed { name, .. } => assert_eq!(name.as_deref(), Some("build")),
        _ => unreachable!(),
    }
    match harness.next(|message| matches!(message, Message::SessionColored { .. })) {
        Message::SessionColored { color, .. } => assert_eq!(color, Some(3)),
        _ => unreachable!(),
    }
    harness.request(Request::CloseSession { session });
}

#[test]
fn the_next_window_on_a_session_hears_what_the_last_one_left() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let tab = harness.open(session, &["sh", "-c", "sleep 30"]);
    harness.request(Request::RememberSession {
        session,
        tab: Some(tab),
        profile: Some("work".to_owned()),
    });
    harness.request(Request::Detach { session });
    harness.request(Request::Attach { session });
    match harness.next(|message| matches!(message, Message::SessionRemembered { .. })) {
        Message::SessionRemembered {
            tab: remembered,
            profile,
            ..
        } => {
            assert_eq!(remembered, Some(tab));
            assert_eq!(profile.as_deref(), Some("work"));
        }
        _ => unreachable!(),
    }
    harness.request(Request::CloseSession { session });
}

#[test]
fn a_client_from_before_panes_sees_a_tab_as_its_first_pane() {
    const OLDER: ClientId = ClientId(2);
    let mut harness = harness();
    let (writer, older) = outbox();
    harness.server.handle(Input::Connected {
        client: OLDER,
        version: 1,
        writer,
    });
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    harness
        .server
        .handle(Input::Request(OLDER, Request::Attach { session }));
    let first = harness.open(session, &["sh", "-c", "sleep 30"]);
    let second = harness.split(first, &["sh", "-c", "sleep 30"]);
    assert_eq!(harness.panes(), [first, second]);
    harness.request(Request::ClosePane { terminal: first });
    assert_eq!(harness.panes(), [second]);

    let told: Vec<Message> = older
        .try_iter()
        .map(|bytes| {
            caret_protocol::receive::<Message>(&mut bytes.as_slice())
                .unwrap()
                .unwrap()
        })
        .collect();
    assert!(
        !told
            .iter()
            .any(|message| matches!(message, Message::Layout { .. }))
    );
    let tabs: Vec<(bool, TerminalId)> = told
        .iter()
        .filter_map(|message| match message {
            Message::TabOpened { tab, .. } => Some((true, tab.terminal)),
            Message::TabClosed { terminal, .. } => Some((false, *terminal)),
            _ => None,
        })
        .collect();
    assert_eq!(tabs, [(true, first), (true, second), (false, first)]);
    harness.request(Request::CloseSession { session });
}

#[test]
fn a_client_from_before_panes_sees_a_tab_laid_out_by_a_plan_as_its_new_first_pane() {
    const OLDER: ClientId = ClientId(2);
    let mut harness = harness();
    let (writer, older) = outbox();
    harness.server.handle(Input::Connected {
        client: OLDER,
        version: 1,
        writer,
    });
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    harness
        .server
        .handle(Input::Request(OLDER, Request::Attach { session }));
    let kept = harness.open(session, &["sh", "-c", "sleep 30"]);
    harness.request(Request::Ask {
        id: 5,
        question: Question::Arrange {
            terminal: kept,
            plan: Plan::Split {
                vertical: true,
                share: 5000,
                first: Box::new(Plan::Run {
                    command: Command {
                        argv: vec!["sleep".to_owned(), "30".to_owned()],
                        ..Command::default()
                    },
                    size: SIZE,
                }),
                second: Box::new(Plan::Kept),
            },
        },
    });
    let first = harness.panes()[0];
    assert_ne!(first, kept);
    assert!(harness.server.terminals[&first].views.contains_key(&OLDER));
    assert!(!harness.server.terminals[&kept].views.contains_key(&OLDER));
    let tabs: Vec<(bool, TerminalId)> = older
        .try_iter()
        .filter_map(|bytes| {
            match caret_protocol::receive::<Message>(&mut bytes.as_slice()).ok()?? {
                Message::TabOpened { tab, .. } => Some((true, tab.terminal)),
                Message::TabClosed { terminal, .. } => Some((false, terminal)),
                _ => None,
            }
        })
        .collect();
    assert_eq!(tabs, [(true, kept), (true, first), (false, kept)]);
    harness.request(Request::CloseSession { session });
}

/// A deterministic run of what clients might ask, sensible or not.
struct Chaos {
    state: u64,
    terminals: Vec<TerminalId>,
    sessions: Vec<SessionId>,
}

impl Chaos {
    fn next(&mut self) -> u64 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        self.state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() >> 33) as usize % limit
    }

    fn terminal(&mut self) -> TerminalId {
        let known = self.terminals.len();
        if known > 0 && self.below(8) > 0 {
            let at = self.below(known);
            self.terminals[at]
        } else {
            TerminalId(self.below(40) as u32)
        }
    }

    fn session(&mut self) -> SessionId {
        let known = self.sessions.len();
        if known > 0 && self.below(8) > 0 {
            let at = self.below(known);
            self.sessions[at]
        } else {
            SessionId(self.below(10) as u32)
        }
    }

    fn command(&mut self) -> Command {
        let program: &[&str] = match self.below(6) {
            0 => &["/no/such/program"],
            1 => &["sh", "-c", "exit 3"],
            2 => &[
                "sh",
                "-c",
                "printf '\\033]0;title\\007\\033]9;note\\007\\033[6n'; cat",
            ],
            _ => &["cat"],
        };
        Command {
            argv: program.iter().map(|&arg| arg.to_owned()).collect(),
            hold: self.below(2) == 0,
            ..Command::default()
        }
    }

    fn size(&mut self) -> Size {
        let far = [0, 1, 2, 5, 40, 200];
        Size {
            columns: far[self.below(far.len())],
            lines: far[self.below(far.len())],
            cell_width: 8,
            cell_height: 16,
        }
    }

    fn plan(&mut self, depth: usize) -> Plan {
        match self.below(4) {
            0 | 1 if depth < 3 => Plan::Split {
                vertical: self.below(2) == 0,
                share: self.next() as u16,
                first: Box::new(self.plan(depth + 1)),
                second: Box::new(self.plan(depth + 1)),
            },
            2 => Plan::Kept,
            _ => Plan::Run {
                command: self.command(),
                size: self.size(),
            },
        }
    }

    fn question(&mut self) -> Question {
        let terminal = self.terminal();
        let session = self.session();
        match self.below(24) {
            0 => Question::Sessions,
            1 => Question::SessionList,
            2 => Question::Programs {
                sessions: vec![session],
            },
            3 => Question::NewSession,
            4 => Question::SelectionText { terminal },
            5 => Question::LinkAt {
                terminal,
                point: caret_protocol::Point {
                    line: self.next() as u16,
                    column: self.next() as u16,
                },
            },
            6 => Question::Find {
                terminal,
                text: "a".to_owned(),
                upwards: self.below(2) == 0,
            },
            7 => Question::Busy { terminal },
            8 => Question::Foreground { terminal },
            9 => Question::Directory { terminal },
            10 => Question::NextCommand { terminal },
            11..=16 => Question::OpenTab {
                session,
                index: self.next() as u32,
                command: self.command(),
                size: self.size(),
            },
            17..=21 => Question::Split {
                terminal,
                vertical: self.below(2) == 0,
                command: self.command(),
                size: self.size(),
            },
            _ => Question::Arrange {
                terminal,
                plan: self.plan(0),
            },
        }
    }

    fn request(&mut self) -> Request {
        let terminal = self.terminal();
        let other = self.terminal();
        let session = self.session();
        if self.sessions.is_empty() {
            return Request::Ask {
                id: 1,
                question: Question::NewSession,
            };
        }
        match self.below(48) {
            0..=25 => Request::Ask {
                id: self.next() as u32,
                question: self.question(),
            },
            26..=30 => Request::Attach { session },
            31 => Request::Detach { session },
            32 => Request::CloseTab { terminal },
            33 => Request::ClosePane { terminal },
            34 => Request::Divide {
                terminal,
                share: self.next() as u16,
            },
            35 => Request::SwapPanes { terminal, other },
            36 => Request::MovePane {
                terminal,
                beside: other,
                side: caret_protocol::layout::Side::Below,
            },
            37 => Request::PaneToTab { terminal },
            38 => Request::MoveTab {
                terminal,
                session,
                index: self.next() as u32,
            },
            39 => Request::Resize {
                terminal,
                size: self.size(),
            },
            40 => Request::Frame { terminal },
            41 => Request::Input {
                terminal,
                bytes: Bytes(b"typed\n".to_vec()),
                bottom: self.below(2) == 0,
            },
            42 => Request::Scroll {
                terminal,
                scroll: Scroll::Lines {
                    lines: self.next() as i32,
                },
            },
            43 => Request::Focus {
                terminal,
                focused: self.below(2) == 0,
            },
            44 if self.sessions.len() > 2 => Request::CloseSession { session },
            45 => Request::Select {
                terminal,
                select: caret_protocol::Select::Start {
                    kind: caret_protocol::SelectionKind::Word,
                    point: caret_protocol::Point {
                        line: self.next() as u16,
                        column: self.next() as u16,
                    },
                    right: false,
                },
            },
            46 => Request::Hover {
                terminal,
                point: Some(caret_protocol::Point {
                    line: self.next() as u16,
                    column: self.next() as u16,
                }),
            },
            _ => Request::Annotate {
                terminal,
                text: "note".to_owned(),
            },
        }
    }
}

/// What the rest of the server takes for granted about its state.
fn check_state(server: &Server, seed: u64) {
    let mut seen = BTreeSet::new();
    for (id, session) in &server.sessions {
        for tab in &session.tabs {
            for pane in tab.root.panes() {
                assert!(seen.insert(pane), "seed {seed}: {pane:?} is in two tabs");
                let entry = server.terminals.get(&pane);
                assert!(entry.is_some(), "seed {seed}: {pane:?} has no terminal");
                assert_eq!(entry.map(|entry| entry.session), Some(*id), "seed {seed}");
            }
            assert!(tab.root.panes().len() <= MOST_PANES, "seed {seed}");
        }
        for client in &session.clients {
            assert!(
                server
                    .clients
                    .get(client)
                    .is_some_and(|state| state.sessions.contains(id)),
                "seed {seed}: {client:?} is not told it is in {id:?}"
            );
        }
    }
    for terminal in server.terminals.keys() {
        assert!(
            seen.contains(terminal),
            "seed {seed}: {terminal:?} is in no tab"
        );
    }
    for state in server.clients.values() {
        for session in &state.sessions {
            assert!(server.sessions.contains_key(session), "seed {seed}");
        }
    }
    // Each client sees the panes of the sessions it shows, as far as its version
    // knows panes, and nothing else.
    for (terminal, entry) in &server.terminals {
        let Some(session) = server.sessions.get(&entry.session) else {
            continue;
        };
        let tab = session.tabs.iter().find(|tab| tab.root.contains(*terminal));
        for client in &session.clients {
            let version = server.version(*client);
            let shown = tab.is_some_and(|tab| tab.shown(version).contains(terminal));
            assert_eq!(
                entry.views.contains_key(client),
                shown,
                "seed {seed}: {client:?} sees {terminal:?}"
            );
        }
        for client in entry.views.keys() {
            assert!(
                session.clients.contains(client),
                "seed {seed}: {client:?} sees {terminal:?} of a session it left"
            );
        }
    }
}

#[test]
fn a_session_its_client_never_used_goes_with_the_client() {
    let mut harness = harness();
    harness.new_session();
    assert_eq!(harness.server.sessions.len(), 1);
    harness.server.handle(Input::Disconnected(CLIENT));
    assert!(harness.server.sessions.is_empty());
}

#[test]
fn a_session_with_a_tab_stays_when_the_client_that_asked_for_it_goes() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    harness.open(session, &["cat"]);
    harness.server.handle(Input::Disconnected(CLIENT));
    assert_eq!(harness.server.sessions.len(), 1);
}

#[test]
fn a_program_that_closes_its_terminal_and_opens_it_again_is_still_shown() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let script = "exec 0<&- 1>&- 2>&-; sleep 0.4; echo back > /dev/tty; sleep 20";
    let terminal = harness.open(session, &["sh", "-c", script]);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        harness.request(Request::Frame { terminal });
        let Message::Frame { frame, .. } =
            harness.next(|message| matches!(message, Message::Frame { .. }))
        else {
            panic!("not a frame");
        };
        let shown = frame.rows.iter().any(|row| {
            row.cells.iter().any(
                |cell| matches!(&cell.glyph, Some(glyph) if glyph.text == GlyphText::Char('b')),
            )
        });
        if shown {
            break;
        }
        assert!(Instant::now() < deadline, "what it wrote never showed");
    }
}

#[test]
fn what_is_typed_before_a_program_has_started_reaches_it() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["sh", "-c", "read line; exit $line"]);
    harness.request(Request::Input {
        terminal,
        bytes: Bytes(b"0\n".to_vec()),
        bottom: false,
    });
    harness.next(|message| matches!(message, Message::TabClosed { .. }));
}

#[test]
fn random_clients_leave_the_server_whole() {
    for seed in 1..=8u64 {
        let mut chaos = Chaos {
            state: seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
            terminals: Vec::new(),
            sessions: Vec::new(),
        };
        let mut harness = harness();
        let (writer, _older_sent) = outbox();
        let older = ClientId(2);
        harness.server.handle(Input::Connected {
            client: older,
            version: 1,
            writer,
        });
        for step in 0..400 {
            let request = chaos.request();
            let client = if chaos.below(5) == 0 { older } else { CLIENT };
            harness.server.handle(Input::Request(client, request));
            while let Ok(input) = harness.inputs.try_recv() {
                harness.server.handle(input);
            }
            while harness.sent.try_recv().is_ok() {}
            chaos.terminals = harness.server.terminals.keys().copied().collect();
            chaos.terminals.sort();
            chaos.sessions = harness.server.sessions.keys().copied().collect();
            check_state(&harness.server, seed);
            if step % 100 == 99 {
                harness.server.handle(Input::Disconnected(older));
                let (writer, _) = outbox();
                harness.server.handle(Input::Connected {
                    client: older,
                    version: 1,
                    writer,
                });
            }
        }
        for session in chaos.sessions.clone() {
            harness.request(Request::CloseSession { session });
        }
        check_state(&harness.server, seed);
    }
}

#[test]
fn a_protected_tab_cannot_be_closed_nor_can_its_session_until_unprotected() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let first = harness.open(session, &["cat"]);
    let second = harness.open(session, &["cat"]);
    let split = harness.split(first, &["cat"]);
    harness.next(|message| matches!(message, Message::Layout { tab, .. } if *tab == first));

    // Protect the first tab; server broadcasts TabProtected and reports it in ProtectedTabs.
    harness.request(Request::ProtectTab {
        terminal: first,
        protected: true,
    });
    assert_eq!(
        harness.next(|message| matches!(message, Message::TabProtected { .. })),
        Message::TabProtected {
            terminal: first,
            protected: true,
        }
    );
    harness.request(Request::Ask {
        id: 10,
        question: Question::ProtectedTabs,
    });
    assert_eq!(
        harness.next(|message| matches!(message, Message::Answer { id: 10, .. })),
        Message::Answer {
            id: 10,
            answer: Answer::ProtectedTabs {
                tabs: vec![(session, first)],
            },
        }
    );

    // ClosePane on either pane, CloseTab on the protected tab, and CloseSession are all ignored.
    harness.request(Request::ClosePane { terminal: first });
    harness.request(Request::ClosePane { terminal: split });
    harness.request(Request::CloseTab { terminal: first });
    harness.request(Request::CloseSession { session });
    assert_eq!(harness.server.sessions[&session].tabs.len(), 2);
    assert_eq!(
        harness.server.sessions[&session]
            .tabs
            .iter()
            .find(|tab| tab.key == first)
            .unwrap()
            .root
            .panes()
            .len(),
        2
    );

    // An unprotected tab in the same session can still be closed.
    harness.request(Request::CloseTab { terminal: second });
    harness.next(
        |message| matches!(message, Message::TabClosed { terminal, .. } if *terminal == second),
    );
    assert_eq!(harness.server.sessions[&session].tabs.len(), 1);

    // Moving the protected tab to a new session preserves protection.
    let other = harness.new_session();
    harness.request(Request::MoveTab {
        terminal: first,
        session: other,
        index: 0,
    });
    harness.request(Request::Ask {
        id: 11,
        question: Question::ProtectedTabs,
    });
    assert_eq!(
        harness.next(|message| matches!(message, Message::Answer { id: 11, .. })),
        Message::Answer {
            id: 11,
            answer: Answer::ProtectedTabs {
                tabs: vec![(other, first)],
            },
        }
    );

    // Unprotecting clears protection and lets the session close.
    harness.request(Request::ProtectTab {
        terminal: first,
        protected: false,
    });
    harness.request(Request::Ask {
        id: 12,
        question: Question::ProtectedTabs,
    });
    assert_eq!(
        harness.next(|message| matches!(message, Message::Answer { id: 12, .. })),
        Message::Answer {
            id: 12,
            answer: Answer::ProtectedTabs { tabs: Vec::new() },
        }
    );
    harness.request(Request::CloseSession { session: other });
    assert!(harness.server.sessions.is_empty());
}

#[test]
fn tab_protection_syncs_on_reattach_for_new_clients_only() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let first = harness.open(session, &["cat"]);
    harness.request(Request::ProtectTab {
        terminal: first,
        protected: true,
    });
    harness.next(|message| matches!(message, Message::TabProtected { .. }));

    // Reattaching a v7 client receives TabProtected; an older v6 client does not.
    let (v7_writer, v7_sent) = outbox();
    let v7 = ClientId(2);
    harness.server.handle(Input::Connected {
        client: v7,
        version: caret_protocol::NEWEST,
        writer: v7_writer,
    });
    harness
        .server
        .handle(Input::Request(v7, Request::Attach { session }));
    let mut v7_msgs = Vec::new();
    while let Ok(bytes) = v7_sent.try_recv() {
        if let Ok(Some(msg)) = caret_protocol::receive::<Message>(&mut bytes.as_slice()) {
            v7_msgs.push(msg);
        }
    }
    assert!(v7_msgs.contains(&Message::TabProtected {
        terminal: first,
        protected: true,
    }));

    let (v6_writer, v6_sent) = outbox();
    let v6 = ClientId(3);
    harness.server.handle(Input::Connected {
        client: v6,
        version: 6,
        writer: v6_writer,
    });
    harness
        .server
        .handle(Input::Request(v6, Request::Attach { session }));
    while let Ok(bytes) = v6_sent.try_recv() {
        if let Ok(Some(msg)) = caret_protocol::receive::<Message>(&mut bytes.as_slice()) {
            assert!(
                !matches!(msg, Message::TabProtected { .. }),
                "v6 client must not receive TabProtected"
            );
        }
    }

    harness.request(Request::ProtectTab {
        terminal: first,
        protected: false,
    });
    harness.request(Request::CloseSession { session });
}

#[test]
fn a_protected_tab_still_closes_when_its_program_exits_naturally() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["sh", "-c", "read line; exit 0"]);
    harness.request(Request::ProtectTab {
        terminal,
        protected: true,
    });
    harness.next(|message| matches!(message, Message::TabProtected { .. }));
    harness.request(Request::Input {
        terminal,
        bytes: Bytes(b"\n".to_vec()),
        bottom: false,
    });
    harness.next(
        |message| matches!(message, Message::TabClosed { terminal: closed, .. } if *closed == terminal),
    );
}

#[test]
fn rows_above_request_serves_v8_clients_and_ignores_v7_clients() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(
        session,
        &[
            "sh",
            "-c",
            "for i in $(seq 1 40); do printf 'line-%02d\\n' \"$i\"; done; sleep 5",
        ],
    );
    harness.request(Request::Above { terminal, rows: 3 });

    // Wait until output has scrolled into history and v8 frame includes lines + 1..=lines + 3.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut got_above = false;
    while Instant::now() < deadline {
        harness.request(Request::Frame { terminal });
        let msg = harness.next(
            |message| matches!(message, Message::Frame { terminal: id, .. } if *id == terminal),
        );
        if let Message::Frame { frame, .. } = msg
            && frame.history >= 3
            && frame.rows.iter().any(|row| row.line == frame.lines + 1)
        {
            got_above = true;
            break;
        }
    }
    assert!(got_above, "v8 client should receive scrollback rows above");

    // A v7 client attached to the same session never receives rows past `lines`.
    let (v7_writer, v7_sent) = outbox();
    let v7 = ClientId(2);
    harness.server.handle(Input::Connected {
        client: v7,
        version: 7,
        writer: v7_writer,
    });
    harness
        .server
        .handle(Input::Request(v7, Request::Attach { session }));
    harness
        .server
        .handle(Input::Request(v7, Request::Above { terminal, rows: 3 }));
    harness
        .server
        .handle(Input::Request(v7, Request::Frame { terminal }));
    let v7_deadline = Instant::now() + Duration::from_secs(5);
    let mut v7_frame = None;
    while Instant::now() < v7_deadline && v7_frame.is_none() {
        while let Ok(bytes) = v7_sent.try_recv() {
            if let Ok(Some(Message::Frame {
                terminal: id,
                frame,
            })) = caret_protocol::receive::<Message>(&mut bytes.as_slice())
                && id == terminal
            {
                v7_frame = Some(frame);
            }
        }
        if let Ok(input) = harness.inputs.recv_timeout(Duration::from_millis(20)) {
            harness.server.handle(input);
        }
    }
    let v7_frame = v7_frame.expect("v7 client received frame");
    assert!(
        v7_frame.rows.iter().all(|row| row.line <= v7_frame.lines),
        "v7 client must not receive v8 rows_above"
    );

    harness.request(Request::CloseSession { session });
}

#[test]
fn container_stack_evicts_oldest_past_cap_and_pops_lifo() {
    let mut harness = harness();
    let session = harness.new_session();
    harness.request(Request::Attach { session });
    let terminal = harness.open(session, &["sleep", "30"]);

    for index in 0..MOST_CONTAINERS + 2 {
        harness.server.report(
            terminal,
            Report::ContainerEntered {
                name: format!("box-{index}"),
                runtime: "toolbox".to_owned(),
            },
        );
    }

    let entry = harness
        .server
        .terminals
        .get(&terminal)
        .expect("terminal exists");
    assert_eq!(entry.containers.len(), MOST_CONTAINERS);
    assert_eq!(
        entry.containers.front().map(|(name, _)| name.as_str()),
        Some("box-2")
    );
    assert_eq!(
        entry.containers.back().map(|(name, _)| name.as_str()),
        Some(format!("box-{}", MOST_CONTAINERS + 1).as_str())
    );

    harness.request(Request::Ask {
        id: 41,
        question: Question::NextCommand { terminal },
    });
    let Message::Answer {
        answer: Answer::Command { command },
        ..
    } = harness.next(|message| matches!(message, Message::Answer { id: 41, .. }))
    else {
        panic!("expected next command answer");
    };
    assert_eq!(
        command.argv,
        vec![
            "toolbox".to_owned(),
            "enter".to_owned(),
            format!("box-{}", MOST_CONTAINERS + 1),
        ]
    );

    for expected in (2..MOST_CONTAINERS + 2).rev() {
        let top = harness
            .server
            .terminals
            .get(&terminal)
            .and_then(|e| e.containers.back())
            .map(|(name, _)| name.as_str());
        assert_eq!(top, Some(format!("box-{expected}").as_str()));
        harness.server.report(terminal, Report::ContainerLeft);
    }
    assert!(
        harness
            .server
            .terminals
            .get(&terminal)
            .expect("terminal exists")
            .containers
            .is_empty()
    );

    harness.request(Request::Ask {
        id: 42,
        question: Question::NextCommand { terminal },
    });
    let Message::Answer {
        answer: Answer::Command { command },
        ..
    } = harness.next(|message| matches!(message, Message::Answer { id: 42, .. }))
    else {
        panic!("expected empty next command answer");
    };
    assert_eq!(command.argv, Vec::<String>::new());

    harness.request(Request::CloseSession { session });
}
