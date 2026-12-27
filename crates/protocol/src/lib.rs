//! What Caret's terminal server and its clients say to each other over a Unix socket.
//!
//! A connection opens with a handshake: the client writes [`MAGIC`] and the oldest and
//! newest versions it speaks, the server answers with [`MAGIC`] and the version both
//! will speak, or 0 when there is none, and closes. After it, each message is a
//! little-endian `u32` length and that many bytes: a [`Request`] from the client, a
//! [`Message`] from the server, as [`wire`] writes them.
//!
//! A newer version only adds: new variants with new tags, never new fields in old ones.
//! Each side sends the other only what the agreed version has.

pub mod client;
pub mod encode;
pub mod layout;
mod messages;
mod prompt;
mod screen;
pub mod wire;

use std::io::{self, Read, Write};
use std::path::PathBuf;

pub use messages::*;
pub use prompt::{ask_for_quick_turns, ask_for_usual_turns, start_with_usual_turns};
pub use screen::*;
pub use wire::{Bytes, DecodeError, Wire};

pub const MAGIC: [u8; 8] = *b"caret\0\0\0";
pub const OLDEST: u16 = 1;
/// Version 2 adds split panes; version 4 lays a tab out in one step; version 5 lets a client
/// ask which session a terminal is in, and have every client let a session go; version 6
/// sends the row under a view scrolled up, as the line after the screen's last; version 7
/// adds close protection on tabs; version 8 lets a client ask for scrollback rows above the
/// view, sent after the row under it.
pub const NEWEST: u16 = 8;

/// The largest message either side reads; a frame of a huge screen is a few megabytes.
pub const LONGEST: usize = 64 << 20;

/// Where the server of the application `app_id` listens, in the user's runtime
/// directory; none without one.
#[must_use]
pub fn socket_path(app_id: &str) -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty())?;
    Some(PathBuf::from(runtime).join(app_id).join("server"))
}

/// `value` as the bytes of one message.
///
/// # Errors
///
/// When it is past 4 GiB.
pub fn message<T: Wire>(value: &T) -> io::Result<Vec<u8>> {
    let mut message = vec![0; 4];
    value.put(&mut message);
    let length = u32::try_from(message.len() - 4).map_err(|_| io::ErrorKind::InvalidInput)?;
    message[..4].copy_from_slice(&length.to_le_bytes());
    Ok(message)
}

/// Writes `value` as one message.
///
/// # Errors
///
/// When writing fails.
pub fn send<T: Wire>(out: &mut impl Write, value: &T) -> io::Result<()> {
    out.write_all(&message(value)?)
}

/// Buffer capacity retained by [`receive_into`] between frames after oversized
/// messages such as large screen snapshots or pastes.
const RETAIN_PAYLOAD_CAPACITY: usize = 256 * 1024;

/// Reads one message; none at the end of the stream.
///
/// # Errors
///
/// When reading fails, the stream ends inside a message, or it is longer than
/// [`LONGEST`] or not a `T`.
pub fn receive<T: Wire>(input: &mut impl Read) -> io::Result<Option<T>> {
    let mut payload = Vec::new();
    receive_into(input, &mut payload)
}

/// Reads one message reusing `payload` across calls; none at the end of the stream.
///
/// # Errors
///
/// When reading fails, the stream ends inside a message, or it is longer than
/// [`LONGEST`] or not a `T`.
pub fn receive_into<T: Wire>(
    input: &mut impl Read,
    payload: &mut Vec<u8>,
) -> io::Result<Option<T>> {
    let mut length = [0; 4];
    match input.read_exact(&mut length) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > LONGEST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a message of {length} bytes"),
        ));
    }
    payload.resize(length, 0);
    input.read_exact(payload)?;
    let decoded = wire::decode(payload)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error));
    payload.clear();
    if payload.capacity() > RETAIN_PAYLOAD_CAPACITY {
        payload.shrink_to(RETAIN_PAYLOAD_CAPACITY);
    }
    decoded
}

/// The client's half of the handshake, offering versions up to `newest`: the version
/// the server chose.
///
/// # Errors
///
/// When the other end is not a Caret server or speaks none of this client's versions.
pub fn greet(stream: &mut (impl Read + Write), newest: u16) -> io::Result<u16> {
    let mut hello = MAGIC.to_vec();
    hello.extend_from_slice(&OLDEST.to_le_bytes());
    hello.extend_from_slice(&newest.to_le_bytes());
    stream.write_all(&hello)?;
    let mut answer = [0; 10];
    stream.read_exact(&mut answer)?;
    if answer[..8] != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a Caret server",
        ));
    }
    match u16::from_le_bytes([answer[8], answer[9]]) {
        0 => Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("the server speaks none of versions {OLDEST} to {newest}"),
        )),
        version => Ok(version),
    }
}

/// The server's half of the handshake: the version both speak, or none, which the
/// client has then been told.
///
/// # Errors
///
/// When the other end is not a Caret client.
pub fn welcome(stream: &mut (impl Read + Write)) -> io::Result<Option<u16>> {
    let mut hello = [0; 12];
    stream.read_exact(&mut hello)?;
    if hello[..8] != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a Caret client",
        ));
    }
    let oldest = u16::from_le_bytes([hello[8], hello[9]]);
    let newest = u16::from_le_bytes([hello[10], hello[11]]);
    let version = newest.min(NEWEST);
    let agreed = (version >= oldest.max(OLDEST)).then_some(version);
    let mut answer = MAGIC.to_vec();
    answer.extend_from_slice(&agreed.unwrap_or(0).to_le_bytes());
    stream.write_all(&answer)?;
    Ok(agreed)
}

#[cfg(test)]
mod tests;
