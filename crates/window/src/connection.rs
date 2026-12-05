//! The connection to the terminal server: requests go out through a writer thread, and
//! what the server sends comes into the event loop through a channel.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::mpsc;
use std::time::Duration;

use caret_protocol::client::ConnectError;
use caret_protocol::{Bytes, Message, Question, Request, TerminalId};

use crate::told;

/// Bytes of input in one message. The server hangs up on a message past
/// [`caret_protocol::LONGEST`], which a large paste could otherwise be.
pub const INPUT_PIECE: usize = 1 << 20;

/// Bounds how long flushing queued requests on exit can block if the server stalls.
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// What the reader thread passes on.
pub enum Received {
    Message(Message),
    /// The connection ended, and why.
    Lost(String),
}

pub struct Connection {
    writer: Option<mpsc::Sender<Vec<u8>>>,
    writer_thread: Option<std::thread::JoinHandle<()>>,
    /// The protocol version the server speaks with the window.
    pub version: u16,
    next_question: u32,
}

impl Connection {
    /// Connects to the server of `app_id`, starting it if needed, and the channel its
    /// messages come through.
    ///
    /// # Errors
    ///
    /// When the server cannot be reached or started, or a thread cannot be.
    pub fn open(app_id: &str) -> Result<(Self, told::Receiver<Received>), ConnectError> {
        let (mut stream, version) =
            caret_protocol::client::connect(app_id, caret_protocol::NEWEST)?;
        let out = stream.try_clone().map_err(ConnectError::Greet)?;
        let (writer, writer_thread) = spawn_writer(out).map_err(ConnectError::Greet)?;
        let (messages, received) = told::channel().map_err(ConnectError::Greet)?;
        std::thread::Builder::new()
            .name("server reader".to_owned())
            .spawn(move || {
                let reason = loop {
                    match caret_protocol::receive::<Message>(&mut stream) {
                        Ok(Some(message)) => {
                            if messages.send(Received::Message(message)).is_err() {
                                return;
                            }
                        }
                        Ok(None) => break "the server closed the connection".to_owned(),
                        Err(error) => break error.to_string(),
                    }
                };
                let _ = messages.send(Received::Lost(reason));
            })
            .map_err(ConnectError::Greet)?;
        Ok((
            Self {
                writer: Some(writer),
                writer_thread: Some(writer_thread),
                version,
                next_question: 1,
            },
            received,
        ))
    }

    /// Connects to an in-memory request sink for headless tests.
    #[cfg(test)]
    pub fn from_channels(writer: mpsc::Sender<Vec<u8>>, version: u16) -> Self {
        Self {
            writer: Some(writer),
            writer_thread: None,
            version,
            next_question: 1,
        }
    }

    pub fn send(&self, request: &Request) {
        let Some(writer) = &self.writer else {
            return;
        };
        // Fails only for a message past 4 GiB, and pieces of input are far shorter.
        let bytes = caret_protocol::message(request).unwrap_or_default();
        // Fails once the writer has ended, which the reader then reports.
        let _ = writer.send(bytes);
    }

    /// Closes the outgoing queue and waits for the writer thread to flush every queued
    /// request (such as `CloseSession` or `Detach`) before the process exits.
    pub fn finish(&mut self) {
        self.writer.take();
        if let Some(thread) = self.writer_thread.take() {
            let _ = thread.join();
        }
    }

    /// Sends what is typed or pasted for `terminal`'s program.
    pub fn input(&self, terminal: TerminalId, bytes: &[u8], bottom: bool) {
        for piece in bytes.chunks(INPUT_PIECE) {
            self.send(&Request::Input {
                terminal,
                bytes: Bytes(piece.to_vec()),
                bottom,
            });
        }
    }

    /// Asks `question`; the answer comes with the number returned.
    pub fn ask(&mut self, question: Question) -> u32 {
        let id = self.next_question;
        self.next_question = id.wrapping_add(1);
        self.send(&Request::Ask { id, question });
        id
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.finish();
    }
}

fn spawn_writer(
    mut out: UnixStream,
) -> std::io::Result<(mpsc::Sender<Vec<u8>>, std::thread::JoinHandle<()>)> {
    if let Err(error) = out.set_write_timeout(Some(WRITE_TIMEOUT)) {
        tracing::warn!("setting server socket write timeout: {error}");
    }
    let (writer, written) = mpsc::channel::<Vec<u8>>();
    let writer_thread = std::thread::Builder::new()
        .name("server writer".to_owned())
        .spawn(move || {
            for bytes in written {
                if out.write_all(&bytes).is_err() {
                    break;
                }
            }
        })?;
    Ok((writer, writer_thread))
}

#[cfg(test)]
mod tests {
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
}
