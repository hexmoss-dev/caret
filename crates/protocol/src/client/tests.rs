use std::os::unix::net::UnixListener;

use super::*;

#[test]
fn a_server_ending_during_the_handshake_is_tried_again() {
    let directory = std::env::temp_dir().join(format!("caret-connect-{}", process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("server");
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        // The first connection is let go of, as by a server that is ending.
        drop(listener.accept().unwrap());
        let (mut stream, _) = listener.accept().unwrap();
        crate::welcome(&mut stream).unwrap()
    });
    let (_, version) = connect_at(&path, crate::NEWEST).unwrap();
    assert_eq!(version, crate::NEWEST);
    assert_eq!(server.join().unwrap(), Some(crate::NEWEST));
    std::fs::remove_dir_all(&directory).unwrap();
}
