use std::os::unix::net::UnixStream;

use super::*;

#[test]
fn a_client_and_server_agree_on_the_newest_version_both_speak() {
    let (mut client, mut server) = UnixStream::pair().unwrap();
    let server = std::thread::spawn(move || welcome(&mut server).unwrap());
    assert_eq!(greet(&mut client, NEWEST).unwrap(), NEWEST);
    assert_eq!(server.join().unwrap(), Some(NEWEST));
}

#[test]
fn a_client_of_an_older_version_is_spoken_to_in_it() {
    let (mut client, mut server) = UnixStream::pair().unwrap();
    let server = std::thread::spawn(move || welcome(&mut server).unwrap());
    assert_eq!(greet(&mut client, 1).unwrap(), 1);
    assert_eq!(server.join().unwrap(), Some(1));
}

#[test]
fn a_client_too_new_for_the_server_is_told_so() {
    let (mut client, mut server) = UnixStream::pair().unwrap();
    let server = std::thread::spawn(move || welcome(&mut server).unwrap());
    let mut hello = MAGIC.to_vec();
    hello.extend_from_slice(&(NEWEST + 1).to_le_bytes());
    hello.extend_from_slice(&(NEWEST + 5).to_le_bytes());
    client.write_all(&hello).unwrap();
    let mut answer = [0; 10];
    client.read_exact(&mut answer).unwrap();
    assert_eq!(answer[8..], [0, 0]);
    assert_eq!(server.join().unwrap(), None);
}

#[test]
fn messages_go_through_whole() {
    let request = Request::Ask {
        id: 4,
        question: Question::OpenTab {
            session: SessionId(3),
            index: 1,
            command: Command {
                argv: vec!["htop".to_owned()],
                directory: Some(Bytes(b"/tmp".to_vec())),
                env: vec![("TERM".to_owned(), "dumb".to_owned())],
                hold: true,
            },
            size: Size {
                columns: 80,
                lines: 24,
                cell_width: 9,
                cell_height: 18,
            },
        },
    };
    let frame = Message::Frame {
        terminal: TerminalId(7),
        frame: Frame {
            columns: 80,
            lines: 24,
            rows: vec![Row {
                line: 2,
                cells: vec![Cell {
                    column: 4,
                    glyph: Some(Glyph {
                        text: GlyphText::Cluster("e\u{301}".into()),
                        style: BOLD,
                        wide: false,
                    }),
                    fg: Rgb::from_u32(0xffffff),
                    bg: Rgb::from_u32(0x1d1d20),
                    underline: Rgb::from_u32(0xff0000),
                    flags: CellFlags::UNDERCURL,
                }],
            }],
            cursor: Some(Cursor {
                point: Point { line: 2, column: 5 },
                shape: CursorShape::Beam,
                wide: false,
            }),
            mode: Mode::APP_CURSOR | Mode::SGR_MOUSE,
            history: 1000,
            offset: 3,
            ..Frame::default()
        },
    };
    let mut buffer = Vec::new();
    send(&mut buffer, &request).unwrap();
    send(&mut buffer, &frame).unwrap();
    let mut input = buffer.as_slice();
    assert_eq!(receive::<Request>(&mut input).unwrap(), Some(request));
    assert_eq!(receive::<Message>(&mut input).unwrap(), Some(frame));
    assert_eq!(receive::<Message>(&mut input).unwrap(), None);
}

#[test]
fn a_message_longer_than_allowed_is_refused_before_it_is_read() {
    let length = (LONGEST as u32 + 1).to_le_bytes();
    let error = receive::<Request>(&mut length.as_slice()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn receive_into_reuses_buffer_and_shrinks_after_large_payload() {
    let large = Request::Input {
        terminal: TerminalId(1),
        bytes: Bytes(vec![b'x'; RETAIN_PAYLOAD_CAPACITY + 64 * 1024]),
        bottom: false,
    };
    let small = Request::Input {
        terminal: TerminalId(1),
        bytes: Bytes(b"hi".to_vec()),
        bottom: false,
    };
    let mut wire = Vec::new();
    send(&mut wire, &large).unwrap();
    send(&mut wire, &small).unwrap();
    let mut input = wire.as_slice();
    let mut payload = Vec::new();
    assert_eq!(
        receive_into::<Request>(&mut input, &mut payload).unwrap(),
        Some(large)
    );
    assert!(payload.capacity() <= RETAIN_PAYLOAD_CAPACITY);
    assert_eq!(
        receive_into::<Request>(&mut input, &mut payload).unwrap(),
        Some(small)
    );
    assert_eq!(
        receive_into::<Request>(&mut input, &mut payload).unwrap(),
        None
    );
}

#[test]
fn above_request_round_trips_and_v7_clients_negotiate_v7() {
    let (mut client, mut server) = UnixStream::pair().unwrap();
    let server = std::thread::spawn(move || welcome(&mut server).unwrap());
    assert_eq!(greet(&mut client, 7).unwrap(), 7);
    assert_eq!(server.join().unwrap(), Some(7));

    let request = Request::Above {
        terminal: TerminalId(9),
        rows: 5,
    };
    let mut buffer = Vec::new();
    send(&mut buffer, &request).unwrap();
    let mut input = buffer.as_slice();
    assert_eq!(receive::<Request>(&mut input).unwrap(), Some(request));
    assert_eq!(receive::<Request>(&mut input).unwrap(), None);
}
