use super::*;

#[test]
fn a_paste_longer_than_a_message_goes_in_pieces() {
    let (writer, written) = mpsc::channel();
    let connection = Connection {
        writer: Some(writer),
        writer_thread: None,
        version: caret_protocol::NEWEST,
        next_question: 1,
    };
    let pasted: Vec<u8> = (0..2 * caret_protocol::LONGEST + 5)
        .map(|at| at as u8)
        .collect();
    connection.input(TerminalId(1), &pasted, true);
    drop(connection);
    let mut received = Vec::new();
    for message in written {
        assert!(message.len() <= caret_protocol::LONGEST);
        let Some(Request::Input { bytes, .. }) =
            caret_protocol::receive(&mut message.as_slice()).unwrap()
        else {
            panic!("not input");
        };
        received.extend_from_slice(&bytes.0);
    }
    assert_eq!(received.len(), pasted.len());
    let first_difference = received.iter().zip(&pasted).position(|(a, b)| a != b);
    assert_eq!(first_difference, None);
}

#[test]
fn finish_flushes_queued_requests_to_the_socket_before_returning() {
    let (client, mut server) = UnixStream::pair().unwrap();
    let (writer, writer_thread) = spawn_writer(client).unwrap();
    let mut connection = Connection {
        writer: Some(writer),
        writer_thread: Some(writer_thread),
        version: caret_protocol::NEWEST,
        next_question: 1,
    };
    connection.send(&Request::Detach {
        session: caret_protocol::SessionId(7),
    });
    connection.send(&Request::CloseSession {
        session: caret_protocol::SessionId(9),
    });
    connection.finish();

    let first: Request = caret_protocol::receive(&mut server).unwrap().unwrap();
    let second: Request = caret_protocol::receive(&mut server).unwrap().unwrap();
    assert_eq!(
        first,
        Request::Detach {
            session: caret_protocol::SessionId(7)
        }
    );
    assert_eq!(
        second,
        Request::CloseSession {
            session: caret_protocol::SessionId(9)
        }
    );
}
